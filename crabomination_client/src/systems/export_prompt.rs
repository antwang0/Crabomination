//! "Describe the bug" prompt that appears after the user hits the
//! Esc menu's Export State button (or `X`). While active it captures keyboard
//! input so the user can type a message; pressing Enter writes the
//! `<turn>-<step>-<unix>.json` file via [`crate::debug_export`], pressing
//! Escape cancels.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;

use crate::debug_export;
use crate::game::GameLog;
use crate::net_plugin::CurrentView;
use crate::theme::{self, UiFonts};

/// Drives the export prompt's lifecycle. `active` toggles the modal;
/// `message` accumulates typed characters.
#[derive(Resource, Default)]
pub struct ExportPromptState {
    pub active: bool,
    pub message: String,
    /// Opened since the prompt last read the keyboard.
    fresh: bool,
}

/// Root entity of the prompt's UI tree. Despawned in
/// [`teardown_export_prompt`] when the prompt closes.
#[derive(Component)]
#[require(crate::systems::game_ui::InGameRoot)]
pub struct ExportPromptRoot;

/// Marks the text node that displays the live message buffer plus a
/// trailing cursor.
#[derive(Component)]
pub struct ExportPromptText;

/// Open the prompt. Public so the HUD's input handler can call it on
/// button click / `X` keypress.
pub fn open_export_prompt(state: &mut ExportPromptState) {
    state.active = true;
    state.fresh = true;
    state.message.clear();
}

const MAX_MESSAGE_LEN: usize = 240;

/// Capture keyboard input and either save (Enter) or cancel (Escape) the
/// prompt. Runs every frame while `ExportPromptState.active` is true; the
/// caller's input handlers should bail out early in that same frame to
/// avoid double-binding (typing "x" mid-message must not re-open the
/// prompt, etc.).
pub fn handle_export_prompt_input(
    mut state: ResMut<ExportPromptState>,
    mut events: MessageReader<KeyboardInput>,
    view: Res<CurrentView>,
    snapshot: Option<Res<crate::menu::LatestSnapshot>>,
    mut log: ResMut<GameLog>,
    keys: Res<ButtonInput<KeyCode>>,
    mut clipboard: ResMut<bevy::clipboard::Clipboard>,
) {
    if !state.active {
        // Drain otherwise-stale events so the next session starts clean.
        events.clear();
        return;
    }
    if std::mem::take(&mut state.fresh) {
        // The key that opened it: the message started with an "x".
        events.clear();
        return;
    }
    for ev in events.read() {
        if !ev.state.is_pressed() {
            continue;
        }
        match &ev.logical_key {
            Key::Escape => {
                state.active = false;
                state.message.clear();
                log.push("Export cancelled");
                return;
            }
            Key::Enter => {
                let Some(cv) = view.0.as_ref() else {
                    log.push("Export failed: no game state to capture");
                    state.active = false;
                    return;
                };
                let sink = snapshot.as_ref().map(|s| s.read()).unwrap_or_default();
                // Both fidelity levels are derived on demand from the shared
                // state Arc here at export time, rather than being serialized
                // on every accepted action.
                let snapshot_capture = sink.snapshot();
                let full_state = sink.full_state();
                let had_snapshot = snapshot_capture.is_some();
                let had_full = full_state.is_some();
                match debug_export::export_full(cv, &state.message, snapshot_capture, full_state) {
                    Ok(path) => {
                        let suffix = match (had_full, had_snapshot) {
                            (true, _) => " (full GameState + snapshot)",
                            (false, true) => " (snapshot only)",
                            _ => " (view only)",
                        };
                        log.push(format!("Exported state → {}{suffix}", path.display()));
                    }
                    Err(e) => log.push(format!("Export failed: {e}")),
                }
                state.active = false;
                state.message.clear();
                return;
            }
            Key::Backspace => {
                state.message.pop();
            }
            Key::Space if state.message.len() < MAX_MESSAGE_LEN => {
                state.message.push(' ');
            }
            Key::Character(s) => {
                let ctrl = keys.pressed(KeyCode::ControlLeft)
                    || keys.pressed(KeyCode::ControlRight);
                if ctrl {
                    // Ctrl+V pastes; other Ctrl chords don't type their letter.
                    if s.as_str().eq_ignore_ascii_case("v")
                        && let Some(Ok(text)) = clipboard.fetch_text().poll_result()
                    {
                        for ch in text.chars() {
                            if state.message.len() >= MAX_MESSAGE_LEN {
                                break;
                            }
                            if !ch.is_control() {
                                state.message.push(ch);
                            }
                        }
                    }
                    continue;
                }
                for ch in s.chars() {
                    if state.message.len() >= MAX_MESSAGE_LEN {
                        break;
                    }
                    if !ch.is_control() {
                        state.message.push(ch);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Spawn the modal UI on activation; despawn on deactivation. Watches
/// `ExportPromptState` for changes so this only does work on transitions.
pub fn sync_export_prompt_ui(
    state: Res<ExportPromptState>,
    ui_fonts: Res<UiFonts>,
    existing: Query<Entity, With<ExportPromptRoot>>,
    mut text_q: Query<&mut Text, With<ExportPromptText>>,
    mut commands: Commands,
) {
    if state.active && existing.is_empty() {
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
                // Above the game-over modal, which can now open this prompt.
                bevy::ui::GlobalZIndex(theme::layer::TOP_PROMPT),
                BackgroundColor(theme::OVERLAY_BG_HEAVY),
                ExportPromptRoot,
            ))
            .with_children(|root| {
                root.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(28.0)),
                        row_gap: Val::Px(14.0),
                        align_items: AlignItems::Center,
                        min_width: Val::Px(420.0),
                        ..default()
                    },
                    BackgroundColor(theme::panel_bg()),
                ))
                .with_children(|p| {
                    p.spawn((
                        Text::new("Describe the bug"),
                        ui_fonts.title(22.0),
                        TextColor(theme::ACCENT_GOLD),
                    ));
                    p.spawn((
                        Text::new(format!("{}_", state.message)),
                        ui_fonts.tf(14.0),
                        TextColor(theme::TEXT_PRIMARY),
                        Node {
                            min_width: Val::Px(380.0),
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
                            ..default()
                        },
                        BackgroundColor(theme::FIELD_BG),
                        ExportPromptText,
                    ));
                    p.spawn((
                        Text::new("Enter to save · Esc to cancel"),
                        ui_fonts.tf(12.0),
                        TextColor(theme::text_secondary()),
                    ));
                });
            });
    } else if !state.active {
        for e in &existing {
            commands.entity(e).despawn();
        }
    }
    if state.is_changed()
        && let Ok(mut t) = text_q.single_mut()
    {
        t.0 = format!("{}_", state.message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `X` that opens the prompt isn't typed into it, the second time
    /// either.
    #[test]
    fn the_opening_key_is_not_typed() {
        let mut app = App::new();
        app.add_message::<KeyboardInput>()
            .init_resource::<ExportPromptState>()
            .init_resource::<CurrentView>()
            .init_resource::<GameLog>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<bevy::clipboard::Clipboard>()
            .add_systems(Update, handle_export_prompt_input);
        let window = app.world_mut().spawn_empty().id();
        let key = |logical_key: Key| KeyboardInput {
            key_code: KeyCode::KeyX,
            logical_key,
            state: bevy::input::ButtonState::Pressed,
            text: None,
            repeat: false,
            window,
        };
        for _ in 0..2 {
            open_export_prompt(&mut app.world_mut().resource_mut::<ExportPromptState>());
            app.world_mut().write_message(key(Key::Character("x".into())));
            app.update();
            app.world_mut().write_message(key(Key::Character("a".into())));
            app.update();
            assert_eq!(app.world().resource::<ExportPromptState>().message, "a");
            app.world_mut().write_message(key(Key::Escape));
            app.update();
            app.update();
            assert!(!app.world().resource::<ExportPromptState>().active);
        }
    }
}
