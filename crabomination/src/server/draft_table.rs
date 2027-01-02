//! A draft at a lobby's table ([`TableSettings::draft`]): everyone there picks
//! from the same packs at once, in a pod of eight that bots fill up, builds a
//! deck of their picks, and plays it, as often as the table likes. Or a Sealed
//! one ([`LobbyFormat::Sealed`]): everyone opens six packs of their own, and it
//! goes on from there. Of a Commander draft ([`crate::command_draft`]) the decks have
//! someone to lead them.
//!
//! This is the cards; the seats, who is in them and what they are told are the
//! lobby's (`server::lobby`).
//!
//! [`TableSettings::draft`]: crate::net::TableSettings::draft

use std::sync::Arc;
use std::thread::JoinHandle;
use web_time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};

use crate::card::CardDefinition;
use crate::cube::{CardFactory, card_def};
use crate::deck_helper::finish_deck;
use crate::turn_draft::{TurnDraft, SavedTurns};
use crate::command_draft;
use crate::draft::{DraftPod, DraftPool, POD_SIZE, PickAction, SavedPod, bot_pick, is_free_land};
use crate::format::CommanderKind;
use crate::fra_mode::SealedSet;
use crate::net::{DraftView, LobbyFormat, TableSettings};
use crate::own_cube::OwnCube;
use crate::selfplay::{SEALED_PACKS, draft_deck_build, sealed_pool_of};
use crate::series::Deck;

/// How long a pick waits for a player who has dropped. After that a bot picks
/// for them until they are back.
pub(super) const DROPPED_PICK: Duration = Duration::from_secs(30);

/// What a player did in the last moment of the time for the decks is still on
/// its way for so long.
const LATE_MAIL: Duration = Duration::from_secs(2);

/// The least time there is for the decks once a player is back at a table that
/// had nobody, or the host has set another limit.
const LAST_CALL: Duration = Duration::from_secs(60);

/// What a table of `format` drafts from, if it can: its own `cube` rather than
/// the game's, or the packs of the set its `settings` name.
fn pool(format: LobbyFormat, cube: Option<&OwnCube>, settings: TableSettings) -> Option<DraftPool> {
    let set = settings.set;
    match format {
        LobbyFormat::Cube if cube.is_some() => Some(DraftPool::Own),
        LobbyFormat::Cube => Some(DraftPool::Cube),
        LobbyFormat::Sos => Some(DraftPool::Sos),
        LobbyFormat::Sealed => Some(set.draft_pool()),
        LobbyFormat::Commander if settings.kind == CommanderKind::Draft => {
            Some(DraftPool::Command(command_draft::set(set.code())))
        }
        LobbyFormat::Constructed | LobbyFormat::Commander | LobbyFormat::Jumpstart | LobbyFormat::Momir => None,
    }
}

/// Whether a table of `format` can draft, and doesn't have to.
pub(super) fn drafts(format: LobbyFormat) -> bool {
    pool(format, None, TableSettings::default()).is_some()
}

/// The cards in the packs of `pool` at a table with these `settings`.
fn cards(pool: DraftPool, cube: Option<&OwnCube>, settings: TableSettings) -> Vec<CardFactory> {
    let mut cards = cube.map_or_else(|| pool.factories(), |cube| cube.cards.clone());
    // The packs of a set are its own.
    if settings.no_universes_beyond && !matches!(pool, DraftPool::Set(_) | DraftPool::Command(_)) {
        cards.retain(|f| !crate::is_universes_beyond(card_def(*f).name));
    }
    cards
}

/// How far a table's draft has come, or its Sealed pools.
pub(super) enum TableDraft {
    Picking(Picking),
    Opening(Opening),
    Built(Built),
}

/// A [`TableDraft`] as it is written down.
#[derive(Serialize, Deserialize)]
pub(super) enum Saved {
    Picking {
        pod: SavedPod,
        taking: Vec<Option<usize>>,
        #[serde(default)]
        also: Vec<Option<usize>>,
    },
    /// Its players take turns.
    Turns(SavedTurns),
    /// Nobody has seen these packs, so others will do.
    Opening,
    Built(SavedDecks),
}

impl TableDraft {
    /// To write down, for a server that picks the table up again
    /// ([`Self::restore`]), `kept` if the table is one for another day. `None` if what was
    /// written before is to stay.
    pub(super) fn save(&self, now: Instant, kept: bool) -> Option<Saved> {
        Some(match self {
            Self::Picking(draft) => match &draft.cards {
                Cards::Pod(pod) => {
                    Saved::Picking { pod: pod.save(), taking: draft.taking.clone(), also: draft.also.clone() }
                }
                Cards::Turns(turns) => Saved::Turns(turns.save()),
            },
            Self::Opening(_) => Saved::Opening,
            Self::Built(built) => Saved::Built(built.save(now, kept)?),
        })
    }

    /// The draft as it was `saved`, at a table of `format` with this `cube`, these
    /// `settings` and so many `seats`. `None` if this version of the game
    /// doesn't have all of its cards.
    pub(super) fn restore(
        saved: &Saved,
        format: LobbyFormat,
        cube: Option<&OwnCube>,
        settings: TableSettings,
        seats: usize,
        now: Instant,
    ) -> Option<Self> {
        Some(match saved {
            Saved::Picking { pod, taking, also } => {
                let pool = pool(format, cube, settings)?;
                let pod = DraftPod::restore(pool, cards(pool, cube, settings), pod).filter(|_| taking.len() == seats)?;
                let mut also = also.clone();
                also.resize(seats, None);
                Self::Picking(Picking::of(Cards::Pod(pod), taking.clone(), also, now))
            }
            Saved::Turns(turns) => {
                let turns = TurnDraft::restore(turns).filter(|draft| draft.picks.len() == seats)?;
                Self::Picking(Picking::of(Cards::Turns(turns), vec![None; seats], vec![None; seats], now))
            }
            Saved::Opening => Self::Opening(Opening::new(settings.set, seats)),
            Saved::Built(built) => {
                let led = is_led(format, settings);
                Self::Built(Built::restore(built, led, now).filter(|b| b.decks.len() == seats)?)
            }
        })
    }

    /// The first player is back at `now`, after nobody was there: they have
    /// their time for what there is to do.
    pub(super) fn wait_for_player(&mut self, now: Instant) {
        match self {
            Self::Picking(draft) => draft.since = now,
            Self::Opening(_) => {}
            Self::Built(built) => built.wait_for_player(now),
        }
    }

    /// Nobody's time runs from `now` on: not that for the decks, and the lobby sees to
    /// that for a pick.
    pub(super) fn pause(&mut self, now: Instant) {
        if let Self::Built(built) = self {
            built.pause(now);
        }
    }

    /// It does again.
    pub(super) fn go_on(&mut self, now: Instant) {
        match self {
            Self::Picking(draft) => draft.since = now,
            Self::Opening(_) => {}
            Self::Built(built) => built.go_on(now),
        }
    }
}

/// A deck for each seat of the table, in the making. A thread each, because the
/// deck net takes its time, seconds in a debug build, and the lobby thread has
/// the other tables to see to.
struct Making(Vec<JoinHandle<Deck>>);

impl Making {
    /// `makes`: how each seat's is made.
    fn of<F: FnOnce() -> Deck + Send + 'static>(makes: impl Iterator<Item = F>) -> Self {
        let start = |make: F| {
            let thread = std::thread::Builder::new().name("table-deck".into()).stack_size(super::ENGINE_STACK_BYTES);
            thread.spawn(make).expect("spawn a thread to build a deck")
        };
        Self(makes.map(start).collect())
    }

    /// The decks, once they are all done.
    fn done(&mut self) -> Option<Vec<Deck>> {
        if !self.0.iter().all(JoinHandle::is_finished) {
            return None;
        }
        Some(self.0.drain(..).map(|deck| deck.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect())
    }
}

/// Everyone opens the packs of their Sealed pool, and a bot builds a deck of
/// each, for the seats that need one.
pub(super) struct Opening(Making);

impl Opening {
    pub(super) fn new(set: SealedSet, seats: usize) -> Self {
        let open = move || sealed_pool_of(set, super::lobby::random_u64(), SEALED_PACKS);
        Self(Making::of((0..seats).map(|_| move || suggested(&open()))))
    }

    /// The pools, once they are open: decks with everything still aside.
    pub(super) fn built(&mut self) -> Option<Built> {
        let bots = self.0.done()?;
        let pool = |deck: &Deck| {
            let mut side: Vec<_> = deck.main.iter().chain(&deck.side).cloned().collect();
            side.retain(|card| !is_free_land(card.name));
            Deck { side, ..Deck::default() }
        };
        Some(Built::new(bots.iter().map(pool).collect(), bots))
    }
}

/// What the players pick from.
enum Cards {
    /// The packs that go round.
    Pod(DraftPod),
    /// What they take turns at.
    Turns(TurnDraft),
}

/// The packs are going round, or they take turns.
pub(super) struct Picking {
    cards: Cards,
    /// Which card of its pack each of the table's seats takes, or what the one
    /// whose turn it is does.
    taking: Vec<Option<usize>>,
    /// And which other, where they take two at once.
    also: Vec<Option<usize>>,
    /// When it got that pack, or the turn.
    since: Instant,
    /// After the last pick.
    decks: Option<Making>,
}

impl Picking {
    /// At a table of `format` with these `settings`, and this `cube`. `None` if
    /// it doesn't draft.
    pub(super) fn new(
        format: LobbyFormat,
        cube: Option<&OwnCube>,
        settings: TableSettings,
        seats: usize,
        now: Instant,
    ) -> Option<Self> {
        let pool = pool(format, cube, settings)?;
        let from = cards(pool, cube, settings);
        let style = settings.style;
        let cards = match style.takes_turns() && style.seats().contains(&seats) {
            true => Cards::Turns(TurnDraft::new(style, seats, pool, &from, &mut rand::rng())),
            false => Cards::Pod(DraftPod::with_pool(pool, from)),
        };
        Some(Self::of(cards, vec![None; seats], vec![None; seats], now))
    }

    fn of(cards: Cards, taking: Vec<Option<usize>>, also: Vec<Option<usize>>, now: Instant) -> Self {
        let mut draft = Self { cards, taking, also, since: now, decks: None };
        let over = match &draft.cards {
            Cards::Pod(pod) => pod.round_over(),
            Cards::Turns(turns) => turns.turn().is_none(),
        };
        if over {
            draft.build();
        }
        draft
    }

    /// Whether the decks it is for have someone to lead them.
    fn is_led(&self) -> bool {
        matches!(&self.cards, Cards::Pod(pod) if matches!(pod.pool_kind, DraftPool::Command(_)))
    }

    /// There are no more cards to take: on to the decks.
    fn build(&mut self) {
        let led = self.is_led();
        let picks = |seat| {
            let picks = match &self.cards {
                Cards::Pod(pod) => pod.picks[self.place(seat)].clone(),
                Cards::Turns(turns) => turns.picks[seat].clone(),
            };
            move || if led { suggested_led(&picks) } else { suggested(&picks) }
        };
        self.decks = Some(Making::of((0..self.taking.len()).map(picks)));
    }

    /// Where in the pod a seat of the table sits: as far from the others as it
    /// can, with bots in between.
    fn place(&self, seat: usize) -> usize {
        seat * POD_SIZE / self.taking.len()
    }

    /// Which pick of the draft it is, from 1.
    fn pick(&self) -> u32 {
        match &self.cards {
            Cards::Pod(pod) => (pod.pack_round - 1) * pod.pool_kind.picks_a_pack() + pod.pick_in_round,
            Cards::Turns(turns) => turns.step(),
        }
    }

    /// `seat` takes the `card`th of its pack for `pick`, and the `also`th where it is
    /// two at once. Not if that is over.
    pub(super) fn take(&mut self, seat: usize, pick: u32, card: usize, also: Option<usize>) -> bool {
        let there = pick == self.pick()
            && match &self.cards {
                Cards::Pod(pod) => {
                    let size = pod.pack(self.place(seat)).len();
                    let two = size > 1 && pod.pool_kind.pack().1 > 1;
                    card < size && also.is_some() == two && also.is_none_or(|also| also < size && also != card)
                }
                Cards::Turns(turns) => also.is_none() && turns.turn() == Some(seat) && turns.can(card),
            };
        if there {
            (self.taking[seat], self.also[seat]) = (Some(card), also);
        }
        there
    }

    /// Whether `seat` has yet to say what it takes.
    pub(super) fn open(&self, seat: usize) -> bool {
        self.taking[seat].is_none()
            && match &self.cards {
                Cards::Pod(pod) => !pod.pack(self.place(seat)).is_empty(),
                Cards::Turns(turns) => turns.turn() == Some(seat),
            }
    }

    /// When a seat has had its pack for `limit`.
    pub(super) fn due(&self, limit: Duration) -> Instant {
        self.since + limit
    }

    /// Whether every card is taken, and the decks are being built.
    pub(super) fn over(&self) -> bool {
        self.decks.is_some()
    }

    /// The decks, once it is [over](Self::over) and they are all done.
    pub(super) fn built(&mut self) -> Option<Built> {
        let decks = self.decks.as_mut()?.done()?;
        Some(Built { led: self.is_led(), ..Built::new(decks, Vec::new()) })
    }

    /// Everyone takes their card, or two, bots for who hasn't said which, and the
    /// packs move on at `now`, until there are none left.
    pub(super) fn pass(&mut self, now: Instant) {
        let taking: Vec<_> = self.taking.iter_mut().map(Option::take).collect();
        let also: Vec<_> = self.also.iter_mut().map(Option::take).collect();
        let places: Vec<usize> = (0..taking.len()).map(|seat| self.place(seat)).collect();
        self.since = now;
        let pod = match &mut self.cards {
            Cards::Pod(pod) => pod,
            Cards::Turns(turns) => {
                if let Some(seat) = turns.turn() {
                    let choice = taking[seat].filter(|choice| turns.can(*choice)).unwrap_or_else(|| turns.bot_choice());
                    turns.act(choice);
                }
                if turns.turn().is_none() {
                    self.build();
                }
                return;
            }
        };
        let at_once = pod.pool_kind.pack().1;
        let takes = taking.into_iter().zip(also).zip(places).filter_map(|(cards, place)| {
            let (pack, picks) = (pod.pack(place), &pod.picks[place]);
            let action = match cards {
                (Some(card), Some(also)) => PickAction::TakeTwo(card, also),
                (Some(card), None) => PickAction::Take(card),
                // Not `None`, which the pod would have a bot use its cards'
                // abilities for.
                (None, _) if at_once == 1 => PickAction::Take(bot_pick(pack, picks)?),
                (None, _) => command_draft::bot_picks(pack, picks)?,
            };
            Some((place, action))
        });
        let takes: Vec<_> = takes.collect();
        let goes_on = pod.advance_all(takes);
        let last = pod.pack(0).len() <= at_once;
        if !goes_on {
            self.build();
        } else if last {
            // What is left at the end of a pack is nobody's choice.
            self.pass(now);
        }
    }

    /// The draft as `seat` sees it. `waiting`: the seats it is waiting for.
    pub(super) fn view(&self, seat: usize, waiting: Vec<usize>, due: Option<Instant>, now: Instant) -> DraftView {
        let names = |cards: &[CardFactory]| cards.iter().map(|f| card_def(*f).name.to_string()).collect();
        let (pack, picks, turns) = match &self.cards {
            Cards::Pod(pod) => (names(pod.pack(self.place(seat))), names(&pod.picks[self.place(seat)]), None),
            Cards::Turns(turns) => (Vec::new(), names(&turns.picks[seat]), Some(turns.view(seat))),
        };
        DraftView {
            pick: self.pick(),
            pack,
            taking: self.taking[seat],
            also: self.also[seat],
            picks,
            turns,
            waiting,
            seconds: due.map(|due| due.saturating_duration_since(now).as_secs_f32().ceil() as u32),
        }
    }
}

/// The deck a bot would play of these cards: after a draft a player starts from
/// it too.
fn suggested(cards: &[CardFactory]) -> Deck {
    let built = draft_deck_build(cards, super::lobby::random_u64());
    Deck::new(&built.deck(), &built.sideboard)
}

/// The same of the picks of a Commander draft.
fn suggested_led(picks: &[CardFactory]) -> Deck {
    let pool = command_draft::pool(picks);
    with_rest(&command_draft::build(&pool), pool)
}

/// That deck, and for a sideboard what it leaves of the `pool` it was made of.
fn with_rest(made: &crate::decklist::CommanderList, mut pool: Vec<CardFactory>) -> Deck {
    for card in made.commanders.iter().chain(&made.main) {
        if let Some(at) = pool.iter().position(|left| card_def(*left).name == card_def(*card).name) {
            pool.remove(at);
        }
    }
    pool.retain(|card| !is_free_land(card_def(*card).name));
    Deck::led(&made.commanders, &made.main, &pool)
}

/// Whether the decks that a table of `format` drafts have someone to lead them.
fn is_led(format: LobbyFormat, settings: TableSettings) -> bool {
    matches!(pool(format, None, settings), Some(DraftPool::Command(_)))
}

/// The draft is over, or the packs are open, and there is a deck for each of
/// the table's seats.
pub(super) struct Built {
    /// In Sealed one has no main deck until its player has built it.
    pub(super) decks: Vec<Deck>,
    /// Whether they are Commander decks.
    pub(super) led: bool,
    /// The players who are ready to play theirs.
    pub(super) ready: Vec<bool>,
    /// Sealed: what a bot plays of each seat's pool.
    bots: Vec<Deck>,
    /// What each player's deck looks like so far, if it isn't as the table has
    /// it: for them to come back to, and for when time is up.
    begun: Vec<Option<Deck>>,
    /// Since when they build them. `None` once they have been played.
    since: Option<Instant>,
    /// When time is up for that, if there is a limit.
    due: Option<Instant>,
    /// It isn't running: what there is left of it.
    paused: Option<Duration>,
    /// It is, and the decks are being finished.
    finishing: Option<Making>,
    over: bool,
}

/// A table's decks, as they are written down ([`Built::save`]): each as a
/// decklist, by seat.
#[derive(Serialize, Deserialize)]
pub(super) struct SavedDecks {
    decks: Vec<String>,
    bots: Vec<String>,
    begun: Vec<Option<String>>,
    played: bool,
    /// When time is up, in seconds since 1970.
    due: Option<u64>,
    /// Or the seconds that are left: while it isn't running, and at a table for another day.
    #[serde(default)]
    left: Option<u64>,
}

fn unix_now() -> f64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// How a table's time limit for the decks stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Limit {
    /// There is none, or there is time left.
    Open,
    /// It has just run out.
    Up,
    /// The decks are being finished.
    Finishing,
    /// They all are, as of now.
    Done,
    Over,
}

impl Built {
    fn new(decks: Vec<Deck>, bots: Vec<Deck>) -> Self {
        let seats = decks.len();
        let (ready, begun) = (vec![false; seats], vec![None; seats]);
        let (since, due, paused, finishing) = (None, None, None, None);
        Self { decks, led: false, ready, bots, begun, since, due, paused, finishing, over: false }
    }

    /// The players begin on their decks at `now`, with this much time, if there
    /// is a limit.
    pub(super) fn start_clock(&mut self, limit: Option<Duration>, now: Instant) {
        self.since = Some(now);
        self.due = limit.map(|limit| now + limit);
    }

    /// There is another limit from `now` on, or none any more.
    pub(super) fn limit(&mut self, limit: Option<Duration>, now: Instant) {
        if let Some(since) = self.since.filter(|_| !self.time_is_up()) {
            self.paused = None;
            self.due = limit.map(|limit| (since + limit).max(now + LAST_CALL));
        }
    }

    /// Someone is back at `now`, and nobody was there.
    pub(super) fn wait_for_player(&mut self, now: Instant) {
        self.due = self.due.map(|due| due.max(now + LAST_CALL));
    }

    /// The time doesn't run from `now` on. However little was left, it is a [`LAST_CALL`]
    /// once it does again.
    pub(super) fn pause(&mut self, now: Instant) {
        if let Some(due) = self.due.take_if(|_| self.finishing.is_none() && !self.over) {
            self.paused = Some(due.saturating_duration_since(now).max(LAST_CALL));
        }
    }

    /// It does again.
    pub(super) fn go_on(&mut self, now: Instant) {
        if let Some(left) = self.paused.take() {
            self.due = Some(now + left);
        }
    }

    /// Whole seconds left for the decks, if there is a limit; 0 once they are
    /// being finished.
    pub(super) fn seconds(&self, now: Instant) -> Option<u32> {
        let left = self.paused.or_else(|| Some(self.due?.saturating_duration_since(now)))?;
        Some(if self.time_is_up() { 0 } else { left.as_secs_f32().ceil() as u32 })
    }

    /// Whether the players have had their time.
    pub(super) fn time_is_up(&self) -> bool {
        self.finishing.is_some() || self.over
    }

    /// `seat` plays this one from now on.
    pub(super) fn submit(&mut self, seat: usize, list: &str) -> Result<(), String> {
        self.decks[seat] = rebuilt(&self.decks[seat], list, self.led)?;
        self.begun[seat] = None;
        Ok(())
    }

    /// This is how far `seat` has come with theirs, finished or not. An empty
    /// list is a change of mind: they play what they had.
    pub(super) fn begin(&mut self, seat: usize, list: &str) -> Result<(), String> {
        if !self.time_is_up() {
            let had = &self.decks[seat];
            let deck = |deck: &Deck| [names(&deck.commanders), names(&deck.main)];
            self.begun[seat] = match list.trim() {
                "" => None,
                list => Some(divided(had, list)?).filter(|new| deck(new) != deck(had)),
            };
        }
        Ok(())
    }

    /// How far `seat` has come with a deck the table doesn't have yet, as a
    /// decklist.
    pub(super) fn begun(&self, seat: usize) -> Option<String> {
        self.begun[seat].as_ref().map(Deck::list)
    }

    /// To write down. Not while decks are being finished: what they are made of
    /// is what was written before.
    ///
    /// The time runs on while the server is down, unless the table is one to come back to
    /// another day (`kept`). That one has the whole minutes that are left, or it would be
    /// written every second.
    fn save(&self, now: Instant, kept: bool) -> Option<SavedDecks> {
        let lists = |decks: &[Deck]| decks.iter().map(Deck::list).collect();
        let left = |due: Instant| due.saturating_duration_since(now).as_secs_f64();
        let due = self.due.filter(|_| !kept).map(|due| unix_now() + left(due));
        let minutes = self.due.filter(|_| kept).map(|due| (left(due) / 60.0).ceil() as u64 * 60);
        (!self.time_is_up()).then(|| SavedDecks {
            decks: lists(&self.decks),
            bots: lists(&self.bots),
            begun: (0..self.begun.len()).map(|seat| self.begun(seat)).collect(),
            played: self.since.is_none(),
            // Down, or there would be a second more than the limit.
            due: due.map(|due| due as u64),
            left: self.paused.map(|left| left.as_secs_f64().ceil() as u64).or(minutes),
        })
    }

    /// The decks as they were `saved`. `None` if this version of the game
    /// doesn't have all of their cards.
    fn restore(saved: &SavedDecks, led: bool, now: Instant) -> Option<Self> {
        let read_all = |lists: &[String]| lists.iter().map(|list| Deck::read(list)).collect::<Option<Vec<_>>>();
        let mut built = Self { led, ..Self::new(read_all(&saved.decks)?, read_all(&saved.bots)?) };
        for (begun, list) in built.begun.iter_mut().zip(&saved.begun) {
            *begun = list.as_ref().and_then(|list| Deck::read(list));
        }
        let left = |due: u64| Duration::from_secs_f64((due as f64 - unix_now()).max(0.0));
        built.since = (!saved.played).then_some(now);
        built.due = saved.due.map(|due| now + left(due));
        built.paused = saved.left.map(|left| Duration::from_secs(left).max(LAST_CALL));
        Some(built)
    }

    /// See to the limit at `now`: when time is up every seat gets a deck, made
    /// of what its player has begun.
    pub(super) fn keep_time(&mut self, now: Instant) -> Limit {
        if self.over {
            return Limit::Over;
        }
        if let Some(finishing) = &mut self.finishing {
            let Some(decks) = finishing.done() else { return Limit::Finishing };
            (self.decks, self.finishing, self.over) = (decks, None, true);
            return Limit::Done;
        }
        if self.due.is_none_or(|due| now < due + LATE_MAIL) {
            return Limit::Open;
        }
        let makes = self.decks.iter().enumerate().map(|(seat, had)| {
            let begun = self.begun[seat].take();
            let had = if had.main.is_empty() { self.bots.get(seat).unwrap_or(had) } else { had };
            let (had, led) = (had.clone(), self.led);
            move || match begun {
                None => had,
                Some(begun) if led => finished_led(&begun),
                Some(begun) => finished(&begun),
            }
        });
        self.finishing = Some(Making::of(makes));
        Limit::Up
    }

    /// Whether `seat` has a deck to play.
    pub(super) fn has_deck(&self, seat: usize) -> bool {
        !self.decks[seat].main.is_empty()
    }

    /// For the next game: a deck in every seat, a bot's where nobody has built
    /// one, and nobody ready for the game after it.
    pub(super) fn into_next_game(mut self) -> Self {
        self.ready.fill(false);
        self.begun.fill(None);
        (self.since, self.due, self.paused, self.finishing, self.over) = (None, None, None, None, false);
        for (deck, bots) in self.decks.iter_mut().zip(&self.bots).filter(|(deck, _)| deck.main.is_empty()) {
            *deck = bots.clone();
        }
        self
    }
}

/// `was`, a player's deck and the rest of what they drafted or opened, divided
/// as in the decklist `text`; or why it can't be, in brief. Basic lands come and
/// go. `led`: whether it is a Commander deck.
pub(super) fn rebuilt(was: &Deck, text: &str, led: bool) -> Result<Deck, String> {
    let new = divided(was, text)?;
    is_playable(&new, led)?;
    Ok(new)
}

fn is_playable(deck: &Deck, led: bool) -> Result<(), String> {
    use crate::format::{self, Format, error_summary, validate_command_deck, validate_deck};
    let defs = |cards: &[Arc<CardDefinition>]| cards.iter().map(|card| (**card).clone()).collect::<Vec<_>>();
    if led {
        let [main, commanders, sideboard] = [&deck.main, &deck.commanders, &deck.side].map(|cards| defs(cards));
        let deck = format::Deck { main, commanders, sideboard };
        return validate_command_deck(&deck, CommanderKind::Draft).map_err(|(generic, own)| {
            let errs: Vec<_> = own.iter().map(ToString::to_string).chain(generic.iter().map(ToString::to_string)).collect();
            error_summary(&errs, 3)
        });
    }
    if let Some(who) = deck.commanders.first() {
        return Err(format!("nobody leads a deck here, and {} leads yours", who.name));
    }
    validate_deck(&defs(&deck.main), Format::Draft).map_err(|errs| error_summary(&errs, 3))
}

/// The same, whether or not it can be played.
fn divided(was: &Deck, text: &str) -> Result<Deck, String> {
    use crate::format::error_summary;
    let read = crate::decklist::parse_decklist(text);
    if !read.unknown.is_empty() {
        return Err(format!("not cards of yours: {}", error_summary(&read.unknown, 4)));
    }
    let mut new = Deck::led(&read.commanders, &read.main, &read.sideboard);
    new.side.retain(|card| !is_free_land(card.name));
    let picks = |deck: &Deck| {
        let mut picks = names(deck.cards());
        picks.retain(|name| !is_free_land(name));
        picks
    };
    if picks(&new) != picks(was) {
        return Err("those aren't the cards you have to build with".into());
    }
    Ok(new)
}

/// The names of these cards, in order.
fn names<'a>(cards: impl IntoIterator<Item = &'a Arc<CardDefinition>>) -> Vec<&'static str> {
    let mut names: Vec<_> = cards.into_iter().map(|card| card.name).collect();
    names.sort_unstable();
    names
}

/// What becomes of a deck its player had no more time for. As it is, if it can
/// be played and has lands to play it with: they may have been about to cut it
/// down.
fn finished(begun: &Deck) -> Deck {
    if is_done(begun, false) {
        return begun.clone();
    }
    let read = crate::decklist::parse_decklist(&begun.list());
    let mut rest: Vec<_> = read.main.iter().chain(&read.sideboard).copied().collect();
    rest.retain(|card| !is_free_land(card_def(*card).name));
    let main = finish_deck(&rest, &read.main, super::lobby::random_u64());
    for card in &main {
        if let Some(at) = rest.iter().position(|left| card_def(*left).name == card_def(*card).name) {
            rest.remove(at);
        }
    }
    Deck::new(&main, &rest)
}

/// The same of a Commander deck: with its commanders if they can be.
fn finished_led(begun: &Deck) -> Deck {
    if is_done(begun, true) {
        return begun.clone();
    }
    let read = crate::decklist::parse_decklist(&begun.list());
    let mut pool: Vec<_> = read.commanders.iter().chain(&read.main).chain(&read.sideboard).copied().collect();
    pool.retain(|card| !is_free_land(card_def(*card).name));
    let mut made = command_draft::finish(&pool, &read.commanders, &read.main);
    if made.commanders.is_empty() {
        made = command_draft::finish(&pool, &[], &read.main);
    }
    with_rest(&made, pool)
}

/// Whether it can be played, with lands to play it with.
fn is_done(deck: &Deck, led: bool) -> bool {
    let lands = deck.main.iter().filter(|card| card.is_land()).count();
    is_playable(deck, led).is_ok() && lands * 4 >= deck.main.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draft::PACK_SIZE;
    use crate::turn_draft::DraftStyle;

    fn names(cards: &[std::sync::Arc<crate::card::CardDefinition>]) -> Vec<&'static str> {
        cards.iter().map(|card| card.name).collect()
    }

    fn pod(draft: &Picking) -> &DraftPod {
        let Cards::Pod(pod) = &draft.cards else { panic!("they take turns") };
        pod
    }

    /// Players take turns at a set's packs, and only one is waited for. It is written
    /// down and goes on the same.
    #[test]
    fn a_draft_goes_in_turns() {
        let styles = [(DraftStyle::Winston, 2), (DraftStyle::Grid, 2), (DraftStyle::Rochester, 4), (DraftStyle::Rotisserie, 3)];
        for (style, seats) in styles {
            let set = SealedSet::Printed(crate::boosters::SetCode::new("zen").unwrap());
            let settings = TableSettings { draft: true, style, set, ..Default::default() };
            let now = Instant::now();
            let mut draft = Picking::new(LobbyFormat::Sealed, None, settings, seats, now).unwrap();
            let turns = |draft: &Picking, seat| draft.view(seat, Vec::new(), None, now).turns.unwrap();
            for n in 1..=12 {
                let me = (0..seats).find(|seat| turns(&draft, *seat).yours).unwrap();
                let other = (me + 1) % seats;
                assert!((0..seats).all(|seat| draft.open(seat) == (seat == me)), "{style:?}");
                assert_eq!(turns(&draft, other).turn, seats - 1, "they sit right before the other");
                let choice = turns(&draft, me).open.iter().position(|card| !card.is_empty()).unwrap_or(0);
                draft.take(other, n, choice, None);
                assert!(!draft.open(other) && draft.open(me), "it isn't their turn");
                draft.take(me, n, choice, None);
                draft.pass(now);
                assert_eq!(draft.pick(), n + 1);
            }
            let text = serde_json::to_string(&TableDraft::Picking(draft).save(now, false).unwrap()).unwrap();
            let saved = serde_json::from_str(&text).unwrap();
            let Some(TableDraft::Picking(mut back)) = TableDraft::restore(&saved, LobbyFormat::Sealed, None, settings, seats, now)
            else {
                panic!("it is lost")
            };
            assert_eq!(back.pick(), 13);
            while !back.over() {
                back.pass(now);
            }
            while back.built().is_none_or(|built| built.decks.iter().any(|deck| deck.main.len() < 40)) {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    /// Two players see their own packs, which are the ones the other had four
    /// picks ago, and end up with a deck each of what they took.
    #[test]
    fn two_players_draft_from_the_same_packs() {
        let start = Instant::now();
        let mut draft = Picking::new(LobbyFormat::Cube, None, TableSettings::default(), 2, start).unwrap();
        assert_eq!((draft.place(0), draft.place(1)), (0, 4));
        let mut took: [Vec<String>; 2] = Default::default();
        let mut left = Vec::new();
        let built = loop {
            let views = [0, 1].map(|seat| draft.view(seat, vec![], None, start));
            let pick = views[0].pick;
            for (view, took) in views.iter().zip(&mut took) {
                // And the last card of each pack, which they aren't asked for.
                assert!(view.picks.starts_with(took) && view.pack.len() > 1);
                assert_eq!(view.picks.len() as u32, pick - 1);
                *took = view.picks.clone();
            }
            assert_eq!(views[0].round_and_pick(DraftPool::Cube), ((pick - 1) / 15 + 1, (pick - 1) % 15 + 1));
            assert_eq!(views[0].pack.len() as u32, 16 - views[0].round_and_pick(DraftPool::Cube).1);
            // The first round goes to the left: what seat 1 passes on now is
            // seat 0's in four.
            if pick == 1 {
                left = views[1].pack[1..].to_vec();
            } else if pick == 5 {
                assert!(views[0].pack.iter().all(|card| left.contains(card)), "{left:?}");
            }
            for (seat, view) in views.iter().enumerate() {
                assert!(draft.open(seat));
                assert!(!draft.take(seat, pick + 1, 0, None) && !draft.take(seat, pick, view.pack.len(), None));
                assert!(draft.take(seat, pick, view.pack.len() - 1, None) && draft.take(seat, pick, 0, None), "another instead");
                assert_eq!(draft.view(seat, vec![], None, start).taking, Some(0));
                assert!(!draft.open(seat));
                took[seat].push(view.pack[0].clone());
            }
            draft.pass(start);
            if draft.over() {
                break loop {
                    if let Some(built) = draft.built() {
                        break built;
                    }
                    std::thread::sleep(Duration::from_millis(1));
                };
            }
        };
        for (seat, (deck, took)) in built.decks.iter().zip(&mut took).enumerate() {
            assert!(deck.main.len() >= 40);
            let last = &pod(&draft).picks[draft.place(seat)][44];
            took.push(card_def(*last).name.to_string());
            let mut has = names(&deck.main);
            has.extend(names(&deck.side));
            has.retain(|name| !is_free_land(name));
            has.sort_unstable();
            took.retain(|name| !is_free_land(name));
            took.sort_unstable();
            assert_eq!(has, *took);
        }
    }

    /// A Commander draft is by twos, and everyone gets a deck with a commander of what
    /// they took. It can be written down at any time.
    #[test]
    fn a_commander_draft_goes_by_twos() {
        let code = command_draft::newest();
        let settings = TableSettings { kind: CommanderKind::Draft, draft: true, set: SealedSet::Printed(code), ..Default::default() };
        let format = LobbyFormat::Commander;
        let now = Instant::now();
        let mut draft = Picking::new(format, None, settings, 4, now).unwrap();
        assert!(Picking::new(format, None, TableSettings::default(), 4, now).is_none(), "no other kind is drafted");
        let again = |draft: &TableDraft| {
            let text = serde_json::to_string(&draft.save(now, false).unwrap()).unwrap();
            TableDraft::restore(&serde_json::from_str(&text).unwrap(), format, None, settings, 4, now).unwrap()
        };
        for pick in 1..=3 * 9 {
            let view = draft.view(0, vec![], None, now);
            let (round, nth) = view.round_and_pick(DraftPool::Command(code));
            // The last two of a pack are nobody's choice.
            assert_eq!((round, nth), ((pick - 1) / 9 + 1, (pick - 1) % 9 + 1));
            assert_eq!((view.pack.len() as u32, view.picks.len() as u32), (22 - 2 * nth, 20 * (round - 1) + 2 * (nth - 1)));
            let size = view.pack.len();
            for (card, also) in [(0, None), (1, Some(1)), (0, Some(size)), (size, Some(0))] {
                assert!(!draft.take(0, view.pick, card, also), "{card} and {also:?}");
            }
            assert!(draft.open(0) && draft.take(0, view.pick, 3, Some(1)) && !draft.open(0));
            let TableDraft::Picking(back) = again(&TableDraft::Picking(draft)) else { panic!("it isn't over") };
            draft = back;
            let seen = draft.view(0, vec![], None, now);
            assert_eq!((seen.taking, seen.also), (Some(3), Some(1)));
            draft.pass(now);
            let mut took = draft.view(0, vec![], None, now).picks.split_off(view.picks.len());
            took.truncate(2);
            took.sort_unstable();
            let mut asked = vec![view.pack[3].clone(), view.pack[1].clone()];
            asked.sort_unstable();
            assert_eq!(took, asked);
        }
        assert!(draft.over());
        let mut built = loop {
            match draft.built() {
                Some(built) => break built,
                None => std::thread::sleep(Duration::from_millis(1)),
            }
        };
        assert!(built.led);
        for deck in &built.decks {
            assert!(!deck.commanders.is_empty() && deck.commanders.len() + deck.main.len() == 60);
            assert_eq!(deck.cards().filter(|card| !is_free_land(card.name)).count(), 61, "all of their picks, and the spare one");
            assert_eq!(rebuilt(deck, &deck.list(), true).map(|deck| deck.list()), Ok(deck.list()));
            assert!(rebuilt(deck, &deck.list(), false).is_err());
            let nobody = Deck { side: deck.cards().cloned().collect(), ..Deck::default() };
            assert!(rebuilt(deck, &nobody.list(), true).is_err());
        }
        // Time is up for one who has a commander and ten cards, and one who has nobody.
        let was = built.decks.clone();
        let ten = Deck { commanders: was[0].commanders.clone(), main: was[0].main[..10].to_vec(), side: [&was[0].main[10..], &was[0].side].concat() };
        let none = Deck { side: was[1].cards().cloned().collect(), ..Deck::default() };
        built.begin(0, &ten.list()).unwrap();
        built.begin(1, &none.list()).unwrap();
        built.start_clock(Some(Duration::from_secs(60)), now);
        let TableDraft::Built(mut built) = again(&TableDraft::Built(built)) else { panic!("they are built") };
        assert!(built.led && built.begun(0).is_some() && built.begun(1).is_some());
        on_time(&mut built, now + Duration::from_secs(120));
        let sorted = |cards: &[Arc<CardDefinition>]| super::names(cards);
        let finished = |seat: usize| (sorted(&built.decks[seat].commanders), sorted(&built.decks[seat].main));
        let (led_by, main) = finished(0);
        assert_eq!((led_by, main.len()), (sorted(&ten.commanders), 60 - ten.commanders.len()));
        for card in ten.main.iter().filter(|card| !is_free_land(card.name) && !card.is_land()) {
            assert!(main.contains(&card.name), "{} isn't there", card.name);
        }
        assert_eq!(built.decks[1].commanders.len() + built.decks[1].main.len(), 60);
        assert_eq!(finished(2), (sorted(&was[2].commanders), sorted(&was[2].main)));
        for (deck, was) in built.decks.iter().zip(&was) {
            assert!(rebuilt(was, &deck.list(), true).is_ok());
        }
    }

    /// Someone who doesn't say what they take gets what a bot would.
    #[test]
    fn a_pick_nobody_made_is_a_bots() {
        let start = Instant::now();
        let mut draft = Picking::new(LobbyFormat::Sos, None, TableSettings::default(), 3, start).unwrap();
        assert_eq!([0, 1, 2].map(|seat| draft.place(seat)), [0, 2, 5]);
        let limit = Duration::from_secs(60);
        let view = draft.view(2, vec![0, 2], Some(draft.due(limit)), start + Duration::from_millis(500));
        assert_eq!((view.seconds, view.waiting), (Some(60), vec![0, 2]));
        let bots = bot_pick(pod(&draft).pack(5), &[]).unwrap();
        draft.pass(start + limit);
        assert!(!draft.over() && draft.built().is_none());
        let after = draft.view(2, vec![], Some(draft.due(limit)), start + limit);
        assert_eq!((after.pick, after.picks, after.seconds), (2, vec![view.pack[bots].clone()], Some(60)));
    }

    /// `draft` as the server's next run has it.
    fn again(draft: &TableDraft, format: LobbyFormat, seats: usize) -> Option<TableDraft> {
        let saved = serde_json::to_string(&draft.save(Instant::now(), false)?).unwrap();
        let saved = serde_json::from_str(&saved).unwrap();
        TableDraft::restore(&saved, format, None, TableSettings::default(), seats, Instant::now())
    }

    /// The server goes down in the middle of a draft, and the next one has every
    /// pack and pick, and who has said what they take.
    #[test]
    fn a_draft_goes_on_where_it_was() {
        for (format, kind) in [(LobbyFormat::Cube, DraftPool::Cube), (LobbyFormat::Sos, DraftPool::Sos)] {
            // Any card of theirs may be in a pack.
            let mut pod = DraftPod::new(kind);
            pod.picks[0] = kind.factories();
            assert!(DraftPod::restore(kind, Vec::new(), &pod.save()).is_some_and(|back| back.save() == pod.save()), "{format:?}");

            let now = Instant::now();
            let mut draft = Picking::new(format, None, TableSettings::default(), 3, now).unwrap();
            for _ in 0..PACK_SIZE + 3 {
                draft.pass(now);
            }
            assert!(draft.take(1, draft.pick(), 4, None));
            let TableDraft::Picking(mut back) = again(&TableDraft::Picking(draft), format, 3).unwrap() else {
                panic!("it isn't over")
            };
            let view = |draft: &Picking, seat| draft.view(seat, vec![], None, now);
            assert_eq!((back.pick(), back.open(0), back.open(1)), (PACK_SIZE as u32 + 5, true, false));
            let took = view(&back, 1);
            assert_eq!((took.taking, took.picks.len(), took.pack.len()), (Some(4), PACK_SIZE + 4, PACK_SIZE - 4));
            back.pass(now);
            assert_eq!(view(&back, 1).picks.last(), Some(&took.pack[4]));
            assert!(again(&TableDraft::Picking(back), format, 4).is_none(), "another table's");
        }

        // After the last pick there are only the decks to build, and before the
        // first of a Sealed game only the packs to open.
        let mut pod = DraftPod::new(DraftPool::Cube);
        pod.packs.iter_mut().for_each(Vec::clear);
        pod.picks = vec![pod.pool[..45].to_vec(); POD_SIZE];
        let TableDraft::Picking(mut last) =
            again(&TableDraft::Picking(Picking::of(Cards::Pod(pod), vec![None; 2], vec![None; 2], Instant::now())), LobbyFormat::Cube, 2).unwrap()
        else {
            panic!("there are no decks yet")
        };
        assert!(last.over());
        while last.built().is_none_or(|built| built.decks.len() != 2) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let packs = TableDraft::Opening(Opening(Making(Vec::new())));
        assert!(matches!(again(&packs, LobbyFormat::Sealed, 2), Some(TableDraft::Opening(packs)) if packs.0.0.len() == 2));
    }

    #[test]
    fn a_deck_is_rebuilt_from_its_own_picks_and_any_basics() {
        let deck = "Deck\n1 Shock\n2 Duress\n20 Swamp\n17 Mountain\n\nSideboard\n1 Shock\n1 Grizzly Bears\n";
        let read = crate::decklist::parse_decklist(deck);
        let was = Deck::new(&read.main, &read.sideboard);
        let new = "Deck\n2 Shock\n38 Mountain\n\nSideboard\n2 Duress\n1 Grizzly Bears\n5 Island\n";
        let new = rebuilt(&was, new, false).unwrap();
        assert_eq!((new.main.len(), names(&new.side)), (40, vec!["Duress", "Duress", "Grizzly Bears"]));
        let why = |list: &str| rebuilt(&was, list, false).err().unwrap();
        let side = "\nSideboard\n2 Duress\n1 Grizzly Bears";
        assert!(why(&format!("3 Shock\n37 Mountain{side}")).contains("aren't the cards you have"));
        assert!(why("2 Shock\n38 Mountain").contains("aren't the cards you have"), "none are lost");
        assert!(why(&format!("2 Shock\n37 Mountain{side}")).contains("40"));
        assert!(why(&format!("2 Shock\n1 Colossal Dreadnaut\n38 Mountain{side}")).contains("Colossal"));
        // As it goes back and forth.
        assert!(rebuilt(&was, &was.list(), false).is_ok());
    }

    /// Each seat opens six packs of the table's set. Nothing is built for its
    /// player, but a bot would have a deck, of the same cards.
    #[test]
    fn everyone_opens_a_pool_of_their_own() {
        for set in [SealedSet::Sos, SealedSet::Fra] {
            let mut opening = Opening::new(set, 2);
            let built = loop {
                match opening.built() {
                    Some(built) => break built,
                    None => std::thread::sleep(Duration::from_millis(1)),
                }
            };
            let pools = [0, 1].map(|seat| {
                assert!(!built.has_deck(seat) && !built.ready[seat]);
                let mut pool = names(&built.decks[seat].side);
                pool.sort_unstable();
                pool
            });
            assert_ne!(pools[0], pools[1], "{set:?}");
            assert!((70..=90).contains(&pools[0].len()), "{set:?}: {} cards", pools[0].len());
            // As it goes to the client and comes back.
            let list = built.decks[0].list();
            let read = crate::decklist::parse_decklist(&list);
            assert_eq!((read.main.len(), read.sideboard.len()), (0, pools[0].len()), "{list}");
            assert!(rebuilt(&built.decks[0], &list, false).is_err(), "no deck yet");
            let bots = built.bots[0].list();
            assert!(rebuilt(&built.decks[0], &bots, false).is_ok_and(|deck| deck.main.len() == 40), "{bots}");

            // One player has built theirs when the game starts.
            let mut built = built;
            built.decks[1] = Deck { main: built.bots[1].main[..39].to_vec(), ..Deck::default() };
            built.ready[1] = true;
            let built = built.into_next_game();
            assert_eq!([0, 1].map(|seat| (built.decks[seat].main.len(), built.ready[seat])), [(40, false), (39, false)]);
        }
    }

    fn on_time(built: &mut Built, at: Instant) {
        while built.keep_time(at) != Limit::Over {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// When the time is up everyone has a deck: what they gave the table, what
    /// they had begun, which is finished for them, or a bot's.
    #[test]
    fn the_decks_are_done_when_time_is_up() {
        // Cards the nets don't know, which would take their time over them.
        let mut cards = DraftPod::new(DraftPool::Cube).pool.clone();
        cards.retain(|card| !card_def(*card).is_land());
        let pools: Vec<_> = cards.chunks(60).take(4).collect();
        let bots = pools.iter().map(|pool| suggested(pool)).collect();
        let mut built = Built::new(pools.iter().map(|pool| Deck::new(&[], pool)).collect(), bots);
        let list = |built: &Built, seat: usize, spells: usize, swamps: usize| {
            let (main, side) = built.decks[seat].side.split_at(spells);
            let swamp = crate::cube::card_arc(crate::catalog::swamp);
            Deck { main: [main.to_vec(), vec![swamp; swamps]].concat(), side: side.to_vec(), ..Deck::default() }.list()
        };
        let start = Instant::now();
        let minute = Duration::from_secs(60);
        let one = list(&built, 1, 5, 2);
        // With a limit or without, it is there for them to come back to.
        built.begin(1, &one).unwrap();
        assert_eq!((built.begun(1).as_ref(), built.seconds(start)), (Some(&one), None));
        built.begin(1, "").unwrap();
        assert_eq!(built.begun(1), None);

        built.start_clock(Some(10 * minute), start);
        assert_eq!(built.seconds(start + minute), Some(540));
        assert_eq!(built.keep_time(start + 10 * minute), Limit::Open);
        let zero = list(&built, 0, 23, 17);
        built.submit(0, &zero).unwrap();
        built.begin(1, &one).unwrap();
        built.begin(2, &list(&built, 2, 21, 19)).unwrap();
        assert!(built.begin(3, &one).unwrap_err().contains("aren't the cards"));
        built.begin(3, &list(&built, 3, 0, 0)).unwrap();
        assert_eq!(built.begun(3), None, "it is as the table has it");

        // The server goes down for a moment, and the next one has it all.
        let saved = serde_json::to_string(&built.save(start + 4 * minute, false).unwrap()).unwrap();
        let back = Built::restore(&serde_json::from_str(&saved).unwrap(), false, start).unwrap();
        let lists = |built: &Built| [&built.decks, &built.bots].map(|decks| decks.iter().map(Deck::list).collect::<Vec<_>>());
        assert_eq!(lists(&back), lists(&built));
        assert!((0..4).all(|seat| back.begun(seat) == built.begun(seat)) && back.begun(2).is_some());
        assert!(back.seconds(start).is_some_and(|left| (350..=360).contains(&left)));
        let unknown = saved.replacen("Swamp", "Card Of Another Version", 1);
        assert!(Built::restore(&serde_json::from_str(&unknown).unwrap(), false, start).is_none());

        assert_eq!(built.keep_time(start + 10 * minute + LATE_MAIL), Limit::Up);
        assert_eq!((built.time_is_up(), built.seconds(start)), (true, Some(0)));
        assert!(built.save(start, false).is_none());
        // Too late.
        built.begin(2, "").unwrap();
        built.limit(None, start);
        assert_eq!(built.seconds(start), Some(0));
        let pools: Vec<_> = built.decks.iter().map(Deck::list).collect();
        on_time(&mut built, start);
        let main = |seat: usize| names(&built.decks[seat].main);
        assert_eq!(built.decks[0].list(), zero);
        assert_eq!(main(1).len(), 40);
        let begun = divided(&built.decks[1], &one).unwrap();
        for card in begun.main.iter().filter(|card| !is_free_land(card.name)) {
            assert!(main(1).contains(&card.name), "{} isn't there", card.name);
        }
        assert_eq!(main(2).iter().filter(|name| **name == "Swamp").count(), 19, "it was a deck");
        assert_eq!(main(3), names(&built.bots[3].main));
        // And of nobody's cards but their own.
        for (seat, pool) in pools.iter().enumerate() {
            assert!(rebuilt(&built.decks[seat], &built.decks[seat].list(), false).is_ok());
            let read = crate::decklist::parse_decklist(pool);
            assert!(divided(&Deck::new(&read.main, &read.sideboard), &built.decks[seat].list()).is_ok(), "{seat}");
        }
        let built = built.into_next_game();
        assert!(!built.time_is_up() && built.seconds(start).is_none() && built.begun.iter().all(Option::is_none));
    }

    /// While the table waits for its players the time for the decks stands still, also
    /// written down.
    #[test]
    fn a_limit_can_be_paused() {
        let start = Instant::now();
        let minute = Duration::from_secs(60);
        let mut built = Built::new(vec![Deck::default(); 2], Vec::new());
        built.start_clock(Some(10 * minute), start);
        built.pause(start + 4 * minute);
        built.pause(start + 5 * minute);
        assert_eq!((built.seconds(start + 90 * minute), built.keep_time(start + 90 * minute)), (Some(360), Limit::Open));
        let again = |saved: SavedDecks| {
            Built::restore(&serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap(), false, start).unwrap()
        };
        let mut back = again(built.save(start + 50 * minute, true).unwrap());
        back.wait_for_player(start);
        assert_eq!(back.seconds(start + 90 * minute), Some(360));
        back.go_on(start + 90 * minute);
        assert_eq!(back.seconds(start + 91 * minute), Some(300));
        // The server goes down with it running: that is no reason to lose any of it at a
        // table for another day, however long it is down.
        let second = Duration::from_secs(1);
        let kept = |at: Instant| back.save(at, true).unwrap();
        assert_eq!((kept(start + 91 * minute + second).due, kept(start + 91 * minute + second).left), (None, Some(300)));
        assert_eq!(kept(start + 91 * minute + 59 * second).left, Some(300), "not another text every second");
        assert_eq!(again(kept(start + 99 * minute)).seconds(start), Some(60), "there is always a minute");
        assert!(back.save(start + 91 * minute, false).unwrap().due.is_some());
        // The host has set another limit meanwhile, or none.
        built.limit(Some(7 * minute), start + 5 * minute);
        built.pause(start + 5 * minute);
        assert_eq!(built.seconds(start + 50 * minute), Some(120));
        built.limit(None, start);
        built.go_on(start);
        assert_eq!(built.seconds(start), None);
    }

    /// Someone who comes back to nobody, or finds a shorter limit, has time to
    /// see it.
    #[test]
    fn a_limit_never_comes_without_warning() {
        let start = Instant::now();
        let minute = Duration::from_secs(60);
        let deck = Deck::new(&[], &[]);
        let mut built = Built::new(vec![deck], Vec::new());
        built.limit(Some(minute), start);
        assert_eq!(built.seconds(start), None, "the decks have been played");
        built.start_clock(Some(5 * minute), start);
        built.wait_for_player(start + minute);
        assert_eq!(built.seconds(start + minute), Some(240));
        built.wait_for_player(start + 9 * minute);
        assert_eq!(built.seconds(start + 9 * minute), Some(60));
        built.limit(None, start + 9 * minute);
        assert_eq!(built.keep_time(start + 99 * minute), Limit::Open);
        built.limit(Some(30 * minute), start + 10 * minute);
        assert_eq!(built.seconds(start + 10 * minute), Some(20 * 60));
        built.limit(Some(5 * minute), start + 10 * minute);
        assert_eq!(built.seconds(start + 10 * minute), Some(60));
    }

    /// The two pools have none of the cards that do something in the draft:
    /// online there is nothing to pick them with.
    #[test]
    fn the_pools_have_no_cards_for_the_draft_itself() {
        for pool in [DraftPool::Cube, DraftPool::Sos] {
            let mut pod = DraftPod::new(pool);
            let cards = pod.pool.clone();
            pod.picks[0] = cards;
            assert_eq!(pod.special_actions(0), Vec::<&str>::new(), "{pool:?}");
        }
    }
}
