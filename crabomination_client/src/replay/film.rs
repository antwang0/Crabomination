//! A finished game, as the table is to show it.

use crabomination::game::GameState;
use crabomination::net::{ClientView, GameEventWire, HandCardView};
#[cfg(not(target_arch = "wasm32"))]
use crabomination::server::film::Step;
use crabomination::server::film::{self, Packed};
use crabomination::server::{game_record, view::project_look_back};

use super::Source;
use crate::game::CardNames;
use crate::systems::game_ui::{LogLine, log_lines};
use crate::systems::win_swings::MIN_DROP;

pub struct Film {
    /// At least one.
    pub moments: Vec<Moment>,
    frames: Frames,
    /// The game went on, but this version of the client plays it differently
    /// from the one it was played in: what is shown stops short of that.
    pub cut: bool,
}

/// What the client makes of one step of the game as it goes by, for when it
/// is jumped past.
pub struct Moment {
    /// What led to it.
    pub events: Vec<GameEventWire>,
    pub lines: Vec<LogLine>,
    pub turn: u32,
    /// Every seat's life.
    pub life: Vec<(usize, i32)>,
    /// The value net's read of the viewer's chances.
    pub win: Option<f32>,
}

enum Frames {
    /// The game itself, and who played it here.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    States(Vec<GameState>, Option<usize>),
    /// What a client saw of it. With a seat, everyone's hand lies open in it,
    /// and that seat's is the one that who played it saw.
    Seen(Vec<Packed>, Option<usize>),
}

impl Film {
    pub fn of(source: Source) -> Result<Film, String> {
        let film = match source {
            #[cfg(not(target_arch = "wasm32"))]
            Source::File(path) => {
                let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
                if film::is_what_was_seen(name) {
                    let mut film = Film::new(Frames::Seen(Vec::new(), None));
                    let mut names = CardNames::default();
                    film::load(&path, |hands, step| {
                        if let Frames::Seen(_, open) = &mut film.frames {
                            *open = hands;
                        }
                        film.add_seen(step.events, step.frame, &mut names);
                    })?;
                    film
                } else {
                    // It reads the win chance off every step.
                    crate::menu::load_champion_once();
                    Film::of_record(&game_record::load(&path)?)
                }
            }
            #[cfg(target_arch = "wasm32")]
            Source::File(_) => return Err("a browser has no files".into()),
            Source::Seen(steps) => {
                let mut film = Film::new(Frames::Seen(Vec::new(), None));
                let mut names = CardNames::default();
                for step in steps.iter() {
                    film.add_seen(step.events.clone(), step.frame.view(), &mut names);
                }
                film
            }
        };
        if film.moments.is_empty() { Err("there is nothing in it".into()) } else { Ok(film) }
    }

    fn new(frames: Frames) -> Film {
        Film { moments: Vec::new(), frames, cut: false }
    }

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn of_record(rec: &game_record::Recording) -> Film {
        let seat = rec.human_seats.first().copied();
        let developed = film::develop(rec, |_, _| true);
        if let Some(why) = &developed.cut {
            eprintln!("replay: {why}");
        }
        let mut film = Film::new(Frames::States(Vec::new(), seat));
        film.cut = developed.cut.is_some();
        let mut names = CardNames::default();
        for step in developed.steps {
            film.add(step.events, &project_look_back(&step.frame, seat, false), &mut names);
            if let Frames::States(states, _) = &mut film.frames {
                states.push(step.frame);
            }
        }
        film
    }

    fn add_seen(&mut self, events: Vec<GameEventWire>, view: ClientView, names: &mut CardNames) {
        let Frames::Seen(_, open) = self.frames else { return };
        // The log says no more than the player knew.
        match open {
            Some(seat) => self.add(events, &hidden(view.clone(), seat), names),
            None => self.add(events, &view, names),
        }
        if let Frames::Seen(seen, _) = &mut self.frames {
            seen.push(Packed::new(view));
        }
    }

    fn add(&mut self, events: Vec<GameEventWire>, view: &ClientView, names: &mut CardNames) {
        names.learn(view);
        self.moments.push(Moment {
            lines: log_lines(&events, names, Some(view)),
            events,
            turn: view.turn,
            life: view.players.iter().map(|p| (p.seat, p.life)).collect(),
            win: view.win_estimate,
        });
    }

    /// The game at moment `at`, as its player saw it, or with every hand
    /// open where the film has them.
    pub fn view(&self, at: usize, hands: bool) -> ClientView {
        match &self.frames {
            Frames::States(states, seat) => {
                let (state, seat) = (&states[at], *seat);
                on_engine_stack(move || project_look_back(state, seat, hands))
            }
            Frames::Seen(seen, Some(seat)) if !hands => hidden(seen[at].view(), *seat),
            Frames::Seen(seen, _) => seen[at].view(),
        }
    }

    /// The game itself at moment `at`, and the seat to play it on from: not
    /// once it is over, or for that seat.
    pub fn state(&self, at: usize) -> Option<(&GameState, usize)> {
        let Frames::States(states, Some(seat)) = &self.frames else { return None };
        let state = &states[at];
        (!state.is_game_over() && state.players.get(*seat).is_some_and(|p| !p.eliminated)).then_some((state, *seat))
    }

    pub fn shows_hands(&self) -> bool {
        matches!(self.frames, Frames::States(..) | Frames::Seen(_, Some(_)))
    }

    /// Write it to `to`, for somebody else: as it looks, step by step, so that
    /// it looks the same in another version of the game. Where the hands can be
    /// seen here they can be there.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn share(&self, to: &std::path::Path) -> Result<(), String> {
        let hands = match &self.frames {
            Frames::States(_, seat) => Some(seat.unwrap_or(0)),
            Frames::Seen(_, open) => *open,
        };
        let steps = self.moments.iter().enumerate();
        let steps = steps.map(|(at, m)| Step { events: m.events.clone(), frame: Packed::new(self.view(at, true)) });
        film::write(to, hands, steps).map_err(|e| format!("{}: {e}", to.display()))
    }

    pub fn last(&self) -> usize {
        self.moments.len() - 1
    }

    /// The moments that begin a turn, in order.
    pub fn turns(&self) -> impl DoubleEndedIterator<Item = usize> {
        (1..self.moments.len()).filter(|&i| self.moments[i].turn > self.moments[i - 1].turn)
    }

    /// The `most` moments the viewer's chances fell furthest, in the order
    /// they came (`win_swings` lists them on the Game Over screen).
    pub fn turning_points(&self, most: usize) -> Vec<usize> {
        let fall = |i: &usize| Some(self.moments[i - 1].win? - self.moments[*i].win?);
        let mut falls: Vec<(usize, f32)> =
            (1..self.moments.len()).filter_map(|i| Some((i, fall(&i)?))).filter(|(_, fall)| *fall >= MIN_DROP).collect();
        falls.sort_by(|a, b| b.1.total_cmp(&a.1));
        falls.truncate(most);
        let mut at: Vec<usize> = falls.into_iter().map(|(i, _)| i).collect();
        at.sort_unstable();
        at
    }
}

/// `view`, where all hands lie open, as `seat` saw it.
fn hidden(mut view: ClientView, seat: usize) -> ClientView {
    for player in view.players.iter_mut().filter(|p| p.seat != seat) {
        player.hand.iter_mut().for_each(|card| *card = HandCardView::Hidden { id: card.id() });
    }
    view
}

/// Run `body` with the stack the engine wants, which the main thread's may
/// not be.
fn on_engine_stack<T: Send>(body: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(crabomination::server::ENGINE_STACK_BYTES)
            .spawn_scoped(scope, body)
            .expect("a thread to look at the game on")
            .join()
            .expect("the game can be looked at")
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crabomination::server::game_record::{Line, Recording};

    /// A bot match, as the player in seat 0 would have its film.
    pub fn a_game() -> Film {
        Film::of_record(&a_record())
    }

    fn a_record() -> Recording {
        on_engine_stack(|| {
            use crabomination::game::GameAction;
            use crabomination::server::{Bot, HeuristicBot, game_record::Outcome};
            let mut start = crabomination::cube::build_cube_state_seeded(3);
            start.start_mulligan_phase();
            let mut state = start.clone();
            let mut bots = [HeuristicBot::new(), HeuristicBot::new()];
            let mut lines = Vec::new();
            'game: while !state.is_game_over() {
                for (seat, bot) in bots.iter_mut().enumerate() {
                    let Some(action) = bot.next_action(&state, seat) else { continue };
                    let rng = state.rng.position();
                    let action: GameAction = action;
                    let outcome = Outcome::of(&state.perform_action(action.clone()));
                    lines.push(Line::Action { seat, rng, action, outcome });
                    continue 'game;
                }
                break;
            }
            Recording { players: Vec::new(), human_seats: vec![0], table: None, start, lines }
        })
    }

    /// What the client keeps of a match shows the same as the match's record,
    /// save what the player couldn't see.
    #[test]
    fn a_game_that_was_seen_shows_as_the_record_does() {
        let film = a_game();
        let mut reel = film::Reel::default();
        for (at, moment) in film.moments.iter().enumerate() {
            let view = film.view(at, false);
            reel.hear(moment.events.iter().cloned());
            reel.see(view.stack.len(), || Packed::new(view));
        }
        let seen = Film::of(Source::Seen(std::sync::Arc::new(reel.steps))).unwrap();
        assert_eq!(seen.moments.len(), film.moments.len());
        let text = |film: &Film| {
            let lines = film.moments.iter().flat_map(|m| &m.lines);
            lines.map(|line| format!("{line:?}")).collect::<Vec<_>>()
        };
        assert_eq!(text(&seen), text(&film));
        for at in [0, film.last() / 2, film.last()] {
            assert_eq!(
                serde_json::to_string(&seen.view(at, true)).unwrap(),
                serde_json::to_string(&film.view(at, false)).unwrap(),
                "moment {at}"
            );
        }
        assert!(!seen.shows_hands() && seen.state(0).is_none());

        // And so does the file of it for somebody else, with the hands where
        // there are any to see.
        let file = std::env::temp_dir().join(format!("crab-share-{}{}", std::process::id(), film::SHARED));
        for shared in [&film, &seen] {
            shared.share(&file).unwrap();
            let theirs = Film::of(Source::File(file.clone())).unwrap();
            assert_eq!(text(&theirs), text(&film));
            assert_eq!(theirs.shows_hands(), shared.shows_hands());
            let at = film.last() / 2;
            let json = |film: &Film| serde_json::to_string(&film.view(at, true)).unwrap();
            assert_eq!(json(&theirs), json(shared));
            let view = theirs.view(at, false);
            assert!(!view.players[1].hand.is_empty());
            assert!(view.players[1].hand.iter().all(|c| matches!(c, HandCardView::Hidden { .. })));
        }
        let _ = std::fs::remove_file(&file);
        assert!(film.shows_hands() && film.state(film.last() / 2).is_some());
        assert!(film.state(film.last()).is_none(), "there is nothing to play on from at the end");
    }

    #[test]
    fn the_turning_points_are_the_deepest_falls() {
        let mut film = a_game();
        for (moment, win) in film.moments.iter_mut().zip([0.5, 0.6, 0.3, 0.29, 0.5, 0.35, 0.8, 0.7, 0.1]) {
            moment.win = Some(win);
        }
        film.moments[9..].iter_mut().for_each(|m| m.win = None);
        assert_eq!(film.turning_points(3), [2, 5, 8]);
        assert_eq!(film.turning_points(2), [2, 8], "the deepest, as they came");
    }
}
