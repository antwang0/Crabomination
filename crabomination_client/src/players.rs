//! The people you have played with online: the menu lists them, to look in on
//! their server or to invite them to yours, and a table points out the ones who
//! are on its server ([`crabomination::net::ServerMsg::Around`]).
//!
//! There is no list of who is online anywhere: a game goes over its host's own
//! server, so the most that is known of someone is where you last played.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crabomination::net::LobbyInfo;

/// Where they are kept (`crate::storage`).
const KEY: &str = "players";
/// As many as are kept.
const MOST: usize = 50;

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(crate) struct Player {
    pub(crate) name: String,
    pub(crate) games: u32,
    /// When the last one began, in seconds since 1970.
    pub(crate) last: u64,
    /// The server it was on, or empty if that was ours.
    #[serde(default)]
    pub(crate) server: String,
}

impl Player {
    /// "3 games, the last one yesterday".
    pub(crate) fn about(&self, now: u64) -> String {
        let when = days_ago(self.last, now);
        match self.games {
            1 => format!("1 game, {when}"),
            n => format!("{n} games, the last one {when}"),
        }
    }
}

/// "yesterday", "3 days ago". Both are in seconds since 1970.
pub(crate) fn days_ago(then: u64, now: u64) -> String {
    match now.saturating_sub(then) / 86_400 {
        0 => "today".to_string(),
        1 => "yesterday".to_string(),
        days @ 2..=30 => format!("{days} days ago"),
        days => format!("{} ago", crate::ui_kit::count(days as usize / 30, "month")),
    }
}

/// Everyone you have played with, the latest first.
#[derive(Resource, Default)]
pub(crate) struct Players(Vec<Player>);

impl Players {
    pub(crate) fn all(&self) -> &[Player] {
        &self.0
    }

    pub(crate) fn find(&self, name: &str) -> Option<&Player> {
        self.0.iter().find(|p| p.name == name)
    }

    /// A game with `names` has begun on `server`.
    fn met(&mut self, names: &[&str], server: &str, now: u64) {
        for name in names.iter().rev() {
            let had = self.0.iter().position(|p| p.name == *name).map(|i| self.0.remove(i));
            let games = had.map_or(0, |p| p.games) + 1;
            self.0.insert(0, Player { name: name.to_string(), games, last: now, server: server.into() });
        }
        self.0.truncate(MOST);
    }

    /// The game at this table begins, for the player in seat `me`.
    pub(crate) fn play(&mut self, info: &LobbyInfo, me: usize, server: &str) {
        let others = crate::systems::lobby_ui::other_players(info, me);
        if others.is_empty() {
            return;
        }
        let server = if crate::online::is_here(server) { "" } else { server };
        self.met(&others, server, crate::systems::match_history::now_secs());
        if let Ok(json) = serde_json::to_string(&self.0) {
            crate::storage::save(KEY, &json);
        }
    }

    /// `names`, those you have played with first.
    pub(crate) fn known_first<'a>(&self, names: &'a [String]) -> Vec<(&'a str, Option<&Player>)> {
        let mut all: Vec<_> = names.iter().map(|name| (name.as_str(), self.find(name))).collect();
        all.sort_by_key(|(_, known)| std::cmp::Reverse(known.map(|p| p.last)));
        all
    }
}

pub(crate) fn load(mut players: ResMut<Players>) {
    if let Some(known) = crate::storage::load_json(KEY) {
        players.0 = known;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn those_you_played_last_come_first() {
        const DAY: u64 = 86_400;
        let mut players = Players::default();
        players.met(&["Bob"], "192.0.2.7:7777", 100 * DAY);
        players.met(&["Cleo", "Dan"], "", 103 * DAY);
        players.met(&["Bob"], "", 104 * DAY);
        let names: Vec<&str> = players.all().iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Bob", "Cleo", "Dan"]);
        let about = |name: &str, day| players.find(name).unwrap().about(day * DAY);
        assert_eq!(about("Bob", 105), "2 games, the last one yesterday");
        assert_eq!(about("Cleo", 103), "1 game, today");
        assert_eq!(about("Cleo", 110), "1 game, 7 days ago");
        assert_eq!(about("Cleo", 170), "1 game, 2 months ago");
        assert_eq!(players.find("Bob").unwrap().server, "", "where the last one was");

        let around = ["Zed", "Dan", "Bob"].map(String::from);
        let order: Vec<&str> = players.known_first(&around).iter().map(|(name, _)| *name).collect();
        assert_eq!(order, ["Bob", "Dan", "Zed"]);
        for i in 0..100 {
            players.met(&[&format!("P{i}")], "", 200 * DAY);
        }
        assert_eq!(players.all().len(), MOST);
    }
}
