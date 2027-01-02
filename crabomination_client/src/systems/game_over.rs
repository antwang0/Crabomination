//! Centered "Game Over" modal with three follow-up actions:
//!
//! 1. **Rematch** — restart the same match mode + format in-place,
//!    re-using the running Bevy app (no menu transition). For Cube
//!    that re-rolls the random decks; for Modern that re-shuffles the
//!    fixed decklists. After a match on a server, **Play Again** instead,
//!    which goes back to its lobby table.
//! 2. **New Game** — return to the main menu so the user can pick a
//!    different mode / format.
//! 3. **Auto-rematch** (Spectate Bot vs Bot only) — a numeric input
//!    that, when set to N > 0, automatically rematches N times after
//!    each game ends. Useful for soak-testing the bot loop.
//!
//! Modal opens whenever `CurrentView.0.game_over.is_some()`.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use crate::ui_button::{Button, Interaction};

use crate::card::{Card, DeckPile, ExilePile, GraveyardPile, OpponentHandCard, PlayerTargetZone};
use crate::menu::{AppState, MatchFormat, PendingNetMode};
use crate::net_plugin::CurrentView;

#[derive(Component)]
pub struct GameOverModalRoot;

#[derive(Component)]
pub struct RematchButton;

/// "Play Again", back at the table of a match on a server.
#[derive(Component)]
pub struct PlayAgainButton;

#[derive(Component)]
pub struct NewGameButton;

/// "Report a Problem" on the end screen: the same as in the Esc menu.
#[derive(Component)]
pub struct ReportButton;

/// "Watch Replay" on the game-over modal: the game just played, again.
#[derive(Component)]
pub struct WatchReplayButton;

#[derive(Component)]
pub struct WatchReplayLabel;

#[derive(Component)]
pub struct AutoRematchSetButton;

#[derive(Component)]
pub struct AutoRematchInput;

#[derive(Component)]
pub struct AutoRematchInputText;

/// Resource: which format the active match was launched with.
#[derive(Resource, Default, Clone, Copy)]
pub struct ActiveMatchFormat(pub MatchFormat);

/// What kind of match we're running. Drives whether the game-over
/// modal shows the auto-rematch counter (Spectate Bot vs Bot only —
/// auto-replaying a Human-vs-Bot match would yank the player back
/// into a fresh game without their consent).
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ActiveMatchKind {
    #[default]
    HumanVsBot,
    SpectateBotVsBot,
}

/// Pending auto-rematch counter. Each time a game ends, if this is >0,
/// the rematch flow triggers automatically and the counter decrements.
#[derive(Resource, Default)]
pub struct AutoRematchState {
    /// Free-text edit buffer bound to the modal's number input.
    pub draft: String,
    /// Active countdown — "play this many more games before stopping."
    /// Set when the user clicks the "Set" button on the input; consumed
    /// by `apply_auto_rematch_on_game_over`.
    pub remaining: u32,
    /// True while focus is on the number input (typed characters
    /// route to `draft` instead of being consumed by gameplay).
    pub focused: bool,
}

use crate::theme::{
    self, HoverTint, UiFonts, BUTTON_ACCENT_BG, BUTTON_INFO_BG, BUTTON_PRIMARY_BG, FIELD_BG,
    FIELD_BG_FOCUSED, RADIUS_BUTTON, RADIUS_PANEL,
};

/// How the match began, and its state, which has the record of it.
type StartedAs<'w> = (Option<Res<'w, crate::menu::MatchStart>>, Option<Res<'w, crate::menu::LatestSnapshot>>);

#[allow(clippy::too_many_arguments)]
pub fn sync_game_over_modal(
    view: Res<CurrentView>,
    ui_fonts: Res<UiFonts>,
    existing: Query<Entity, With<GameOverModalRoot>>,
    mut play_again: Query<&mut Node, With<PlayAgainButton>>,
    auto: Res<AutoRematchState>,
    kind: Res<ActiveMatchKind>,
    stats: Res<crate::systems::match_stats::MatchStats>,
    swings: Res<crate::systems::win_swings::WinSwings>,
    link: Res<crate::net_plugin::ServerLink>,
    resume: Res<crate::net_plugin::ResumeInfo>,
    series: Option<Res<crate::series::Series>>,
    lesson: Res<crate::lesson::Lesson>,
    (binds, puzzle): (Res<crate::keybinds::Keybinds>, Res<crate::systems::puzzles::PuzzleRun>),
    (run, foe, climb, champion, shared): (
        crate::runs::Here,
        crate::adventure::Here,
        crate::climb::Here,
        crate::champions::Here,
        Option<Res<crate::shared_screen::SharedScreen>>,
    ),
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))] (start, snapshot): StartedAs,
    mut commands: Commands,
) {
    // A replay that comes to the end is at one more moment to look at, and a
    // puzzle has its verdict.
    let seen = view.0.as_ref().filter(|cv| !cv.read_only && puzzle.active.is_none());
    let game_over = seen.and_then(|cv| cv.game_over);
    let Some(winner) = game_over else {
        for e in &existing {
            commands.entity(e).despawn();
        }
        return;
    };
    if !existing.is_empty() {
        // The server says the match is over just after the view that shows it.
        if resume.is_changed() && resume.way_back().is_some() {
            for mut node in &mut play_again {
                node.display = Display::Flex;
            }
        }
        return;
    }
    let Some(cv) = view.0.as_ref() else { return };
    let standing = crate::series::before_this_game(series.as_deref(), &link).map(|before| before.after(winner));
    let (title, subtitle_color, border_color) = outcome_line(cv, winner, shared.is_some());
    // Build a one-line summary of every seat's final life total —
    // surfaced as a sub-subtitle so the player sees "how close" the
    // result was. Format: "You: 1 life — Opp: -3 life" (your seat
    // labeled "You", others by name).
    let life_summary = {
        let parts: Vec<String> = cv
            .players
            .iter()
            .map(|p| {
                let label = if p.seat == cv.your_seat {
                    "You".to_string()
                } else {
                    p.name.clone()
                };
                // Tag eliminated seats explicitly — a seat that decked out or
                // conceded can be at positive life, so "3 life" alone reads as
                // still-alive without this marker.
                let out = if p.eliminated { " (out)" } else { "" };
                format!("{label}: {} life{out}", p.life)
            })
            .collect();
        parts.join(" — ")
    };
    // A pod ranks every seat instead: "2nd  Bot 1 — out on turn 9 ·
    // commander damage", best first.
    let standings = (cv.players.len() > 2).then(|| pod_standings(cv));
    let placing = crate::systems::eliminated::placing_line(cv)
        .filter(|_| cv.players.len() > 2 && winner != Some(cv.your_seat));
    let tf = |size: f32| ui_fonts.tf(size);
    let show_auto_rematch = matches!(*kind, ActiveMatchKind::SpectateBotVsBot);
    // Lines that belong together.
    let lines = || Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        row_gap: Val::Px(6.0),
        ..default()
    };

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(theme::overlay_bg()),
            GameOverModalRoot,
            GlobalZIndex(theme::layer::MODAL)
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::axes(Val::Px(40.0), Val::Px(24.0)),
                    row_gap: Val::Px(20.0),
                    align_items: AlignItems::Center,
                    min_width: Val::Px(440.0),
                    max_height: Val::Percent(100.0),
                    border: UiRect::all(Val::Px(3.0)),
                    border_radius: BorderRadius::all(RADIUS_PANEL),
                    ..default()
                },
                BackgroundColor(theme::panel_bg()),
                BorderColor::all(border_color),
            ))
            .with_children(|p| {
                // In a window too low for all of it the review scrolls, and the
                // buttons stay in sight.
                p.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(14.0),
                        align_items: AlignItems::Center,
                        min_height: Val::Px(0.0),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                    bevy::ui_widgets::ScrollArea,
                ))
                .with_children(|p| {
                    let heading = match &standing {
                        None => "Game Over".to_string(),
                        Some(standing) if standing.winner().is_some() => "Match Over".to_string(),
                        Some(standing) => format!("Game {} Over", standing.played),
                    };
                    p.spawn((Text::new(heading), ui_fonts.title(36.0), TextColor(theme::ACCENT_GOLD)));
                    p.spawn((
                        Text::new(title),
                        tf(22.0),
                        TextColor(subtitle_color),
                    ));
                    if let Some(standing) = &standing {
                        let names: Vec<_> = cv.players.iter().map(|p| p.name.as_str()).collect();
                        let score = crate::series::score(standing, cv.your_seat, &names);
                        p.spawn((Text::new(format!("{score}.")), tf(18.0), TextColor(theme::TEXT_PRIMARY)));
                    }
                    if let Some(line) = placing {
                        p.spawn((Text::new(line), tf(16.0), TextColor(theme::text_body())));
                    }
                    // Life summary line under the title — softer color so
                    // it doesn't compete with the result. A pod gets the
                    // standings instead, one seat a line.
                    match &standings {
                        None => {
                            p.spawn((
                                Text::new(life_summary),
                                tf(14.0),
                                TextColor(theme::text_body()),
                            ));
                        }
                        Some(ranks) => {
                            p.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::FlexStart,
                                row_gap: Val::Px(3.0),
                                ..default()
                            })
                            .with_children(|col| {
                                for (line, you) in ranks {
                                    let color = if *you { theme::ACCENT_GOLD } else { theme::text_body() };
                                    col.spawn((Text::new(line.clone()), tf(14.0), TextColor(color)));
                                }
                            });
                        }
                    }
                    if let Some(kind) = lesson.kind() {
                        crate::lesson::panel::afterword(p, &ui_fonts, &binds, kind, winner == Some(cv.your_seat));
                    } else {
                        // Match stats block: turn count + one line per seat.
                        p.spawn(lines()).with_children(|p| {
                            let line = |text: String| (Text::new(text), tf(13.0), TextColor(theme::text_muted()));
                            p.spawn(line(format!("Turn {}", stats.turns.max(1))));
                            for pl in &cv.players {
                                let label = if pl.seat == cv.your_seat { "You" } else { pl.name.as_str() };
                                p.spawn(line(stats.seat_line(pl.seat, label)));
                            }
                        });
                    }

                    // Post-game review: the win chance over the game, and where it
                    // fell furthest (`win_swings`; a duel with the value net
                    // loaded).
                    if !lesson.is_on() {
                        crate::systems::win_swings::spawn_win_graph(p, &ui_fonts, &swings);
                    }
                    let review = swings.review_lines();
                    if !review.is_empty() && !lesson.is_on() {
                        p.spawn(lines()).with_children(|p| {
                            p.spawn((Text::new("Turning points"), tf(14.0), TextColor(theme::ACCENT_BLUE)));
                            for line in review {
                                p.spawn((Text::new(line), tf(13.0), TextColor(theme::text_body())));
                            }
                        });
                    }
                });

                let watching = cv.your_seat == crabomination::net::SPECTATOR_SEAT;
                let cup = resume.hall.is_some() || link.table.is_some_and(|table| table.tournament);
                let famous = crate::famous::is_on(start.as_deref());
                let goes_on = !watching && standing.is_some_and(|standing| standing.winner().is_none());
                if goes_on && let Some(series) = &series {
                    crate::series::go_on(p, &ui_fonts, series);
                }
                if goes_on && link.remote {
                    p.spawn(crate::ui_kit::note(&ui_fonts, "Your seat is kept for a few minutes."));
                }
                if !goes_on {
                    crate::runs::go_on(p, &ui_fonts, &run);
                    crate::adventure::go_on(p, &ui_fonts, &foe, winner.map(|seat| cv.same_team(seat, cv.your_seat)));
                    crate::climb::go_on(p, &ui_fonts, &climb);
                    crate::champions::go_on(p, &ui_fonts, &champion);
                    p.spawn(crate::ui_kit::row(14.0)).with_children(|r| {
                        use crate::ui_kit::{Look, button};
                        if famous {
                            button(r, &ui_fonts, "Other Decks", Look::Plain, crate::famous::FamousButton { champions: false });
                        }
                        if start.is_some_and(|start| start.is_a_board()) {
                            button(r, &ui_fonts, "Back to the Board", Look::Plain, crate::boards::ToTheBoard);
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        if let Some(look_over) = crate::mistakes::of_this_match(cv, snapshot.as_deref()).filter(|_| !lesson.is_on() && !watching) {
                            button(r, &ui_fonts, "Find Your Mistakes", Look::Plain, look_over);
                        }
                    });
                }
                // Action buttons row: Rematch + New Game. A match on a
                // server can't be dealt again from here, but the table may
                // be there to go back to.
                p.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(14.0),
                    ..default()
                })
                .with_children(|row| {
                    // A floor or a champion is played once, and then there is the next.
                    let once = climb.is_on() || champion.is_on();
                    let shown = if link.remote { resume.way_back().is_some() } else { !goes_on && !once };
                    let mut again = row.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(24.0), Val::Px(11.0)),
                            border_radius: BorderRadius::all(RADIUS_BUTTON),
                            display: if shown { Display::Flex } else { Display::None },
                            ..default()
                        },
                        BackgroundColor(BUTTON_PRIMARY_BG),
                        HoverTint::new(BUTTON_PRIMARY_BG),
                    ));
                    again.with_children(|b| {
                        b.spawn((
                            Text::new(match (link.remote, goes_on) {
                                (true, true) => "Next Game",
                                (true, false) if cup => "Back to the Tournament",
                                (true, false) => "Play Again",
                                (false, _) => "Rematch",
                            }),
                            tf(18.0),
                            TextColor(theme::TEXT_PRIMARY),
                            Pickable::IGNORE,
                        ));
                    });
                    if link.remote {
                        again.insert(PlayAgainButton);
                    } else {
                        again.insert(RematchButton);
                    }
                    let next_lesson = lesson.kind().and_then(|kind| kind.next());
                    if let Some(next) = next_lesson {
                        let button = crate::lesson::list::NextLessonButton(next);
                        let look = crate::ui_kit::Look::Primary;
                        crate::ui_kit::button(row, &ui_fonts, format!("Next Lesson: {}", next.title()), look, button)
                            .insert_if(crate::systems::modal_keys::StartHere, || winner == Some(cv.your_seat));
                    }
                    row.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(24.0), Val::Px(11.0)),
                            border_radius: BorderRadius::all(RADIUS_BUTTON),
                            ..default()
                        },
                        BackgroundColor(BUTTON_INFO_BG),
                        HoverTint::new(BUTTON_INFO_BG),
                        NewGameButton,
                    ))
                    .insert_if(crate::systems::modal_keys::StartHere, || lesson.is_on() && next_lesson.is_none())
                    .with_children(|b| {
                        b.spawn((
                            Text::new(match goes_on {
                                true => "Leave Match",
                                false if link.remote || lesson.is_on() || run.is_a_run() || foe.is_on() || once || famous => "Back to Menu",
                                false => "New Game",
                            }),
                            tf(18.0),
                            TextColor(theme::TEXT_PRIMARY),
                            Pickable::IGNORE,
                        ));
                    });
                    // Between the games of a match it would lose the seat at
                    // the next one: History has the game by then.
                    if !goes_on {
                        row.spawn((
                            Button,
                            Node {
                                padding: UiRect::axes(Val::Px(24.0), Val::Px(11.0)),
                                border_radius: BorderRadius::all(RADIUS_BUTTON),
                                ..default()
                            },
                            BackgroundColor(theme::BUTTON_TERTIARY_BG),
                            HoverTint::new(theme::BUTTON_TERTIARY_BG),
                            WatchReplayButton,
                        ))
                        .with_child((
                            Text::new("Watch Replay"),
                            tf(18.0),
                            TextColor(theme::TEXT_PRIMARY),
                            Pickable::IGNORE,
                            WatchReplayLabel,
                        ));
                    }
                    row.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(24.0), Val::Px(11.0)),
                            border_radius: BorderRadius::all(RADIUS_BUTTON),
                            ..default()
                        },
                        BackgroundColor(theme::BUTTON_TERTIARY_BG),
                        HoverTint::new(theme::BUTTON_TERTIARY_BG),
                        ReportButton,
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new("Report a Problem"),
                            tf(18.0),
                            TextColor(theme::TEXT_PRIMARY),
                            Pickable::IGNORE,
                        ));
                    });
                });

                // Spectate-only: auto-rematch counter.
                if show_auto_rematch {
                    p.spawn((
                        Text::new("Auto-rematch (bot vs bot only)"),
                        tf(13.0),
                        TextColor(theme::text_body()),
                    ));
                    p.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(8.0),
                        ..default()
                    })
                    .with_children(|row| {
                        let bg = if auto.focused { FIELD_BG_FOCUSED } else { FIELD_BG };
                        row.spawn((
                            Button,
                            Node {
                                min_width: Val::Px(80.0),
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
                                border_radius: BorderRadius::all(RADIUS_BUTTON),
                                ..default()
                            },
                            BackgroundColor(bg),
                            AutoRematchInput,
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new(format_auto_input(&auto)),
                                tf(16.0),
                                TextColor(theme::TEXT_PRIMARY),
                                Pickable::IGNORE,
                                AutoRematchInputText,
                            ));
                        });
                        row.spawn((
                            Button,
                            Node {
                                padding: UiRect::axes(Val::Px(16.0), Val::Px(7.0)),
                                border_radius: BorderRadius::all(RADIUS_BUTTON),
                                ..default()
                            },
                            BackgroundColor(BUTTON_ACCENT_BG),
                            HoverTint::new(BUTTON_ACCENT_BG),
                            AutoRematchSetButton,
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new("Set"),
                                tf(14.0),
                                TextColor(theme::TEXT_PRIMARY),
                                Pickable::IGNORE,
                            ));
                        });
                    });
                }
            });
        });
}

/// The result in words, the colour it is said in, and the modal's frame: the
/// viewer's own win or loss, or only who won, to someone who was watching or where
/// `both_sides` look at it.
fn outcome_line(cv: &crabomination::net::ClientView, winner: Option<usize>, both_sides: bool) -> (String, Color, Color) {
    let Some(seat) = winner else {
        return ("Draw.".to_string(), theme::ACCENT_GOLD, theme::ACCENT_GOLD);
    };
    let team: Vec<_> = cv.players.iter().filter(|p| cv.same_team(p.seat, seat)).collect();
    let won = match team.as_slice() {
        [] => format!("Seat {seat} wins."),
        [one] => format!("{} wins.", one.name),
        [several @ .., last] => {
            use crate::systems::game_ui::table_awareness::short_name;
            let several: Vec<_> = several.iter().map(|p| short_name(&p.name)).collect();
            format!("{} and {} win.", several.join(", "), short_name(&last.name))
        }
    };
    if both_sides || crate::systems::watching::is_watching(cv) {
        (won, theme::ACCENT_GOLD, theme::ACCENT_GOLD)
    } else if cv.same_team(seat, cv.your_seat) {
        // CR 810.8a — a teammate's win is yours.
        (format!("Victory! {won}"), theme::text_good(), theme::accent_green())
    } else {
        (format!("Defeat. {won}"), theme::text_danger(), theme::BUTTON_DANGER_BG)
    }
}

/// A pod's final standings, best placing first, one line a seat, flagged
/// when it is the viewer's: "1st  Bot 2 — 31 life", "3rd  You — out on
/// turn 9 · commander damage". No placings between two sides.
pub fn pod_standings(cv: &crabomination::net::ClientView) -> Vec<(String, bool)> {
    use crate::systems::eliminated::{has_places, ordinal, out_detail};
    let mut seats: Vec<&crabomination::net::PlayerView> = cv.players.iter().collect();
    seats.sort_by_key(|p| (p.placement.unwrap_or(usize::MAX), p.seat));
    seats
        .into_iter()
        .map(|p| {
            let you = p.seat == cv.your_seat;
            let name = if you { "You" } else { p.name.as_str() };
            let name = p.role.map_or(name.to_string(), |role| format!("{name}, {}", role.label()));
            let place = p.placement.map(ordinal).unwrap_or_else(|| "—".to_string());
            let how = out_detail(p).unwrap_or_else(|| format!("{} life", p.life));
            (if has_places(cv) { format!("{place}  {name} — {how}") } else { format!("{name} — {how}") }, you)
        })
        .collect()
}

fn format_auto_input(auto: &AutoRematchState) -> String {
    let cursor = if auto.focused { "_" } else { "" };
    if auto.remaining > 0 {
        format!("{}  ({} left){cursor}", auto.draft, auto.remaining)
    } else {
        format!("{}{cursor}", auto.draft)
    }
}

/// Refresh the input's text whenever the buffer / focus / countdown
/// changes.
pub fn refresh_auto_rematch_text(
    auto: Res<AutoRematchState>,
    mut q: Query<&mut Text, With<AutoRematchInputText>>,
) {
    if !auto.is_changed() {
        return;
    }
    for mut t in &mut q {
        t.0 = format_auto_input(&auto);
    }
}

pub fn handle_report_button(
    button_q: Query<&Interaction, (Changed<Interaction>, With<ReportButton>)>,
    mut state: ResMut<crate::systems::report::ReportState>,
) {
    if state.active {
        return;
    }
    if button_q.iter().any(|i| *i == Interaction::Pressed) {
        crate::systems::report::open(&mut state);
    }
}

/// Toggle keyboard focus on the auto-rematch input box.
pub fn handle_auto_rematch_focus(
    mut auto: ResMut<AutoRematchState>,
    input_q: Query<&Interaction, (Changed<Interaction>, With<AutoRematchInput>)>,
    set_q: Query<&Interaction, (Changed<Interaction>, With<AutoRematchSetButton>)>,
    rematch_q: Query<&Interaction, (Changed<Interaction>, With<RematchButton>)>,
    new_q: Query<&Interaction, (Changed<Interaction>, With<NewGameButton>)>,
) {
    if input_q.iter().any(|i| *i == Interaction::Pressed) {
        auto.focused = true;
    }
    // Clicking any other modal control implicitly drops focus.
    let any_other = set_q.iter().chain(rematch_q.iter()).chain(new_q.iter())
        .any(|i| *i == Interaction::Pressed);
    if any_other {
        auto.focused = false;
    }
}

/// Capture digit/backspace input while the auto-rematch input is focused.
pub fn handle_auto_rematch_keys(
    mut auto: ResMut<AutoRematchState>,
    mut events: MessageReader<KeyboardInput>,
) {
    if !auto.focused {
        events.clear();
        return;
    }
    for ev in events.read() {
        if !ev.state.is_pressed() { continue; }
        match &ev.logical_key {
            Key::Backspace => { auto.draft.pop(); }
            Key::Enter => {
                commit_draft(&mut auto);
                auto.focused = false;
            }
            Key::Escape => {
                auto.draft.clear();
                auto.focused = false;
            }
            Key::Character(s) => {
                for ch in s.chars() {
                    if ch.is_ascii_digit() && auto.draft.len() < 4 {
                        auto.draft.push(ch);
                    }
                }
            }
            _ => {}
        }
    }
}

fn commit_draft(auto: &mut AutoRematchState) {
    if let Ok(n) = auto.draft.parse::<u32>() {
        auto.remaining = n;
    }
}

/// "Set" button: parse the current draft into `remaining`. Drops focus.
pub fn handle_auto_rematch_set(
    mut auto: ResMut<AutoRematchState>,
    set_q: Query<&Interaction, (Changed<Interaction>, With<AutoRematchSetButton>)>,
) {
    if set_q.iter().any(|i| *i == Interaction::Pressed) {
        commit_draft(&mut auto);
        auto.focused = false;
    }
}

/// "New Game" button — leaves the in-game scene back to the main
/// menu so the user can pick a different mode/format. Cleanup of
/// HUD entities and Card visuals happens in `OnExit(InGame)`.
pub fn handle_new_game_button(
    button_q: Query<&Interaction, (Changed<Interaction>, With<NewGameButton>)>,
    mut next_state: ResMut<NextState<AppState>>,
    mut pending: ResMut<PendingNetMode>,
    mut auto: ResMut<AutoRematchState>,
) {
    if !button_q.iter().any(|i| *i == Interaction::Pressed) {
        return;
    }
    // Clear any queued auto-rematch — the user wants out.
    auto.remaining = 0;
    auto.draft.clear();
    auto.focused = false;
    // Drop any pending mode from the prior menu visit; the new menu
    // session will populate it fresh on the user's next selection.
    pending.0 = None;
    next_state.set(AppState::Menu);
}

/// "Play Again" button: back to the lobby table this match was started from,
/// where the others' seats are held for them.
pub fn handle_play_again_button(
    button_q: Query<&Interaction, (Changed<Interaction>, With<PlayAgainButton>)>,
    resume: Res<crate::net_plugin::ResumeInfo>,
    fields: Res<crate::menu::MenuFields>,
    mut lobby_server: ResMut<crate::menu::PendingLobbyServer>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    if !button_q.iter().any(|i| *i == Interaction::Pressed) {
        return;
    }
    if let Some(table) = back_to_table(&resume, &fields) {
        lobby_server.0 = Some(table);
        next_state.set(AppState::Lobby);
    }
}

/// "Watch Replay" button: show the game just played again. Closing it goes
/// back to the lobby table, if there is one, and else to the menu.
pub fn handle_watch_replay_button(
    button_q: Query<&Interaction, (Changed<Interaction>, With<WatchReplayButton>)>,
    mut label: Query<&mut Text, With<WatchReplayLabel>>,
    seen: Res<crate::replay::seen::Seen>,
    snapshot: Option<Res<crate::menu::LatestSnapshot>>,
    resume: Res<crate::net_plugin::ResumeInfo>,
    fields: Res<crate::menu::MenuFields>,
    state: Res<State<AppState>>,
    mut opening: ResMut<crate::replay::Opening>,
) {
    if opening.is_changed() {
        let says = match (opening.busy(), opening.failed) {
            (true, _) => "Opening…",
            (false, Some(_)) => "No Replay",
            (false, None) => "Watch Replay",
        };
        label.iter_mut().for_each(|mut text| crate::ui_kit::set_text(&mut text, says));
    }
    if !button_q.iter().any(|i| *i == Interaction::Pressed) {
        return;
    }
    let back = back_to_table(&resume, &fields).map(crate::replay::Back::Table).unwrap_or_default();
    if let Some(game) = crate::replay::seen::this_match(&seen, snapshot.as_deref()) {
        opening.watch(game, back, state.get());
    }
}

/// The way back to the table of the match just played, if it is there.
pub(crate) fn back_to_table(
    resume: &crate::net_plugin::ResumeInfo,
    fields: &crate::menu::MenuFields,
) -> Option<crate::menu::LobbyConnect> {
    Some(crate::menu::LobbyConnect {
        addr: resume.server_addr.clone()?,
        name: crate::menu::sanitize_name(&fields.player_name),
        then: crate::menu::Arrival::PlayAgain(resume.way_back()?.clone()),
        whom: None,
    })
}

/// "Rematch" button: start the same match again (`menu::MatchStart`).
pub fn handle_rematch_button(
    button_q: Query<&Interaction, (Changed<Interaction>, With<RematchButton>)>,
    start: Option<Res<crate::menu::MatchStart>>,
    mut commands: Commands,
    mut pending: ResMut<PendingNetMode>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    if button_q.iter().any(|i| *i == Interaction::Pressed)
        && let Some(start) = start
    {
        start.again(&mut commands, &mut pending, &mut next_state);
    }
}

/// When a game ends and `auto_rematch.remaining > 0`, fire a rematch
/// automatically and decrement the counter.
pub fn apply_auto_rematch_on_game_over(
    view: Res<CurrentView>,
    kind: Res<ActiveMatchKind>,
    start: Option<Res<crate::menu::MatchStart>>,
    mut auto: ResMut<AutoRematchState>,
    mut commands: Commands,
    mut pending: ResMut<PendingNetMode>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    let game_over = view.0.as_ref().and_then(|cv| cv.game_over).is_some();
    if !game_over || *kind != ActiveMatchKind::SpectateBotVsBot || auto.remaining == 0 || pending.0.is_some() {
        return;
    }
    let Some(start) = start else { return };
    auto.remaining -= 1;
    start.again(&mut commands, &mut pending, &mut next_state);
}

/// Back at the menu, a queue of rematches is over. (Not on leaving a match:
/// each rematch leaves one.)
pub fn forget_auto_rematch(mut auto: ResMut<AutoRematchState>) {
    *auto = AutoRematchState::default();
}

/// `OnExit(AppState::InGame)` cleanup so a return-to-menu doesn't
/// leave the HUD floating on top of the menu UI. Despawns every UI
/// node tagged `InGameRoot` (covers the corner panels, the action
/// button row, the quality panel, etc.) and every card: the `Card`s, the
/// deck piles and hidden hands, which aren't tagged as such and used to lie
/// on the table behind the menu. The exile pile outlives a match
/// (`init_shared_assets`) and is hidden until the next one fills it.
/// The game-over modal is included via its own marker.
#[allow(clippy::type_complexity)]
pub fn cleanup_in_game_entities(
    mut commands: Commands,
    in_game_roots: Query<Entity, With<crate::systems::game_ui::InGameRoot>>,
    cards: Query<
        Entity,
        Or<(With<Card>, With<DeckPile>, With<GraveyardPile>, With<OpponentHandCard>, With<PlayerTargetZone>)>,
    >,
    mut exile: Query<&mut Visibility, With<ExilePile>>,
    modals: Query<Entity, With<GameOverModalRoot>>,
) {
    for e in &in_game_roots {
        commands.entity(e).despawn();
    }
    for e in &cards {
        commands.entity(e).despawn();
    }
    for mut pile in &mut exile {
        *pile = Visibility::Hidden;
    }
    for e in &modals {
        commands.entity(e).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A watcher was told "Defeat. Bot 2 wins.", in red: they lost nothing.
    #[test]
    fn the_result_is_only_someones_own_if_they_played() {
        let state = crabomination::demo::build_demo_state_seeded(7);
        let mut cv = crabomination::server::view::project(&state, 0);
        let name = cv.players[1].name.clone();
        assert!(outcome_line(&cv, Some(0), false).0.starts_with("Victory!"));
        assert_eq!(outcome_line(&cv, Some(1), false).0, format!("Defeat. {name} wins."));
        cv.your_seat = crabomination::net::SPECTATOR_SEAT;
        assert_eq!(outcome_line(&cv, Some(1), false), (format!("{name} wins."), theme::ACCENT_GOLD, theme::ACCENT_GOLD));
        assert_eq!(outcome_line(&cv, None, false).0, "Draw.");

        // A teammate's win is the viewer's too (CR 810.8a).
        let pod = crabomination::demo::build_commander_state_seeded(7);
        let mut cv = crabomination::server::view::project(&pod, 0);
        for p in &mut cv.players {
            p.team = p.seat / 2;
        }
        for (p, name) in cv.players.iter_mut().zip(["Ann", "Bob", "Bot 1: Krark (R)", "Bot 2: Gothmog (B)"]) {
            p.name = name.into();
            p.placement = Some(if p.team == 0 { 3 } else { 1 });
        }
        assert_eq!(outcome_line(&cv, Some(1), false).0, "Victory! Ann and Bob win.");
        assert_eq!(outcome_line(&cv, Some(2), false).0, "Defeat. Bot 1 and Bot 2 win.");
        // "You finished 3rd of 4" is no way to say so.
        assert_eq!(crate::systems::eliminated::placing_line(&cv), None);
        assert!(pod_standings(&cv)[0].0.starts_with("Bot 1: Krark (R) — "));
    }

    /// Leaving a match left its decks, hidden hands and graveyards on the
    /// table, behind the menu.
    #[test]
    fn leaving_clears_the_table() {
        let mut app = App::new();
        app.add_systems(Update, cleanup_in_game_entities);
        let world = app.world_mut();
        let gone = [
            world.spawn(Card).id(),
            world.spawn(DeckPile { owner: 0, index: 3 }).id(),
            world.spawn(OpponentHandCard { owner: 1, slot: 0 }).id(),
            world.spawn(GraveyardPile { owner: 0 }).id(),
            world.spawn(PlayerTargetZone(3)).id(),
        ];
        let exile = world.spawn((ExilePile, Visibility::Visible)).id();
        app.update();
        assert!(gone.iter().all(|e| app.world().get_entity(*e).is_err()));
        assert_eq!(app.world().get::<Visibility>(exile), Some(&Visibility::Hidden));
    }
}
