//! Putting a networked game aside, to go on with it another day: how its table
//! decides on that ([`ClientMsg::PutAside`]), and where the server keeps it.
//!
//! Everyone who is there has to want it. Someone who isn't, or who seems to
//! have left the computer (`stand_in`), has no say: to wait for them is a good
//! reason to put a game aside.
//!
//! The match then ends without a winner, and the server keeps its record
//! (`game_record::Journal`) and its table on a [`Shelf`]. Whoever of its players
//! comes first has the game taken up again ([`ClientMsg::TakeUp`]), and it waits
//! for the others for as long as they need, or has a bot play for them if the
//! ones who are there say so. When they all leave, it is put aside again.
//!
//! A table where something goes on without a game being played (a draft, decks to
//! build, a match between two games, a tournament between two rounds) is put
//! aside in the same way, and is on the shelf without a record (`lobby::rest`).
//!
//! [`ClientMsg::PutAside`]: crate::net::ClientMsg::PutAside
//! [`ClientMsg::TakeUp`]: crate::net::ClientMsg::TakeUp

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use web_time::Instant;

use serde::{Deserialize, Serialize};

use super::game_record;
use crate::net::AsideAsked;

/// Where a match's players can put it aside ([`MatchOptions::keep`]).
///
/// [`MatchOptions::keep`]: super::MatchOptions::keep
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keep {
    /// What it goes by, in an invite ([`crate::invite`]).
    pub code: String,
    /// It has been left before, so it is put aside when nobody is at it: there
    /// is no one to ask, and it wasn't over the last time either.
    pub again: bool,
}

/// How long the table has to answer.
pub(super) const ASK_FOR: Duration = Duration::from_secs(90);

/// How long nobody can ask again once someone wanted to play on.
const PLAY_ON_FOR: Duration = Duration::from_secs(60);

/// Whether to put the game aside, while the table decides.
struct Question {
    by: usize,
    yes: Vec<usize>,
    until: Instant,
}

/// What came of it.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Said {
    /// The game is put aside.
    Agreed,
    /// It isn't, and the table is told why.
    PlaysOn(String),
}

/// How the table stands on putting the game aside.
#[derive(Default)]
pub(super) struct Aside {
    question: Option<Question>,
    /// What the table last heard.
    shown: Option<AsideAsked>,
    not_before: Option<Instant>,
}

impl Aside {
    /// `seat` wants to put the game aside, or doesn't. `names` are the seats'.
    pub fn say(&mut self, seat: usize, yes: bool, names: &[String], now: Instant) -> Result<Option<Said>, &'static str> {
        match (&mut self.question, yes) {
            (Some(q), true) => {
                if !q.yes.contains(&seat) {
                    q.yes.push(seat);
                }
            }
            (Some(q), false) => {
                let text = match q.by == seat {
                    true => format!("{} would play on after all", names[seat]),
                    false => format!("{} would rather play on", names[seat]),
                };
                self.question = None;
                self.not_before = Some(now + PLAY_ON_FOR);
                return Ok(Some(Said::PlaysOn(text)));
            }
            (None, true) => {
                if self.not_before.is_some_and(|at| now < at) {
                    return Err("the table has just decided to play on: ask again in a minute");
                }
                self.question = Some(Question { by: seat, yes: vec![seat], until: now + ASK_FOR });
            }
            // Too late.
            (None, false) => {}
        }
        Ok(None)
    }

    fn waiting(q: &Question, voters: &[usize]) -> Vec<usize> {
        voters.iter().copied().filter(|seat| !q.yes.contains(seat)).collect()
    }

    /// What `voters`, who are there and still in the game, have come to.
    pub fn decided(&mut self, voters: &[usize], now: Instant) -> Option<Said> {
        let q = self.question.as_ref()?;
        if voters.is_empty() {
            // They can say so when they are back.
            self.question = None;
            return None;
        }
        if Self::waiting(q, voters).is_empty() {
            return Some(Said::Agreed);
        }
        if q.until <= now {
            self.question = None;
            return Some(Said::PlaysOn("not everyone has answered, so the game goes on".into()));
        }
        None
    }

    /// When there is next something to decide.
    pub fn wake_at(&self) -> Option<Instant> {
        self.question.as_ref().map(|q| q.until)
    }

    /// There is nothing to put aside any more.
    pub fn drop_it(&mut self) {
        self.question = None;
    }

    /// How it stands, for someone who has just come.
    pub fn stands(&self) -> Option<AsideAsked> {
        self.shown.clone()
    }

    /// How it stands, if that is news.
    pub fn news(&mut self, voters: &[usize]) -> Option<Option<AsideAsked>> {
        let now = self.question.as_ref().map(|q| AsideAsked { by: q.by, waiting: Self::waiting(q, voters) });
        (now != self.shown).then(|| {
            self.shown.clone_from(&now);
            now
        })
    }
}

/// How many games a server keeps, and for how long.
const KEPT: usize = 50;
const KEPT_FOR: Duration = Duration::from_secs(90 * 24 * 60 * 60);

const PREFIX: &str = "aside-";

/// A game that was put aside, or a table without one.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Game {
    pub code: String,
    /// Each player's seat, name and token (`ServerMsg::ResumeToken`).
    pub players: Vec<(usize, String, String)>,
    /// 0: there was no game being played.
    pub turn: u32,
    /// The table it is played at, as the lobby server writes one down.
    pub table: serde_json::Value,
}

impl Game {
    /// The token of the player who goes by `name`, if only one does.
    pub fn token_of(&self, name: &str) -> Option<&str> {
        let mut named = self.players.iter().filter(|(_, n, _)| n == name).map(|(_, _, token)| token.as_str());
        named.next().filter(|_| named.next().is_none())
    }

    fn knows(&self, token: &str) -> bool {
        self.players.iter().any(|(_, _, t)| t == token)
    }
}

/// The games that were put aside at a server, beside the matches it is running:
/// for each, `aside-<code>.json` ([`Game`]) and `aside-<code>.jsonl`, the
/// match's record, if one was being played.
pub struct Shelf(PathBuf);

impl Shelf {
    pub fn new(dir: &Path) -> Self {
        Self(dir.to_owned())
    }

    fn file(&self, code: &str) -> PathBuf {
        self.0.join(format!("{PREFIX}{code}.json"))
    }

    fn record(&self, code: &str) -> PathBuf {
        self.0.join(format!("{PREFIX}{code}.jsonl"))
    }

    /// Every game on it, the latest first, with when it was put there.
    fn dated(&self) -> Vec<(SystemTime, Game)> {
        let files = std::fs::read_dir(&self.0).into_iter().flatten().flatten();
        let ours = |f: &std::fs::DirEntry| {
            f.file_name().to_str().is_some_and(|n| n.starts_with(PREFIX) && n.ends_with(".json"))
        };
        let read = |f: std::fs::DirEntry| {
            let at = f.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            Some((at, serde_json::from_str(&std::fs::read_to_string(f.path()).ok()?).ok()?))
        };
        let mut games: Vec<(SystemTime, Game)> = files.filter(ours).filter_map(read).collect();
        games.sort_by_key(|g| std::cmp::Reverse(g.0));
        games
    }

    pub fn games(&self) -> Vec<Game> {
        self.dated().into_iter().map(|(_, game)| game).collect()
    }

    pub fn find(&self, token: &str) -> Option<Game> {
        self.games().into_iter().find(|game| game.knows(token))
    }

    /// Whether the game with this code was being played.
    pub fn has_record(&self, code: &str) -> bool {
        self.record(code).exists()
    }

    /// Put `game` on it, whose record is at `record` if it was being played. The
    /// oldest go once there are too many.
    pub fn put(&self, game: &Game, record: Option<&Path>) -> std::io::Result<()> {
        let part = self.0.join("aside.new");
        let mut f = game_record::private_file(&part)?;
        f.write_all(serde_json::to_string(game)?.as_bytes())?;
        drop(f);
        if let Some(record) = record {
            std::fs::rename(record, self.record(&game.code))?;
        }
        std::fs::rename(part, self.file(&game.code))?;
        let now = SystemTime::now();
        for (i, (at, old)) in self.dated().iter().enumerate() {
            if i >= KEPT || now.duration_since(*at).is_ok_and(|age| age > KEPT_FOR) {
                self.forget(&old.code);
            }
        }
        Ok(())
    }

    /// Put a game on it that came from another server (`handover`).
    pub fn receive(&self, game: &str, record: &str) -> std::io::Result<Game> {
        let mut game: Game = serde_json::from_str(game)?;
        // It becomes the name of a file.
        game.code = crate::invite::normalize_lobby_code(&game.code).ok_or(std::io::ErrorKind::InvalidData)?;
        std::fs::create_dir_all(&self.0)?;
        let part = self.0.join("aside.record");
        game_record::private_file(&part)?.write_all(record.as_bytes())?;
        self.put(&game, Some(&part))?;
        Ok(game)
    }

    /// Take the game with this code off it. Its record goes to `record`.
    pub fn take(&self, code: &str, record: &Path) -> std::io::Result<()> {
        std::fs::rename(self.record(code), record)?;
        std::fs::remove_file(self.file(code))
    }

    pub fn forget(&self, code: &str) {
        let _ = std::fs::remove_file(self.file(code));
        let _ = std::fs::remove_file(self.record(code));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everyone there has to want it, one who doesn't ends the matter, and it
    /// can't be asked for again at once.
    #[test]
    fn everyone_there_has_to_agree() {
        let names = ["Ann", "Bob", "Cid"].map(String::from);
        let mut aside = Aside::default();
        let start = Instant::now();
        let asked = |by, waiting: &[usize]| Some(Some(AsideAsked { by, waiting: waiting.to_vec() }));
        assert_eq!(aside.news(&[0, 1, 2]), None);
        assert_eq!(aside.say(1, false, &names, start), Ok(None), "to what?");
        assert_eq!(aside.say(1, true, &names, start), Ok(None));
        assert_eq!(aside.decided(&[0, 1, 2], start), None);
        assert_eq!(aside.news(&[0, 1, 2]), asked(1, &[0, 2]));
        assert_eq!(aside.news(&[0, 1, 2]), None, "once");
        let _ = aside.say(0, true, &names, start);
        // Cid drops: nobody waits for their answer.
        assert_eq!(aside.decided(&[0, 1, 2], start), None);
        assert_eq!(aside.decided(&[0, 1], start), Some(Said::Agreed));

        let plays_on = |text: &str| Some(Said::PlaysOn(text.into()));
        assert_eq!(aside.say(2, false, &names, start), Ok(plays_on("Cid would rather play on")));
        assert_eq!(aside.news(&[0, 1, 2]), Some(None));
        assert!(aside.say(1, true, &names, start).is_err());
        let later = start + PLAY_ON_FOR;
        assert_eq!(aside.say(1, true, &names, later), Ok(None));
        assert_eq!(aside.wake_at(), Some(later + ASK_FOR));
        assert_eq!(aside.decided(&[0, 1], later + ASK_FOR), plays_on("not everyone has answered, so the game goes on"));
        assert_eq!(aside.wake_at(), None);
        let _ = aside.say(1, true, &names, later);
        assert_eq!(aside.say(1, false, &names, later), Ok(plays_on("Bob would play on after all")));
        // The last one there leaves with the question open.
        let _ = aside.say(1, true, &names, later + PLAY_ON_FOR);
        assert_eq!(aside.decided(&[], later + PLAY_ON_FOR), None);
        assert_eq!(aside.wake_at(), None);
    }

    #[test]
    fn the_shelf_keeps_the_latest_games() {
        let dir = std::env::temp_dir().join(format!("crab-shelf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let shelf = Shelf::new(&dir);
        let record = dir.join("match-1.jsonl");
        let game = |n: usize| Game {
            code: format!("C{n:03}"),
            players: vec![(0, "Ann".into(), format!("a{n}")), (2, "Bob".into(), format!("b{n}"))],
            turn: 3,
            table: serde_json::Value::Null,
        };
        for n in 0..KEPT + 2 {
            std::fs::write(&record, format!("{n}")).unwrap();
            shelf.put(&game(n), Some(&record)).unwrap();
            assert!(!record.exists());
            // A file's time can be as coarse as this.
            std::thread::sleep(Duration::from_millis(5));
        }
        let kept = shelf.games();
        assert_eq!((kept.len(), kept[0].code.as_str()), (KEPT, "C051"));
        assert!(shelf.find("a0").is_none() && shelf.find("a1").is_none());
        let found = shelf.find("b7").unwrap();
        assert_eq!((found.code.as_str(), found.turn), ("C007", 3));
        assert_eq!(found.token_of("Ann"), Some("a7"));
        assert_eq!(found.token_of("Eve"), None);

        shelf.take("C007", &record).unwrap();
        assert_eq!(std::fs::read_to_string(&record).unwrap(), "7");
        assert!(shelf.find("b7").is_none());
        shelf.forget("C008");
        assert_eq!(shelf.games().len(), KEPT - 2);
        // A table without a game.
        shelf.put(&game(60), None).unwrap();
        assert!(shelf.find("b60").is_some() && shelf.has_record("C009") && !shelf.has_record("C060"));
        shelf.forget("C060");
        assert!(shelf.find("b60").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
