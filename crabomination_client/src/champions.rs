//! Beat the champions: one famous deck against the winners of all eight World
//! Championships there are decks of, one after the other. Each is played once, won or
//! lost, and how many a deck has beaten at best is kept. Its page is the one of the famous
//! decks (`crate::famous`).

use std::collections::BTreeMap;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use crabomination::famous_decks::{FAMOUS_DECKS, FamousDeck, champions};
use serde::{Deserialize, Serialize};

use crate::famous::FamousButton;
use crate::menu::{MatchStart, PartOf};
use crate::net_plugin::CurrentView;
use crate::series::Series;
use crate::systems::modal_keys::StartHere;
use crate::theme::UiFonts;
use crate::ui_kit::{Look, body, button, row};

/// Where it is kept (`crate::storage`).
const KEY: &str = "champions";

/// One deck's way through all of them.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub(crate) struct Tour {
    id: u64,
    /// [`name_of`] the deck.
    deck: String,
    /// How it went with those that have been played.
    pub(crate) won: Vec<bool>,
}

/// How a deck is kept: nobody played two of them in one year.
fn name_of(deck: &FamousDeck) -> String {
    format!("{} {}", deck.year, deck.player)
}

impl Tour {
    /// Its deck's place in [`FAMOUS_DECKS`].
    pub(crate) fn deck(&self) -> Option<usize> {
        FAMOUS_DECKS.iter().position(|deck| name_of(deck) == self.deck)
    }

    /// The place of who is next, unless it is over.
    pub(crate) fn next(&self) -> Option<usize> {
        champions().nth(self.won.len())
    }

    pub(crate) fn beaten(&self) -> u32 {
        self.won.iter().filter(|won| **won).count() as u32
    }

    /// What its next match is a part of.
    pub(crate) fn part(&self) -> PartOf {
        PartOf::Champion(self.id, self.won.len())
    }
}

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
struct Kept {
    /// The last one begun, over or not.
    now: Option<Tour>,
    /// How many each deck has beaten at best, once it has played them all.
    best: BTreeMap<String, u32>,
}

#[derive(Resource, Default)]
pub(crate) struct Champions(Kept);

impl Champions {
    pub(crate) fn read(&mut self) {
        if let Some(kept) = crate::storage::load_json::<Kept>(KEY) {
            self.0 = kept;
        }
        // Of a version of the game that has other decks.
        self.0.now.take_if(|tour| tour.deck().is_none());
    }

    fn change(&mut self, change: impl FnOnce(&mut Kept)) {
        change(&mut self.0);
        if let Ok(json) = serde_json::to_string(&self.0) {
            crate::storage::save(KEY, &json);
        }
    }

    /// The last one, over or not.
    pub(crate) fn last(&self) -> Option<&Tour> {
        self.0.now.as_ref()
    }

    /// The one that goes on.
    pub(crate) fn on(&self) -> Option<&Tour> {
        self.last().filter(|tour| tour.next().is_some())
    }

    /// Whether that match is the next one. It isn't if its tour was given up since.
    fn is_next(&self, of: (u64, usize)) -> bool {
        self.on().is_some_and(|tour| (tour.id, tour.won.len()) == of)
    }

    pub(crate) fn best(&self, deck: &FamousDeck) -> Option<u32> {
        self.0.best.get(&name_of(deck)).copied()
    }

    pub(crate) fn begin(&mut self, deck: usize) {
        let tour = Tour { id: rand::random(), deck: name_of(&FAMOUS_DECKS[deck]), won: Vec::new() };
        self.change(|kept| kept.now = Some(tour));
    }

    pub(crate) fn give_up(&mut self) {
        self.change(|kept| kept.now = None);
    }

    fn played(&mut self, won: bool) {
        self.change(|kept| {
            let Some(tour) = &mut kept.now else { return };
            tour.won.push(won);
            if tour.next().is_none() {
                let best = kept.best.entry(tour.deck.clone()).or_default();
                *best = tour.beaten().max(*best);
            }
        });
    }
}

/// The match on the table is against this one of them.
#[derive(Resource)]
pub(crate) struct AtChampion {
    of: (u64, usize),
    /// How it was before the match was over: a take-back can undo that.
    before: Option<Kept>,
}

/// The match on the table has just been started, or gone on with.
pub(crate) fn sit_down(world: &mut World) {
    match world.get_resource::<MatchStart>().map(MatchStart::part_of) {
        Some(PartOf::Champion(id, at)) => {
            if let Some(mut champions) = world.get_resource_mut::<Champions>() {
                champions.read();
            }
            world.insert_resource(AtChampion { of: (id, at), before: None });
        }
        _ => _ = world.remove_resource::<AtChampion>(),
    }
}

/// Before the end screen, which tells how it goes on. A draw is played again.
pub(crate) fn follow_match(
    view: Res<CurrentView>,
    series: Option<Res<Series>>,
    at: Option<ResMut<AtChampion>>,
    mut champions: ResMut<Champions>,
) {
    let (Some(mut at), Some(cv)) = (at, view.0.as_ref().filter(|cv| !cv.read_only)) else { return };
    let winner = match &series {
        Some(series) => series.winner(),
        None => cv.game_over.flatten(),
    };
    match winner.map(|winner| cv.same_team(winner, cv.your_seat)) {
        Some(won) if at.before.is_none() => {
            if champions.is_next(at.of) {
                at.before = Some(champions.0.clone());
                champions.played(won);
            }
        }
        None if at.before.is_some() => {
            let before = at.before.take().unwrap_or_default();
            champions.change(|kept| *kept = before);
        }
        _ => {}
    }
}

/// The match of it that is on the table, if it is one.
#[derive(SystemParam)]
pub(crate) struct Here<'w> {
    at: Option<Res<'w, AtChampion>>,
    champions: Option<Res<'w, Champions>>,
}

impl Here<'_> {
    pub(crate) fn is_on(&self) -> bool {
        self.at.is_some()
    }
}

/// "You have beaten 3 of 4 champions, with 4 to go."
pub(crate) fn so_far(tour: &Tour) -> String {
    let (of, left) = (tour.won.len(), champions().count() - tour.won.len());
    match (tour.beaten() as usize, left) {
        (won, 0) if won == of => format!("You have beaten all {of} champions!"),
        (won, 0) => format!("You have beaten {won} of the {of} champions."),
        (won, _) => format!("You have beaten {won} of {of}, with {left} to go."),
    }
}

/// What the end screen has for a match of it.
pub(crate) fn go_on(p: &mut ChildSpawnerCommands, f: &UiFonts, here: &Here) {
    let (Some(at), Some(champions)) = (&here.at, &here.champions) else { return };
    let tour = champions.last().filter(|tour| at.before.is_some() && tour.id == at.of.0);
    let (line, label) = match tour {
        Some(tour) => (so_far(tour), if tour.next().is_some() { "To the Next Champion" } else { "Back to the Champions" }),
        None if champions.is_next(at.of) => ("Nobody has won. Play it again.".into(), "Back to the Champions"),
        None => ("You have given that up, so this one doesn't count.".into(), "Back to the Champions"),
    };
    p.spawn(body(f, line));
    p.spawn(row(14.0)).with_children(|r| {
        button(r, f, label, Look::Main, (FamousButton { champions: true }, StartHere));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deck_meets_all_eight_and_its_best_is_kept() {
        let mut now = Champions::default();
        let deck = 4;
        for (round, results) in [[true, false, true, true, false, true, true, true], [false; 8]].into_iter().enumerate() {
            now.begin(deck);
            let tour = now.on().unwrap();
            assert_eq!((tour.deck(), tour.next()), (Some(deck), Some(0)), "1997 comes first");
            for (i, won) in results.into_iter().enumerate() {
                let tour = now.on().unwrap();
                assert!(matches!(tour.part(), PartOf::Champion(_, at) if at == i));
                let next = &FAMOUS_DECKS[tour.next().unwrap()];
                assert!(next.champion && next.year == 1997 + i as u16, "{}", next.title());
                now.played(won);
            }
            assert!(now.on().is_none(), "that was the last");
            assert_eq!(now.last().unwrap().won, results);
            assert_eq!(now.best(&FAMOUS_DECKS[deck]), Some(6), "after {}", round + 1);
        }
        now.begin(deck);
        let PartOf::Champion(id, 0) = now.on().unwrap().part() else { panic!("nobody has been played") };
        assert!(now.is_next((id, 0)) && !now.is_next((id, 1)));
        now.begin(deck);
        assert!(!now.is_next((id, 0)), "it was another time");
        for _ in 0..8 {
            now.played(false);
        }
        let mut read = Champions::default();
        read.read();
        assert_eq!(read.0, now.0);
        assert_eq!(so_far(read.last().unwrap()), "You have beaten 0 of the 8 champions.");
    }
}
