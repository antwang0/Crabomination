//! "Win this turn": boards that the computer sets up and checks
//! (`crabomination::server::endless`), as many as there are numbers.
//!
//! The first few hundred of each level come with the game and begin at once. Any other
//! is made when it is wanted, which can take a while ([`Shelf`]): the next one is begun
//! on while the one before it is being played. They are on the Puzzles page, a tile for
//! each number ([`page`]), and have its verdict ([`super::says`]); a solved one is
//! kept among the other solved puzzles, by its title.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use bevy::prelude::*;
use crabomination::board::Board;
#[cfg(target_arch = "wasm32")]
use crabomination::server::endless::Maker;
use crabomination::server::endless::{self, Level, Puzzle};

use super::{PuzzleRun, PuzzlesOpen, Solved};
use crate::menu::{AppState, MatchFormat, NetMode, PendingNetMode};
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::{Button, Interaction};
use crate::ui_kit::{self as ui, body, button, column, note, pick, text, text_field, Look, Pick, TextField};

/// One of them.
#[derive(Debug, PartialEq, Eq)]
pub struct Made {
    pub level: Level,
    pub number: u32,
    pub board: Board,
}

impl Made {
    pub(super) fn title(&self) -> String {
        Puzzle::title(self.level, self.number)
    }
}

/// How a puzzle is won, once it is known.
#[derive(Clone, Default)]
pub(super) struct Way(Option<Arc<OnceLock<Vec<String>>>>);

impl Way {
    /// Look for one on `board`.
    pub(super) fn find(&mut self, board: &Board) {
        let (way, board) = (Arc::new(OnceLock::new()), board.clone());
        self.0 = Some(way.clone());
        in_the_background(move || {
            let found = board.deal().ok().and_then(|g| endless::way_from(&g));
            _ = way.set(found.unwrap_or_default());
        });
    }

    pub(super) fn is_asked(&self) -> bool {
        self.0.is_some()
    }

    pub(super) fn steps(&self) -> Option<&[String]> {
        self.0.as_ref()?.get().map(Vec::as_slice)
    }
}

/// On a thread; a browser has none to spare, and stalls for it.
fn in_the_background(work: impl FnOnce() + Send + 'static) {
    #[cfg(not(target_arch = "wasm32"))]
    crate::menu::spawn_match_thread(work);
    #[cfg(target_arch = "wasm32")]
    work();
}

/// The ones that were made, and the one being made.
#[derive(Resource, Default)]
pub struct Shelf {
    ready: Vec<Arc<Made>>,
    job: Option<Job>,
    /// It begins as soon as it is there.
    wanted: Option<(Level, u32)>,
    /// What the page shows.
    shown: Option<Level>,
}

struct Job {
    level: Level,
    number: u32,
    #[cfg(not(target_arch = "wasm32"))]
    made: Arc<OnceLock<Option<Puzzle>>>,
    stop: Arc<AtomicBool>,
    /// A board a frame: there are no threads.
    #[cfg(target_arch = "wasm32")]
    maker: Maker,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Job {
    #[cfg(not(target_arch = "wasm32"))]
    fn begin(level: Level, number: u32) -> Job {
        let (made, stop) = (Arc::new(OnceLock::new()), Arc::new(AtomicBool::new(false)));
        let (to, until) = (made.clone(), stop.clone());
        // Half of the computer is left to the game.
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 4);
        in_the_background(move || _ = to.set(endless::make(level, number, threads, &until)));
        Job { level, number, made, stop }
    }

    #[cfg(target_arch = "wasm32")]
    fn begin(level: Level, number: u32) -> Job {
        Job { level, number, stop: Arc::default(), maker: Maker::new(level, number) }
    }

    /// What came of it, when something did.
    fn made(&mut self) -> Option<Puzzle> {
        #[cfg(not(target_arch = "wasm32"))]
        return self.made.get().cloned().flatten();
        #[cfg(target_arch = "wasm32")]
        self.maker.step()
    }
}

impl Shelf {
    /// It, if it is there; otherwise it is begun on.
    fn get(&mut self, level: Level, number: u32) -> Option<Arc<Made>> {
        if let Some(board) = endless::from_list(level, number) {
            return Some(Arc::new(Made { level, number, board }));
        }
        let it = self.ready.iter().find(|one| (one.level, one.number) == (level, number));
        if it.is_none() && self.job.as_ref().is_none_or(|job| (job.level, job.number) != (level, number)) {
            self.job = Some(Job::begin(level, number));
        }
        it.cloned()
    }

    /// Begin it as soon as it is there.
    pub(super) fn want(&mut self, level: Level, number: u32) {
        self.wanted = Some((level, number));
    }

    /// The title of the one that is waited for.
    pub(super) fn waits_for(&self) -> Option<String> {
        self.wanted.map(|(level, number)| Puzzle::title(level, number))
    }

    fn level(&self) -> Level {
        self.shown.unwrap_or(Level::Easy)
    }
}

/// The lowest number of `level` that isn't solved, after `from`.
pub(super) fn next(solved: &Solved, level: Level, from: u32) -> u32 {
    (from + 1..).find(|number| !solved.has_title(&Puzzle::title(level, *number))).unwrap_or(from + 1)
}

/// How many were solved, of one level or of all.
fn count(solved: &Solved, level: Option<Level>) -> usize {
    let levels = Level::ALL.into_iter().filter(|one| level.is_none_or(|level| level == *one));
    levels.map(|level| numbers(solved, level).count()).sum()
}

/// The numbers of the solved ones of `level`.
fn numbers(solved: &Solved, level: Level) -> impl Iterator<Item = u32> + '_ {
    let of = move |title: &String| title.strip_prefix(level.label())?.trim_start().parse().ok();
    solved.0.iter().filter_map(of)
}

/// Take up what was made, and begin the one that is wanted.
pub(crate) fn stock(
    mut shelf: ResMut<Shelf>,
    run: Res<PuzzleRun>,
    solved: Res<Solved>,
    state: Res<State<AppState>>,
    mut open: ResMut<PuzzlesOpen>,
    mut pending: ResMut<PendingNetMode>,
    mut next_state: ResMut<NextState<AppState>>,
    mut at_hand: Local<Option<(Level, u32)>>,
) {
    // Somewhere else by now: it isn't what they are waiting for.
    if shelf.wanted.is_some() && !open.0 && !run.is_judged() {
        shelf.wanted = None;
    }
    if shelf.job.is_some()
        && let Some(made) = shelf.bypass_change_detection().job.as_mut().and_then(Job::made)
    {
        shelf.job = None;
        shelf.ready.push(Arc::new(Made { level: made.level, number: made.number, board: made.board }));
    }
    if let Some((level, number)) = shelf.wanted
        && let Some(made) = shelf.bypass_change_detection().get(level, number)
    {
        shelf.wanted = None;
        open.0 = false;
        pending.0 = Some((NetMode::Endless(made), MatchFormat::default()));
        next_state.set(AppState::InGame);
        return;
    }
    // While one is being played the next is made, if it has to be.
    let playing = run.active.as_ref().and_then(|p| p.made()).filter(|_| *state.get() == AppState::InGame);
    let playing = playing.map(|made| (made.level, made.number));
    if playing != *at_hand {
        *at_hand = playing;
        if let Some((level, number)) = playing {
            shelf.bypass_change_detection().get(level, next(&solved, level, number));
        }
    }
}

// ── The page ─────────────────────────────────────────────────────────────────

#[derive(Component)]
pub(crate) struct LevelPick(Level);

/// Play this one.
#[derive(Component)]
pub(crate) struct NumberButton(Level, u32);

/// The number that is typed in, and the button beside it.
#[derive(Component)]
pub(crate) struct NumberField;

#[derive(Component)]
pub(crate) struct PlayNumber;

/// The line under the buttons: what is being made.
#[derive(Component)]
pub(crate) struct MakingLine;

/// The most that can be typed.
const DIGITS: usize = 6;

pub(super) fn page(parent: &mut ChildSpawnerCommands, f: &UiFonts, shelf: &Shelf, solved: &Solved) {
    let level = shelf.level();
    let fixed = |gap| Node { flex_shrink: 0.0, ..ui::row(gap) };
    parent.spawn(Node { flex_shrink: 0.0, ..column(4.0) }).with_children(|c| {
        c.spawn(body(f, "The computer sets these boards up, and checks that each can be won this turn."));
        c.spawn(note(f, "They have no cards in hand and no mana: all they can do is block, and they do it well."));
    });
    parent.spawn(fixed(8.0)).with_children(|r| {
        for one in Level::ALL {
            let about = format!("{} solved", count(solved, Some(one)));
            let mut pick = pick(r, f, one.label(), Some(&about), LevelPick(one));
            pick.insert(Pick(one == level));
            ui::with_node(pick, |mut node| (node.flex_grow, node.flex_basis) = (1.0, Val::Px(0.0)));
        }
    });
    parent.spawn(fixed(8.0)).with_children(|r| {
        let next = next(solved, level, 0);
        button(r, f, format!("Play {}", Puzzle::title(level, next)), Look::Primary, NumberButton(level, next));
        r.spawn(Node { flex_grow: 1.0, ..default() });
        let number = TextField { text: String::new(), hint: "Any number", max: DIGITS, accepts: |c| c.is_ascii_digit() };
        ui::with_node(text_field(r, f, number, NumberField), |mut node| {
            (node.flex_grow, node.flex_basis, node.width) = (0.0, Val::Auto, Val::Px(120.0));
        });
        button(r, f, "Play It", Look::Plain, PlayNumber);
    });
    parent.spawn((note(f, ""), MakingLine, Node { display: Display::None, flex_shrink: 0.0, ..default() }));
    let tiles = Node {
        flex_grow: 1.0,
        flex_basis: Val::Px(0.0),
        min_height: Val::ZERO,
        flex_wrap: FlexWrap::Wrap,
        align_content: AlignContent::FlexStart,
        column_gap: Val::Px(5.0),
        row_gap: Val::Px(5.0),
        overflow: Overflow::scroll_y(),
        ..default()
    };
    parent.spawn((tiles, bevy::ui_widgets::ScrollArea)).with_children(|grid| {
        let mut more: Vec<u32> = numbers(solved, level).filter(|n| *n > endless::listed(level)).collect();
        more.sort_unstable();
        for number in (1..=endless::listed(level)).chain(more) {
            tile(grid, f, level, number, solved.has_title(&Puzzle::title(level, number)));
        }
    });
}

fn tile(grid: &mut ChildSpawnerCommands, f: &UiFonts, level: Level, number: u32, solved: bool) {
    let node = Node {
        min_width: Val::Px(46.0),
        height: Val::Px(32.0),
        padding: UiRect::horizontal(Val::Px(6.0)),
        flex_shrink: 0.0,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
        ..default()
    };
    let bg = if solved { theme::button_selected_good_bg() } else { theme::BUTTON_NEUTRAL_BG };
    let label = if solved { format!("{number} ✓") } else { number.to_string() };
    grid.spawn((Button, node, BackgroundColor(bg), HoverTint::new(bg), NumberButton(level, number)))
        .with_child(text(f, label, 13.0, theme::TEXT_PRIMARY));
}

/// How many were solved, for the list of what there is.
pub(super) fn about(solved: &Solved) -> String {
    match count(solved, None) {
        0 => "New boards, no end".into(),
        many => format!("{many} solved"),
    }
}

pub(crate) fn handle(
    mut shelf: ResMut<Shelf>,
    levels: Query<(&Interaction, &LevelPick), Changed<Interaction>>,
    numbers: Query<(&Interaction, &NumberButton), Changed<Interaction>>,
    play: Query<&Interaction, (Changed<Interaction>, With<PlayNumber>)>,
    fields: Query<(Entity, &TextField), With<NumberField>>,
    mut entered: MessageReader<ui::FieldEntered>,
) {
    if let Some((_, level)) = levels.iter().find(|(i, _)| **i == Interaction::Pressed) {
        shelf.shown = Some(level.0);
    }
    if let Some((_, it)) = numbers.iter().find(|(i, _)| **i == Interaction::Pressed) {
        shelf.want(it.0, it.1);
    }
    let typed = entered.read().any(|e| fields.contains(e.0));
    if (typed || play.iter().any(|i| *i == Interaction::Pressed))
        && let Some(number) = fields.iter().next().and_then(|(_, field)| field.text.parse().ok()).filter(|n| *n > 0)
    {
        let level = shelf.level();
        shelf.want(level, number);
    }
}

/// Said while it isn't there yet.
pub(crate) fn say_making(shelf: Res<Shelf>, mut lines: Query<(&mut Text, &mut Node), With<MakingLine>>) {
    for (mut text, mut node) in &mut lines {
        let waits = shelf.waits_for();
        ui::show(&mut node, waits.is_some());
        if let Some(title) = waits {
            ui::set_text(&mut text, format!("Making {title}. That can take a minute…"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A listed one is there at once; another is made, and then it is there too.
    #[test]
    fn any_number_can_be_had() {
        let mut shelf = Shelf::default();
        let first = shelf.get(Level::Easy, 1).expect("it came with the game");
        assert_eq!((first.title().as_str(), first.board.title.as_str()), ("Easy 1", "Easy 1"));
        assert!(shelf.job.is_none());
        let far = 50_000;
        assert!(shelf.get(Level::Easy, far).is_none());
        let began = std::time::Instant::now();
        let made = loop {
            if let Some(made) = shelf.job.as_mut().unwrap().made() {
                break made;
            }
            assert!(began.elapsed().as_secs() < 120, "it takes too long");
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        shelf.ready.push(Arc::new(Made { level: made.level, number: made.number, board: made.board }));
        assert_eq!(shelf.get(Level::Easy, far).unwrap().title(), "Easy 50000");
        // Another is wanted instead: nobody goes on with this one.
        shelf.get(Level::Hard, far);
        let stop = shelf.job.as_ref().unwrap().stop.clone();
        shelf.get(Level::Easy, far + 1);
        assert!(stop.load(Ordering::Relaxed) && shelf.job.as_ref().unwrap().level == Level::Easy);
    }

    /// They are ticked by number, and the next is the lowest that isn't.
    #[test]
    fn solved_ones_are_counted_by_level() {
        let mut solved = Solved(Default::default());
        for title in ["Easy 1", "Easy 2", "Easy 4", "Hard 12", "hold-the-counterspell"] {
            solved.add(title);
        }
        assert_eq!(Level::ALL.map(|level| count(&solved, Some(level))), [3, 0, 1]);
        assert_eq!(count(&solved, None), 4);
        assert_eq!([next(&solved, Level::Easy, 0), next(&solved, Level::Easy, 3), next(&solved, Level::Hard, 11)], [3, 5, 13]);
        assert_eq!(about(&solved), "4 solved");
    }
}
