//! The table of a tournament while it is played: who of its players is at it, who in
//! a duel, and what comes of the duels. [`Event`] has the pairings and the standings.
//!
//! Every duel is a match with a [`Table`] of its own, which knows whose it is
//! ([`Table::duel_of`]). Its players have one token throughout, for the duel as for the
//! tournament: whoever goes back with it ([`ClientMsg::PlayAgain`]) comes to their
//! duel's next game, or else to the tournament's table.

use super::*;
use crate::server::event::{BREAK, Pairing};

/// How long the seat of someone who plays a duel, or watches one, is kept: until they
/// are back.
pub(super) const AWAY: Duration = Duration::from_secs(30 * 24 * 3600);
/// How long a tournament waits when there is nobody at it.
const KEEP_EVENT_FOR: Duration = Duration::from_secs(3600);

impl Lobby {
    /// The seats that are a player's, there or not.
    fn people(&self) -> usize {
        self.seats.iter().filter(|s| !matches!(s, Slot::Bot { .. })).count()
    }

    /// How long someone who is gone is waited for: longer if nobody else is there to
    /// wait.
    fn patience(&self) -> Duration {
        if self.people() > 1 { HOLD_SEAT_FOR } else { KEEP_EVENT_FOR }
    }

    /// Whether there is nothing left of it: everyone has been gone for long, and no duel
    /// is on.
    pub(super) fn deserted(&self, now: Instant) -> bool {
        let gone = |s: &Slot| match s {
            Slot::Human { .. } => false,
            Slot::Held { until, .. } => *until + KEEP_EVENT_FOR <= now,
            Slot::Bot { .. } => true,
        };
        self.event.is_some() && self.seats.iter().all(gone)
    }

    fn pairing(&self, at: usize) -> Option<&Pairing> {
        self.event.as_ref()?.rounds.last()?.get(at)
    }
}

impl Table {
    /// Of a duel: the seat of the one player in it, if the other is a bot's.
    fn against_a_bot(&self) -> Option<usize> {
        let mut people = self.seats.iter().enumerate().filter(|(_, s)| matches!(s, TableSeat::Player(_)));
        let (seat, _) = people.next()?;
        people.next().is_none().then_some(seat)
    }
}

impl LobbyManager {
    /// Those who are at the table of a tournament that is on.
    pub(super) fn in_halls(&self) -> impl Iterator<Item = handover::Player> + '_ {
        self.lobbies.iter().filter(|l| l.event_on()).flat_map(|l| &l.seats).filter_map(|slot| match slot {
            Slot::Human { name, token, .. } => {
                Some(handover::Player { token: token.clone(), name: name.clone(), in_event: true })
            }
            _ => None,
        })
    }

    fn hall(&mut self, code: &str) -> Option<&mut Lobby> {
        self.lobbies.iter_mut().find(|l| l.code == code && l.event.is_some())
    }

    /// How long the table at `at` waits for someone who drops.
    pub(super) fn patience(&self, at: usize) -> Duration {
        let lobby = &self.lobbies[at];
        if lobby.waits {
            return AWAY;
        }
        let hall = match &lobby.duel_of {
            Some((code, _)) => self.lobbies.iter().find(|l| l.code == *code && l.event.is_some()),
            None => Some(lobby).filter(|l| l.event_on()),
        };
        hall.map_or(HOLD_SEAT_FOR, Lobby::patience)
    }

    /// Why `conn` can't change the seats or the decks at their table: a tournament goes
    /// on with those it began with.
    pub(super) fn settled(&self, conn: ConnId) -> Option<ServerMsg> {
        let at = self.conn_lobby.get(&conn)?;
        let lobby = self.lobbies.iter().find(|l| l.id == *at)?;
        (lobby.event_on() || lobby.duel_of.is_some()).then(|| ServerMsg::LobbyError {
            message: "the tournament goes on with the seats and the decks it began with".into(),
        })
    }

    /// Start a tournament at a table whose seats are all taken, or its next round.
    pub(super) fn go_on(&mut self, lobby_id: u64, out: &mut LobbyOutcome) {
        let Some(lobby) = self.lobbies.iter_mut().find(|l| l.id == lobby_id) else { return };
        if lobby.event_on() {
            if lobby.between_rounds() {
                self.begin_round(lobby_id, out);
            }
            return;
        }
        let old = lobby.seats.iter().find_map(|s| match s {
            Slot::Human { conn, name, .. } if self.older.get(conn).is_some_and(|p| *p < 13) => Some(name.clone()),
            _ => None,
        });
        if let Some(name) = old {
            let message = format!("{name}'s version of the game has no tournaments: they have to update it");
            lobby.members().into_iter().for_each(|m| out.send(m, ServerMsg::LobbyError { message: message.clone() }));
            return self.notify_members(lobby_id, out);
        }
        // The decks stay with the table, for another tournament with them.
        let built = match lobby.draft.take() {
            Some(TableDraft::Built(built)) => Some(built.into_next_game()),
            _ => None,
        };
        let (decks, constructed) = lobby.event_decks(built.as_ref());
        lobby.draft = built.map(TableDraft::Built);
        let names = seat_names(lobby);
        for s in &mut lobby.seats {
            match s {
                Slot::Human { conn, token, .. } => {
                    let token = token.get_or_insert_with(new_token);
                    out.send(*conn, ServerMsg::SeatToken { token: token.clone() });
                }
                // Its duels go on whoever is there.
                Slot::Bot { runner, .. } => *runner = None,
                Slot::Held { .. } => {}
            }
        }
        eprintln!("lobby: starting a {} tournament ({} players)", lobby.format.label(), lobby.human_count());
        lobby.event = Some(Event::new(names, decks, constructed));
        self.begin_round(lobby_id, out);
    }

    /// Pair everyone and start their duels. A bot plays for whoever isn't there.
    fn begin_round(&mut self, lobby_id: u64, out: &mut LobbyOutcome) {
        let Some(lobby) = self.lobbies.iter().find(|l| l.id == lobby_id) else { return };
        let away: Vec<usize> = (0..lobby.seats.len()).filter(|s| matches!(lobby.seats[*s], Slot::Held { .. })).collect();
        for slot in away {
            self.give_to_bot(lobby_id, slot, true, out);
        }
        let Some(lobby) = self.lobbies.iter_mut().find(|l| l.id == lobby_id) else { return };
        lobby.call_off(out);
        let Some(event) = &mut lobby.event else { return };
        let duels = event.begin_round().len();
        for at in 0..duels {
            out.duels.extend(self.first_game(lobby_id, at));
        }
    }

    /// The first game of a duel of the round that has just begun. Its players are out of
    /// the lobby then, as from any other.
    fn first_game(&mut self, lobby_id: u64, at: usize) -> Option<StartMatch> {
        let (code, now) = (self.new_code(), Instant::now());
        let policy = self.bot_policy;
        let lobby = self.lobbies.iter_mut().find(|l| l.id == lobby_id)?;
        let pair = lobby.pairing(at)?.seats;
        let event = lobby.event.as_ref()?;
        let settings = TableSettings { seats: 2, ..lobby.settings };
        let decks = pair.map(|seat| &event.decks[seat]);
        let mut state = crate::draft::deal_limited(decks.iter().map(|deck| &deck.main[..]));
        state.roll_for_first_turn();
        let match_of = || Series::new(&state, decks.map(|deck| deck.side.clone()), event.constructed);
        let series = settings.best_of_three.then(match_of);
        for (seat, deck) in decks.into_iter().enumerate() {
            series::seat_sideboard(&mut state, seat, &deck.side, event.constructed);
        }
        let seat_labels = pair.map(|seat| event.names[seat].clone()).to_vec();
        for (p, name) in state.players.iter_mut().zip(&seat_labels) {
            p.name = name.clone();
        }
        let (mut specs, mut seats) = (Vec::new(), Vec::new());
        for (player, seat) in state.players.iter_mut().zip(pair) {
            let s = &mut lobby.seats[seat];
            match s {
                Slot::Human { conn, name, deck, token } => {
                    let conn = *conn;
                    let who = Regular { token: token.clone()?, name: name.clone(), deck: deck.take() };
                    if let Some(look) = self.conn_look.remove(&conn) {
                        player.look = look;
                    }
                    specs.push(SeatSpec::Human(conn));
                    seats.push(TableSeat::Player(Regular { deck: None, ..who.clone() }));
                    *s = Slot::Held { who, until: now + AWAY };
                    self.conn_lobby.remove(&conn);
                    self.conns.remove(&conn);
                    self.conn_cmd_times.remove(&conn);
                }
                Slot::Bot { .. } | Slot::Held { .. } => {
                    characters::dress(player);
                    let kind = match s {
                        Slot::Bot { kind, .. } if policy.server => *kind,
                        _ => BotKind::Heuristic,
                    };
                    specs.push(SeatSpec::Bot(kind));
                    seats.push(TableSeat::Bot { kind, runner: None });
                }
            }
        }
        let table = Table {
            name: lobby.name.clone(),
            code,
            format: lobby.format,
            settings,
            cube: None,
            seats,
            ended: None,
            series,
            draft: None,
            event: None,
            duel_of: Some((lobby.code.clone(), at)),
            kept: false,
            text: OnceCell::new(),
        };
        Some(StartMatch {
            format: lobby.format,
            settings,
            state,
            seats: specs,
            seat_labels,
            bot_policy: policy,
            table,
            keep_tokens: true,
        })
    }

    /// The next game of a duel between two bots, who need no time for it.
    fn bots_go_on(&mut self, match_id: u64) -> Option<StartMatch> {
        let mut table = self.tables.remove(&match_id)?;
        let between = Between::new(table.series.take()?);
        let mut state = between.series.deal(between.first());
        let (code, at) = table.duel_of.clone()?;
        let hall = self.hall(&code)?;
        let names = &hall.event.as_ref()?.names;
        let seat_labels = hall.pairing(at)?.seats.map(|seat| names[seat].clone()).to_vec();
        for (p, name) in state.players.iter_mut().zip(&seat_labels) {
            p.name = name.clone();
        }
        table.series = Some(between.series);
        (table.ended, table.text) = (None, OnceCell::new());
        let kinds = table.seats.iter().map(|s| match s {
            TableSeat::Bot { kind, .. } => *kind,
            TableSeat::Player(_) => BotKind::default(),
        });
        Some(StartMatch {
            format: table.format,
            settings: table.settings,
            state,
            seats: kinds.map(SeatSpec::Bot).collect(),
            seat_labels,
            bot_policy: self.bot_policy,
            table,
            keep_tokens: true,
        })
    }

    /// The match `match_id` has begun: if it is a duel, whoever is at the tournament can
    /// watch it.
    pub(super) fn duel_runs(&mut self, match_id: u64) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some((code, at)) = self.tables.get(&match_id).and_then(|t| t.duel_of.clone()) else { return out };
        let Some(hall) = self.hall(&code) else { return out };
        let id = hall.id;
        let round = hall.event.as_mut().and_then(|event| event.rounds.last_mut());
        if let Some(pairing) = round.and_then(|round| round.get_mut(at)) {
            pairing.match_id = Some(match_id);
        }
        self.notify_members(id, &mut out);
        out
    }

    /// Whether `conn` is at the tournament that match is a duel of: they can watch it,
    /// private or not. Their seat is kept as long as they do.
    pub(super) fn hall_of(&self, conn: ConnId, match_id: u64) -> Option<(u64, String)> {
        let at = self.conn_lobby.get(&conn)?;
        let lobby = self.lobbies.iter().find(|l| l.id == *at && l.event_on())?;
        let round = lobby.event.as_ref()?.rounds.last()?;
        round.iter().any(|p| p.match_id == Some(match_id)).then_some(())?;
        let token = lobby.seats.iter().find_map(|s| match s {
            Slot::Human { conn: c, token, .. } if *c == conn => token.clone(),
            _ => None,
        });
        Some((*at, token?))
    }

    /// Whoever has this seat watches a duel now.
    pub(super) fn watches(&mut self, (lobby_id, token): (u64, String), now: Instant) {
        let lobby = self.lobbies.iter_mut().find(|l| l.id == lobby_id);
        for s in lobby.into_iter().flat_map(|l| &mut l.seats) {
            if let Slot::Held { who, until } = s
                && who.token == token
            {
                *until = now + AWAY;
            }
        }
    }

    /// A game of a duel is over ([`Self::match_over`]): what that makes of the
    /// tournament.
    pub(super) fn duel_over(&mut self, match_id: u64, winner: Option<Option<usize>>, now: Instant) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(table) = self.tables.get(&match_id) else { return out };
        let Some((code, at)) = table.duel_of.clone() else { return out };
        let goes_on = table.series.is_some();
        // Nobody was left in it but a bot.
        let winner = winner.or_else(|| Some(Some(1 - table.against_a_bot()?)));
        let bots = table.seats.iter().all(|s| matches!(s, TableSeat::Bot { .. }));
        let pairing = self.hall(&code).and_then(|hall| Some(hall.pairing(at)?.clone()));
        let Some(mut pairing) = pairing else {
            self.tables.remove(&match_id);
            return out;
        };
        if let Some(winner) = winner {
            pairing.played += 1;
            if let Some(side @ (0 | 1)) = winner {
                pairing.wins[side] += 1;
            }
        }
        (pairing.done, pairing.match_id) = (!goes_on, None);
        self.settle((&code, at), pairing, now, &mut out);
        if !goes_on {
            self.tables.remove(&match_id);
        } else if bots {
            out.duels.extend(self.bots_go_on(match_id));
        }
        out
    }

    /// That is how the duel `at` of the tournament at `code` stands.
    fn settle(&mut self, (code, at): (&str, usize), now_stands: Pairing, now: Instant, out: &mut LobbyOutcome) {
        let Some(hall) = self.hall(code) else { return };
        let (id, patience) = (hall.id, hall.patience());
        // Whoever is alone takes as long as they like.
        let next = (hall.people() > 1).then(|| now + BREAK);
        let (seats, done) = (now_stands.seats, now_stands.done);
        if let Some(event) = &mut hall.event {
            event.report(at, now_stands, next);
        }
        for seat in seats.into_iter().filter(|_| done) {
            if let Slot::Held { until, .. } = &mut hall.seats[seat] {
                *until = now + patience;
            }
        }
        self.notify_members(id, out);
        self.push_browser_list(out);
    }

    /// The player in seat `loser` of a duel isn't there for its next game, because of
    /// `why`: the other has won it, and is back at the tournament.
    pub(super) fn give_up(&mut self, lobby_id: u64, loser: usize, why: &str, now: Instant) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(idx) = self.lobbies.iter().position(|l| l.id == lobby_id) else { return out };
        let duel = self.lobbies.remove(idx);
        for conn in duel.members() {
            self.conn_lobby.remove(&conn);
        }
        let Some((code, at)) = duel.duel_of else { return out };
        for (seat, s) in duel.seats.into_iter().enumerate() {
            let Slot::Human { conn, name, token: Some(token), .. } = s else { continue };
            if seat == loser {
                continue;
            }
            let message = match self.hall(&code) {
                Some(hall) => {
                    let id = hall.id;
                    let mine = hall.seats.iter_mut().find(|s| matches!(s, Slot::Held { who, .. } if who.token == token));
                    if let Some(s) = mine
                        && let Slot::Held { who, .. } = s
                    {
                        *s = Slot::Human { conn, name, deck: who.deck.take(), token: Some(token) };
                        self.conn_lobby.insert(conn, id);
                    }
                    format!("{why}, so you win the match")
                }
                None => format!("{why}, and the tournament is over"),
            };
            out.send(conn, ServerMsg::LobbyError { message });
        }
        let pairing = self.hall(&code).and_then(|hall| Some(hall.pairing(at)?.clone()));
        if let Some(mut pairing) = pairing {
            pairing.wins[1 - loser] = series::TO_WIN;
            pairing.played = pairing.played.max(pairing.wins.iter().sum());
            pairing.done = true;
            self.settle((&code, at), pairing, now, &mut out);
        }
        out
    }

    /// As time goes by: a duel whose players don't come back for its next game is over,
    /// and a round begins once it is time.
    pub(super) fn see_to_halls(&mut self, now: Instant, out: &mut LobbyOutcome) {
        let waited = |t: &Table| {
            let (code, _) = t.duel_of.as_ref()?;
            let hall = self.lobbies.iter().find(|l| l.code == *code && l.event.is_some());
            Some(now >= t.ended? + hall.map_or(HOLD_SEAT_FOR, Lobby::patience))
        };
        let late: Vec<u64> = self.tables.iter().filter(|(_, t)| waited(t) == Some(true)).map(|(id, _)| *id).collect();
        for match_id in late {
            let Some(table) = self.tables.remove(&match_id) else { continue };
            let Some((code, at)) = &table.duel_of else { continue };
            let pairing = self.hall(code).and_then(|hall| Some(hall.pairing(*at)?.clone()));
            let Some(mut pairing) = pairing else { continue };
            if let Some(gone) = table.against_a_bot() {
                pairing.wins[1 - gone] = series::TO_WIN;
                pairing.played = pairing.played.max(pairing.wins.iter().sum());
            }
            pairing.done = true;
            self.settle((code, *at), pairing, now, out);
        }
        self.lobbies.retain(|l| !l.event_on() || !l.deserted(now));
        let halls = self.lobbies.iter().filter(|l| l.between_rounds() && l.human_count() > 0);
        let due = |l: &&Lobby| l.all_ready() || l.event.as_ref().and_then(|e| e.next).is_some_and(|next| next <= now);
        let due: Vec<u64> = halls.filter(due).map(|l| l.id).collect();
        for id in due {
            self.begin_round(id, out);
        }
    }

    /// Someone is back at a tournament where nobody was: the others get as long to do the
    /// same.
    pub(super) fn first_one_back(&mut self, lobby_id: u64, now: Instant) {
        let Some(hall) = self.lobbies.iter_mut().find(|l| l.id == lobby_id && l.event_on()) else { return };
        if hall.human_count() != 1 {
            return;
        }
        let patience = hall.patience();
        for s in &mut hall.seats {
            if let Slot::Held { until, .. } = s {
                *until = (*until).max(now + patience);
            }
        }
        if let Some(next) = hall.event.as_mut().and_then(|event| event.next.as_mut()) {
            *next = (*next).max(now + BREAK);
        }
    }

    /// The tournament at a table that a server left as it went down goes on.
    pub(super) fn reopen_hall(&mut self, table: Table, now: Instant) {
        let Some(event) = table.event else { return };
        let person = |s: &&TableSeat| matches!(s, TableSeat::Player(_));
        let patience = if table.seats.iter().filter(person).count() > 1 { HOLD_SEAT_FOR } else { KEEP_EVENT_FOR };
        let seats = table.seats.into_iter().enumerate().map(|(seat, s)| match s {
            TableSeat::Player(who) => {
                Slot::Held { who, until: now + if event.plays(seat) { AWAY } else { patience } }
            }
            TableSeat::Bot { kind, .. } => Slot::Bot { kind, runner: None, instead_of: None },
        });
        eprintln!("lobby: a {} tournament goes on", table.format.label());
        self.open(table.name, table.format, table.cube, table.settings, table.code, seats.collect());
        let lobby = self.lobbies.last_mut().expect("just opened");
        (lobby.event, lobby.draft) = (Some(event), table.draft);
    }

    /// Those duels that nothing is left of, after that, are over as they stood.
    pub(super) fn settle_lost_duels(&mut self, now: Instant) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let mut lost = Vec::new();
        for hall in &self.lobbies {
            let round = hall.event.as_ref().and_then(|event| event.rounds.last());
            for (at, pairing) in round.into_iter().flatten().enumerate().filter(|(_, p)| !p.done) {
                let duel_of = Some((hall.code.clone(), at));
                if !self.tables.values().any(|t| t.duel_of == duel_of) {
                    lost.push((hall.code.clone(), at, Pairing { done: true, ..pairing.clone() }));
                }
            }
        }
        for (code, at, pairing) in lost {
            self.settle((&code, at), pairing, now, &mut out);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::EventInfo;

    /// A tournament with these players and otherwise bots, started; and its matches, by
    /// number.
    struct Cup {
        m: LobbyManager,
        now: Instant,
        next: u64,
        /// The token of each player.
        tokens: Vec<String>,
    }

    impl Cup {
        fn new(players: &[&str], settings: TableSettings) -> Self {
            let mut m = LobbyManager::new();
            for (c, name) in (0..).zip(players) {
                m.register(ConnId(c));
                m.handle(ConnId(c), ClientMsg::JoinMatch { name: name.to_string() });
            }
            let settings = TableSettings { tournament: true, ..settings };
            m.handle(ConnId(0), ClientMsg::CreateLobby { name: "cup".into(), format: LobbyFormat::Constructed, settings });
            for c in 1..players.len() as u64 {
                let code = m.lobbies[0].code.clone();
                m.handle(ConnId(c), ClientMsg::JoinByCode { code });
            }
            let out = m.handle(ConnId(0), ClientMsg::StartLobby);
            let token = |c: usize| {
                out.sends.iter().find_map(|(to, msg)| match msg {
                    ServerMsg::SeatToken { token } if to.0 == c as u64 => Some(token.clone()),
                    _ => None,
                })
            };
            let tokens = (0..players.len()).map(|c| token(c).expect("a token each")).collect();
            let mut cup = Self { m, now: Instant::now(), next: 0, tokens };
            cup.run(out);
            cup
        }

        /// Start what there is to, as the server does.
        fn run(&mut self, out: LobbyOutcome) {
            for start in out.start.into_iter().chain(out.duels) {
                assert!(start.state.players.iter().all(|p| p.library.len() >= 60));
                self.m.tables.insert(self.next, start.table);
                self.m.duel_runs(self.next);
                self.next += 1;
            }
        }

        fn event(&self) -> EventInfo {
            let hall = self.m.lobbies.iter().find(|l| l.event.is_some()).expect("it is still there");
            hall.event.as_ref().unwrap().info(self.now)
        }

        /// The match being played that `seat` is in, and which side they are.
        fn duel(&self, seat: usize) -> (u64, usize) {
            let playing = self.event().pairings.into_iter().filter_map(|p| Some((p.match_id?, p.seats)));
            let mut mine = playing.filter_map(|(id, seats)| Some((id, seats.iter().position(|s| *s == seat)?)));
            mine.next_back().expect("they play")
        }

        /// The game that `seat` is in is over, and theirs or not.
        fn plays(&mut self, seat: usize, wins: bool) {
            let (id, side) = self.duel(seat);
            let winner = Some(Some(if wins { side } else { 1 - side }));
            self.m.match_over(id, winner, self.now);
            let out = self.m.duel_over(id, winner, self.now);
            self.run(out);
        }

        /// Whoever had this seat goes on from there, on another connection.
        fn back(&mut self, seat: usize) -> (ConnId, LobbyOutcome) {
            let conn = ConnId(self.next + 100);
            self.next += 1;
            self.m.register(conn);
            let out = self.m.play_again(conn, &self.tokens[seat].clone(), self.now);
            (conn, out)
        }

        /// What `conn` is told of their table.
        fn told(out: &LobbyOutcome, conn: ConnId) -> &LobbyInfo {
            let mine = out.sends.iter().rev().filter(|(to, _)| *to == conn);
            let mut lobbies = mine.filter_map(|(_, msg)| if let ServerMsg::LobbyJoined { lobby, .. } = msg { Some(lobby) } else { None });
            lobbies.next_back().expect("a table to be at")
        }

        /// The bots' own game goes as it may.
        fn bots_play(&mut self) {
            let bots = |t: &Table| t.ended.is_none() && t.seats.iter().all(|s| matches!(s, TableSeat::Bot { .. }));
            while let Some(id) = self.m.tables.iter().find(|(_, t)| bots(t)).map(|(id, _)| *id) {
                self.m.match_over(id, Some(Some(0)), self.now);
                let out = self.m.duel_over(id, Some(Some(0)), self.now);
                self.run(out);
            }
        }

        fn ready(&mut self, conn: ConnId) {
            let out = self.m.handle(conn, ClientMsg::NextGame { ready: true, go_first: true });
            self.run(out);
        }

        fn wait(&mut self, long: Duration) {
            self.now += long;
            let out = self.m.tick(self.now);
            self.run(out);
        }
    }

    /// Ann and Bob, and two bots. Whoever is done sees how the others do, and the next
    /// round waits for them.
    #[test]
    fn three_rounds_with_two_players_and_two_bots() {
        let mut cup = Cup::new(&["Ann", "Bob"], TableSettings { private: true, ..Default::default() });
        assert_eq!(cup.event().pairings.iter().map(|p| p.seats).collect::<Vec<_>>(), [[0, 2], [1, 3]]);
        assert!(cup.m.lobbies[0].members().is_empty());
        cup.plays(0, true);
        let (ann, out) = cup.back(0);
        let info = Cup::told(&out, ann);
        assert_eq!(info.held_seats.len(), 1, "Bob still plays");
        let event = info.event.clone().unwrap();
        assert_eq!((event.round, event.pairings[0].done, event.pairings[0].wins), (1, true, [1, 0]));
        let theirs = event.pairings[1].match_id.unwrap();
        assert!(cup.m.hall_of(ann, theirs).is_some(), "she can watch, though it is private");
        assert_eq!(cup.m.hall_of(ConnId(99), theirs), None);
        cup.ready(ann);
        assert_eq!(cup.event().round, 1);
        let refused = cup.m.handle(ann, ClientMsg::AddBotToLobby);
        assert!(matches!(&refused.sends[..], [(_, ServerMsg::LobbyError { message })] if message.contains("tournament")));

        cup.plays(1, false);
        assert!(cup.event().next_in.is_some());
        let (bob, _) = cup.back(1);
        for conn in [ann, bob] {
            cup.ready(conn);
        }
        for round in [2, 3] {
            assert_eq!(cup.event().round, round);
            // Whoever Ann meets.
            cup.plays(0, true);
            if cup.event().pairings.iter().any(|p| !p.done && p.seats.contains(&1)) {
                cup.plays(1, true);
            }
            cup.bots_play();
            let back = [cup.back(0).0, cup.back(1).0];
            if round == 2 {
                back.into_iter().for_each(|conn| cup.ready(conn));
            }
        }
        let event = cup.event();
        assert!(event.over && event.next_in.is_none());
        assert_eq!((event.places[0].seat, event.places[0].points, event.names[0].as_str()), (0, 9, "Ann"));
        // The table is one to change and to start another at.
        let host = cup.m.lobbies[0].members()[0];
        let out = cup.m.handle(host, ClientMsg::StartLobby);
        assert_eq!(out.duels.len(), 2);
    }

    /// It is put aside between two rounds, and only then. Another day the next round waits
    /// for everyone, or until a bot has the seat of whoever doesn't come.
    #[test]
    fn a_tournament_goes_on_another_day() {
        let mut cup = Cup::new(&["Ann", "Bob"], TableSettings::default());
        cup.m.keeps = true;
        cup.plays(0, true);
        let (ann, _) = cup.back(0);
        let out = cup.m.handle(ann, ClientMsg::PutAside { yes: true });
        assert!(matches!(&out.sends[..], [(_, ServerMsg::LobbyError { message })] if message.contains("two of its rounds")));
        cup.plays(1, true);
        let (bob, _) = cup.back(1);
        cup.m.handle(ann, ClientMsg::PutAside { yes: true });
        let out = cup.m.handle(bob, ClientMsg::PutAside { yes: true });
        let id = cup.m.lobbies[0].id;
        assert_eq!(out.rest, [id]);
        let game = cup.m.write_down(id, cup.now).unwrap();
        assert_eq!(cup.m.put_aside(id).sends.len(), 2);
        let table: SavedTable = serde_json::from_value(game.table).unwrap();
        cup.m.reopen(table.restore(cup.now).unwrap(), cup.now);

        let (ann, out) = cup.back(0);
        let info = Cup::told(&out, ann);
        assert!(info.waits);
        let bob = Some(info.held_seats[0].name.clone());
        cup.ready(ann);
        cup.wait(Duration::from_secs(24 * 3600));
        assert_eq!((cup.event().round, cup.event().next_in, cup.event().places[0].points), (1, None, 3));
        let out = cup.m.handle(ann, ClientMsg::RemoveFromLobby { slot: 1, name: bob });
        cup.run(out);
        cup.wait(Duration::ZERO);
        assert_eq!(cup.event().round, 2, "she was ready, and Bob has a bot");
        assert!(cup.event().pairings.iter().filter(|p| p.match_id.is_some()).count() == 2);
        // He is late, and there for the round after it.
        let (_, out) = cup.back(1);
        assert!(out.sends.iter().any(|(_, msg)| matches!(msg, ServerMsg::LobbyJoined { .. })));
    }

    /// Between two games of a duel its players are at a table of their own. Whoever
    /// leaves it loses, and whoever doesn't come back.
    #[test]
    fn a_duel_is_lost_by_whoever_leaves_it() {
        let settings = TableSettings { best_of_three: true, ..Default::default() };
        let mut cup = Cup::new(&["Ann", "Bob", "Cid", "Dee"], settings);
        cup.plays(0, true);
        let (cid, out) = cup.back(2);
        let info = Cup::told(&out, cid);
        assert_eq!(info.series.as_ref().map(|s| s.standing.wins), Some([1, 0]));
        assert_eq!((info.capacity, info.settings.tournament, info.event.is_none()), (2, true, true));
        let (ann, _) = cup.back(0);
        let out = cup.m.handle(cid, ClientMsg::LeaveLobby);
        assert_eq!(Cup::told(&out, ann).event.as_ref().unwrap().pairings[0].wins, [2, 0]);
        assert!(cup.m.tables.values().all(|t| t.duel_of.as_ref().is_some_and(|(_, at)| *at == 1)));

        // Bob and Dee: one of them is back, and waits.
        cup.plays(1, false);
        let (dee, _) = cup.back(3);
        cup.wait(HOLD_SEAT_FOR + Duration::from_secs(5));
        let event = cup.event();
        assert_eq!((event.pairings[1].wins, event.pairings[1].done), ([0, 2], true));
        let hall = cup.m.lobbies.iter().find(|l| l.event.is_some()).unwrap();
        assert!(hall.members().contains(&ann) && hall.members().contains(&dee));
        // Cid had left, and never came back to the tournament: a bot plays for them.
        assert!(matches!(&hall.seats[2], Slot::Bot { instead_of: Some(who), .. } if who.name == "Cid"));
        let (cid, _) = cup.back(2);
        assert_eq!(cup.m.lobbies.iter().find(|l| l.event.is_some()).unwrap().members(), [ann, cid, dee]);
        cup.wait(BREAK);
        assert_eq!(cup.event().round, 2, "whoever is ready");
    }

    /// Someone alone at it takes their time, for the next game as for the next round.
    #[test]
    fn a_tournament_against_bots_waits_for_its_player() {
        let settings = TableSettings { best_of_three: true, seats: 8, ..Default::default() };
        let mut cup = Cup::new(&["Ann"], settings);
        assert_eq!(cup.event().pairings.len(), 4);
        cup.bots_play();
        assert!(cup.event().pairings[1..].iter().all(|p| p.done && p.wins == [2, 0]));
        cup.plays(0, false);
        cup.wait(HOLD_SEAT_FOR * 5);
        let (ann, out) = cup.back(0);
        assert!(Cup::told(&out, ann).series.is_some());
        cup.ready(ann);
        cup.plays(0, false);
        assert_eq!((cup.event().pairings[0].wins, cup.event().next_in), ([0, 2], None));
        cup.wait(HOLD_SEAT_FOR * 5);
        assert_eq!(cup.event().round, 1);
        let (ann, _) = cup.back(0);
        cup.ready(ann);
        assert_eq!(cup.event().round, 2);
        // And in the end it is over.
        cup.wait(AWAY);
        cup.wait(KEEP_EVENT_FOR);
        assert!(cup.m.lobbies.is_empty());
    }

    /// Whoever watches a duel keeps their seat, and drops out of nothing.
    #[test]
    fn a_watcher_keeps_their_seat() {
        let mut cup = Cup::new(&["Ann", "Bob"], TableSettings::default());
        cup.plays(0, true);
        let (ann, _) = cup.back(0);
        let theirs = cup.event().pairings[1].match_id.unwrap();
        let seat = cup.m.hall_of(ann, theirs).unwrap();
        cup.m.disconnect(ann);
        cup.m.watches(seat, cup.now);
        cup.wait(HOLD_SEAT_FOR * 2);
        assert!(matches!(cup.m.lobbies[0].seats[0], Slot::Held { .. }));
        cup.plays(1, true);
        // But the others don't wait for them for ever.
        let (bob, _) = cup.back(1);
        cup.ready(bob);
        assert_eq!(cup.event().round, 1);
        cup.wait(BREAK);
        assert_eq!(cup.event().round, 2);
        assert!(matches!(cup.m.lobbies[0].seats[0], Slot::Bot { instead_of: Some(_), .. }));
    }

    /// An older client is told what is missing, and joins no tournament.
    #[test]
    fn an_old_version_stays_away() {
        let mut m = LobbyManager::new();
        for c in [1, 2] {
            m.register(ConnId(c));
        }
        m.older.insert(ConnId(2), 12);
        let create = |settings| ClientMsg::CreateLobby { name: "cup".into(), format: LobbyFormat::Constructed, settings };
        m.handle(ConnId(1), create(TableSettings::default()));
        let lobby_id = m.lobbies[0].id;
        m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        let settings = TableSettings { tournament: true, ..Default::default() };
        m.handle(ConnId(1), ClientMsg::ConfigureLobby { settings });
        let out = m.handle(ConnId(1), ClientMsg::StartLobby);
        assert!(out.duels.is_empty());
        let told = |to: u64| out.sends.iter().any(|(c, msg)| c.0 == to && matches!(msg, ServerMsg::LobbyError { message } if message.contains("update")));
        assert!(told(1) && told(2));
        m.handle(ConnId(2), ClientMsg::LeaveLobby);
        let out = m.handle(ConnId(2), ClientMsg::JoinLobby { lobby_id });
        assert!(matches!(&out.sends[0].1, ServerMsg::LobbyError { message } if message.contains("a tournament")));
    }

    /// Everything a tournament can be of: decks that are dealt, a cube of one's own, and
    /// packs. Six and eight seats, and nothing else.
    #[test]
    fn tournaments_of_every_format() {
        let mut m = LobbyManager::new();
        let sizes = [(0, 4), (2, 4), (5, 6), (8, 8), (9, 8)];
        for (asked, seats) in sizes {
            let tidy = m.tidy(TableSettings { tournament: true, seats: asked, ..Default::default() }, LobbyFormat::Constructed, 0);
            assert_eq!(tidy.seats, seats);
        }
        let commander = TableSettings { tournament: true, ..Default::default() };
        assert!(!m.tidy(commander, LobbyFormat::Commander, 0).tournament);
        for (format, draft) in [(LobbyFormat::Cube, false), (LobbyFormat::Sos, false), (LobbyFormat::Sos, true)] {
            let settings = TableSettings { tournament: true, draft, seats: 6, ..Default::default() };
            m = LobbyManager::new();
            m.register(ConnId(1));
            m.handle(ConnId(1), ClientMsg::CreateLobby { name: "cup".into(), format, settings });
            let mut out = m.handle(ConnId(1), ClientMsg::StartLobby);
            if draft {
                assert!(out.duels.is_empty(), "the draft is first");
                let view = |out: &LobbyOutcome| {
                    out.sends.iter().rev().find_map(|(_, msg)| match msg {
                        ServerMsg::Draft(view) => Some(view.pick),
                        _ => None,
                    })
                };
                while let Some(pick) = view(&out) {
                    out = m.handle(ConnId(1), ClientMsg::DraftPick { pick, card: 0, also: None });
                }
                assert!(m.lobbies[0].readies());
                out = m.handle(ConnId(1), ClientMsg::NextGame { ready: true, go_first: true });
                assert!(m.lobbies[0].draft.is_some(), "the decks are there for another");
            }
            assert_eq!(out.duels.len(), 3, "{format:?} {draft}");
            for start in &out.duels {
                assert!(start.state.players.iter().all(|p| p.library.len() >= 40), "{format:?}");
            }
        }
    }
}
