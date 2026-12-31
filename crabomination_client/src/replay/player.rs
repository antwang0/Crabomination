//! Going through a film: which moment the table shows, and putting it there.
//!
//! One moment on is shown as it was played: its events go where a server's
//! do, so cards move, the log grows and damage is felt. Any other move lays
//! the table out afresh, as a take-back does (`systems::takeback`), with the
//! log and the life graph as they stood.

use bevy::prelude::*;
use crabomination::net::GameEventWire;

use super::film::Film;
use super::{Back, Opening, PlayOn};
use crate::game::GameLog;
use crate::menu::{AppState, MatchFormat, NetMode, PendingLobbyServer, PendingNetMode};
use crate::net_plugin::{CurrentView, LatestServerEvents};
use crate::systems::frame_pacing::LightMotion;
use crate::systems::game_ui::LifeHistory;
use crate::systems::match_history::HistoryOpen;
use crate::systems::takeback::{Heard, Takeback};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        PreUpdate,
        (go_on, show)
            .chain()
            .after(crate::net_plugin::poll_net)
            .before(crate::systems::takeback::apply_rewinds)
            .run_if(replaying),
    )
    .add_systems(OnExit(AppState::InGame), close.before(crate::systems::fresh_match::forget_match));
}

/// The replay on the table.
#[derive(Resource)]
pub struct Replay {
    pub film: Film,
    /// The moment it is at.
    pub at: usize,
    pub playing: bool,
    pub speed: f32,
    /// Every hand lies open.
    pub hands: bool,
    pub back: Back,
    /// The film's turning points (`Film::turning_points`).
    pub turning_points: Vec<usize>,
    /// How long it has been at this moment, in seconds.
    since: f32,
    /// What the table shows: a moment, and whether the hands lie open.
    shown: Option<(usize, bool)>,
}

/// Run condition: the match on the table is a replay.
pub fn replaying(replay: Option<Res<Replay>>) -> bool {
    replay.is_some()
}

/// What there is to do to a replay.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// So many moments on, or back.
    Step(isize),
    /// To the turn after, or to the start of this one and the ones before.
    NextTurn,
    LastTurn,
    To(usize),
    Play,
    Speed,
    Hands,
}

const SPEEDS: [f32; 4] = [1.0, 2.0, 4.0, 0.5];

/// The speed after `now` on a button that goes round them.
pub fn next_speed(now: f32) -> f32 {
    let at = SPEEDS.iter().position(|speed| *speed == now).unwrap_or(SPEEDS.len() - 1);
    SPEEDS[(at + 1) % SPEEDS.len()]
}

impl Replay {
    pub fn new(film: Film, back: Back) -> Self {
        let turning_points = film.turning_points(3);
        Replay {
            film,
            at: 0,
            playing: true,
            speed: 1.0,
            hands: false,
            back,
            turning_points,
            since: 0.0,
            shown: None,
        }
    }

    pub fn apply(&mut self, to_do: Move) {
        let last = self.film.last();
        match to_do {
            Move::Play => {
                // Played to the end, it starts again.
                if !self.playing && self.at == last {
                    self.at = 0;
                }
                self.playing = !self.playing;
            }
            Move::Speed => {
                self.speed = next_speed(self.speed);
                return;
            }
            Move::Hands => {
                self.hands = !self.hands && self.film.shows_hands();
                return;
            }
            Move::Step(by) => {
                self.at = self.at.saturating_add_signed(by).min(last);
                self.playing = false;
            }
            Move::To(at) => self.at = at.min(last),
            Move::NextTurn => self.at = self.film.turns().find(|turn| *turn > self.at).unwrap_or(last),
            Move::LastTurn => self.at = self.film.turns().rev().find(|turn| *turn < self.at).unwrap_or(0),
        }
        self.since = 0.0;
    }
}

/// How long to look at what `events` led to, in seconds.
fn beat(events: &[GameEventWire]) -> f32 {
    use GameEventWire as E;
    events
        .iter()
        .map(|event| match event {
            E::SpellCast { .. } | E::AbilityActivated { .. } | E::LoyaltyAbilityActivated { .. } => 1.4,
            E::DamageDealt { .. } | E::CreatureDied { .. } | E::PlayerLost { .. } => 1.2,
            _ => 0.8,
        })
        .fold(0.8, f32::max)
}

/// On to the next moment, once this one has had its time.
fn go_on(time: Res<Time>, mut replay: ResMut<Replay>, mut light: ResMut<LightMotion>) {
    if !replay.playing {
        return;
    }
    // Nothing on the screen may be moving in between, and the wait has to end
    // on time.
    light.ambient = true;
    let replay = replay.bypass_change_detection();
    replay.since += time.delta_secs();
    if replay.since * replay.speed >= beat(&replay.film.moments[replay.at].events) {
        replay.since = 0.0;
        if replay.at < replay.film.last() {
            replay.at += 1;
        }
        replay.playing = replay.at < replay.film.last();
    }
}

/// Put the moment on the table, if it isn't there.
fn show(
    mut replay: ResMut<Replay>,
    mut view: ResMut<CurrentView>,
    mut events: ResMut<LatestServerEvents>,
    mut log: ResMut<GameLog>,
    mut life: ResMut<LifeHistory>,
    mut takeback: ResMut<Takeback>,
) {
    if !events.0.is_empty() {
        events.0.clear();
    }
    let (at, hands) = (replay.at, replay.hands);
    if replay.shown == Some((at, hands)) {
        return;
    }
    let film = &replay.film;
    if at > 0 && replay.shown == Some((at - 1, hands)) {
        let moment = &film.moments[at];
        events.0.extend(moment.events.iter().cloned());
        moment.lines.iter().for_each(|line| log.push_line(line.clone()));
    } else {
        // The lines keep their numbers going, or the panel would take them
        // for the ones it has.
        log.entries.clear();
        life.samples.clear();
        for moment in &film.moments[..=at] {
            moment.lines.iter().for_each(|line| log.push_line(line.clone()));
            for &(seat, total) in &moment.life {
                life.record(seat, moment.turn, total);
            }
        }
        life.revision = life.revision.wrapping_add(1);
        takeback.heard.push(Heard::Moved);
    }
    view.0 = Some(film.view(at, hands));
    // What the panel draws changed too.
    replay.shown = Some((at, hands));
}

/// Leave the replay for where it was opened, or to play on from here.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    Close,
    PlayOn,
    /// To make a puzzle of it (`crate::boards`).
    SetUp,
}

pub(super) fn leave(
    how: Leave,
    replay: &Replay,
    commands: &mut Commands,
    pending: &mut PendingNetMode,
    lobby: &mut PendingLobbyServer,
    next: &mut NextState<AppState>,
) {
    match (how, &replay.back) {
        (Leave::PlayOn, _) => {
            let Some((state, seat)) = replay.film.state(replay.at) else { return };
            commands.insert_resource(PlayOn { state: state.clone(), seat });
            pending.0 = Some((NetMode::PlayOn, MatchFormat::default()));
            next.set(AppState::InGame);
        }
        (Leave::SetUp, _) => {
            let Some((state, seat)) = replay.film.state(replay.at) else { return };
            let (board, left_out) = crabomination::board::Board::of(state, seat);
            commands.insert_resource(crate::boards::Bench::from(board, &left_out));
            pending.0 = None;
            next.set(AppState::Board);
        }
        (Leave::Close, Back::Table(table)) => {
            lobby.0 = Some(table.clone());
            next.set(AppState::Lobby);
        }
        (Leave::Close, _) => {
            pending.0 = None;
            next.set(AppState::Menu);
        }
    }
}

/// However it is left (the Esc menu has a way too), it is over.
fn close(world: &mut World) {
    if let Some(replay) = world.remove_resource::<Replay>()
        && matches!(replay.back, Back::History)
        && world.resource::<PendingNetMode>().0.is_none()
        && *world.resource::<State<AppState>>().get() != AppState::Board
    {
        world.resource_mut::<HistoryOpen>().0 = true;
    }
    world.resource_mut::<Opening>().forget();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::film::tests::a_game;

    #[test]
    fn a_replay_goes_where_it_is_told() {
        let film = a_game();
        let (last, turns) = (film.last(), film.turns().collect::<Vec<_>>());
        assert!(turns.len() > 3 && last > turns.len());
        let mut replay = Replay::new(film, Back::Menu);
        assert!(replay.playing && replay.at == 0);
        replay.apply(Move::NextTurn);
        assert_eq!((replay.at, replay.playing), (turns[0], true), "turns go by while it plays");
        replay.apply(Move::NextTurn);
        replay.apply(Move::Step(1));
        assert_eq!((replay.at, replay.playing), (turns[1] + 1, false), "a step is to look at");
        replay.apply(Move::LastTurn);
        assert_eq!(replay.at, turns[1], "the start of this turn first");
        replay.apply(Move::LastTurn);
        replay.apply(Move::LastTurn);
        assert_eq!(replay.at, 0);
        replay.apply(Move::Step(-1));
        assert_eq!(replay.at, 0);
        replay.apply(Move::To(usize::MAX));
        replay.apply(Move::Step(1));
        replay.apply(Move::NextTurn);
        assert_eq!(replay.at, last);
        replay.apply(Move::Play);
        assert_eq!((replay.at, replay.playing), (0, true), "from the start again");
        for _ in SPEEDS {
            replay.apply(Move::Speed);
        }
        assert_eq!(replay.speed, 1.0);
    }

    /// The log, the life graph and the view are the same at a moment however
    /// it was come to.
    #[test]
    fn a_moment_is_the_same_from_either_side() {
        let mut app = App::new();
        app.init_resource::<CurrentView>()
            .init_resource::<LatestServerEvents>()
            .init_resource::<GameLog>()
            .init_resource::<LifeHistory>()
            .init_resource::<Takeback>()
            .insert_resource(Replay::new(a_game(), Back::Menu))
            .add_systems(Update, (show, crate::systems::game_ui::record_life_history).chain());
        let at = |app: &mut App, at: usize| {
            app.world_mut().resource_mut::<Replay>().at = at;
            app.update();
            let world = app.world_mut();
            let afresh = !std::mem::take(&mut world.resource_mut::<Takeback>().heard).is_empty();
            let log: Vec<String> = world.resource::<GameLog>().entries.iter().map(|e| e.text.clone()).collect();
            let life = world.resource::<LifeHistory>().samples.clone();
            let view = serde_json::to_string(&world.resource::<CurrentView>().0).unwrap();
            let heard = world.resource::<LatestServerEvents>().0.len();
            ((log, life, view), afresh, heard)
        };
        assert!(at(&mut app, 0).1);
        let mut played = Vec::new();
        for i in 1..60 {
            let (seen, afresh, heard) = at(&mut app, i);
            assert!(!afresh, "moment {i} follows the one before");
            assert_eq!(heard, app.world().resource::<Replay>().film.moments[i].events.len());
            played.push(seen);
        }
        for i in [40, 12, 59, 3] {
            let (seen, afresh, heard) = at(&mut app, i);
            assert!(afresh && heard == 0, "a jump isn't played");
            assert_eq!(seen, played[i - 1], "moment {i}");
        }
        // Every hand open, and nothing said twice.
        app.world_mut().resource_mut::<Replay>().hands = true;
        let ((log, ..), ..) = at(&mut app, 3);
        assert_eq!(log, played[2].0);
        let view = app.world().resource::<CurrentView>().0.clone().unwrap();
        assert!(view.read_only);
        let hidden = |p: &crabomination::net::PlayerView| {
            p.hand.iter().any(|c| matches!(c, crabomination::net::HandCardView::Hidden { .. }))
        };
        assert!(!view.players.iter().any(hidden));
    }
}
