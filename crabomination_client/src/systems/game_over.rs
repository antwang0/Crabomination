//! Centered "Game Over" modal with three follow-up actions:
//!
//! 1. **Rematch** — restart the same match in-place, re-using the running
//!    Bevy app (no menu transition): your imported or drafted deck again,
//!    fresh random decks for Cube, the same puzzle ("Try Again"). Left out
//!    where this client can't deal the match (a lobby's, a LAN game's, a
//!    loaded state's).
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

use crate::card::Card;
use crate::game::GameLog;
use crate::menu::{AppState, MatchFormat, PendingNetMode};
use crate::net_plugin::{CurrentView, MatchEnded};
use crate::systems::match_reset::MatchState;

#[derive(Component)]
pub struct GameOverModalRoot;

#[derive(Component)]
pub struct RematchButton;

#[derive(Component)]
pub struct NewGameButton;

/// "Export State" on the game-over modal — opens the same annotated export
/// prompt as the mid-game X key.
#[derive(Component)]
pub struct ExportStateButton;

#[derive(Component)]
pub struct AutoRematchSetButton;

#[derive(Component)]
pub struct AutoRematchInput;

#[derive(Component)]
pub struct AutoRematchInputText;

/// Resource: which format the active match was launched with. Used by
/// the rematch flow to start an equivalent fresh match without
/// asking the user to revisit the menu.
#[derive(Resource, Default, Clone, Copy)]
pub struct ActiveMatchFormat(pub MatchFormat);

/// What kind of match we're running: whether and how the game-over modal
/// deals a rematch, and whether the match history keeps the result. The
/// auto-rematch counter shows for Spectate Bot vs Bot only — auto-replaying
/// a Human-vs-Bot match would yank the player back into a fresh game without
/// their consent.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ActiveMatchKind {
    #[default]
    HumanVsBot,
    SpectateBotVsBot,
    /// A lobby's match, or a LAN game hosted here: it takes the other
    /// players to start another.
    Remote,
    /// Puzzle `.0` of `server::blunder::items()`.
    Puzzle(usize),
    /// A loaded debug state or the layout harness's fixture.
    Restored,
}

impl ActiveMatchKind {
    /// The Rematch button's label; `None` where there is no rematch to deal.
    pub fn rematch_label(self) -> Option<&'static str> {
        match self {
            ActiveMatchKind::HumanVsBot | ActiveMatchKind::SpectateBotVsBot => Some("Rematch"),
            ActiveMatchKind::Puzzle(_) => Some("Try Again"),
            ActiveMatchKind::Remote | ActiveMatchKind::Restored => None,
        }
    }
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

/// What a match lays on the table: its cards, an opponent's face-down hand
/// and the decks (neither is a [`Card`], and both stayed on the table for the
/// next match), and each seat's pile and target marker.
type OnTable = Or<(
    With<Card>,
    With<crate::card::OpponentHandCard>,
    With<crate::card::DeckPile>,
    With<crate::card::GraveyardPile>,
    With<crate::card::PlayerTargetZone>,
)>;

/// The result line and its text and border colours, tinted so the player
/// feels the result before they read it. A teammate's win is yours too
/// (CR 810.8a); a spectator won and lost nothing.
fn verdict(cv: &crabomination::net::ClientView, winner: Option<usize>) -> (String, Color, Color) {
    let Some(seat) = winner else {
        return ("Draw.".to_string(), theme::ACCENT_GOLD, theme::ACCENT_GOLD);
    };
    let winner = cv.players.iter().find(|p| p.seat == seat);
    let name = winner.map_or_else(|| format!("Seat {seat}"), |p| p.name.clone());
    if !cv.players.iter().any(|p| p.seat == cv.your_seat) {
        return (format!("{name} wins."), theme::ACCENT_GOLD, theme::ACCENT_GOLD);
    }
    if seat == cv.your_seat {
        (format!("Victory! {name} wins."), theme::TEXT_GOOD, theme::ACCENT_GREEN)
    } else if winner.is_some_and(|w| !crate::systems::legal_target_filter::is_opponent(cv, w)) {
        ("Victory! Your team wins.".to_string(), theme::TEXT_GOOD, theme::ACCENT_GREEN)
    } else {
        (format!("Defeat. {name} wins."), theme::TEXT_DANGER, theme::BUTTON_DANGER_BG)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn sync_game_over_modal(
    view: Res<CurrentView>,
    ui_fonts: Res<UiFonts>,
    existing: Query<Entity, With<GameOverModalRoot>>,
    auto: Res<AutoRematchState>,
    kind: Res<ActiveMatchKind>,
    stats: Res<crate::systems::match_stats::MatchStats>,
    swings: Res<crate::systems::win_swings::WinSwings>,
    mut commands: Commands,
) {
    let game_over = view.0.as_ref().and_then(|cv| cv.game_over);
    let Some(winner) = game_over else {
        for e in &existing {
            commands.entity(e).despawn();
        }
        return;
    };
    if !existing.is_empty() {
        return;
    }
    let Some(cv) = view.0.as_ref() else { return };
    let (title, subtitle_color, border_color) = verdict(cv, winner);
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
            BackgroundColor(theme::OVERLAY_BG),
            GameOverModalRoot,
            GlobalZIndex(theme::layer::MODAL)
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(40.0)),
                    row_gap: Val::Px(20.0),
                    align_items: AlignItems::Center,
                    min_width: Val::Px(440.0),
                    border: UiRect::all(Val::Px(3.0)),
                    border_radius: BorderRadius::all(RADIUS_PANEL),
                    ..default()
                },
                BackgroundColor(theme::PANEL_BG),
                BorderColor::all(border_color),
            ))
            .with_children(|p| {
                p.spawn((
                    Text::new("Game Over"),
                    tf(36.0),
                    TextColor(theme::ACCENT_GOLD),
                ));
                p.spawn((
                    Text::new(title),
                    tf(22.0),
                    TextColor(subtitle_color),
                ));
                if let Some(line) = placing {
                    p.spawn((Text::new(line), tf(16.0), TextColor(theme::TEXT_BODY)));
                }
                // Life summary line under the title — softer color so
                // it doesn't compete with the result. A pod gets the
                // standings instead, one seat a line.
                match &standings {
                    None => {
                        p.spawn((
                            Text::new(life_summary),
                            tf(14.0),
                            TextColor(theme::TEXT_BODY),
                        ));
                    }
                    Some(lines) => {
                        p.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::FlexStart,
                            row_gap: Val::Px(3.0),
                            ..default()
                        })
                        .with_children(|col| {
                            for (line, you) in lines {
                                let color = if *you { theme::ACCENT_GOLD } else { theme::TEXT_BODY };
                                col.spawn((Text::new(line.clone()), tf(14.0), TextColor(color)));
                            }
                        });
                    }
                }
                // Match stats block: turn count + one line per seat.
                p.spawn((
                    Text::new(format!("Turn {}", stats.turns.max(1))),
                    tf(13.0),
                    TextColor(theme::TEXT_MUTED),
                ));
                for pl in &cv.players {
                    let label = if pl.seat == cv.your_seat { "You" } else { pl.name.as_str() };
                    p.spawn((
                        Text::new(stats.seat_line(pl.seat, label)),
                        tf(13.0),
                        TextColor(theme::TEXT_MUTED),
                    ));
                }

                // Post-game review: the win chance over the game, and where it
                // fell furthest (`win_swings`; a duel with the value net
                // loaded).
                if !swings.0.is_empty() {
                    p.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(8.0),
                        ..default()
                    })
                    .with_children(|p| {
                        crate::systems::win_swings::spawn_win_graph(p, &ui_fonts, &swings);
                        let review = swings.review_lines();
                        if !review.is_empty() {
                            p.spawn((
                                Text::new("Turning points"),
                                tf(14.0),
                                TextColor(theme::ACCENT_BLUE),
                                Node { margin: UiRect::top(Val::Px(6.0)), ..default() },
                            ));
                        }
                        for line in review {
                            p.spawn((Text::new(line), tf(13.0), TextColor(theme::TEXT_BODY)));
                        }
                    });
                }

                // Action buttons row: Rematch + New Game.
                p.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(14.0),
                    ..default()
                })
                .with_children(|row| {
                    if let Some(label) = kind.rematch_label() {
                        row.spawn((
                            Button,
                            Node {
                                padding: UiRect::axes(Val::Px(24.0), Val::Px(11.0)),
                                border_radius: BorderRadius::all(RADIUS_BUTTON),
                                ..default()
                            },
                            BackgroundColor(BUTTON_PRIMARY_BG),
                            HoverTint::new(BUTTON_PRIMARY_BG),
                            RematchButton,
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new(label),
                                tf(18.0),
                                TextColor(theme::TEXT_PRIMARY),
                                Pickable::IGNORE,
                            ));
                        });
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
                    .with_children(|b| {
                        b.spawn((
                            Text::new("New Game"),
                            tf(18.0),
                            TextColor(theme::TEXT_PRIMARY),
                            Pickable::IGNORE,
                        ));
                    });
                    // Export the final state — game over is exactly when a
                    // player wants to file a bug or archive the game, and
                    // the mid-game X-key flow was never offered here.
                    row.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(24.0), Val::Px(11.0)),
                            border_radius: BorderRadius::all(RADIUS_BUTTON),
                            ..default()
                        },
                        BackgroundColor(theme::BUTTON_TERTIARY_BG),
                        HoverTint::new(theme::BUTTON_TERTIARY_BG),
                        ExportStateButton,
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new("Export State"),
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
                        TextColor(theme::TEXT_BODY),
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

/// A pod's final standings, best placing first, one line a seat, flagged
/// when it is the viewer's: "1st  Bot 2 — 31 life", "3rd  You — out on
/// turn 9 · commander damage".
pub fn pod_standings(cv: &crabomination::net::ClientView) -> Vec<(String, bool)> {
    use crate::systems::eliminated::{ordinal, out_detail};
    let mut seats: Vec<&crabomination::net::PlayerView> = cv.players.iter().collect();
    seats.sort_by_key(|p| (p.placement.unwrap_or(usize::MAX), p.seat));
    seats
        .into_iter()
        .map(|p| {
            let you = p.seat == cv.your_seat;
            let name = if you { "You" } else { p.name.as_str() };
            let place = p.placement.map(ordinal).unwrap_or_else(|| "—".to_string());
            let how = out_detail(p).unwrap_or_else(|| format!("{} life", p.life));
            (format!("{place}  {name} — {how}"), you)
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

/// Open the annotated export prompt from the game-over modal — same flow
/// as the mid-game X key.
pub fn handle_export_state_button(
    button_q: Query<&Interaction, (Changed<Interaction>, With<ExportStateButton>)>,
    mut state: ResMut<crate::systems::export_prompt::ExportPromptState>,
) {
    if state.active {
        return;
    }
    if button_q.iter().any(|i| *i == Interaction::Pressed) {
        crate::systems::export_prompt::open_export_prompt(&mut state);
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

/// "Rematch" button — deal the same match again in place. Same
/// rebuild logic also fires when the auto-rematch counter is non-zero.
#[allow(clippy::too_many_arguments)]
pub fn handle_rematch_button(
    button_q: Query<&Interaction, (Changed<Interaction>, With<RematchButton>)>,
    modal_q: Query<Entity, With<GameOverModalRoot>>,
    table_q: Query<Entity, OnTable>,
    view: ResMut<CurrentView>,
    ended: ResMut<MatchEnded>,
    log: ResMut<GameLog>,
    format: Res<ActiveMatchFormat>,
    kind: Res<ActiveMatchKind>,
    match_state: MatchState,
    commands: Commands,
) {
    if !button_q.iter().any(|i| *i == Interaction::Pressed) {
        return;
    }
    rematch_in_place(commands, modal_q, table_q, view, ended, log, *format, *kind, match_state);
}

/// When a game ends and `auto_rematch.remaining > 0`, fire a rematch
/// automatically and decrement the counter.
#[allow(clippy::too_many_arguments)]
pub fn apply_auto_rematch_on_game_over(
    view: ResMut<CurrentView>,
    modal_q: Query<Entity, With<GameOverModalRoot>>,
    table_q: Query<Entity, OnTable>,
    ended: ResMut<MatchEnded>,
    log: ResMut<GameLog>,
    format: Res<ActiveMatchFormat>,
    kind: Res<ActiveMatchKind>,
    match_state: MatchState,
    mut auto: ResMut<AutoRematchState>,
    commands: Commands,
) {
    // Read game_over off the same `ResMut<CurrentView>` we'll write
    // through; taking a separate `Res<CurrentView>` here panics Bevy
    // with B0002 (`Res + ResMut` of the same resource in one system).
    let game_over = view.0.as_ref().and_then(|cv| cv.game_over).is_some();
    if !game_over { return; }
    if !matches!(*kind, ActiveMatchKind::SpectateBotVsBot) { return; }
    if auto.remaining == 0 { return; }
    auto.remaining -= 1;
    rematch_in_place(commands, modal_q, table_q, view, ended, log, *format, *kind, match_state);
}

#[allow(clippy::too_many_arguments)]
fn rematch_in_place(
    mut commands: Commands,
    modal_q: Query<Entity, With<GameOverModalRoot>>,
    table_q: Query<Entity, OnTable>,
    mut view: ResMut<CurrentView>,
    mut ended: ResMut<MatchEnded>,
    mut log: ResMut<GameLog>,
    format: ActiveMatchFormat,
    kind: ActiveMatchKind,
    mut match_state: MatchState,
) {
    for e in &modal_q {
        commands.entity(e).despawn();
    }
    for e in &table_q {
        commands.entity(e).despawn();
    }

    view.0 = None;
    ended.0 = None;
    log.entries.clear();
    log.push("Rematch — fresh deal");

    match_state.reset();
    commands.queue(move |world: &mut World| crate::menu::restart_match(world, kind, format.0));
}

/// `OnExit(AppState::InGame)` cleanup so a return-to-menu doesn't
/// leave the HUD floating on top of the menu UI. Despawns every UI
/// node tagged `InGameRoot` (covers the corner panels, the action
/// button row, the quality panel, etc.) plus everything lying [`OnTable`].
/// The game-over modal is included via its own marker.
pub fn cleanup_in_game_entities(
    mut commands: Commands,
    in_game_roots: Query<Entity, With<crate::systems::game_ui::InGameRoot>>,
    table: Query<Entity, OnTable>,
    modals: Query<Entity, With<GameOverModalRoot>>,
    mut auto: ResMut<AutoRematchState>,
) {
    for e in &in_game_roots {
        commands.entity(e).despawn();
    }
    for e in &table {
        commands.entity(e).despawn();
    }
    for e in &modals {
        commands.entity(e).despawn();
    }
    // Reset auto-rematch state; a fresh InGame session shouldn't
    // inherit a queue from a previous one.
    *auto = AutoRematchState::default();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A spectator saw "Defeat." whoever won, and so did a winner's teammate.
    #[test]
    fn the_verdict_is_the_viewers() {
        let state = crabomination::demo::build_commander_state_seeded(7);
        let mut cv = crabomination::server::view::project(&state, 0);
        let line = |cv: &crabomination::net::ClientView, winner| verdict(cv, winner).0;
        let name = cv.players[1].name.clone();
        assert!(line(&cv, Some(0)).starts_with("Victory!"));
        assert_eq!(line(&cv, Some(1)), format!("Defeat. {name} wins."));
        assert_eq!(line(&cv, None), "Draw.");
        for p in &mut cv.players {
            p.team = p.seat / 2;
        }
        assert_eq!(line(&cv, Some(1)), "Victory! Your team wins.");
        assert!(line(&cv, Some(2)).starts_with("Defeat."));
        cv.your_seat = crabomination::net::SPECTATOR_SEAT;
        assert_eq!(line(&cv, Some(1)), format!("{name} wins."));
    }
}
