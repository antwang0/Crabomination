//! Someone watching a match instead of playing in it: a lobby's Watch, or the
//! menu's Watch Bots Play.
//!
//! They have no seat ([`SPECTATOR_SEAT`]), so nothing on the screen may ask
//! them to act or call a player "You". What is for players only goes (the turn
//! buttons, the prompt, Surrender and Take-backs in the Esc menu), and the
//! control column says "Watching" with a way out. It was a banner across the top
//! of the window, over the pod's turn order.
//!
//! A match of bots alone is also slowed to a pace that can be followed
//! ([`WatchPace`]): they answer in milliseconds, and a 22-turn duel was over
//! in nine seconds. It can be paused, and played on one move at a time.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use bevy::prelude::*;
use crabomination::game::{GameAction, GameState, TurnStep};
use crabomination::net::{ClientView, SPECTATOR_SEAT};
use crabomination::server::{Bot, SeatOccupant};

use crate::keybinds::{Action, Keybinds, key_text};
use crate::net_plugin::CurrentView;
use crate::systems::animate::AnimationSpeed;
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::{Button, Interaction};

/// Whether `cv` is only watched: nobody at the table is its viewer, or it is
/// a replay (`crate::replay`), seen from the side of someone who was.
pub fn is_watching(cv: &ClientView) -> bool {
    cv.your_seat == SPECTATOR_SEAT || cv.read_only
}

/// A node only for someone in the match, shown unless they are watching.
#[derive(Component)]
pub struct PlayersOnly;

/// What the control column shows a watcher where a player has the turn buttons.
#[derive(Component)]
pub struct WatchPanel;

/// Fill the control column's place for [`WatchPanel`], hidden until a view says
/// this is a watcher (`card::framing::hud_rects` keeps the table clear of it).
pub fn spawn_watch_panel(column: &mut ChildSpawnerCommands, ui_fonts: &UiFonts) {
    column
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(6.0)),
                border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                display: Display::None,
                ..default()
            },
            BackgroundColor(theme::hud_bg()),
            WatchPanel,
        ))
        .with_children(|p| {
            p.spawn((
                Node { margin: UiRect::axes(Val::Px(8.0), Val::Px(2.0)), ..default() },
                Text::new("👁 Watching"),
                ui_fonts.tf(13.0),
                TextColor(theme::ACCENT_GOLD),
                Pickable::IGNORE,
            ));
            for (button, words) in [(PaceButton::Pause, "Pause ({})"), (PaceButton::Step, "Next Move")] {
                p.spawn((
                    Node { display: Display::None, ..crate::systems::game_ui::action_node(32.0) },
                    BackgroundColor(theme::BUTTON_NEUTRAL_BG),
                    HoverTint::new(theme::BUTTON_NEUTRAL_BG),
                    Button,
                    button,
                ))
                .with_children(|b| {
                    let mut label = b.spawn((ui_fonts.tf(13.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE));
                    match button {
                        PaceButton::Pause => label.insert((key_text(Action::Pass, words), PauseLabel)),
                        PaceButton::Step => label.insert(Text::new(words)),
                    };
                });
            }
            p.spawn((
                crate::systems::game_ui::action_node(32.0),
                BackgroundColor(theme::BUTTON_NEUTRAL_BG),
                HoverTint::new(theme::BUTTON_NEUTRAL_BG),
                Button,
                // The Esc menu's Leave Game, with nothing to lose by it.
                crate::systems::quality::LeaveGameButton,
            ))
            .with_children(|b| {
                b.spawn((
                    Text::new("Stop Watching"),
                    ui_fonts.tf(13.0),
                    TextColor(theme::TEXT_PRIMARY),
                    Pickable::IGNORE,
                ));
            });
        });
}

/// Show each side its own nodes. The turn buttons are
/// `game_ui::hide_actions_when_out`'s, which hides them for other reasons too.
pub fn sync_watching(
    view: Res<CurrentView>,
    mut panel: Query<&mut Node, With<WatchPanel>>,
    mut players_only: Query<&mut Node, (With<PlayersOnly>, Without<WatchPanel>)>,
) {
    let watching = view.0.as_ref().is_some_and(is_watching);
    // It has controls of its own there.
    let replay = view.0.as_ref().is_some_and(|cv| cv.read_only);
    let show = |node: &mut Mut<Node>, on: bool| {
        let want = if on { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
    };
    for mut node in &mut panel {
        show(&mut node, watching && !replay);
    }
    for mut node in &mut players_only {
        show(&mut node, !watching);
    }
}

// ── The pace of a match of bots ──────────────────────────────────────────────

/// How long a spell or ability stands on the stack before it resolves.
const RESOLVE: Duration = Duration::from_millis(900);
/// Before a play, a land, an attack, a block or a choice.
const ACT: Duration = Duration::from_millis(550);
/// Attackers, then blockers, before the next thing happens to them.
const COMBAT: Duration = Duration::from_millis(500);
/// A step nobody does anything in.
const STEP: Duration = Duration::from_millis(80);
/// How often a waiting bot looks whether the speed changed or the watcher left.
const LOOK: Duration = Duration::from_millis(50);

/// The match of bots being watched, as the bots are told of it. They have the
/// other end, and stop playing once this is dropped with the rest of the match.
#[derive(Resource, Default)]
pub struct WatchPace(Arc<Pace>);

struct Pace {
    /// The Settings menu's own speed (the bits of an `f32`).
    speed: AtomicU32,
    paused: AtomicBool,
    /// Moves to make although paused.
    steps: AtomicU32,
}

impl Default for Pace {
    fn default() -> Self {
        Pace { speed: AtomicU32::new(1.0_f32.to_bits()), paused: AtomicBool::new(false), steps: AtomicU32::new(0) }
    }
}

impl Pace {
    /// Whether a paused match may still make this move: one asked for, if it
    /// is `seen`, and whatever leads up to it.
    fn lets(&self, seen: bool) -> bool {
        if !self.paused.load(Ordering::Relaxed) {
            return true;
        }
        let left = self.steps.load(Ordering::Relaxed);
        if left > 0 && seen {
            self.steps.store(left - 1, Ordering::Relaxed);
        }
        left > 0
    }
}

impl WatchPace {
    /// A `bot` for each of `seats` seats, playing at this pace.
    pub fn bots(&self, seats: usize, bot: impl Fn() -> Box<dyn Bot>) -> Vec<SeatOccupant> {
        let seat = || PacedBot { bot: bot(), pace: Arc::downgrade(&self.0) };
        (0..seats).map(|_| SeatOccupant::Bot(Box::new(seat()))).collect()
    }

    fn paused(&self) -> bool {
        self.0.paused.load(Ordering::Relaxed)
    }

    fn pause(&self, on: bool) {
        self.0.steps.store(0, Ordering::Relaxed);
        self.0.paused.store(on, Ordering::Relaxed);
    }

    /// One more move, from a match that stands or is now made to.
    fn step(&self) {
        self.0.paused.store(true, Ordering::Relaxed);
        self.0.steps.fetch_add(1, Ordering::Relaxed);
    }
}

/// Pause / go on, and one move at a time. Only where the bots are ours to hold
/// up ([`WatchPace`]): not in someone else's lobby.
#[derive(Component, Clone, Copy, PartialEq)]
pub enum PaceButton {
    Pause,
    Step,
}

#[derive(Component)]
pub struct PauseLabel;

pub fn pace_buttons(
    pace: Option<Res<WatchPace>>,
    view: Res<CurrentView>,
    keyboard: Res<ButtonInput<KeyCode>>,
    binds: Res<Keybinds>,
    typing: crate::systems::input_guard::TextInputGuard,
    clicked: Query<(&Interaction, &PaceButton), Changed<Interaction>>,
    mut nodes: Query<&mut Node, With<PaceButton>>,
    mut label: Query<&mut crate::keybinds::KeyLabel, With<PauseLabel>>,
) {
    let on = pace.filter(|_| view.0.as_ref().is_some_and(|cv| cv.your_seat == SPECTATOR_SEAT && cv.game_over.is_none()));
    let want = if on.is_some() { Display::Flex } else { Display::None };
    for mut node in &mut nodes {
        if node.display != want {
            node.display = want;
        }
    }
    let Some(pace) = on else { return };
    let mut toggle = !typing.typing() && binds.just_pressed(&keyboard, Action::Pass);
    for (interaction, button) in &clicked {
        match (*interaction, button) {
            (Interaction::Pressed, PaceButton::Pause) => toggle = true,
            (Interaction::Pressed, PaceButton::Step) => pace.step(),
            _ => {}
        }
    }
    if toggle {
        pace.pause(!pace.paused());
    }
    let words = if pace.paused() { "Play On ({})" } else { "Pause ({})" };
    for mut l in &mut label {
        crate::keybinds::KeyLabel::reword(&mut l, words);
    }
}

/// Follow the speed slider, in the middle of a match too.
pub fn sync_watch_pace(speed: Res<AnimationSpeed>, pace: Option<Res<WatchPace>>) {
    if let Some(pace) = pace {
        pace.0.speed.store(speed.0.to_bits(), Ordering::Relaxed);
    }
}

struct PacedBot {
    bot: Box<dyn Bot>,
    pace: Weak<Pace>,
}

/// How long the table should stand as it is before `action`, at speed 1. A
/// round of passes is one wait shared by everyone in it, so a pod's four take
/// no longer over a spell than a duel's two.
fn beat(action: &GameAction, state: &GameState) -> Duration {
    if !matches!(action, GameAction::PassPriority) {
        return ACT;
    }
    let round = if !state.stack.is_empty() {
        RESOLVE
    } else if matches!(state.step, TurnStep::DeclareAttackers | TurnStep::DeclareBlockers) && !state.attacking().is_empty() {
        COMBAT
    } else {
        STEP
    };
    let passing = state.players.iter().filter(|p| !p.eliminated).count().max(1);
    round / passing as u32
}

/// Whether one more pass resolves the top of the stack.
fn resolves_the_stack(state: &GameState) -> bool {
    let alive = state.players.iter().filter(|p| !p.eliminated).count();
    !state.stack.is_empty() && state.priority.consecutive_passes as usize + 1 >= alive
}

impl Bot for PacedBot {
    fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
        // What the bot spends deciding is part of the wait.
        let since = Instant::now();
        let action = self.bot.next_action(state, seat)?;
        let beat = beat(&action, state);
        let seen = !matches!(action, GameAction::PassPriority) || resolves_the_stack(state);
        loop {
            // The watcher is gone, and the match with them.
            let pace = self.pace.upgrade()?;
            let speed = f32::from_bits(pace.speed.load(Ordering::Relaxed));
            let left = beat.div_f32(speed.max(0.01)).saturating_sub(since.elapsed());
            if left.is_zero() && pace.lets(seen) {
                return Some(action);
            }
            drop(pace);
            std::thread::sleep(if left.is_zero() { LOOK } else { left.min(LOOK) });
        }
    }

    fn push_seat_flags(&self, player: &mut crabomination::player::Player) {
        self.bot.push_seat_flags(player);
    }

    fn rewound(&mut self) {
        self.bot.rewound();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::demo::build_demo_state_seeded;
    use crabomination::server::view;

    /// The watcher's panel and the players' controls are never up together.
    #[test]
    fn a_watcher_gets_their_own_controls() {
        let state = build_demo_state_seeded(7);
        let mut app = App::new();
        app.init_resource::<CurrentView>()
            .add_systems(Update, (sync_watching, crate::systems::game_ui::hide_actions_when_out));
        let node = || Node { display: Display::None, ..default() };
        let panel = app.world_mut().spawn((node(), WatchPanel)).id();
        let surrender = app.world_mut().spawn((node(), PlayersOnly)).id();
        let actions = app.world_mut().spawn((node(), crate::systems::game_ui::ActionColumn)).id();
        for (cv, watching) in [(view::project_spectator(&state), true), (view::project(&state, 0), false)] {
            app.world_mut().resource_mut::<CurrentView>().0 = Some(cv);
            app.update();
            let shown = |e| app.world().get::<Node>(e).unwrap().display == Display::Flex;
            assert_eq!([shown(panel), shown(surrender), shown(actions)], [watching, !watching, !watching]);
        }
    }

    /// A spell stands long enough to read, an empty step hardly at all, and a
    /// bigger table waits no longer for its passes.
    #[test]
    fn a_watched_match_waits_where_there_is_something_to_see() {
        let duel = build_demo_state_seeded(7);
        let pass = GameAction::PassPriority;
        assert!(duel.stack.is_empty());
        assert_eq!(beat(&pass, &duel) * 2, STEP);
        assert_eq!(beat(&GameAction::Concede, &duel), ACT);
        let mut pod = duel.clone();
        pod.players.extend(duel.players.iter().cloned());
        assert_eq!(beat(&pass, &pod) * 4, STEP);
    }

    /// The bots play while someone watches, faster at a higher speed, and stop
    /// where they are when the watcher leaves.
    #[test]
    fn the_bots_stop_when_the_watcher_leaves() {
        struct Eager;
        impl Bot for Eager {
            fn next_action(&mut self, _: &GameState, _: usize) -> Option<GameAction> {
                Some(GameAction::Concede)
            }
        }
        let state = build_demo_state_seeded(7);
        let pace = WatchPace::default();
        let mut bot = PacedBot { bot: Box::new(Eager), pace: Arc::downgrade(&pace.0) };
        pace.0.speed.store(10.0_f32.to_bits(), Ordering::Relaxed);
        let start = Instant::now();
        assert!(bot.next_action(&state, 0).is_some());
        assert!(start.elapsed() >= ACT / 10, "{:?}", start.elapsed());
        drop(pace);
        assert!(bot.next_action(&state, 0).is_none());
    }

    /// A paused match makes the moves asked for, and the passes before each.
    #[test]
    fn a_paused_match_goes_on_move_by_move() {
        let pace = WatchPace::default();
        assert!(pace.0.lets(true));
        pace.pause(true);
        assert!(!pace.0.lets(false) && !pace.0.lets(true));
        pace.step();
        assert!(pace.0.lets(false) && pace.0.lets(false) && pace.0.lets(true));
        assert!(!pace.0.lets(false));
        pace.step();
        pace.pause(false);
        assert!(pace.0.lets(true) && !pace.paused());
    }
}
