//! Games against bots that were left before they were over, to go on with.
//!
//! Each writes a journal as it is played, like a server's matches do
//! (`crabomination::server::game_record`), and a [`Note`] beside it of what
//! the menu had set for it. So it stands where it stood, whether the player
//! left it, closed the program, or the program went down. A best of three is
//! kept between its games too. The menu offers the latest; the last [`KEPT`]
//! are in `<config>/crabomination/unfinished`.
//!
//! The guided game, puzzles, replays and cards on test start over instead,
//! and a match online is its server's to keep.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, mpsc};

use bevy::prelude::*;
use crabomination::cube::CardFactory;
use crabomination::draft::DraftNotes;
use crabomination::game::{GameEvent, GameState};
use crabomination::house::HouseRules;
use crabomination::net::{BotKind, TableSettings, wire_events};
use crabomination::server::game_record::{self, Journal, Restored, SeatRecord, TableRecord};
use crabomination::server::{ENGINE_STACK_BYTES, MatchOutcome};
use crabomination::variant::Variant;
use serde::{Deserialize, Serialize};

use crate::dealing::{Decks, Lead};
use crate::deck_builder::ToBuild;
use crate::game::{CardNames, GameLog};
use crate::menu::{
    AppState, BotStrength, DraftedDecks, DraftedSeat, ImportedDeck, MatchFormat, MatchStart, MenuFields, MenuStatus, NetMode,
    PartOf, PendingNetMode,
};
use crate::series::{SavedMatch, Series};
use crate::systems::game_ui::{LifeHistory, log_lines};
use crate::systems::match_history::PlayedDeck;
use crate::systems::match_stats::MatchStats;
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{Look, body, button, show};

/// How many are kept.
const KEPT: usize = 5;

// ── On disk ──────────────────────────────────────────────────────────────────

/// What a game was started as, for the rest of its match and for a rematch.
#[derive(Clone, Serialize, Deserialize)]
struct Note {
    /// `MatchFormat::key`.
    format: String,
    best_of_three: bool,
    bots: BotStrength,
    variant: Variant,
    lead: Lead,
    pod_size: usize,
    pod_decks: Decks,
    duel_decks: Decks,
    cube: Option<String>,
    deck: PlayedDeck,
    /// The deck the player brought to it, if it is none of the menu's.
    brought: Option<List>,
    /// Those of a draft: the player's, the other one's.
    drafted: Option<(List, List, [DraftNotes; 2])>,
    /// Those of a draft at a table with more seats.
    #[serde(default)]
    more_drafted: Vec<(List, DraftNotes)>,
    /// The run they are of, and at which of its tables (`crate::runs`).
    #[serde(default)]
    run: Option<(u64, Option<usize>)>,
    /// Who of the adventure it is against (`crate::adventure`).
    #[serde(default)]
    foe: Option<String>,
    /// And of which one.
    #[serde(default)]
    journey: u64,
    /// The climb it is of, and which floor (`crate::climb`).
    #[serde(default)]
    climb: Option<(u64, u32)>,
    /// It is with famous decks (`crate::famous`).
    #[serde(default)]
    famous: bool,
    /// One of those against the champions, and which of them (`crate::champions`).
    #[serde(default)]
    champion: Option<(u64, usize)>,
    #[serde(default)]
    table_size: usize,
    #[serde(default)]
    house: HouseRules,
    /// The match it is a game of.
    series: Option<SavedMatch>,
}

/// A deck by its cards' names.
#[derive(Clone, Default, Serialize, Deserialize)]
struct List {
    name: String,
    commanders: Vec<String>,
    main: Vec<String>,
    side: Vec<String>,
    /// `DraftedSeat::face`
    #[serde(default)]
    face: String,
}

fn names(cards: &[CardFactory]) -> Vec<String> {
    cards.iter().map(|card| card().name.to_string()).collect()
}

/// `None` if this version of the game doesn't have them all.
fn cards(names: &[String]) -> Option<Vec<CardFactory>> {
    names.iter().map(|name| crabomination::catalog::factory_by_name(name)).collect()
}

impl Note {
    fn of(world: &World, format: MatchFormat) -> Note {
        let fields = world.get_resource::<MenuFields>().cloned().unwrap_or_default();
        let start = world.get_resource::<MatchStart>();
        let (brought, drafted) = start.map(MatchStart::decks).unwrap_or_default();
        let theirs = drafted.iter().flat_map(|decks| &decks.others);
        let list = |o: &DraftedSeat| List {
            name: o.label.clone(),
            commanders: names(&o.commanders),
            main: names(&o.deck),
            side: names(&o.side),
            face: o.face.clone(),
        };
        let mut theirs = theirs.map(|o| (list(o), o.notes.clone()));
        let first = theirs.next().unwrap_or_default();
        let more_drafted = theirs.collect();
        let part_of = start.map(MatchStart::part_of).unwrap_or_default();
        let foe = match part_of {
            PartOf::Adventure(id, journey) => Some((id, journey)),
            _ => None,
        };
        Note {
            format: format.key(),
            best_of_three: fields.best_of_three,
            bots: fields.bots,
            variant: fields.variant,
            lead: fields.lead,
            pod_size: fields.pod_size,
            pod_decks: fields.pod_decks,
            duel_decks: fields.duel_decks,
            cube: fields.cube.map(|name| name.to_string()),
            deck: world.get_resource::<PlayedDeck>().cloned().unwrap_or_default(),
            brought: brought.map(|deck| List {
                name: deck.name,
                commanders: names(&deck.commanders),
                main: names(&deck.main),
                side: names(&deck.side),
                ..default()
            }),
            drafted: drafted.map(|decks| {
                let own = List {
                    name: decks.name,
                    commanders: names(&decks.commanders),
                    main: names(&decks.player_deck),
                    side: names(&decks.player_side),
                    ..default()
                };
                (own, first.0, [decks.notes, first.1])
            }),
            more_drafted,
            table_size: fields.table_size,
            house: fields.house,
            run: match part_of {
                PartOf::Run(id, at) => Some((id, at)),
                _ => None,
            },
            foe: foe.map(|(id, _)| id.into()),
            journey: foe.map_or(0, |(_, journey)| journey),
            climb: match part_of {
                PartOf::Climb(id, floor) => Some((id, floor)),
                _ => None,
            },
            famous: part_of == PartOf::Famous,
            champion: match part_of {
                PartOf::Champion(id, at) => Some((id, at)),
                _ => None,
            },
            series: world.get_resource::<Series>().map(Series::save),
        }
    }

    fn format(&self) -> MatchFormat {
        MatchFormat::from_cli(&self.format).unwrap_or_default()
    }

    fn part_of(&self) -> PartOf {
        let foe = self.foe.as_deref().and_then(crate::adventure::foe_of);
        match (self.run, foe, self.climb, self.champion) {
            (Some((id, at)), ..) => PartOf::Run(id, at),
            (_, Some(foe), ..) => PartOf::Adventure(foe.id, self.journey),
            (_, _, Some((id, floor)), _) => PartOf::Climb(id, floor),
            (.., Some((id, at))) => PartOf::Champion(id, at),
            _ if self.famous => PartOf::Famous,
            _ => PartOf::Nothing,
        }
    }

    /// The menu as it was for it.
    fn set(&self, fields: &mut MenuFields) {
        fields.format = self.format();
        if let MatchFormat::Constructed(pool) = fields.format {
            fields.pool = pool;
        }
        fields.best_of_three = self.best_of_three;
        fields.bots = self.bots;
        fields.variant = self.variant;
        fields.lead = self.lead;
        if let MatchFormat::Commander(kind) = fields.format {
            fields.kind = kind;
        }
        fields.pod_size = self.pod_size;
        fields.table_size = self.table_size;
        fields.house = self.house;
        fields.pod_decks = self.pod_decks.clone();
        fields.duel_decks = self.duel_decks.clone();
        fields.cube = self.cube.as_deref().map(Into::into);
    }

    /// What a rematch starts.
    fn start(&self) -> MatchStart {
        let brought = self.brought.as_ref().and_then(|deck| {
            Some(ImportedDeck {
                name: deck.name.clone(),
                main: cards(&deck.main)?,
                commanders: cards(&deck.commanders)?,
                side: cards(&deck.side)?,
            })
        });
        let seat = |list: &List, notes: &DraftNotes| {
            Some(DraftedSeat {
                label: list.name.clone(),
                commanders: cards(&list.commanders)?,
                deck: cards(&list.main)?,
                side: cards(&list.side)?,
                notes: notes.clone(),
                face: list.face.clone(),
            })
        };
        let drafted = self.drafted.as_ref().and_then(|(own, other, [notes, theirs])| {
            let more = self.more_drafted.iter().map(|(list, notes)| seat(list, notes));
            Some(DraftedDecks {
                name: if own.name.is_empty() { self.deck.name.clone() } else { own.name.clone() },
                commanders: cards(&own.commanders)?,
                player_deck: cards(&own.main)?,
                player_side: cards(&own.side)?,
                notes: notes.clone(),
                others: std::iter::once(seat(other, theirs)).chain(more).collect::<Option<_>>()?,
                part_of: self.part_of(),
                ..default()
            })
        });
        MatchStart::new(NetMode::LocalBot, self.format(), brought, drafted)
    }
}

/// A game's place on disk: its journal and its note.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    dir: PathBuf,
    name: String,
}

impl Entry {
    fn new(dir: &Path) -> Entry {
        Entry { dir: dir.to_path_buf(), name: game_record::new_name("", "") }
    }

    /// All there are, the latest first.
    fn all(dir: &Path) -> Vec<Entry> {
        let Ok(files) = std::fs::read_dir(dir) else { return Vec::new() };
        let mut names: Vec<String> = files
            .filter_map(|file| Some(file.ok()?.file_name().to_str()?.strip_suffix(".json")?.to_string()))
            .collect();
        names.sort_by(|a, b| b.cmp(a));
        names.into_iter().map(|name| Entry { dir: dir.to_path_buf(), name }).collect()
    }

    fn journal(&self) -> PathBuf {
        self.dir.join(format!("{}.jsonl", self.name))
    }

    fn note(&self) -> PathBuf {
        self.dir.join(format!("{}.json", self.name))
    }

    fn read(&self) -> Option<Note> {
        serde_json::from_str(&std::fs::read_to_string(self.note()).ok()?).ok()
    }

    /// At one go: the menu may be reading it.
    fn write(&self, note: &Note) -> std::io::Result<()> {
        let part = self.dir.join(format!("{}.part", self.name));
        std::fs::write(&part, serde_json::to_string(note)?)?;
        std::fs::rename(part, self.note())
    }

    fn remove(&self) {
        let _ = std::fs::remove_file(self.note());
        let _ = std::fs::remove_file(self.journal());
    }

    /// The game's thread is done with it: it is over, or the player left.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn close(&self, outcome: &MatchOutcome) {
        let Some(winner) = outcome.winner else {
            // Out of a game that would go on without them, or out before they
            // had done anything in it.
            let out = outcome.loss_reasons.first().is_some_and(Option::is_some);
            if out || !game_record::glance(&self.journal()).is_some_and(|game| game.played) {
                self.remove();
            }
            return;
        };
        // Its match may have another game to it.
        let shown = outcome.shown.first().map(|cards| cards.iter().map(|card| card.name.to_string()).collect());
        let next = self.read().and_then(|mut note| {
            note.series = Some(note.series?.after(winner, shown.unwrap_or_default())?);
            self.write(&note).ok()
        });
        match next {
            Some(()) => _ = std::fs::remove_file(self.journal()),
            None => self.remove(),
        }
    }
}

// ── While one is played ──────────────────────────────────────────────────────

/// The game being played, while it is kept here.
#[derive(Resource)]
pub(crate) struct Playing(Entry);

/// The player leaves the match: a game that goes on without them is none to go on
/// with. Its thread says so as well ([`Entry::close`]), but not before the menu has
/// looked.
pub(crate) fn leave(view: Res<crate::net_plugin::CurrentView>, playing: Option<Res<Playing>>) {
    let out = view.0.as_ref().filter(|cv| cv.game_over.is_none());
    let out = out.is_some_and(|cv| cv.players.iter().any(|p| p.seat == cv.your_seat && p.eliminated));
    if let Some(playing) = playing.filter(|_| out) {
        playing.0.remove();
    }
}

/// Keep `state`, which is about to begin. `None` where there is no disk.
pub(crate) fn keep(world: &mut World, format: MatchFormat, state: &GameState) -> Option<(Entry, Journal)> {
    let before = world.remove_resource::<Playing>();
    // The match goes on from the game before it.
    if world.get_resource::<Series>().is_some_and(|series| series.before().played > 0)
        && let Some(Playing(entry)) = before
    {
        entry.remove();
    }
    let dir = crate::storage::unfinished()?;
    let entry = begin(&dir, &Note::of(world, format)).inspect_err(|e| eprintln!("unfinished: {e}")).ok()?;
    let seat = |seat: usize| match seat {
        0 => SeatRecord::Human { token: String::new() },
        _ => SeatRecord::Bot { kind: BotKind::default(), runner: None },
    };
    let table = TableRecord {
        format: format.to_lobby_format(),
        settings: TableSettings::default(),
        seats: (0..state.players.len()).map(seat).collect(),
    };
    let journal = Journal::new(entry.journal(), table);
    world.insert_resource(Playing(entry.clone()));
    Some((entry, journal))
}

/// Make room for a game, and write its note.
fn begin(dir: &Path, note: &Note) -> std::io::Result<Entry> {
    std::fs::create_dir_all(dir)?;
    for old in Entry::all(dir).iter().skip(KEPT - 1) {
        old.remove();
    }
    let entry = Entry::new(dir);
    entry.write(note)?;
    Ok(entry)
}

/// A kept game to go on with. [`NetMode::Continue`] starts it.
#[derive(Resource)]
pub(crate) struct Resuming(Mutex<Option<(Restored, Story)>>);

/// The one [`NetMode::Continue`] is about: where it is kept, and it. The
/// client knows what happened in it from here on.
pub(crate) fn resuming(world: &mut World) -> Option<(Entry, Restored)> {
    let (game, mut story) = world.remove_resource::<Resuming>()?.0.into_inner().unwrap_or_else(|p| p.into_inner())?;
    let turn = game.state.turn_number;
    story.log.push(match game.drifted {
        None => format!("The game goes on from turn {turn}."),
        Some(_) => format!("The game goes on from turn {turn}: this version of it plays what came after differently."),
    });
    story.life.shown = world.get_resource::<LifeHistory>().is_some_and(|life| life.shown);
    world.insert_resource(story.log);
    world.insert_resource(story.names);
    world.insert_resource(story.stats);
    world.insert_resource(story.life);
    Some((world.get_resource::<Playing>()?.0.clone(), game))
}

// ── In the menu ──────────────────────────────────────────────────────────────

/// What the menu offers to go on with, and what is being read.
#[derive(Resource, Default)]
pub(crate) struct Unfinished {
    offer: Option<Offer>,
    reading: Option<Mutex<mpsc::Receiver<News>>>,
    loading: bool,
}

struct Offer {
    entry: Entry,
    line: String,
    /// It is between two games, and there are cards to trade.
    next_game: Option<bool>,
    /// The run it is of.
    run: Option<u64>,
}

enum News {
    Offer(Option<Offer>),
    Ready(Box<Ready>),
    Failed(String),
}

/// A game read back, or a match between two games.
struct Ready {
    entry: Entry,
    note: Note,
    series: Option<Series>,
    game: Option<(Restored, Story)>,
    sideboard: bool,
}

/// What the client knows of a game from having been there.
#[derive(Default)]
struct Story {
    names: CardNames,
    log: GameLog,
    stats: MatchStats,
    life: LifeHistory,
}

impl Story {
    fn hear(&mut self, state: &GameState, events: &[GameEvent]) {
        let view = crabomination::server::view::project(state, 0);
        self.names.learn(&view);
        let events = wire_events(events);
        for line in log_lines(&events, &self.names, Some(&view)) {
            self.log.push_line(line);
        }
        events.iter().for_each(|e| self.stats.fold(e));
        for p in &view.players {
            self.life.record(p.seat, view.turn, p.life);
        }
    }
}

impl Unfinished {
    /// The run (`runs::Run::id`) that the game it offers is of.
    pub(crate) fn run(&self) -> Option<u64> {
        self.offer.as_ref()?.run
    }

    /// Do `work`, which reads what may be megabytes and plays a game again,
    /// on a thread with the engine's stack.
    fn ask(&mut self, work: impl FnOnce() -> News + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new().name("crab-unfinished".into()).stack_size(ENGINE_STACK_BYTES);
        self.reading = match thread.spawn(move || _ = tx.send(work())) {
            Ok(_) => Some(Mutex::new(rx)),
            Err(_) => None,
        };
    }
}

/// The latest game in `dir` that can be gone on with.
fn latest(dir: &Path) -> Option<Offer> {
    Entry::all(dir).into_iter().find_map(|entry| {
        let offer = offer(&entry);
        if offer.is_none() {
            entry.remove();
        }
        offer
    })
}

fn offer(entry: &Entry) -> Option<Offer> {
    let note = entry.read()?;
    let format = match note.format() {
        MatchFormat::Constructed(crabomination::format::CardPool::Any) => "Constructed",
        format => format.label(),
    };
    let run = note.run.map(|(id, _)| id);
    let is_known = run.is_some() || note.foe.is_some() || note.climb.is_some() || note.champion.is_some() || note.famous;
    let with = match &note.drafted {
        // One of the opponents of a draft or a pool, or another whose deck is known.
        Some((_, theirs, _)) if is_known && note.more_drafted.is_empty() => format!(" against {}", theirs.name),
        _ if note.deck.name.is_empty() => String::new(),
        _ => format!(" with {}", note.deck.name),
    };
    if let Some(series) = &note.series
        && let Some(coming) = series.coming()
    {
        let line = format!("Your best of three in {format}{with} isn't over. {coming}.");
        return Some(Offer { entry: entry.clone(), line, next_game: Some(series.has_sideboard()), run });
    }
    let game = game_record::glance(&entry.journal()).filter(|game| game.played)?;
    let nth = note.series.as_ref().map(|series| format!(", game {} of a best of three,", series.game()));
    let what = match (note.foe.is_some(), run) {
        (true, _) => "your adventure".into(),
        _ if note.climb.is_some() => "your climb".into(),
        _ if note.champion.is_some() => "Beat the Champions".into(),
        // The deck's name says which draft or pool it is of.
        (_, Some(_)) if !with.is_empty() => "a game".into(),
        _ => format!("a {format} game"),
    };
    let line = format!("You left {what}{with}{} on turn {}.", nth.unwrap_or_default(), game.turn);
    Some(Offer { entry: entry.clone(), line, next_game: None, run })
}

/// Read the game back. What is wrong with it is for the player to read.
fn read_back(entry: Entry, sideboard: bool) -> Result<Ready, String> {
    let gone = || "That game can't go on: this version of it can't read it.".to_string();
    let note = entry.read().ok_or_else(gone)?;
    let series = match &note.series {
        Some(saved) => Some(Series::restore(saved).ok_or_else(gone)?),
        None => None,
    };
    if note.series.as_ref().is_some_and(|series| series.coming().is_some()) {
        return Ok(Ready { entry, note, series, game: None, sideboard });
    }
    // From a copy: the bots may be at the end of their turn in it yet, on the
    // thread of the match the player has just left.
    let copy = Entry::new(&entry.dir);
    let mut story = Story::default();
    let game = std::fs::copy(entry.journal(), copy.journal())
        .and_then(|_| copy.write(&note))
        .map_err(|e| e.to_string())
        .and_then(|()| game_record::restore(&copy.journal(), usize::MAX, |state, events| story.hear(state, events)))
        .and_then(|game| if game.state.players[0].eliminated { Err("the player is out of it".into()) } else { Ok(game) });
    match game {
        Ok(game) => {
            if let Some(why) = &game.drifted {
                eprintln!("unfinished: {}: {why}", copy.name);
            }
            entry.remove();
            Ok(Ready { entry: copy, note, series, game: Some((game, story)), sideboard })
        }
        Err(why) => {
            eprintln!("unfinished: {}: {why}", entry.name);
            copy.remove();
            Err(gone())
        }
    }
}

/// The banner that offers it, empty while there is nothing to offer.
#[derive(Component)]
pub(crate) struct UnfinishedBanner;

#[derive(Component, Clone, Copy, PartialEq)]
pub(crate) enum BannerButton {
    GoOn,
    Sideboard,
    /// It is thrown away, and the one before it offered.
    Dismiss,
}

pub(crate) fn look(mut unfinished: ResMut<Unfinished>) {
    let Some(dir) = crate::storage::unfinished() else { return };
    *unfinished = Unfinished::default();
    unfinished.ask(move || News::Offer(latest(&dir)));
}

pub(crate) fn hear(world: &mut World) {
    let news = {
        let unfinished = world.resource::<Unfinished>();
        let Some(reading) = &unfinished.reading else { return };
        let heard = reading.lock().unwrap_or_else(|p| p.into_inner()).try_recv();
        match heard {
            Ok(news) => news,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) if unfinished.loading => {
                News::Failed("That game can't go on: reading it failed.".into())
            }
            Err(mpsc::TryRecvError::Disconnected) => News::Offer(None),
        }
    };
    let mut unfinished = world.resource_mut::<Unfinished>();
    unfinished.reading = None;
    unfinished.loading = false;
    match news {
        News::Offer(offer) => unfinished.offer = offer,
        News::Failed(why) => {
            let failed = unfinished.offer.take();
            world.resource_mut::<MenuStatus>().0 = why;
            drop_and_look(world, failed);
        }
        News::Ready(ready) => {
            unfinished.offer = None;
            ready.go_on(world);
        }
    }
}

fn drop_and_look(world: &mut World, offer: Option<Offer>) {
    if let Some(offer) = offer {
        let dir = offer.entry.dir.clone();
        offer.entry.remove();
        world.resource_mut::<Unfinished>().ask(move || News::Offer(latest(&dir)));
    }
}

impl Ready {
    /// To the table, or to the deck first.
    fn go_on(self, world: &mut World) {
        let format = self.note.format();
        self.note.set(&mut world.resource_mut::<MenuFields>());
        world.insert_resource(self.note.start());
        world.insert_resource(self.note.deck);
        world.insert_resource(Playing(self.entry));
        world.remove_resource::<Series>();
        if let Some(series) = self.series {
            world.insert_resource(series);
        }
        let mode = match self.game {
            Some((game, story)) => {
                world.insert_resource(Resuming(Mutex::new(Some((game, story)))));
                NetMode::Continue
            }
            None => NetMode::NextGame,
        };
        let mut next = world.resource_mut::<NextState<AppState>>();
        if self.sideboard {
            next.set(AppState::DeckBuilder);
            world.insert_resource(ToBuild::Sideboard);
        } else {
            next.set(AppState::InGame);
            world.resource_mut::<PendingNetMode>().0 = Some((mode, format));
        }
    }
}

/// Show what there is to go on with.
pub(crate) fn show_banner(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    unfinished: Res<Unfinished>,
    mut banners: Query<(Entity, &mut Node, Ref<UnfinishedBanner>)>,
) {
    for (banner, mut node, added) in &mut banners {
        if !unfinished.is_changed() && !added.is_added() {
            continue;
        }
        show(&mut node, unfinished.offer.is_some());
        commands.entity(banner).despawn_children();
        let Some(offer) = &unfinished.offer else { continue };
        let f = &*fonts;
        commands.entity(banner).with_children(|b| {
            let line = if unfinished.loading { "Setting the table as it was…" } else { &offer.line };
            b.spawn((body(f, line), Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }));
            if unfinished.loading {
                return;
            }
            let go_on = if offer.next_game.is_some() { "Next Game" } else { "Continue" };
            button(b, f, go_on, Look::Primary, BannerButton::GoOn);
            if offer.next_game == Some(true) {
                button(b, f, "Sideboard", Look::Plain, BannerButton::Sideboard);
            }
            button(b, f, "Dismiss", Look::Quiet, BannerButton::Dismiss);
        });
    }
}

pub(crate) fn banner_buttons(
    mut commands: Commands,
    pressed: Query<(&Interaction, &BannerButton), Changed<Interaction>>,
    mut unfinished: ResMut<Unfinished>,
) {
    let Some((_, pressed)) = pressed.iter().find(|(i, _)| **i == Interaction::Pressed) else { return };
    if unfinished.loading {
        return;
    }
    if *pressed == BannerButton::Dismiss {
        let offer = unfinished.offer.take();
        commands.queue(move |world: &mut World| drop_and_look(world, offer));
    } else if let Some(offer) = &unfinished.offer {
        let (entry, sideboard) = (offer.entry.clone(), *pressed == BannerButton::Sideboard);
        unfinished.loading = true;
        unfinished.ask(move || match read_back(entry, sideboard) {
            Ok(ready) => News::Ready(Box::new(ready)),
            Err(why) => News::Failed(why),
        });
    }
}

/// The colour of the banner, which is no warning: nothing is lost.
pub(crate) fn banner_color() -> BackgroundColor {
    BackgroundColor(theme::BUTTON_INFO_BG)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::start_net_session_from_menu;
    use crate::net_plugin::{NetInbox, NetOutbox};
    use crabomination::decision::DecisionAnswer;
    use crabomination::game::GameAction;
    use crabomination::net::{ClientMsg, ClientView, ServerMsg};
    use std::time::{Duration, Instant};

    fn deck(list: &str) -> ImportedDeck {
        let read = crabomination::decklist::parse_decklist(list);
        ImportedDeck { name: "Burn".into(), main: read.main, side: read.sideboard, ..default() }
    }

    fn a_menu() -> World {
        let mut world = World::new();
        world.insert_resource(MenuFields { best_of_three: true, bots: BotStrength::Easy, ..default() });
        world.init_resource::<PendingNetMode>();
        world.init_resource::<MenuStatus>();
        world.init_resource::<ToBuild>();
        world.init_resource::<Unfinished>();
        world.init_resource::<NextState<AppState>>();
        world.init_resource::<GameLog>();
        world
    }

    /// Pass until a view is as it should be.
    fn pass_until(world: &World, done: impl Fn(&ClientView) -> bool) -> ClientView {
        let inbox = world.resource::<NetInbox>().0.lock().unwrap();
        loop {
            let msg = inbox.recv_timeout(Duration::from_secs(60)).expect("the match goes on");
            let (ServerMsg::Update { view, .. } | ServerMsg::View(view)) = msg else { continue };
            if done(&view) {
                return *view;
            }
            // Everyone keeps their hand.
            let act = match view.pending_decision {
                Some(asked) if asked.acting_player != view.your_seat => continue,
                Some(_) => GameAction::SubmitDecision(DecisionAnswer::Keep),
                None if view.priority == view.your_seat => GameAction::PassPriority,
                None => continue,
            };
            world.resource::<NetOutbox>().submit_msg(ClientMsg::SubmitAction(act));
        }
    }

    /// Leave the game, and see what the menu offers then.
    fn left(world: &mut World, dir: &Path, offers: &str) -> Offer {
        world.remove_resource::<NetOutbox>();
        world.remove_resource::<NetInbox>();
        let since = Instant::now();
        loop {
            match latest(dir) {
                Some(offer) if offer.line == offers => return offer,
                offer if since.elapsed() > Duration::from_secs(60) => panic!("{:?}", offer.map(|o| o.line)),
                _ => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }

    fn go_on(world: &mut World, offer: Offer) {
        let engine = std::thread::Builder::new().stack_size(ENGINE_STACK_BYTES);
        let read = engine.spawn(move || read_back(offer.entry, false)).unwrap().join().unwrap();
        read.unwrap_or_else(|why| panic!("{why}")).go_on(world);
        start_net_session_from_menu(world);
    }

    /// A game is left, and gone on with where it stood by a client that knows
    /// nothing of it but what is on the disk; and so is its best of three once
    /// that game is over.
    #[test]
    fn a_game_that_was_left_goes_on() {
        let dir = crate::storage::unfinished().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let mut world = a_menu();
        world.insert_resource(deck("56 Mountain\n4 Shock\nSideboard\n2 Duress"));
        world.resource_mut::<PendingNetMode>().0 = Some((NetMode::LocalBot, MatchFormat::default()));
        start_net_session_from_menu(&mut world);
        let was = pass_until(&world, |view| view.turn == 2 && view.priority == 0 && view.pending_decision.is_none());

        let line = "You left a Modern game with Burn, game 1 of a best of three, on turn 2.";
        let offer = left(&mut world, &dir, line);
        assert_eq!(offer.next_game, None);
        let mut world = a_menu();
        world.resource_mut::<MenuFields>().bots = BotStrength::Hard;
        go_on(&mut world, offer);
        let is = pass_until(&world, |_| true);
        let hand = |view: &ClientView| view.players[0].hand.iter().map(|c| c.id()).collect::<Vec<_>>();
        assert_eq!((is.turn, is.step, hand(&is)), (was.turn, was.step, hand(&was)));
        // What happened is told, as the player saw it.
        let log: Vec<&str> = world.resource::<GameLog>().entries.iter().map(|e| e.text.as_str()).collect();
        assert_eq!(log.last(), Some(&"The game goes on from turn 2."));
        assert!(log.iter().any(|line| line.contains("Turn 2")), "{log:?}");
        assert_eq!(world.resource::<MatchStats>().turns, 2);
        // The rest is as the game was started, for a rematch and for History.
        assert_eq!(world.resource::<MenuFields>().bots, BotStrength::Easy);
        assert_eq!(world.resource::<PlayedDeck>().name, "Burn");
        let start = world.resource::<MatchStart>();
        let brought = start.decks().0.unwrap();
        assert!(start.is_a_game() && (brought.main.len(), brought.side.len()) == (60, 2));

        world.resource::<NetOutbox>().submit_msg(ClientMsg::SubmitAction(GameAction::Concede));
        pass_until(&world, |view| view.game_over.is_some());
        let line = "Your best of three in Modern with Burn isn't over. Game 2 · You trail 0–1.";
        let offer = left(&mut world, &dir, line);
        assert_eq!(offer.next_game, Some(true), "there are cards to trade");
        let mut world = a_menu();
        go_on(&mut world, offer);
        assert_eq!(pass_until(&world, |_| true).turn, 1);
        assert_eq!(world.resource::<Series>().before().wins, [0, 1]);
        assert_eq!(Entry::all(&dir).len(), 1, "the match, and not the game before");

        // Lost, it is over, and there is nothing to go on with.
        world.resource::<NetOutbox>().submit_msg(ClientMsg::SubmitAction(GameAction::Concede));
        pass_until(&world, |view| view.game_over.is_some());
        let since = Instant::now();
        while !Entry::all(&dir).is_empty() {
            assert!(since.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The latest is offered, and the one before it once that is put away. One
    /// nobody had played in isn't, and only so many are kept.
    #[test]
    fn the_last_few_are_kept() {
        let dir = crate::storage::unfinished().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let mut world = a_menu();
        world.insert_resource(PlayedDeck { name: "First".into(), ..default() });
        let head = r#"{"start":{"version":1,"players":["Ann","Bot"],"human_seats":[0],"rng":1,"state":{}}}"#;
        let begun = |deck: &str, played: bool| {
            let mut note = Note::of(&world, MatchFormat::COMMANDER);
            note.deck.name = deck.into();
            let entry = begin(&dir, &note).unwrap();
            let line = if played { r#"{"action":{"seat":0,"rng":1,"action":"PassPriority","outcome":"accepted"}}"# } else { "" };
            std::fs::write(entry.journal(), format!("{head}\n{line}\n{{\"turn\":{{\"turn\":4}}}}\n")).unwrap();
            entry
        };
        for nth in 0..7 {
            begun(&format!("Deck {nth}"), true);
        }
        begun("Untouched", false);
        assert_eq!(Entry::all(&dir).len(), KEPT);
        let line = |offer: Option<Offer>| offer.map(|o| o.line).unwrap_or_default();
        assert_eq!(line(latest(&dir)), "You left a Commander game with Deck 6 on turn 4.");
        latest(&dir).unwrap().entry.remove();
        assert_eq!(line(latest(&dir)), "You left a Commander game with Deck 5 on turn 4.");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
