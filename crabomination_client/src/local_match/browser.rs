//! A [`LocalMatch`] in a browser: the engine in a worker of its own
//! (`web/match.js`), so that a bot can think while the table moves.
//!
//! The worker is this same program. It has no window, and plays the match it
//! was started with ([`play`]) instead of opening the game. What the two say to
//! each other is what a server and its client would, in JSON.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use bevy::prelude::*;
use crabomination::net::{ClientMsg, ServerMsg};
use crabomination::server::film::worth_seeing;
use crabomination::server::steps::{Step, SteppedMatch};
use crabomination::server::{ClientChannel, MatchOptions, SeatOccupant, seat_pair};
use serde::{Deserialize, Serialize};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{DedicatedWorkerGlobalScope, MessageEvent, Worker, WorkerOptions, WorkerType};

use super::{Bots, LocalMatch, nets};
use crate::net_plugin::{NetInbox, NetOutbox};
use crate::systems::watching::{AHEAD, WatchPace};

/// What the page tells the worker once the match has begun.
#[derive(Serialize, Deserialize)]
enum Word {
    Say(Box<ClientMsg>),
    /// So many more things may happen before those who watch have seen the
    /// last ones.
    Ahead(u32),
}

// ── The page's half ──────────────────────────────────────────────────────────

/// The worker a match is played in. It stops when this is dropped.
pub(crate) struct MatchWorker {
    worker: Worker,
    out_rx: mpsc::Receiver<ClientMsg>,
    /// How much was heard from it.
    heard: Rc<Cell<u32>>,
    /// The match is over, or broke.
    over: Rc<Cell<bool>>,
    /// What it was last told of [`WatchPace`], and what had been heard then.
    told: Cell<(u32, u32)>,
    _onmessage: Closure<dyn FnMut(MessageEvent)>,
    _onerror: Closure<dyn FnMut(JsValue)>,
}

impl Drop for MatchWorker {
    fn drop(&mut self) {
        self.worker.set_onmessage(None);
        self.worker.set_onerror(None);
        self.worker.terminate();
    }
}

/// Start `game`, with the player at the table.
pub(crate) fn start(world: &mut World, game: LocalMatch) {
    crate::scryfall::want_match_art(&game.state);
    if game.seat.is_none() {
        world.insert_resource(WatchPace::default());
    }
    let (tx, out_rx) = mpsc::channel();
    let (in_tx, rx) = mpsc::channel();
    match engage(&game, out_rx, in_tx) {
        Ok(worker) => world.insert_non_send(worker),
        // The match ends as it begins, and the screen says so.
        Err(e) => error!("no worker to play the match in: {e:?}"),
    }
    world.insert_resource(NetOutbox::new(tx));
    world.insert_resource(NetInbox(std::sync::Mutex::new(rx)));
}

fn engage(
    game: &LocalMatch,
    out_rx: mpsc::Receiver<ClientMsg>,
    in_tx: mpsc::Sender<ServerMsg>,
) -> Result<MatchWorker, JsValue> {
    let said = serde_json::to_string(game).map_err(|e| e.to_string())?;
    let options = WorkerOptions::new();
    options.set_type(WorkerType::Module);
    let worker = Worker::new_with_options("match.js", &options)?;
    let (heard, over) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(false)));

    let onmessage = {
        let (heard, over) = (Rc::clone(&heard), Rc::clone(&over));
        Closure::<dyn FnMut(MessageEvent)>::new(move |ev: MessageEvent| {
            let Some(text) = ev.data().as_string() else {
                over.set(true);
                return;
            };
            match serde_json::from_str::<ServerMsg>(&text) {
                Ok(msg) => {
                    crate::systems::attention::heard(&msg);
                    heard.set(heard.get() + 1);
                    let _ = in_tx.send(msg);
                }
                Err(e) => error!("the match said something strange: {e}"),
            }
        })
    };
    let onerror = {
        let over = Rc::clone(&over);
        Closure::<dyn FnMut(JsValue)>::new(move |_| over.set(true))
    };
    worker.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
    worker.set_onerror(Some(onerror.as_ref().unchecked_ref()));

    let nets: js_sys::Array = nets(game.state.players.len(), game.bots).into_iter().map(JsValue::from).collect();
    let opening = js_sys::Object::new();
    // The page compiled this program once (`web/index.html`).
    let program = js_sys::Reflect::get(&js_sys::global(), &"program".into())?;
    js_sys::Reflect::set(&opening, &"program".into(), &program)?;
    js_sys::Reflect::set(&opening, &"nets".into(), &nets)?;
    js_sys::Reflect::set(&opening, &"game".into(), &said.into())?;
    worker.post_message(&opening)?;
    let told = Cell::new((AHEAD, 0));
    Ok(MatchWorker { worker, out_rx, heard, over, told, _onmessage: onmessage, _onerror: onerror })
}

/// Bevy system: pass on what the player does, and how far the watched match
/// may go. Once it is over the worker goes, and the inbox with it, as a match's
/// thread does.
pub(crate) fn pump_match(world: &mut World) {
    let pace = world.get_resource::<WatchPace>().map(WatchPace::left);
    let Some(playing) = world.get_non_send::<MatchWorker>() else { return };
    let tell = |word: &Word| {
        if let Ok(said) = serde_json::to_string(word) {
            let _ = playing.worker.post_message(&said.into());
        }
    };
    while let Ok(msg) = playing.out_rx.try_recv() {
        tell(&Word::Say(Box::new(msg)));
    }
    if let Some(left) = pace {
        // Again after each thing heard, though the number be the same: the
        // match has used some of the last one.
        let now = (left, playing.heard.get());
        if playing.told.replace(now) != now {
            tell(&Word::Ahead(left));
        }
    }
    if playing.over.get() {
        world.remove_non_send::<MatchWorker>();
    }
}

// ── The worker's half ────────────────────────────────────────────────────────

/// The match, and when it goes on.
struct Table {
    game: Option<SteppedMatch>,
    tx: mpsc::Sender<ClientMsg>,
    rx: mpsc::Receiver<ServerMsg>,
    /// [`Word::Ahead`], if it is watched.
    ahead: Option<u32>,
    /// It is as far ahead as it may be.
    held: bool,
    /// Between two things that can be seen.
    pace: Duration,
    /// It goes on when this runs out,
    timer: Option<i32>,
    /// with a move of its own, rather than because it has waited long enough.
    moves: bool,
    wake: Closure<dyn FnMut()>,
}

fn scope() -> DedicatedWorkerGlobalScope {
    js_sys::global().unchecked_into()
}

/// `main` for the worker: play the match `web/match.js` was handed.
pub(crate) fn play() {
    std::panic::set_hook(Box::new(|panic| web_sys::console::error_1(&panic.to_string().into())));
    crabomination::server::hint::set_hint_bot(crate::menu::hint_bot);
    let given = |name: &str| js_sys::Reflect::get(&js_sys::global(), &name.into()).unwrap_or(JsValue::NULL);
    for file in js_sys::Array::from(&given("files")).iter().map(|file| js_sys::Array::from(&file)) {
        if let (Some(path), Ok(bytes)) = (file.get(0).as_string(), file.get(1).dyn_into::<js_sys::Uint8Array>()) {
            crabomination::server::net_eval::provide(path, bytes.to_vec());
        }
    }
    let said = given("game").as_string().unwrap_or_default();
    let LocalMatch { state, seat, bots } = serde_json::from_str(&said).expect("the page describes a match");

    let (server_seat, ClientChannel { tx, rx }) = seat_pair();
    let seats = state.players.len();
    let mut human = Some(server_seat);
    let sit = |i: usize| match human.take_if(|_| Some(i) == seat) {
        Some(human) => SeatOccupant::Human(human),
        None => SeatOccupant::Bot(bots.bot(seats)),
    };
    let occupants = (0..seats).map(sit).collect();
    let options = MatchOptions { chess_clock: state.house.clock(), ..Default::default() };
    let game = SteppedMatch::new(state, occupants, human.into_iter().collect(), options);

    let table: Rc<RefCell<Option<Table>>> = Rc::default();
    let wake = {
        let table = Rc::clone(&table);
        Closure::<dyn FnMut()>::new(move || {
            if let Some(table) = table.borrow_mut().as_mut() {
                table.timer = None;
                table.go_on();
            }
        })
    };
    let hear = {
        let table = Rc::clone(&table);
        Closure::<dyn FnMut(MessageEvent)>::new(move |ev: MessageEvent| {
            let word = ev.data().as_string().and_then(|text| serde_json::from_str(&text).ok());
            if let (Some(table), Some(word)) = (table.borrow_mut().as_mut(), word) {
                table.hear(word);
            }
        })
    };
    let pace = match bots {
        Bots::Practice(_) => crate::lesson::table::PAUSE,
        Bots::Local { .. } => Duration::ZERO,
    };
    let ahead = seat.is_none().then_some(AHEAD);
    let mut new = Table { game: Some(game), tx, rx, ahead, held: false, pace, timer: None, moves: false, wake };
    new.go_on();
    *table.borrow_mut() = Some(new);
    scope().set_onmessage(Some(hear.as_ref().unchecked_ref()));
    // As long as the worker is.
    hear.forget();
}

impl Table {
    fn hear(&mut self, word: Word) {
        // While something is still to come, it is heard along with that.
        let mut now = false;
        match word {
            Word::Say(msg) => {
                let _ = self.tx.send(*msg);
                now = !self.held && !(self.moves && self.timer.is_some());
            }
            Word::Ahead(left) => {
                self.ahead = Some(left);
                if left > 0 && std::mem::take(&mut self.held) {
                    now = true;
                }
            }
        }
        if now {
            self.go_on();
        }
    }

    fn go_on(&mut self) {
        if let Some(timer) = self.timer.take() {
            scope().clear_timeout_with_handle(timer);
        }
        let Some(game) = &mut self.game else { return };
        let step = game.step();
        let mut shows = false;
        while let Ok(msg) = self.rx.try_recv() {
            shows |= matches!(&msg, ServerMsg::Update { events, .. } if events.iter().any(worth_seeing));
            if let Ok(said) = serde_json::to_string(&msg) {
                let _ = scope().post_message(&said.into());
            }
        }
        self.moves = matches!(step, Step::Moved);
        match step {
            Step::Over(_) => {
                self.game = None;
                let _ = scope().post_message(&JsValue::NULL);
            }
            Step::Moved => {
                if let Some(left) = &mut self.ahead {
                    *left = left.saturating_sub(1);
                    if *left == 0 {
                        self.held = true;
                        return;
                    }
                }
                self.sleep(if shows { self.pace } else { Duration::ZERO });
            }
            Step::Waits(Some(wait)) => self.sleep(wait),
            Step::Waits(None) => {}
        }
    }

    fn sleep(&mut self, wait: Duration) {
        let wait = wait.as_millis().min(60_000) as i32;
        self.timer = scope().set_timeout_with_callback_and_timeout_and_arguments_0(self.wake.as_ref().unchecked_ref(), wait).ok();
    }
}
