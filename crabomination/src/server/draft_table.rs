//! A draft at a lobby's table ([`TableSettings::draft`]): everyone there picks
//! from the same packs at once, in a pod of eight that bots fill up, builds a
//! deck of their picks, and plays it, as often as the table likes. Or a Sealed
//! one ([`LobbyFormat::Sealed`]): everyone opens six packs of their own, and it
//! goes on from there.
//!
//! This is the cards; the seats, who is in them and what they are told are the
//! lobby's (`server::lobby`).
//!
//! [`TableSettings::draft`]: crate::net::TableSettings::draft

use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::cube::{CardFactory, card_def};
use crate::draft::{DraftPod, DraftPool, PACK_SIZE, POD_SIZE, PickAction, bot_pick, is_free_land};
use crate::fra_mode::SealedSet;
use crate::net::{DraftView, LobbyFormat};
use crate::selfplay::{SEALED_PACKS, draft_deck_build, sealed_pool_of};
use crate::series::Deck;

/// How long a pick waits for a player who has dropped. After that a bot picks
/// for them until they are back.
pub(super) const DROPPED_PICK: Duration = Duration::from_secs(30);

/// What a table of `format` drafts from, if it can.
pub(super) fn pool(format: LobbyFormat) -> Option<DraftPool> {
    match format {
        LobbyFormat::Cube => Some(DraftPool::Cube),
        LobbyFormat::Sos => Some(DraftPool::Sos),
        LobbyFormat::Modern | LobbyFormat::Commander | LobbyFormat::Sealed => None,
    }
}

/// How far a table's draft has come, or its Sealed pools.
pub(super) enum TableDraft {
    Picking(Picking),
    Opening(Opening),
    Built(Built),
}

/// A deck for each seat of the table, in the making. A thread each, because the
/// deck net takes its time, seconds in a debug build, and the lobby thread has
/// the other tables to see to.
struct Making(Vec<JoinHandle<Deck>>);

impl Making {
    /// `cards`: what each seat's is made of.
    fn of<F: FnOnce() -> Vec<CardFactory> + Send + 'static>(cards: impl Iterator<Item = F>) -> Self {
        let make = |cards: F| {
            let thread = std::thread::Builder::new().name("table-deck".into()).stack_size(super::ENGINE_STACK_BYTES);
            thread.spawn(move || suggested(&cards())).expect("spawn a thread to build a deck")
        };
        Self(cards.map(make).collect())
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
        Self(Making::of((0..seats).map(|_| move || sealed_pool_of(set, super::lobby::random_u64(), SEALED_PACKS))))
    }

    /// The pools, once they are open: decks with everything still aside.
    pub(super) fn built(&mut self) -> Option<Built> {
        let bots = self.0.done()?;
        let pool = |deck: &Deck| {
            let mut side: Vec<_> = deck.main.iter().chain(&deck.side).cloned().collect();
            side.retain(|card| !is_free_land(card.name));
            Deck { main: Vec::new(), side }
        };
        Some(Built { decks: bots.iter().map(pool).collect(), ready: vec![false; bots.len()], bots })
    }
}

/// The packs are going round.
pub(super) struct Picking {
    pod: DraftPod,
    /// Which card of its pack each of the table's seats takes.
    taking: Vec<Option<usize>>,
    /// When it got that pack.
    since: Instant,
    /// After the last pick.
    decks: Option<Making>,
}

impl Picking {
    pub(super) fn new(pool: DraftPool, seats: usize, now: Instant) -> Self {
        Self { pod: DraftPod::new(pool), taking: vec![None; seats], since: now, decks: None }
    }

    /// Where in the pod a seat of the table sits: as far from the others as it
    /// can, with bots in between.
    fn place(&self, seat: usize) -> usize {
        seat * POD_SIZE / self.taking.len()
    }

    /// Which pick of the draft it is, from 1.
    fn pick(&self) -> u32 {
        (self.pod.pack_round - 1) * PACK_SIZE as u32 + self.pod.pick_in_round
    }

    /// `seat` takes the `card`th of its pack for `pick`. Not if that is over.
    pub(super) fn take(&mut self, seat: usize, pick: u32, card: usize) -> bool {
        let there = pick == self.pick() && card < self.pod.pack(self.place(seat)).len();
        if there {
            self.taking[seat] = Some(card);
        }
        there
    }

    /// Whether `seat` has yet to say what it takes.
    pub(super) fn open(&self, seat: usize) -> bool {
        self.taking[seat].is_none() && !self.pod.pack(self.place(seat)).is_empty()
    }

    /// When a seat has had its pack for `limit`.
    pub(super) fn due(&self, limit: Duration) -> Instant {
        self.since + limit
    }

    /// Give everyone their time again: nobody was there for a while.
    pub(super) fn restart_clock(&mut self, now: Instant) {
        self.since = now;
    }

    /// Whether every card is taken, and the decks are being built.
    pub(super) fn over(&self) -> bool {
        self.decks.is_some()
    }

    /// The decks, once it is [over](Self::over) and they are all done.
    pub(super) fn built(&mut self) -> Option<Built> {
        let decks = self.decks.as_mut()?.done()?;
        Some(Built { decks, ready: vec![false; self.taking.len()], bots: Vec::new() })
    }

    /// Everyone takes their card, bots for who hasn't said which, and the
    /// packs move on at `now`, until there are none left.
    pub(super) fn pass(&mut self, now: Instant) {
        let taking: Vec<_> = self.taking.iter_mut().map(Option::take).collect();
        let takes = taking.into_iter().enumerate().filter_map(|(seat, card)| {
            let place = self.place(seat);
            // Not `None`, which the pod would have a bot use its cards'
            // abilities for.
            let card = card.or_else(|| bot_pick(self.pod.pack(place), &self.pod.picks[place]))?;
            Some((place, PickAction::Take(card)))
        });
        let takes: Vec<_> = takes.collect();
        self.since = now;
        if !self.pod.advance_all(takes) {
            let picks = |seat| {
                let picks = self.pod.picks[self.place(seat)].clone();
                move || picks
            };
            self.decks = Some(Making::of((0..self.taking.len()).map(picks)));
        } else if self.pod.pack(0).len() == 1 {
            // The last card of a pack is nobody's choice.
            self.pass(now);
        }
    }

    /// The draft as `seat` sees it. `waiting`: the seats it is waiting for.
    pub(super) fn view(&self, seat: usize, waiting: Vec<usize>, due: Option<Instant>, now: Instant) -> DraftView {
        let place = self.place(seat);
        let names = |cards: &[CardFactory]| cards.iter().map(|f| card_def(*f).name.to_string()).collect();
        DraftView {
            pick: self.pick(),
            pack: names(self.pod.pack(place)),
            taking: self.taking[seat],
            picks: names(&self.pod.picks[place]),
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

/// The draft is over, or the packs are open, and there is a deck for each of
/// the table's seats.
pub(super) struct Built {
    /// In Sealed one has no main deck until its player has built it.
    pub(super) decks: Vec<Deck>,
    /// The players who are ready to play theirs.
    pub(super) ready: Vec<bool>,
    /// Sealed: what a bot plays of each seat's pool.
    bots: Vec<Deck>,
}

impl Built {
    /// Whether `seat` has a deck to play.
    pub(super) fn has_deck(&self, seat: usize) -> bool {
        !self.decks[seat].main.is_empty()
    }

    /// For the next game: a deck in every seat, a bot's where nobody has built
    /// one, and nobody ready for the game after it.
    pub(super) fn into_next_game(mut self) -> Self {
        self.ready.fill(false);
        for (deck, bots) in self.decks.iter_mut().zip(&self.bots).filter(|(deck, _)| deck.main.is_empty()) {
            *deck = bots.clone();
        }
        self
    }
}

/// `was`, a player's deck and the rest of what they drafted or opened, divided
/// as in the decklist `text`; or why it can't be, in brief. Basic lands come and
/// go.
pub(super) fn rebuilt(was: &Deck, text: &str) -> Result<Deck, String> {
    use crate::format::{Format, error_summary, validate_deck};
    let read = crate::decklist::parse_decklist(text);
    if !read.unknown.is_empty() {
        return Err(format!("not cards of yours: {}", error_summary(&read.unknown, 4)));
    }
    let mut new = Deck::new(&read.main, &read.sideboard);
    new.side.retain(|card| !is_free_land(card.name));
    let picks = |deck: &Deck| {
        let mut names: Vec<_> = deck.main.iter().chain(&deck.side).map(|card| card.name).collect();
        names.retain(|name| !is_free_land(name));
        names.sort_unstable();
        names
    };
    if picks(&new) != picks(was) {
        return Err("those aren't the cards you have to build with".into());
    }
    let main: Vec<_> = new.main.iter().map(|card| (**card).clone()).collect();
    validate_deck(&main, Format::Draft).map_err(|errs| error_summary(&errs, 3))?;
    Ok(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(cards: &[std::sync::Arc<crate::card::CardDefinition>]) -> Vec<&'static str> {
        cards.iter().map(|card| card.name).collect()
    }

    /// Two players see their own packs, which are the ones the other had four
    /// picks ago, and end up with a deck each of what they took.
    #[test]
    fn two_players_draft_from_the_same_packs() {
        let start = Instant::now();
        let mut draft = Picking::new(DraftPool::Cube, 2, start);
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
            assert_eq!(views[0].round_and_pick(), ((pick - 1) / 15 + 1, (pick - 1) % 15 + 1));
            assert_eq!(views[0].pack.len() as u32, 16 - views[0].round_and_pick().1);
            // The first round goes to the left: what seat 1 passes on now is
            // seat 0's in four.
            if pick == 1 {
                left = views[1].pack[1..].to_vec();
            } else if pick == 5 {
                assert!(views[0].pack.iter().all(|card| left.contains(card)), "{left:?}");
            }
            for (seat, view) in views.iter().enumerate() {
                assert!(draft.open(seat));
                assert!(!draft.take(seat, pick + 1, 0) && !draft.take(seat, pick, view.pack.len()));
                assert!(draft.take(seat, pick, view.pack.len() - 1) && draft.take(seat, pick, 0), "another instead");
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
            let last = &draft.pod.picks[draft.place(seat)][44];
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

    /// Someone who doesn't say what they take gets what a bot would.
    #[test]
    fn a_pick_nobody_made_is_a_bots() {
        let start = Instant::now();
        let mut draft = Picking::new(DraftPool::Sos, 3, start);
        assert_eq!([0, 1, 2].map(|seat| draft.place(seat)), [0, 2, 5]);
        let limit = Duration::from_secs(60);
        let view = draft.view(2, vec![0, 2], Some(draft.due(limit)), start + Duration::from_millis(500));
        assert_eq!((view.seconds, view.waiting), (Some(60), vec![0, 2]));
        let bots = bot_pick(draft.pod.pack(5), &[]).unwrap();
        draft.pass(start + limit);
        assert!(!draft.over() && draft.built().is_none());
        let after = draft.view(2, vec![], Some(draft.due(limit)), start + limit);
        assert_eq!((after.pick, after.picks, after.seconds), (2, vec![view.pack[bots].clone()], Some(60)));
    }

    #[test]
    fn a_deck_is_rebuilt_from_its_own_picks_and_any_basics() {
        let deck = "Deck\n1 Shock\n2 Duress\n20 Swamp\n17 Mountain\n\nSideboard\n1 Shock\n1 Grizzly Bears\n";
        let read = crate::decklist::parse_decklist(deck);
        let was = Deck::new(&read.main, &read.sideboard);
        let new = "Deck\n2 Shock\n38 Mountain\n\nSideboard\n2 Duress\n1 Grizzly Bears\n5 Island\n";
        let new = rebuilt(&was, new).unwrap();
        assert_eq!((new.main.len(), names(&new.side)), (40, vec!["Duress", "Duress", "Grizzly Bears"]));
        let why = |list: &str| rebuilt(&was, list).err().unwrap();
        let side = "\nSideboard\n2 Duress\n1 Grizzly Bears";
        assert!(why(&format!("3 Shock\n37 Mountain{side}")).contains("aren't the cards you have"));
        assert!(why("2 Shock\n38 Mountain").contains("aren't the cards you have"), "none are lost");
        assert!(why(&format!("2 Shock\n37 Mountain{side}")).contains("40"));
        assert!(why(&format!("2 Shock\n1 Colossal Dreadnaut\n38 Mountain{side}")).contains("Colossal"));
        // As it goes back and forth.
        assert!(rebuilt(&was, &was.list()).is_ok());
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
            assert!(rebuilt(&built.decks[0], &list).is_err(), "no deck yet");
            let bots = built.bots[0].list();
            assert!(rebuilt(&built.decks[0], &bots).is_ok_and(|deck| deck.main.len() == 40), "{bots}");

            // One player has built theirs when the game starts.
            let mut built = built;
            built.decks[1] = Deck { main: built.bots[1].main[..39].to_vec(), side: Vec::new() };
            built.ready[1] = true;
            let built = built.into_next_game();
            assert_eq!([0, 1].map(|seat| (built.decks[seat].main.len(), built.ready[seat])), [(40, false), (39, false)]);
        }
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
