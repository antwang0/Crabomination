//! Replays: a finished game, played again on the table it was played on.
//!
//! It opens from the History panel and from the Game Over screen
//! ([`Opening`]), and is an [`AppState::InGame`] of its own with no match
//! behind it: [`player`] shows one moment of the game's [`film::Film`] after
//! another where `net_plugin::poll_net` shows what a server sends, and the
//! table, the HUD and the log draw them as they draw a match. The views say
//! they are only to be looked at (`ClientView::read_only`), which takes away
//! what a player in the match would have (`systems::watching::is_watching`);
//! [`controls`] stand in place of the turn buttons.
//!
//! The film comes from one of two places. A match this client ran against
//! bots has a record of every action (`server::game_record`), so its film has
//! the whole game in it: every hand can be shown, and the game played on from
//! any moment. A match on a server, or one of bots alone, has only what this
//! client saw of it, which [`seen`] keeps as it goes by.
//!
//! Either can be written to one file for somebody else ([`shared`]).

mod controls;
mod film;
mod player;
pub mod seen;
pub mod shared;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use crabomination::game::GameState;
use crabomination::server::film::{Packed, Step};

pub use controls::spawn_replay_panel;
use film::Film;
pub use player::{Replay, next_speed};

use crate::menu::{AppState, LobbyConnect, MatchFormat, NetMode, PendingNetMode};

pub struct ReplayPlugin;

impl Plugin for ReplayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Opening>()
            .init_resource::<seen::Seen>()
            .init_resource::<seen::Shelf>()
            .init_resource::<Asked>()
            .add_systems(Update, (open_asked, begin_when_ready, say_where_it_is).chain())
            .add_plugins((player::plugin, controls::plugin));
    }
}

/// Where a game to replay is.
#[derive(Clone)]
pub enum Source {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    File(PathBuf),
    Seen(Arc<Vec<Step<Packed>>>),
}

/// Where closing a replay goes.
#[derive(Clone, Default)]
pub enum Back {
    #[default]
    Menu,
    /// The menu, with its History panel open.
    History,
    /// The lobby table of the match just played, where a seat is held.
    Table(LobbyConnect),
}

/// The replay being opened: a game of an hour takes a second or two.
#[derive(Resource, Default)]
pub struct Opening {
    job: Option<Job>,
    ready: Option<(Film, Back)>,
    /// Why the last one asked for could not be shown.
    pub failed: Option<&'static str>,
    /// The game that is being written to a file for somebody else.
    sharing: Option<(String, Mutex<Receiver<Result<PathBuf, String>>>)>,
    /// What came of the last one.
    pub shared: Option<String>,
}

struct Job {
    film: Mutex<Receiver<Result<Film, String>>>,
    back: Back,
    /// Where it was asked for: nobody is waiting for it anywhere else.
    from: AppState,
}

impl Opening {
    /// Open the replay of `source`, unless another is opening.
    pub fn watch(&mut self, source: Source, back: Back, from: &AppState) {
        if self.job.is_some() {
            return;
        }
        self.failed = None;
        let (done, film) = channel();
        self.job = Some(Job { film: Mutex::new(film), back, from: from.clone() });
        let develop = move || {
            let _ = done.send(Film::of(source));
        };
        // A browser has no threads.
        #[cfg(target_arch = "wasm32")]
        develop();
        #[cfg(not(target_arch = "wasm32"))]
        crate::menu::spawn_match_thread(develop);
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// Write the replay of `source` to a file called about `title`, for
    /// somebody else, unless another is being written.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn share(&mut self, source: Source, game: &str, title: &str) {
        if self.sharing.is_some() {
            return;
        }
        self.shared = None;
        let (done, file) = channel();
        self.sharing = Some((game.into(), Mutex::new(file)));
        let title = title.to_string();
        crate::menu::spawn_match_thread(move || {
            let to = shared::new_file(&title);
            let _ = done.send(Film::of(source).and_then(|film| film.share(&to)).map(|()| to));
        });
    }
    #[cfg(target_arch = "wasm32")]
    pub fn share(&mut self, _source: Source, _game: &str, _title: &str) {}

    pub fn is_sharing(&self, game: &str) -> bool {
        self.sharing.as_ref().is_some_and(|(shared, _)| shared == game)
    }

    /// Leaving a match: what was asked for there is no longer wanted.
    pub fn forget(&mut self) {
        self.job = None;
        self.failed = None;
    }

    /// The replay to begin with this match (`NetMode::Replay`).
    pub fn begin(&mut self) -> Option<Replay> {
        self.ready.take().map(|(film, back)| Replay::new(film, back))
    }
}

/// Say where the file is that somebody else can have, and show it there.
fn say_where_it_is(mut opening: ResMut<Opening>) {
    let Some((_, job)) = &opening.bypass_change_detection().sharing else { return };
    let done = match job.lock().map_or(Err(TryRecvError::Disconnected), |file| file.try_recv()) {
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => Err("it stopped halfway".into()),
        Ok(done) => done,
    };
    opening.sharing = None;
    opening.shared = Some(match done {
        Ok(file) => {
            if let Some(folder) = file.parent() {
                crate::install::open_page(&folder.to_string_lossy());
            }
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            format!("{name} is in {}. Whoever has it sees all that you saw.", shared::folder_in_words())
        }
        Err(why) => {
            eprintln!("replay: {why}");
            "The file couldn't be written.".into()
        }
    });
}

/// A replay file that was dropped on the window, or that the game was started
/// with.
#[derive(Resource, Default)]
pub struct Asked(pub Option<PathBuf>);

fn open_asked(mut asked: ResMut<Asked>, mut opening: ResMut<Opening>, state: Res<State<AppState>>) {
    if asked.0.is_some()
        && *state.get() == AppState::Menu
        && !opening.busy()
        && let Some(file) = asked.0.take()
    {
        opening.watch(Source::File(file), Back::Menu, state.get());
    }
}

/// Go and show a replay once it is ready.
fn begin_when_ready(
    mut opening: ResMut<Opening>,
    state: Res<State<AppState>>,
    mut pending: ResMut<PendingNetMode>,
    mut next: ResMut<NextState<AppState>>,
) {
    let Some(job) = &opening.job else { return };
    let film = match job.film.lock().map_or(Err(TryRecvError::Disconnected), |film| film.try_recv()) {
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => Err("it stopped halfway".into()),
        Ok(film) => film,
    };
    let Some(Job { back, from, .. }) = opening.job.take() else { return };
    if from != *state.get() || pending.0.is_some() {
        return;
    }
    match film {
        Ok(film) => {
            opening.ready = Some((film, back));
            pending.0 = Some((NetMode::Replay, MatchFormat::default()));
            next.set(AppState::InGame);
        }
        Err(why) => {
            eprintln!("replay: {why}");
            opening.failed = Some("This game can't be shown.");
        }
    }
}

/// A moment of a replay to play on from (`NetMode::PlayOn`), and whose seat
/// the player has. It stays, for a rematch from the same moment.
#[derive(Resource, Clone)]
pub struct PlayOn {
    pub state: GameState,
    pub seat: usize,
}
