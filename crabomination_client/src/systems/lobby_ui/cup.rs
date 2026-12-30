//! A tournament on screen (`crabomination::net::EventInfo`): how everyone stands,
//! who plays whom in this round, with the duels to watch, and when the next one
//! begins.

use bevy::platform::time::Instant;
use bevy::prelude::*;

use crabomination::net::{EventInfo, EventPairing, EventPlace, LobbyFormat, LobbyInfo};

use super::Act;
use super::screen::{Seat, seats};
use crate::net_plugin::LobbyState;
use crate::theme::{self, UiFonts};
use crate::ui_kit::{self as ui, Look, all_of, button, column, note, row, text};

/// The tournament being played at this table.
pub(super) fn on(info: &LobbyInfo) -> Option<&EventInfo> {
    info.event.as_ref().filter(|event| !event.over)
}

/// Whether this is the table of a tournament's match, between two of its games.
pub(super) fn duel(info: &LobbyInfo) -> bool {
    info.settings.tournament && info.series.is_some()
}

/// Whether all duels of the round are over, and there is another round.
pub(super) fn between(event: &EventInfo) -> bool {
    !event.over && event.pairings.iter().all(|p| p.done)
}

/// "Round 2 of 3", as a panel's title.
pub(super) fn round_title(event: &EventInfo) -> String {
    format!("Round {} of {}", event.round, event.rounds)
}

/// "2–1", or "2–0–1" with a draw.
fn record(place: &EventPlace) -> String {
    let draws = if place.drawn > 0 { format!("–{}", place.drawn) } else { String::new() };
    format!("{}–{}{draws}", place.won, place.lost)
}

/// A name cut off where the column ends.
fn name_in(r: &mut ChildSpawnerCommands, f: &UiFonts, name: &str, size: f32, color: Color, align: JustifyContent) {
    let node = Node {
        flex_grow: 1.0,
        flex_basis: Val::Px(0.0),
        min_width: Val::ZERO,
        overflow: Overflow::clip(),
        justify_content: align,
        ..default()
    };
    r.spawn(node).with_child((text(f, name, size, color), TextLayout::no_wrap()));
}

fn cell(r: &mut ChildSpawnerCommands, f: &UiFonts, what: String, width: f32, color: Color) {
    let node = Node { width: Val::Px(width), flex_shrink: 0.0, justify_content: JustifyContent::FlexEnd, ..default() };
    r.spawn(node).with_child((text(f, what, 15.0, color), TextLayout::no_wrap()));
}

const POINTS_W: f32 = 52.0;
const RECORD_W: f32 = 64.0;
const OPPONENTS_W: f32 = 82.0;

/// Everyone, from the first place to the last.
pub(super) fn standings(p: &mut ChildSpawnerCommands, f: &UiFonts, event: &EventInfo, info: &LobbyInfo, me: usize) {
    if event.over {
        let first: Vec<&str> = event.places.iter().filter(|p| p.place == 1).map(|p| event.names[p.seat].as_str()).collect();
        let (mine, all) = (event.places.iter().any(|p| p.place == 1 && p.seat == me), all_of(&first));
        p.spawn(text(f, match (mine, first.len()) {
            (true, 1) => "You win the tournament!".into(),
            (_, 1) => format!("{all} wins the tournament."),
            _ => format!("{all} share the first place."),
        }, 18.0, theme::ACCENT_GOLD));
    }
    let head = |r: &mut ChildSpawnerCommands, what: &str, width: f32| {
        let node = Node { width: Val::Px(width), flex_shrink: 0.0, justify_content: JustifyContent::FlexEnd, ..default() };
        r.spawn(node).with_child((note(f, what), TextLayout::no_wrap()));
    };
    p.spawn(Node { padding: UiRect::horizontal(Val::Px(12.0)), ..row(12.0) }).with_children(|r| {
        r.spawn(Node { flex_grow: 1.0, ..default() });
        head(r, "Points", POINTS_W);
        head(r, "Matches", RECORD_W);
        head(r, "Opponents", OPPONENTS_W);
    });
    let there = seats(info, me);
    for place in &event.places {
        let seat = place.seat;
        let node = Node {
            padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
            min_height: Val::Px(36.0),
            border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
            ..row(12.0)
        };
        p.spawn((node, BackgroundColor(theme::PANEL_BG_RAISED))).with_children(|r| {
            let color = if place.place == 1 { theme::ACCENT_GOLD } else { theme::text_muted() };
            r.spawn(Node { width: Val::Px(20.0), flex_shrink: 0.0, ..default() }).with_child(text(f, place.place.to_string(), 16.0, color));
            name_in(r, f, &event.names[seat], 15.0, theme::TEXT_PRIMARY, JustifyContent::FlexStart);
            if !event.over {
                let playing = event.pairings.iter().any(|p| !p.done && p.seats.contains(&seat));
                match there.get(seat) {
                    _ if playing => ui::tag(r, f, "Playing", theme::chip_status()),
                    Some(Seat::Held(_)) => ui::tag(r, f, "Away", theme::chip_ward()),
                    Some(Seat::Player { .. }) if between(event) && event.ready.get(seat) == Some(&true) => {
                        ui::tag(r, f, "Ready", theme::chip_resource());
                    }
                    _ => {}
                }
            }
            if matches!(there.get(seat), Some(Seat::Bot(_))) && !event.over && !event.names[seat].starts_with("Bot") {
                ui::tag(r, f, "Bot", theme::chip_ward());
            }
            if seat == me && !event.over {
                ui::tag(r, f, "You", theme::chip_lock());
            }
            cell(r, f, place.points.to_string(), POINTS_W, theme::TEXT_PRIMARY);
            cell(r, f, record(place), RECORD_W, theme::text_body());
            cell(r, f, format!("{}%", place.opponents), OPPONENTS_W, theme::text_muted());
        });
    }
    p.spawn(note(f, "Three points for a match won, one for a draw. Of players with as many points, the one whose opponents did better is ahead."));
}

/// The duels of the round.
pub(super) fn round(p: &mut ChildSpawnerCommands, f: &UiFonts, event: &EventInfo, me: usize) {
    for pairing in &event.pairings {
        let EventPairing { seats, wins, done, match_id } = pairing;
        let node = Node {
            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
            border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
            ..column(4.0)
        };
        p.spawn((node, BackgroundColor(theme::PANEL_BG_RAISED))).with_children(|c| {
            c.spawn(row(10.0)).with_children(|r| {
                let color = |side: usize| match done {
                    true if wins[side] > wins[1 - side] => theme::ACCENT_GOLD,
                    true => theme::text_muted(),
                    false => theme::TEXT_PRIMARY,
                };
                let name = |side: usize| if seats[side] == me { "You" } else { event.names[seats[side]].as_str() };
                name_in(r, f, name(0), 15.0, color(0), JustifyContent::FlexEnd);
                let score = if *done || wins != &[0, 0] { format!("{} : {}", wins[0], wins[1]) } else { "vs".into() };
                r.spawn((text(f, score, 15.0, theme::text_body()), Node { flex_shrink: 0.0, ..default() }));
                name_in(r, f, name(1), 15.0, color(1), JustifyContent::FlexStart);
            });
            if let Some(match_id) = match_id.filter(|_| !seats.contains(&me)) {
                c.spawn(Node { justify_content: JustifyContent::Center, ..row(8.0) }).with_children(|r| {
                    button(r, f, "Watch", Look::Plain, Act::Watch(match_id));
                });
            } else if !done {
                c.spawn(Node { justify_content: JustifyContent::Center, ..row(8.0) })
                    .with_child(note(f, if seats.contains(&me) { "Your match" } else { "Between two games" }));
            }
        });
    }
}

/// What everyone waits for.
pub(super) fn waits_for(event: &EventInfo, info: &LobbyInfo, me: usize) -> String {
    let next = event.round + 1;
    if !between(event) {
        let playing = event.pairings.iter().filter(|p| !p.done);
        let names: Vec<String> = playing.map(|p| p.seats.map(|s| event.names[s].as_str()).join(" and ")).collect();
        return match &names[..] {
            [one] => format!("{one} are still playing."),
            all => format!("{} matches are still being played.", all.len()),
        };
    }
    let people = seats(info, me).into_iter().filter(|s| matches!(s, Seat::Player { .. } | Seat::Held(_))).count();
    match event.ready.get(me) {
        _ if people <= 1 => format!("Round {next} begins when you are ready."),
        Some(true) => format!("Round {next} begins once the others are ready too."),
        _ => format!("Round {next} begins once everyone is ready."),
    }
}

/// Says when the next round begins, whoever is ready.
#[derive(Component)]
pub(super) struct RoundClock;

pub(super) fn round_clock(f: &UiFonts) -> impl Bundle {
    (text(f, "", 15.0, theme::ACCENT_ORANGE), Node { display: Display::None, flex_shrink: 0.0, ..default() }, RoundClock)
}

pub(super) fn show_clock(lobby: Res<LobbyState>, mut clocks: Query<(&mut Text, &mut Node), With<RoundClock>>) {
    let left = lobby.round_due.map(|due| due.saturating_duration_since(Instant::now()).as_secs_f32().ceil() as u32);
    for (mut text, mut node) in &mut clocks {
        let display = if left.is_some() { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        if let Some(left) = left {
            ui::set_text(&mut text, format!("In {}:{:02} at the latest", left / 60, left % 60));
        }
    }
}

/// What it is, as a rule for those at the table.
pub(super) fn rule(format: LobbyFormat, draft: bool) -> &'static str {
    match format {
        LobbyFormat::Sealed => "A tournament: everyone builds one deck, and plays three rounds with it.",
        _ if draft => "A tournament: one draft, then three rounds with the deck you made.",
        _ => "A tournament: three rounds, each against someone else, with one deck throughout.",
    }
}

/// [`rule`] for the host, who can turn it on.
pub(super) const ABOUT: &str = "Three rounds of matches for two, with standings. Bots fill the open seats.";

/// How many can be in one.
pub(super) const SIZES: [u8; 3] = [4, 6, 8];

#[cfg(test)]
mod tests {
    use super::*;

    fn event(done: [bool; 2]) -> EventInfo {
        let pairing = |seats, done| EventPairing { seats, wins: [u8::from(done), 0], done, match_id: None };
        let place = |seat| EventPlace { seat, place: seat as u8 + 1, points: 0, won: 0, lost: 0, drawn: 0, opponents: 33 };
        EventInfo {
            round: 1,
            rounds: 3,
            names: ["Ann", "Bob", "Bot 1", "Bot 2"].map(String::from).to_vec(),
            pairings: vec![pairing([0, 2], done[0]), pairing([1, 3], done[1])],
            places: (0..4).map(place).collect(),
            ready: vec![false; 4],
            next_in: None,
            over: false,
        }
    }

    #[test]
    fn it_says_what_everyone_waits_for() {
        let mut info = super::super::screen::tests::lobby(&["Ann", "Bob"], &[2, 3], 4);
        info.settings.tournament = true;
        assert_eq!(waits_for(&event([true, false]), &info, 0), "Bob and Bot 2 are still playing.");
        let mut next = event([true, true]);
        assert!(between(&next));
        assert_eq!(waits_for(&next, &info, 0), "Round 2 begins once everyone is ready.");
        next.ready[0] = true;
        assert_eq!(waits_for(&next, &info, 0), "Round 2 begins once the others are ready too.");
        let alone = super::super::screen::tests::lobby(&["Ann"], &[1, 2, 3], 4);
        assert_eq!(waits_for(&event([true, true]), &alone, 0), "Round 2 begins when you are ready.");
        let place = EventPlace { seat: 0, place: 1, points: 7, won: 2, lost: 0, drawn: 1, opponents: 50 };
        assert_eq!((record(&place), record(&EventPlace { drawn: 0, ..place })), ("2–0–1".into(), "2–0".into()));
    }
}
