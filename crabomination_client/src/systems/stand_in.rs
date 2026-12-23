//! A player who lost the connection, as the rest of the table sees it: a panel
//! that counts down to their concession, with the vote for a bot to play for
//! them meanwhile (`crabomination::server::stand_in`), and a chip beside their
//! name while they are away or a bot has their seat.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use crabomination::net::{Absence, AbsentSeat, ClientMsg, ClientView};

use crate::net_plugin::{CurrentView, MatchEnded, NetOutbox, ServerLink};
use crate::systems::game_ui::table_awareness::seat_label;
use crate::systems::takeback::Takeback;
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::{Button, Interaction};

/// Who is away ([`crabomination::net::ServerMsg::Absent`]), and when we heard.
#[derive(Default)]
pub struct Away {
    seats: Vec<AbsentSeat>,
    at: f64,
}

impl Away {
    pub fn heard(seats: Vec<AbsentSeat>, now: f64) -> Self {
        Self { seats, at: now }
    }

    /// Whether `seat`'s player is away, and who plays for them.
    pub fn is_away(&self, seat: usize) -> Option<&Absence> {
        self.seats.iter().find(|s| s.seat == seat).map(|s| &s.absence)
    }

    /// What the panel says of each player nobody plays for.
    fn waited_for(&self, cv: &ClientView, now: f64) -> Vec<Waiting> {
        let left = |seconds: u32| (self.at + seconds as f64 - now).max(0.0).ceil() as u32;
        let waiting = |s: &AbsentSeat| {
            let Absence::Gone { seconds, votes, needed, bot_in } = &s.absence else { return None };
            let name = seat_label(&cv.players, cv.your_seat, s.seat);
            let next = match bot_in {
                Some(seconds) => format!("A bot takes over in {} s.", left(*seconds)),
                None if votes.is_empty() => format!("They concede in {} s.", left(*seconds)),
                None => format!("They concede in {} s. {} of {needed} votes.", left(*seconds), votes.len()),
            };
            let playing = cv.players.iter().any(|p| p.seat == cv.your_seat && !p.eliminated);
            Some(Waiting {
                seat: s.seat,
                line: format!("{name} lost the connection. {next}"),
                voted: playing.then(|| votes.contains(&cv.your_seat)),
            })
        };
        self.seats.iter().filter_map(waiting).collect()
    }
}

/// A line of the panel.
#[derive(Debug, PartialEq)]
struct Waiting {
    seat: usize,
    line: String,
    /// Whether we want a bot for them; `None` if we have no say.
    voted: Option<bool>,
}

/// A window (in UI pixels) without room for the panel in the middle, between
/// the steps of the turn and the other players' rows: it gets what there is.
const NARROW: f32 = 1300.0;
const BESIDE: UiRect = UiRect { left: Val::Px(155.0), right: Val::Px(440.0), top: Val::ZERO, bottom: Val::ZERO };

#[derive(Component)]
pub struct AwayPanel;

#[derive(Component)]
pub struct AwayLine(usize);

/// Ask for a bot to play for `seat`, or no longer do.
#[derive(Component)]
pub struct VoteButton {
    seat: usize,
    yes: bool,
}

/// Keep the panel up while someone is waited for, and count down.
#[allow(clippy::too_many_arguments)]
pub fn sync_away_panel(
    mut commands: Commands,
    link: Res<ServerLink>,
    view: Res<CurrentView>,
    ended: Res<MatchEnded>,
    takeback: Res<Takeback>,
    time: Res<Time>,
    fonts: Res<UiFonts>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Option<Res<UiScale>>,
    panel: Query<Entity, With<AwayPanel>>,
    mut lines: Query<(&AwayLine, &mut Text)>,
    mut shown: Local<(Vec<(usize, Option<bool>)>, bool)>,
) {
    let over = link.lost || ended.0.is_some();
    let waiting = match view.0.as_ref().filter(|_| !over) {
        Some(cv) => link.away.waited_for(cv, time.elapsed_secs_f64()),
        None => Vec::new(),
    };
    let width = windows.single().map_or(f32::MAX, |w| w.width() / scale.map_or(1.0, |s| s.0));
    let show = (waiting.iter().map(|w| (w.seat, w.voted)).collect(), width < NARROW);
    if panel.is_empty() != waiting.is_empty() || *shown != show {
        *shown = show;
        panel.iter().for_each(|e| commands.entity(e).despawn());
        if !waiting.is_empty() {
            // Under "Ana is thinking", and the take-back banner if that is up.
            let top = if takeback.asked.is_some() { 130.0 } else { 98.0 };
            spawn_panel(&mut commands, &fonts, &waiting, top, shown.1);
        }
        return;
    }
    for (line, mut text) in &mut lines {
        if let Some(w) = waiting.iter().find(|w| w.seat == line.0)
            && text.0 != w.line
        {
            text.0.clone_from(&w.line);
        }
    }
}

fn spawn_panel(commands: &mut Commands, fonts: &UiFonts, waiting: &[Waiting], top: f32, narrow: bool) {
    let column = Node {
        position_type: PositionType::Absolute,
        top: Val::Px(top),
        width: Val::Percent(100.0),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        row_gap: Val::Px(4.0),
        padding: if narrow { BESIDE } else { UiRect::ZERO },
        ..default()
    };
    let root = (AwayPanel, crate::systems::game_ui::InGameRoot, Pickable::IGNORE);
    commands.spawn((column, root, GlobalZIndex(theme::layer::BANNER_URGENT))).with_children(|column| {
        for w in waiting {
            let bar = Node {
                column_gap: Val::Px(10.0),
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                border_radius: BorderRadius::all(Val::Px(6.0)),
                ..default()
            };
            column.spawn((bar, BackgroundColor(theme::hud_bg()))).with_children(|bar| {
                let line = (Text::new(&w.line), AwayLine(w.seat), Pickable::IGNORE);
                let node = Node { max_width: if narrow { Val::Px(270.0) } else { Val::Auto }, ..default() };
                bar.spawn((line, node, fonts.tf(15.0), TextColor(theme::TEXT_INFO)));
                let Some(voted) = w.voted else { return };
                let (label, bg) = if voted {
                    ("Wait for Them", theme::BUTTON_NEUTRAL_BG)
                } else {
                    ("Let a Bot Play", theme::BUTTON_PRIMARY_BG)
                };
                let node = Node {
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                    border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                    flex_shrink: 0.0,
                    ..default()
                };
                let vote = VoteButton { seat: w.seat, yes: !voted };
                bar.spawn((Button, vote, node, BackgroundColor(bg), HoverTint::new(bg))).with_children(|b| {
                    b.spawn((Text::new(label), fonts.tf(14.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE));
                });
            });
        }
    });
}

/// The panel's buttons. The server's answer is what changes them.
pub fn vote_for_a_bot(buttons: Query<(&Interaction, &VoteButton), Changed<Interaction>>, outbox: Option<Res<NetOutbox>>) {
    let Some(outbox) = outbox else { return };
    for (_, vote) in buttons.iter().filter(|(i, _)| **i == Interaction::Pressed) {
        outbox.submit_msg(ClientMsg::VoteForBot { seat: vote.seat, yes: vote.yes });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(you: usize) -> ClientView {
        let players = ["Ann", "Bob", "Cid"].into_iter().enumerate().map(|(i, name)| crabomination::player::Player::new(i, name));
        let state = crabomination::game::GameState::new(players.collect());
        let mut cv = crabomination::server::project(&state, you);
        cv.your_seat = you;
        cv
    }

    fn bob(votes: &[usize], bot_in: Option<u32>) -> Away {
        let absence = Absence::Gone { seconds: 60, votes: votes.to_vec(), needed: 2, bot_in };
        Away::heard(vec![AbsentSeat { seat: 1, absence }], 100.0)
    }

    /// The panel says how long there is, who wants a bot, and what we can do
    /// about it.
    #[test]
    fn the_panel_counts_down_and_asks_for_a_vote() {
        let line = |away: &Away, cv: &ClientView, now: f64| {
            let mut waiting = away.waited_for(cv, now);
            assert_eq!(waiting.len(), 1);
            let w = waiting.remove(0);
            assert_eq!(w.seat, 1);
            (w.line, w.voted)
        };
        let ann = table(0);
        let said = |text: &str, voted| (format!("Bob lost the connection. {text}"), voted);
        assert_eq!(line(&bob(&[], None), &ann, 112.5), said("They concede in 48 s.", Some(false)));
        let one = bob(&[0], None);
        assert_eq!(line(&one, &ann, 100.0), said("They concede in 60 s. 1 of 2 votes.", Some(true)));
        assert_eq!(line(&one, &table(2), 200.0), said("They concede in 0 s. 1 of 2 votes.", Some(false)));
        assert_eq!(line(&bob(&[0, 2], Some(7)), &ann, 101.0), said("A bot takes over in 6 s.", Some(true)));

        // Out of the game or only watching, we have no say.
        let mut out = table(0);
        out.players[0].eliminated = true;
        assert_eq!(line(&one, &out, 100.0).1, None);
        let mut watching = table(0);
        watching.your_seat = crabomination::net::SPECTATOR_SEAT;
        assert_eq!(line(&one, &watching, 100.0).1, None);

        // Once a bot plays, only their row says so.
        let away = Away::heard(vec![AbsentSeat { seat: 1, absence: Absence::Bot }], 100.0);
        assert_eq!(away.waited_for(&ann, 100.0), []);
        assert_eq!(away.is_away(1), Some(&Absence::Bot));
        assert_eq!(away.is_away(0), None);
    }

    /// The button sends the vote, and offers to take it back once it counts.
    #[test]
    fn the_button_votes() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<MatchEnded>()
            .init_resource::<Takeback>()
            .insert_resource(UiFonts { sans: Handle::default(), fallbacks: Vec::new() })
            .insert_resource(CurrentView(Some(table(0))))
            .init_resource::<ServerLink>()
            .insert_resource(NetOutbox::new(tx))
            .add_systems(Update, (sync_away_panel, vote_for_a_bot).chain());
        app.world_mut().resource_mut::<ServerLink>().away = bob(&[], None);
        let press = |app: &mut App| {
            app.update();
            let mut buttons = app.world_mut().query::<(&mut Interaction, &VoteButton)>();
            *buttons.single_mut(app.world_mut()).unwrap().0 = Interaction::Pressed;
            app.update();
            rx.try_iter().next()
        };
        assert!(matches!(press(&mut app), Some(ClientMsg::VoteForBot { seat: 1, yes: true })));
        app.world_mut().resource_mut::<ServerLink>().away = bob(&[0], None);
        assert!(matches!(press(&mut app), Some(ClientMsg::VoteForBot { seat: 1, yes: false })));

        app.world_mut().resource_mut::<ServerLink>().away = Away::default();
        app.update();
        app.update();
        assert!(app.world_mut().query::<&AwayPanel>().iter(app.world()).next().is_none(), "they are back");
    }
}
