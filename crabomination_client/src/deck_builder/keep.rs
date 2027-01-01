//! Keep or mulligan? Under a sample hand: the player says what they would do with it,
//! and bots play it on both ways in the background, against decks about as good
//! (`crabomination::opening`). The bars fill as they do.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use crabomination::deck_test::Won;
use crabomination::opening::{Opening, Tally, Verdict};

use super::trial::spread;
use super::{Act, Bench, HAND, Over};
use crate::dealing::Gauntlet;
use crate::deck_import::import_deck;
use crate::menu::MenuFields;
use crate::theme::{self, UiFonts};
use crate::ui_kit::{Look, button, column, note, percent, row, share_bar, text};

/// How many games are played each way, and so many more when asked to go on: a game for
/// four takes much longer.
const fn games(seats: usize) -> u32 {
    if seats > 2 { 24 } else { 60 }
}

/// The hand that was answered, and how often the answers were right.
#[derive(Resource, Default)]
pub(super) struct Practice {
    hand: Option<Played>,
    right: u32,
    wrong: u32,
    /// Why there is nothing to say about the last one.
    why: String,
}

struct Played {
    opening: Opening,
    /// What the player would do.
    kept: bool,
    /// It is in `right` or `wrong`, or it was too close to be.
    counted: bool,
    seats: usize,
    shared: Arc<Shared>,
}

struct Shared {
    /// The games to be played each way, those begun, and whether to stop.
    of: AtomicU32,
    begun: AtomicU32,
    stop: AtomicBool,
    busy: AtomicBool,
    tally: Mutex<Tally>,
}

impl Drop for Played {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

impl Played {
    fn is_busy(&self) -> bool {
        self.shared.busy.load(Ordering::Relaxed)
    }

    fn tally(&self) -> Tally {
        self.shared.tally.lock().map_or_else(|_| Tally::default(), |tally| *tally)
    }

    fn start(&self, list: &str, fields: &MenuFields) -> Result<(), String> {
        let deck = import_deck(list, fields.format).map_err(|why| why.summary.trim_end_matches('.').to_string())?;
        let (fields, seats, opening) = (fields.clone(), self.seats, self.opening.clone());
        let (shared, done) = (self.shared.clone(), self.shared.clone());
        shared.busy.store(true, Ordering::Relaxed);
        let one = move |gauntlet: &Gauntlet| {
            let n = shared.begun.fetch_add(1, Ordering::Relaxed);
            if shared.stop.load(Ordering::Relaxed) || n >= shared.of.load(Ordering::Relaxed) {
                return false;
            }
            let pair = opening.play(&gauntlet.game(n).0, rand::random());
            if let Ok(mut tally) = shared.tally.lock() {
                tally.add(pair);
            }
            true
        };
        let started = spread(
            "opening-hand",
            move || Gauntlet::new(&fields, fields.format, deck, seats),
            one,
            move || done.busy.store(false, Ordering::Relaxed),
        );
        if started.is_err() {
            self.shared.busy.store(false, Ordering::Relaxed);
        }
        started
    }
}

impl Practice {
    /// The player would keep this hand, or wouldn't.
    pub(super) fn answer(&mut self, keep: bool, opening: Opening, list: &str, fields: &MenuFields) {
        self.why.clear();
        self.hand = None;
        let seats = if fields.format.is_commander() { super::net::POD } else { 2 };
        let shared = Shared {
            of: AtomicU32::new(games(seats)),
            begun: AtomicU32::new(0),
            stop: AtomicBool::new(false),
            busy: AtomicBool::new(false),
            tally: Mutex::default(),
        };
        let played = Played { opening, kept: keep, counted: false, seats, shared: Arc::new(shared) };
        match played.start(list, fields) {
            Ok(()) => self.hand = Some(played),
            Err(why) => self.why = format!("Bots can't play this deck yet: {why}."),
        }
    }

    /// Play the same hand some more, to be surer. The first answer stays counted.
    pub(super) fn go_on(&mut self, list: &str, fields: &MenuFields) {
        let Some(hand) = self.hand.as_ref().filter(|hand| !hand.is_busy()) else { return };
        let played = hand.tally().games();
        hand.shared.begun.store(played, Ordering::Relaxed);
        hand.shared.of.store(played + games(hand.seats), Ordering::Relaxed);
        if let Err(why) = hand.start(list, fields) {
            self.why = format!("Bots can't play this deck now: {why}.");
        }
    }

    /// Another hand, or none.
    pub(super) fn clear(&mut self) {
        self.hand = None;
        self.why.clear();
    }

    /// Once all the games are played: whether the player was right, if that can be told.
    fn count(&mut self) {
        let Some(hand) = self.hand.as_mut().filter(|hand| !hand.counted && !hand.is_busy()) else { return };
        hand.counted = true;
        match was_right(hand.kept, hand.tally().verdict()) {
            Some(true) => self.right += 1,
            Some(false) => self.wrong += 1,
            None => {}
        }
    }
}

fn was_right(kept: bool, verdict: Verdict) -> Option<bool> {
    match verdict {
        Verdict::TooEarly | Verdict::Either => None,
        Verdict::Keep { .. } => Some(kept),
        Verdict::Mulligan { .. } => Some(!kept),
    }
}

/// What the games said, to someone who would have kept the hand, or not.
fn said(kept: bool, verdict: Verdict) -> String {
    let what = match verdict {
        Verdict::TooEarly => return "That was too few games to say.".into(),
        Verdict::Either => return "It makes no difference that shows: either is fine.".into(),
        Verdict::Keep { clearly: true } => "keeping it wins more often.",
        Verdict::Keep { clearly: false } => "keeping it seems a little better.",
        Verdict::Mulligan { clearly: true } => "a new hand wins more often.",
        Verdict::Mulligan { clearly: false } => "a new hand seems a little better.",
    };
    let you = if was_right(kept, verdict) == Some(true) { "You were right" } else { "The bots disagree" };
    format!("{you}: {what}")
}

/// Nobody is there for it any more.
pub(super) fn end(mut practice: ResMut<Practice>) {
    *practice = Practice::default();
}

// ── On screen ────────────────────────────────────────────────────────────────

/// What is under the hand: the question, or what the games say, and the buttons.
#[derive(Component)]
pub(super) struct Below(String);

pub(super) fn spawn(p: &mut ChildSpawnerCommands) {
    p.spawn((Node { flex_shrink: 0.0, ..column(8.0) }, Below(String::new())));
}

pub(super) fn draw(
    mut commands: Commands,
    mut practice: ResMut<Practice>,
    bench: Res<Bench>,
    fonts: Res<UiFonts>,
    mut below: Query<(Entity, &mut Below)>,
) {
    let Some(Over::Hand { drawn, .. }) = &bench.over else {
        if practice.hand.is_some() {
            practice.clear();
        }
        return;
    };
    practice.bypass_change_detection().count();
    let Ok((entity, mut below)) = below.single_mut() else { return };
    let hand = practice.hand.as_ref().map(|hand| (hand.is_busy(), hand.tally(), hand.shared.of.load(Ordering::Relaxed)));
    let shows = format!("{drawn} {hand:?} {} {} {}", practice.right, practice.wrong, practice.why);
    if below.0 == shows {
        return;
    }
    below.0 = shows;
    commands.entity(entity).despawn_children().with_children(|p| tell(p, &fonts, &practice, *drawn));
}

fn tell(p: &mut ChildSpawnerCommands, f: &UiFonts, practice: &Practice, drawn: usize) {
    let asks = drawn == HAND && practice.hand.is_none() && practice.why.is_empty();
    if asks {
        p.spawn(text(f, "Would you keep this hand, or draw another?", 15.0, theme::TEXT_PRIMARY));
    }
    if !practice.why.is_empty() {
        p.spawn(text(f, practice.why.clone(), 14.0, theme::ACCENT_ORANGE));
    }
    let mut busy = false;
    if let Some(hand) = &practice.hand {
        busy = hand.is_busy();
        let (tally, of) = (hand.tally(), hand.shared.of.load(Ordering::Relaxed));
        let even = 1.0 / hand.seats as f64;
        for (what, won, yours) in [("Keep", tally.kept(), hand.kept), ("Mulligan", tally.new_hand(), !hand.kept)] {
            rate(p, f, what, won, even, yours);
        }
        let line = if busy {
            format!("Bots are playing it on both ways: game {} of {of}.", (tally.games() + 1).min(of))
        } else {
            said(hand.kept, tally.verdict())
        };
        let color = if busy { theme::text_body() } else { theme::ACCENT_GOLD };
        p.spawn(text(f, line, 15.0, color));
    }
    if practice.right + practice.wrong > 0 {
        let of = practice.right + practice.wrong;
        p.spawn(note(f, format!("The bots agreed with you {} of {of} times. Close ones don't count.", practice.right)));
    }
    p.spawn(Node { flex_shrink: 0.0, ..row(8.0) }).with_children(|r| {
        if asks {
            button(r, f, "Keep", Look::Primary, Act::Keep(true));
            button(r, f, "Mulligan", Look::Primary, Act::Keep(false));
        }
        button(r, f, "New Hand", if asks { Look::Plain } else { Look::Primary }, Act::Hand);
        if practice.hand.is_none() {
            button(r, f, "Draw a Card", Look::Plain, Act::DrawCard);
        } else if !busy {
            button(r, f, "More Games", Look::Plain, Act::PlayItMore);
        }
        button(r, f, "Close", Look::Quiet, Act::CloseOver);
    });
}

/// "Keep  ▬▬▬▬  58%  35 of 60".
fn rate(p: &mut ChildSpawnerCommands, f: &UiFonts, what: &str, won: Won, even: f64, yours: bool) {
    p.spawn(row(12.0)).with_children(|r| {
        let cell = |width: f32| Node { width: Val::Px(width), flex_shrink: 0.0, ..default() };
        let ink = if yours { theme::ACCENT_GOLD } else { theme::TEXT_PRIMARY };
        let what = if yours { format!("{what} (you)") } else { what.to_string() };
        r.spawn(cell(120.0)).with_child(text(f, what, 15.0, ink));
        share_bar(r, won.share(), even, 300.0);
        let share = if won.of == 0 { String::new() } else { percent(won.share()) };
        r.spawn(cell(48.0)).with_child(text(f, share, 15.0, theme::TEXT_PRIMARY));
        r.spawn(note(f, format!("won {} of {}", won.won, won.of)));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_who_was_right() {
        let clearly = true;
        assert_eq!(said(true, Verdict::Keep { clearly }), "You were right: keeping it wins more often.");
        assert_eq!(said(true, Verdict::Mulligan { clearly }), "The bots disagree: a new hand wins more often.");
        assert_eq!(said(false, Verdict::Mulligan { clearly: false }), "You were right: a new hand seems a little better.");
        assert!(said(false, Verdict::Either).ends_with("either is fine."));
        assert_eq!([true, false].map(|kept| was_right(kept, Verdict::Either)), [None; 2]);
    }

    #[test]
    fn an_answer_counts_once_when_its_games_are_over() {
        let mut tally = Tally::default();
        (0..40).for_each(|_| tally.add([Some(false), Some(true)]));
        let answered = |kept: bool, busy: bool| {
            let shared = Shared {
                of: AtomicU32::new(40),
                begun: AtomicU32::new(40),
                stop: AtomicBool::new(false),
                busy: AtomicBool::new(busy),
                tally: Mutex::new(tally),
            };
            let opening = Opening { hand: vec!["Mountain"; 7], first: true };
            Some(Played { opening, kept, counted: false, seats: 2, shared: Arc::new(shared) })
        };
        let mut practice = Practice { hand: answered(true, true), ..default() };
        let counts = |practice: &mut Practice| {
            practice.count();
            (practice.right, practice.wrong)
        };
        assert_eq!(counts(&mut practice), (0, 0), "they are still playing");
        practice.hand = answered(true, false);
        assert_eq!([(); 2].map(|()| counts(&mut practice)), [(0, 1); 2]);
        practice.clear();
        practice.hand = answered(false, false);
        assert_eq!(counts(&mut practice), (1, 1));
    }
}
