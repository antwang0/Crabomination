//! A networked match's empty chairs: players who dropped and may come back,
//! or are connected and have stopped playing, and the bots that play for them
//! meanwhile.
//!
//! A player who drops has [`MatchOptions::reconnect_grace`] to come back
//! before they concede, or as long as they need if the game was put aside and
//! they have yet to come back to it (`aside`). Until then the others may have a bot take the seat
//! ([`ClientMsg::VoteForBot`]): it sits down once more than half of those
//! still playing want one, though never before the player has been gone for
//! [`BOT_AFTER`], as most are back sooner. The seat stays theirs: whenever
//! they return, they play on from where the bot has got to.
//!
//! Someone who is connected counts as gone once the game has waited for them for
//! [`IDLE_AFTER`] without a sign of life ([`ClientMsg::Here`]): the others can
//! have a bot play for them too, but they don't concede.
//!
//! [`MatchOptions::reconnect_grace`]: super::MatchOptions::reconnect_grace
//! [`ClientMsg::VoteForBot`]: crate::net::ClientMsg::VoteForBot
//! [`ClientMsg::Here`]: crate::net::ClientMsg::Here

use std::time::Duration;

use web_time::Instant;

use serde::{Deserialize, Serialize};

use super::Bot;
use crate::game::GameState;
use crate::look::Look;
use crate::net::{Absence, AbsentSeat, NO_HURRY};
use crate::player::Player;

/// How long a player has been gone at least when a bot sits down for them.
pub const BOT_AFTER: Duration = Duration::from_secs(10);

/// How long the game waits for a player without a word from them before it says
/// that they may not be there.
pub const IDLE_AFTER: Duration = Duration::from_secs(60);

/// Where the bots come from.
pub struct StandIn {
    pub bot: Box<dyn Fn() -> Box<dyn Bot> + Send>,
    /// [`BOT_AFTER`], but for tests.
    pub after: Duration,
    /// [`IDLE_AFTER`], but for tests.
    pub idle_after: Duration,
}

impl StandIn {
    pub fn new(bot: impl Fn() -> Box<dyn Bot> + Send + 'static) -> Self {
        Self { bot: Box::new(bot), after: BOT_AFTER, idle_after: IDLE_AFTER }
    }
}

/// A player who dropped, with no bot in their seat.
struct Gone {
    since: Instant,
    /// When they concede. `None`: never, they have yet to come back to a game
    /// that was put aside (`aside`).
    until: Option<Instant>,
    /// Who wants a bot to play for them.
    votes: Vec<usize>,
}

enum Chair {
    Gone(Gone),
    /// Its player is connected, but seems to be away from the game.
    Idle {
        votes: Vec<usize>,
        /// The latest of them.
        voted: Instant,
    },
    /// A bot has it, from this turn and undo point on.
    Bot { turn: u32, point: u64 },
}

/// Which seats are without their player.
pub(super) struct Chairs {
    chairs: Vec<Option<Chair>>,
    stand_in: Option<StandIn>,
    /// Whoever has had a bot in their seat, or came to it from a record: only
    /// there can the state say someone else has it ([`Self::set_up`]).
    changed: Vec<bool>,
    /// Those who came after the start to play for a bot (`late`).
    late: Vec<Option<(String, Look)>>,
}

/// How someone comes back to their seat ([`Chairs::come_back`]).
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Back {
    /// It was empty.
    InTime,
    /// A bot has played for them from this turn on.
    AfterBot(u32),
}

/// How many of `voters` make more than half of them.
fn needed(voters: &[usize]) -> usize {
    if voters.is_empty() { 0 } else { voters.len() / 2 + 1 }
}

impl Chairs {
    pub fn new(seats: usize, stand_in: Option<StandIn>) -> Self {
        Self { chairs: (0..seats).map(|_| None).collect(), stand_in, changed: vec![false; seats], late: vec![None; seats] }
    }

    /// `seat`'s player is gone from now on, and concedes after `grace`. If they
    /// were away before that, whoever wanted a bot still does.
    pub fn leave(&mut self, seat: usize, grace: Duration) {
        let votes = match self.chairs[seat].take() {
            Some(Chair::Idle { votes, .. }) => votes,
            _ => Vec::new(),
        };
        let since = Instant::now();
        self.chairs[seat] = Some(Chair::Gone(Gone { since, until: Some(since + grace), votes }));
    }

    /// `seat`'s player has yet to come back to a game that was put aside.
    pub fn expect(&mut self, seat: usize) {
        self.chairs[seat] = Some(Chair::Gone(Gone { since: Instant::now(), until: None, votes: Vec::new() }));
    }

    /// Whether `seat`'s player has as long as they need to come back: their
    /// time to move hasn't begun.
    pub fn no_hurry(&self, seat: usize) -> bool {
        matches!(self.chairs.get(seat), Some(Some(Chair::Gone(Gone { until: None, .. }))))
    }

    /// `seat`'s player is back, if they were gone or a bot has their seat.
    pub fn come_back(&mut self, seat: usize) -> Option<Back> {
        match self.chairs[seat].take()? {
            Chair::Gone(_) => Some(Back::InTime),
            Chair::Bot { turn, .. } => Some(Back::AfterBot(turn)),
            Chair::Idle { .. } => None,
        }
    }

    /// How long the game waits for someone before they count as idle. `None`
    /// where no bot can take over.
    pub fn idle_after(&self) -> Option<Duration> {
        self.stand_in.as_ref().map(|s| s.idle_after)
    }

    /// `seat`'s player is connected and seems not to be there.
    pub fn idle(&mut self, seat: usize) {
        if self.chairs[seat].is_none() {
            self.chairs[seat] = Some(Chair::Idle { votes: Vec::new(), voted: Instant::now() });
        }
    }

    /// `seat`'s player is there after all.
    pub fn stirred(&mut self, seat: usize) {
        self.chairs[seat].take_if(|chair| matches!(chair, Chair::Idle { .. }));
    }

    /// Whether `seat` is without its player, also if a bot has it. They have no
    /// say then.
    pub fn is_away(&self, seat: usize) -> bool {
        self.chairs[seat].is_some()
    }

    /// Whether `seat` waits for its player, with nobody in it.
    pub fn is_empty(&self, seat: usize) -> bool {
        matches!(self.chairs[seat], Some(Chair::Gone(_)))
    }

    /// Whether a bot plays for `seat`'s player.
    pub fn has_bot(&self, seat: usize) -> bool {
        matches!(self.chairs.get(seat), Some(Some(Chair::Bot { .. })))
    }

    /// Someone away who still played themselves when undo point `id` was
    /// kept.
    pub fn whose_moves(&self, id: u64) -> Option<usize> {
        self.chairs.iter().position(|chair| matches!(chair, Some(Chair::Bot { point, .. }) if id <= *point))
    }

    /// Nobody was at the table for `long`. Nobody could be asked for a bot
    /// then, so it isn't taken off anyone's time.
    pub fn put_off(&mut self, long: Duration) {
        for until in self.gone_mut().filter_map(|gone| gone.until.as_mut()) {
            *until += long;
        }
    }

    fn gone(&self) -> impl Iterator<Item = (usize, &Gone)> {
        self.chairs.iter().enumerate().filter_map(|(seat, chair)| match chair {
            Some(Chair::Gone(gone)) => Some((seat, gone)),
            _ => None,
        })
    }

    fn gone_mut(&mut self) -> impl Iterator<Item = &mut Gone> {
        self.chairs.iter_mut().filter_map(|chair| match chair {
            Some(Chair::Gone(gone)) => Some(gone),
            _ => None,
        })
    }

    /// See who is missing. Whoever is out of the game no longer is, and a
    /// take-back can bring back someone who had conceded for being away
    /// `grace` long: they have that again.
    pub fn go_round(
        &mut self,
        state: &GameState,
        connected: &[bool],
        bots: &[Option<Box<dyn Bot>>],
        grace: Duration,
    ) {
        for (seat, player) in state.players.iter().enumerate() {
            if player.eliminated {
                self.chairs[seat].take_if(|chair| !matches!(chair, Chair::Bot { .. }));
            } else if bots[seat].is_none() && !connected[seat] && self.chairs[seat].is_none() {
                self.leave(seat, grace);
            }
        }
    }

    /// Someone whose time is up, who is waited for no longer.
    pub fn time_up(&mut self, now: Instant) -> Option<usize> {
        let (seat, _) = self.gone().find(|(_, gone)| gone.until.is_some_and(|until| until <= now))?;
        self.chairs[seat] = None;
        Some(seat)
    }

    /// `by` wants a bot to play for `seat`, or no longer does.
    pub fn vote(&mut self, by: usize, seat: usize, yes: bool) {
        let votes = match self.chairs.get_mut(seat) {
            Some(Some(Chair::Gone(gone))) => &mut gone.votes,
            Some(Some(Chair::Idle { votes, voted })) => {
                if yes && !votes.contains(&by) {
                    *voted = Instant::now();
                }
                votes
            }
            _ => return,
        };
        votes.retain(|&s| s != by);
        if yes {
            votes.push(by);
        }
    }

    /// When a bot takes this chair, if that is agreed: whoever dropped has had
    /// so long since then, and whoever only seems away so long to say no.
    fn bot_at(&self, chair: &Chair, voters: &[usize]) -> Option<Instant> {
        let stand_in = self.stand_in.as_ref()?;
        let (votes, since) = match chair {
            Chair::Gone(gone) => (&gone.votes, gone.since),
            Chair::Idle { votes, voted } => (votes, *voted),
            Chair::Bot { .. } => return None,
        };
        let votes = votes.iter().filter(|by| voters.contains(by)).count();
        (votes > 0 && votes >= needed(voters)).then(|| since + stand_in.after)
    }

    /// When each chair that is to have a bot gets it.
    fn bots_at(&self, voters: &[usize]) -> impl Iterator<Item = (usize, Instant)> {
        let at = move |(seat, chair): (usize, &Option<Chair>)| Some((seat, self.bot_at(chair.as_ref()?, voters)?));
        self.chairs.iter().enumerate().filter_map(at)
    }

    /// The bot that sits down now, and where.
    pub fn next_bot(
        &mut self,
        voters: &[usize],
        turn: u32,
        point: u64,
        now: Instant,
    ) -> Option<(usize, Box<dyn Bot>)> {
        let (seat, _) = self.bots_at(voters).find(|(_, at)| *at <= now)?;
        self.chairs[seat] = Some(Chair::Bot { turn, point });
        self.changed[seat] = true;
        Some((seat, (self.stand_in.as_ref()?.bot)()))
    }

    /// When there is next something to do: a concession, or a bot.
    pub fn wake_at(&self, voters: &[usize]) -> Option<Instant> {
        self.bots_at(voters).map(|(_, at)| at).chain(self.gone().filter_map(|(_, gone)| gone.until)).min()
    }

    /// What the table hears of it. Nothing where no bot can take over: the
    /// notices in the log say the rest.
    pub fn absent(&self, state: &GameState, voters: &[usize], now: Instant) -> Vec<AbsentSeat> {
        if self.stand_in.is_none() {
            return Vec::new();
        }
        // Rounded up, so that it says 0 when it is over.
        let secs = |at: Instant| at.saturating_duration_since(now).as_millis().div_ceil(1000) as u32;
        let counted = |votes: &[usize]| votes.iter().copied().filter(|by| voters.contains(by)).collect();
        let (needed, bot_in) = (needed(voters), |chair: &Chair| self.bot_at(chair, voters).map(secs));
        let absence = |chair: &Chair| match chair {
            Chair::Bot { .. } => Absence::Bot,
            Chair::Gone(gone) => Absence::Gone {
                seconds: gone.until.map_or(NO_HURRY, secs),
                votes: counted(&gone.votes),
                needed,
                bot_in: bot_in(chair),
            },
            Chair::Idle { votes, .. } => Absence::Idle { votes: counted(votes), needed, bot_in: bot_in(chair) },
        };
        let absent = |(seat, chair): (usize, &Option<Chair>)| Some(AbsentSeat { seat, absence: absence(chair.as_ref()?) });
        self.chairs.iter().enumerate().filter(|(seat, _)| !state.players[*seat].eliminated).filter_map(absent).collect()
    }

    /// `seat` is no longer a bot's own, but `name`'s.
    pub fn sit_down(&mut self, seat: usize, name: String, look: Look) {
        self.changed[seat] = true;
        self.late[seat] = Some((name, look));
    }

    /// Someone else may have had `seat` when the record was written.
    pub fn came_from_record(&mut self, seat: usize) {
        self.changed[seat] = true;
    }

    /// See to it that `state` has every seat set up for who plays it: also
    /// after a take-back, to a time when that was someone else.
    pub fn set_up(&self, state: &mut GameState, bots: &[Option<Box<dyn Bot>>]) {
        for (seat, bot) in bots.iter().enumerate().filter(|(seat, _)| self.changed[*seat]) {
            let player = &mut state.players[seat];
            if let Some((name, look)) = self.late[seat].as_ref().filter(|(name, _)| *name != player.name) {
                player.name.clone_from(name);
                player.look.clone_from(look);
                super::game_record::sits(seat, name, look);
            }
            let was = SeatFlags::of(player);
            match bot {
                Some(bot) => {
                    SeatFlags::default().put(player);
                    bot.push_seat_flags(player);
                }
                None => SeatFlags::PERSON.put(player),
            }
            let now = SeatFlags::of(player);
            if now != was {
                super::game_record::seat_flags(seat, &now);
            }
        }
    }
}

/// What the engine reads off a seat about who plays it: a person taps their
/// own lands, and a bot has settings ([`Bot::push_seat_flags`]). They change
/// what an action does, so a record has them wherever they change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SeatFlags {
    pub manual_mana: bool,
    pub smart_tap: bool,
    pub converge_rarest: bool,
    pub hostile_player_targets: bool,
    pub duel_sinks: bool,
    pub tap_timing: bool,
    pub color_fixing: bool,
    pub gy_value_picks: bool,
    pub rating_fixes: u32,
}

impl SeatFlags {
    pub const PERSON: SeatFlags = SeatFlags {
        manual_mana: true,
        smart_tap: false,
        converge_rarest: false,
        hostile_player_targets: false,
        duel_sinks: false,
        tap_timing: false,
        color_fixing: false,
        gy_value_picks: false,
        rating_fixes: 0,
    };

    pub fn of(p: &Player) -> Self {
        SeatFlags {
            manual_mana: p.manual_mana,
            smart_tap: p.smart_tap,
            converge_rarest: p.converge_rarest,
            hostile_player_targets: p.hostile_player_targets,
            duel_sinks: p.duel_sinks,
            tap_timing: p.tap_timing,
            color_fixing: p.color_fixing,
            gy_value_picks: p.gy_value_picks,
            rating_fixes: p.rating_fixes,
        }
    }

    pub fn put(self, p: &mut Player) {
        p.manual_mana = self.manual_mana;
        p.smart_tap = self.smart_tap;
        p.converge_rarest = self.converge_rarest;
        p.hostile_player_targets = self.hostile_player_targets;
        p.duel_sinks = self.duel_sinks;
        p.tap_timing = self.tap_timing;
        p.color_fixing = self.color_fixing;
        p.gy_value_picks = self.gy_value_picks;
        p.rating_fixes = self.rating_fixes;
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::thread::{self, JoinHandle};

    use super::*;
    use crate::catalog;
    use crate::game::{GameAction, GameEvent, TurnStep};
    use crate::net::{ClientMsg, ClientView, LobbyFormat, ServerMsg, TableSettings};
    use crate::server::game_record::{self, Journal, Line, SeatRecord, TableRecord};
    use crate::server::tests::{drain_initial, next_where};
    use crate::server::{
        run_match_with, seat_pair, ClientChannel, HeuristicBot, MatchOptions, MatchOutcome, SeatChannel, SeatOccupant,
    };

    fn bots() -> Option<StandIn> {
        Some(StandIn { after: AFTER, ..StandIn::new(|| Box::new(HeuristicBot::new())) })
    }

    const AFTER: Duration = Duration::from_millis(200);

    /// Votes count from whoever is still playing, more than half of them, and
    /// a bot sits down no sooner than it may.
    #[test]
    fn most_of_the_table_has_to_want_a_bot() {
        let state = crate::game::multi_player_game(5);
        let mut chairs = Chairs::new(5, bots());
        let start = Instant::now();
        chairs.leave(0, Duration::from_secs(60));
        let gone = |chairs: &Chairs, voters: &[usize]| match chairs.absent(&state, voters, start).as_slice() {
            [AbsentSeat { seat: 0, absence: Absence::Gone { votes, needed, bot_in, .. } }] => {
                (votes.clone(), *needed, bot_in.is_some())
            }
            other => panic!("expected seat 0 to be waited for, got {other:?}"),
        };
        let table = [1, 2, 3, 4];
        for by in [1, 2, 2, 4] {
            chairs.vote(by, 0, true);
        }
        assert_eq!(gone(&chairs, &table), (vec![1, 2, 4], 3, true));
        chairs.vote(4, 0, false);
        assert_eq!(gone(&chairs, &table), (vec![1, 2], 3, false), "two of four aren't most of them");
        assert_eq!(gone(&chairs, &[1, 2, 3]), (vec![1, 2], 2, true), "two of three are");
        assert_eq!(gone(&chairs, &[1, 3]), (vec![1], 2, false), "and a player who left has no say");
        assert_eq!(gone(&chairs, &[]), (vec![], 0, false));

        let table = [1, 2, 3];
        assert!(chairs.next_bot(&table, 1, 0, start).is_none(), "not yet");
        let at = chairs.wake_at(&table).unwrap();
        assert!(at >= start + AFTER);
        assert_eq!(chairs.next_bot(&table, 4, 0, at).map(|(seat, _)| seat), Some(0));
        assert_eq!(chairs.absent(&state, &table, at), [AbsentSeat { seat: 0, absence: Absence::Bot }]);
        assert_eq!(chairs.wake_at(&table), None, "a bot can play for as long as it takes");
        assert_eq!(chairs.come_back(0), Some(Back::AfterBot(4)));
        assert!(chairs.absent(&state, &table, at).is_empty());
    }

    /// Without the votes they concede when their time is up, and the time
    /// nobody was there to vote isn't taken off it.
    #[test]
    fn time_with_nobody_at_the_table_does_not_count() {
        let mut chairs = Chairs::new(3, bots());
        chairs.leave(0, Duration::from_secs(60));
        chairs.vote(1, 0, true);
        let until = chairs.wake_at(&[1, 2]).unwrap();
        chairs.put_off(Duration::from_secs(40));
        assert_eq!(chairs.time_up(until), None);
        assert_eq!(chairs.time_up(until + Duration::from_secs(40)), Some(0));
        assert_eq!(chairs.time_up(until + Duration::from_secs(40)), None, "once");
    }

    struct Table {
        clients: Vec<Option<ClientChannel>>,
        reattach: mpsc::Sender<(usize, SeatChannel)>,
        game: JoinHandle<MatchOutcome>,
    }

    /// A game of `seats` people, seat 0 to play in its main phase, with an
    /// elf in hand and the Forest to cast it.
    fn table(seats: usize, options: impl FnOnce(MatchOptions) -> MatchOptions + Send + 'static) -> Table {
        let mut state = crate::game::multi_player_game(seats);
        state.step = TurnStep::PreCombatMain;
        for seat in 0..seats {
            for _ in 0..30 {
                state.add_card_to_library(seat, catalog::forest());
            }
        }
        state.add_card_to_battlefield(0, catalog::forest());
        state.add_card_to_hand(0, catalog::llanowar_elves());
        let (servers, clients): (Vec<_>, Vec<_>) = (0..seats).map(|_| seat_pair()).unzip();
        let table = seat(state, servers.into_iter().map(SeatOccupant::Human).collect(), options);
        clients.iter().for_each(drain_initial);
        Table { clients: clients.into_iter().map(Some).collect(), ..table }
    }

    fn seat(
        state: GameState,
        occupants: Vec<SeatOccupant>,
        options: impl FnOnce(MatchOptions) -> MatchOptions + Send + 'static,
    ) -> Table {
        let (reattach, reattach_rx) = mpsc::channel();
        let clients = occupants.iter().map(|_| None).collect();
        let game = thread::spawn(move || {
            let options = options(MatchOptions {
                reattach_rx: Some(reattach_rx),
                reconnect_grace: Duration::from_secs(2),
                stand_in: bots(),
                action_timeout: None,
                chess_clock: None,
                ..MatchOptions::default()
            });
            run_match_with(state, occupants, vec![], options)
        });
        Table { clients, reattach, game }
    }

    impl Table {
        fn at(&self, seat: usize) -> &ClientChannel {
            self.clients[seat].as_ref().expect("at the table")
        }

        fn leave(&mut self, seat: usize) {
            self.clients[seat] = None;
        }

        fn come_back(&mut self, seat: usize) {
            let (server, client) = seat_pair();
            self.reattach.send((seat, server)).unwrap();
            assert!(matches!(client.rx.recv().unwrap(), ServerMsg::YourSeat(s) if s == seat));
            self.clients[seat] = Some(client);
        }

        fn say(&self, seat: usize, msg: ClientMsg) {
            self.at(seat).tx.send(msg).unwrap();
        }

        fn vote(&self, by: usize, seat: usize) {
            self.say(by, ClientMsg::VoteForBot { seat, yes: true });
        }

        /// The next news of who is away, as `seat` hears it.
        fn absent(&self, seat: usize) -> Vec<AbsentSeat> {
            match next_where(self.at(seat), |m| matches!(m, ServerMsg::Absent { .. })) {
                ServerMsg::Absent { seats } => seats,
                _ => unreachable!(),
            }
        }

        fn notice(&self, seat: usize) -> String {
            match next_where(self.at(seat), |m| matches!(m, ServerMsg::Notice { .. })) {
                ServerMsg::Notice { text } => text,
                _ => unreachable!(),
            }
        }

        /// Everyone at the table passes, until `seat` sees what `done` looks
        /// for.
        fn pass_until(&self, seat: usize, done: impl Fn(&ClientView) -> bool) -> ClientView {
            loop {
                let msg = next_where(self.at(seat), |m| matches!(m, ServerMsg::Update { .. } | ServerMsg::View(_)));
                let (ServerMsg::Update { view, .. } | ServerMsg::View(view)) = msg else { unreachable!() };
                if done(&view) {
                    return *view;
                }
                if self.clients[view.priority].is_some() {
                    self.say(view.priority, ClientMsg::SubmitAuto(GameAction::PassPriority));
                }
            }
        }
    }

    fn has_elf(view: &ClientView) -> bool {
        view.battlefield.iter().any(|p| p.name == "Llanowar Elves" && p.controller == 0)
    }

    fn records(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("crab-stand-in-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Seat 0 drops, the other two want a bot, it casts what it was dealt, and
    /// the player comes back to that. A take-back to before the bot has to
    /// wait for them. The record has all of it, down to who taps the lands.
    #[test]
    fn a_bot_plays_until_the_player_is_back() {
        let dir = records("back");
        let here = dir.clone();
        let mut t = table(3, move |options| {
            game_record::record_this_thread_in(here);
            options
        });
        // Something for seat 1 to take back.
        t.say(0, ClientMsg::SubmitAuto(GameAction::PassPriority));
        next_where(t.at(1), |m| matches!(m, ServerMsg::Update { .. }));
        t.say(1, ClientMsg::SubmitAction(GameAction::PassPriority));
        next_where(t.at(1), |m| matches!(m, ServerMsg::UndoPoints(_)));

        let dropped = Instant::now();
        t.leave(0);
        let gone = |by: &[usize], coming: bool| {
            let seats = t.absent(1);
            let [AbsentSeat { seat: 0, absence: Absence::Gone { votes, needed: 2, bot_in, .. } }] = seats.as_slice()
            else {
                panic!("expected seat 0 to be waited for, got {seats:?}");
            };
            assert_eq!((votes.as_slice(), bot_in.is_some()), (by, coming));
        };
        gone(&[], false);
        t.vote(1, 0);
        gone(&[1], false);
        t.vote(2, 0);
        gone(&[1, 2], true);
        assert_eq!(t.notice(1), "A bot plays for P0 until they're back");
        assert!(dropped.elapsed() >= AFTER, "they could have been back sooner");
        assert_eq!(t.absent(1), [AbsentSeat { seat: 0, absence: Absence::Bot }]);

        t.say(1, ClientMsg::RequestUndo { to: None });
        match next_where(t.at(1), |m| matches!(m, ServerMsg::ActionError(_) | ServerMsg::Rewound { .. })) {
            ServerMsg::ActionError(e) => assert!(e.contains("before a bot played for P0"), "{e}"),
            other => panic!("seat 0 didn't agree to that, got {other:?}"),
        }

        t.say(2, ClientMsg::SubmitAuto(GameAction::PassPriority));
        t.pass_until(1, has_elf);
        t.come_back(0);
        assert_eq!(t.notice(1), "P0 is back");
        assert_eq!(t.absent(1), []);
        match next_where(t.at(0), |m| matches!(m, ServerMsg::View(_))) {
            ServerMsg::View(view) => assert!(has_elf(&view), "where the bot has got to"),
            _ => unreachable!(),
        }
        assert_eq!(t.notice(0), "You're back. A bot has played for you since turn 1.");

        // And with everyone there, they can agree to go back that far.
        t.say(1, ClientMsg::RequestUndo { to: None });
        next_where(t.at(0), |m| matches!(m, ServerMsg::UndoRequested { by: 1, .. }));
        t.say(0, ClientMsg::RespondUndo { accept: true });
        t.say(2, ClientMsg::RespondUndo { accept: true });
        next_where(t.at(1), |m| matches!(m, ServerMsg::Rewound { .. }));
        let view = t.pass_until(1, |view| view.step == TurnStep::PostCombatMain && view.priority == 0);
        assert!(!has_elf(&view), "nobody plays for them any more");
        t.say(1, ClientMsg::SubmitAction(GameAction::Concede));
        t.say(2, ClientMsg::SubmitAction(GameAction::Concede));
        assert_eq!(t.game.join().unwrap().winner, Some(Some(0)));

        let file = std::fs::read_dir(&dir).unwrap().next().expect("a record").unwrap().path();
        let rec = game_record::load(&file).unwrap();
        let hands: Vec<bool> = rec
            .lines
            .iter()
            .filter_map(|line| match line {
                Line::Seat { seat: 0, flags } => Some(flags.manual_mana),
                _ => None,
            })
            .collect();
        assert_eq!(hands, [false, true], "the bot's, then the player's");
        let end = game_record::replay(&rec, rec.lines.len(), |_, _, _| {}).unwrap();
        assert!(end.is_game_over() && end.players[0].manual_mana);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Someone who is connected and does nothing: the others can have a bot play
    /// for them, and one click has their seat back. Leaving doesn't end their
    /// game while the bot is there.
    #[test]
    fn a_bot_plays_for_someone_who_does_nothing() {
        // Long enough that a busy computer's pauses don't pass for idling.
        let idle_after = Duration::from_secs(1);
        let mut t = table(3, move |options| MatchOptions {
            stand_in: bots().map(|b| StandIn { idle_after, after: Duration::from_millis(50), ..b }),
            ..options
        });
        let began = Instant::now();
        let idle = |seats: Vec<AbsentSeat>| match seats.as_slice() {
            [AbsentSeat { seat: 0, absence: Absence::Idle { votes, needed: 2, bot_in } }] => (votes.clone(), bot_in.is_some()),
            other => panic!("expected seat 0 to be idle, got {other:?}"),
        };
        // They only look at the board for a while.
        std::thread::sleep(idle_after / 2);
        t.say(0, ClientMsg::Here);
        assert_eq!(idle(t.absent(1)), (vec![], false));
        assert!(began.elapsed() >= idle_after * 3 / 2);
        assert_eq!(idle(t.absent(0)), (vec![], false), "and they are told");
        t.vote(1, 0);
        assert_eq!(idle(t.absent(1)), (vec![1], false));
        // A word from them, whatever it is.
        t.vote(0, 0);
        assert_eq!(t.absent(1), []);
        assert_eq!(idle(t.absent(1)), (vec![], false), "and then nothing again");
        t.vote(1, 0);
        t.vote(2, 0);
        t.pass_until(1, has_elf);
        // What their client does by itself doesn't take the seat back.
        t.say(0, ClientMsg::SubmitAuto(GameAction::PassPriority));
        t.leave(0);
        assert_eq!(next_notice(&t, 1, "disconnected"), "P0 disconnected — the bot goes on for them");
        t.come_back(0);
        assert_eq!(next_notice(&t, 1, "back"), "P0 is back");
        t.say(1, ClientMsg::SubmitAction(GameAction::Concede));
        t.say(2, ClientMsg::SubmitAction(GameAction::Concede));
        assert_eq!(t.game.join().unwrap().winner, Some(Some(0)));
    }

    /// The seat is theirs again at a click, while they are connected all along.
    #[test]
    fn a_click_has_the_seat_back_from_the_bot() {
        let t = table(2, |options| MatchOptions {
            stand_in: bots().map(|b| StandIn { idle_after: Duration::from_millis(50), after: Duration::ZERO, ..b }),
            ..options
        });
        while !matches!(t.absent(1).as_slice(), [AbsentSeat { seat: 0, .. }]) {}
        t.vote(1, 0);
        t.pass_until(1, has_elf);
        t.say(0, ClientMsg::Here);
        assert_eq!(next_notice(&t, 0, "You're back"), "You're back. A bot has played for you since turn 1.");
        t.say(1, ClientMsg::SubmitAction(GameAction::Concede));
        assert_eq!(t.game.join().unwrap().winner, Some(Some(0)));
    }

    /// The next notice with `word` in it that `seat` gets.
    fn next_notice(t: &Table, seat: usize, word: &str) -> String {
        loop {
            let text = t.notice(seat);
            if text.contains(word) {
                return text;
            }
        }
    }

    /// Two people and a bot: one makes a deal with the bot, which keeps it, and
    /// breaks it themselves. Everyone hears of both, someone watching too.
    #[test]
    fn the_table_hears_of_deals() {
        use crate::game::types::{Attack, AttackTarget};
        use crate::net::{Deal, DealStands, Mark, Promise};
        let mut state = crate::game::multi_player_game(3);
        state.step = TurnStep::PreCombatMain;
        for seat in 0..3 {
            for _ in 0..30 {
                state.add_card_to_library(seat, catalog::forest());
            }
        }
        let bear = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        state.clear_sickness(bear);
        let held = state.add_card_to_hand(0, catalog::forest());
        let ((s0, c0), (s1, c1)) = (seat_pair(), seat_pair());
        let bot = SeatOccupant::Bot(Box::new(HeuristicBot::new()));
        let (watch, spectate_rx) = mpsc::channel();
        let occupants = vec![SeatOccupant::Human(s0), SeatOccupant::Human(s1), bot];
        let t = seat(state, occupants, |options| MatchOptions { spectate_rx: Some(spectate_rx), ..options });
        let t = Table { clients: vec![Some(c0), Some(c1), None], ..t };
        let (server, watcher) = seat_pair();
        watch.send(crate::server::Watcher { name: "Eve".into(), channel: server }).unwrap();
        for c in [t.at(1), &watcher] {
            let names = next_where(c, |m| matches!(m, ServerMsg::Watchers { .. }));
            assert!(matches!(names, ServerMsg::Watchers { names } if names == ["Eve"]));
        }
        watcher.tx.send(ClientMsg::SubmitAction(GameAction::Concede)).unwrap();
        watcher.tx.send(ClientMsg::Chat { text: "Hi!".into() }).unwrap();
        let said = next_where(t.at(0), |m| matches!(m, ServerMsg::Chat { .. }));
        assert!(matches!(&said, ServerMsg::Chat { seat: crate::net::SPECTATOR_SEAT, name, text } if name == "Eve" && text == "Hi!"));
        assert!(matches!(said.cut_for(11), Some(ServerMsg::Notice { text }) if text == "Eve (watching): Hi!"));

        // Not at a card in hand, which the others know nothing of.
        t.say(0, ClientMsg::Point { at: Mark::Card(held) });
        t.say(0, ClientMsg::Point { at: Mark::Card(bear) });
        let pointed = next_where(&watcher, |m| matches!(m, ServerMsg::Pointed { .. }));
        assert!(matches!(pointed, ServerMsg::Pointed { by: 0, at: Mark::Card(id) } if id == bear));

        let truce = Deal { ask: Promise::NoAttack, give: Promise::NoAttack };
        t.say(0, ClientMsg::OfferDeal { to: 2, deal: truce });
        assert!(next_notice(&t, 1, "deal").starts_with("P0 and P2 have a deal: "));
        let deals = |c: &ClientChannel| match next_where(c, |m| matches!(m, ServerMsg::Deals { .. })) {
            ServerMsg::Deals { deals } => deals,
            _ => unreachable!(),
        };
        assert!(matches!(deals(&watcher).as_slice(), [d] if d.stands == DealStands::Agreed));
        t.say(0, ClientMsg::OfferDeal { to: 1, deal: truce });
        // They may have yet to read of the first.
        let to_answer = |d: &crate::net::DealView| d.to == 1 && d.stands == DealStands::Offered;
        let offer = loop {
            if let Some(offer) = deals(t.at(1)).into_iter().find(to_answer) {
                break offer.id;
            }
        };
        t.say(1, ClientMsg::AnswerDeal { id: offer, accept: false });
        assert_eq!(next_notice(&t, 0, "turned"), "P1 turned down P0's deal");

        let at_bot = Attack { attacker: bear, target: AttackTarget::Player(2) };
        t.say(0, ClientMsg::SubmitAuto(GameAction::PassPriority));
        loop {
            let msg = next_where(t.at(0), |m| matches!(m, ServerMsg::Update { .. }));
            let ServerMsg::Update { view, .. } = msg else { unreachable!() };
            if view.step == TurnStep::DeclareAttackers && view.priority == 0 {
                break;
            }
            if view.priority < 2 {
                t.say(view.priority, ClientMsg::SubmitAuto(GameAction::PassPriority));
            }
        }
        t.say(0, ClientMsg::SubmitAction(GameAction::DeclareAttackers(vec![at_bot])));
        assert_eq!(next_notice(&t, 1, "broke"), "P0 broke the deal with P2");
        drop(t.clients);
        t.game.join().unwrap();
    }

    /// A bot that has no answer doesn't leave the others waiting: the server
    /// passes for it.
    #[test]
    fn a_stand_in_never_holds_up_the_game() {
        struct Lost;
        impl Bot for Lost {
            fn next_action(&mut self, _: &GameState, _: usize) -> Option<GameAction> {
                None
            }
        }
        let mut t = table(2, |options| MatchOptions {
            stand_in: Some(StandIn { after: Duration::ZERO, ..StandIn::new(|| Box::new(Lost)) }),
            ..options
        });
        t.leave(0);
        t.absent(1);
        t.vote(1, 0);
        t.pass_until(1, |view| view.turn == 2 && view.priority == 1);
        t.say(1, ClientMsg::SubmitAction(GameAction::Concede));
        assert_eq!(t.game.join().unwrap().winner, Some(Some(0)), "the seat is still in the game");
    }

    /// A server that goes down while a bot plays for someone waits for them
    /// when it is back, like for everyone else, and the record still tells the
    /// whole game.
    #[test]
    fn a_restarted_server_waits_for_the_player_again() {
        let dir = records("restart");
        let path = dir.join("match.jsonl");
        let human = |token: &str| SeatRecord::Human { token: token.into() };
        let record = TableRecord {
            format: LobbyFormat::Constructed,
            settings: TableSettings::default(),
            seats: vec![human("a"), human("b")],
        };
        let journal = Journal::new(path.clone(), record);
        let mut t = table(2, move |options| MatchOptions { journal: Some(journal), ..options });
        t.leave(0);
        t.absent(1);
        t.vote(1, 0);
        t.pass_until(1, has_elf);
        t.leave(1);
        assert_eq!(t.game.join().unwrap().winner, None);

        let left = game_record::glance(&path).unwrap();
        assert!(left.played);
        let mut turns = 0;
        let count = |_: &GameState, events: &[GameEvent]| {
            turns += events.iter().filter(|e| matches!(e, GameEvent::TurnStarted { .. })).count();
        };
        let saved = game_record::restore(&path, usize::MAX, count).unwrap();
        assert_eq!(turns + 1, saved.state.turn_number as usize, "it tells what happened");
        assert_eq!(left.turn, saved.state.turn_number);
        assert_eq!(saved.drifted, None);
        assert!(!saved.state.players[0].manual_mana, "as it stood");
        let replays = records("restart-replay");
        let here = replays.clone();
        let mut t = seat(saved.state, vec![SeatOccupant::Away, SeatOccupant::Away], |options| {
            game_record::record_this_thread_in(here);
            MatchOptions { journal: Some(saved.journal), resumed: Some(saved.resumed), ..options }
        });
        t.come_back(1);
        assert!(matches!(t.absent(1).as_slice(), [AbsentSeat { seat: 0, absence: Absence::Gone { .. } }]));
        t.come_back(0);
        t.pass_until(0, |view| view.turn == 2 && view.priority == 0);
        t.say(1, ClientMsg::SubmitAction(GameAction::Concede));
        t.game.join().unwrap();
        let replay = std::fs::read_dir(&replays).unwrap().next().unwrap().unwrap().path();
        for (path, journal) in [(path, true), (replay, false)] {
            let rec = game_record::load(&path).unwrap();
            assert_eq!(rec.start.turn_number, 1, "all of the match");
            assert_eq!(rec.table.is_some(), journal, "the tokens stay with the server");
            let end = game_record::replay(&rec, rec.lines.len(), |_, _, _| {}).unwrap();
            assert!(end.is_game_over() && end.players[0].manual_mana, "their own again");
        }
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&replays);
    }

    /// A game that was put aside: it goes on from there under a version that
    /// would have played it differently, nobody acts for the player who isn't
    /// back yet, and it is put aside again once there is nobody at it.
    #[test]
    fn a_game_put_aside_waits_for_its_players() {
        let dir = records("aside");
        let path = dir.join("match.jsonl");
        let human = |token: &str| SeatRecord::Human { token: token.into() };
        let record = TableRecord {
            format: LobbyFormat::Constructed,
            settings: TableSettings::default(),
            seats: vec![human("a"), human("b")],
        };
        let journal = Journal::new(path.clone(), record);
        let keep = |again| Some(crate::server::aside::Keep { code: "ABCDE".into(), again });
        let mut t = table(2, move |options| MatchOptions { journal: Some(journal), keep: keep(false), ..options });
        t.say(0, ClientMsg::SubmitAuto(GameAction::PassPriority));
        t.pass_until(1, |view| view.turn == 2 && view.priority == 1);
        t.leave(0);
        t.absent(1);
        t.say(1, ClientMsg::PutAside { yes: true });
        next_where(t.at(1), |m| matches!(m, ServerMsg::PutAside { turn: 2, .. }));
        let outcome = t.game.join().unwrap();
        assert!(outcome.aside && outcome.winner.is_none());

        // The first turn went differently.
        let written = std::fs::read_to_string(&path).unwrap();
        let (before, after) = written.split_once("{\"turn\":{").expect("a second turn");
        let other = after.replacen("\"life\":[20", "\"life\":[13", 1);
        assert_ne!(other, after);
        std::fs::write(&path, format!("{before}{{\"turn\":{{{other}")).unwrap();

        for _ in 0..game_record::MAX_IDLE_RESTORES + 1 {
            let saved = game_record::restore(&path, game_record::MAX_IDLE_RESTORES, |_, _| {}).unwrap();
            assert_eq!((saved.drifted, saved.state.turn_number, saved.resumed.no_hurry), (None, 2, true));
            let mut t = seat(saved.state, vec![SeatOccupant::Away, SeatOccupant::Away], move |options| MatchOptions {
                journal: Some(saved.journal),
                resumed: Some(saved.resumed),
                keep: keep(true),
                action_timeout: Some(Duration::from_millis(50)),
                reconnect_grace: Duration::from_millis(300),
                ..options
            });
            t.come_back(0);
            let waits = t.absent(0);
            assert!(
                matches!(waits.as_slice(), [AbsentSeat { seat: 1, absence: Absence::Gone { seconds: NO_HURRY, .. } }]),
                "{waits:?}"
            );
            thread::sleep(Duration::from_millis(400));
            let moved = t.at(0).rx.try_iter().find(|m| matches!(m, ServerMsg::Update { .. } | ServerMsg::MatchOver { .. }));
            assert!(moved.is_none(), "it is seat 1's turn, and they have all the time they need: {moved:?}");
            t.leave(0);
            assert!(t.game.join().unwrap().aside);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
