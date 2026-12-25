//! Puzzle mode: the blunder benchmark's positions (`server::blunder`) as
//! playable challenges. Each is a board where the bots once went wrong —
//! hold the counterspell, save the removal for the bigger threat, find the
//! lethal attack — with the checks that score the right play.
//!
//! Main menu → **Puzzles** lists them by title ([`titles`]), with a mark on
//! those you have solved ([`Solved`], kept between launches); picking one
//! starts a local match from its position with you in seat 0. When its window
//! closes (the turn horizon passes, or the game ends) the banner says whether
//! you solved it, and what the checks wanted where you didn't, with the way to
//! the next one or to another try.
//!
//! The checks are judged here from the match's own events — what was cast,
//! at what, which creatures attacked and blocked, which abilities were
//! activated — and the final board, so a rejected submission never counts.

mod titles;

use std::collections::BTreeSet;

use bevy::prelude::*;
use crabomination::card::CardId;
use crabomination::net::GameEventWire;
use crabomination::server::blunder::{self, Check};

use crate::menu::{AppState, MatchFormat, NetMode, PendingNetMode};
use crate::net_plugin::{CurrentView, LatestServerEvents};
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::{Button, Interaction};
use crate::ui_kit::{Look, button, row};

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
    pub fn mark(&self) -> PuzzleMark {
        PuzzleMark(self.active.as_ref().map(|p| (p.facts.clone(), p.result.clone())))
    }

    /// Take back what was done since `mark`: the judge went on counting it.
    pub fn rewind_to(&mut self, mark: &PuzzleMark) {
        if let (Some(p), Some((facts, result))) = (&mut self.active, &mark.0) {
            p.facts = facts.clone();
            p.result = result.clone();
        }
    }
}

pub struct ActivePuzzle {
    /// Its place in `blunder::items()`.
    index: usize,
    id: &'static str,
    prompt: &'static str,
    checks: Vec<(Check, String)>,
    start_turn: u32,
    horizon: u32,
    pub(super) facts: Facts,
    /// `None` while playing; the checks missed once judged (empty = solved).
    pub result: Option<Vec<String>>,
}

impl ActivePuzzle {
    /// A run of `item`, the one at `index`, with its checks described off its
    /// start position.
    pub fn new(index: usize, item: &blunder::Blunder) -> (Self, crabomination::game::GameState) {
        let pos = (item.build)();
        let checks = pos.checks.iter().map(|c| (*c, c.describe(&pos.state))).collect();
        let run = ActivePuzzle {
            index,
            id: item.id,
            prompt: item.prompt,
            checks,
            start_turn: pos.state.turn_number,
            horizon: item.horizon,
            facts: Facts::default(),
            result: None,
        };
        (run, pos.state)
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

/// The puzzles the player has solved, by id: their places change as the
/// benchmark grows.
#[derive(Resource, Default, Debug)]
pub struct Solved(BTreeSet<String>);

const STORAGE_KEY: &str = "puzzles_solved";

impl Solved {
    pub fn load() -> Solved {
        Solved(crate::storage::load_json(STORAGE_KEY).unwrap_or_default())
    }

    fn add(&mut self, id: &str) {
        if self.0.insert(id.to_string())
            && let Ok(kept) = serde_json::to_string(&self.0)
        {
            crate::storage::save(STORAGE_KEY, &kept);
        }
    }

    fn has(&self, id: &str) -> bool {
        self.0.contains(id)
    }

    /// The first of `items` after `index` that isn't solved, going round.
    fn next_after(&self, index: Option<usize>, items: &[blunder::Blunder]) -> Option<usize> {
        let from = index.map_or(0, |index| index + 1);
        (from..items.len()).chain(0..from.min(items.len())).find(|i| !self.has(items[*i].id))
    }
}

/// What puzzle `index` is called.
fn title(index: usize, id: &str) -> String {
    titles::title(id).map_or_else(|| format!("Puzzle {}", index + 1), Into::into)
}

/// Fold events into the run, and judge it once its window closes.
pub fn track_puzzle(
    events: Res<LatestServerEvents>,
    view: Res<CurrentView>,
    mut run: ResMut<PuzzleRun>,
    mut solved: ResMut<Solved>,
) {
    let Some(p) = run.active.as_mut() else { return };
    let Some(cv) = &view.0 else { return };
    if p.result.is_some() {
        return;
    }
    if !events.0.is_empty() {
        let mine = |id: CardId| cv.battlefield.iter().any(|c| c.id == id && c.controller == cv.your_seat);
        p.facts.fold(&events.0, cv.your_seat, mine, |id| spell_targets(cv, id));
    }
    if cv.game_over.is_some() || cv.turn > p.start_turn + p.horizon {
        let missed = p.missed(cv);
        if missed.is_empty() {
            solved.add(p.id);
        }
        p.result = Some(missed);
    }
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

/// Whether what it says is the verdict.
#[derive(Component)]
pub struct PuzzleBanner {
    judged: bool,
}

/// What the banner has for a puzzle that is over.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum PuzzleStep {
    /// Go on to the puzzle at this place.
    Next(usize),
    Again,
    /// Back to the list.
    All,
}

/// The banner: the puzzle's question while it runs, the verdict after, and
/// where to go from there.
pub fn sync_puzzle_banner(
    mut commands: Commands,
    run: Res<PuzzleRun>,
    solved: Res<Solved>,
    ui_fonts: Res<UiFonts>,
    banner: Query<(Entity, &PuzzleBanner)>,
) {
    let judged = run.active.as_ref().map(|p| p.result.is_some());
    if banner.iter().any(|(_, shown)| Some(shown.judged) == judged) {
        return;
    }
    for (e, _) in &banner {
        commands.entity(e).despawn();
    }
    let Some(p) = run.active.as_ref() else { return };
    let (question, answer) = split_prompt(p.prompt);
    let (line, colour) = match &p.result {
        None => (format!("{}: {question}. Find the right play.", title(p.index, p.id)), theme::ACCENT_GOLD),
        Some(missed) if missed.is_empty() => match answer {
            Some(a) => (format!("Solved: {a}."), theme::text_good()),
            None => ("Solved.".to_string(), theme::text_good()),
        },
        Some(missed) => (format!("Not quite: the right play was to {}.", missed.join(", ")), theme::text_danger()),
    };
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(200.0),
                left: Val::Px(0.0),
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            PuzzleBanner { judged: p.result.is_some() },
            crate::systems::game_ui::InGameRoot,
            Pickable::IGNORE,
            GlobalZIndex(theme::layer::BANNER),
        ))
        .with_children(|across| {
            across
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(10.0),
                        padding: UiRect::axes(Val::Px(16.0), Val::Px(8.0)),
                        max_width: Val::Px(760.0),
                        border_radius: BorderRadius::all(Val::Px(10.0)),
                        ..default()
                    },
                    BackgroundColor(theme::hud_bg()),
                    Pickable::IGNORE,
                ))
                .with_children(|b| {
                    b.spawn((Text::new(line), ui_fonts.tf(15.0), TextColor(colour), Pickable::IGNORE));
                    let Some(missed) = &p.result else { return };
                    b.spawn((row(10.0), Pickable::IGNORE)).with_children(|r| {
                        let next = solved.next_after(Some(p.index), &blunder::items());
                        match next {
                            _ if !missed.is_empty() => {
                                button(r, &ui_fonts, "Try Again", Look::Primary, PuzzleStep::Again);
                            }
                            Some(next) => {
                                button(r, &ui_fonts, "Next Puzzle", Look::Primary, PuzzleStep::Next(next));
                            }
                            None => {}
                        }
                        button(r, &ui_fonts, "All Puzzles", Look::Plain, PuzzleStep::All);
                    });
                });
        });
}

/// Go where a button of the banner says.
pub fn leave_puzzle(
    pressed: Query<(&Interaction, &PuzzleStep), Changed<Interaction>>,
    run: Res<PuzzleRun>,
    mut open: ResMut<PuzzlesOpen>,
    mut pending: ResMut<PendingNetMode>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    let Some((_, step)) = pressed.iter().find(|(i, _)| **i == Interaction::Pressed) else { return };
    let index = match (step, &run.active) {
        (PuzzleStep::Next(index), _) => *index,
        (PuzzleStep::Again, Some(p)) => p.index,
        _ => {
            open.0 = true;
            pending.0 = None;
            next_state.set(AppState::Menu);
            return;
        }
    };
    pending.0 = Some((NetMode::Puzzle { index }, MatchFormat::default()));
    next_state.set(AppState::InGame);
}

// ── The menu's list ──────────────────────────────────────────────────────────

#[derive(Resource, Default)]
pub struct PuzzlesOpen(pub bool);

#[derive(Component)]
pub struct OpenPuzzlesButton;

#[derive(Component)]
pub struct PuzzlesPanelRoot;

/// A puzzle's row: its index in `blunder::items()`.
#[derive(Component)]
pub struct PuzzleRow(pub usize);

#[derive(Component)]
pub struct PuzzlesCloseButton;

/// Plays the first puzzle that isn't solved.
#[derive(Component)]
pub struct NextUnsolvedButton;

/// The puzzle a row click picked, for the menu to start.
#[derive(Resource, Default)]
pub struct PickedPuzzle(pub Option<usize>);

pub fn handle_puzzles_panel(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut open: ResMut<PuzzlesOpen>,
    mut picked: ResMut<PickedPuzzle>,
    buttons: Query<&Interaction, (Changed<Interaction>, With<OpenPuzzlesButton>)>,
    closes: Query<&Interaction, (Changed<Interaction>, With<PuzzlesCloseButton>)>,
    unsolved: Query<&Interaction, (Changed<Interaction>, With<NextUnsolvedButton>)>,
    rows: Query<(&Interaction, &PuzzleRow), Changed<Interaction>>,
    solved: Res<Solved>,
) {
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        open.0 = !open.0;
    }
    if open.0 && (keyboard.just_pressed(KeyCode::Escape) || closes.iter().any(|i| *i == Interaction::Pressed)) {
        open.0 = false;
    }
    let row = rows.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, row)| row.0);
    let next = unsolved.iter().any(|i| *i == Interaction::Pressed);
    if let Some(index) = row.or_else(|| next.then(|| solved.next_after(None, &blunder::items())).flatten()) {
        picked.0 = Some(index);
        open.0 = false;
    }
}

pub fn sync_puzzles_panel(
    mut commands: Commands,
    open: Res<PuzzlesOpen>,
    solved: Res<Solved>,
    ui_fonts: Res<UiFonts>,
    existing: Query<Entity, With<PuzzlesPanelRoot>>,
) {
    if !open.is_changed() {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    if !open.0 {
        return;
    }
    let tf = |s: f32| ui_fonts.tf(s);
    let items = blunder::items();
    let done = items.iter().filter(|item| solved.has(item.id)).count();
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
            GlobalZIndex(theme::layer::TOP_PROMPT),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(20.0)),
                    row_gap: Val::Px(8.0),
                    width: Val::Px(720.0),
                    max_height: Val::Percent(90.0),
                    border_radius: BorderRadius::all(theme::RADIUS_PANEL),
                    ..default()
                },
                BackgroundColor(theme::panel_bg()),
            ))
            .with_children(|outer| {
                outer.spawn((Text::new("Puzzles"), ui_fonts.title(20.0), TextColor(theme::ACCENT_GOLD), Node { align_self: AlignSelf::Center, ..default() }));
                outer.spawn((
                    Text::new(format!(
                        "Boards where the bots once went wrong. Find the right play. You have solved {done} of {}.",
                        items.len()
                    )),
                    tf(13.0),
                    TextColor(theme::text_secondary()),
                    Node { align_self: AlignSelf::Center, ..default() },
                ));
                outer
                    .spawn((
                        Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(4.0),
                            overflow: Overflow::scroll_y(),
                            min_height: Val::Px(0.0),
                            flex_shrink: 1.0,
                            ..default()
                        },
                        bevy::ui_widgets::ScrollArea,
                    ))
                    .with_children(|list| {
                        for (i, item) in items.iter().enumerate() {
                            list.spawn((
                                Button,
                                Node {
                                    align_items: AlignItems::Center,
                                    padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                                    border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                                    flex_shrink: 0.0,
                                    ..default()
                                },
                                BackgroundColor(theme::BUTTON_NEUTRAL_BG),
                                HoverTint::new(theme::BUTTON_NEUTRAL_BG),
                                PuzzleRow(i),
                            ))
                            .with_children(|b| {
                                let mark = if solved.has(item.id) { "✓" } else { "" };
                                b.spawn((
                                    Text::new(mark),
                                    tf(16.0),
                                    TextColor(theme::text_good()),
                                    Node { width: Val::Px(26.0), flex_shrink: 0.0, ..default() },
                                    Pickable::IGNORE,
                                ));
                                b.spawn((Node { flex_direction: FlexDirection::Column, flex_shrink: 1.0, ..default() }, Pickable::IGNORE))
                                    .with_children(|lines| {
                                        let name = format!("{}. {}", i + 1, title(i, item.id));
                                        let question = split_prompt(item.prompt).0;
                                        lines.spawn((Text::new(name), tf(14.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE));
                                        lines.spawn((Text::new(question), tf(12.0), TextColor(theme::text_secondary()), Pickable::IGNORE));
                                    });
                            });
                        }
                    });
                outer.spawn(Node { align_self: AlignSelf::Center, ..row(10.0) }).with_children(|r| {
                    if done < items.len() {
                        button(r, &ui_fonts, "Next Unsolved", Look::Primary, NextUnsolvedButton);
                    }
                    button(r, &ui_fonts, "Close (Esc)", Look::Plain, PuzzlesCloseButton);
                });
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
        for (index, item) in items.iter().enumerate() {
            let (run, state) = ActivePuzzle::new(index, item);
            assert_eq!(state.players.len(), 2, "{}", item.id);
            assert!(!run.checks.is_empty(), "{} has no checks", item.id);
            assert!(run.checks.iter().all(|(_, d)| !d.contains('?')), "{}: {:?}", item.id, run.checks);
        }
    }

    /// Not attacking is the answer to some; surrendering isn't.
    #[test]
    fn giving_up_solves_nothing() {
        let items = blunder::items();
        let holding_back = items.iter().map(|item| ActivePuzzle::new(0, item)).find(|(run, _)| {
            run.checks.iter().all(|(c, _)| matches!(c, Check::NeverAttacks(_)))
        });
        let (run, mut state) = holding_back.expect("a puzzle that is solved by not attacking");
        let seen = |state: &crabomination::game::GameState| crabomination::server::view::project(state, 0);
        assert!(run.missed(&seen(&state)).is_empty());
        state.concede(0);
        assert_eq!(run.missed(&seen(&state)).len(), run.checks.len());
    }

    /// What is solved stays solved, by id, and Next goes to one that isn't.
    #[test]
    fn solved_puzzles_are_kept_and_passed_over() {
        let items = blunder::items();
        let last = items.len() - 1;
        let mut solved = Solved::load();
        assert_eq!((solved.0.len(), solved.next_after(None, &items)), (0, Some(0)));
        for i in [0, 3, 4] {
            solved.add(items[i].id);
        }
        let again = Solved::load();
        assert_eq!(again.0, solved.0, "kept");
        assert_eq!(again.next_after(None, &items), Some(1));
        assert_eq!(again.next_after(Some(2), &items), Some(5));
        assert_eq!(again.next_after(Some(last), &items), Some(1), "round to the start");
        solved.0.extend(items.iter().map(|item| item.id.to_string()));
        assert_eq!(solved.next_after(Some(7), &items), None);
    }

    /// A solve is marked and has the way to the next one; a miss isn't, and
    /// has another try.
    #[test]
    fn a_verdict_says_where_to_go_from_there() {
        use bevy::ecs::system::RunSystemOnce;
        let items = blunder::items();
        let index = items.iter().position(|item| item.id == "zero_power_stays_home").unwrap();
        for solves in [true, false] {
            let mut world = World::new();
            world.init_resource::<LatestServerEvents>();
            world.init_resource::<Solved>();
            world.init_resource::<PuzzlesOpen>();
            world.init_resource::<PendingNetMode>();
            world.init_resource::<NextState<AppState>>();
            world.insert_resource(UiFonts::default());
            let (mut run, mut state) = ActivePuzzle::new(index, &items[index]);
            if !solves {
                run.facts.attacks = run.checks.iter().map(|(c, _)| match c {
                    Check::NeverAttacks(id) => *id,
                    other => panic!("{other:?}"),
                }).collect();
            }
            world.insert_resource(PuzzleRun { active: Some(run) });
            world.insert_resource(CurrentView(Some(crabomination::server::view::project(&state, 0))));
            let show = |world: &mut World| {
                world.run_system_once(track_puzzle).unwrap();
                world.run_system_once(sync_puzzle_banner).unwrap();
                world.query::<&PuzzleStep>().iter(world).copied().collect::<Vec<_>>()
            };
            assert_eq!(show(&mut world), [], "still playing it");
            state.turn_number += 2;
            world.resource_mut::<CurrentView>().0 = Some(crabomination::server::view::project(&state, 0));
            let onward = if solves { PuzzleStep::Next(index + 1) } else { PuzzleStep::Again };
            assert_eq!(show(&mut world), [onward, PuzzleStep::All]);
            assert_eq!(world.query::<&PuzzleBanner>().iter(&world).count(), 1);
            assert_eq!(world.resource::<Solved>().has(items[index].id), solves);

            let pressed = world.query::<(Entity, &PuzzleStep)>().iter(&world).find(|(_, step)| **step == onward).unwrap().0;
            world.entity_mut(pressed).insert(Interaction::Pressed);
            world.run_system_once(leave_puzzle).unwrap();
            let Some((NetMode::Puzzle { index: to }, _)) = world.resource::<PendingNetMode>().0.clone() else {
                panic!("went nowhere")
            };
            assert_eq!(to, if solves { index + 1 } else { index });
        }
    }

    #[test]
    fn a_question_hides_its_answer() {
        assert_eq!(split_prompt("4/4 vs untapped Typhoid Rats — don't attack"), ("4/4 vs untapped Typhoid Rats", Some("don't attack")));
        let real = split_prompt("real SOS board 112, three Islands, Mana Sculpt + Tabulator — hold up the counter");
        assert_eq!(real, ("three Islands, Mana Sculpt + Tabulator", Some("hold up the counter")));
        assert_eq!(split_prompt("two lands, a land and a three-drop in hand"), ("two lands, a land and a three-drop in hand", None));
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
        for (index, item) in blunder::items().iter().enumerate() {
            let (run, state) = ActivePuzzle::new(index, item);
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
