//! On a server, before a match (`AppState::Lobby`): connecting to it, the
//! games on it ([`View::Games`]), and the table of the one you are in
//! ([`View::Table`]).
//!
//! The menu says where to and what for ([`Arrival`]). [`LobbyState`], kept
//! current by `poll_net`, says what is there; [`screen`] draws it, and a press
//! ([`Act`]) becomes a [`ClientMsg`]. When the server starts the match we hand
//! off to `AppState::InGame`: the connection is already live, so the in-game
//! setup is a no-op (see `menu::start_net_session_from_menu`).

use bevy::prelude::*;

use crabomination::invite::{self, JoinTarget};
use crabomination::net::{ClientMsg, LobbyInfo, TableSettings};

use crate::menu::{AppState, Arrival, LobbyConnect, MatchFormat, MenuFields, PendingLobbyServer};
use crate::net_plugin::{leave_match, LobbyState, NetConnection, NetInbox, NetOutbox, ResumeInfo, ServerLink};
use crate::online::Dial;
use crate::saved_decks::{SavedDeck, suggested_name};
use crate::ui_button::Interaction;
use crate::ui_kit::{FieldEntered, FieldFocus, TextField, TypingSet, not_typing};

mod screen;
use screen::{ChatField, CodeField};

pub struct LobbyUiPlugin;

impl Plugin for LobbyUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Visit>()
            .add_systems(OnEnter(AppState::Lobby), connect_to_lobby_server)
            .add_systems(OnExit(AppState::Lobby), (screen::despawn, |mut visit: ResMut<Visit>| *visit = Visit::default()))
            .add_systems(
                Update,
                (
                    arrive.run_if(|v: Res<Visit>| matches!(v.arriving, Some(Arriving::Dialing(..)))),
                    settle,
                    watch_connection,
                    watch_matches,
                    act.after(TypingSet),
                    // After the fields have read the "T" that this one is.
                    talk.run_if(not_typing).after(TypingSet),
                    send_chat.after(TypingSet),
                    hear_chat,
                    find_invite,
                    screen::show_view,
                    screen::fill_parts,
                    watch_match_start,
                )
                    .chain()
                    .run_if(in_state(AppState::Lobby)),
            );
    }
}

/// One visit to a server, from the menu and back or into a match.
#[derive(Resource, Default)]
struct Visit {
    arriving: Option<Arriving>,
    view: Option<View>,
    /// The list of games has been up, so that is where leaving one leads.
    /// Otherwise it is the menu: the player asked for this one game.
    seen_games: bool,
    /// The rules a new game starts with. Cheats start off each time.
    new_table: TableSettings,
    /// The invite to the table we are at.
    invite: Option<Invite>,
    /// The invite last copied.
    copied: Option<String>,
    /// Your saved decks that are legal in the table's format.
    decks: Vec<SavedDeck>,
    /// What was said at this table, as (who, what).
    chat: Vec<(String, String)>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct Invite {
    code: String,
    text: String,
    /// Only sure to work on this network.
    local: bool,
}

/// On the way to what the player came for.
enum Arriving {
    Dialing(Dial, LobbyConnect),
    /// Connected to the server at this address and waiting for its answer.
    Asked(String, Awaited),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Awaited {
    Games,
    /// The games, to join the one if there is just one.
    OnlyGame,
    Seat,
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum View {
    Connecting(String),
    Games,
    Table,
}

impl Visit {
    fn wants(&self, lobby: &LobbyState) -> View {
        match &self.arriving {
            Some(Arriving::Dialing(_, req)) => View::Connecting(req.addr.clone()),
            Some(Arriving::Asked(addr, _)) => View::Connecting(addr.clone()),
            None if lobby.joined.is_some() => View::Table,
            None => View::Games,
        }
    }
}

// ── Coming and going ─────────────────────────────────────────────────────────

/// Start connecting to the queued lobby server.
fn connect_to_lobby_server(
    mut pending: ResMut<PendingLobbyServer>,
    mut visit: ResMut<Visit>,
    mut next: ResMut<NextState<AppState>>,
) {
    *visit = Visit::default();
    match pending.0.take() {
        Some(req) => visit.arriving = Some(Arriving::Dialing(Dial::start(&req.addr), req)),
        None => next.set(AppState::Menu),
    }
}

/// Once connected: greet the server, and make or join the game the player came
/// for. Back to the menu, with the reason, if it can't be reached.
fn arrive(world: &mut World) {
    let Some(Arriving::Dialing(dial, req)) = world.resource_mut::<Visit>().arriving.take() else { return };
    let next = match dial.poll(world) {
        None => Arriving::Dialing(dial, req),
        Some(Ok(())) => {
            eprintln!("lobby: connected to {} as \"{}\"", req.addr, req.name);
            // Remember the server so a dropped lobby match can reconnect.
            world.resource_mut::<ResumeInfo>().server_addr = Some(req.addr.clone());
            let outbox = world.resource::<NetOutbox>();
            // The server answers this with its games.
            outbox.submit_msg(ClientMsg::JoinMatch { name: req.name });
            let awaited = match req.then {
                Arrival::Browse => Awaited::Games,
                Arrival::OnlyGame => Awaited::OnlyGame,
                Arrival::Join(code) => {
                    outbox.submit_msg(ClientMsg::JoinByCode { code });
                    Awaited::Seat
                }
                Arrival::Create(format) => {
                    outbox.submit_msg(new_game(format, TableSettings::default()));
                    Awaited::Seat
                }
                Arrival::PlayAgain(token) => {
                    outbox.submit_msg(ClientMsg::PlayAgain { token });
                    Awaited::Seat
                }
            };
            Arriving::Asked(req.addr, awaited)
        }
        Some(Err(e)) => {
            // "(os error 111)" is no help to a player.
            let why = e.split(" (os error").next().unwrap_or(&e);
            let message = if why.contains("lookup") {
                format!("There's no server called \"{}\". Check the address or invite.", req.addr)
            } else {
                format!("Couldn't connect to {}: {why}.", req.addr)
            };
            return leave_match(world, message);
        }
    };
    world.resource_mut::<Visit>().arriving = Some(next);
}

/// Stop saying "Connecting" when the server's answer is in, rather than flash
/// up its list of games on the way to one.
fn settle(mut visit: ResMut<Visit>, lobby: Res<LobbyState>, outbox: Option<Res<NetOutbox>>) {
    let Some(Arriving::Asked(_, awaited)) = &visit.arriving else { return };
    let mut seat = None;
    let settled = match awaited {
        Awaited::Games => lobby.listed,
        Awaited::OnlyGame => {
            seat = only_game(&lobby.lobbies);
            lobby.listed && seat.is_none()
        }
        Awaited::Seat => false,
    };
    if settled || lobby.joined.is_some() || lobby.last_error.is_some() {
        visit.arriving = None;
    } else if let (Some(lobby_id), Some(outbox)) = (seat, outbox) {
        outbox.submit_msg(ClientMsg::JoinLobby { lobby_id });
        if let Some(Arriving::Asked(_, awaited)) = &mut visit.arriving {
            *awaited = Awaited::Seat;
        }
    }
}

/// The one game there is to join, if there is just one.
fn only_game(lobbies: &[LobbyInfo]) -> Option<u64> {
    let mut open = lobbies.iter().filter(|l| screen::open_seats(l) > 0);
    open.next().filter(|_| open.next().is_none()).map(|l| l.id)
}

fn new_game(format: MatchFormat, settings: TableSettings) -> ClientMsg {
    ClientMsg::CreateLobby { name: format!("{} game", format.label()), format: format.to_lobby_format(), settings }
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
    world.insert_resource(LobbyState::default());
    world.insert_resource(ServerLink::default());
    world.insert_resource(ResumeInfo::default());
    world.remove_resource::<NetOutbox>();
    world.remove_resource::<NetInbox>();
}

fn back_to_menu(world: &mut World) {
    hang_up(world);
    world.resource_mut::<NextState<AppState>>().set(AppState::Menu);
}

/// Work out the invite to the table we are at.
fn find_invite(
    mut visit: ResMut<Visit>,
    lobby: Res<LobbyState>,
    resume: Res<ResumeInfo>,
    hosting: Res<crate::online::Hosting>,
) {
    let (Some((info, _)), Some(server)) = (&lobby.joined, &resume.server_addr) else { return };
    if info.code.is_empty() || visit.invite.as_ref().is_some_and(|i| i.code == info.code) {
        return;
    }
    let (text, local) = crate::online::invite_to(server, &info.code, &hosting);
    eprintln!("lobby: invite others with {text}");
    visit.invite = Some(Invite { code: info.code.clone(), text, local });
}

/// The server filled our game and started the match. The net session is
/// already live, so `start_net_session_from_menu` no-ops.
fn watch_match_start(lobby: Res<LobbyState>, mut next_state: ResMut<NextState<AppState>>) {
    if lobby.match_started {
        next_state.set(AppState::InGame);
    }
}

/// Seconds between looks at the matches being played: the server sends its
/// open games as they change, but these only when asked.
const MATCHES_EVERY: f32 = 5.0;

fn watch_matches(
    visit: Res<Visit>,
    time: Res<Time<Real>>,
    outbox: Option<Res<NetOutbox>>,
    mut wait: Local<f32>,
) {
    if visit.view != Some(View::Games) {
        *wait = 0.0;
        return;
    }
    *wait -= time.delta_secs();
    if *wait <= 0.0
        && let Some(outbox) = outbox
    {
        *wait = MATCHES_EVERY;
        outbox.submit_msg(ClientMsg::ListSpectatable);
    }
}

// ── What the buttons do ──────────────────────────────────────────────────────

/// What pressing a button does.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum Act {
    ToMenu,
    Create,
    /// By the code typed.
    JoinCode,
    Join(u64),
    Watch(u64),
    /// Of the game about to be made, or the host's own.
    ToggleCheats,
    TogglePrivate,
    /// How many seats a Commander table has.
    SetSeats(u8),
    /// How many seconds a player has for each move.
    SetTimer(u16),
    CopyInvite,
    Leave,
    Start,
    AddBot,
    /// Free this seat: of a player, a bot, or someone who isn't back yet.
    Remove(usize),
    /// Another kind of bot in this seat, run where this one is.
    NextBot(usize),
    /// Move this seat's bot to this machine or the server.
    RunBot { slot: usize, here: bool },
    PlaySaved(usize),
    PlayFile,
    /// The clipboard's: the only way to bring a deck in the browser build,
    /// which can't read a file.
    PlayPasted,
    PlayStock,
}

#[allow(clippy::too_many_arguments)]
fn act(
    mut commands: Commands,
    mut visit: ResMut<Visit>,
    mut lobby: ResMut<LobbyState>,
    fields: Res<MenuFields>,
    outbox: Option<Res<NetOutbox>>,
    link: Res<ServerLink>,
    buttons: Query<(&Interaction, &Act), Changed<Interaction>>,
    mut entered: MessageReader<FieldEntered>,
    codes: Query<(Entity, &TextField), With<CodeField>>,
    mut clipboard: ResMut<bevy::clipboard::Clipboard>,
    // A browser hands the clipboard over some frames later.
    mut pasting: Local<Option<bevy::clipboard::ClipboardRead>>,
) {
    if let Some(read) = pasting.as_mut()
        && let Some(result) = read.poll_result()
    {
        *pasting = None;
        match result {
            Ok(decklist) if !decklist.trim().is_empty() => {
                if let Some(o) = &outbox {
                    let name = suggested_name(&decklist, None);
                    o.submit_msg(ClientMsg::SetLobbyDeck { decklist, name });
                }
            }
            _ => lobby.last_error = Some("the clipboard has no text; copy a decklist first".into()),
        }
    }
    let pressed = buttons.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, act)| *act);
    let entered = entered.read().any(|e| codes.contains(e.0)).then_some(Act::JoinCode);
    let Some(act) = pressed.or(entered) else { return };
    if act == Act::ToMenu {
        commands.queue(back_to_menu);
        return;
    }
    let Some(outbox) = outbox else { return };
    if lobby.last_error.is_some() {
        lobby.last_error = None;
    }
    let settings = lobby.joined.as_ref().map_or(visit.new_table, |(info, _)| info.settings);
    let msg = match act {
        Act::ToMenu => return,
        Act::Create => new_game(fields.format, visit.new_table),
        Act::JoinCode => match codes.single().ok().and_then(|(_, code)| invite::parse(&code.text)) {
            Some(JoinTarget::Code(code) | JoinTarget::Invite { code, .. }) => ClientMsg::JoinByCode { code },
            _ => {
                lobby.last_error = Some("a code is five letters and digits, like K7QF2".into());
                return;
            }
        },
        Act::Join(lobby_id) => ClientMsg::JoinLobby { lobby_id },
        Act::Watch(match_id) => ClientMsg::SpectateMatch { match_id },
        Act::ToggleCheats | Act::TogglePrivate | Act::SetSeats(_) | Act::SetTimer(_) => {
            let settings = match act {
                Act::SetSeats(seats) => TableSettings { seats, ..settings },
                Act::SetTimer(move_seconds) => TableSettings { move_seconds, ..settings },
                Act::ToggleCheats => TableSettings { allow_cheats: !settings.allow_cheats, ..settings },
                _ => TableSettings { private: !settings.private, ..settings },
            };
            if lobby.joined.is_none() {
                visit.new_table = settings;
                return;
            }
            // The server tells everyone at the table, us included.
            ClientMsg::ConfigureLobby { settings }
        }
        Act::CopyInvite => {
            let invite = visit.invite.as_ref().map(|invite| invite.text.clone());
            match invite.clone().map(|text| clipboard.set_text(text)) {
                Some(Ok(())) => visit.copied = invite,
                _ => lobby.last_error = Some("can't reach the clipboard; read the invite out instead".into()),
            }
            return;
        }
        Act::Leave if visit.seen_games => ClientMsg::LeaveLobby,
        Act::Leave => {
            commands.queue(back_to_menu);
            return;
        }
        Act::Start => ClientMsg::StartLobby,
        Act::AddBot => ClientMsg::AddBotToLobby,
        // An older server takes away the last bot, which is then the only one
        // offered.
        Act::Remove(_) if !link.has_table_rules() => ClientMsg::RemoveBotFromLobby,
        Act::Remove(slot) => {
            let Some((info, me)) = &lobby.joined else { return };
            let name = match screen::seats(info, *me).get(slot) {
                Some(screen::Seat::Player { name, .. }) => Some(name.to_string()),
                Some(screen::Seat::Held(held)) => Some(held.name.clone()),
                Some(screen::Seat::Bot(_)) => None,
                Some(screen::Seat::Open) | None => return,
            };
            ClientMsg::RemoveFromLobby { slot, name }
        }
        Act::NextBot(slot) | Act::RunBot { slot, .. } => {
            let Some((info, me)) = &lobby.joined else { return };
            let Some(bot) = info.bot_seats.iter().find(|b| b.slot == slot) else { return };
            match act {
                Act::RunBot { here, .. } => ClientMsg::ConfigureBot { slot, kind: bot.kind, run_here: here },
                _ => ClientMsg::ConfigureBot { slot, kind: bot.kind.next(), run_here: bot.runner == Some(*me) },
            }
        }
        // The server checks the list and names any problem with it.
        Act::PlaySaved(i) => {
            let Some(deck) = visit.decks.get(i) else { return };
            ClientMsg::SetLobbyDeck { decklist: deck.text.clone(), name: deck.name.clone() }
        }
        Act::PlayFile => {
            let path = fields.deck_path.trim();
            match crate::deck_import::read_deck_file(path) {
                Ok(decklist) => {
                    let name = suggested_name(&decklist, Some(path.as_ref()));
                    ClientMsg::SetLobbyDeck { decklist, name }
                }
                Err(why) => {
                    lobby.last_error = Some(why);
                    return;
                }
            }
        }
        Act::PlayPasted => {
            *pasting = Some(clipboard.fetch_text());
            return;
        }
        // No list is a stock deck.
        Act::PlayStock => ClientMsg::SetLobbyDeck { decklist: String::new(), name: String::new() },
    };
    outbox.submit_msg(msg);
}

// ── Chat ─────────────────────────────────────────────────────────────────────

/// How much of the chat is kept: more than fits.
const CHAT_LINES: usize = 40;

/// The key that opens the chat in a match goes to the table's chat too.
fn talk(
    keyboard: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::keybinds::Keybinds>,
    fields: Query<Entity, With<ChatField>>,
    mut focus: ResMut<FieldFocus>,
) {
    if binds.just_pressed(&keyboard, crate::keybinds::Action::Chat)
        && let Ok(field) = fields.single()
    {
        focus.0 = Some(field);
    }
}

/// Enter says it, and stays for the next line; with nothing typed, it is done.
fn send_chat(
    mut entered: MessageReader<FieldEntered>,
    mut fields: Query<&mut TextField, With<ChatField>>,
    mut focus: ResMut<FieldFocus>,
    outbox: Option<Res<NetOutbox>>,
) {
    for FieldEntered(field) in entered.read() {
        let (Ok(mut line), Some(outbox)) = (fields.get_mut(*field), &outbox) else { continue };
        let text = std::mem::take(&mut line.text).trim().to_string();
        if !text.is_empty() {
            outbox.submit_msg(ClientMsg::Chat { text });
            focus.0 = Some(*field);
        }
    }
}

fn hear_chat(mut inbox: ResMut<crate::net_plugin::ChatInbox>, mut visit: ResMut<Visit>) {
    if inbox.0.is_empty() {
        return;
    }
    let said = inbox.0.drain(..).map(|(_seat, name, text)| (name, text));
    visit.chat.extend(said);
    let over = visit.chat.len().saturating_sub(CHAT_LINES);
    visit.chat.drain(..over);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::server::host::{HostOptions, LobbyHost};
    use std::time::{Duration, Instant};

    fn game(id: u64, players: usize) -> LobbyInfo {
        let info = serde_json::json!({ "id": id, "name": "", "format": "Modern", "players": players, "capacity": 2 });
        serde_json::from_value(info).unwrap()
    }

    #[test]
    fn a_server_with_one_open_game_needs_no_choosing() {
        assert_eq!(only_game(&[]), None);
        assert_eq!(only_game(&[game(7, 1)]), Some(7));
        assert_eq!(only_game(&[game(3, 2), game(7, 1)]), Some(7), "the other is full");
        assert_eq!(only_game(&[game(3, 1), game(7, 1)]), None);
        assert_eq!(only_game(&[game(3, 2)]), None);
    }

    /// A client on the lobby screen, without the screen.
    fn visitor(host: &LobbyHost, name: &str, then: Arrival) -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppState>()
            .init_resource::<Visit>()
            .init_resource::<Time<Real>>()
            .init_resource::<bevy::clipboard::Clipboard>()
            .init_resource::<MenuFields>()
            .init_resource::<crate::menu::MenuStatus>()
            .add_message::<FieldEntered>();
        crate::net_plugin::init_poll_resources(app.world_mut());
        let addr = host.local_addr().to_string();
        app.insert_resource(PendingLobbyServer(Some(LobbyConnect { addr, name: name.into(), then })))
            .add_systems(OnEnter(AppState::Lobby), connect_to_lobby_server)
            .add_systems(
                Update,
                (
                    crate::net_plugin::poll_net,
                    arrive.run_if(|v: Res<Visit>| matches!(v.arriving, Some(Arriving::Dialing(..)))),
                    settle,
                    act,
                )
                    .chain()
                    .run_if(in_state(AppState::Lobby)),
            );
        app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::Lobby);
        app
    }

    fn view(app: &App) -> View {
        app.world().resource::<Visit>().wants(app.world().resource::<LobbyState>())
    }

    /// Run the client until `done`, and list the views it went through.
    fn until(app: &mut App, done: impl Fn(&World) -> bool) -> Vec<View> {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut seen = vec![view(app)];
        while !done(app.world()) {
            assert!(Instant::now() < deadline, "in time; saw {seen:?}");
            app.update();
            let now = view(app);
            if seen.last() != Some(&now) {
                seen.push(now);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        seen
    }

    fn press(app: &mut App, act: Act) {
        app.world_mut().spawn((Interaction::Pressed, act));
    }

    fn players(world: &World) -> usize {
        world.resource::<LobbyState>().joined.as_ref().map_or(0, |(info, _)| info.players)
    }

    /// Picking someone's game off the network list goes straight to its table,
    /// without the list of one on the way, and so do an invite and hosting.
    /// Leaving goes back where the player came from.
    #[test]
    fn a_visit_goes_to_the_table_and_back_where_it_came_from() {
        let host = LobbyHost::start(HostOptions { port: 0, name: "test".into(), save_dir: None, announce: false })
            .unwrap();
        let mut ann = visitor(&host, "Ann", Arrival::Create(MatchFormat::Commander));
        let seen = until(&mut ann, |w| players(w) == 1 && w.resource::<Visit>().arriving.is_none());
        assert!(matches!(seen[..], [.., View::Connecting(_), View::Table]), "{seen:?}");
        assert!(!seen.contains(&View::Games) || seen[0] == View::Games, "{seen:?}");

        let mut bob = visitor(&host, "Bob", Arrival::OnlyGame);
        let seen = until(&mut bob, |w| players(w) == 2 && w.resource::<Visit>().arriving.is_none());
        assert!(matches!(seen[..], [.., View::Connecting(_), View::Table]), "{seen:?}");
        until(&mut ann, |w| players(w) == 2);

        // Bob never saw a list, so it's the menu he leaves for.
        press(&mut bob, Act::Leave);
        until(&mut bob, |w| *w.resource::<State<AppState>>().get() == AppState::Menu);
        until(&mut ann, |w| players(w) == 1);

        // Cleo came to look around, so she goes back to that.
        let mut cleo = visitor(&host, "Cleo", Arrival::Browse);
        until(&mut cleo, |w| w.resource::<LobbyState>().listed && w.resource::<Visit>().arriving.is_none());
        assert_eq!(view(&cleo), View::Games);
        cleo.world_mut().resource_mut::<Visit>().seen_games = true;
        let id = cleo.world().resource::<LobbyState>().lobbies[0].id;
        press(&mut cleo, Act::Join(id));
        until(&mut cleo, |w| players(w) == 2);
        assert_eq!(view(&cleo), View::Table);
        press(&mut cleo, Act::Leave);
        until(&mut cleo, |w| players(w) == 0);
        assert_eq!(view(&cleo), View::Games);
        assert_eq!(*cleo.world().resource::<State<AppState>>().get(), AppState::Lobby, "still connected");

        // A code nobody has leaves you at the list, which says so.
        let mut dan = visitor(&host, "Dan", Arrival::Join("AAAAA".into()));
        until(&mut dan, |w| w.resource::<Visit>().arriving.is_none() && w.resource::<LobbyState>().listed);
        assert_eq!(view(&dan), View::Games);
        assert!(dan.world().resource::<LobbyState>().last_error.as_ref().is_some_and(|e| e.contains("code")));
    }

    /// The match is over: both go back to the table they had, whoever is first,
    /// and each to their own seat.
    #[test]
    fn players_play_again_at_the_same_table() {
        let host = LobbyHost::start(HostOptions { port: 0, name: "test".into(), save_dir: None, announce: false })
            .unwrap();
        let table = |app: &App| app.world().resource::<LobbyState>().joined.clone().expect("at a table");
        let mut ann = visitor(&host, "Ann", Arrival::Create(MatchFormat::Modern));
        until(&mut ann, |w| players(w) == 1);
        let code = table(&ann).0.code;
        let mut bob = visitor(&host, "Bob", Arrival::OnlyGame);
        until(&mut bob, |w| players(w) == 2);
        until(&mut ann, |w| players(w) == 2);
        press(&mut ann, Act::Start);
        for app in [&mut ann, &mut bob] {
            until(app, |w| w.resource::<LobbyState>().match_started && w.resource::<ResumeInfo>().token.is_some());
            assert_eq!(app.world().resource::<ResumeInfo>().again, None, "it isn't over");
        }
        ann.world().resource::<NetOutbox>().submit(crabomination::game::GameAction::Concede);
        let [anns, bobs] = [ann, bob].map(|mut app| {
            until(&mut app, |w| w.resource::<ResumeInfo>().again.is_some());
            app.world().resource::<ResumeInfo>().again.clone().unwrap()
        });

        let mut bob = visitor(&host, "Bob", Arrival::PlayAgain(bobs));
        until(&mut bob, |w| players(w) == 1);
        let (info, me) = table(&bob);
        assert_eq!((info.code, me, info.held_seats[0].name.as_str()), (code, 1, "Ann"));
        let mut ann = visitor(&host, "Ann", Arrival::PlayAgain(anns));
        until(&mut ann, |w| players(w) == 2);
        let (info, me) = table(&ann);
        assert_eq!((me, info.member_names, info.held_seats), (0, vec!["Ann".to_string(), "Bob".into()], vec![]));
    }
}
