//! Why a bot did what it did: what else it could have done, and how good it found each.
//!
//! A bot that searches plays each of its moves on many times, and takes the one it does
//! best with. What it found ([`heard`]) is kept with the game it found it in, for the last
//! of its moves ([`Notebook`]), and shown to who asks ([`ClientMsg::AskWhy`], answered
//! with [`ServerMsg::Why`]). Others go by rules of thumb and weigh nothing; then the moves
//! are weighed when somebody asks, as a player's own are ([`super::options`]).
//!
//! Under the same terms as a hint: where nobody can be told their best move, nobody is
//! told how a bot comes to its own. What its hand holds isn't told either.
//!
//! [`ClientMsg::AskWhy`]: crate::net::ClientMsg::AskWhy

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use crate::card::CardId;
use crate::game::{GameAction, GameState, StackItem};
use crate::net::{HandCardView, OptionView, ServerMsg, WhyView};

use super::hint;
use super::loops::{cards_in, is_nothing};
use super::options::{self, Scales};
use super::say::say;

/// So many moves are remembered.
const REMEMBERED: usize = 80;
/// As many of the others are shown beside what it did.
const SHOWN: usize = 4;
/// So little is no difference.
const CLOSE: f64 = 0.01;

/// What a search found of each move: how often it was played on, and the chance to win
/// that came of it.
pub type Arms = Vec<(GameAction, u32, f64)>;

thread_local! {
    /// What the search on this thread found, where somebody listens.
    static FOUND: RefCell<Option<Option<Arms>>> = const { RefCell::new(None) };
}

/// Hear what a search finds, until [`heard`].
pub(super) fn listen() {
    FOUND.with(|found| *found.borrow_mut() = Some(None));
}

/// What was found since [`listen`].
pub(super) fn heard() -> Option<Arms> {
    FOUND.with(|found| found.borrow_mut().take().flatten())
}

pub(super) fn listening() -> bool {
    FOUND.with(|found| found.borrow().is_some())
}

/// A search weighed `arms`.
pub(super) fn tell(arms: &Arms) {
    FOUND.with(|found| {
        if let Some(found) = found.borrow_mut().as_mut() {
            *found = Some(arms.clone());
        }
    });
}

/// Something a bot did.
#[derive(Clone)]
pub struct Entry {
    pub seat: usize,
    pub before: GameState,
    pub did: GameAction,
    /// What it found of its moves, if it looked.
    pub arms: Option<Arms>,
}

/// What the bots did lately.
#[derive(Default)]
pub struct Notebook {
    entries: VecDeque<(u64, Arc<Entry>)>,
    last: u64,
}

impl Notebook {
    /// Write down that `seat` does `did` in `before`, if it is something to ask about. The
    /// number it goes by.
    pub fn note(&mut self, before: &GameState, seat: usize, did: &GameAction, arms: Option<Arms>) -> Option<u64> {
        let several = arms.as_ref().is_some_and(|arms| arms.len() > 1);
        let worth = match did {
            GameAction::SubmitDecision(_) => several,
            action if is_nothing(action) => several,
            action => !super::undo::is_mana_activation(before, action),
        };
        if !worth {
            return None;
        }
        self.last += 1;
        if self.entries.len() == REMEMBERED {
            self.entries.pop_front();
        }
        self.entries.push_back((self.last, Arc::new(Entry { seat, before: before.clone(), did: did.clone(), arms })));
        Some(self.last)
    }

    /// The one that was written down last didn't come to pass.
    pub fn strike(&mut self, id: u64) {
        self.entries.retain(|(one, _)| *one != id);
    }

    fn get(&self, id: u64) -> Option<(Arc<Entry>, Option<u64>, Option<u64>)> {
        let at = self.entries.iter().position(|(one, _)| *one == id)?;
        let other = |at: Option<usize>| at.and_then(|at| self.entries.get(at)).map(|(id, _)| *id);
        Some((self.entries[at].1.clone(), other(at.checked_sub(1)), other(Some(at + 1))))
    }

    /// `asker` wants to know why number `id` was done. What there is to say comes as
    /// [`ServerMsg::Why`], in parts if it has yet to be found out.
    pub fn ask(&self, job: &mut Option<Asking>, id: u64, asker: usize, tx: &Sender<ServerMsg>) {
        *job = None;
        let Some((entry, earlier, later)) = self.get(id) else {
            let gone = WhyView { id, done: true, note: "That was too long ago to say.".into(), ..WhyView::default() };
            let _ = tx.send(ServerMsg::Why(gone));
            return;
        };
        let eyes = Eyes::of(&entry.before, asker);
        let view = WhyView { id, earlier, later, ..entry.view(&eyes) };
        if view.done {
            let _ = tx.send(ServerMsg::Why(view));
            return;
        }
        let _ = tx.send(ServerMsg::Why(view.clone()));
        let asking = Asking(Arc::new(AtomicBool::new(false)));
        let (stop, tx) = (asking.0.clone(), tx.clone());
        *job = Some(asking);
        options::aside(move |threads, time| {
            let scales = Scales { player: &|| options::player(&entry.before), threads, time };
            let tell = |options: &[options::Weighed], done: bool| {
                let options = eyes.tell(&entry, options.iter().map(|one| (one.action.clone(), f64::from(one.win), one.close, one.then.clone())).collect());
                let note = if done { "It goes by rules of thumb. These chances were worked out just now." } else { "" };
                let _ = tx.send(ServerMsg::Why(WhyView { options, done, note: note.into(), ..view.clone() }));
            };
            let found = options::weigh(&entry.before, entry.seat, Some(&entry.did), &scales, &stop, &mut |options| tell(options, false));
            match found {
                Some(options) => tell(&options, true),
                None if stop.load(Ordering::Relaxed) => {}
                None => {
                    let note = "There was nothing else to do.".to_string();
                    let _ = tx.send(ServerMsg::Why(WhyView { done: true, note, ..view }));
                }
            }
        });
    }
}

/// An answer being worked out: no more once it is dropped.
pub struct Asking(Arc<AtomicBool>);

impl Drop for Asking {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl Entry {
    /// What there is to say about it at once, without its number. Not `done`: it has yet
    /// to be found out.
    pub fn view(&self, eyes: &Eyes) -> WhyView {
        let options = match &self.arms {
            Some(arms) if arms.iter().filter(|(_, times, _)| *times > 0).count() > 1 => eyes.tell(self, ranked(arms, &self.did)),
            _ => Vec::new(),
        };
        let games: u32 = self.arms.iter().flatten().map(|(_, times, _)| *times).filter(|times| *times < u32::MAX).sum();
        let (done, note) = (!options.is_empty(), format!("It played on from here {games} times in its head."));
        WhyView {
            id: 0,
            seat: self.seat,
            turn: self.before.turn_number,
            did: eyes.say(self, &self.did),
            options,
            note: if done { note } else { String::new() },
            done,
            earlier: None,
            later: None,
        }
    }
}

/// The moves worth showing of what a search found, the best first, and what was done among
/// them. What it gave up on early it has no good number for.
fn ranked(arms: &Arms, did: &GameAction) -> Vec<(GameAction, f64, bool, Vec<String>)> {
    let most = arms.iter().map(|(_, times, _)| *times).filter(|times| *times < u32::MAX).max().unwrap_or(0);
    let mut told: Vec<&(GameAction, u32, f64)> = arms
        .iter()
        .filter(|(action, times, win)| win.is_finite() && *times > 0 && (times * 10 >= most || action == did))
        .collect();
    told.sort_by(|a, b| b.2.total_cmp(&a.2));
    let top = told.first().map_or(0.0, |one| one.2);
    told.into_iter().map(|(action, _, win)| (action.clone(), *win, top - win < CLOSE, Vec::new())).collect()
}

/// What somebody at the table can see of a game.
pub struct Eyes {
    /// `None`: all of it, when it is over.
    seat: Option<usize>,
    /// The cards of other hands that they know of.
    shown: Vec<CardId>,
}

impl Eyes {
    /// As `seat` sees `state`.
    pub fn of(state: &GameState, seat: usize) -> Eyes {
        let view = super::view::project(state, seat);
        let shown = view.players.iter().flat_map(|p| &p.hand).filter_map(|card| match card {
            HandCardView::Known(card) => Some(card.id),
            _ => None,
        });
        Eyes { seat: Some(seat), shown: shown.collect() }
    }

    /// As someone who looks back at the whole of it.
    pub fn open() -> Eyes {
        Eyes { seat: None, shown: Vec::new() }
    }

    fn sees(&self, state: &GameState, id: CardId) -> bool {
        let Some(seat) = self.seat else { return true };
        self.shown.contains(&id)
            || state.battlefield_find(id).is_some_and(|card| !card.face_down || card.controller == seat)
            || state.stack.iter().any(|item| matches!(item, StackItem::Spell { card, .. } if card.id == id && !card.face_down))
            || state.exile.iter().any(|card| card.id == id && !card.face_down)
            || state.players.iter().any(|p| p.graveyard.iter().chain(&p.command).any(|card| card.id == id))
    }

    /// `action`, a move of `entry`'s bot, in words for who looks.
    fn say(&self, entry: &Entry, action: &GameAction) -> String {
        // What it did with a card was seen, if it didn't hide it.
        let hidden = matches!(action, GameAction::CastFaceDown { .. } | GameAction::Foretell { .. } | GameAction::SubmitDecision(_));
        let played = (*action == entry.did && !hidden).then(|| hint::action_card(action)).flatten();
        let all_seen = cards_in(action).iter().all(|(_, id)| Some(*id) == played || self.sees(&entry.before, *id));
        if !all_seen {
            return match action {
                GameAction::SubmitDecision(_) => "choose something you can't see".into(),
                _ => "play a card you haven't seen".into(),
            };
        }
        // Nobody is the bot itself; who looks is "you".
        let looks = self.seat.unwrap_or(entry.seat);
        let itself = self.seat.is_none();
        say(&entry.before, looks, action).replace("yourself", if itself { "itself" } else { "you" })
    }

    /// The moves for the table: a few of the best, and what was done. Those that can't be
    /// told apart are one.
    fn tell(&self, entry: &Entry, moves: Vec<(GameAction, f64, bool, Vec<String>)>) -> Vec<OptionView> {
        let mut told: Vec<OptionView> = Vec::new();
        for (action, win, close, then) in moves {
            let (label, did) = (self.say(entry, &action), action == entry.did);
            if !did && (told.iter().any(|one| one.label == label) || told.iter().filter(|one| !one.hint).count() == SHOWN) {
                continue;
            }
            let card = hint::action_card(&action).filter(|id| did || self.sees(&entry.before, *id));
            told.push(OptionView { label, card, win: win as f32, close, hint: did, then });
        }
        told
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Board;
    use crate::game::Target;
    use crate::server::{Bot, MctsBot, MctsConfig};

    fn board(text: &str) -> GameState {
        let mut state = Board::read(text).unwrap().deal().unwrap();
        (state.players[0].name, state.players[1].name) = ("Robin".into(), "Bob".into());
        state
    }

    /// Bob's turn, with a Shock that wins and a card that Robin hasn't seen.
    fn bobs_turn() -> (GameState, CardId, CardId) {
        let mut state = board("You: 2 life\n1 Forest\nOpponent: 20 life\n4 Mountain");
        state.active_player_idx = 1;
        state.priority.player_with_priority = 1;
        let shock = state.add_card_to_hand(1, crate::catalog::shock());
        let other = state.add_card_to_hand(1, crate::catalog::gray_ogre());
        (state, shock, other)
    }

    fn cast(card_id: CardId, target: Option<Target>) -> GameAction {
        GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }
    }

    /// What a search found is what is told, and the rest of the hand stays a secret.
    #[test]
    fn a_search_says_what_it_found() {
        let (state, shock, _) = bobs_turn();
        let mut bot = MctsBot::new(MctsConfig { iterations: 64, ..MctsConfig::default() });
        listen();
        let did = bot.next_action(&state, 1).expect("it does something");
        let arms = heard();
        assert_eq!(did, cast(shock, Some(Target::Player(0))));
        assert!(!listening() && arms.as_ref().is_some_and(|arms| arms.len() > 1), "{arms:?}");
        let mut book = Notebook::default();
        assert_eq!(book.note(&state, 1, &GameAction::PassPriority, None), None, "a pass is nothing to ask about");
        let id = book.note(&state, 1, &did, arms).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        book.ask(&mut None, id, 0, &tx);
        let Ok(ServerMsg::Why(why)) = rx.recv() else { panic!("an answer") };
        assert!(why.done && why.did == "cast Shock on you" && why.seat == 1, "{why:?}");
        assert_eq!((why.earlier, why.later), (None, None));
        let chosen: Vec<&OptionView> = why.options.iter().filter(|one| one.hint).collect();
        assert!(chosen.len() == 1 && chosen[0].win > 0.9, "{why:?}");
        assert!(why.options.iter().all(|one| !one.label.contains("Gray Ogre")), "{why:?}");
        // Once it is over there are no secrets.
        let entry = Entry { seat: 1, before: state, did, arms: heard() };
        assert_eq!(entry.view(&Eyes::open()).did, "cast Shock on Robin");
        book.ask(&mut None, id + 1, 0, &tx);
        assert!(matches!(rx.recv(), Ok(ServerMsg::Why(view)) if view.done && view.note.contains("too long ago")));
    }

    /// One that weighed nothing has it weighed for it, and the hand is as secret then.
    #[test]
    fn one_without_a_search_is_looked_into() {
        let (state, shock, ogre) = bobs_turn();
        let mut book = Notebook::default();
        let first = book.note(&state, 1, &cast(shock, Some(Target::Player(1))), None).unwrap();
        let id = book.note(&state, 1, &cast(ogre, None), None).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut job = None;
        book.ask(&mut job, id, 0, &tx);
        let mut all: Vec<WhyView> = Vec::new();
        while all.last().is_none_or(|why| !why.done) {
            match rx.recv_timeout(std::time::Duration::from_secs(60)) {
                Ok(ServerMsg::Why(why)) => all.push(why),
                other => panic!("{other:?}"),
            }
        }
        let last = all.last().unwrap();
        assert!(!all[0].done && last.done && last.earlier == Some(first), "{last:?}");
        assert_eq!(last.did, "cast Gray Ogre");
        let chosen = last.options.iter().find(|one| one.hint).expect("what it did is there");
        let best = &last.options[0];
        assert!(!best.hint && best.label == "play a card you haven't seen" && best.win > chosen.win, "{last:?}");
    }
}
