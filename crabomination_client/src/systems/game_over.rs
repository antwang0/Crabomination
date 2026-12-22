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

use std::sync::{Arc, Mutex};

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use crate::ui_button::{Button, Interaction};

use crabomination::server::{
    run_match_full, SnapshotSink, SnapshotSinkState,
};

use crate::card::{Card, DeckPile, ExilePile, GraveyardPile, OpponentHandCard, PlayerTargetZone};
use crate::game::GameLog;
use crate::menu::{AppState, LatestSnapshot, MatchFormat, PendingNetMode};
use crate::net_plugin::{CurrentView, MatchEnded, NetInbox, NetOutbox};

#[derive(Component)]
pub struct GameOverModalRoot;

#[derive(Component)]
pub struct RematchButton;

/// "Play Again", back at the table of a match on a server.
#[derive(Component)]
pub struct PlayAgainButton;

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
        // The server says the match is over just after the view that shows it.
        if resume.is_changed() && resume.again.is_some() {
            for mut node in &mut play_again {
                node.display = Display::Flex;
            }
        }
        return;
    }
    let Some(cv) = view.0.as_ref() else { return };
    let (title, subtitle_color, border_color) = outcome_line(cv, winner);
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

                // Post-game review: where the win chance fell furthest
                // (`win_swings`; a duel with the value net loaded).
                let review = swings.review_lines();
                if !review.is_empty() {
                    p.spawn((
                        Text::new("Turning points"),
                        tf(14.0),
                        TextColor(theme::ACCENT_BLUE),
                        Node { margin: UiRect::top(Val::Px(6.0)), ..default() },
                    ));
                    for line in review {
                        p.spawn((Text::new(line), tf(13.0), TextColor(theme::TEXT_BODY)));
                    }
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
                    let shown = !link.remote || resume.again.is_some();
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
                            Text::new(if link.remote { "Play Again" } else { "Rematch" }),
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
                            Text::new(if link.remote { "Back to Menu" } else { "New Game" }),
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

/// The result in words, the colour it is said in, and the modal's frame: the
/// viewer's own win or loss, or only who won, to someone who was watching.
fn outcome_line(cv: &crabomination::net::ClientView, winner: Option<usize>) -> (String, Color, Color) {
    let Some(seat) = winner else {
        return ("Draw.".to_string(), theme::ACCENT_GOLD, theme::ACCENT_GOLD);
    };
    let name = cv
        .players
        .iter()
        .find(|p| p.seat == seat)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| format!("Seat {seat}"));
    if crate::systems::watching::is_watching(cv) {
        (format!("{name} wins."), theme::ACCENT_GOLD, theme::ACCENT_GOLD)
    } else if seat == cv.your_seat {
        (format!("Victory! {name} wins."), theme::TEXT_GOOD, theme::ACCENT_GREEN)
    } else {
        (format!("Defeat. {name} wins."), theme::TEXT_DANGER, theme::BUTTON_DANGER_BG)
    }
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
    if let (Some(addr), Some(token)) = (&resume.server_addr, &resume.again) {
        lobby_server.0 = Some(crate::menu::LobbyConnect {
            addr: addr.clone(),
            name: crate::menu::sanitize_name(&fields.player_name),
            then: crate::menu::Arrival::PlayAgain(token.clone()),
        });
        next_state.set(AppState::Lobby);
    }
}

/// "Rematch" button — restart the same mode + format in place. Same
/// rebuild logic also fires when the auto-rematch counter is non-zero.
#[allow(clippy::too_many_arguments)]
pub fn handle_rematch_button(
    button_q: Query<&Interaction, (Changed<Interaction>, With<RematchButton>)>,
    modal_q: Query<Entity, With<GameOverModalRoot>>,
    cards_q: Query<Entity, With<Card>>,
    view: ResMut<CurrentView>,
    ended: ResMut<MatchEnded>,
    log: ResMut<GameLog>,
    format: Res<ActiveMatchFormat>,
    kind: Res<ActiveMatchKind>,
    audit: Res<crate::audit::AuditTarget>,
    menu_fields: Option<Res<crate::menu::MenuFields>>,
    rematch_deck: Option<Res<crate::menu::RematchDeck>>,
    commands: Commands,
) {
    if !button_q.iter().any(|i| *i == Interaction::Pressed) {
        return;
    }
    rematch_in_place(
        commands, modal_q, cards_q, view, ended, log, *format, *kind, audit, menu_fields, rematch_deck,
    );
}

/// When a game ends and `auto_rematch.remaining > 0`, fire a rematch
/// automatically and decrement the counter.
#[allow(clippy::too_many_arguments)]
pub fn apply_auto_rematch_on_game_over(
    view: ResMut<CurrentView>,
    modal_q: Query<Entity, With<GameOverModalRoot>>,
    cards_q: Query<Entity, With<Card>>,
    ended: ResMut<MatchEnded>,
    log: ResMut<GameLog>,
    format: Res<ActiveMatchFormat>,
    kind: Res<ActiveMatchKind>,
    audit: Res<crate::audit::AuditTarget>,
    menu_fields: Option<Res<crate::menu::MenuFields>>,
    rematch_deck: Option<Res<crate::menu::RematchDeck>>,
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
    rematch_in_place(
        commands, modal_q, cards_q, view, ended, log, *format, *kind, audit, menu_fields, rematch_deck,
    );
}

#[allow(clippy::too_many_arguments)]
fn rematch_in_place(
    mut commands: Commands,
    modal_q: Query<Entity, With<GameOverModalRoot>>,
    cards_q: Query<Entity, With<Card>>,
    mut view: ResMut<CurrentView>,
    mut ended: ResMut<MatchEnded>,
    mut log: ResMut<GameLog>,
    format: ActiveMatchFormat,
    kind: ActiveMatchKind,
    audit: Res<crate::audit::AuditTarget>,
    menu_fields: Option<Res<crate::menu::MenuFields>>,
    rematch_deck: Option<Res<crate::menu::RematchDeck>>,
) {
    for e in &modal_q {
        commands.entity(e).despawn();
    }
    for e in &cards_q {
        commands.entity(e).despawn();
    }

    view.0 = None;
    ended.0 = None;
    log.entries.clear();
    log.push("Rematch — fresh deal");

    use crabomination::server::{seat_pair, ClientChannel};
    let (server_seat, ClientChannel { tx, rx }) = seat_pair();
    let sink: SnapshotSink = Arc::new(Mutex::new(SnapshotSinkState::default()));
    let sink_for_match = Arc::clone(&sink);
    let chosen = format.0;
    // Audit-mode rematch reuses the same target card so the user
    // can re-attempt the same setup without re-picking from the
    // catalog.
    let human_name = menu_fields
        .as_ref()
        .map(|f| f.player_name.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Player".to_string());
    let (pod_size, pod_decks) = menu_fields
        .as_ref()
        .map_or((4, Default::default()), |f| (f.pod_size, f.pod_decks.clone()));
    // Audit-mode rematch reuses the same target card so the user
    // can re-attempt the same setup without re-picking from the
    // catalog. Otherwise the rematch deals the deck the match started
    // with — an imported list, a Commander pod of the chosen size — the
    // same way the menu did.
    let audit_state = audit.0.as_deref().and_then(crate::audit::build_audit_state);
    match kind {
        ActiveMatchKind::HumanVsBot => {
            let state = match audit_state {
                Some(mut state) => {
                    crate::menu::name_seats(&mut state, &human_name, "Bot");
                    state
                }
                None => crate::menu::build_local_match_state(
                    chosen,
                    rematch_deck.and_then(|d| d.0.clone()),
                    pod_size,
                    pod_decks,
                    &human_name,
                ),
            };
            // One occupant per seat: a Commander pod brings up to four.
            crate::menu::honest_for(chosen, &state);
            crate::scryfall::want_match_art(&state);
            let occupants = crate::menu::local_occupants(server_seat, &state, chosen.is_limited());
            crate::menu::spawn_match_thread(move || {
                run_match_full(state, occupants, vec![], Some(sink_for_match));
            });
        }
        ActiveMatchKind::SpectateBotVsBot => {
            let mut state = audit_state.unwrap_or_else(|| chosen.build_state_for_restart());
            for (i, p) in state.players.iter_mut().enumerate() {
                p.name = format!("Bot {}", i + 1);
            }
            crate::scryfall::want_match_art(&state);
            let pace = crate::systems::watching::WatchPace::default();
            let occupants = pace.bots(state.players.len());
            commands.insert_resource(pace);
            crate::menu::spawn_match_thread(move || {
                run_match_full(state, occupants, vec![server_seat], Some(sink_for_match));
            });
        }
    }
    commands.insert_resource(NetOutbox::new(tx));
    commands.insert_resource(NetInbox(Mutex::new(rx)));
    commands.insert_resource(LatestSnapshot(sink));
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
    mut auto: ResMut<AutoRematchState>,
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
    // Reset auto-rematch state; a fresh InGame session shouldn't
    // inherit a queue from a previous one.
    *auto = AutoRematchState::default();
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
        assert!(outcome_line(&cv, Some(0)).0.starts_with("Victory!"));
        assert_eq!(outcome_line(&cv, Some(1)).0, format!("Defeat. {name} wins."));
        cv.your_seat = crabomination::net::SPECTATOR_SEAT;
        assert_eq!(outcome_line(&cv, Some(1)), (format!("{name} wins."), theme::ACCENT_GOLD, theme::ACCENT_GOLD));
        assert_eq!(outcome_line(&cv, None).0, "Draw.");
    }

    /// Leaving a match left its decks, hidden hands and graveyards on the
    /// table, behind the menu.
    #[test]
    fn leaving_clears_the_table() {
        let mut app = App::new();
        app.init_resource::<AutoRematchState>().add_systems(Update, cleanup_in_game_entities);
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
