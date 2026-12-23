//! What this client saw of a match, kept as it goes by, for a match that has
//! no record of its own (`server::game_record`): one on a server, or one of
//! bots alone. What the server hid stays hidden in it.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

use bevy::prelude::*;
use crabomination::net::{ClientView, GameEventWire};
use crabomination::server::film::{Packed, Reel, Step, new_file_name};

use super::Source;
use crate::menu::LatestSnapshot;

/// The match being played.
#[derive(Resource, Default)]
pub struct Seen {
    reel: Reel<Packed>,
    /// What History calls it, once it is there, and how much of it is kept.
    name: Option<String>,
    kept: usize,
}

impl Seen {
    pub fn mark(&mut self, undo_point: u64) {
        self.reel.mark(undo_point);
    }

    pub fn take_back(&mut self, undo_point: u64) {
        self.reel.take_back(undo_point);
    }

    pub fn hear(&mut self, events: &[GameEventWire]) {
        self.reel.hear(events.iter().cloned());
    }

    pub fn see(&mut self, view: &ClientView) {
        self.reel.see(view.stack.len(), || Packed::new(view.clone()));
    }

    /// Keep the match, which goes in History now: the name to find it by.
    /// It may go on without the player.
    pub fn keep(&mut self, shelf: &mut Shelf) -> Option<String> {
        // One look at the table is no game.
        if self.reel.steps.len() < 2 {
            return None;
        }
        let name = self.name.get_or_insert_with(new_file_name).clone();
        self.keep_up(shelf);
        Some(name)
    }

    /// Keep what a match that is in History went on to.
    pub fn keep_up(&mut self, shelf: &mut Shelf) {
        if let Some(name) = &self.name
            && self.reel.steps.len() != self.kept
        {
            self.kept = self.reel.steps.len();
            shelf.put(name, Arc::new(self.reel.steps.clone()));
        }
    }
}

/// The matches of this sitting that [`Seen::keep`] kept. They are on disk too
/// (`storage::games`), where there is one, and stay in History as long as
/// they are there.
#[derive(Resource, Default)]
pub struct Shelf(VecDeque<(String, Arc<Vec<Step<Packed>>>)>);

/// How many it holds: a long one is several megabytes.
const SHELF: usize = 4;

/// How many of them are kept on disk.
#[cfg(not(target_arch = "wasm32"))]
const ON_DISK: usize = 100;

impl Shelf {
    fn put(&mut self, name: &str, steps: Arc<Vec<Step<Packed>>>) {
        self.0.retain(|(other, _)| other != name);
        self.0.push_back((name.to_string(), steps.clone()));
        if self.0.len() > SHELF {
            self.0.pop_front();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = crate::storage::games() {
            let name = name.to_string();
            std::thread::spawn(move || {
                if let Err(e) = crabomination::server::film::save(&dir, &name, &steps, ON_DISK) {
                    eprintln!("replay: {name} is not kept: {e}");
                }
            });
        }
    }

    /// The game History calls `name`, if it can still be shown.
    pub fn find(&self, name: &str) -> Option<Source> {
        if let Some((_, steps)) = self.0.iter().find(|(other, _)| other == name) {
            return Some(Source::Seen(steps.clone()));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = crate::storage::games().map(|dir| dir.join(name)).filter(|path| path.exists()) {
            return Some(Source::File(path));
        }
        None
    }
}

/// The record of the match being played, if it has one.
pub fn record(snapshot: Option<&LatestSnapshot>) -> Option<PathBuf> {
    snapshot?.0.lock().ok()?.record.clone()
}

/// What History calls the match that `record` is the record of.
pub fn name_of(record: &std::path::Path) -> String {
    #[cfg(not(target_arch = "wasm32"))]
    if let (Some(dir), Some(name)) = (record.parent(), record.file_name())
        && crate::storage::games().as_deref() == Some(dir)
    {
        return name.to_string_lossy().into_owned();
    }
    // `CRAB_GAME_RECORD_DIR` keeps them elsewhere.
    record.to_string_lossy().into_owned()
}

/// The match being played, as far as it has come.
pub fn this_match(seen: &Seen, snapshot: Option<&LatestSnapshot>) -> Option<Source> {
    record(snapshot).map(Source::File).or_else(|| {
        (seen.reel.steps.len() > 1).then(|| Source::Seen(Arc::new(seen.reel.steps.clone())))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net_plugin::{NetInbox, init_poll_resources, poll_net};
    use crate::replay::film::{Film, tests::a_game};
    use bevy::ecs::system::RunSystemOnce;
    use crabomination::net::ServerMsg;
    use std::sync::Mutex;
    use std::sync::mpsc::channel;

    /// A client told of `film` up to moment `to` as a server would tell it,
    /// with a stretch from moment 5 on taken back once.
    fn told(film: &Film, to: usize) -> World {
        let update = |at: usize| ServerMsg::Update {
            events: film.moments[at].events.clone(),
            view: Box::new(film.view(at, false)),
        };
        let (tx, rx) = channel();
        tx.send(ServerMsg::View(Box::new(film.view(0, false)))).unwrap();
        (1..5).for_each(|at| tx.send(update(at)).unwrap());
        tx.send(ServerMsg::UndoMark { id: 1 }).unwrap();
        (5..9).for_each(|at| tx.send(update(at)).unwrap());
        tx.send(ServerMsg::Rewound { by: 0, label: "that".into(), to: 1, saw: vec![] }).unwrap();
        (5..=to).for_each(|at| tx.send(update(at)).unwrap());
        let mut world = World::new();
        world.insert_resource(NetInbox(Mutex::new(rx)));
        init_poll_resources(&mut world);
        for _ in 0..to + 20 {
            world.run_system_once(poll_net).unwrap();
        }
        world
    }

    fn turns(film: &Film) -> Vec<(u32, usize)> {
        film.moments.iter().map(|m| (m.turn, m.events.len())).collect()
    }

    #[test]
    fn a_match_that_goes_by_is_kept_as_it_went() {
        let film = a_game();
        let mut world = told(&film, 30);
        let mut shelf = Shelf::default();
        let mut seen = world.resource_mut::<Seen>();
        let shown = Film::of(this_match(&seen, None).unwrap()).unwrap();
        assert_eq!(turns(&shown), turns(&film)[..=30], "what was taken back is not in it");
        // In History, and found there by its name.
        let name = seen.keep(&mut shelf).unwrap();
        assert!(matches!(shelf.find(&name), Some(Source::Seen(steps)) if steps.len() == 31));
        // The rest of the table played on.
        seen.hear(&film.moments[31].events);
        seen.see(&film.view(31, false));
        seen.keep_up(&mut shelf);
        assert_eq!(seen.keep(&mut shelf).as_ref(), Some(&name), "still the same game");
        assert!(matches!(shelf.find(&name), Some(Source::Seen(steps)) if steps.len() == 32));
        assert_eq!(shelf.0.len(), 1);
        assert!(shelf.find("seen-another").is_none());
    }

    #[test]
    fn a_match_with_a_record_is_not_kept_twice() {
        let film = a_game();
        let sink = LatestSnapshot::default();
        let path = crate::storage::games().unwrap().join("game-1.jsonl");
        sink.0.lock().unwrap().record = Some(path.clone());
        assert!(matches!(this_match(&Seen::default(), Some(&sink)), Some(Source::File(there)) if there == path));
        assert_eq!(name_of(&path), "game-1.jsonl");
        assert_eq!(name_of(std::path::Path::new("/elsewhere/game-1.jsonl")), "/elsewhere/game-1.jsonl");
        // And its messages go by unkept.
        let (tx, rx) = channel();
        tx.send(ServerMsg::View(Box::new(film.view(0, false)))).unwrap();
        let mut world = World::new();
        world.insert_resource(NetInbox(Mutex::new(rx)));
        init_poll_resources(&mut world);
        world.insert_resource(sink);
        world.run_system_once(poll_net).unwrap();
        assert!(world.resource::<Seen>().reel.steps.is_empty());
        assert!(this_match(world.resource::<Seen>(), None).is_none(), "nothing to show");
    }
}
