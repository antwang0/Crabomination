//! Someone watching a match instead of playing in it: a lobby's Watch, or the
//! menu's Watch Bots Play.
//!
//! They have no seat ([`SPECTATOR_SEAT`]), so nothing on the screen may ask
//! them to act or call a player "You". What is for players only goes (the turn
//! buttons, the prompt, Surrender and Take-backs in the Esc menu), and the
//! control column says "Watching" with a way out. It was a banner across the top
//! of the window, over the pod's turn order.
//!
//! They see the match at a pace that can be followed ([`Showing`]): bots answer
//! in milliseconds, and a 22-turn duel was over in nine seconds. What comes from
//! the match waits here until what was there before has been seen for a while.
//! That holds nobody up: in a match with people in it, someone watching falls
//! behind for a moment while the bots move and catches up while the people
//! think. A match of bots alone, on this machine, goes on only as far as it is
//! watched ([`WatchPace`]). Either can be paused, and followed a step at a time.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use bevy::prelude::*;
use crabomination::net::{ClientView, GameEventWire, SPECTATOR_SEAT, ServerMsg};
use crabomination::server::film::worth_seeing;

use crate::net_plugin::{CurrentView, ServerLink};
use crate::systems::animate::AnimationSpeed;
use crate::systems::hover_tip::HoverTip;
use crate::systems::input_guard::TextInputGuard;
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

/// What the panel's buttons do.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum WatchButton {
    Pause,
    /// On to the next thing there is to see, and wait there.
    Step,
    /// The next speed ([`crate::replay::next_speed`]).
    Speed,
    /// To where the match is by now.
    CatchUp,
}

/// The words on a [`WatchButton`], and over them all.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum WatchSays {
    Title,
    Pause,
    Speed,
}

/// Fill the control column's place for [`WatchPanel`], hidden until a view says
/// this is a watcher (`card::framing::hud_rects` keeps the table clear of it).
pub fn spawn_watch_panel(column: &mut ChildSpawnerCommands, ui_fonts: &UiFonts) {
    let words = |label: &str| (Text::new(label), ui_fonts.tf(13.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE);
    let look = || (Button, BackgroundColor(theme::BUTTON_NEUTRAL_BG), HoverTint::new(theme::BUTTON_NEUTRAL_BG));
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
            BackgroundColor(theme::panel_bg()),
            WatchPanel,
        ))
        .with_children(|p| {
            p.spawn((
                Node { margin: UiRect::axes(Val::Px(8.0), Val::Px(2.0)), ..default() },
                Text::new(title(false)),
                WatchSays::Title,
                ui_fonts.tf(13.0),
                TextColor(theme::ACCENT_GOLD),
                Pickable::IGNORE,
            ));
            p.spawn(Node { column_gap: Val::Px(6.0), ..default() }).with_children(|r| {
                let node = || Node { flex_grow: 1.0, ..crate::systems::game_ui::action_node(30.0) };
                let tip = HoverTip::new("Hold the picture, or go on (Space). The match itself goes on");
                r.spawn((look(), node(), WatchButton::Pause, tip))
                    .with_child((words(pause_label(false)), WatchSays::Pause));
                let tip = HoverTip::new("One step on, and wait there (→)");
                r.spawn((look(), node(), WatchButton::Step, tip)).with_child(words("Step"));
                let tip = HoverTip::new("How fast it is shown, the animations too ([ and ])");
                r.spawn((look(), node(), WatchButton::Speed, tip)).with_child((words(""), WatchSays::Speed));
            });
            let tip = HoverTip::new("Skip to where the match is by now (End)");
            let node = Node { display: Display::None, ..crate::systems::game_ui::action_node(30.0) };
            p.spawn((look(), node, WatchButton::CatchUp, tip)).with_child(words("Catch Up"));
            p.spawn((
                look(),
                crate::systems::game_ui::action_node(32.0),
                // The Esc menu's Leave Game, with nothing to lose by it.
                crate::systems::quality::LeaveGameButton,
            ))
            .with_child(words("Stop Watching"));
        });
}

fn title(paused: bool) -> &'static str {
    if paused { "👁 Paused" } else { "👁 Watching" }
}

fn pause_label(paused: bool) -> &'static str {
    if paused { "Play" } else { "Pause" }
}

/// Show each side its own nodes. The turn buttons are
/// `game_ui::hide_actions_when_out`'s, which hides them for other reasons too.
#[allow(clippy::type_complexity)]
pub fn sync_watching(
    view: Res<CurrentView>,
    showing: Res<Showing>,
    link: Res<ServerLink>,
    speed: Res<AnimationSpeed>,
    mut panel: Query<&mut Node, With<WatchPanel>>,
    mut players_only: Query<&mut Node, (With<PlayersOnly>, Without<WatchPanel>)>,
    mut buttons: Query<(&WatchButton, &mut Node), (Without<WatchPanel>, Without<PlayersOnly>)>,
    mut says: Query<(&WatchSays, &mut Text)>,
) {
    let watching = view.0.as_ref().is_some_and(is_watching);
    // It has controls of its own there.
    let replay = view.0.as_ref().is_some_and(|cv| cv.read_only);
    for mut node in &mut panel {
        crate::ui_kit::show(&mut node, watching && !replay);
    }
    for mut node in &mut players_only {
        crate::ui_kit::show(&mut node, !watching);
    }
    if !watching {
        return;
    }
    for (button, mut node) in &mut buttons {
        if *button == WatchButton::CatchUp {
            crate::ui_kit::show(&mut node, link.remote && showing.waiting.len() > BEHIND);
        }
    }
    for (what, mut text) in &mut says {
        let to = match what {
            WatchSays::Title => title(showing.paused).into(),
            WatchSays::Pause => pause_label(showing.paused).into(),
            WatchSays::Speed => format!("{}×", (speed.0 * 10.0).round() / 10.0),
        };
        crate::ui_kit::set_text(&mut text, to);
    }
}

// ── The pace ─────────────────────────────────────────────────────────────────

/// How long a spell or ability is looked at on the stack.
const RESOLVE: f64 = 0.9;
/// A play, a land, an attack, a block, what came of a spell.
const ACT: f64 = 0.55;
/// A step nobody does anything in.
const STEP: f64 = 0.08;
/// From here on someone watching is told that they are behind.
const BEHIND: usize = 6;
/// This far behind it goes twice as fast, so that nobody is left behind for
/// good by a match of bots alone.
const TWICE_AS_FAST: f64 = 40.0;
/// All that is kept for someone who has paused. Each may hold a whole table.
const MOST: usize = 600;

/// A match as someone watching is shown it: what the server has sent and they
/// are yet to see. The default shows everything as it comes.
#[derive(Resource, Default)]
pub struct Showing {
    waiting: VecDeque<ServerMsg>,
    paused: bool,
    /// On to the next thing there is to see, though paused.
    step: bool,
    /// Everything there is, at once.
    now: bool,
    /// When what is on the table now has been seen for long enough.
    next_at: f64,
    /// How many spells and abilities wait on the stack there.
    stack: usize,
}

/// Whether `msg` is part of the game and has to wait for its place in it, or is
/// about the people at the table, who are here now.
fn waits(msg: &ServerMsg) -> bool {
    matches!(
        msg,
        ServerMsg::YourSeat(_)
            | ServerMsg::MatchStarted
            | ServerMsg::View(_)
            | ServerMsg::Events(_)
            | ServerMsg::Update { .. }
            | ServerMsg::UndoMark { .. }
            | ServerMsg::Rewound { .. }
            | ServerMsg::Notice { .. }
            | ServerMsg::Pointed { .. }
            | ServerMsg::Deals { .. }
            | ServerMsg::MatchOver { .. }
    )
}

/// How long to look at what `events` led to, with `stack` spells and abilities
/// waiting where there were `before`; `None` if there is nothing to see.
fn beat(events: &[GameEventWire], before: usize, stack: usize) -> Option<f64> {
    if stack > before {
        Some(RESOLVE)
    } else if stack != before || events.iter().any(worth_seeing) {
        Some(ACT)
    } else {
        None
    }
}

impl Showing {
    /// `new` has come from the server; what of it, and of what was held back, is
    /// to be shown at `now`, `speed` times as fast as usual.
    pub fn pass(&mut self, new: Vec<ServerMsg>, watching: bool, now: f64, speed: f32) -> Vec<ServerMsg> {
        if !watching {
            let mut all: Vec<_> = self.waiting.drain(..).collect();
            all.extend(new);
            return all;
        }
        let (game, mut shown): (Vec<_>, Vec<_>) = new.into_iter().partition(waits);
        self.waiting.extend(game);
        while !self.waiting.is_empty() {
            let due = if self.paused { self.step } else { self.now || now >= self.next_at };
            if !due && self.waiting.len() <= MOST {
                break;
            }
            let Some(msg) = self.waiting.pop_front() else { break };
            if let ServerMsg::Update { events, view } = &msg {
                let seen = beat(events, self.stack, view.stack.len());
                self.stack = view.stack.len();
                self.step &= seen.is_none();
                let step = events.iter().any(|e| matches!(e, GameEventWire::StepChanged(_)));
                let wait = seen.unwrap_or(if step { STEP } else { 0.0 });
                let haste = 1.0 + self.waiting.len() as f64 / TWICE_AS_FAST;
                self.next_at = now + wait / (haste * f64::from(speed.max(0.01)));
            }
            shown.push(msg);
        }
        self.now = false;
        shown
    }

    /// Whether there is more to be shown.
    pub fn is_behind(&self) -> bool {
        !self.waiting.is_empty()
    }

    fn press(&mut self, button: WatchButton) {
        match button {
            WatchButton::Pause => self.paused = !self.paused,
            WatchButton::Step => (self.paused, self.step) = (true, true),
            WatchButton::CatchUp => (self.paused, self.now) = (false, true),
            WatchButton::Speed => {}
        }
        self.step &= self.paused;
    }
}

/// Bevy system: the panel's buttons, and the keys a replay has for the same.
pub fn control_watching(
    keyboard: Res<ButtonInput<KeyCode>>,
    text_input: TextInputGuard,
    settings: Res<crate::systems::quality::SettingsOpen>,
    view: Res<CurrentView>,
    buttons: Query<(&Interaction, &WatchButton), Changed<Interaction>>,
    mut speed: ResMut<AnimationSpeed>,
    mut showing: ResMut<Showing>,
) {
    if !view.0.as_ref().is_some_and(|cv| cv.your_seat == SPECTATOR_SEAT && cv.game_over.is_none()) {
        return;
    }
    let keys = !text_input.typing() && !settings.0;
    let key = [(KeyCode::Space, WatchButton::Pause), (KeyCode::ArrowRight, WatchButton::Step), (KeyCode::End, WatchButton::CatchUp)]
        .into_iter()
        .find(|(key, _)| keys && keyboard.just_pressed(*key))
        .map(|(_, button)| button);
    let click = buttons.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, button)| *button);
    if let Some(button) = click.or(key) {
        if button == WatchButton::Speed {
            speed.0 = crate::replay::next_speed(speed.0);
        }
        showing.press(button);
    }
}

/// Bevy system: what waits has to be shown on time, whether or not anything on
/// the screen moves.
pub fn keep_showing(
    showing: Res<Showing>,
    pace: Option<Res<WatchPace>>,
    mut light: ResMut<crate::systems::frame_pacing::LightMotion>,
) {
    light.ambient |= !showing.paused && (pace.is_some() || showing.is_behind());
    if let Some(pace) = pace {
        pace.0.store(AHEAD.saturating_sub(showing.waiting.len() as u32), Ordering::Release);
    }
}

// ── A match of bots alone ────────────────────────────────────────────────────

/// How many actions the bots may be ahead of what is on the screen. Most are
/// passes, with nothing to see.
pub(crate) const AHEAD: u32 = 6;

/// How many more actions the bots of the match being watched may take. They
/// have the other end, and stop playing once this is dropped with the rest of
/// the match. In a browser the match's worker sees to that
/// (`local_match::browser`).
#[derive(Resource, Default)]
pub struct WatchPace(Arc<AtomicU32>);

#[cfg(target_arch = "wasm32")]
impl WatchPace {
    /// How many more there may be.
    pub(crate) fn left(&self) -> u32 {
        self.0.load(Ordering::Acquire)
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod paced {
    use std::sync::Weak;
    use std::time::Duration;

    use crabomination::game::{GameAction, GameState};
    use crabomination::server::{Bot, SeatOccupant};

    use super::*;

    /// How often a waiting bot looks whether it may go on, or the watcher left.
    pub(super) const LOOK: Duration = Duration::from_millis(4);

    impl WatchPace {
        /// A `bot` for each of `seats` seats, playing as far as is watched.
        pub fn bots(&self, seats: usize, bot: impl Fn() -> Box<dyn Bot>) -> Vec<SeatOccupant> {
            let seat = || PacedBot { bot: bot(), left: Arc::downgrade(&self.0) };
            (0..seats).map(|_| SeatOccupant::Bot(Box::new(seat()))).collect()
        }
    }

    pub(super) struct PacedBot {
        pub(super) bot: Box<dyn Bot>,
        pub(super) left: Weak<AtomicU32>,
    }

    impl Bot for PacedBot {
        fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
            // It thinks while the last thing is looked at.
            let action = self.bot.next_action(state, seat)?;
            loop {
                // The watcher is gone, and the match with them.
                let left = self.left.upgrade()?;
                if left.try_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1)).is_ok() {
                    return Some(action);
                }
                drop(left);
                std::thread::sleep(LOOK);
            }
        }

        fn push_seat_flags(&self, player: &mut crabomination::player::Player) {
            self.bot.push_seat_flags(player);
        }

        fn rewound(&mut self) {
            self.bot.rewound();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::paced::{LOOK, PacedBot};
    use super::*;
    use crabomination::TurnStep;
    use crabomination::demo::build_demo_state_seeded;
    use crabomination::game::{GameAction, GameState};
    use crabomination::server::{Bot, view};

    /// The watcher's panel and the players' controls are never up together.
    #[test]
    fn a_watcher_gets_their_own_controls() {
        let state = build_demo_state_seeded(7);
        let mut app = App::new();
        app.init_resource::<CurrentView>()
            .init_resource::<Showing>()
            .init_resource::<ServerLink>()
            .init_resource::<AnimationSpeed>()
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

    /// What a server sends of turn `turn`, in which this happened.
    fn update(turn: u32, events: Vec<GameEventWire>) -> ServerMsg {
        let mut view = view::project_spectator(&build_demo_state_seeded(7));
        view.turn = turn;
        ServerMsg::Update { events, view: Box::new(view) }
    }

    fn landed() -> Vec<GameEventWire> {
        vec![GameEventWire::LandPlayed { player: 0, card_id: crabomination::card::CardId(1), played: true }]
    }

    /// The turns of what is shown.
    fn turns(shown: &[ServerMsg]) -> Vec<u32> {
        shown.iter().filter_map(|m| if let ServerMsg::Update { view, .. } = m { Some(view.turn) } else { None }).collect()
    }

    /// There is time to look at what can be seen, hardly any at an empty step,
    /// and none at a pass. Chat is about now, and comes at once.
    #[test]
    fn a_watched_match_waits_where_there_is_something_to_see() {
        let mut showing = Showing::default();
        let step = vec![GameEventWire::StepChanged(TurnStep::Upkeep)];
        let chat = ServerMsg::Chat { seat: 0, name: "Ann".into(), text: "Hi!".into() };
        let sent = vec![update(1, landed()), update(2, step), update(3, vec![]), update(4, landed()), chat];
        let first = showing.pass(sent, true, 10.0, 1.0);
        assert_eq!(turns(&first), [1]);
        assert!(first.iter().any(|m| matches!(m, ServerMsg::Chat { .. })));
        assert!(turns(&showing.pass(vec![], true, 10.4, 1.0)).is_empty());
        assert_eq!(turns(&showing.pass(vec![], true, 10.6, 1.0)), [2]);
        assert_eq!(turns(&showing.pass(vec![], true, 10.7, 1.0)), [3, 4], "a pass takes no time");
        assert!(!showing.is_behind());
        // Twice as fast, half as long.
        assert_eq!(turns(&showing.pass(vec![update(5, landed()), update(6, landed())], true, 20.0, 2.0)), [5]);
        assert_eq!(turns(&showing.pass(vec![], true, 20.3, 2.0)), [6]);
        // Someone with a seat waits for nothing.
        assert_eq!(turns(&showing.pass(vec![update(7, landed()), update(8, landed())], false, 20.3, 1.0)), [7, 8]);
        assert!(beat(&[], 0, 1) > beat(&landed(), 0, 0), "a spell is read");
    }

    /// Paused, nothing moves but by a step at a time, each to something there is
    /// to see; then on to where the match is by now.
    #[test]
    fn a_watched_match_can_be_paused() {
        let mut showing = Showing::default();
        showing.press(WatchButton::Pause);
        let sent = (1..=9).map(|turn| update(turn, if turn % 3 == 0 { landed() } else { vec![] })).collect();
        assert!(turns(&showing.pass(sent, true, 10.0, 1.0)).is_empty());
        showing.press(WatchButton::Step);
        assert_eq!(turns(&showing.pass(vec![], true, 10.0, 1.0)), [1, 2, 3]);
        assert!(turns(&showing.pass(vec![], true, 99.0, 1.0)).is_empty());
        showing.press(WatchButton::Pause);
        assert_eq!(turns(&showing.pass(vec![], true, 100.0, 1.0)), [4, 5, 6]);
        showing.press(WatchButton::Pause);
        showing.press(WatchButton::CatchUp);
        assert_eq!(turns(&showing.pass(vec![update(10, landed())], true, 100.0, 1.0)), [7, 8, 9, 10]);
        assert_eq!(turns(&showing.pass(vec![update(11, landed())], true, 101.0, 1.0)), [11], "and on as before");

        // A pause doesn't keep a whole match.
        showing.press(WatchButton::Pause);
        let long = (0..MOST as u32 + 3).map(|turn| update(turn, vec![])).collect();
        assert_eq!(turns(&showing.pass(long, true, 102.0, 1.0)), [0, 1, 2]);
    }

    /// The bots play as far as they are watched, and stop where they are when
    /// the watcher leaves.
    #[test]
    fn the_bots_stop_when_the_watcher_leaves() {
        struct Eager;
        impl Bot for Eager {
            fn next_action(&mut self, _: &GameState, _: usize) -> Option<GameAction> {
                Some(GameAction::Concede)
            }
        }
        let state = build_demo_state_seeded(7);
        let pace = WatchPace(Arc::new(AtomicU32::new(2)));
        let mut bot = PacedBot { bot: Box::new(Eager), left: Arc::downgrade(&pace.0) };
        assert!(bot.next_action(&state, 0).is_some() && bot.next_action(&state, 0).is_some());
        let waits = std::thread::spawn(move || bot.next_action(&state, 0).is_none());
        std::thread::sleep(LOOK * 5);
        assert!(!waits.is_finished());
        drop(pace);
        assert!(waits.join().unwrap());
    }
}
