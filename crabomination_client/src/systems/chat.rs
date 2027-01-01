//! In-match chat. `T` opens an input bar above the hand; Enter sends the
//! line as [`ClientMsg::Chat`] (the server relays it to every seat and
//! spectator, and what a spectator says too), Escape cancels. Incoming [`ServerMsg::Chat`] lines land in
//! the game log, which can be cut down to them, and in a bubble at the speaker's
//! seat (`systems::reactions`, which also has what is said without typing).

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;

use crabomination::net::{ClientMsg, SPECTATOR_SEAT};

use crate::game::GameLog;
use crate::net_plugin::{ChatInbox, NetOutbox};
use crate::systems::reactions::{Bubbles, Muted};

const MAX_CHAT_LEN: usize = 200;

/// Whether the chat input bar is open, plus the in-progress line. While
/// `open`, gameplay keyboard shortcuts are suppressed (see
/// `handle_game_input`'s early-out).
#[derive(Resource, Default)]
pub struct ChatInputState {
    pub open: bool,
    pub buffer: String,
}

#[derive(Component)]
pub struct ChatInputBar;

#[derive(Component)]
pub struct ChatInputText;

/// Drain relayed chat lines into the game log and the bubbles, but for those
/// of a muted player, and of the bots if they are to be quiet.
pub fn drain_chat_inbox(
    mut inbox: ResMut<ChatInbox>,
    mut log: ResMut<GameLog>,
    mut bubbles: ResMut<Bubbles>,
    muted: Res<Muted>,
    gameplay: Res<crate::config::GameplayConfig>,
    link: Res<crate::net_plugin::ServerLink>,
    time: Res<Time>,
) {
    if inbox.0.is_empty() {
        return;
    }
    let a_bot = |seat: usize, name: &str| {
        seat != SPECTATOR_SEAT && !link.has_player(seat) && crabomination::characters::style_of(name).is_some()
    };
    let heard = |(seat, name, _): &(usize, String, String)| {
        !muted.is(*seat, name) && (gameplay.bot_talk || !a_bot(*seat, name))
    };
    for (seat, name, text) in inbox.0.drain(..).filter(heard) {
        if seat == SPECTATOR_SEAT {
            log.push_chat(&format!("{name} (watching)"), &text);
        } else {
            bubbles.say(seat, &text, time.elapsed_secs_f64());
            log.push_chat(&name, &text);
        }
    }
}

/// Open the chat bar with `T` (when no other text surface owns the
/// keyboard), type into it, Enter to send, Escape to cancel.
pub fn handle_chat_input(
    mut state: ResMut<ChatInputState>,
    keyboard: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::keybinds::Keybinds>,
    mut events: MessageReader<KeyboardInput>,
    outbox: Option<Res<NetOutbox>>,
    console: Res<crate::systems::debug_console::DebugConsoleState>,
    report: Res<crate::systems::report::ReportState>,
    fields: Res<crate::ui_kit::FieldFocus>,
    auto_rematch: Res<crate::systems::game_over::AutoRematchState>,
    (view, link): (Res<crate::net_plugin::CurrentView>, Res<crate::net_plugin::ServerLink>),
    mut log: ResMut<GameLog>,
) {
    if !state.open {
        if binds.just_pressed(&keyboard, crate::keybinds::Action::Chat)
            && !console.card_input_focused
            && !report.active
            && !fields.has_keys()
            && !auto_rematch.focused
        {
            // A server of before protocol 12 drops what a watcher says, and
            // against bots on this machine nobody would hear it.
            let heard = link.remote && link.speaks(12);
            if view.0.as_ref().is_some_and(|cv| cv.read_only || cv.your_seat == SPECTATOR_SEAT && !heard) {
                log.push("Only the players can chat");
            } else {
                state.open = true;
                state.buffer.clear();
            }
        }
        events.clear();
        return;
    }
    for ev in events.read() {
        if !ev.state.is_pressed() {
            continue;
        }
        match &ev.logical_key {
            Key::Escape => {
                state.open = false;
                state.buffer.clear();
                return;
            }
            Key::Enter => {
                let text = state.buffer.trim().to_string();
                if !text.is_empty()
                    && let Some(outbox) = &outbox
                {
                    outbox.submit_msg(ClientMsg::Chat { text });
                }
                state.open = false;
                state.buffer.clear();
                return;
            }
            Key::Backspace => {
                state.buffer.pop();
            }
            Key::Space if state.buffer.len() < MAX_CHAT_LEN => {
                state.buffer.push(' ');
            }
            Key::Character(s) => {
                for ch in s.chars() {
                    if state.buffer.len() >= MAX_CHAT_LEN {
                        break;
                    }
                    if !ch.is_control() {
                        state.buffer.push(ch);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Spawn / refresh / despawn the input bar to mirror `ChatInputState`.
pub fn sync_chat_ui(
    mut commands: Commands,
    state: Res<ChatInputState>,
    fonts: Option<Res<crate::theme::UiFonts>>,
    existing: Query<Entity, With<ChatInputBar>>,
    mut text_q: Query<&mut Text, With<ChatInputText>>,
) {
    let label = state
        .open
        .then(|| format!("💬 {}|  (Enter to send · Esc to cancel)", state.buffer));
    match (label, existing.iter().next()) {
        (Some(label), None) => {
            let Some(fonts) = fonts else { return };
            commands
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        bottom: Val::Px(180.0),
                        left: Val::Px(0.0),
                        width: Val::Percent(100.0),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    ChatInputBar,
                    crate::systems::game_ui::InGameRoot,
                    Pickable::IGNORE,
                    GlobalZIndex(crate::theme::layer::CHAT),
                ))
                .with_children(|row| {
                    row.spawn((
                        Text::new(label),
                        ChatInputText,
                        fonts.tf(16.0),
                        TextColor(crate::theme::TEXT_INFO),
                        BackgroundColor(crate::theme::hud_bg()),
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                            border_radius: BorderRadius::all(Val::Px(6.0)),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                });
        }
        (Some(label), Some(_)) => {
            for mut text in &mut text_q {
                if text.0 != label {
                    text.0 = label.clone();
                }
            }
        }
        (None, Some(e)) => {
            commands.entity(e).despawn();
        }
        (None, None) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net_plugin::ServerLink;
    use crate::net_plugin::CurrentView;

    /// A watcher's line is dropped by the server, so the log says why and no
    /// bar opens.
    #[test]
    fn a_spectator_can_chat_where_the_server_passes_it_on() {
        const WATCHER: usize = crabomination::net::SPECTATOR_SEAT;
        for (seat, protocol, opens) in [(0, 0, true), (WATCHER, 11, false), (WATCHER, 12, true)] {
            let version = crabomination::net::Version { protocol, oldest: 0 };
            let mut cv = crabomination::server::view::project(&crabomination::demo::build_demo_state_seeded(7), 0);
            cv.your_seat = seat;
            let mut app = App::new();
            app.add_message::<KeyboardInput>()
                .init_resource::<ChatInputState>()
                .init_resource::<GameLog>()
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<crate::keybinds::Keybinds>()
                .init_resource::<crate::systems::debug_console::DebugConsoleState>()
                .init_resource::<crate::systems::report::ReportState>()
                .init_resource::<crate::systems::game_over::AutoRematchState>()
                .init_resource::<crate::ui_kit::FieldFocus>()
                .init_resource::<ServerLink>()
                .insert_resource(CurrentView(Some(cv)))
                .add_systems(Update, handle_chat_input);
            let mut link = app.world_mut().resource_mut::<ServerLink>();
            (link.remote, link.version) = (true, Some(version));
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyT);
            app.update();
            assert_eq!(app.world().resource::<ChatInputState>().open, opens);
        }
    }
}
