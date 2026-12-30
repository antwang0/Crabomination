//! "What would the bot do?" — a hint for a human seat.
//!
//! A seat sends [`ClientMsg::RequestHint`](crate::net::ClientMsg::RequestHint)
//! while it is the one to act; the match answers with
//! [`ServerMsg::Hint`](crate::net::ServerMsg::Hint): the action the hint bot
//! would take for that seat, named the way a take-back names it ("cast
//! Lightning Bolt"), and the card it is about, for the client to point at.
//!
//! The hint bot is whatever the host registers with [`set_hint_bot`] — the
//! client registers its own local pilot (the same search its bots play), so
//! a hint is as good as the opponent you are playing. A host that registers
//! none (the network server) answers that hints are off: a search per hint
//! would let one player spend the server's CPU at will.

use std::sync::OnceLock;

use crate::card::CardId;
use crate::game::{GameAction, GameState};
use crate::net::ServerMsg;

use super::Bot;

/// Builds the bot a hint asks, for the state it is asked in.
pub type HintBotFactory = fn(&GameState) -> Box<dyn Bot>;

static HINT_BOT: OnceLock<HintBotFactory> = OnceLock::new();

/// Register the bot hints ask. Once per process; a second call is ignored.
pub fn set_hint_bot(factory: HintBotFactory) {
    let _ = HINT_BOT.set(factory);
}

/// The seat that must act now: a pending decision's player, else the
/// priority holder.
fn to_act(state: &GameState) -> usize {
    state.pending_decision.as_ref().map_or(state.priority.player_with_priority, |pd| pd.acting_player())
}

/// The card an action is about, if it names one (its `card_id`, or a tuple
/// variant's bare id) — what the client pings on the board.
pub fn action_card(action: &GameAction) -> Option<CardId> {
    let json = serde_json::to_value(action).ok()?;
    let (_, fields) = json.as_object()?.iter().next()?;
    let id = match fields {
        serde_json::Value::Object(f) => f.get("card_id").or_else(|| f.get("attacker")).or_else(|| f.get("equipment"))?,
        number @ serde_json::Value::Number(_) => number,
        _ => return None,
    };
    serde_json::from_value(id.clone()).ok()
}

/// A take-back label ("played Forest", "declared attackers") as an
/// instruction ("play Forest", "declare attackers"): the label names a move
/// already made, a hint one to make.
pub fn imperative(label: &str) -> String {
    const VERBS: &[(&str, &str)] = &[
        ("acted with", "act with"),
        ("activated", "activate"),
        ("answered", "answer"),
        ("conceded", "concede"),
        ("crewed", "crew"),
        ("cycled", "cycle"),
        ("declared", "declare"),
        ("equipped", "equip"),
        ("foretold", "foretell"),
        ("passed", "pass"),
        ("played", "play"),
        ("plotted", "plot"),
        ("put", "put"),
        ("reconfigured", "reconfigure"),
        ("reinforced", "reinforce"),
        ("revealed", "reveal"),
        ("rolled", "roll"),
        ("saddled", "saddle"),
        ("suspended", "suspend"),
        ("turned", "turn"),
        ("unlocked", "unlock"),
    ];
    for (past, now) in VERBS {
        if let Some(rest) = label.strip_prefix(past)
            && (rest.is_empty() || rest.starts_with(' '))
        {
            return format!("{now}{rest}");
        }
    }
    label.to_string()
}

/// Whether this host answers hints at all (a hint bot is registered).
pub fn hints_enabled() -> bool {
    HINT_BOT.get().is_some()
}

/// A position's identity for hint caching: a hint computed for one stamp is
/// served for the same stamp only. Cheap fields that move with every action
/// (a stale-but-equal stamp just serves a hint the client also checks).
pub fn state_stamp(state: &GameState) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    state.turn_number.hash(&mut h);
    format!("{:?}", state.step).hash(&mut h);
    to_act(state).hash(&mut h);
    state.priority.consecutive_passes.hash(&mut h);
    state.stack.len().hash(&mut h);
    state.pending_decision.is_some().hash(&mut h);
    state.peek_next_id().hash(&mut h);
    state.battlefield.len().hash(&mut h);
    state.battlefield.iter().filter(|c| c.tapped).count().hash(&mut h);
    for p in &state.players {
        (p.life, p.hand.len(), p.library.len(), p.graveyard.len(), p.mana_pool.total()).hash(&mut h);
    }
    state.attacking().len().hash(&mut h);
    state.blockers_declared().hash(&mut h);
    h.finish()
}

/// What a hint job has to tell its seat, behind one lock so a subscription
/// and the job's end can't miss each other.
#[derive(Default)]
struct JobState {
    /// The seat asked (Hint key) — progress and the answer are sent.
    subscribed: bool,
    /// The latest progress message, replayed to a late subscriber.
    last: Option<ServerMsg>,
    /// The answer once the search ends.
    done: Option<ServerMsg>,
}

struct Shared {
    cancel: std::sync::atomic::AtomicBool,
    state: std::sync::Mutex<JobState>,
    tx: std::sync::mpsc::Sender<ServerMsg>,
}

/// A hint search running (or finished) for one seat and one position, on its
/// own thread: started when the seat comes to act (a prefetch, nobody
/// subscribed) or when it asks; `Q` then subscribes and gets the progress so
/// far, the rest as it comes, and the answer.
pub struct HintJob {
    stamp: u64,
    shared: std::sync::Arc<Shared>,
}

impl HintJob {
    fn cancel(&self) {
        self.shared.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Subscribe: send what there is now; the job sends the rest.
    fn subscribe(&self) {
        let mut st = self.shared.state.lock().unwrap();
        st.subscribed = true;
        if let Some(done) = st.done.clone() {
            let _ = self.shared.tx.send(done);
        } else if let Some(last) = st.last.clone() {
            let _ = self.shared.tx.send(last);
        }
    }
}

/// Whether the client prefetches hints (`CRAB_HINT_PREFETCH=0` turns it
/// off: the search runs while you think, on spare cores).
fn prefetch_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("CRAB_HINT_PREFETCH").is_none_or(|v| v != "0"))
}

fn spawn_job(state: &GameState, seat: usize, tx: std::sync::mpsc::Sender<ServerMsg>, subscribed: bool) -> HintJob {
    let shared = std::sync::Arc::new(Shared {
        cancel: std::sync::atomic::AtomicBool::new(false),
        state: std::sync::Mutex::new(JobState { subscribed, ..JobState::default() }),
        tx,
    });
    let stamp = state_stamp(state);
    let job = HintJob { stamp, shared: shared.clone() };
    let state = state.clone();
    let run = move || {
        let observer_shared = shared.clone();
        let label_state = state.clone();
        let observer: super::mcts::ProgressFn = Box::new(move |p: &super::mcts::SearchProgress| {
            if observer_shared.cancel.load(std::sync::atomic::Ordering::Relaxed) {
                return false;
            }
            let label = |a: &GameAction| imperative(&super::undo::action_label(&label_state, a));
            let msg = ServerMsg::HintProgress {
                label: label(&p.best),
                card: action_card(&p.best),
                win: p.best_mean as f32,
                runner_up: p.runner_up.as_ref().map(|(a, m)| (label(a), *m as f32)),
                done: p.done,
                budget: p.budget,
            };
            let mut st = observer_shared.state.lock().unwrap();
            if st.subscribed {
                let _ = observer_shared.tx.send(msg.clone());
            }
            st.last = Some(msg);
            true
        });
        let answer = super::mcts::with_progress(observer, || hint_for(&state, seat));
        if shared.cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let mut st = shared.state.lock().unwrap();
        if st.subscribed {
            let _ = shared.tx.send(answer.clone());
        }
        st.done = Some(answer);
    };
    if super::steps::stepping() {
        // No thread for it: the match waits, as the one who asked does.
        run();
        return job;
    }
    let spawned = std::thread::Builder::new().name("hint".into()).stack_size(super::ENGINE_STACK_BYTES).spawn(run);
    if spawned.is_err() {
        job.cancel();
    }
    job
}

/// Cancel every job whose position has moved on.
pub fn cancel_stale(jobs: &mut [Option<HintJob>], state: &GameState) {
    let now = state_stamp(state);
    for slot in jobs.iter_mut() {
        if slot.as_ref().is_some_and(|j| j.stamp != now)
            && let Some(j) = slot.take()
        {
            j.cancel();
        }
    }
}

/// Start a quiet search for each seat in `humans` that is to act and has
/// none for this position yet, so its Hint answers at once.
pub fn prefetch(
    jobs: &mut [Option<HintJob>],
    state: &GameState,
    humans: impl Fn(usize) -> bool,
    seat_tx: &[Option<std::sync::mpsc::Sender<ServerMsg>>],
) {
    if !hints_enabled() || !prefetch_on() || super::steps::stepping() || state.is_game_over() {
        return;
    }
    let seat = to_act(state);
    if seat >= jobs.len() || !humans(seat) || jobs[seat].is_some() {
        return;
    }
    if let Some(tx) = seat_tx.get(seat).and_then(Option::as_ref) {
        jobs[seat] = Some(spawn_job(state, seat, tx.clone(), false));
    }
}

/// A seat pressed Hint: join the job for this position, or start one.
pub fn request(
    jobs: &mut [Option<HintJob>],
    state: &GameState,
    seat: usize,
    seat_tx: &[Option<std::sync::mpsc::Sender<ServerMsg>>],
) {
    let Some(tx) = seat_tx.get(seat).and_then(Option::as_ref) else { return };
    // Refusals (not your move, hints off, game over) answer at once.
    if !hints_enabled() || state.is_game_over() || to_act(state) != seat || seat >= jobs.len() {
        let _ = tx.send(hint_for(state, seat));
        return;
    }
    let now = state_stamp(state);
    match jobs[seat].as_ref() {
        Some(j) if j.stamp == now => j.subscribe(),
        _ => {
            if let Some(old) = jobs[seat].take() {
                old.cancel();
            }
            jobs[seat] = Some(spawn_job(state, seat, tx.clone(), true));
        }
    }
}

/// The hint for `seat` in `state`.
pub fn hint_for(state: &GameState, seat: usize) -> ServerMsg {
    let none = |note: &str| ServerMsg::Hint { label: None, card: None, note: note.to_string() };
    let Some(factory) = HINT_BOT.get() else { return none("hints are off on this server") };
    if state.is_game_over() {
        return none("the game is over");
    }
    if to_act(state) != seat {
        return none("it isn't your move");
    }
    let mut bot = factory(state);
    match bot.next_action(state, seat) {
        Some(action) => ServerMsg::Hint {
            label: Some(imperative(&super::undo::action_label(state, &action))),
            card: action_card(&action),
            note: String::new(),
        },
        None => none("the bot has nothing to suggest"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_reads_as_an_instruction() {
        assert_eq!(imperative("played Forest"), "play Forest");
        assert_eq!(imperative("declared attackers"), "declare attackers");
        assert_eq!(imperative("cast Lightning Bolt"), "cast Lightning Bolt");
        assert_eq!(imperative("passed priority"), "pass priority");
        assert_eq!(imperative("puttering"), "puttering", "only a whole word");
    }

    #[test]
    fn an_action_names_its_card() {
        let id = CardId(42);
        assert_eq!(action_card(&GameAction::PlayLand(id)), Some(id));
        let cast = GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(action_card(&cast), Some(id));
        assert_eq!(action_card(&GameAction::PassPriority), None);
    }
}
