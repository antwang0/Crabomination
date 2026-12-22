//! Lobby browser screen (`AppState::Lobby`).
//!
//! Entered after the user joins a server, or hosts one: on enter we connect to
//! it and install the net session, then do what the player came for
//! ([`Arrival`]); the browser renders [`LobbyState`] (kept current by
//! `poll_net`) and turns clicks into lobby [`ClientMsg`]s. When the server starts the match (`LobbyState.match_started`)
//! we hand off to `AppState::InGame` — the connection is already live, so the
//! in-game setup is a no-op (see `menu::start_net_session_from_menu`).

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use crate::ui_button::{Button, Interaction};

use crabomination::invite::{self, JoinTarget};
use crabomination::net::{ClientMsg, LobbyInfo, TableSettings};

use crate::menu::{AppState, Arrival, LobbyConnect, MatchFormat, PendingLobbyServer};
use crate::net_plugin::{leave_match, LobbyState, NetConnection, NetInbox, NetOutbox, ResumeInfo, ServerLink};
use crate::online::{Dial, Hosting};
use crate::theme::{self, HoverTint, UiFonts};

pub struct LobbyUiPlugin;

impl Plugin for LobbyUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LobbyCreateFormat>()
            .init_resource::<LobbyChatLog>()
            .init_resource::<Arriving>()
            .init_resource::<NewTable>()
            .init_resource::<CodeField>()
            .add_systems(OnEnter(AppState::Lobby), (connect_to_lobby_server, spawn_lobby_browser))
            .add_systems(OnExit(AppState::Lobby), despawn_lobby_browser)
            .add_systems(
                Update,
                (
                    rebuild_lobby_list,
                    rebuild_spectate_list,
                    update_lobby_status,
                    update_lobby_chat,
                    update_format_label,
                    show_rows,
                    rebuild_bot_seats,
                    handle_bot_seat_buttons,
                    handle_lobby_buttons,
                    handle_lobby_deck_buttons,
                    watch_match_start,
                )
                    .run_if(in_state(AppState::Lobby)),
            )
            .add_systems(
                Update,
                (
                    arrive.run_if(|a: Res<Arriving>| a.0.is_some()),
                    watch_connection,
                    handle_table_buttons,
                    update_table_labels,
                    update_invite,
                    handle_copy_invite,
                    handle_code_field,
                )
                    .run_if(in_state(AppState::Lobby)),
            )
            // Lobby-phase chat shares the in-match input bar ('T' → type →
            // Enter); the server relays it to the lobby's members.
            .add_systems(
                Update,
                (
                    // A code being typed can have a "T" in it.
                    crate::systems::chat::handle_chat_input.run_if(|f: Res<CodeField>| !f.focused),
                    crate::systems::chat::sync_chat_ui,
                )
                    .chain()
                    .run_if(in_state(AppState::Lobby)),
            );
    }
}

// ── Components / resources ─────────────────────────────────────────────────────

#[derive(Component)]
struct LobbyRoot;
/// Container whose children are the per-lobby rows, rebuilt when the list
/// changes.
#[derive(Component)]
struct LobbyListPanel;
/// One rebuilt list row (tagged so the whole set can be cleared on refresh).
#[derive(Component)]
struct LobbyListRow;
/// Join button carrying the lobby id it joins.
#[derive(Component)]
struct LobbyRowJoinButton(u64);
/// Container whose children are the per-running-match rows, rebuilt when the
/// spectatable set changes.
#[derive(Component)]
struct SpectateListPanel;
/// One rebuilt spectate-list row (tagged so the set can be cleared on refresh).
#[derive(Component)]
struct SpectateListRow;
/// Spectate button carrying the match id it watches.
#[derive(Component)]
struct SpectateRowButton(u64);
#[derive(Component)]
struct LobbyCreateButton;
#[derive(Component)]
struct LobbyFormatCycleButton;
#[derive(Component)]
struct LobbyFormatLabel;
#[derive(Component)]
struct LobbyRefreshButton;
#[derive(Component)]
struct LobbyBackButton;
#[derive(Component)]
struct LobbyStatusText;

/// Last few lobby-phase chat lines, drained from [`ChatInbox`] while in the
/// lobby (in-match they go to the game log instead).
#[derive(Resource, Default)]
struct LobbyChatLog(Vec<String>);

#[derive(Component)]
struct LobbyChatText;
/// Who a part of the screen is for ([`show_rows`]).
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum ShownTo {
    /// Someone not in a lobby.
    Browsers,
    /// Someone in one.
    Members,
    Host,
    BrowsersAndHost,
    /// Someone in a Commander lobby: any member can play their own list.
    CommanderMembers,
}
/// Whether the new table, or the host's, allows the debug console.
#[derive(Component)]
struct LobbyCheatsButton;
/// Whether it is in the lobby list or joined by invite only.
#[derive(Component)]
struct LobbyPrivateButton;
/// The label of one of the two above.
#[derive(Component)]
enum TableLabel {
    Cheats,
    Private,
}
#[derive(Component)]
struct InviteText;
#[derive(Component)]
struct InviteNote;
#[derive(Component)]
struct CopyInviteButton;
#[derive(Component)]
struct CopyInviteLabel;
#[derive(Component)]
struct CodeFieldBox;
#[derive(Component)]
struct CodeFieldText;
#[derive(Component)]
struct JoinCodeButton;
#[derive(Component)]
struct LobbyAddBotButton;
#[derive(Component)]
struct LobbyRemoveBotButton;
#[derive(Component)]
struct LobbyStartButton;
/// Container whose children are the per-bot-seat rows (kind, who runs it),
/// rebuilt when the lobby changes.
#[derive(Component)]
struct LobbyBotSeatsPanel;
#[derive(Component)]
struct LobbyBotSeatRow;
/// Cycles bot seat `.0`'s kind.
#[derive(Component)]
struct LobbyBotKindButton(usize);
/// Moves bot seat `slot` to this machine (`run_here`) or the server.
#[derive(Component)]
struct LobbyBotRunButton {
    slot: usize,
    run_here: bool,
}
/// Submits the menu's deck file as this seat's Commander list.
#[derive(Component)]
struct LobbyUseDeckButton;
/// Submits the clipboard's decklist as this seat's Commander list — the
/// only way to bring a deck on the web build, which can't read a file.
#[derive(Component)]
struct LobbyPasteDeckButton;
/// Goes back to the seat's stock pod deck.
#[derive(Component)]
struct LobbyStockDeckButton;

/// The gamemode the Create button will use; cycled by the format button.
#[derive(Resource, Default)]
struct LobbyCreateFormat(MatchFormat);

/// The settings the Create button will use. Cheats start off each time.
#[derive(Resource, Default)]
struct NewTable(TableSettings);

/// The lobby code being typed.
#[derive(Resource, Default)]
struct CodeField {
    text: String,
    focused: bool,
}

/// The connection being made, and what for.
#[derive(Resource, Default)]
struct Arriving(Option<(Dial, LobbyConnect)>);

// ── Coming and going ───────────────────────────────────────────────────────────

/// Start connecting to the queued lobby server.
fn connect_to_lobby_server(
    mut pending: ResMut<PendingLobbyServer>,
    mut arriving: ResMut<Arriving>,
    mut table: ResMut<NewTable>,
    mut code: ResMut<CodeField>,
    mut format: ResMut<LobbyCreateFormat>,
    fields: Res<crate::menu::MenuFields>,
    mut next: ResMut<NextState<AppState>>,
) {
    table.0 = TableSettings::default();
    format.0 = fields.format;
    *code = CodeField::default();
    match pending.0.take() {
        Some(req) => arriving.0 = Some((Dial::start(&req.addr), req)),
        None => next.set(AppState::Menu),
    }
}

/// Once connected: greet the server, ask for its lobbies, and make or join the
/// one the player came for. Back to the menu, with the reason, if it can't be
/// reached.
fn arrive(world: &mut World) {
    let Some((dial, req)) = world.resource_mut::<Arriving>().0.take() else { return };
    match dial.poll(world) {
        None => world.resource_mut::<Arriving>().0 = Some((dial, req)),
        Some(Ok(())) => {
            eprintln!("lobby: connected to {} as \"{}\"", req.addr, req.name);
            // Remember the server so a dropped lobby match can reconnect.
            world.resource_mut::<ResumeInfo>().server_addr = Some(req.addr);
            let outbox = world.resource::<NetOutbox>();
            outbox.submit_msg(ClientMsg::JoinMatch { name: req.name });
            outbox.submit_msg(ClientMsg::ListLobbies);
            outbox.submit_msg(ClientMsg::ListSpectatable);
            match req.then {
                Arrival::Browse => {}
                Arrival::Join(code) => outbox.submit_msg(ClientMsg::JoinByCode { code }),
                Arrival::Create(format) => outbox.submit_msg(create_lobby(format, world.resource::<NewTable>().0)),
            }
        }
        Some(Err(e)) => leave_match(world, format!("Couldn't connect to {}: {e}", req.addr)),
    }
}

fn create_lobby(format: MatchFormat, settings: TableSettings) -> ClientMsg {
    ClientMsg::CreateLobby {
        name: format!("{} game", format.label()),
        format: format.to_lobby_format(),
        settings,
    }
}

/// The server hung up, or never picked up: back to the menu, which says so.
fn watch_connection(link: Res<ServerLink>, lobby: Res<LobbyState>, resume: Res<ResumeInfo>, mut commands: Commands) {
    // Once the match has started, `net_plugin` deals with it.
    if link.remote && link.lost && !lobby.match_started {
        let why = link.why_lost(resume.server_addr.as_deref().unwrap_or("the server"));
        commands.queue(move |world: &mut World| {
            hang_up(world);
            leave_match(world, why);
        });
    }
}

/// Close the connection and forget the server.
fn hang_up(world: &mut World) {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(stream) = world.resource_mut::<NetConnection>().0.take() {
        let _ = stream.shutdown(std::net::Shutdown::Both);
    }
    // wasm: dropping the NonSend WsSocket closes the browser socket.
    #[cfg(target_arch = "wasm32")]
    world.remove_non_send::<crate::ws_client::WsSocket>();
    world.insert_resource(NetConnection::default());
    world.insert_resource(Arriving::default());
    world.insert_resource(LobbyState::default());
    world.insert_resource(ServerLink::default());
    world.insert_resource(ResumeInfo::default());
    world.remove_resource::<NetOutbox>();
    world.remove_resource::<NetInbox>();
}

// ── UI spawn / despawn ─────────────────────────────────────────────────────────

fn spawn_lobby_browser(
    mut commands: Commands,
    ui_fonts: Res<UiFonts>,
    create_format: Res<LobbyCreateFormat>,
) {
    let tf = |size: f32| ui_fonts.tf(size);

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
            LobbyRoot,
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(24.0)),
                    row_gap: Val::Px(14.0),
                    align_items: AlignItems::Stretch,
                    min_width: Val::Px(460.0),
                    border_radius: BorderRadius::all(theme::RADIUS_PANEL),
                    ..default()
                },
                BackgroundColor(theme::PANEL_BG),
            ))
            .with_children(|p| {
                p.spawn((
                    Text::new("Lobbies"),
                    tf(26.0),
                    TextColor(theme::ACCENT_GOLD),
                ));

                p.spawn((
                    Text::new("Connecting…"),
                    tf(13.0),
                    TextColor(theme::TEXT_SECONDARY),
                    LobbyStatusText,
                ));

                p.spawn((
                    Text::new(""),
                    tf(12.0),
                    TextColor(theme::TEXT_INFO),
                    LobbyChatText,
                ));

                // The invite, big enough to read out.
                p.spawn((
                    Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), display: Display::None, ..default() },
                    ShownTo::Members,
                ))
                .with_children(|col| {
                    col.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(12.0),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((Text::new(""), tf(18.0), TextColor(theme::ACCENT_GOLD), InviteText));
                        button(row, theme::BUTTON_PRIMARY_BG, CopyInviteButton).with_children(|b| {
                            b.spawn((
                                Text::new("Copy Invite"),
                                tf(13.0),
                                TextColor(theme::TEXT_PRIMARY),
                                CopyInviteLabel,
                            ));
                        });
                    });
                    col.spawn((Text::new(""), tf(12.0), TextColor(theme::TEXT_SECONDARY), InviteNote));
                });

                // Scrollable-ish list container (children rebuilt on update).
                p.spawn((
                    ShownTo::Browsers,
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(6.0),
                        min_height: Val::Px(120.0),
                        padding: UiRect::all(Val::Px(6.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        ..default()
                    },
                    BackgroundColor(theme::HUD_BG),
                    LobbyListPanel,
                ));

                // Spectate section: in-progress matches you can watch.
                p.spawn((
                    Text::new("Watch a match"),
                    tf(15.0),
                    TextColor(theme::ACCENT_GOLD),
                    ShownTo::Browsers,
                ));
                p.spawn((
                    ShownTo::Browsers,
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(6.0),
                        min_height: Val::Px(40.0),
                        padding: UiRect::all(Val::Px(6.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        ..default()
                    },
                    BackgroundColor(theme::HUD_BG),
                    SpectateListPanel,
                ));

                // A code someone on this server gave you.
                p.spawn((row_node(Display::Flex), ShownTo::Browsers)).with_children(|row| {
                    row.spawn((Text::new("Lobby code:"), tf(13.0), TextColor(theme::TEXT_BODY)));
                    row.spawn((
                        Button,
                        Node {
                            width: Val::Px(180.0),
                            min_height: Val::Px(30.0),
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
                            border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                            ..default()
                        },
                        BackgroundColor(theme::FIELD_BG),
                        CodeFieldBox,
                        children![(Text::new(""), tf(13.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE, CodeFieldText)],
                    ));
                    button(row, theme::BUTTON_PRIMARY_BG, JoinCodeButton).with_children(|b| {
                        b.spawn((Text::new("Join by Code"), tf(13.0), TextColor(theme::TEXT_PRIMARY)));
                    });
                });

                // The table's rules: for the lobby about to be made, or the
                // host's own.
                p.spawn((row_node(Display::Flex), ShownTo::BrowsersAndHost)).with_children(|row| {
                    button(row, theme::FIELD_BG, LobbyCheatsButton).with_children(|b| {
                        b.spawn((Text::new(""), tf(13.0), TextColor(theme::TEXT_PRIMARY), TableLabel::Cheats));
                    });
                    button(row, theme::FIELD_BG, LobbyPrivateButton).with_children(|b| {
                        b.spawn((Text::new(""), tf(13.0), TextColor(theme::TEXT_PRIMARY), TableLabel::Private));
                    });
                });

                // Create row: [Format: X] [Create Lobby].
                p.spawn((row_node(Display::Flex), ShownTo::Browsers)).with_children(|row| {
                    button(row, theme::FIELD_BG, LobbyFormatCycleButton)
                        .with_children(|b| {
                            b.spawn((
                                Text::new(format!("Format: {}", create_format.0.label())),
                                tf(13.0),
                                TextColor(theme::TEXT_PRIMARY),
                                LobbyFormatLabel,
                            ));
                        });
                    button(row, theme::BUTTON_PRIMARY_BG, LobbyCreateButton)
                        .with_children(|b| {
                            b.spawn((Text::new("Create Lobby"), tf(13.0), TextColor(theme::TEXT_PRIMARY)));
                        });
                });

                p.spawn((row_node(Display::None), ShownTo::Host)).with_children(|row| {
                    button(row, theme::BUTTON_INFO_BG, LobbyAddBotButton)
                        .with_children(|b| {
                            b.spawn((Text::new("Add Bot"), tf(13.0), TextColor(theme::TEXT_PRIMARY)));
                        });
                    button(row, theme::BUTTON_NEUTRAL_BG, LobbyRemoveBotButton)
                        .with_children(|b| {
                            b.spawn((Text::new("Remove Bot"), tf(13.0), TextColor(theme::TEXT_PRIMARY)));
                        });
                    button(row, theme::BUTTON_PRIMARY_BG, LobbyStartButton)
                        .with_children(|b| {
                            b.spawn((Text::new("Start (fill w/ bots)"), tf(13.0), TextColor(theme::TEXT_PRIMARY)));
                        });
                });

                // Bot seats: each one's kind and where it runs (rows rebuilt
                // by `rebuild_bot_seats`).
                p.spawn((
                    Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), ..default() },
                    LobbyBotSeatsPanel,
                ));

                p.spawn((row_node(Display::None), ShownTo::CommanderMembers)).with_children(|row| {
                    button(row, theme::BUTTON_INFO_BG, LobbyUseDeckButton).with_children(|b| {
                        b.spawn((Text::new("Use My Deck File"), tf(13.0), TextColor(theme::TEXT_PRIMARY)));
                    });
                    button(row, theme::BUTTON_INFO_BG, LobbyPasteDeckButton).with_children(|b| {
                        b.spawn((Text::new("Paste Deck"), tf(13.0), TextColor(theme::TEXT_PRIMARY)));
                    });
                    button(row, theme::BUTTON_NEUTRAL_BG, LobbyStockDeckButton).with_children(|b| {
                        b.spawn((Text::new("Stock Deck"), tf(13.0), TextColor(theme::TEXT_PRIMARY)));
                    });
                });

                // Footer: [Refresh] [Back].
                p.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(10.0),
                    ..default()
                })
                .with_children(|row| {
                    button(row, theme::BUTTON_INFO_BG, LobbyRefreshButton)
                        .with_children(|b| {
                            b.spawn((Text::new("Refresh"), tf(13.0), TextColor(theme::TEXT_PRIMARY)));
                        });
                    button(row, theme::BUTTON_NEUTRAL_BG, LobbyBackButton)
                        .with_children(|b| {
                            b.spawn((Text::new("Back"), tf(13.0), TextColor(theme::TEXT_PRIMARY)));
                        });
                });
            });
        });
}

/// A row of controls.
fn row_node(display: Display) -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        column_gap: Val::Px(10.0),
        align_items: AlignItems::Center,
        display,
        ..default()
    }
}

/// Spawn a themed button node with `marker`, returning the `EntityCommands`
/// so the caller can add a text child.
fn button<'a>(
    parent: &'a mut ChildSpawnerCommands,
    bg: Color,
    marker: impl Component,
) -> bevy::ecs::system::EntityCommands<'a> {
    parent.spawn((
        Node {
            padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
            border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
            ..default()
        },
        BackgroundColor(bg),
        HoverTint::new(bg),
        Button,
        marker,
    ))
}

fn despawn_lobby_browser(mut commands: Commands, q: Query<Entity, With<LobbyRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

// ── Live updates ───────────────────────────────────────────────────────────────

/// Rebuild the list rows whenever the advertised lobbies change.
fn rebuild_lobby_list(
    mut commands: Commands,
    ui_fonts: Res<UiFonts>,
    lobby: Res<LobbyState>,
    panel_q: Query<Entity, With<LobbyListPanel>>,
    rows_q: Query<Entity, With<LobbyListRow>>,
) {
    if !lobby.is_changed() {
        return;
    }
    let Ok(panel) = panel_q.single() else { return };
    for row in &rows_q {
        commands.entity(row).despawn();
    }
    let tf = |size: f32| ui_fonts.tf(size);
    // While waiting inside a lobby we don't offer Join buttons.
    let joined = lobby.joined.is_some();

    commands.entity(panel).with_children(|panel| {
        if lobby.lobbies.is_empty() {
            panel.spawn((
                Text::new("No open lobbies — create one below."),
                tf(13.0),
                TextColor(theme::TEXT_SECONDARY),
                LobbyListRow,
            ));
            return;
        }
        for info in &lobby.lobbies {
            panel
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(10.0),
                        ..default()
                    },
                    LobbyListRow,
                ))
                .with_children(|row| {
                    let occupied = info.players + info.bots;
                    let bot_note = bot_note(info.bots);
                    // Prefer the host's name; fall back to the lobby's own name.
                    let title = if info.host_name.is_empty() {
                        info.name.clone()
                    } else {
                        format!("{}'s lobby", info.host_name)
                    };
                    let cheats = if info.settings.allow_cheats { "  cheats on" } else { "" };
                    row.spawn((
                        Text::new(format!(
                            "{}  [{}]  {}/{}{}{cheats}",
                            title,
                            info.format.label(),
                            occupied,
                            info.capacity,
                            bot_note,
                        )),
                        tf(13.0),
                        TextColor(theme::TEXT_PRIMARY),
                    ));
                    let full = occupied >= info.capacity;
                    if !joined && !full {
                        row.spawn((
                            Node {
                                padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                                border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                                ..default()
                            },
                            BackgroundColor(theme::BUTTON_PRIMARY_BG),
                            HoverTint::new(theme::BUTTON_PRIMARY_BG),
                            Button,
                            LobbyRowJoinButton(info.id),
                        ))
                        .with_children(|b| {
                            b.spawn((Text::new("Join"), tf(12.0), TextColor(theme::TEXT_PRIMARY)));
                        });
                    }
                });
        }
    });
}

/// Rebuild the spectate-list rows whenever the advertised running matches
/// change. Each row shows the match's format + seat labels and a Spectate
/// button. Hidden while the user is waiting inside a lobby of their own.
fn rebuild_spectate_list(
    mut commands: Commands,
    ui_fonts: Res<UiFonts>,
    lobby: Res<LobbyState>,
    panel_q: Query<Entity, With<SpectateListPanel>>,
    rows_q: Query<Entity, With<SpectateListRow>>,
) {
    if !lobby.is_changed() {
        return;
    }
    let Ok(panel) = panel_q.single() else { return };
    for row in &rows_q {
        commands.entity(row).despawn();
    }
    let tf = |size: f32| ui_fonts.tf(size);

    commands.entity(panel).with_children(|panel| {
        if lobby.spectatable.is_empty() {
            panel.spawn((
                Text::new("No matches in progress."),
                tf(13.0),
                TextColor(theme::TEXT_SECONDARY),
                SpectateListRow,
            ));
            return;
        }
        for info in &lobby.spectatable {
            panel
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(10.0),
                        ..default()
                    },
                    SpectateListRow,
                ))
                .with_children(|row| {
                    let players = if info.seat_labels.is_empty() {
                        String::new()
                    } else {
                        format!("  {}", info.seat_labels.join(" vs "))
                    };
                    row.spawn((
                        Text::new(format!("[{}]{}", info.format.label(), players)),
                        tf(13.0),
                        TextColor(theme::TEXT_PRIMARY),
                    ));
                    row.spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                            border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                            ..default()
                        },
                        BackgroundColor(theme::BUTTON_INFO_BG),
                        HoverTint::new(theme::BUTTON_INFO_BG),
                        Button,
                        SpectateRowButton(info.match_id),
                    ))
                    .with_children(|b| {
                        b.spawn((Text::new("Spectate"), tf(12.0), TextColor(theme::TEXT_PRIMARY)));
                    });
                });
        }
    });
}

fn update_lobby_status(
    lobby: Res<LobbyState>,
    arriving: Res<Arriving>,
    mut q: Query<&mut Text, With<LobbyStatusText>>,
) {
    if !lobby.is_changed() && !arriving.is_changed() {
        return;
    }
    let Ok(mut text) = q.single_mut() else { return };
    let msg = if let Some((_, req)) = &arriving.0 {
        format!("Connecting to {}…", req.addr)
    } else if let Some(err) = &lobby.last_error {
        format!("⚠ {err}")
    } else if let Some((info, _slot)) = &lobby.joined {
        let occupied = info.players + info.bots;
        let bot_note = bot_note(info.bots);
        let who = if info.member_names.is_empty() {
            String::new()
        } else {
            format!(" — {}", member_list(&info.member_names, &info.member_decks))
        };
        format!(
            "In lobby [{}] — waiting ({}/{}{}){}…{}",
            info.format.label(),
            occupied,
            info.capacity,
            bot_note,
            who,
            rules_note(info.settings),
        )
    } else {
        format!("{} open lobb{}", lobby.lobbies.len(), if lobby.lobbies.len() == 1 { "y" } else { "ies" })
    };
    if text.0 != msg {
        text.0 = msg;
    }
}

/// What a member should know about the table before it starts.
fn rules_note(settings: TableSettings) -> &'static str {
    match (settings.allow_cheats, settings.private) {
        (true, true) => "\nCheats are on. Invite only.",
        (true, false) => "\nCheats are on.",
        (false, true) => "\nInvite only.",
        (false, false) => "",
    }
}

/// " (2 bots)": how many of the seats just counted are bots.
fn bot_note(bots: usize) -> String {
    match bots {
        0 => String::new(),
        1 => " (1 bot)".into(),
        n => format!(" ({n} bots)"),
    }
}

/// "Ann (Krark + Rograkh), Bob": each member, with the commander(s) of the
/// deck they submitted. Pure helper.
fn member_list(names: &[String], decks: &[Option<String>]) -> String {
    names
        .iter()
        .enumerate()
        .map(|(i, name)| match decks.get(i).and_then(Option::as_ref) {
            Some(deck) => format!("{name} ({deck})"),
            None => name.clone(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Drain relayed chat into the lobby panel (last six lines) and hint at the
/// hotkey while seated in a lobby.
fn update_lobby_chat(
    mut inbox: ResMut<crate::net_plugin::ChatInbox>,
    mut log: ResMut<LobbyChatLog>,
    lobby: Res<LobbyState>,
    mut q: Query<&mut Text, With<LobbyChatText>>,
) {
    let changed = !inbox.0.is_empty();
    for (_seat, name, text) in inbox.0.drain(..) {
        log.0.push(format!("💬 {name}: {text}"));
        if log.0.len() > 6 {
            log.0.remove(0);
        }
    }
    if !changed && !lobby.is_changed() {
        return;
    }
    let Ok(mut text) = q.single_mut() else { return };
    let mut body = log.0.join("\n");
    if lobby.joined.is_some() {
        if !body.is_empty() {
            body.push('\n');
        }
        body.push_str("(T to chat)");
    }
    if text.0 != body {
        text.0 = body;
    }
}

fn update_format_label(
    create_format: Res<LobbyCreateFormat>,
    mut q: Query<&mut Text, With<LobbyFormatLabel>>,
) {
    if !create_format.is_changed() {
        return;
    }
    if let Ok(mut text) = q.single_mut() {
        text.0 = format!("Format: {}", create_format.0.label());
    }
}

fn show_rows(lobby: Res<LobbyState>, mut q: Query<(&ShownTo, &mut Node)>) {
    if !lobby.is_changed() {
        return;
    }
    for (who, mut node) in &mut q {
        let display = if shown(*who, lobby.joined.as_ref()) { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
}

fn shown(who: ShownTo, joined: Option<&(LobbyInfo, usize)>) -> bool {
    let host = joined.is_some_and(|(info, slot)| bot_rights(info, *slot).0);
    match who {
        ShownTo::Browsers => joined.is_none(),
        ShownTo::Members => joined.is_some(),
        ShownTo::Host => host,
        ShownTo::BrowsersAndHost => joined.is_none() || host,
        ShownTo::CommanderMembers => {
            joined.is_some_and(|(info, _)| info.format == crabomination::net::LobbyFormat::Commander)
        }
    }
}

/// The settings the two table buttons show and change: the lobby's own once
/// in one.
fn table_settings(lobby: &LobbyState, new: &NewTable) -> TableSettings {
    lobby.joined.as_ref().map_or(new.0, |(info, _)| info.settings)
}

fn handle_table_buttons(
    cheats_q: Query<&Interaction, (Changed<Interaction>, With<LobbyCheatsButton>)>,
    private_q: Query<&Interaction, (Changed<Interaction>, With<LobbyPrivateButton>)>,
    lobby: Res<LobbyState>,
    mut new: ResMut<NewTable>,
    outbox: Option<Res<NetOutbox>>,
) {
    let mut settings = table_settings(&lobby, &new);
    if cheats_q.iter().any(|i| *i == Interaction::Pressed) {
        settings.allow_cheats = !settings.allow_cheats;
    } else if private_q.iter().any(|i| *i == Interaction::Pressed) {
        settings.private = !settings.private;
    } else {
        return;
    }
    if lobby.joined.is_none() {
        new.0 = settings;
    } else if let Some(o) = outbox {
        // The server tells everyone in the lobby, us included.
        o.submit_msg(ClientMsg::ConfigureLobby { settings });
    }
}

fn update_table_labels(lobby: Res<LobbyState>, new: Res<NewTable>, mut q: Query<(&TableLabel, &mut Text)>) {
    if !lobby.is_changed() && !new.is_changed() {
        return;
    }
    let settings = table_settings(&lobby, &new);
    for (label, mut text) in &mut q {
        text.0 = match label {
            TableLabel::Cheats if settings.allow_cheats => "Cheats: On",
            TableLabel::Cheats => "Cheats: Off",
            TableLabel::Private if settings.private => "Invite Only",
            TableLabel::Private => "Anyone Can Join",
        }
        .into();
    }
}

fn update_invite(
    lobby: Res<LobbyState>,
    resume: Res<ResumeInfo>,
    hosting: Res<Hosting>,
    mut invite_q: Query<&mut Text, (With<InviteText>, Without<InviteNote>, Without<CopyInviteLabel>)>,
    mut note_q: Query<&mut Text, (With<InviteNote>, Without<CopyInviteLabel>)>,
    mut copy_q: Query<&mut Text, With<CopyInviteLabel>>,
) {
    if !lobby.is_changed() {
        return;
    }
    let (Some((info, _)), Some(server)) = (&lobby.joined, &resume.server_addr) else { return };
    if info.code.is_empty() {
        return;
    }
    let (text, local) = crate::online::invite_to(server, &info.code, &hosting);
    if invite_q.iter().any(|t| t.0 != text) {
        eprintln!("lobby: invite others with {text}");
    }
    let reach = if local { "For players on your network." } else { "For anyone who can reach this server." };
    for mut t in &mut invite_q {
        if t.0 != text {
            t.0 = text.clone();
            for mut label in &mut copy_q {
                label.0 = "Copy Invite".into();
            }
        }
    }
    for mut t in &mut note_q {
        t.0 = format!("{reach} Players already on this server can use the code {}.", info.code);
    }
}

fn handle_copy_invite(
    pressed: Query<&Interaction, (Changed<Interaction>, With<CopyInviteButton>)>,
    invite: Query<&Text, (With<InviteText>, Without<CopyInviteLabel>)>,
    mut label: Query<&mut Text, With<CopyInviteLabel>>,
    mut clipboard: ResMut<bevy::clipboard::Clipboard>,
) {
    if !pressed.iter().any(|i| *i == Interaction::Pressed) {
        return;
    }
    let (Ok(invite), Ok(mut label)) = (invite.single(), label.single_mut()) else { return };
    label.0 = if clipboard.set_text(invite.0.clone()).is_ok() { "Copied" } else { "Can't copy" }.into();
}

/// The longest thing worth pasting: an invite, whose code is what counts here.
const CODE_FIELD_LEN: usize = 80;

/// Click the field, type or paste a code, then Enter or "Join by Code".
#[allow(clippy::too_many_arguments)]
fn handle_code_field(
    mut field: ResMut<CodeField>,
    mut events: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    chat: Res<crate::systems::chat::ChatInputState>,
    outbox: Option<Res<NetOutbox>>,
    mut lobby: ResMut<LobbyState>,
    mut clipboard: ResMut<bevy::clipboard::Clipboard>,
    join_q: Query<&Interaction, (Changed<Interaction>, With<JoinCodeButton>)>,
    mut box_q: Query<(&Interaction, &mut BackgroundColor), With<CodeFieldBox>>,
    mut text_q: Query<&mut Text, With<CodeFieldText>>,
) {
    if box_q.iter().any(|(i, _)| *i == Interaction::Pressed) && !chat.open && !field.focused {
        field.focused = true;
    }
    if field.focused && lobby.joined.is_some() {
        field.focused = false;
    }
    let mut join = join_q.iter().any(|i| *i == Interaction::Pressed);
    if !field.focused {
        events.clear();
    }
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
    for ev in events.read().filter(|ev| ev.state.is_pressed()) {
        let typed = match &ev.logical_key {
            Key::Backspace => {
                field.text.pop();
                continue;
            }
            Key::Enter => {
                join = true;
                continue;
            }
            Key::Escape => {
                field.focused = false;
                continue;
            }
            Key::Character(s) if ctrl && s.eq_ignore_ascii_case("v") => {
                clipboard.fetch_text().poll_result().and_then(Result::ok).unwrap_or_default().trim().to_string()
            }
            Key::Character(_) if ctrl => continue,
            Key::Character(s) => s.to_string(),
            _ => continue,
        };
        let room = CODE_FIELD_LEN.saturating_sub(field.text.len());
        field.text.extend(typed.chars().filter(char::is_ascii_graphic).take(room));
    }
    if join {
        match invite::parse(&field.text) {
            Some(JoinTarget::Code(code) | JoinTarget::Invite { code, .. }) => {
                if let Some(o) = outbox {
                    o.submit_msg(ClientMsg::JoinByCode { code });
                }
                field.focused = false;
            }
            _ => lobby.last_error = Some("a lobby code is five letters and digits, like K7QF2".into()),
        }
    }
    if field.is_changed() {
        for mut t in &mut text_q {
            t.0 = format!("{}{}", field.text, if field.focused { "_" } else { "" });
        }
        for (_, mut bg) in &mut box_q {
            bg.0 = if field.focused { theme::FIELD_BG_FOCUSED } else { theme::FIELD_BG };
        }
    }
}

/// What this member may do with a lobby's bot seats: whether it is the host
/// (the first human seat), and its own seat.
fn bot_rights(info: &crabomination::net::LobbyInfo, my_slot: usize) -> (bool, usize) {
    let host_slot = (0..info.capacity).find(|i| !info.bot_seats.iter().any(|b| b.slot == *i)).unwrap_or(0);
    (my_slot == host_slot, my_slot)
}

/// One line per bot seat: "Seat 2 · Standard bot · runs on the server",
/// with the buttons this member may use — the host on any bot seat, anyone
/// else on one the server runs or they run (the server's rule,
/// `LobbyManager::configure_bot`).
fn rebuild_bot_seats(
    mut commands: Commands,
    ui_fonts: Res<UiFonts>,
    lobby: Res<LobbyState>,
    panel_q: Query<Entity, With<LobbyBotSeatsPanel>>,
    rows_q: Query<Entity, With<LobbyBotSeatRow>>,
) {
    if !lobby.is_changed() {
        return;
    }
    let Ok(panel) = panel_q.single() else { return };
    for row in &rows_q {
        commands.entity(row).despawn();
    }
    let Some((info, my_slot)) = &lobby.joined else { return };
    let (host, me) = bot_rights(info, *my_slot);
    // The browser build can't run bots (`bot_runner`).
    let can_run_here = info.volunteer_bots && cfg!(not(target_arch = "wasm32"));
    let tf = |size: f32| ui_fonts.tf(size);
    commands.entity(panel).with_children(|panel| {
        for bot in &info.bot_seats {
            let mine = bot.runner == Some(me);
            let runs_on = match (&bot.runner, &bot.runner_name) {
                (None, _) => "runs on the server".to_string(),
                (Some(_), _) if mine => "runs on your machine".to_string(),
                (Some(_), Some(name)) => format!("runs on {name}'s machine"),
                (Some(_), None) => "runs on a player's machine".to_string(),
            };
            let may = host || bot.runner.is_none() || mine;
            panel
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(8.0),
                        ..default()
                    },
                    LobbyBotSeatRow,
                ))
                .with_children(|row| {
                    row.spawn((
                        Text::new(format!("Seat {} · {} bot · {runs_on}", bot.slot + 1, bot.kind.label())),
                        tf(13.0),
                        TextColor(theme::TEXT_PRIMARY),
                    ));
                    // Kind: only on a bot this member runs or the server does,
                    // so a change never takes it off another player's machine.
                    if may && (bot.runner.is_none() || mine) {
                        button(row, theme::FIELD_BG, LobbyBotKindButton(bot.slot)).with_children(|b| {
                            b.spawn((Text::new("Change Bot"), tf(12.0), TextColor(theme::TEXT_PRIMARY)));
                        });
                    }
                    if may && !mine && can_run_here {
                        button(row, theme::BUTTON_INFO_BG, LobbyBotRunButton { slot: bot.slot, run_here: true })
                            .with_children(|b| {
                                b.spawn((Text::new("Run It Here"), tf(12.0), TextColor(theme::TEXT_PRIMARY)));
                            });
                    }
                    if may && bot.runner.is_some() && info.server_bots {
                        button(row, theme::BUTTON_NEUTRAL_BG, LobbyBotRunButton { slot: bot.slot, run_here: false })
                            .with_children(|b| {
                                b.spawn((Text::new("Run on Server"), tf(12.0), TextColor(theme::TEXT_PRIMARY)));
                            });
                    }
                });
        }
    });
}

/// "Change Bot" steps the seat to the next kind where it already runs; "Run
/// It Here" / "Run on Server" move it, keeping its kind.
fn handle_bot_seat_buttons(
    outbox: Option<Res<NetOutbox>>,
    lobby: Res<LobbyState>,
    kind_q: Query<(&Interaction, &LobbyBotKindButton), Changed<Interaction>>,
    run_q: Query<(&Interaction, &LobbyBotRunButton), Changed<Interaction>>,
) {
    let (Some(o), Some((info, my_slot))) = (outbox, &lobby.joined) else { return };
    let seat = |slot: usize| info.bot_seats.iter().find(|b| b.slot == slot);
    for (interaction, btn) in &kind_q {
        if *interaction == Interaction::Pressed
            && let Some(bot) = seat(btn.0)
        {
            let run_here = bot.runner == Some(*my_slot);
            o.submit_msg(ClientMsg::ConfigureBot { slot: bot.slot, kind: bot.kind.next(), run_here });
        }
    }
    for (interaction, btn) in &run_q {
        if *interaction == Interaction::Pressed
            && let Some(bot) = seat(btn.slot)
        {
            o.submit_msg(ClientMsg::ConfigureBot { slot: bot.slot, kind: bot.kind, run_here: btn.run_here });
        }
    }
}

/// "Use My Deck File" sends the menu's deck file as this seat's Commander
/// list and "Paste Deck" the clipboard's (the server validates it and names
/// any problem); "Stock Deck" sends an empty list, which goes back to the
/// seat's stock pod deck. A browser reads the clipboard asynchronously, so
/// the paste waits in `pasting` until the read lands.
#[allow(clippy::too_many_arguments)]
fn handle_lobby_deck_buttons(
    use_q: Query<&Interaction, (Changed<Interaction>, With<LobbyUseDeckButton>)>,
    paste_q: Query<&Interaction, (Changed<Interaction>, With<LobbyPasteDeckButton>)>,
    stock_q: Query<&Interaction, (Changed<Interaction>, With<LobbyStockDeckButton>)>,
    outbox: Option<Res<NetOutbox>>,
    fields: Option<Res<crate::menu::MenuFields>>,
    mut lobby: ResMut<LobbyState>,
    mut clipboard: ResMut<bevy::clipboard::Clipboard>,
    mut pasting: Local<Option<bevy::clipboard::ClipboardRead>>,
) {
    let Some(o) = outbox else { return };
    if stock_q.iter().any(|i| *i == Interaction::Pressed) {
        o.submit_msg(ClientMsg::SetLobbyDeck { decklist: String::new() });
    }
    if paste_q.iter().any(|i| *i == Interaction::Pressed) {
        *pasting = Some(clipboard.fetch_text());
    }
    if let Some(read) = pasting.as_mut()
        && let Some(result) = read.poll_result()
    {
        *pasting = None;
        match result {
            Ok(decklist) if !decklist.trim().is_empty() => o.submit_msg(ClientMsg::SetLobbyDeck { decklist }),
            _ => lobby.last_error = Some("the clipboard has no text — copy a decklist first".into()),
        }
    }
    if use_q.iter().any(|i| *i == Interaction::Pressed) {
        let path = fields.map(|f| f.deck_path.trim().to_string()).unwrap_or_default();
        if path.is_empty() {
            lobby.last_error = Some("set a deck file in the menu first".into());
            return;
        }
        match std::fs::read_to_string(&path) {
            Ok(decklist) => o.submit_msg(ClientMsg::SetLobbyDeck { decklist }),
            Err(e) => lobby.last_error = Some(format!("can't read {path}: {e}")),
        }
    }
}

// ── Input ───────────────────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn handle_lobby_buttons(
    mut commands: Commands,
    mut next_state: ResMut<NextState<AppState>>,
    outbox: Option<Res<NetOutbox>>,
    mut create_format: ResMut<LobbyCreateFormat>,
    new_table: Res<NewTable>,
    fmt_q: Query<&Interaction, (Changed<Interaction>, With<LobbyFormatCycleButton>)>,
    create_q: Query<&Interaction, (Changed<Interaction>, With<LobbyCreateButton>)>,
    refresh_q: Query<&Interaction, (Changed<Interaction>, With<LobbyRefreshButton>)>,
    back_q: Query<&Interaction, (Changed<Interaction>, With<LobbyBackButton>)>,
    add_bot_q: Query<&Interaction, (Changed<Interaction>, With<LobbyAddBotButton>)>,
    remove_bot_q: Query<&Interaction, (Changed<Interaction>, With<LobbyRemoveBotButton>)>,
    start_q: Query<&Interaction, (Changed<Interaction>, With<LobbyStartButton>)>,
    join_q: Query<(&Interaction, &LobbyRowJoinButton), Changed<Interaction>>,
    spectate_q: Query<(&Interaction, &SpectateRowButton), Changed<Interaction>>,
) {
    if fmt_q.iter().any(|i| *i == Interaction::Pressed) {
        create_format.0 = create_format.0.next();
    }
    if add_bot_q.iter().any(|i| *i == Interaction::Pressed)
        && let Some(o) = &outbox
    {
        o.submit_msg(ClientMsg::AddBotToLobby);
    }
    if remove_bot_q.iter().any(|i| *i == Interaction::Pressed)
        && let Some(o) = &outbox
    {
        o.submit_msg(ClientMsg::RemoveBotFromLobby);
    }
    if start_q.iter().any(|i| *i == Interaction::Pressed)
        && let Some(o) = &outbox
    {
        o.submit_msg(ClientMsg::StartLobby);
    }
    if create_q.iter().any(|i| *i == Interaction::Pressed)
        && let Some(o) = &outbox
    {
        o.submit_msg(create_lobby(create_format.0, new_table.0));
    }
    if refresh_q.iter().any(|i| *i == Interaction::Pressed)
        && let Some(o) = &outbox
    {
        o.submit_msg(ClientMsg::ListLobbies);
        o.submit_msg(ClientMsg::ListSpectatable);
    }
    for (interaction, btn) in &join_q {
        if *interaction == Interaction::Pressed
            && let Some(o) = &outbox
        {
            o.submit_msg(ClientMsg::JoinLobby { lobby_id: btn.0 });
        }
    }
    for (interaction, btn) in &spectate_q {
        if *interaction == Interaction::Pressed
            && let Some(o) = &outbox
        {
            o.submit_msg(ClientMsg::SpectateMatch { match_id: btn.0 });
        }
    }
    if back_q.iter().any(|i| *i == Interaction::Pressed) {
        // Disconnect and return to the menu. (Going to InGame instead keeps
        // the session.)
        commands.queue(hang_up);
        next_state.set(AppState::Menu);
    }
}

/// The server filled our lobby and started the match — leave the browser. The
/// net session is already live, so `start_net_session_from_menu` no-ops.
fn watch_match_start(lobby: Res<LobbyState>, mut next_state: ResMut<NextState<AppState>>) {
    if lobby.match_started {
        next_state.set(AppState::InGame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::net::{BotKind, LobbyBotInfo, LobbyFormat};

    #[test]
    fn member_list_names_each_submitted_deck() {
        let names = vec!["Ann".to_string(), "Bob".to_string()];
        assert_eq!(member_list(&names, &[Some("Krark + Rograkh".into()), None]), "Ann (Krark + Rograkh), Bob");
        // An older server sends no decks at all.
        assert_eq!(member_list(&names, &[]), "Ann, Bob");
    }

    /// The rules are the host's to set, and everyone else's to read.
    #[test]
    fn only_the_host_gets_the_table_settings() {
        use ShownTo::*;
        let rows = [Browsers, Members, Host, BrowsersAndHost, CommanderMembers];
        let shown_to = |joined: Option<(LobbyInfo, usize)>| {
            rows.into_iter().filter(|r| shown(*r, joined.as_ref())).collect::<Vec<_>>()
        };
        let lobby = |format: LobbyFormat| -> LobbyInfo {
            let info = serde_json::json!({ "id": 1, "name": "", "format": format, "players": 2, "capacity": 4 });
            serde_json::from_value(info).unwrap()
        };
        assert_eq!(shown_to(None), [Browsers, BrowsersAndHost]);
        assert_eq!(shown_to(Some((lobby(LobbyFormat::Modern), 0))), [Members, Host, BrowsersAndHost]);
        assert_eq!(shown_to(Some((lobby(LobbyFormat::Commander), 1))), [Members, CommanderMembers]);
        // Seat 0 left and a bot has it: the first player still there hosts.
        let mut handed_on = lobby(LobbyFormat::Modern);
        handed_on.bot_seats = vec![LobbyBotInfo { slot: 0, kind: BotKind::default(), runner: None, runner_name: None }];
        assert_eq!(shown_to(Some((handed_on, 1))), [Members, Host, BrowsersAndHost]);
    }
}
