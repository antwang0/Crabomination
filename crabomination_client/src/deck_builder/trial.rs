//! Test Deck: bots play the deck many times against others about as good, in the
//! background, and the report fills in as they do (`crabomination::deck_test`). It goes
//! on while the deck is being worked on, and says so if it was another by then.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy::prelude::*;
use crabomination::deck_test::{self, ENOUGH_LANDS, LANDS_BY, Report, STUCK_FOR, Won};
use crabomination::server::ENGINE_STACK_BYTES;

use super::screen::{OPAQUE, hover};
use super::{Act, Bench, Over};
use crate::dealing::Gauntlet;
use crate::deck_import::import_deck;
use crate::deck_versions::{self, Tested};
use crate::menu::{MatchFormat, MenuFields};
use crate::theme::{self, RADIUS_BUTTON, UiFonts};
use crate::ui_kit::{Look, button, column, count, heading, note, panel, percent, row, share_bar, text, with_node};

/// How many games it plays, and so many more each time it is asked to go on.
const GAMES: u32 = 60;
/// From so many on, what it says about the lands is more than luck.
const TELLING: u32 = 20;
/// How many of the worst matchups, and of the cards that get stuck, are shown.
const ROWS: usize = 5;

/// The test of a deck that is running, or has been run.
#[derive(Resource, Default)]
pub(super) struct Trial(Option<Running>);

struct Running {
    /// The deck, as a list, and what it is played in.
    list: String,
    format: MatchFormat,
    seats: usize,
    shared: Arc<Shared>,
    /// Those who play them are to leave off, or have.
    over: Arc<AtomicBool>,
}

struct Shared {
    /// The games to be played in all, and those begun.
    of: AtomicU32,
    begun: AtomicU32,
    report: Mutex<Report>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
    }
}

impl Trial {
    /// Play so many games more with this deck: with a new report, if the last was about
    /// another. The error says why it can't be played.
    pub(super) fn run(&mut self, list: String, name: &str, fields: &MenuFields) -> Result<(), String> {
        let format = fields.format;
        if self.is_of(&list, format)
            && let Some(running) = &mut self.0
        {
            if !running.is_busy() {
                let shared = &running.shared;
                let played = shared.report.lock().map_or(0, |r| r.games());
                shared.begun.store(played, Ordering::Relaxed);
                shared.of.store(played + GAMES, Ordering::Relaxed);
                running.start(fields, name)?;
            }
            return Ok(());
        }
        let seats = if format.is_commander() { super::net::POD } else { 2 };
        let shared = Shared {
            of: AtomicU32::new(GAMES),
            begun: AtomicU32::new(0),
            report: Mutex::new(Report::new(seats)),
        };
        let mut running = Running { list, format, seats, shared: Arc::new(shared), over: default() };
        running.start(fields, name)?;
        self.0 = Some(running);
        Ok(())
    }

    /// Whether it is about this deck, played like this.
    pub(super) fn is_of(&self, list: &str, format: MatchFormat) -> bool {
        self.0.as_ref().is_some_and(|r| r.list == list && r.format == format)
    }

    /// The games that are being played don't count any more: one can take minutes.
    pub(super) fn stop(&self, bench: &Bench) {
        if let Some(running) = &self.0 {
            running.over.store(true, Ordering::Relaxed);
            self.tell(bench);
        }
    }

    /// The games played, and those there will be, while it is at it.
    pub(super) fn progress(&self) -> Option<(u32, u32)> {
        let running = self.0.as_ref().filter(|r| r.is_busy())?;
        let played = running.shared.report.lock().ok()?.games();
        Some((played, running.shared.of.load(Ordering::Relaxed)))
    }

    /// Have the version of the deck that it is about keep how it went (`crate::deck_versions`).
    fn tell(&self, bench: &Bench) {
        let (Some(running), Some(name)) = (&self.0, &bench.saved) else { return };
        let Ok(Won { won, of }) = running.shared.report.lock().map(|report| report.wins()) else { return };
        if of > 0 {
            deck_versions::tested(name, &running.list, Tested { won, of, seats: running.seats });
        }
    }

    #[cfg(test)]
    pub(super) fn report(&self) -> Option<Report> {
        self.0.as_ref()?.shared.report.lock().ok().map(|r| r.clone())
    }
}

/// How many games are played at once: the table needs a core for itself.
fn hands() -> u32 {
    std::thread::available_parallelism().map_or(1, |n| n.get() as u32).saturating_sub(1).clamp(1, 8)
}

impl Running {
    fn games(&self) -> u32 {
        self.shared.report.lock().map_or(0, |report| report.games())
    }

    fn is_busy(&self) -> bool {
        !self.over.load(Ordering::Relaxed)
    }

    fn start(&mut self, fields: &MenuFields, name: &str) -> Result<(), String> {
        let deck = import_deck(&self.list, self.format).map_err(|why| why.summary.trim_end_matches('.').to_string())?;
        let deck = crate::menu::ImportedDeck { name: name.into(), ..deck };
        let (fields, format, seats, shared) = (fields.clone(), self.format, self.seats, self.shared.clone());
        let over = Arc::new(AtomicBool::new(false));
        let (done, left_off) = (over.clone(), over.clone());
        let one = move |gauntlet: &Gauntlet| {
            let n = shared.begun.fetch_add(1, Ordering::Relaxed);
            if left_off.load(Ordering::Relaxed) || n >= shared.of.load(Ordering::Relaxed) {
                return false;
            }
            let (state, others) = gauntlet.game(n);
            let game = deck_test::play(state, 0, rand::random());
            if let Ok(mut report) = shared.report.lock()
                && !left_off.load(Ordering::Relaxed)
            {
                report.add(&others, &game);
            }
            true
        };
        spread(
            "deck-test",
            // It meets the same decks for as long as it is itself the same.
            move || Gauntlet::new(&fields, format, deck, seats),
            one,
            move || done.store(true, Ordering::Relaxed),
        )?;
        self.over = over;
        Ok(())
    }
}

/// Have games played in the background, on as many threads as the table can spare: `with`
/// makes what they all need, and `one` plays the next, until there is none. Then `done`.
pub(super) fn spread<T: Sync>(
    name: &'static str,
    with: impl FnOnce() -> T + Send + 'static,
    one: impl Fn(&T) -> bool + Send + Sync + 'static,
    done: impl FnOnce() + Send + 'static,
) -> Result<(), String> {
    let thread = move || std::thread::Builder::new().name(name.into()).stack_size(ENGINE_STACK_BYTES);
    let work = move || {
        let with = with();
        let play = || while one(&with) {};
        std::thread::scope(|scope| {
            for _ in 1..hands() {
                // With fewer it only takes longer.
                let _ = thread().spawn_scoped(scope, play);
            }
            play();
        });
        done();
    };
    thread().spawn(work).map(|_| ()).map_err(|why| format!("no thread for it ({why})"))
}

// ── On screen ────────────────────────────────────────────────────────────────

/// What the report says, filled again as there is more to say.
#[derive(Component)]
pub(super) struct Told(String);

pub(super) fn spawn(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    let mut test = panel(p, f, "Deck Test", |p| {
        let body = Node { min_height: Val::ZERO, overflow: Overflow::scroll_y(), ..column(8.0) };
        p.spawn((body, bevy::ui_widgets::ScrollArea, Told(String::new())));
    });
    test.insert(OPAQUE);
    with_node(test, |mut n| {
        n.width = Val::Px(580.0);
        n.max_width = Val::Percent(100.0);
        n.max_height = Val::Percent(100.0);
    });
}

pub(super) fn draw(
    mut commands: Commands,
    trial: Res<Trial>,
    bench: Res<Bench>,
    fields: Res<MenuFields>,
    fonts: Res<UiFonts>,
    mut told: Query<(Entity, &mut Told)>,
) {
    if bench.over != Some(Over::Trial) {
        return;
    }
    let Some(running) = &trial.0 else { return };
    let Ok((entity, mut told)) = told.single_mut() else { return };
    let Ok(report) = running.shared.report.lock().map(|r| r.clone()) else { return };
    let (busy, of) = (running.is_busy(), running.shared.of.load(Ordering::Relaxed));
    let same = trial.is_of(&bench.deck.list(), fields.format);
    let shows = format!("{} {busy} {of} {same}", report.games());
    if told.0 == shows {
        return;
    }
    told.0 = shows;
    commands.entity(entity).despawn_children().with_children(|p| tell(p, &fonts, &report, (busy, of), same));
}

/// "5 of 13 games, and won 1 of them".
fn games_and_won(these: Won, all: u32) -> String {
    let won = match these.won {
        _ if these.of == 0 => String::new(),
        0 => ", and won none of them".into(),
        n => format!(", and won {n} of them"),
    };
    format!("{} of {all} games{won}", these.of)
}

fn tell(p: &mut ChildSpawnerCommands, f: &UiFonts, report: &Report, (busy, of): (bool, u32), same: bool) {
    let (games, wins, even) = (report.games(), report.wins(), report.even());
    let line = |p: &mut ChildSpawnerCommands, line: String| {
        p.spawn(text(f, line, 14.0, theme::text_body()));
    };
    if games == 0 {
        line(p, if busy {
            "Bots are playing it against decks about as good. The report fills in as they do.".into()
        } else {
            "Stopped before a game was over.".into()
        });
    } else {
        p.spawn(row(14.0)).with_children(|r| {
            r.spawn((text(f, percent(wins.share()), 30.0, theme::ACCENT_GOLD), Node { flex_shrink: 0.0, ..default() }));
            r.spawn(column(5.0)).with_children(|c| {
                share_bar(c, wins.share(), even, 300.0);
                let nobody = match report.undecided() {
                    0 => String::new(),
                    n => format!(", and {n} had no winner"),
                };
                line(c, format!("won, {} of {} games{nobody}", wins.won, wins.of));
            });
        });
        let (low, high) = report.range();
        let table = if even < 0.5 { "at a table of four" } else { "between two" };
        p.spawn(note(f, format!(
            "Played on and on, it would win between {} and {}. An even share {table} is {}. It takes {:.0} turns on average.",
            percent(low), percent(high), percent(even), report.mean_turns(),
        )));
        head(p, f, "Worst against");
        let matchups = report.matchups();
        for (name, won) in matchups.iter().take(ROWS) {
            p.spawn(row(10.0)).with_children(|r| {
                let node = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::ZERO, overflow: Overflow::clip(), ..default() };
                r.spawn(node).with_child((text(f, *name, 14.0, theme::TEXT_PRIMARY), TextLayout::no_wrap()));
                share_bar(r, won.share(), even, 120.0);
                let node = Node { width: Val::Px(76.0), flex_shrink: 0.0, justify_content: JustifyContent::FlexEnd, ..default() };
                r.spawn(node).with_child(text(f, format!("{} of {}", won.won, won.of), 14.0, theme::text_body()));
            });
        }
        head(p, f, "Lands");
        let (short, flooded) = (report.short_of_lands(), report.too_many_lands());
        line(p, format!("Fewer than {ENOUGH_LANDS} on its turn {LANDS_BY}: {}.", games_and_won(short, wins.of)));
        line(p, format!("Drew little else: {}.", games_and_won(flooded, wins.of)));
        if let Some(advice) = lands_advice(short.of, flooded.of, wins.of) {
            p.spawn(text(f, advice, 14.0, theme::ACCENT_GOLD));
        }
        head(p, f, "Stuck in hand");
        let stuck = report.stuck();
        if stuck.is_empty() {
            line(p, "No card stays there for long often enough to say so.".into());
        } else {
            p.spawn(note(f, format!("Cards that were still there {STUCK_FOR} turns after they were drawn, of the times that they were.")));
            p.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(6.0), row_gap: Val::Px(6.0), ..default() }).with_children(|r| {
                for (name, times, drawn) in stuck.into_iter().take(ROWS + 1) {
                    let node = Node { padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)), border_radius: BorderRadius::all(RADIUS_BUTTON), ..default() };
                    r.spawn((crate::ui_button::Button, node, BackgroundColor(theme::PANEL_BG_RAISED), hover(name)))
                        .with_child(text(f, format!("{name}  {times} of {drawn}"), 13.0, theme::TEXT_PRIMARY));
                }
            });
        }
        p.spawn(note(f, "Bots play every deck. They don't see long plans, so a deck that lives by one does better in your hands."));
    }
    if !same {
        p.spawn(text(f, "The deck has changed since: this is about the one it was.", 14.0, theme::ACCENT_ORANGE));
    }
    p.spawn(Node { margin: UiRect::top(Val::Px(6.0)), flex_shrink: 0.0, ..row(8.0) }).with_children(|r| {
        if busy {
            r.spawn((text(f, format!("Game {} of {of}", (games + 1).min(of)), 14.0, theme::text_body()), Node { flex_grow: 1.0, ..default() }));
            button(r, f, "Stop", Look::Plain, Act::StopTest);
        } else {
            let more = if same { format!("{} More", count(GAMES as usize, "Game")) } else { "Test Again".into() };
            button(r, f, &more, Look::Plain, Act::Test);
        }
        button(r, f, "Close", Look::Primary, Act::CloseOver);
    });
}

fn head(p: &mut ChildSpawnerCommands, f: &UiFonts, what: &str) {
    p.spawn((heading(f, what, 16.0), Node { margin: UiRect::top(Val::Px(4.0)), ..default() }));
}

/// What to do about the lands, if there is something wrong with them: with a usual
/// number, one game in six is short of them.
fn lands_advice(short: u32, flooded: u32, games: u32) -> Option<&'static str> {
    if games < TELLING {
        return None;
    }
    if short * 10 >= games * 3 {
        return Some("That is often: another land or two would help, or cheaper cards.");
    }
    (flooded * 5 >= games).then_some("That is often: a land or two fewer might do.")
}

/// Say how far it is while its window is shut.
pub(super) fn follow(
    trial: Res<Trial>,
    time: Res<Time<Real>>,
    mut bench: ResMut<Bench>,
    mut last: Local<Duration>,
    mut told: Local<(u32, String)>,
) {
    // As often as anyone looks.
    if time.elapsed() < *last + Duration::from_millis(300) {
        return;
    }
    *last = time.elapsed();
    let now = trial.progress();
    if bench.testing != now {
        bench.testing = now;
    }
    // Again once the deck is saved: then there is a version of it.
    let about = (trial.0.as_ref().map_or(0, |r| r.games()), bench.clean.1.list());
    if now.is_none() && about.0 > 0 && *told != about {
        trial.tell(&bench);
        *told = about;
    }
}

/// Nobody is there for it any more.
pub(super) fn end(mut trial: ResMut<Trial>, bench: Res<Bench>) {
    trial.tell(&bench);
    trial.0 = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_when_the_lands_are_wrong() {
        assert_eq!(lands_advice(9, 0, 19), None, "too early");
        assert_eq!(lands_advice(10, 3, 60), None, "as usual");
        assert!(lands_advice(18, 0, 60).unwrap().contains("another land"));
        assert!(lands_advice(5, 12, 60).unwrap().contains("fewer"));
        assert_eq!(games_and_won(Won { won: 1, of: 13 }, 60), "13 of 60 games, and won 1 of them");
        assert_eq!(games_and_won(Won { won: 0, of: 0 }, 60), "0 of 60 games");
    }
}
