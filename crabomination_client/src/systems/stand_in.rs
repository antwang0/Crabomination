//! A player who lost the connection, or is connected and does nothing, as the
//! rest of the table sees it: a panel that counts down to their concession, with
//! the vote for a bot to play for them meanwhile
//! (`crabomination::server::stand_in`), and a chip beside their name while they
//! are away or a bot has their seat. The player who does nothing is asked
//! whether they are there, and has a button to take their seat back.
//!
//! Whoever has yet to come back to a game that was put aside (`crate::asides`)
//! is waited for without a countdown, and can be sent the invite.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use crabomination::net::{Absence, AbsentSeat, ClientMsg, ClientView, NO_HURRY};

use crate::net_plugin::{CurrentView, MatchEnded, NetOutbox, ServerLink};
use crate::systems::game_ui::table_awareness::seat_label;
use crate::systems::thinking::waiting_on;
use crate::systems::top_banners::{NARROW, Question, spawn_questions};
use crate::systems::watching::is_watching;
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;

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

    /// What the panel says of each player nobody plays for, and of a bot that
    /// plays for us.
    fn waited_for(&self, cv: &ClientView, now: f64) -> Vec<Waiting> {
        let left = |seconds: u32| (self.at + seconds as f64 - now).max(0.0).ceil() as u32;
        let playing = cv.players.iter().any(|p| p.seat == cv.your_seat && !p.eliminated);
        let waiting = |s: &AbsentSeat| {
            let ours = s.seat == cv.your_seat;
            let name = seat_label(&cv.players, cv.your_seat, s.seat);
            let soon = |seconds: &u32| format!("A bot takes over in {} s.", left(*seconds));
            let count = |votes: &[usize], needed: usize| match votes.len() {
                0 => String::new(),
                n => format!(" {n} of {needed} votes."),
            };
            let (line, votes) = match &s.absence {
                Absence::Bot if ours => ("A bot is playing for you.".to_string(), None),
                Absence::Bot => return None,
                Absence::Gone { seconds: NO_HURRY, votes, needed, bot_in } => {
                    let next = bot_in.as_ref().map(|s| format!(" {}", soon(s)));
                    let next = next.unwrap_or_else(|| count(votes, *needed));
                    (format!("{name} isn't back at the game yet.{next}"), Some(votes))
                }
                Absence::Gone { seconds, votes, needed, bot_in } => {
                    let next = match bot_in {
                        Some(seconds) => soon(seconds),
                        None => format!("They concede in {} s.{}", left(*seconds), count(votes, *needed)),
                    };
                    (format!("{name} lost the connection. {next}"), Some(votes))
                }
                Absence::Idle { bot_in: Some(seconds), .. } if ours => {
                    (format!("Are you still there? {}", soon(seconds)), None)
                }
                Absence::Idle { .. } if ours => ("Are you still there? The others are waiting for you.".into(), None),
                Absence::Idle { votes, needed, bot_in } => {
                    let next = bot_in.as_ref().map(|s| format!(" {}", soon(s)));
                    let next = next.unwrap_or_else(|| count(votes, *needed));
                    (format!("{name} hasn't done anything for a while.{next}"), Some(votes))
                }
            };
            let vote = |votes: &Vec<usize>| Does::Vote { seat: s.seat, yes: !votes.contains(&cv.your_seat) };
            let invite = matches!(s.absence, Absence::Gone { seconds: NO_HURRY, .. }).then_some(Does::Invite);
            let does = if ours { Some(Does::Play) } else { votes.filter(|_| playing).map(vote) };
            Some(Waiting { seat: s.seat, line, does: invite.filter(|_| playing).into_iter().chain(does).collect() })
        };
        self.seats.iter().filter_map(waiting).collect()
    }
}

/// A line of the panel.
#[derive(Debug, PartialEq)]
struct Waiting {
    seat: usize,
    line: String,
    /// What we can do about it.
    does: Vec<Does>,
}

/// What a button of the panel does.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Does {
    /// Ask for a bot to play for `seat`, or no longer do.
    Vote { seat: usize, yes: bool },
    /// Say that we are here, or take our seat back from the bot.
    Play,
    /// Copy the invite that brings them back.
    Invite,
}

#[derive(Component)]
pub struct AwayPanel;

#[derive(Component)]
pub struct AwayLine(usize);

/// Keep the panel up while someone is waited for, and count down.
#[allow(clippy::too_many_arguments)]
pub fn sync_away_panel(
    mut commands: Commands,
    link: Res<ServerLink>,
    view: Res<CurrentView>,
    ended: Res<MatchEnded>,
    time: Res<Time>,
    fonts: Res<UiFonts>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Option<Res<UiScale>>,
    panel: Query<Entity, With<AwayPanel>>,
    mut lines: Query<(&AwayLine, &mut Text)>,
    mut shown: Local<(Vec<(usize, Vec<Does>)>, bool)>,
) {
    let over = link.lost || ended.0.is_some();
    let waiting = match view.0.as_ref().filter(|_| !over) {
        Some(cv) => link.away.waited_for(cv, time.elapsed_secs_f64()),
        None => Vec::new(),
    };
    let width = windows.single().map_or(f32::MAX, |w| w.width() / scale.map_or(1.0, |s| s.0));
    let show = (waiting.iter().map(|w| (w.seat, w.does.clone())).collect(), width < NARROW);
    if panel.is_empty() != waiting.is_empty() || *shown != show {
        *shown = show;
        panel.iter().for_each(|e| commands.entity(e).despawn());
        let question = |w: Waiting| {
            let button = |does: Does| match does {
                Does::Vote { yes: false, .. } => ("Wait for Them", theme::BUTTON_NEUTRAL_BG, does),
                Does::Vote { yes: true, .. } => ("Let a Bot Play", theme::BUTTON_PRIMARY_BG, does),
                Does::Play => ("Play On", theme::BUTTON_PRIMARY_BG, does),
                Does::Invite => ("Copy Invite", theme::BUTTON_PRIMARY_BG, does),
            };
            Question { text: w.line, line: AwayLine(w.seat), buttons: w.does.into_iter().map(button).collect() }
        };
        spawn_questions(&mut commands, &fonts, AwayPanel, shown.1, waiting.into_iter().map(question).collect());
        return;
    }
    for (line, mut text) in &mut lines {
        if let Some(w) = waiting.iter().find(|w| w.seat == line.0) {
            crate::ui_kit::set_text(&mut text, &w.line);
        }
    }
}

/// The panel's buttons. The server's answer is what changes them.
pub fn vote_for_a_bot(buttons: Query<(&Interaction, &Does), Changed<Interaction>>, outbox: Option<Res<NetOutbox>>) {
    let Some(outbox) = outbox else { return };
    for (_, does) in buttons.iter().filter(|(i, _)| **i == Interaction::Pressed) {
        outbox.submit_msg(match *does {
            Does::Vote { seat, yes } => ClientMsg::VoteForBot { seat, yes },
            Does::Play => ClientMsg::Here,
            Does::Invite => continue,
        });
    }
}

/// "Copy Invite", which has a player's client take their own seat again
/// (`crate::asides::Asides::join`).
pub fn copy_invite(
    buttons: Query<(&Interaction, &Does), Changed<Interaction>>,
    link: Res<ServerLink>,
    resume: Res<crate::net_plugin::ResumeInfo>,
    hosting: Res<crate::online::Hosting>,
    mut clipboard: ResMut<bevy::clipboard::Clipboard>,
    mut log: ResMut<crate::game::GameLog>,
) {
    if !buttons.iter().any(|(i, does)| *i == Interaction::Pressed && *does == Does::Invite) {
        return;
    }
    let (Some(code), Some(server)) = (&link.code, &resume.server_addr) else { return };
    let (invite, _) = crate::online::invite_to(server, code, hosting.router().as_ref());
    let said = match clipboard.set_text(invite.clone()) {
        Ok(()) => format!("The invite is copied: {invite}. With it they join as always, and have their seat back."),
        Err(_) => format!("Send them this invite: {invite}"),
    };
    log.push_colored(said, theme::TEXT_INFO);
}

/// How often the server is told that we are at the computer, thinking. It asks
/// the others whether they want a bot after `server::stand_in::IDLE_AFTER`.
const HERE_EVERY: f64 = 15.0;

/// Bevy system: while the game waits for us, a key, a click or the mouse moving
/// says that we are here. A bot that plays for us is sent away by the button or
/// a move of our own, not by a nudge of the mouse.
#[allow(clippy::too_many_arguments)]
pub fn say_we_are_here(
    view: Res<CurrentView>,
    link: Res<ServerLink>,
    outbox: Option<Res<NetOutbox>>,
    time: Res<Time<Real>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    mut moved: MessageReader<CursorMoved>,
    mut said: Local<Option<f64>>,
) {
    let stirred = moved.read().count() > 0
        || keyboard.get_just_pressed().len() > 0
        || mouse.get_just_pressed().len() > 0
        || touches.any_just_pressed();
    let (Some(cv), Some(outbox)) = (&view.0, outbox) else { return };
    let asked = link.remote && !link.lost && link.speaks(12) && !is_watching(cv) && cv.game_over.is_none();
    let someone = || (0..cv.players.len()).any(|seat| seat != cv.your_seat && link.has_player(seat));
    if !stirred || !asked || waiting_on(cv).is_some() || !someone() {
        return;
    }
    let every = match link.away.is_away(cv.your_seat) {
        Some(Absence::Idle { .. }) => 1.0,
        Some(_) => return,
        None => HERE_EVERY,
    };
    let now = time.elapsed_secs_f64();
    if said.is_none_or(|at| now >= at + every) {
        *said = Some(now);
        outbox.submit_msg(ClientMsg::Here);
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
            let voted = w.does.first().map(|does| match *does {
                Does::Vote { seat: 1, yes } => !yes,
                other => panic!("{other:?}"),
            });
            (w.line, voted)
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

        // Nobody counts down to someone who comes back another day.
        let absence = Absence::Gone { seconds: NO_HURRY, votes: vec![], needed: 2, bot_in: None };
        let aside = Away::heard(vec![AbsentSeat { seat: 1, absence }], 100.0);
        let waits = aside.waited_for(&ann, 200.0).remove(0);
        let does = vec![Does::Invite, Does::Vote { seat: 1, yes: true }];
        assert_eq!(waits, Waiting { seat: 1, line: "Bob isn't back at the game yet.".into(), does });
        assert_eq!(aside.waited_for(&out, 200.0).remove(0).does, []);

        // Once a bot plays, only their row says so.
        let away = Away::heard(vec![AbsentSeat { seat: 1, absence: Absence::Bot }], 100.0);
        assert_eq!(away.waited_for(&ann, 100.0), []);
        assert_eq!(away.is_away(1), Some(&Absence::Bot));
        assert_eq!(away.is_away(0), None);
    }

    /// Someone who is connected and does nothing: the others may have a bot,
    /// and they are asked themselves, before and after it sits down.
    #[test]
    fn someone_who_does_nothing_is_asked() {
        let idle = |votes: &[usize], bot_in| {
            let absence = Absence::Idle { votes: votes.to_vec(), needed: 2, bot_in };
            Away::heard(vec![AbsentSeat { seat: 1, absence }], 100.0)
        };
        let says = |away: &Away, you: usize| away.waited_for(&table(you), 101.0).pop().map(|w| (w.line, w.does.first().copied()));
        let vote = |yes| Some(Does::Vote { seat: 1, yes });
        let line = |rest: &str| format!("Bob hasn't done anything for a while.{rest}");
        assert_eq!(says(&idle(&[], None), 0), Some((line(""), vote(true))));
        assert_eq!(says(&idle(&[0], None), 0), Some((line(" 1 of 2 votes."), vote(false))));
        assert_eq!(says(&idle(&[0, 2], Some(6)), 2), Some((line(" A bot takes over in 5 s."), vote(false))));
        let ours = |text: &str| Some((text.to_string(), Some(Does::Play)));
        assert_eq!(says(&idle(&[], None), 1), ours("Are you still there? The others are waiting for you."));
        assert_eq!(says(&idle(&[0, 2], Some(6)), 1), ours("Are you still there? A bot takes over in 5 s."));
        let bot = Away::heard(vec![AbsentSeat { seat: 1, absence: Absence::Bot }], 100.0);
        assert_eq!(says(&bot, 1), ours("A bot is playing for you."));
    }

    /// The button sends the vote, and offers to take it back once it counts.
    #[test]
    fn the_button_votes() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<MatchEnded>()
            .insert_resource(UiFonts::default())
            .insert_resource(CurrentView(Some(table(0))))
            .init_resource::<ServerLink>()
            .insert_resource(NetOutbox::new(tx))
            .add_systems(Update, (sync_away_panel, vote_for_a_bot).chain());
        app.world_mut().resource_mut::<ServerLink>().away = bob(&[], None);
        let press = |app: &mut App| {
            app.update();
            let mut buttons = app.world_mut().query::<(&mut Interaction, &Does)>();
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
