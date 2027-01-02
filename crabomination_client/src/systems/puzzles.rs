//! Puzzle mode: the blunder benchmark's positions (`server::blunder`) as
//! playable challenges. Each is a board where the bots once went wrong —
//! hold the counterspell, save the removal for the bigger threat, find the
//! lethal attack — with the checks that score the right play.
//!
//! Main menu → **Puzzles** lists them; picking one starts a local match
//! from its position with you in seat 0. When its window closes (the turn
//! horizon passes, or the game ends) the result banner says whether you
//! solved it, and what the checks wanted where you didn't, with a way to the
//! next one. The ones you solved are remembered ([`Solved`]) and ticked off in
//! the list, which has them by what they are about and by title ([`titles`]).
//!
//! The checks are judged here from the match's own events — what was cast,
//! at what, which creatures attacked and blocked, which abilities were
//! activated — and the final board, so a rejected submission never counts.
//!
//! Three other kinds have the same banner and verdict: a board that somebody set
//! up with a goal (`crate::boards`), a choice of the player's own game to be
//! made again (`crate::mistakes`, which judges it), and the boards that the
//! computer makes ([`endless`]).

pub mod endless;
mod titles;

use std::collections::BTreeSet;

use bevy::prelude::*;
use crabomination::board::{Board, Goal};
use crabomination::card::CardId;
use crabomination::net::GameEventWire;
use crabomination::server::blunder::{self, Area, Blunder, Check};

use crate::colors::Tone;
use crate::menu::{AppState, MatchFormat, NetMode, PendingNetMode};
use crate::net_plugin::{CurrentView, LatestServerEvents};
use crate::systems::modal_keys::StartHere;
use crate::systems::top_banners::{Rank, TopBanner};
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::{Button, Interaction};
use crate::ui_kit::{self as ui, body, button, column, note, pick, text, Look, Pick};

/// What the viewer did this puzzle, read off the events.
#[derive(Default, Debug, Clone)]
pub struct Facts {
    casts: Vec<CardId>,
    /// `(card, permanent it targeted)`.
    cast_targets: Vec<(CardId, CardId)>,
    attacks: Vec<CardId>,
    blocks: Vec<CardId>,
    activations: Vec<CardId>,
}

impl Facts {
    /// Fold one batch of events: only the viewer's casts, and attacks /
    /// blocks / activations of the viewer's permanents. `aimed_at` is what a
    /// spell on the stack targets: no event says so in the batch of its cast.
    pub fn fold(
        &mut self,
        events: &[GameEventWire],
        viewer: usize,
        mine: impl Fn(CardId) -> bool,
        aimed_at: impl Fn(CardId) -> Vec<CardId>,
    ) {
        for ev in events {
            match ev {
                GameEventWire::SpellCast { player, card_id, .. } if *player == viewer => {
                    self.casts.push(*card_id);
                    self.cast_targets.extend(aimed_at(*card_id).into_iter().map(|at| (*card_id, at)));
                }
                GameEventWire::AttackerDeclared(id) if mine(*id) => self.attacks.push(*id),
                GameEventWire::BlockerDeclared { blocker, .. } if mine(*blocker) => self.blocks.push(*blocker),
                GameEventWire::AbilityActivated { source, .. } if mine(*source) => self.activations.push(*source),
                GameEventWire::LoyaltyAbilityActivated { planeswalker, .. } if mine(*planeswalker) => {
                    self.activations.push(*planeswalker)
                }
                _ => {}
            }
        }
    }
}

/// The permanents the spell `id` on `cv`'s stack targets.
fn spell_targets(cv: &crabomination::net::ClientView, id: CardId) -> Vec<CardId> {
    use crabomination::net::{StackItemKind, StackItemView};
    let spell = cv.stack.iter().find_map(|item| match item {
        StackItemView::Known(k) if k.source == id && k.kind == StackItemKind::Spell => Some(k),
        _ => None,
    });
    let targets = spell.into_iter().flat_map(|k| k.target.iter().chain(&k.additional_targets));
    targets
        .filter_map(|t| match t {
            crabomination::game::Target::Permanent(id) => Some(*id),
            _ => None,
        })
        .collect()
}

/// Whether `check` holds for the viewer (seat 0) given what they did and
/// the final view — the client's reading of `blunder::Check`.
pub fn holds(check: Check, facts: &Facts, cv: &crabomination::net::ClientView) -> bool {
    let on_board = |id: CardId| cv.battlefield.iter().any(|p| p.id == id);
    let you = cv.your_seat;
    let lost = |seat: usize| {
        cv.game_over == Some(Some(1 - seat)) || cv.players.iter().find(|p| p.seat == seat).is_none_or(|p| p.eliminated)
    };
    match check {
        Check::Attacks(id) => facts.attacks.contains(&id),
        Check::NeverAttacks(id) => !facts.attacks.contains(&id),
        Check::Blocks(id) => facts.blocks.contains(&id),
        Check::NeverBlocks(id) => !facts.blocks.contains(&id),
        Check::Dies(id) => !on_board(id),
        Check::Survives(id) => on_board(id),
        Check::Activates(id) => facts.activations.contains(&id),
        Check::Casts(id) => facts.casts.contains(&id),
        Check::CastOn(id, at) => facts.cast_targets.contains(&(id, at)),
        Check::NeverCasts(id) => !facts.casts.contains(&id),
        Check::Wins => cv.game_over == Some(Some(you)) || lost(1 - you),
        Check::Alive => !lost(you),
    }
}

/// The puzzle being played.
#[derive(Resource, Default)]
pub struct PuzzleRun {
    pub active: Option<ActivePuzzle>,
}

/// Where the run was at an undo point ([`PuzzleRun::mark`]).
#[derive(Clone, Default)]
pub struct PuzzleMark(Option<(Facts, Option<Vec<String>>)>);

impl PuzzleRun {
    /// Whether the verdict is up: the match behind it doesn't matter any more.
    pub fn is_judged(&self) -> bool {
        self.active.as_ref().is_some_and(|p| p.result.is_some())
    }

    pub fn mark(&self) -> PuzzleMark {
        PuzzleMark(self.active.as_ref().map(|p| (p.facts.clone(), p.result.clone())))
    }

    /// Take back what was done since `mark`: the judge went on counting it.
    pub fn rewind_to(&mut self, mark: &PuzzleMark) {
        if let (Some(p), Some((facts, result))) = (&mut self.active, &mark.0) {
            p.facts = facts.clone();
            p.result = result.clone();
            #[cfg(not(target_arch = "wasm32"))]
            if let (Which::Mistake(trial), None) = (&mut p.which, result) {
                trial.again();
            }
        }
    }
}

/// Which puzzle it is.
enum Which {
    /// One of the list ([`puzzles`]): its [`Blunder::id`] and prompt.
    Listed(&'static str, &'static str),
    /// One that somebody set up: what there is to do on it.
    Board(String),
    /// One that the computer made, and how it is won once that was asked.
    Endless(std::sync::Arc<endless::Made>, endless::Way),
    /// A choice of the player's own, to be made again.
    #[cfg(not(target_arch = "wasm32"))]
    Mistake(crate::mistakes::Trial),
}

pub struct ActivePuzzle {
    which: Which,
    checks: Vec<(Check, String)>,
    start_turn: u32,
    horizon: u32,
    pub(super) facts: Facts,
    /// `None` while playing; the checks missed once judged (empty = solved).
    pub result: Option<Vec<String>>,
}

impl ActivePuzzle {
    /// A run of `item`, with its checks described off its start position.
    pub fn new(item: &blunder::Blunder) -> (Self, crabomination::game::GameState) {
        let pos = (item.build)();
        let checks = pos.checks.iter().map(|c| (*c, c.describe(&pos.state))).collect();
        let run = ActivePuzzle {
            which: Which::Listed(item.id, item.prompt),
            checks,
            start_turn: pos.state.turn_number,
            horizon: item.horizon,
            facts: Facts::default(),
            result: None,
        };
        (run, pos.state)
    }

    /// A run of `board`, which begins as `state`, if there is something to do on it.
    pub fn of_board(board: &Board, state: &crabomination::game::GameState) -> Option<Self> {
        let goal = board.goal.label();
        let check = if board.goal == Goal::Survive { Check::Alive } else { Check::Wins };
        Some(ActivePuzzle {
            horizon: board.horizon()?,
            which: Which::Board(if board.title.is_empty() { goal.into() } else { format!("{}: {}", board.title, lower(goal)) }),
            checks: vec![(check, lower(goal))],
            start_turn: state.turn_number,
            facts: Facts::default(),
            result: None,
        })
    }

    /// A run of one that the computer made, which begins as `state`.
    pub fn endless(made: std::sync::Arc<endless::Made>, state: &crabomination::game::GameState) -> Self {
        ActivePuzzle {
            checks: vec![(Check::Wins, lower(made.board.goal.label()))],
            start_turn: state.turn_number,
            horizon: made.board.horizon().unwrap_or(0),
            which: Which::Endless(made, endless::Way::default()),
            facts: Facts::default(),
            result: None,
        }
    }

    /// The one that the computer made, if this is one.
    fn made(&self) -> Option<&endless::Made> {
        if let Which::Endless(made, _) = &self.which { Some(made) } else { None }
    }

    /// `trial` judges it, unless the game is over before.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn of_mistake(trial: crate::mistakes::Trial) -> Self {
        ActivePuzzle {
            which: Which::Mistake(trial),
            checks: Vec::new(),
            start_turn: 0,
            horizon: u32::MAX,
            facts: Facts::default(),
            result: None,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn trial(&self) -> Option<&crate::mistakes::Trial> {
        if let Which::Mistake(trial) = &self.which { Some(trial) } else { None }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn trial_mut(&mut self) -> Option<&mut crate::mistakes::Trial> {
        if let Which::Mistake(trial) = &mut self.which { Some(trial) } else { None }
    }

    /// How far it is: the banner is drawn once for each. `waits`: another one is
    /// being made.
    fn phase(&self, waits: bool) -> u8 {
        let judged = if self.result.is_some() { JUDGED } else { 0 };
        if let Which::Endless(_, way) = &self.which {
            return judged + u8::from(way.is_asked()) + u8::from(way.steps().is_some()) + if waits { WAITS } else { 0 };
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(trial) = self.trial() {
            return judged + trial.phase();
        }
        judged
    }

    /// The checks that don't hold in the final view. Giving up misses them
    /// all: a surrender "solved" every puzzle whose answer is to hold back.
    fn missed(&self, cv: &crabomination::net::ClientView) -> Vec<String> {
        let gave_up =
            cv.players.iter().any(|p| p.seat == cv.your_seat && p.loss_reason.as_deref() == Some("conceded"));
        let missed = self.checks.iter().filter(|(c, _)| gave_up || !holds(*c, &self.facts, cv));
        missed.map(|(_, d)| d.clone()).collect()
    }
}

/// Fold events into the run, and judge it once its window closes.
pub fn track_puzzle(
    events: Res<LatestServerEvents>,
    view: Res<CurrentView>,
    mut run: ResMut<PuzzleRun>,
    mut solved: ResMut<Solved>,
) {
    if run.is_judged() {
        return;
    }
    let Some(p) = run.active.as_mut() else { return };
    let Some(cv) = &view.0 else { return };
    if !events.0.is_empty() {
        let mine = |id: CardId| cv.battlefield.iter().any(|c| c.id == id && c.controller == cv.your_seat);
        p.facts.fold(&events.0, cv.your_seat, mine, |id| spell_targets(cv, id));
    }
    // What ends the game is still to be judged.
    #[cfg(not(target_arch = "wasm32"))]
    if p.trial().is_some_and(|trial| trial.is_judging()) {
        return;
    }
    if cv.game_over.is_some() || cv.turn > p.start_turn.saturating_add(p.horizon) {
        let missed = p.missed(cv);
        match &p.which {
            Which::Listed(id, _) if missed.is_empty() => solved.add(id),
            Which::Endless(made, _) if missed.is_empty() => solved.add(&made.title()),
            _ => {}
        }
        p.result = Some(missed);
    }
}

// ── The ones solved ──────────────────────────────────────────────────────────

const SOLVED_STORAGE_KEY: &str = "puzzles_solved";

/// The puzzles the player has solved, by [`Blunder::id`]: their places change
/// as the benchmark grows. Those that the computer made are in it by title.
#[derive(Resource)]
pub struct Solved(BTreeSet<String>);

impl Default for Solved {
    fn default() -> Self {
        Solved(crate::storage::load_json(SOLVED_STORAGE_KEY).unwrap_or_default())
    }
}

impl Solved {
    fn has(&self, item: &Blunder) -> bool {
        self.has_title(item.id)
    }

    fn has_title(&self, title: &str) -> bool {
        self.0.contains(title)
    }

    fn add(&mut self, id: &str) {
        if self.0.insert(id.to_string())
            && let Ok(kept) = serde_json::to_string(&self.0)
        {
            crate::storage::save(SOLVED_STORAGE_KEY, &kept);
        }
    }

    /// How many of `items` there are.
    fn among<'a>(&self, items: impl IntoIterator<Item = &'a Blunder>) -> usize {
        items.into_iter().filter(|item| self.has(item)).count()
    }

    /// Where in `items` the next one to solve is, after the one at `from` or
    /// from the start; round again to the ones passed over. None when there
    /// is no other.
    fn next(&self, items: &[Blunder], from: Option<usize>) -> Option<usize> {
        let first = from.map_or(0, |i| i + 1);
        (first..items.len()).chain(0..first).find(|&i| Some(i) != from && !self.has(&items[i]))
    }
}

/// What the puzzles are about, as the list has them.
const KINDS: [(&str, &[Area]); 7] = [
    ("Attacking", &[Area::Attack, Area::HoldBack]),
    ("Blocking", &[Area::Block]),
    ("Removal", &[Area::Removal]),
    ("Timing", &[Area::Instant]),
    ("Going for the win", &[Area::Lethal]),
    ("Lands and mana", &[Area::Mana, Area::Colours, Area::Fixing]),
    ("Targets and libraries", &[Area::Polarity, Area::Library, Area::Surveil]),
];

/// The puzzles in the list's order, which is how they are numbered.
pub fn puzzles() -> Vec<Blunder> {
    let mut items = blunder::items();
    items.sort_by_key(kind);
    items
}

/// Which of the [`KINDS`] a puzzle is.
fn kind(item: &Blunder) -> usize {
    KINDS.iter().position(|(_, areas)| areas.contains(&item.area)).unwrap_or(KINDS.len() - 1)
}

/// A benchmark prompt as a puzzle's question and its answer: the items are
/// written "situation — answer" for the benchmark's report, and a puzzle
/// that printed the answer would be no puzzle.
pub fn split_prompt(prompt: &str) -> (&str, Option<&str>) {
    // Which of the bots' own games it is from says nothing to a player.
    let prompt = match prompt.strip_prefix("real SOS board ") {
        Some(rest) => rest.split_once(", ").map_or(rest, |(_, rest)| rest),
        None => prompt,
    };
    match prompt.split_once(" — ") {
        Some((q, a)) => (q, Some(a)),
        None => (prompt, None),
    }
}

/// A label in the middle of a sentence.
fn lower(label: &str) -> String {
    let mut letters = label.chars();
    letters.next().map(|first| first.to_lowercase().chain(letters).collect()).unwrap_or_default()
}

/// Words as a sentence begins.
fn upper(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// `prompt`'s question.
fn question(prompt: &str) -> String {
    upper(split_prompt(prompt).0)
}

/// [`ActivePuzzle::phase`] from which the verdict is up.
const JUDGED: u8 = 4;
/// Added to it while the next one is being made.
const WAITS: u8 = 16;

/// The question, or [`PuzzleVerdict`]: as it is in this phase.
#[derive(Component)]
pub struct PuzzleBanner(u8);

/// The verdict, with where to go from it. It has the keys, as a menu beside a
/// card has (`modal_keys::MenuRoots`): the board is there to look at, and a
/// Space meant for the last pass doesn't go on to the next puzzle.
#[derive(Component)]
pub struct PuzzleVerdict;

#[derive(Component, Clone, PartialEq, Eq, Debug)]
pub enum VerdictButton {
    /// The next one to solve: its place in [`puzzles`].
    Next(usize),
    Again,
    List,
    /// To the page where it was set up.
    Board,
    /// The computer's next one.
    Endless(crabomination::server::endless::Level, u32),
    /// How this one of the computer's is won.
    Way,
    /// The player's next mistake: its file.
    #[cfg(not(target_arch = "wasm32"))]
    NextMistake(String),
    #[cfg(not(target_arch = "wasm32"))]
    Answer,
    #[cfg(not(target_arch = "wasm32"))]
    Mistakes,
}

/// What the banner says.
struct Says {
    line: String,
    color: Color,
    under: String,
    /// What to do, one after another.
    steps: Vec<String>,
    /// Where to go from there. The first is what most want.
    ways: Vec<(VerdictButton, &'static str)>,
}

/// What it says about `p`, with those of the list in `solved`. `waits`: the one that
/// is being made.
fn says(p: &ActivePuzzle, solved: &Solved, waits: Option<String>) -> Says {
    let gold = theme::ACCENT_GOLD;
    match (&p.which, &p.result) {
        (Which::Listed(id, prompt), None) => Says {
            line: format!("{}. Find the right play.", titles::title(id)),
            color: gold,
            under: format!("{}.", question(prompt)),
            steps: vec![],
            ways: vec![],
        },
        (Which::Listed(id, prompt), Some(missed)) => {
            let items = puzzles();
            let right = missed.is_empty();
            let next = solved.next(&items, items.iter().position(|item| item.id == *id));
            let mut ways = vec![(VerdictButton::Again, "Try Again")];
            if let Some(next) = next {
                // One missed is there to be tried again first.
                ways.insert(usize::from(!right), (VerdictButton::Next(next), "Next Puzzle"));
            }
            ways.push((VerdictButton::List, "All Puzzles"));
            Says {
                line: match (right, split_prompt(prompt).1) {
                    (true, Some(answer)) => format!("Solved: {answer}."),
                    (true, None) => "Solved.".to_string(),
                    _ => format!("Not quite: the right play was to {}.", missed.join(", ")),
                },
                color: if right { theme::text_good() } else { theme::text_danger() },
                under: match (right, next) {
                    (true, None) => format!("That was the last one. You have solved all {}.", items.len()),
                    _ => format!("{} of {} solved", solved.among(&items), items.len()),
                },
                steps: vec![],
                ways,
            }
        }
        (Which::Endless(made, _), None) => Says {
            line: format!("{}: win this turn.", made.title()),
            color: gold,
            under: "All they can do is block.".into(),
            steps: vec![],
            ways: vec![(VerdictButton::Way, "Show a Way")],
        },
        (Which::Endless(made, way), Some(missed)) => {
            let (right, title) = (missed.is_empty() && !way.is_asked(), made.title());
            let next = endless::next(solved, made.level, made.number);
            let steps = way.steps().unwrap_or_default();
            let mut ways = vec![(VerdictButton::Again, "Try Again"), (VerdictButton::List, "All Puzzles")];
            if !way.is_asked() {
                ways.insert(1, (VerdictButton::Way, "Show a Way"));
            }
            ways.insert(usize::from(!right && !way.is_asked()), (VerdictButton::Endless(made.level, next), "Next Puzzle"));
            let line = match (way.is_asked(), way.steps()) {
                (true, None) => format!("{title}: looking for a way…"),
                (true, Some([])) => format!("{title}: no way was found."),
                (true, Some(_)) => format!("{title}: a way to win."),
                _ if right => format!("{title} solved."),
                _ => "Not quite: there is a way to win this turn.".into(),
            };
            Says {
                line,
                color: if way.is_asked() { gold } else if right { theme::text_good() } else { theme::text_danger() },
                under: match waits {
                    Some(title) => format!("Making {title}. That can take a minute…"),
                    None if steps.iter().any(|step| step.starts_with("they")) => "There is one against any other block, too.".into(),
                    None => String::new(),
                },
                steps: steps.to_vec(),
                ways,
            }
        }
        (Which::Board(asks), None) => {
            Says { line: format!("{asks}."), color: gold, under: String::new(), steps: vec![], ways: vec![] }
        }
        (Which::Board(asks), Some(missed)) => {
            let right = missed.is_empty();
            let mut ways = vec![(VerdictButton::Again, "Try Again"), (VerdictButton::Board, "Back to the Board")];
            if right {
                ways.reverse();
            }
            let line = if right { "Solved.".into() } else { format!("Not quite: the goal was to {}.", missed.join(", ")) };
            let color = if right { theme::text_good() } else { theme::text_danger() };
            Says { line, color, under: asks.clone(), steps: vec![], ways }
        }
        #[cfg(not(target_arch = "wasm32"))]
        (Which::Mistake(trial), None) => {
            let ways = if trial.is_judging() { vec![] } else { vec![(VerdictButton::Answer, "Show the Answer")] };
            Says { line: format!("{}.", trial.title()), color: gold, under: trial.asks(), steps: vec![], ways }
        }
        #[cfg(not(target_arch = "wasm32"))]
        (Which::Mistake(trial), Some(_)) => {
            let (right, line, under) = trial.verdict();
            let mut ways = vec![(VerdictButton::Again, "Try Again")];
            if !right && !trial.told {
                ways.push((VerdictButton::Answer, "Show the Answer"));
            }
            if let Some(next) = &trial.next {
                ways.insert(if right { 0 } else { ways.len() }, (VerdictButton::NextMistake(next.clone()), "Next Mistake"));
            }
            ways.push((VerdictButton::Mistakes, "Your Mistakes"));
            let color = match right {
                true => theme::text_good(),
                false if trial.told => gold,
                false => theme::text_danger(),
            };
            Says { line, color, under, steps: vec![], ways }
        }
    }
}

/// Where a question at the top is, UI px.
const AT_TOP: f32 = 10.0;

/// The banner: the puzzle's question while it runs, the verdict after.
pub fn sync_puzzle_banner(
    mut commands: Commands,
    run: Res<PuzzleRun>,
    solved: Res<Solved>,
    shelf: Res<endless::Shelf>,
    ui_fonts: Res<UiFonts>,
    banner: Query<(Entity, &PuzzleBanner)>,
) {
    let judged = run.is_judged();
    let Some(p) = run.active.as_ref() else {
        for (e, _) in &banner {
            commands.entity(e).despawn();
        }
        return;
    };
    let waits = shelf.waits_for();
    let phase = p.phase(waits.is_some());
    if banner.iter().any(|(_, drawn)| drawn.0 == phase) {
        return;
    }
    for (e, _) in &banner {
        commands.entity(e).despawn();
    }
    let f = &*ui_fonts;
    let node = Node { position_type: PositionType::Absolute, left: Val::Px(0.0), width: Val::Percent(100.0), justify_content: JustifyContent::Center, ..default() };
    // A board set up is for two, with room over theirs: lower, it lay on our lands.
    let on_top = !judged && matches!(p.which, Which::Endless(..) | Which::Board(_));
    let place = (
        if on_top { Node { top: Val::Px(AT_TOP), ..node } } else { Node { bottom: Val::Px(200.0), ..node } },
        PuzzleBanner(phase),
        crate::systems::game_ui::InGameRoot,
        Pickable::IGNORE,
        GlobalZIndex(theme::layer::BANNER),
    );
    let mut banner = commands.spawn(place);
    if judged {
        banner.insert(PuzzleVerdict);
    }
    if on_top {
        banner.insert(TopBanner { rank: Rank::Prompt, rest: AT_TOP });
    }
    banner.with_children(|row| {
        let panel = (
            Node {
                padding: UiRect::axes(Val::Px(16.0), Val::Px(if judged { 14.0 } else { 8.0 })),
                max_width: Val::Px(760.0),
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(theme::RADIUS_PANEL),
                ..column(10.0)
            },
            BackgroundColor(if judged { theme::panel_bg() } else { theme::hud_bg() }),
        );
        row.spawn(panel).with_children(|b| {
            let says = says(p, &solved, waits);
            let centered = TextLayout::justify(Justify::Center);
            b.spawn((text(f, says.line, if judged { 17.0 } else { 15.0 }, says.color), centered));
            if !says.under.is_empty() {
                b.spawn((text(f, says.under, 13.0, theme::text_body()), centered));
            }
            if !says.steps.is_empty() {
                b.spawn(column(4.0)).with_children(|c| {
                    for (i, step) in says.steps.iter().enumerate() {
                        c.spawn(text(f, format!("{}. {}", i + 1, upper(step)), 14.0, theme::TEXT_PRIMARY));
                    }
                });
            }
            if says.ways.is_empty() {
                return;
            }
            b.spawn(ui::row(8.0)).with_children(|r| {
                for (i, (way, label)) in says.ways.into_iter().enumerate() {
                    let first = judged && i == 0;
                    button(r, f, label, if first { Look::Primary } else { Look::Plain }, way).insert_if(StartHere, || first);
                }
            });
        });
    });
}

/// From the verdict to a puzzle, or back to the list of them.
pub fn press_verdict(
    buttons: Query<(&Interaction, &VerdictButton), Changed<Interaction>>,
    start: Option<Res<crate::menu::MatchStart>>,
    mut commands: Commands,
    mut open: ResMut<PuzzlesOpen>,
    mut pending: ResMut<PendingNetMode>,
    mut next_state: ResMut<NextState<AppState>>,
    mut run: ResMut<PuzzleRun>,
    mut shelf: ResMut<endless::Shelf>,
) {
    let Some((_, pressed)) = buttons.iter().find(|(i, _)| **i == Interaction::Pressed) else { return };
    match pressed {
        VerdictButton::Next(index) => {
            pending.0 = Some((NetMode::Puzzle { index: *index }, MatchFormat::default()));
            next_state.set(AppState::InGame);
        }
        VerdictButton::Again => {
            if let Some(start) = start {
                start.again(&mut commands, &mut pending, &mut next_state);
            }
        }
        VerdictButton::List => {
            open.0 = true;
            pending.0 = None;
            next_state.set(AppState::Menu);
        }
        VerdictButton::Endless(level, number) => shelf.want(*level, *number),
        VerdictButton::Way => {
            if let Some(p) = &mut run.active
                && let Which::Endless(made, way) = &mut p.which
            {
                way.find(&made.board);
                // That was giving up, unless it was solved before.
                p.result.get_or_insert_default();
            }
        }
        VerdictButton::Board => {
            pending.0 = None;
            next_state.set(AppState::Board);
        }
        #[cfg(not(target_arch = "wasm32"))]
        VerdictButton::NextMistake(file) => {
            pending.0 = Some((NetMode::Mistake(file.clone()), MatchFormat::default()));
            next_state.set(AppState::InGame);
        }
        #[cfg(not(target_arch = "wasm32"))]
        VerdictButton::Answer => {
            if let Some(p) = &mut run.active
                && let Some(trial) = p.trial_mut()
            {
                trial.told = true;
                p.result = Some(Vec::new());
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        VerdictButton::Mistakes => {
            pending.0 = None;
            next_state.set(AppState::Mistakes);
        }
    }
}

// ── The menu's list ──────────────────────────────────────────────────────────

#[derive(Resource, Default)]
pub struct PuzzlesOpen(pub bool);

/// Which of the [`KINDS`] the list shows, or [`MADE`]; none picked yet, the one the
/// next puzzle to solve is of.
#[derive(Resource, Default)]
pub struct ShownKind(Option<usize>);

/// Beside the [`KINDS`]: those that the computer makes ([`endless`]).
const MADE: usize = KINDS.len();

#[derive(Component)]
pub struct OpenPuzzlesButton;

#[derive(Component)]
pub struct PuzzlesPanelRoot;

/// A button that starts the puzzle at this place in [`puzzles`].
#[derive(Component)]
pub struct PuzzleRow(pub usize);

/// A button for one of the [`KINDS`], or for [`MADE`].
#[derive(Component)]
pub struct KindRow(usize);

#[derive(Component)]
pub struct PuzzlesCloseButton;

/// The puzzle a row click picked, for the menu to start.
#[derive(Resource, Default)]
pub struct PickedPuzzle(pub Option<usize>);

#[allow(clippy::too_many_arguments)]
pub fn handle_puzzles_panel(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut open: ResMut<PuzzlesOpen>,
    mut shown: ResMut<ShownKind>,
    mut picked: ResMut<PickedPuzzle>,
    buttons: Query<&Interaction, (Changed<Interaction>, With<OpenPuzzlesButton>)>,
    closes: Query<&Interaction, (Changed<Interaction>, With<PuzzlesCloseButton>)>,
    kinds: Query<(&Interaction, &KindRow), Changed<Interaction>>,
    rows: Query<(&Interaction, &PuzzleRow), Changed<Interaction>>,
    focus: Res<ui::FieldFocus>,
) {
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        open.0 = !open.0;
        shown.0 = None;
    }
    if open.0 && (keyboard.just_pressed(KeyCode::Escape) && !focus.has_keys() || closes.iter().any(|i| *i == Interaction::Pressed)) {
        open.0 = false;
    }
    if let Some((_, kind)) = kinds.iter().find(|(i, _)| **i == Interaction::Pressed) {
        shown.0 = Some(kind.0);
    }
    if let Some((_, row)) = rows.iter().find(|(i, _)| **i == Interaction::Pressed) {
        picked.0 = Some(row.0);
        open.0 = false;
    }
}

/// It isn't over the page that one of its buttons leads to.
pub fn close_puzzles_panel(mut open: ResMut<PuzzlesOpen>) {
    open.0 = false;
}

pub fn sync_puzzles_panel(
    mut commands: Commands,
    open: Res<PuzzlesOpen>,
    shown: Res<ShownKind>,
    solved: Res<Solved>,
    shelf: Res<endless::Shelf>,
    ui_fonts: Res<UiFonts>,
    existing: Query<Entity, With<PuzzlesPanelRoot>>,
) {
    // The list is there still, to come back to from a puzzle.
    let missing = open.0 && existing.is_empty();
    if !open.is_changed() && !shown.is_changed() && !shelf.is_changed() && !missing {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    if !open.0 {
        return;
    }
    let f = &*ui_fonts;
    let items = puzzles();
    let next = solved.next(&items, None);
    let shown = shown.0.or(next.map(|i| kind(&items[i]))).unwrap_or(0);
    let of = |k: usize| items.iter().filter(move |item| kind(item) == k);
    let count = solved.among(&items);

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(theme::OVERLAY_BG_HEAVY),
            PuzzlesPanelRoot,
            DespawnOnExit(AppState::Menu),
            GlobalZIndex(theme::layer::TOP_PROMPT),
        ))
        .with_children(|root| {
            let panel = Node {
                padding: UiRect::all(Val::Px(20.0)),
                width: Val::Px(940.0),
                height: Val::Percent(86.0),
                border_radius: BorderRadius::all(theme::RADIUS_PANEL),
                ..column(12.0)
            };
            root.spawn((panel, BackgroundColor(theme::panel_bg()))).with_children(|outer| {
                let top = Node { justify_content: JustifyContent::SpaceBetween, flex_shrink: 0.0, ..ui::row(16.0) };
                outer.spawn(top).with_children(|r| {
                    r.spawn(Node { flex_shrink: 1.0, ..column(4.0) }).with_children(|c| {
                        c.spawn(ui::heading(f, "Puzzles", 20.0));
                        let about = match shown {
                            MADE => "Win at once: as many boards as you like.",
                            _ => "Boards where the bots once went wrong. Find the right play for this turn.",
                        };
                        c.spawn(note(f, about));
                    });
                    r.spawn(Node { flex_shrink: 0.0, ..ui::row(8.0) }).with_children(|r| {
                        #[cfg(not(target_arch = "wasm32"))]
                        button(r, f, "Your Mistakes", Look::Plain, crate::mistakes::MistakesButton);
                        button(r, f, "Set Up a Board", Look::Plain, crate::boards::BoardButton);
                        if let Some(next) = next.filter(|_| shown != MADE) {
                            let label = if count == 0 { "Start" } else { "Next Puzzle" };
                            button(r, f, label, Look::Primary, PuzzleRow(next));
                        }
                    });
                });
                // The computer's have no last one.
                let solved_line = Node { flex_shrink: 0.0, display: if shown == MADE { Display::None } else { Display::Flex }, ..column(6.0) };
                outer.spawn(solved_line).with_children(|c| {
                    let says = match next {
                        None => format!("You have solved all {}.", items.len()),
                        Some(_) => format!("{count} of {} solved", items.len()),
                    };
                    c.spawn(body(f, says));
                    bar(c, count as f32 / items.len() as f32);
                });
                let lists = Node {
                    column_gap: Val::Px(16.0),
                    flex_grow: 1.0,
                    flex_basis: Val::Px(0.0),
                    min_height: Val::ZERO,
                    ..default()
                };
                outer.spawn(lists).with_children(|lists| {
                    lists.spawn(Node { width: Val::Px(210.0), flex_shrink: 0.0, ..column(6.0) }).with_children(|c| {
                        pick(c, f, "Win this turn", Some(&endless::about(&solved)), KindRow(MADE)).insert(Pick(shown == MADE));
                        for (k, (name, _)) in KINDS.iter().enumerate() {
                            let (done, all) = (solved.among(of(k)), of(k).count());
                            let about = if done == all { format!("All {all} ✓") } else { format!("{done} of {all}") };
                            pick(c, f, name, Some(&about), KindRow(k)).insert(Pick(k == shown));
                        }
                    });
                    if shown == MADE {
                        let page = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::ZERO, ..column(10.0) };
                        lists.spawn(page).with_children(|page| endless::page(page, f, &shelf, &solved));
                        return;
                    }
                    let list = Node {
                        flex_grow: 1.0,
                        flex_basis: Val::Px(0.0),
                        overflow: Overflow::scroll_y(),
                        ..column(4.0)
                    };
                    lists.spawn((list, bevy::ui_widgets::ScrollArea)).with_children(|list| {
                        for (i, item) in items.iter().enumerate().filter(|(_, item)| kind(item) == shown) {
                            puzzle_row(list, f, i, item, solved.has(item));
                        }
                    });
                });
                outer.spawn(Node { justify_content: JustifyContent::Center, flex_shrink: 0.0, ..default() }).with_children(|r| {
                    button(r, f, "Close (Esc)", Look::Plain, PuzzlesCloseButton);
                });
            });
        });
}

/// How much of the whole is done.
fn bar(parent: &mut ChildSpawnerCommands, done: f32) {
    let node = |width| Node { width, height: Val::Px(6.0), border_radius: BorderRadius::all(Val::Px(3.0)), ..default() };
    parent.spawn((node(Val::Percent(100.0)), BackgroundColor(theme::FIELD_BG))).with_children(|b| {
        b.spawn((node(Val::Percent(100.0 * done)), BackgroundColor(theme::ACCENT_GOLD)));
    });
}

fn puzzle_row(list: &mut ChildSpawnerCommands, f: &UiFonts, i: usize, item: &Blunder, solved: bool) {
    let row = Node {
        padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
        flex_shrink: 0.0,
        ..ui::row(10.0)
    };
    list.spawn((Button, row, BackgroundColor(theme::BUTTON_NEUTRAL_BG), HoverTint::new(theme::BUTTON_NEUTRAL_BG), PuzzleRow(i)))
        .with_children(|b| {
            let mark = Node {
                width: Val::Px(20.0),
                height: Val::Px(20.0),
                flex_shrink: 0.0,
                border: UiRect::all(Val::Px(1.5)),
                border_radius: BorderRadius::all(Val::Px(10.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            };
            let (fill, edge) = if solved {
                (Tone::AccentGood.color(), Tone::AccentGood.color())
            } else {
                (Color::NONE, theme::text_muted())
            };
            b.spawn((mark, BackgroundColor(fill), BorderColor::all(edge), Pickable::IGNORE)).with_children(|m| {
                if solved {
                    m.spawn(text(f, "✓", 13.0, theme::TEXT_PRIMARY));
                }
            });
            let number = Node { width: Val::Px(28.0), flex_shrink: 0.0, ..default() };
            b.spawn((text(f, format!("{}", i + 1), 13.0, theme::text_secondary()), number));
            let color = if solved { theme::text_secondary() } else { theme::TEXT_PRIMARY };
            b.spawn((Node { flex_shrink: 1.0, ..column(1.0) }, Pickable::IGNORE)).with_children(|c| {
                c.spawn(text(f, titles::title(item.id), 14.0, color));
                c.spawn(note(f, question(item.prompt)));
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every benchmark item builds, names its checks, and starts on a turn
    /// the run can count from.
    #[test]
    fn every_puzzle_builds() {
        let items = blunder::items();
        assert!(!items.is_empty());
        for item in &items {
            let (run, state) = ActivePuzzle::new(item);
            assert_eq!(state.players.len(), 2, "{}", item.id);
            assert!(!run.checks.is_empty(), "{} has no checks", item.id);
            assert!(run.checks.iter().all(|(_, d)| !d.contains('?')), "{}: {:?}", item.id, run.checks);
        }
    }

    /// Not attacking is the answer to some; surrendering isn't.
    #[test]
    fn giving_up_solves_nothing() {
        let items = blunder::items();
        let holding_back = items.iter().map(ActivePuzzle::new).find(|(run, _)| {
            run.checks.iter().all(|(c, _)| matches!(c, Check::NeverAttacks(_)))
        });
        let (run, mut state) = holding_back.expect("a puzzle that is solved by not attacking");
        let seen = |state: &crabomination::game::GameState| crabomination::server::view::project(state, 0);
        assert!(run.missed(&seen(&state)).is_empty());
        state.concede(0);
        assert_eq!(run.missed(&seen(&state)).len(), run.checks.len());
    }

    #[test]
    fn a_question_hides_its_answer() {
        assert_eq!(split_prompt("4/4 vs untapped Typhoid Rats — don't attack"), ("4/4 vs untapped Typhoid Rats", Some("don't attack")));
        assert_eq!(split_prompt("two lands, a land and a three-drop in hand"), ("two lands, a land and a three-drop in hand", None));
        assert_eq!(question("at 4, a 5/5 attacks — Fog it"), "At 4, a 5/5 attacks");
        assert_eq!(question("two 2/2s"), "Two 2/2s");
        for item in blunder::items() {
            assert!(!question(item.prompt).contains("real SOS board"), "{}", item.prompt);
        }
    }

    /// Solved ones are kept from one run of the program to the next, and
    /// passed over by Next Puzzle, which goes round to any skipped before.
    #[test]
    fn solved_puzzles_are_remembered() {
        let items = puzzles();
        let mut solved = Solved::default();
        assert_eq!((solved.among(&items), solved.next(&items, None)), (0, Some(0)));
        solved.add(items[0].id);
        solved.add(items[2].id);
        assert_eq!(solved.next(&items, Some(0)), Some(1));
        assert_eq!(solved.next(&items, Some(1)), Some(3), "the third is solved");
        assert_eq!(solved.next(&items, Some(items.len() - 1)), Some(1), "round to the one skipped");

        let mut solved = Solved::default();
        assert_eq!(solved.among(&items), 2, "after a restart");
        for item in &items[..items.len() - 1] {
            solved.add(item.id);
        }
        assert_eq!(solved.next(&items, None), Some(items.len() - 1));
        assert_eq!(solved.next(&items, Some(items.len() - 1)), None, "it is the only one left");
        solved.add(items[items.len() - 1].id);
        assert_eq!((solved.among(&items), solved.next(&items, None)), (items.len(), None));
    }

    /// Each is of one of the kinds, and every kind has some.
    #[test]
    fn every_puzzle_is_listed_under_what_it_is_about() {
        let items = puzzles();
        assert_eq!(items.len(), blunder::items().len());
        for item in &items {
            assert_eq!(KINDS.iter().filter(|(_, areas)| areas.contains(&item.area)).count(), 1, "{}", item.id);
        }
        for (k, (name, _)) in KINDS.iter().enumerate() {
            assert!(items.iter().any(|item| kind(item) == k), "{name}");
        }
    }

    /// Solving one is written down, says so, and offers another; missing one
    /// offers it again. Neither moves on by itself.
    #[test]
    fn the_verdict_offers_the_next_one() {
        let items = puzzles();
        let holding_back = |item: &Blunder| {
            ActivePuzzle::new(item).0.checks.iter().all(|(c, _)| matches!(c, Check::NeverAttacks(_)))
        };
        let at = items.iter().position(holding_back).expect("a puzzle that is solved by not attacking");
        for gave_up in [true, false] {
            let mut app = App::new();
            // On this thread, whose storage is the test's.
            app.edit_schedule(Update, |s| {
                s.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new());
            });
            app.insert_resource(UiFonts::default())
                .init_resource::<LatestServerEvents>()
                .init_resource::<Solved>()
                .init_resource::<endless::Shelf>()
                .add_systems(Update, (track_puzzle, sync_puzzle_banner).chain());
            let (run, mut state) = ActivePuzzle::new(&items[at]);
            let turns = run.horizon + 1;
            let see = |app: &mut App, state: &crabomination::game::GameState| {
                app.insert_resource(CurrentView(Some(crabomination::server::view::project(state, 0))));
                app.update();
            };
            app.insert_resource(PuzzleRun { active: Some(run) });
            see(&mut app, &state);
            assert_eq!(app.world_mut().query::<&PuzzleVerdict>().iter(app.world()).count(), 0);
            if gave_up {
                state.concede(0);
            }
            state.turn_number += turns;
            see(&mut app, &state);
            app.update();
            assert_eq!(app.world_mut().query::<&PuzzleBanner>().iter(app.world()).count(), 1);
            let mut buttons = app.world_mut().query::<(&VerdictButton, Has<StartHere>)>();
            let buttons: Vec<_> = buttons.iter(app.world()).map(|(b, first)| (b.clone(), first)).collect();
            let next = VerdictButton::Next(at + 1);
            let expected = if gave_up {
                [(VerdictButton::Again, true), (next, false), (VerdictButton::List, false)]
            } else {
                [(next, true), (VerdictButton::Again, false), (VerdictButton::List, false)]
            };
            assert_eq!(buttons, expected);
            assert_eq!(Solved::default().has(&items[at]), !gave_up);
        }
    }

    /// One of the computer's: solved, it offers the next; asked for, it tells how it is
    /// won, and then it doesn't count.
    #[test]
    fn a_board_of_the_computers_is_judged() {
        use crabomination::server::endless::Level;
        let board = crabomination::server::endless::from_list(Level::Easy, 1).unwrap();
        let made = std::sync::Arc::new(endless::Made { level: Level::Easy, number: 1, board });
        let mut state = made.board.deal().unwrap();
        let mut run = ActivePuzzle::endless(made, &state);
        let solved = Solved(BTreeSet::from(["Easy 2".to_string()]));
        let before = says(&run, &solved, None);
        assert_eq!((before.line.as_str(), &before.ways[..]), ("Easy 1: win this turn.", &[(VerdictButton::Way, "Show a Way")][..]));
        state.concede(1);
        run.result = Some(run.missed(&crabomination::server::view::project(&state, 0)));
        let after = says(&run, &solved, None);
        assert_eq!((after.line.as_str(), &after.ways[0].0), ("Easy 1 solved.", &VerdictButton::Endless(Level::Easy, 3)));
        let phase = run.phase(false);
        run.result = Some(vec!["win this turn".into()]);
        assert_eq!(says(&run, &solved, None).ways[0].0, VerdictButton::Again);

        let Which::Endless(made, way) = &mut run.which else { unreachable!() };
        way.find(&made.board.clone());
        let began = std::time::Instant::now();
        while way.steps().is_none() {
            assert!(began.elapsed().as_secs() < 60, "it takes too long");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(run.phase(false) != phase && run.phase(true) != run.phase(false));
        let told = says(&run, &solved, Some("Easy 301".into()));
        assert_eq!(told.line, "Easy 1: a way to win.");
        assert!(told.steps.len() >= 2 && told.under.starts_with("Making Easy 301"), "{:?}", told.steps);
        assert!(told.ways.iter().all(|(way, _)| *way != VerdictButton::Way));
    }

    /// A board is won in time or it isn't, and to survive is to be there after it.
    #[test]
    fn a_board_is_judged_by_its_goal() {
        let read = |goal: &str| {
            let text = format!("Puzzle: The last point\nGoal: {goal}\nYou: 3 life\n1 Mountain\nOpponent: 7 life\nHand\n1 Shock");
            let board = Board::read(&text).unwrap();
            let state = board.deal().unwrap();
            (ActivePuzzle::of_board(&board, &state), state)
        };
        assert!(read("Just play").0.is_none());
        for (goal, asks, wins, holds_out) in [
            ("Win this turn", "The last point: win this turn.", true, false),
            ("Survive the opponent's turn", "The last point: survive the opponent's turn.", false, true),
        ] {
            for out in [None, Some(0), Some(1)] {
                let (run, mut state) = read(goal);
                let run = run.unwrap();
                assert_eq!(says(&run, &Solved::default(), None).line, asks);
                if let Some(out) = out {
                    state.concede(out);
                }
                let missed = run.missed(&crabomination::server::view::project(&state, 0));
                let solved = if out == Some(1) { wins || holds_out } else { out.is_none() && holds_out };
                assert_eq!(missed.is_empty(), solved, "{goal}: {out:?} is out");
            }
        }
    }

    /// The events decide a cast and its target; a rejected submission never
    /// appears among them.
    #[test]
    fn facts_come_from_the_events() {
        let (bolt, bear) = (CardId(1), CardId(2));
        let mut f = Facts::default();
        f.fold(
            &[
                GameEventWire::SpellCast { player: 0, card_id: bolt, face: Default::default() },
                GameEventWire::AttackerDeclared(CardId(5)),
            ],
            0,
            |id| id == CardId(5),
            |id| if id == bolt { vec![bear] } else { vec![] },
        );
        assert_eq!(f.casts, vec![bolt]);
        assert_eq!(f.cast_targets, vec![(bolt, bear)]);
        assert_eq!(f.attacks, vec![CardId(5)]);
    }

    /// Making the play a puzzle asks for is seen. The target of a cast is in
    /// no event of its batch, so those judged by one could not be solved.
    #[test]
    fn the_right_cast_is_seen() {
        use crabomination::game::{GameAction, Target};
        let mut seen = 0;
        for item in &blunder::items() {
            let (run, state) = ActivePuzzle::new(item);
            for (check, _) in &run.checks {
                let Check::CastOn(card_id, at) = *check else { continue };
                // One is to be held until its target has come.
                if state.battlefield_find(at).is_none() {
                    continue;
                }
                let mut state = state.clone();
                let cast = GameAction::CastSpell {
                    card_id,
                    target: Some(Target::Permanent(at)),
                    additional_targets: vec![],
                    mode: None,
                    x_value: None,
                };
                let events = state.perform_action(cast).unwrap_or_else(|e| panic!("{}: {e}", item.id));
                let cv = crabomination::server::view::project(&state, 0);
                let mut facts = Facts::default();
                facts.fold(&crabomination::net::wire_events(&events), 0, |_| false, |id| spell_targets(&cv, id));
                assert!(holds(*check, &facts, &cv), "{}", item.id);
                seen += 1;
            }
        }
        assert!(seen >= 5, "{seen}");
    }
}
