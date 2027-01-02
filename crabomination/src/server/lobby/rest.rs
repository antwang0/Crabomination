//! A table where something goes on without a game being played (a draft, decks to
//! build, a match between two games, a tournament between two rounds) is put aside
//! for another day, as a game is (`server::aside`).
//!
//! It closes then, and the server's [`Shelf`] has it as it stood. Whoever of its
//! players is back first opens it again. It waits for the others as long as they need,
//! and nobody's time runs meanwhile, unless those who are there let a bot have the seat.
//! Once it has been put aside, it is again when nobody is at it any more.

use super::hall::AWAY;
use super::*;
use crate::server::aside::Said;
use crate::server::event::BREAK;

/// Nobody is at a table that was put aside before: how long they have to come back before
/// it is again, for a connection that only dropped.
const COMES_BACK: Duration = Duration::from_secs(60);

impl Lobby {
    /// Why it can't be put aside now, if it can't.
    fn goes_on_now(&self) -> Option<&'static str> {
        if self.duel_of.is_some() || self.event_on() && !self.between_rounds() {
            Some("a tournament can be put aside between two of its rounds")
        } else if !self.goes_on() {
            Some("nothing has begun at this table yet")
        } else if matches!(&self.draft, Some(TableDraft::Built(built)) if built.time_is_up()) {
            Some("the decks are being finished, and then the game starts")
        } else {
            None
        }
    }

    /// The seats of those who are there.
    fn present(&self) -> Vec<usize> {
        let seats = self.seats.iter().enumerate();
        seats.filter(|(_, s)| matches!(s, Slot::Human { .. })).map(|(seat, _)| seat).collect()
    }

    /// Tell everyone how it stands with putting it aside, if that is news.
    fn tell_aside(&mut self, out: &mut LobbyOutcome) {
        if let Some(asked) = self.aside.news(&self.present()) {
            for conn in self.members() {
                out.send(conn, ServerMsg::AsideAsked { asked: asked.clone() });
            }
        }
    }

    /// A game begins at it: whether to put it aside is no longer the question.
    pub(super) fn call_off(&mut self, out: &mut LobbyOutcome) {
        self.aside.drop_it();
        self.tell_aside(out);
    }

    /// The table to come back to, as everyone left it.
    pub(super) fn as_left(&self, now: Instant) -> Table {
        let mut table = self.table();
        table.ended = Some(now);
        // Someone may be back for the seat that a bot has now.
        for (seat, s) in table.seats.iter_mut().zip(&self.seats) {
            if let Slot::Bot { instead_of: Some(who), .. } = s {
                *seat = TableSeat::Player(who.clone());
            }
        }
        table
    }
}

impl LobbyManager {
    /// Whether `token` is that of someone who has a seat at a table here, or had one.
    pub(super) fn knows(&self, token: &str) -> bool {
        let theirs = |s: &Slot| match s {
            Slot::Human { token: Some(t), .. } => t == token,
            Slot::Held { who, .. } | Slot::Bot { instead_of: Some(who), .. } => who.token == token,
            _ => false,
        };
        self.lobbies.iter().flat_map(|l| &l.seats).any(theirs) || self.tables.values().any(|t| t.knows(token))
    }

    /// The token of the player called `name` whom the table with this code waits for, if
    /// that is one.
    pub(super) fn waited_for(&self, code: &str, name: &str) -> Option<String> {
        let lobby = self.lobbies.iter().find(|l| l.code == code && l.waits)?;
        let mut theirs = lobby.seats.iter().filter_map(|s| match s {
            Slot::Held { who, .. } if who.name == name => Some(who.token.clone()),
            _ => None,
        });
        theirs.next().filter(|_| theirs.next().is_none())
    }

    /// `PutAside`: `conn` wants to put their table aside, or would rather not.
    pub(super) fn ask_aside(&mut self, conn: ConnId, yes: bool, now: Instant) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let at = self.conn_lobby.get(&conn).copied();
        let Some(lobby) = self.lobbies.iter_mut().find(|l| Some(l.id) == at) else { return out };
        let mine = |s: &Slot| matches!(s, Slot::Human { conn: c, .. } if *c == conn);
        let Some(seat) = lobby.seats.iter().position(mine) else { return out };
        let old = lobby.seats.iter().find_map(|s| match s {
            Slot::Human { conn, name, .. } if self.older.get(conn).is_some_and(|p| *p < 13) => Some(name.clone()),
            _ => None,
        });
        let said = if !self.keeps {
            Err("this server doesn't keep games for another day".to_string())
        } else if let Some(why) = lobby.goes_on_now() {
            Err(why.into())
        } else if let Some(name) = old {
            Err(format!("{name}'s version of the game doesn't know how to put a game aside yet"))
        } else {
            let names = seat_names(lobby);
            lobby.aside.say(seat, yes, &names, now).map_err(String::from)
        };
        match said {
            Err(message) => out.send(conn, ServerMsg::LobbyError { message }),
            Ok(Some(Said::PlaysOn(why))) => {
                for conn in lobby.members() {
                    out.send(conn, ServerMsg::LobbyError { message: why.clone() });
                }
            }
            Ok(_) => {}
        }
        let id = lobby.id;
        self.decide(id, now, &mut out);
        out
    }

    /// What the table has come to, if it was asked.
    fn decide(&mut self, lobby_id: u64, now: Instant, out: &mut LobbyOutcome) {
        let Some(lobby) = self.lobbies.iter_mut().find(|l| l.id == lobby_id) else { return };
        if lobby.goes_on_now().is_some() {
            lobby.aside.drop_it();
        }
        match lobby.aside.decided(&lobby.present(), now) {
            Some(Said::Agreed) => return out.rest.push(lobby_id),
            Some(Said::PlaysOn(why)) => {
                for conn in lobby.members() {
                    out.send(conn, ServerMsg::LobbyError { message: why.clone() });
                }
            }
            None => {}
        }
        lobby.tell_aside(out);
    }

    /// As time goes by: put the tables aside that are to be, and go on at those that
    /// everyone is back at.
    pub(super) fn see_to_rests(&mut self, now: Instant, out: &mut LobbyOutcome) {
        let asked: Vec<u64> = self.lobbies.iter().filter(|l| l.goes_on()).map(|l| l.id).collect();
        asked.into_iter().for_each(|id| self.decide(id, now, out));
        for lobby in self.lobbies.iter_mut().filter(|l| l.kept) {
            if lobby.human_count() > 0 || lobby.goes_on_now().is_some() {
                lobby.empty_since = None;
            } else if now >= *lobby.empty_since.get_or_insert(now) + COMES_BACK {
                out.rest.push(lobby.id);
            }
        }
        let held = |l: &Lobby| l.seats.iter().any(|s| matches!(s, Slot::Held { .. }));
        let complete: Vec<u64> = self.lobbies.iter().filter(|l| l.waits && !held(l)).map(|l| l.id).collect();
        for id in complete {
            let Some(lobby) = self.lobbies.iter_mut().find(|l| l.id == id) else { continue };
            lobby.waits = false;
            if let Some(draft) = &mut lobby.draft {
                draft.go_on(now);
            }
            let next = (lobby.between_rounds() && lobby.human_count() > 1).then(|| now + BREAK);
            if let Some(event) = &mut lobby.event {
                event.next = next;
            }
            self.notify_members(id, out);
        }
    }

    /// `conn` leaves a table that was put aside before: it waits for them again as long as
    /// it waits for anyone, and is put aside again if they are the last. `None` if it isn't
    /// that.
    pub(super) fn leave_for_now(&mut self, conn: ConnId, now: Instant) -> Option<LobbyOutcome> {
        let id = *self.conn_lobby.get(&conn)?;
        let lobby = self.lobbies.iter().find(|l| l.id == id && l.kept)?;
        let last = lobby.human_count() == 1 && lobby.goes_on_now().is_none();
        if !last && !lobby.waits {
            return None;
        }
        let mut out = self.hold_seat(conn, now)?;
        if last {
            out.rest.push(id);
        }
        Some(out)
    }

    /// What to keep of this table, to put it aside.
    pub(super) fn write_down(&mut self, lobby_id: u64, now: Instant) -> Option<aside::Game> {
        let lobby = self.lobbies.iter_mut().find(|l| l.id == lobby_id)?;
        if let Some(draft) = &mut lobby.draft {
            draft.pause(now);
        }
        let series = lobby.between.as_ref().map(|between| &between.series);
        game_of(&lobby.as_left(now), series, lobby.draft.as_ref(), lobby.event.as_ref(), 0)
    }

    /// It is kept: the table closes, and everyone at it hears so.
    pub(super) fn put_aside(&mut self, lobby_id: u64) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(at) = self.lobbies.iter().position(|l| l.id == lobby_id) else { return out };
        let lobby = self.lobbies.remove(at);
        // First, or its players would get the list of the others too.
        self.push_browser_list(&mut out);
        for conn in lobby.members() {
            self.conn_lobby.remove(&conn);
            out.send(conn, ServerMsg::PutAside { code: lobby.code.clone(), turn: 0 });
        }
        self.aside.push(lobby.code);
        out
    }

    /// It couldn't be: the table stays open.
    pub(super) fn stays(&mut self, lobby_id: u64, now: Instant) -> LobbyOutcome {
        let mut out = LobbyOutcome::default();
        let Some(lobby) = self.lobbies.iter_mut().find(|l| l.id == lobby_id) else { return out };
        // Or it would be tried again and again.
        lobby.kept = false;
        if let Some(draft) = lobby.draft.as_mut().filter(|_| !lobby.waits) {
            draft.go_on(now);
        }
        for conn in lobby.members() {
            let message = "it couldn't be written down here, so it isn't put aside".into();
            out.send(conn, ServerMsg::LobbyError { message });
        }
        lobby.call_off(&mut out);
        out
    }

    /// A table that was put aside opens again, for its players to come back to.
    pub(super) fn reopen(&mut self, table: Table, now: Instant) {
        let server = self.bot_policy.server || table.event.is_some();
        let seats = table.seats.into_iter().map(|s| match s {
            TableSeat::Player(who) => Slot::Held { who, until: now + AWAY },
            // The first one back runs it, if the server doesn't.
            TableSeat::Bot { kind, .. } => {
                Slot::Bot { kind, runner: (!server).then_some(ConnId(u64::MAX)), instead_of: None }
            }
        });
        eprintln!("lobby: a {} table is open again", table.format.label());
        self.aside.retain(|code| *code != table.code);
        self.open(table.name, table.format, table.cube, table.settings, table.code, seats.collect());
        let lobby = self.lobbies.last_mut().expect("just opened");
        (lobby.between, lobby.draft, lobby.event) = (table.series.map(Between::new), table.draft, table.event);
        (lobby.kept, lobby.waits) = (true, true);
        // One that a server went down with had its time running.
        if let Some(draft) = &mut lobby.draft {
            draft.pause(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{a_draft, a_match, both_back, draft_view, info_for, lobby_error, play_out, seat_token};
    use super::*;

    fn keeps() -> LobbyManager {
        LobbyManager { keeps: true, ..LobbyManager::new() }
    }

    fn asks(m: &mut LobbyManager, conn: u64, yes: bool) -> LobbyOutcome {
        m.handle(ConnId(conn), ClientMsg::PutAside { yes })
    }

    fn asked(out: &LobbyOutcome, conn: u64) -> Option<Option<crate::net::AsideAsked>> {
        out.sends.iter().rev().find_map(|(to, msg)| match msg {
            ServerMsg::AsideAsked { asked } if to.0 == conn => Some(asked.clone()),
            _ => None,
        })
    }

    /// The table that `out` puts aside goes on the shelf, as the server does it, and off
    /// again another day.
    fn another_day(m: &mut LobbyManager, out: &LobbyOutcome, now: Instant) -> LobbyOutcome {
        let [id] = out.rest[..] else { panic!("one table is to be put aside, not {:?}", out.rest) };
        let game = m.write_down(id, now).expect("it is written down");
        let told = m.put_aside(id);
        assert!(m.lobbies.iter().all(|l| l.id != id) && m.aside.contains(&game.code));
        let text = serde_json::to_string(&game).unwrap();
        let game: aside::Game = serde_json::from_str(&text).unwrap();
        let table: SavedTable = serde_json::from_value(game.table).unwrap();
        m.reopen(table.restore(now).expect("it is of this version"), now);
        assert!(m.aside.is_empty());
        told
    }

    fn put_aside(out: &LobbyOutcome) -> Vec<u64> {
        let told = out.sends.iter().filter(|(_, msg)| matches!(msg, ServerMsg::PutAside { turn: 0, .. }));
        told.map(|(conn, _)| conn.0).collect()
    }

    fn comes(m: &mut LobbyManager, conn: u64, name: &str, token: &str, now: Instant) -> LobbyOutcome {
        m.register(ConnId(conn));
        m.handle(ConnId(conn), ClientMsg::JoinMatch { name: name.into() });
        m.play_again(ConnId(conn), token, now)
    }

    /// Both agree in the middle of a draft. Another day it is where it was, and waits for
    /// the second as long as they need, however little time there is for a pick. It is put
    /// aside again when they leave before that.
    #[test]
    fn a_draft_goes_on_another_day() {
        let mut m = keeps();
        let begun = a_draft(&mut m, TableSettings { move_seconds: 60, ..Default::default() });
        let [anns, bobs] = [1, 2].map(|c| seat_token(&begun, c).unwrap());
        for conn in [1, 2] {
            m.handle(ConnId(conn), ClientMsg::DraftPick { pick: 1, card: 0, also: None });
        }
        let out = m.handle(ConnId(1), ClientMsg::DraftPick { pick: 2, card: 3, also: None });
        let was = draft_view(&out, 1).unwrap();

        let out = asks(&mut m, 1, true);
        assert_eq!(asked(&out, 2), Some(Some(crate::net::AsideAsked { by: 0, waiting: vec![1] })));
        assert!(out.rest.is_empty() && put_aside(&out).is_empty());
        let out = asks(&mut m, 2, false);
        assert_eq!((asked(&out, 1), lobby_error(&out)), (Some(None), Some("Bob would rather play on".into())));
        assert!(lobby_error(&asks(&mut m, 1, true)).unwrap().contains("ask again"));
        // A minute later.
        m.lobbies[0].aside = Aside::default();
        asks(&mut m, 2, true);
        let out = asks(&mut m, 1, true);
        let now = Instant::now();
        assert_eq!(put_aside(&another_day(&mut m, &out, now)), [1, 2]);

        let out = comes(&mut m, 11, "Ann", &anns, now);
        let info = info_for(&out, ConnId(11));
        assert_eq!((info.waits, info.players, info.held_seats[0].name.as_str()), (true, 1, "Bob"));
        let view = draft_view(&out, 11).unwrap();
        assert_eq!((view.pick, &view.pack, view.taking, &view.waiting[..]), (2, &was.pack, Some(3), &[1][..]));
        assert_eq!(view.seconds, None, "nobody's time runs");
        let hour = Duration::from_secs(3600);
        assert!(draft_view(&m.tick(now + 5 * hour), 11).is_none(), "the packs stay where they are");
        assert_eq!(m.lobbies[0].bot_count(), 0);

        // She leaves, and then is back. Then her connection drops, for a moment and for good.
        let out = m.handle(ConnId(11), ClientMsg::LeaveLobby);
        assert!(put_aside(&another_day(&mut m, &out, now)).is_empty());
        comes(&mut m, 12, "Ann", &anns, now);
        m.disconnect(ConnId(12));
        assert!(m.tick(now).rest.is_empty());
        comes(&mut m, 13, "Ann", &anns, now);
        assert!(m.tick(now + COMES_BACK).rest.is_empty());
        m.disconnect(ConnId(13));
        assert!(m.tick(now).rest.is_empty());
        let out = m.tick(now + COMES_BACK);
        another_day(&mut m, &out, now);

        // Bob has only the code.
        let code = m.lobbies[0].code.clone();
        assert_eq!(m.waited_for(&code, "Bob"), Some(bobs.clone()));
        assert_eq!(m.waited_for(&code, "Eve"), None);
        // The clock again: a slow machine has spent a second by now, and what a joiner is
        // shown is timed by the clock itself.
        let now = Instant::now();
        comes(&mut m, 22, "Bob", &bobs, now);
        comes(&mut m, 21, "Ann", &anns, now);
        let out = m.tick(now);
        assert!(!info_for(&out, ConnId(22)).waits);
        let seconds = draft_view(&out, 22).unwrap().seconds;
        assert_eq!(seconds, Some(60), "from now on");
        let out = m.tick(now + Duration::from_secs(60));
        let view = draft_view(&out, 21).unwrap();
        assert_eq!((view.pick, &view.picks[1]), (3, &was.pack[3]));
        // Everyone was back, so it goes on without whoever leaves now.
        let out = m.handle(ConnId(22), ClientMsg::LeaveLobby);
        assert_eq!((info_for(&out, ConnId(21)).bots, out.rest.len()), (1, 0));
    }

    /// The match stands as it stood, and the one who is there can let a bot play instead
    /// of someone who doesn't come.
    #[test]
    fn a_match_goes_on_another_day() {
        let mut m = keeps();
        a_match(&mut m);
        let now = Instant::now();
        assert!(lobby_error(&asks(&mut m, 1, true)).unwrap().contains("nothing has begun"));
        play_out(&mut m, 1, 7, now);
        both_back(&mut m, [11, 12], now);
        asks(&mut m, 11, true);
        let out = asks(&mut m, 12, true);
        another_day(&mut m, &out, now);
        let [info, _] = both_back(&mut m, [21, 22], now);
        assert_eq!(info.series.unwrap().standing.wins, [1, 0]);
        m.tick(now);
        for conn in [21, 22] {
            let out = m.handle(ConnId(conn), ClientMsg::NextGame { ready: true, go_first: true });
            assert_eq!(out.start.is_some(), conn == 22);
        }
        // A server that has nowhere to keep it says so.
        let mut m = LobbyManager::new();
        a_draft(&mut m, TableSettings::default());
        assert!(lobby_error(&asks(&mut m, 1, true)).unwrap().contains("doesn't keep"));
    }

    /// Someone at the table is still asked when the last pick is made: the question is
    /// about the decks then. With an older client there is none.
    #[test]
    fn a_table_that_goes_on_is_still_asked() {
        let mut m = keeps();
        a_draft(&mut m, TableSettings::default());
        asks(&mut m, 1, true);
        super::super::tests::draft_all(&mut m, &[1, 2]);
        let out = m.tick(Instant::now());
        assert!(asked(&out, 2).is_none() && m.lobbies[0].aside.stands().is_some());
        // Bob goes, and nobody but Ann is left to say so.
        let bobs = m.disconnect(ConnId(2));
        assert!(bobs.rest.is_empty());
        let out = m.tick(Instant::now());
        assert_eq!(out.rest.len(), 1);
        let now = Instant::now();
        let out = {
            let mut m = keeps();
            a_draft(&mut m, TableSettings::default());
            m.older.insert(ConnId(2), 12);
            asks(&mut m, 1, true)
        };
        assert!(lobby_error(&out).unwrap().contains("Bob's version"));
        // It can't be written down: the table stays, and isn't tried again.
        let id = m.lobbies[0].id;
        let out = m.stays(id, now);
        assert!(lobby_error(&out).is_some() && m.tick(now).rest.is_empty());
    }
}
