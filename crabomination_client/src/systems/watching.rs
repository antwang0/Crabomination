//! Someone watching a match instead of playing in it: a lobby's Watch, or the
//! menu's Watch Bots Play.
//!
//! They have no seat ([`SPECTATOR_SEAT`]), so nothing on the screen may ask
//! them to act or call a player "You". What is for players only goes (the turn
//! buttons, the prompt, Surrender and Take-backs in the Esc menu), and the
//! left column says "Watching" with a way out. It was a banner across the top
//! of the window, over the pod's turn order.
//!
//! A match of bots alone is also slowed to a pace that can be followed
//! ([`WatchPace`]): they answer in milliseconds, and a 22-turn duel was over
//! in nine seconds.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use bevy::prelude::*;
use crabomination::game::{GameAction, GameState, TurnStep};
use crabomination::net::{ClientView, SPECTATOR_SEAT};
use crabomination::server::{Bot, HeuristicBot, SeatOccupant};

use crate::net_plugin::CurrentView;
use crate::systems::animate::AnimationSpeed;
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::Button;

/// Whether `cv` is only watched: nobody at the table is its viewer, or it is
/// a replay (`crate::replay`), seen from the side of someone who was.
pub fn is_watching(cv: &ClientView) -> bool {
    cv.your_seat == SPECTATOR_SEAT || cv.read_only
}

/// A node only for someone in the match, shown unless they are watching.
#[derive(Component)]
pub struct PlayersOnly;

/// What the left column shows a watcher where a player has the turn buttons.
#[derive(Component)]
pub struct WatchPanel;

/// Fill the left column's place for [`WatchPanel`], hidden until a view says
/// this is a watcher (`card::framing::hud_rects` keeps the table clear of it).
pub fn spawn_watch_panel(column: &mut ChildSpawnerCommands, ui_fonts: &UiFonts) {
    column
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                padding: UiRect::all(Val::Px(6.0)),
                min_width: Val::Px(150.0),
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
            p.spawn((
                Node {
                    padding: UiRect::all(Val::Px(8.0)),
                    border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                    ..default()
                },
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

/// The speed of the match of bots being watched, the Settings menu's own (the
/// bits of an `f32`). The bots have the other end, and stop playing once this
/// is dropped with the rest of the match.
#[derive(Resource)]
pub struct WatchPace(Arc<AtomicU32>);

impl Default for WatchPace {
    fn default() -> Self {
        WatchPace(Arc::new(AtomicU32::new(1.0_f32.to_bits())))
    }
}

impl WatchPace {
    /// A bot for each of `seats` seats, playing at this pace.
    pub fn bots(&self, seats: usize) -> Vec<SeatOccupant> {
        let seat = || PacedBot { bot: Box::new(HeuristicBot::new()), speed: Arc::downgrade(&self.0) };
        (0..seats).map(|_| SeatOccupant::Bot(Box::new(seat()))).collect()
    }
}

/// Follow the speed slider, in the middle of a match too.
pub fn sync_watch_pace(speed: Res<AnimationSpeed>, pace: Option<Res<WatchPace>>) {
    if let Some(pace) = pace {
        pace.0.store(speed.0.to_bits(), Ordering::Relaxed);
    }
}

struct PacedBot {
    bot: Box<dyn Bot>,
    speed: Weak<AtomicU32>,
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

impl Bot for PacedBot {
    fn next_action(&mut self, state: &GameState, seat: usize) -> Option<GameAction> {
        // What the bot spends deciding is part of the wait.
        let since = Instant::now();
        let action = self.bot.next_action(state, seat)?;
        let beat = beat(&action, state);
        loop {
            // The watcher is gone, and the match with them.
            let speed = f32::from_bits(self.speed.upgrade()?.load(Ordering::Relaxed));
            let left = beat.div_f32(speed.max(0.01)).saturating_sub(since.elapsed());
            if left.is_zero() {
                return Some(action);
            }
            std::thread::sleep(left.min(LOOK));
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
        let mut bot = PacedBot { bot: Box::new(Eager), speed: Arc::downgrade(&pace.0) };
        pace.0.store(10.0_f32.to_bits(), Ordering::Relaxed);
        let start = Instant::now();
        assert!(bot.next_action(&state, 0).is_some());
        assert!(start.elapsed() >= ACT / 10, "{:?}", start.elapsed());
        drop(pace);
        assert!(bot.next_action(&state, 0).is_none());
    }
}
