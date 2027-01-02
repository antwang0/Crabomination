//! On a server, before a match (`AppState::Lobby`): connecting to it, the
//! games on it ([`View::Games`]), and the table of the one you are in
//! ([`View::Table`]).
//!
//! The menu says where to and what for ([`Arrival`]). [`LobbyState`], kept
//! current by `poll_net`, says what is there; [`screen`] draws it, and a press
//! ([`Act`]) becomes a [`ClientMsg`]. When the server starts the match we hand
//! off to `AppState::InGame`: the connection is already live, so the in-game
//! setup is a no-op (see `menu::start_net_session_from_menu`).

use std::time::Duration;

use bevy::platform::time::Instant;
use bevy::prelude::*;

use crabomination::turn_draft::DraftStyle;
use crabomination::format::{CardPool, CommanderKind};
use crabomination::fra_mode::SealedSet;
use crabomination::house::HouseRules;
use crabomination::invite::{self, JoinTarget};
use crabomination::net::{ClientMsg, DraftStage, LobbyFormat, LobbyInfo, TableSettings};
use crabomination::server::lobby::HOLD_SEAT_FOR;
use crabomination::jumpstart;
use crabomination::variant::Variant;

use crate::deck_builder::{ToBuild, begun, unbuilt_pool};
use crate::deck_link::{Got, Incoming, is_link};
use crate::asides::Asides;
use crate::house::{HousePanel, HouseSet};
use crate::packs::{PackPicker, PacksPicked};
use crate::menu::{AppState, Arrival, LobbyConnect, MatchFormat, MenuFields, PendingLobbyServer};
use crate::net_plugin::{leave_match, Invitation, LobbyState, NetConnection, NetInbox, NetOutbox, RESUME_STORAGE_KEY, ResumeInfo, ServerLink};
use crate::online::{Dial, Reach, Router};
use crate::players::Players;
use crate::saved_decks::suggested_name;
use crate::sets;
use crate::systems::draft::draft_is_online;
use crate::systems::match_history::PlayedDeck;
use crate::systems::reactions::Muted;
use crate::ui_button::Interaction;
use crate::ui_kit::{FieldEntered, TextField, TypingSet};

mod aside;
mod cup;
mod own_deck;
mod screen;
mod talk;
use own_deck::OwnDeck;
use screen::CodeField;
pub(crate) use aside::{put_aside_button, table_put_aside};
pub(crate) use screen::{deck_clock, draft_line, others, sentence};
pub(crate) use talk::chat_button;

pub struct LobbyUiPlugin;

impl Plugin for LobbyUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Visit>()
            .init_resource::<Muted>()
            .add_plugins((talk::plugin, aside::plugin))
            .add_systems(OnEnter(AppState::Lobby), connect_to_lobby_server)
            .add_systems(OnExit(AppState::Lobby), (screen::despawn, end_visit, put_away_chooser))
            .add_systems(
                Update,
                (
                    arrive.run_if(|v: Res<Visit>| v.dialing()),
                    settle,
                    watch_matches,
                    act.after(TypingSet),
                    (find_invite, forget_asked),
                    bring_cube,
                    screen::show_view,
                    screen::fill_parts,
                    own_deck::show_chooser,
                )
                    .chain()
                    .run_if(in_state(AppState::Lobby)),
            )
            .add_systems(Update, (watch_connection, remember_seat, note_players, watch_match_start).chain().run_if(on_a_visit))
            .add_systems(Update, watch_draft.before(screen::show_view).run_if(in_state(AppState::Lobby).or_else(draft_is_online)))
            .add_systems(Update, call_back.run_if(in_state(AppState::DeckBuilder)))
            .add_systems(Update, (screen::show_clock, cup::show_clock).run_if(on_a_visit));
    }
}

/// The screens of a visit: at the table a player may be in the deck builder,
/// or in a draft.
fn on_a_visit(state: Res<State<AppState>>) -> bool {
    matches!(state.get(), AppState::Lobby | AppState::DeckBuilder | AppState::Drafting)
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
    /// Whom to send it to: they were picked in the menu.
    whom: Option<String>,
    /// Those on this server that we have invited to the table.
    asked: Vec<String>,
    /// Your saved decks that are legal in the table's format, and what that is.
    decks: Vec<OwnDeck>,
    decks_for: Option<MatchFormat>,
    /// They are up, to choose one from.
    choosing: bool,
    /// The table we host, by its code, and the list of the cube of ours that it
    /// has. Empty for the built-in one.
    cube: Option<(String, String)>,
    talk: talk::Talk,
    /// Our name.
    name: String,
    /// What the server knows us by at the table of the last match, for when the
    /// connection drops between two games.
    token: Option<String>,
    /// The deck that the table last had of ours, or the pool to build it from:
    /// a new pool is one to go and build from.
    our_deck: String,
    /// The connection dropped then or in a draft, and we are getting back.
    lost: Option<Instant>,
    /// The way back to our seat, as saved by [`remember_seat`].
    saved: Option<String>,
    /// Off to the menu, once the server has us off the table.
    leaving: bool,
}

impl Visit {
    /// What gets our seat at the table back: a draft at it gave us a new one.
    fn seat<'a>(&'a self, lobby: &'a LobbyState) -> Option<&'a String> {
        lobby.seat_token.as_ref().or(self.token.as_ref())
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct Invite {
    code: String,
    text: String,
    reach: Reach,
    /// How it went with the router by then.
    router: Option<Router>,
}

/// On the way to what the player came for.
enum Arriving {
    Dialing(Dial, LobbyConnect),
    /// It didn't work: again at this time.
    Waiting(Instant, LobbyConnect),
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
    /// To this server, or `None`: back to the table where a match goes on.
    Connecting(Option<String>),
    Games,
    Table(Stage),
}

/// What goes on at a table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    /// Others can join.
    Open,
    /// It has drafted or opened packs, and plays the decks, or is about to.
    Drafted,
    /// It is between two games of a match.
    Between,
    /// It plays a tournament, and we aren't in one of its matches.
    Event,
}

impl Stage {
    fn of(info: &LobbyInfo) -> Stage {
        match (&info.series, cup::on(info), &info.draft) {
            (Some(_), ..) => Stage::Between,
            (None, Some(_), _) => Stage::Event,
            (None, None, Some(_)) => Stage::Drafted,
            (None, None, None) => Stage::Open,
        }
    }
}

/// Seconds between tries to get back to a table.
const TRY_AGAIN_AFTER: Duration = Duration::from_secs(2);

impl Visit {
    fn dialing(&self) -> bool {
        matches!(self.arriving, Some(Arriving::Dialing(..) | Arriving::Waiting(..)))
    }

    fn wants(&self, lobby: &LobbyState) -> View {
        if self.leaving {
            return self.view.clone().unwrap_or(View::Games);
        }
        match &self.arriving {
            Some(_) if self.lost.is_some() => View::Connecting(None),
            Some(Arriving::Dialing(_, req) | Arriving::Waiting(_, req)) => View::Connecting(Some(req.addr.clone())),
            Some(Arriving::Asked(addr, _)) => View::Connecting(Some(addr.clone())),
            None => match &lobby.joined {
                Some((info, _)) => View::Table(Stage::of(info)),
                None => View::Games,
            },
        }
    }
}

// ── Coming and going ─────────────────────────────────────────────────────────

/// Start connecting to the queued lobby server. Without one the player is back
/// from the deck builder or a draft, on the server they never left.
fn connect_to_lobby_server(
    mut pending: ResMut<PendingLobbyServer>,
    mut visit: ResMut<Visit>,
    link: Res<ServerLink>,
    fields: Res<MenuFields>,
    mut next: ResMut<NextState<AppState>>,
) {
    match pending.0.take() {
        Some(req) => {
            let whom = req.whom.clone();
            let arriving = Some(Arriving::Dialing(Dial::start(&req.addr), req));
            *visit = Visit { arriving, whom, new_table: rules_of(&fields), ..default() };
        }
        None if link.remote && !link.lost || visit.arriving.is_some() => {}
        None => next.set(AppState::Menu),
    }
}

fn put_away_chooser(mut commands: Commands, mut visit: ResMut<Visit>, chooser: Query<Entity, With<own_deck::Chooser>>) {
    visit.choosing = false;
    for e in &chooser {
        commands.entity(e).despawn();
    }
}

fn end_visit(to: Res<State<AppState>>, mut visit: ResMut<Visit>) {
    if matches!(to.get(), AppState::DeckBuilder | AppState::Drafting) {
        visit.view = None;
    } else {
        *visit = Visit::default();
    }
}

/// The match is over for want of the other player, or the host has put the
/// decks away, or taken us off the table: there is nothing left to change a
/// deck for, and the lobby says what happened.
fn call_back(lobby: Res<LobbyState>, link: Res<ServerLink>, mut next: ResMut<NextState<AppState>>) {
    let gone = match &lobby.joined {
        Some((info, _)) => match Stage::of(info) {
            Stage::Between => false,
            Stage::Drafted => !matches!(info.draft, Some(DraftStage::Built { .. })),
            Stage::Open | Stage::Event => true,
        },
        None => link.remote,
    };
    if gone {
        next.set(AppState::Lobby);
    }
}

/// Go where the table goes: to the packs, then to the deck to build of them.
fn watch_draft(
    lobby: Res<LobbyState>,
    mut visit: ResMut<Visit>,
    state: Res<State<AppState>>,
    mut to_build: ResMut<ToBuild>,
    mut next: ResMut<NextState<AppState>>,
) {
    // `watch_connection` sees to the way out.
    if visit.leaving || visit.arriving.is_some() {
        return;
    }
    let draft = lobby.joined.as_ref().filter(|(info, _)| cup::on(info).is_none()).and_then(|(info, _)| info.draft.as_ref());
    if let Some(DraftStage::Built { your_deck, .. }) = draft
        && visit.our_deck != *your_deck
    {
        visit.our_deck.clone_from(your_deck);
        if begun(&lobby).is_some() || lobby.joined.as_ref().is_some_and(|(info, _)| unbuilt_pool(info).is_some()) {
            *to_build = ToBuild::Sideboard;
            next.set(AppState::DeckBuilder);
            return;
        }
    }
    match (state.get(), draft) {
        (AppState::Lobby, Some(DraftStage::Picking)) if lobby.draft.is_some() => next.set(AppState::Drafting),
        (AppState::Lobby, _) | (_, Some(DraftStage::Picking)) => {}
        (_, Some(DraftStage::Built { .. })) => {
            *to_build = ToBuild::Sideboard;
            next.set(AppState::DeckBuilder);
        }
        // There is no draft any more, or we aren't in it.
        (_, Some(DraftStage::Opening) | None) => next.set(AppState::Lobby),
    }
}

/// Give up our seat in the draft going on, from its screen.
pub(crate) fn leave_draft(world: &mut World) {
    if let Some(outbox) = world.get_resource::<NetOutbox>() {
        outbox.submit_msg(ClientMsg::LeaveLobby);
    }
    world.resource_scope(|world, mut asides: Mut<Asides>| {
        let lobby = world.resource::<LobbyState>();
        if aside::for_good(lobby) {
            asides.forget_seat(world.resource::<Visit>().seat(lobby));
        }
    });
    let mut visit = world.resource_mut::<Visit>();
    // Then to the list, where we came from there.
    visit.leaving = !visit.seen_games;
}

/// Once connected: greet the server, and make or join the game the player came
/// for. Back to the menu, with the reason, if it can't be reached.
fn arrive(world: &mut World) {
    let (dial, req) = match world.resource_mut::<Visit>().arriving.take() {
        Some(Arriving::Dialing(dial, req)) => (dial, req),
        Some(Arriving::Waiting(at, req)) if Instant::now() >= at => (Dial::start(&req.addr), req),
        other => {
            world.resource_mut::<Visit>().arriving = other;
            return;
        }
    };
    let next = match dial.poll(world) {
        None => Arriving::Dialing(dial, req),
        Some(Ok(())) => {
            eprintln!("lobby: connected to {} as \"{}\"", req.addr, req.name);
            // Remember the server so a dropped lobby match can reconnect.
            world.resource_mut::<ResumeInfo>().server_addr = Some(req.addr.clone());
            let mut visit = world.resource_mut::<Visit>();
            visit.name = req.name.clone();
            if let Arrival::PlayAgain(token) = &req.then {
                visit.token = Some(token.clone());
                // Not to be offered again if the answer is no.
                visit.saved = crate::storage::load(RESUME_STORAGE_KEY).filter(|s| s.lines().nth(1) == Some(token));
            }
            let settings = rules_of(world.resource::<MenuFields>());
            let outbox = world.resource::<NetOutbox>();
            // The server answers this with its games.
            outbox.submit_msg(ClientMsg::JoinMatch { name: req.name });
            let awaited = match req.then {
                Arrival::Browse => Awaited::Games,
                Arrival::OnlyGame => Awaited::OnlyGame,
                Arrival::Join(code) => {
                    outbox.submit_msg(world.resource::<Asides>().join(code));
                    Awaited::Seat
                }
                Arrival::TakeUp(token) => {
                    outbox.submit_msg(ClientMsg::TakeUp { token });
                    Awaited::Seat
                }
                Arrival::Create(format) => {
                    outbox.submit_msg(new_game(format, settings));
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
            } else if matches!(req.then, Arrival::TakeUp(_)) {
                "Nobody hosts that game right now. Try again when someone does, or paste the invite they send you.".into()
            } else {
                format!("Couldn't connect to {}: {why}.", req.addr)
            };
            return if world.resource::<Visit>().lost.is_some() {
                get_back(world, req, message)
            } else {
                leave_match(world, message)
            };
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
        visit.lost = None;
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

/// The rules of the games in the menu, as far as a table has the same.
fn rules_of(fields: &MenuFields) -> TableSettings {
    let drafts_pods = fields.format == MatchFormat::Commander(CommanderKind::Draft);
    TableSettings {
        cards: fields.pool,
        variant: fields.variant_in(fields.format),
        kind: fields.kind,
        set: if drafts_pods { SealedSet::Printed(fields.pod_set) } else { sets::sealed(fields.set) },
        style: fields.style,
        house: fields.house,
        ..Default::default()
    }
}

/// What a server that the `link` leads to can read of these.
fn readable(settings: TableSettings, link: &ServerLink) -> TableSettings {
    if link.speaks(settings.since()) {
        return settings;
    }
    TableSettings {
        kind: CommanderKind::default(),
        // That one is always drafted, and no other kind is.
        draft: settings.draft && settings.kind != CommanderKind::Draft,
        style: DraftStyle::default(),
        house: HouseRules::default(),
        tournament: false,
        set: match settings.set {
            SealedSet::Printed(_) => SealedSet::default(),
            set => set,
        },
        variant: if link.speaks(settings.variant.since()) { settings.variant } else { Variant::None },
        ..settings
    }
}

fn new_game(format: MatchFormat, settings: TableSettings) -> ClientMsg {
    ClientMsg::CreateLobby { name: format!("{} game", format.label()), format: format.to_lobby_format(), settings }
}

/// The server hung up, or never picked up: back to the menu, which says so. A
/// match or a draft that goes on at our table is worth getting back to.
fn watch_connection(
    link: Res<ServerLink>,
    lobby: Res<LobbyState>,
    visit: Res<Visit>,
    resume: Res<ResumeInfo>,
    mut commands: Commands,
) {
    // Once the match has started, `net_plugin` deals with it.
    let lost = link.remote && link.lost && !lobby.match_started;
    if visit.leaving {
        if lost || lobby.joined.is_none() {
            commands.queue(back_to_menu);
        }
        return;
    }
    if !lost {
        return;
    }
    let addr = resume.server_addr.clone().unwrap_or_else(|| "the server".into());
    let why = link.why_lost(&addr);
    let held = visit.lost.is_some() || lobby.joined.as_ref().is_some_and(|(info, _)| Stage::of(info) != Stage::Open);
    let token = visit.seat(&lobby).filter(|_| held).cloned();
    let name = visit.name.clone();
    commands.queue(move |world: &mut World| {
        hang_up(world);
        match token {
            Some(token) => get_back(world, LobbyConnect { addr, name, then: Arrival::PlayAgain(token), whom: None }, why),
            None => leave_match(world, why),
        }
    });
}

/// Save the way back to our seat (`net_plugin::RESUME_STORAGE_KEY`) while the
/// table has more in store for us, so that the menu can offer it if the game is
/// closed.
fn remember_seat(mut visit: ResMut<Visit>, lobby: Res<LobbyState>, resume: Res<ResumeInfo>) {
    // On the way there it is what we have; a match saves its own.
    if visit.arriving.is_some() || lobby.match_started {
        return;
    }
    let table = lobby.joined.as_ref().map(|(info, _)| info).filter(|info| Stage::of(info) != Stage::Open);
    let token = visit.seat(&lobby);
    let seat = match (table, token, &resume.server_addr) {
        (Some(info), Some(token), Some(addr)) => {
            Some(format!("{addr}\n{token}\n{}\ntable", MatchFormat::from(info).key()))
        }
        _ => None,
    };
    if visit.saved == seat {
        return;
    }
    match &seat {
        Some(seat) => _ = crate::storage::save(RESUME_STORAGE_KEY, seat),
        None => crate::storage::remove(RESUME_STORAGE_KEY),
    }
    visit.saved = seat;
}

/// Dial our table again, for as long as our seat there is held. Then it is the
/// menu, which says `why`.
fn get_back(world: &mut World, req: LobbyConnect, why: String) {
    let now = Instant::now();
    let mut visit = world.resource_mut::<Visit>();
    let wait = if visit.lost.is_some() { TRY_AGAIN_AFTER } else { Duration::ZERO };
    if now.duration_since(*visit.lost.get_or_insert(now)) >= HOLD_SEAT_FOR {
        return leave_match(world, why);
    }
    eprintln!("lobby: {why} Getting back to the table.");
    visit.arriving = Some(Arriving::Waiting(now + wait, req));
    let from = world.resource::<State<AppState>>().get().clone();
    if from == AppState::DeckBuilder {
        // Back to that too, if there is a deck to finish.
        world.resource_mut::<Visit>().our_deck.clear();
    }
    if from != AppState::Lobby {
        world.resource_mut::<NextState<AppState>>().set(AppState::Lobby);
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
    if std::mem::take(&mut *world.resource_mut::<Visit>()).saved.is_some() {
        crate::storage::remove(RESUME_STORAGE_KEY);
    }
    world.resource_mut::<NextState<AppState>>().set(AppState::Menu);
}

/// Work out the invite to the table we are at.
fn find_invite(
    mut visit: ResMut<Visit>,
    lobby: Res<LobbyState>,
    resume: Res<ResumeInfo>,
    hosting: Res<crate::online::Hosting>,
    mut clipboard: ResMut<bevy::clipboard::Clipboard>,
) {
    let (Some((info, _)), Some(server)) = (&lobby.joined, &resume.server_addr) else { return };
    let router = hosting.router();
    if info.code.is_empty() || visit.invite.as_ref().is_some_and(|i| i.code == info.code && i.router == router) {
        return;
    }
    let (text, reach) = crate::online::invite_to(server, &info.code, router.as_ref());
    eprintln!("lobby: invite others with {text}");
    // The router may have a better one in a moment.
    if visit.whom.is_some() && reach != Reach::Asking && clipboard.set_text(text.clone()).is_ok() {
        visit.copied = Some(text.clone());
    }
    visit.invite = Some(Invite { code: info.code.clone(), text, reach, router });
}

/// Bring the cube that is picked to the table we host, when that is a Cube game
/// that hasn't begun.
fn bring_cube(
    mut visit: ResMut<Visit>,
    lobby: Res<LobbyState>,
    fields: Res<MenuFields>,
    link: Res<ServerLink>,
    outbox: Option<Res<NetOutbox>>,
) {
    let (Some((info, me)), Some(outbox)) = (&lobby.joined, outbox) else { return };
    let ours = info.format == LobbyFormat::Cube && Stage::of(info) == Stage::Open && screen::hosts(info, *me);
    let had = visit.cube.as_ref().filter(|(code, _)| *code == info.code).map(|(_, list)| list.clone());
    if !ours || !link.has_variants() || had.is_some() && !fields.is_changed() {
        return;
    }
    let (name, list) = fields.own_cube().map(|cube| (cube.name.clone(), cube.list())).unwrap_or_default();
    // A table that we are back at has one already, maybe.
    if list != had.unwrap_or_default() {
        outbox.submit_msg(ClientMsg::SetCube { name, list: list.clone() });
    }
    visit.cube = Some((info.code.clone(), list));
}

/// The deck we have brought to the table, and its chance if we asked for it.
pub(crate) fn played_deck(world: &World) -> Option<PlayedDeck> {
    let lobby = world.get_resource::<LobbyState>()?;
    let (info, me) = lobby.joined.as_ref()?;
    let label = screen::own_label(info, *me)?;
    // A table for Commander goes by what leads the deck, not by its name.
    let saved = if info.format == LobbyFormat::Commander { crate::saved_decks::load_all() } else { Vec::new() };
    let name = saved.into_iter().find(|deck| deck.commanders() == label).map(|deck| deck.name.to_string());
    let odds = match &info.odds {
        crabomination::net::Odds::Shown(odds) => odds.get(*me).copied(),
        _ => None,
    };
    let name = name.unwrap_or_else(|| label.to_string());
    let list = crate::saved_decks::find(&name).map(|deck| crate::deck_versions::print_of(&deck.text));
    Some(PlayedDeck { name, list, odds })
}

/// The server filled our game and started the match. The net session is
/// already live, so `start_net_session_from_menu` no-ops.
fn watch_match_start(
    lobby: Res<LobbyState>,
    visit: Res<Visit>,
    mut asides: ResMut<Asides>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    if lobby.match_started {
        // What we were known by at the table isn't good for coming back to it
        // another day: the game has something else for that.
        asides.forget_seat(visit.seat(&lobby));
        next_state.set(AppState::InGame);
    }
}

/// Remember whom the player plays with.
fn note_players(
    lobby: Res<LobbyState>,
    resume: Res<ResumeInfo>,
    mut players: ResMut<Players>,
    mut seen: Local<bool>,
) {
    if !lobby.match_started {
        *seen = false;
        return;
    }
    if let (Some((info, me)), Some(server)) = (&lobby.joined, &resume.server_addr)
        && !std::mem::replace(&mut *seen, true)
    {
        players.play(info, *me, server);
    }
}

/// The other players at the table of the one in seat `me`.
pub(crate) fn other_players(info: &LobbyInfo, me: usize) -> Vec<&str> {
    let players = screen::seats(info, me).into_iter();
    players
        .filter_map(|seat| match seat {
            screen::Seat::Player { name, you: false, .. } => Some(name),
            _ => None,
        })
        .collect()
}

/// Someone we invited can be asked again once they have been away.
fn forget_asked(mut visit: ResMut<Visit>, lobby: Res<LobbyState>) {
    if lobby.is_changed() && !visit.asked.is_empty() {
        visit.asked.retain(|name| lobby.around.contains(name));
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
    /// Play on in that match for the bot in this seat.
    TakeSeat { match_id: u64, seat: usize },
    /// Join the table that this invitation is to, or put it away.
    Answer { nth: usize, join: bool },
    /// Invite the one that is `.0` in the list of those on this server.
    Invite(usize),
    /// Of the game about to be made, or the host's own.
    ToggleCheats,
    ToggleBeyond,
    ToggleLatecomers,
    /// The highest bracket for a Commander deck, 0 for any.
    SetBracket(u8),
    /// The cards of a Constructed game.
    SetCards(CardPool),
    /// Which Commander.
    SetKind(CommanderKind),
    /// How they draft.
    SetStyle(DraftStyle),
    SetVariant(Variant),
    /// The seat of the archenemy or an emperor, from 1, or 0 for any.
    SetLead(u8),
    TogglePrivate,
    ToggleMatch,
    ToggleDraft,
    ToggleTournament,
    SetSeats(u8),
    /// Show the sets whose packs there are for Sealed, and make it this one's.
    ChooseSet,
    SetPacks(SealedSet),
    /// Show the packs of Jumpstart to pick from, and play these, or whichever.
    ChoosePacks,
    PlayPacks(Option<[usize; 2]>),
    /// Show the rules of the house, and make them these.
    House,
    SetHouse(HouseRules),
    /// How many seconds a player has for each move.
    SetTimer(u16),
    SetBuildTime(u8),
    CopyInvite,
    /// The one for a friend who has IPv6.
    CopyOther,
    Leave,
    Start,
    AddBot,
    /// Free this seat: of a player, a bot, or someone who isn't back yet.
    Remove(usize),
    /// Don't show what this seat's player says, or do again.
    Mute(usize),
    /// Show how likely each deck is to win, or don't.
    WinOdds(bool),
    /// Another kind of bot in this seat, run where this one is.
    NextBot(usize),
    /// Move this seat's bot to this machine or the server.
    RunBot { slot: usize, here: bool },
    /// Show the decks to choose from, or put them away.
    ChooseDeck(bool),
    PlaySaved(usize),
    PlayFile,
    /// The clipboard's: the only way to bring a deck in the browser build,
    /// which can't read a file.
    PlayPasted,
    PlayStock,
    // After a draft, or packs.
    /// Put the decks away, for the next.
    NewDraft,
    // Before a game with decks we have, of a match or drafted.
    /// Go first in the next one, or second.
    GoFirst(bool),
    Sideboard,
    /// For the next game, or not yet.
    Ready(bool),
}

/// The panels that settings are chosen in.
#[derive(bevy::ecs::system::SystemParam)]
struct Panels<'w, 's> {
    sets: ResMut<'w, sets::SetPicker>,
    house: ResMut<'w, HousePanel>,
    packs: ResMut<'w, PackPicker>,
    packs_picked: MessageReader<'w, 's, PacksPicked>,
    set_picked: MessageReader<'w, 's, sets::SetPicked>,
    house_set: MessageReader<'w, 's, HouseSet>,
}

impl Panels<'_, '_> {
    fn chosen(&mut self) -> Option<Act> {
        let house = self.house_set.read().last().map(|HouseSet(rules)| Act::SetHouse(*rules));
        let packs = self.packs_picked.read().last().map(|PacksPicked(packs)| Act::PlayPacks(*packs));
        self.set_picked.read().last().map(|sets::SetPicked(code)| Act::SetPacks(sets::sealed(*code))).or(house).or(packs)
    }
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
    mut muted: ResMut<Muted>,
    mut asides: ResMut<Asides>,
    mut resume: ResMut<ResumeInfo>,
    mut panels: Panels,
    // A browser hands the clipboard over some frames later.
    mut incoming: Local<Option<Incoming>>,
) {
    if let Some(got) = incoming.as_mut().and_then(Incoming::poll) {
        match got {
            Got::Soon(what) => lobby.last_error = Some(what),
            Got::Not(why) => {
                *incoming = None;
                lobby.last_error = Some(why);
            }
            Got::List(decklist) => {
                *incoming = None;
                lobby.last_error = None;
                if let Some(o) = &outbox {
                    let name = suggested_name(&decklist, None);
                    o.submit_msg(ClientMsg::SetLobbyDeck { decklist, name });
                }
            }
        }
    }
    let pressed = buttons.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, act)| *act);
    let entered = entered.read().any(|e| codes.contains(e.0)).then_some(Act::JoinCode);
    let Some(act) = pressed.or(entered).or(panels.chosen()) else { return };
    if act == Act::ToMenu {
        commands.queue(back_to_menu);
        return;
    }
    let Some(outbox) = outbox else { return };
    if lobby.last_error.is_some() {
        lobby.last_error = None;
    }
    if let Act::PlaySaved(_) | Act::PlayFile | Act::PlayPasted | Act::PlayStock = act {
        visit.choosing = false;
    }
    let settings = lobby.joined.as_ref().map_or(visit.new_table, |(info, _)| info.settings);
    if act == Act::Leave && aside::for_good(&lobby) {
        asides.forget_seat(visit.seat(&lobby));
    }
    let msg = match act {
        Act::ToMenu => return,
        Act::ChooseDeck(open) => {
            visit.choosing = open;
            return;
        }
        Act::ChooseSet => return panels.sets.open(settings.set.code()),
        Act::ChoosePacks => {
            let own = lobby.joined.as_ref().and_then(|(info, me)| screen::own_label(info, *me));
            return panels.packs.open(own.and_then(jumpstart::by_name));
        }
        Act::PlayPacks(packs) => {
            let list = |packs| (jumpstart::list(packs), jumpstart::name(packs));
            let (decklist, name) = packs.map(list).unwrap_or_default();
            ClientMsg::SetLobbyDeck { decklist, name }
        }
        Act::House => {
            let format = lobby.joined.as_ref().map_or(fields.format.to_lobby_format(), |(info, _)| info.format);
            let commanders = format == LobbyFormat::Commander && settings.kind.commander_damage().is_some();
            return panels.house.open(settings.house, commanders);
        }
        Act::Create if !link.speaks(fields.format.to_lobby_format().since()) => {
            let what = fields.format.to_lobby_format().label();
            lobby.last_error = Some(format!("this server runs an older version of the game, which has no {what}"));
            return;
        }
        Act::Create => {
            let rules = screen::tidy(fields.format.to_lobby_format(), visit.new_table);
            new_game(fields.format, readable(rules, &link))
        }
        Act::JoinCode => match codes.single().ok().and_then(|(_, code)| invite::parse(&code.text)) {
            Some(JoinTarget::Code(code) | JoinTarget::Invite { code, .. }) => asides.join(code),
            _ => {
                lobby.last_error = Some("a code is five letters and digits, like K7QF2".into());
                return;
            }
        },
        Act::Join(lobby_id) => ClientMsg::JoinLobby { lobby_id },
        Act::Watch(match_id) => {
            // From a tournament's table, one goes back there.
            let event = lobby.joined.as_ref().is_some_and(|(info, _)| cup::on(info).is_some());
            resume.hall = visit.seat(&lobby).filter(|_| event).cloned();
            ClientMsg::SpectateMatch { match_id }
        }
        Act::TakeSeat { match_id, seat } => ClientMsg::TakeSeat { match_id, seat },
        Act::Answer { nth, join } => {
            if nth >= lobby.invited.len() {
                return;
            }
            let Invitation { code, .. } = lobby.invited.remove(nth);
            if !join {
                return;
            }
            ClientMsg::JoinByCode { code }
        }
        Act::Invite(nth) => {
            let Some(name) = lobby.around.get(nth).cloned() else { return };
            visit.asked.push(name.clone());
            ClientMsg::Invite { name }
        }
        Act::ToggleCheats
        | Act::ToggleBeyond
        | Act::ToggleLatecomers
        | Act::SetBracket(_)
        | Act::SetCards(_)
        | Act::SetKind(_)
        | Act::SetStyle(_)
        | Act::SetHouse(_)
        | Act::SetVariant(_)
        | Act::SetLead(_)
        | Act::TogglePrivate
        | Act::ToggleMatch
        | Act::ToggleDraft
        | Act::ToggleTournament
        | Act::SetSeats(_)
        | Act::SetPacks(_)
        | Act::SetTimer(_)
        | Act::SetBuildTime(_) => {
            let settings = match act {
                Act::SetSeats(seats) => TableSettings { seats, ..settings },
                Act::SetPacks(set) => TableSettings { set, ..settings },
                Act::SetTimer(move_seconds) => TableSettings { move_seconds, ..settings },
                Act::SetBuildTime(build_minutes) => TableSettings { build_minutes, ..settings },
                Act::ToggleCheats => TableSettings { allow_cheats: !settings.allow_cheats, ..settings },
                Act::ToggleBeyond => TableSettings { no_universes_beyond: !settings.no_universes_beyond, ..settings },
                Act::ToggleLatecomers => TableSettings { no_latecomers: !settings.no_latecomers, ..settings },
                Act::SetBracket(max_bracket) => TableSettings { max_bracket, ..settings },
                Act::SetCards(cards) => TableSettings { cards, ..settings },
                // A draft has packs, and those of the last one were fine.
                Act::SetKind(kind @ CommanderKind::Draft) => {
                    TableSettings { kind, set: SealedSet::Printed(fields.pod_set), ..settings }
                }
                Act::SetKind(kind) => TableSettings { kind, ..settings },
                Act::SetStyle(style) => TableSettings { style, ..settings },
                Act::SetHouse(house) => TableSettings { house, ..settings },
                // Who leads was about the other one.
                Act::SetVariant(variant) => TableSettings { variant, lead: 0, ..settings },
                Act::SetLead(lead) => TableSettings { lead, ..settings },
                Act::ToggleMatch => TableSettings { best_of_three: !settings.best_of_three, ..settings },
                Act::ToggleDraft => TableSettings { draft: !settings.draft, ..settings },
                // It has other sizes, and none of the variants.
                Act::ToggleTournament => TableSettings {
                    tournament: !settings.tournament,
                    seats: 0,
                    variant: Variant::None,
                    lead: 0,
                    ..settings
                },
                _ => TableSettings { private: !settings.private, ..settings },
            };
            if lobby.joined.is_none() {
                visit.new_table = settings;
                return;
            }
            // The server tells everyone at the table, us included.
            ClientMsg::ConfigureLobby { settings }
        }
        Act::CopyInvite | Act::CopyOther => {
            let invite = visit.invite.as_ref().and_then(|invite| match &invite.reach {
                Reach::Refused(_, other) if act == Act::CopyOther => other.clone(),
                _ => Some(invite.text.clone()),
            });
            match invite.clone().map(|text| clipboard.set_text(text)) {
                Some(Ok(())) => visit.copied = invite,
                _ => lobby.last_error = Some("can't reach the clipboard; read the invite out instead".into()),
            }
            return;
        }
        // Whoever gives up a match of a tournament is still in that.
        Act::Leave if lobby.joined.as_ref().is_some_and(|(info, _)| cup::duel(info)) => {
            outbox.submit_msg(ClientMsg::LeaveLobby);
            let Some(token) = visit.seat(&lobby).cloned() else { return };
            ClientMsg::PlayAgain { token }
        }
        Act::Leave if visit.seen_games => ClientMsg::LeaveLobby,
        // Or the server would hold the seat, and the other player wait.
        Act::Leave if lobby.joined.as_ref().is_some_and(|(info, _)| Stage::of(info) != Stage::Open) => {
            visit.leaving = true;
            ClientMsg::LeaveLobby
        }
        Act::Leave => {
            commands.queue(back_to_menu);
            return;
        }
        Act::Start => ClientMsg::StartLobby,
        Act::NewDraft => ClientMsg::NewDraft,
        Act::WinOdds(show) => ClientMsg::WinOdds { show },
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
        Act::Mute(slot) => {
            let Some((info, me)) = &lobby.joined else { return };
            if let Some(screen::Seat::Player { name, .. }) = screen::seats(info, *me).get(slot) {
                muted.toggle(slot, name);
            }
            return;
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
            ClientMsg::SetLobbyDeck { decklist: deck.saved.text.clone(), name: deck.saved.name.clone() }
        }
        Act::PlayFile => {
            let path = fields.deck_path.trim();
            if is_link(path) {
                *incoming = Some(Incoming::Text(path.into()));
                return;
            }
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
            *incoming = Some(Incoming::Clipboard(clipboard.fetch_text()));
            return;
        }
        // No list is a stock deck.
        Act::PlayStock => ClientMsg::SetLobbyDeck { decklist: String::new(), name: String::new() },
        Act::GoFirst(_) | Act::Ready(_) | Act::Sideboard => {
            let Some((info, me)) = &lobby.joined else { return };
            let ready = screen::ready(info).get(*me) == Some(&true);
            let go_first = info.series.as_ref().is_none_or(|series| series.first == *me);
            match act {
                Act::GoFirst(go_first) => ClientMsg::NextGame { ready, go_first },
                Act::Ready(ready) => ClientMsg::NextGame { ready, go_first },
                _ => {
                    commands.insert_resource(ToBuild::Sideboard);
                    commands.set_state(AppState::DeckBuilder);
                    if !ready {
                        return;
                    }
                    // Or the game might start without the changes.
                    ClientMsg::NextGame { ready: false, go_first }
                }
            }
        }
    };
    outbox.submit_msg(msg);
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
        visitor_at(&host.local_addr().to_string(), name, then)
    }

    fn visitor_at(addr: &str, name: &str, then: Arrival) -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppState>()
            .init_resource::<Visit>()
            .init_resource::<Muted>()
            .init_resource::<Time<Real>>()
            .init_resource::<Time>()
            .init_resource::<bevy::clipboard::Clipboard>()
            .init_resource::<MenuFields>()
            .init_resource::<crate::menu::MenuStatus>()
            .init_resource::<crate::menu::PendingDraft>()
            .init_resource::<crate::runs::Runs>()
            .init_resource::<ToBuild>()
            .init_resource::<sets::SetPicker>()
            .init_resource::<HousePanel>()
            .init_resource::<PackPicker>()
            .add_message::<PacksPicked>()
            .add_message::<sets::SetPicked>()
            .add_message::<HouseSet>()
            .add_message::<FieldEntered>();
        crate::net_plugin::init_poll_resources(app.world_mut());
        app.insert_resource(PendingLobbyServer(Some(LobbyConnect { addr: addr.into(), name: name.into(), then, whom: None })))
            .add_systems(OnEnter(AppState::Lobby), connect_to_lobby_server)
            .add_systems(OnExit(AppState::Lobby), end_visit)
            .add_systems(Update, (watch_connection, remember_seat).chain().run_if(not(in_state(AppState::InGame))))
            .add_systems(Update, (crate::net_plugin::poll_net, call_back).run_if(in_state(AppState::DeckBuilder)))
            .add_systems(OnEnter(AppState::Drafting), crate::systems::draft::begin)
            .add_systems(Update, crate::net_plugin::poll_net.run_if(in_state(AppState::Drafting)))
            .init_resource::<Players>()
            .init_resource::<Asides>()
            .add_systems(Update, (note_players, forget_asked).run_if(on_a_visit))
            .add_systems(Update, watch_draft.run_if(in_state(AppState::Lobby).or_else(draft_is_online)))
            .add_systems(
                Update,
                (
                    crate::net_plugin::poll_net,
                    arrive.run_if(|v: Res<Visit>| v.dialing()),
                    settle,
                    act,
                )
                    .chain()
                    .run_if(in_state(AppState::Lobby)),
            );
        app.add_systems(Update, talk::hear.run_if(on_a_visit));
        // Each thread has its own place to save things here.
        app.edit_schedule(Update, |s| _ = s.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new()));
        app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::Lobby);
        app
    }

    fn view(app: &App) -> View {
        app.world().resource::<Visit>().wants(app.world().resource::<LobbyState>())
    }

    /// Run the client until `done`, and list the views it went through.
    #[track_caller]
    fn until(app: &mut App, done: impl Fn(&World) -> bool) -> Vec<View> {
        // Opening packs, a bot builds decks too: 12 s alone, and over 60 in a
        // full suite run beside other builds.
        let deadline = Instant::now() + Duration::from_secs(240);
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
        let mut ann = visitor(&host, "Ann", Arrival::Create(MatchFormat::COMMANDER));
        let seen = until(&mut ann, |w| players(w) == 1 && w.resource::<Visit>().arriving.is_none());
        assert!(matches!(seen[..], [.., View::Connecting(_), View::Table(_)]), "{seen:?}");
        assert!(!seen.contains(&View::Games) || seen[0] == View::Games, "{seen:?}");

        let mut bob = visitor(&host, "Bob", Arrival::OnlyGame);
        let seen = until(&mut bob, |w| players(w) == 2 && w.resource::<Visit>().arriving.is_none());
        assert!(matches!(seen[..], [.., View::Connecting(_), View::Table(_)]), "{seen:?}");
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
        assert_eq!(view(&cleo), View::Table(Stage::Open));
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

    /// Cleo looks for a game. Ann, who has a private one, sees her and asks her
    /// in; and once they play, each has the other among those they know.
    #[test]
    fn someone_on_the_server_can_be_invited() {
        let host = LobbyHost::start(HostOptions { port: 0, name: "test".into(), save_dir: None, announce: false })
            .unwrap();
        let mut ann = visitor(&host, "Ann", Arrival::Create(MatchFormat::default()));
        until(&mut ann, |w| players(w) == 1 && w.resource::<Visit>().arriving.is_none());
        press(&mut ann, Act::TogglePrivate);
        let mut cleo = visitor(&host, "Cleo", Arrival::Browse);
        until(&mut cleo, |w| w.resource::<LobbyState>().listed && w.resource::<Visit>().arriving.is_none());
        until(&mut ann, |w| w.resource::<LobbyState>().around == ["Cleo"]);
        press(&mut ann, Act::Invite(0));
        until(&mut ann, |w| w.resource::<Visit>().asked == ["Cleo"]);
        until(&mut cleo, |w| w.resource::<LobbyState>().invited.len() == 1);
        assert_eq!(cleo.world().resource::<LobbyState>().invited[0].by, "Ann");
        press(&mut cleo, Act::Answer { nth: 0, join: true });
        until(&mut cleo, |w| players(w) == 2);
        assert!(cleo.world().resource::<LobbyState>().invited.is_empty());
        until(&mut ann, |w| players(w) == 2 && w.resource::<Visit>().asked.is_empty());
        press(&mut ann, Act::Start);
        for (app, other) in [(&mut ann, "Cleo"), (&mut cleo, "Ann")] {
            until(app, |w| w.resource::<Players>().find(other).is_some());
            let known = app.world().resource::<Players>().find(other).unwrap();
            assert_eq!((known.games, known.server.as_str()), (1, ""), "on this computer's server");
        }
    }

    fn table(app: &App) -> (LobbyInfo, usize) {
        app.world().resource::<LobbyState>().joined.clone().expect("at a table")
    }

    /// The match the player is between two games of.
    fn series(world: &World) -> Option<&crabomination::net::SeriesInfo> {
        world.resource::<LobbyState>().joined.as_ref()?.0.series.as_ref()
    }

    fn at(state: AppState) -> impl Fn(&World) -> bool {
        move |w| *w.resource::<State<AppState>>().get() == state
    }

    /// The format comes last, and with it the way back is saved again: two
    /// visitors of one test save it in the same place.
    fn started(world: &World) -> bool {
        world.resource::<LobbyState>().match_started
            && world.resource::<ResumeInfo>().token.is_some()
            && world.resource::<ServerLink>().format.is_some()
    }

    /// The match they are in begins, and Ann gives it up at once: what each
    /// goes back to the table with.
    fn concede(mut ann: App, mut bob: App) -> [String; 2] {
        for app in [&mut ann, &mut bob] {
            until(app, started);
            assert_eq!(app.world().resource::<ResumeInfo>().again, None, "it isn't over");
        }
        ann.world().resource::<NetOutbox>().submit(crabomination::game::GameAction::Concede);
        [ann, bob].map(|mut app| {
            until(&mut app, |w| w.resource::<ResumeInfo>().again.is_some());
            app.world().resource::<ResumeInfo>().again.clone().unwrap()
        })
    }

    /// The match is over: both go back to the table they had, whoever is first,
    /// and each to their own seat.
    #[test]
    fn players_play_again_at_the_same_table() {
        let host = LobbyHost::start(HostOptions { port: 0, name: "test".into(), save_dir: None, announce: false })
            .unwrap();
        let mut ann = visitor(&host, "Ann", Arrival::Create(MatchFormat::default()));
        until(&mut ann, |w| players(w) == 1);
        let code = table(&ann).0.code;
        let mut bob = visitor(&host, "Bob", Arrival::OnlyGame);
        until(&mut bob, |w| players(w) == 2);
        until(&mut ann, |w| players(w) == 2);
        // The muted don't show, and the rest do.
        let say = |app: &App, text: &str| {
            app.world().resource::<NetOutbox>().submit_msg(ClientMsg::Chat { text: text.into() });
        };
        press(&mut ann, Act::Mute(1));
        until(&mut ann, |w| w.resource::<Muted>().is(1, "Bob"));
        say(&bob, "Hello?");
        until(&mut bob, |w| w.resource::<Visit>().talk.said.len() == 1);
        say(&ann, "Quiet here.");
        until(&mut ann, |w| !w.resource::<Visit>().talk.said.is_empty());
        assert_eq!(ann.world().resource::<Visit>().talk.said, [("Ann".to_string(), "Quiet here.".to_string())]);
        press(&mut ann, Act::Start);
        let [anns, bobs] = concede(ann, bob);

        let mut bob = visitor(&host, "Bob", Arrival::PlayAgain(bobs));
        until(&mut bob, |w| players(w) == 1);
        let (info, me) = table(&bob);
        assert_eq!((info.code, me, info.held_seats[0].name.as_str()), (code, 1, "Ann"));
        let mut ann = visitor(&host, "Ann", Arrival::PlayAgain(anns));
        until(&mut ann, |w| players(w) == 2);
        let (info, me) = table(&ann);
        assert_eq!((me, info.member_names, info.held_seats), (0, vec!["Ann".to_string(), "Bob".into()], vec![]));
    }

    /// Ann hosts, and has to go: the game goes on at Bob's, who comes to it by
    /// himself, and Ann can come back to it there.
    #[test]
    fn the_game_goes_on_when_its_host_leaves() {
        use crate::handover::{self, Goodbye, MovingOn, Then};
        use crate::online::Hosting;
        let dir = std::env::temp_dir().join(format!("crab-client-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let [mut anns, bobs] = ["ann", "bob"].map(|who| Hosting::keeping(dir.join(who)));
        let addr = anns.start(0, "Ann", false).unwrap();
        let there = |name: &str, then, hosting| {
            let mut app = visitor_at(&addr, name, then);
            app.insert_resource(hosting)
                .init_resource::<Goodbye>()
                .init_resource::<MovingOn>()
                .add_message::<AppExit>()
                .add_message::<bevy::window::WindowCloseRequested>()
                .add_systems(Update, (handover::close_window, handover::say_goodbye).chain())
                .add_systems(
                    Update,
                    (crate::net_plugin::poll_net, handover::go_along, handover::answer_moving, crate::net_plugin::maybe_reconnect)
                        .chain()
                        .run_if(in_state(AppState::InGame)),
                );
            app
        };
        let mut ann = there("Ann", Arrival::Create(MatchFormat::default()), anns);
        until(&mut ann, |w| players(w) == 1);
        let mut bob = there("Bob", Arrival::OnlyGame, bobs);
        for app in [&mut bob, &mut ann] {
            until(app, |w| players(w) == 2);
        }
        press(&mut ann, Act::Start);
        let at = |w: &World| w.resource::<ResumeInfo>().server_addr.clone();
        let in_game = |w: &World| started(w) && w.resource::<crate::net_plugin::CurrentView>().0.is_some();
        for app in [&mut ann, &mut bob] {
            until(app, in_game);
            app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::InGame);
        }
        let company = |w: &World| w.resource::<Hosting>().company(w.resource::<ResumeInfo>().token.as_deref());
        until(&mut ann, |w| company(w) == ["Bob"]);

        // Closing the window asks.
        let window = ann.world_mut().spawn_empty().id();
        ann.world_mut().write_message(bevy::window::WindowCloseRequested { window });
        until(&mut ann, |w| w.resource::<Goodbye>().is_open());
        ann.world_mut().spawn((Interaction::Pressed, handover::Press::HandOver));
        ann.update();
        until(&mut bob, |w| w.resource::<MovingOn>().is_asked());
        bob.world_mut().spawn((Interaction::Pressed, handover::Mine(true)));
        // Both have their part in it.
        let deadline = Instant::now() + Duration::from_secs(60);
        while ann.world().resource::<Asides>().all().is_empty() {
            assert!(Instant::now() < deadline, "the game moves");
            bob.update();
            ann.update();
            std::thread::sleep(Duration::from_millis(5));
        }
        let kept = ann.world().resource::<Asides>().all()[0].clone();
        assert_eq!(crate::storage::load(RESUME_STORAGE_KEY), None, "nothing to rejoin");
        until(&mut bob, |w| at(w).as_ref() != Some(&addr) && w.resource::<ResumeInfo>().down.is_none());
        let bobs = bob.world().resource::<Hosting>().local_addr();
        assert_eq!(at(bob.world()), bobs);
        assert_eq!(bob.world().resource::<ResumeInfo>().down.is_none(), bob.world().resource::<Hosting>().playing() == 1);
        assert_eq!(bob.world().resource::<Hosting>().company(None), ["Bob"]);
        until(&mut ann, |w| !w.resource::<Goodbye>().is_open());
        ann.update();
        assert!(!ann.world().resource::<Messages<AppExit>>().is_empty());
        drop(ann);

        let mut ann = visitor_at(&kept.addr, "Ann", Arrival::TakeUp(kept.token.clone()));
        until(&mut ann, in_game);
        until(&mut bob, |w| w.resource::<Hosting>().company(None).len() == 2);
        let mut hosting = bob.world_mut().resource_mut::<Hosting>();
        assert!(!Goodbye::default().ask(&Hosting::default(), &ResumeInfo::default(), Then::Quit));
        hosting.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A host that keeps its games in `dir`, once the last one has let go of it.
    fn keeper(dir: &std::path::Path) -> LobbyHost {
        while std::fs::File::open(dir.join("lock")).is_ok_and(|f| f.try_lock().is_err()) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let options = HostOptions { port: 0, name: "test".into(), save_dir: Some(dir.into()), announce: false };
        LobbyHost::start(options).unwrap()
    }

    /// Both put their game aside, which each then has a way back to: Bob by the
    /// invite, which finds him his seat.
    #[test]
    fn players_go_on_with_a_game_another_day() {
        let dir = std::env::temp_dir().join(format!("crab-client-aside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = keeper(&dir);
        let mut ann = visitor(&first, "Ann", Arrival::Create(MatchFormat::default()));
        until(&mut ann, |w| players(w) == 1);
        let mut bob = visitor(&first, "Bob", Arrival::OnlyGame);
        for app in [&mut bob, &mut ann] {
            until(app, |w| players(w) == 2);
        }
        press(&mut ann, Act::Start);
        let in_game = |w: &World| started(w) && w.resource::<crate::net_plugin::CurrentView>().0.is_some();
        for app in [&mut ann, &mut bob] {
            until(app, in_game);
        }
        let say = |app: &App| app.world().resource::<NetOutbox>().submit_msg(ClientMsg::PutAside { yes: true });
        say(&ann);
        until(&mut bob, |w| w.resource::<ServerLink>().aside.is_some());
        say(&bob);
        let mut kept = [ann, bob].map(|mut app| {
            until(&mut app, |w| !w.resource::<Asides>().all().is_empty());
            assert_eq!(crate::storage::load(RESUME_STORAGE_KEY), None, "nothing to rejoin");
            app.world().resource::<Asides>().all()[0].clone()
        });
        assert_eq!((kept[0].with.as_slice(), kept[1].with.as_slice()), (&["Bob".to_string()][..], &["Ann".to_string()][..]));
        assert_eq!(kept[0].code, kept[1].code);
        let format = |game: &crate::asides::Kept| MatchFormat::from_cli(&game.format);
        assert_eq!((format(&kept[0]), format(&kept[1])), (Some(MatchFormat::default()), Some(MatchFormat::default())));
        drop(first);

        let again = keeper(&dir);
        let mut ann = visitor(&again, "Ann", Arrival::TakeUp(kept[0].token.clone()));
        until(&mut ann, in_game);
        assert_eq!(ann.world().resource::<ResumeInfo>().token.as_ref(), Some(&kept[0].token), "should the connection drop");
        let mut bob = visitor(&again, "Robert", Arrival::Join(kept[1].code.clone()));
        kept[1].addr = "elsewhere".into();
        bob.world_mut().resource_mut::<Asides>().put(kept[1].clone());
        until(&mut bob, in_game);
        assert_eq!(bob.world().resource::<crate::net_plugin::CurrentView>().0.as_ref().unwrap().your_seat, 1);
        assert_eq!(bob.world().resource::<ServerLink>().format, Some(MatchFormat::default()), "he saw no lobby");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A draft is put aside, and goes on with the pick it was at once both are back.
    /// When one of them leaves instead, there is nothing for them to come back to.
    #[test]
    fn friends_go_on_with_a_draft_another_day() {
        let dir = std::env::temp_dir().join(format!("crab-client-draft-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = keeper(&dir);
        let mut ann = visitor(&first, "Ann", Arrival::Create(MatchFormat::Cube));
        until(&mut ann, |w| players(w) == 1);
        press(&mut ann, Act::ToggleDraft);
        let mut bob = visitor(&first, "Bob", Arrival::OnlyGame);
        until(&mut bob, |w| players(w) == 2);
        until(&mut ann, |w| players(w) == 2);
        press(&mut ann, Act::Start);
        let pick = |w: &World| w.resource::<LobbyState>().draft.as_ref().map_or(0, |(view, _)| view.pick);
        for app in [&mut ann, &mut bob] {
            app.add_plugins(aside::plugin).init_resource::<crate::theme::UiFonts>().init_resource::<crate::online::Hosting>();
            until(app, |w| at(AppState::Drafting)(w) && pick(w) == 1);
        }
        for app in [&ann, &bob] {
            app.world().resource::<NetOutbox>().submit_msg(ClientMsg::DraftPick { pick: 1, card: 0, also: None });
        }
        for app in [&mut ann, &mut bob] {
            until(app, |w| pick(w) == 2);
        }

        ann.world_mut().spawn((Interaction::Pressed, aside::Press::PutAside));
        ann.update();
        let says = |app: &mut App, what: &str| {
            let deadline = Instant::now() + Duration::from_secs(60);
            loop {
                app.update();
                let mut lines = app.world_mut().query::<&Text>();
                if lines.iter(app.world()).any(|line| line.0 == what) {
                    return;
                }
                assert!(Instant::now() < deadline, "it says {what:?}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        says(&mut bob, "Ann would like to put the draft aside, and go on with it another day.");
        says(&mut ann, "Put the draft aside? Waiting for Bob.");
        bob.world_mut().spawn((Interaction::Pressed, aside::Press::Answer(true)));
        bob.update();
        let kept = [bob, ann].map(|mut app| {
            until(&mut app, |w| at(AppState::Menu)(w) && !w.resource::<Asides>().all().is_empty());
            assert_eq!(crate::storage::load(RESUME_STORAGE_KEY), None, "nothing to rejoin");
            // Ann's window stands still until Bob is gone: then she reads at once
            // that the table is put aside, and the list of games that follows.
            std::thread::sleep(Duration::from_millis(500));
            app.world().resource::<Asides>().all()[0].clone()
        });
        let [bobs, anns] = kept;
        let kept = [anns, bobs];
        assert_eq!(kept[0].about(kept[0].at), "Drafting, pack 1, pick 2, put aside today, hosted by you");
        assert_eq!((kept[0].name(), kept[1].name()), ("Cube with Bob".into(), "Cube with Ann".into()));
        drop(first);

        let again = keeper(&dir);
        let back = |name: &str, kept: &crate::asides::Kept| {
            let mut app = visitor(&again, name, Arrival::TakeUp(kept.token.clone()));
            app.add_plugins(aside::plugin).init_resource::<crate::theme::UiFonts>().init_resource::<crate::online::Hosting>();
            app.world_mut().resource_mut::<Asides>().put(kept.clone());
            until(&mut app, |w| at(AppState::Drafting)(w) && pick(w) == 2);
            app
        };
        let mut ann = back("Ann", &kept[0]);
        says(&mut ann, "The table waits for Bob to come back.");
        let mut bob = back("Bob", &kept[1]);
        for app in [&mut ann, &mut bob] {
            until(app, |w| w.resource::<LobbyState>().joined.as_ref().is_some_and(|(info, _)| !info.waits));
            assert_eq!(app.world().resource::<Asides>().all().len(), 1, "it can be put aside again");
        }
        leave_draft(bob.world_mut());
        until(&mut bob, at(AppState::Menu));
        assert_eq!(bob.world().resource::<Asides>().all(), []);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A match goes on at the table: the loser says who goes first, and Bob
    /// goes off to change his deck and comes back to where he was.
    #[test]
    fn a_match_goes_on_at_the_table() {
        let host = LobbyHost::start(HostOptions { port: 0, name: "test".into(), save_dir: None, announce: false })
            .unwrap();
        let mut ann = visitor(&host, "Ann", Arrival::Create(MatchFormat::default()));
        until(&mut ann, |w| players(w) == 1);
        assert!(ann.world().resource::<ServerLink>().has_matches());
        press(&mut ann, Act::ToggleMatch);
        let mut bob = visitor(&host, "Bob", Arrival::OnlyGame);
        until(&mut bob, |w| players(w) == 2);
        let deck = "Deck\n56 Mountain\n4 Shock\n\nSideboard\n3 Duress\n";
        let decklist = ClientMsg::SetLobbyDeck { decklist: deck.into(), name: "Burn".into() };
        bob.world().resource::<NetOutbox>().submit_msg(decklist);
        until(&mut ann, |w| {
            let joined = &w.resource::<LobbyState>().joined;
            joined.as_ref().is_some_and(|(info, _)| info.settings.best_of_three && info.member_decks[1..] != [None])
        });
        press(&mut ann, Act::Start);
        let [anns, bobs] = concede(ann, bob);
        // Closed on the score, the game has the way back.
        let saved = crate::storage::load(RESUME_STORAGE_KEY).expect("a way back");
        assert_eq!(saved.lines().skip(1).collect::<Vec<_>>(), [&bobs, "Modern", "table"]);

        let mut ann = visitor(&host, "Ann", Arrival::PlayAgain(anns));
        until(&mut ann, |w| players(w) == 1);
        let mut bob = visitor(&host, "Bob", Arrival::PlayAgain(bobs));
        until(&mut bob, |w| players(w) == 2);
        assert_eq!(view(&bob), View::Table(Stage::Between));
        assert!(series(bob.world()).is_some_and(|s| s.standing.wins == [0, 1] && s.first == 0));
        press(&mut ann, Act::GoFirst(false));
        press(&mut bob, Act::Ready(true));
        until(&mut bob, |w| series(w).is_some_and(|s| s.ready[1]));
        until(&mut ann, |w| series(w).is_some_and(|s| s.ready[1] && s.first == 1));

        // He isn't ready while he is at his deck.
        press(&mut bob, Act::Sideboard);
        until(&mut bob, at(AppState::DeckBuilder));
        until(&mut ann, |w| series(w).is_some_and(|s| s.ready == [false, false]));
        press(&mut ann, Act::Ready(true));
        until(&mut ann, |w| series(w).is_some_and(|s| s.ready == [true, false]));
        let decklist = "Deck\n56 Mountain\n1 Shock\n3 Duress\n\nSideboard\n3 Shock\n".into();
        bob.world().resource::<NetOutbox>().submit_msg(ClientMsg::Sideboard { decklist });
        bob.world_mut().resource_mut::<NextState<AppState>>().set(AppState::Lobby);
        until(&mut bob, |w| series(w).is_some_and(|s| s.your_deck.contains("3 Shock")) && at(AppState::Lobby)(w));
        assert_eq!(view(&bob), View::Table(Stage::Between), "still there");

        // Nor when his connection drops, but he gets back by himself.
        let socket = bob.world().resource::<NetConnection>().0.as_ref().and_then(|s| s.try_clone().ok());
        socket.unwrap().shutdown(std::net::Shutdown::Both).unwrap();
        let seen = until(&mut bob, |w| w.resource::<Visit>().lost.is_some());
        assert!(!seen.contains(&View::Games), "{seen:?}");
        until(&mut bob, |w| series(w).is_some_and(|s| s.your_deck.contains("3 Shock")));
        until(&mut bob, |w| w.resource::<Visit>().arriving.is_none());
        assert_eq!(view(&bob), View::Table(Stage::Between));
        press(&mut bob, Act::Ready(true));
        until(&mut bob, |w| w.resource::<ServerLink>().series.is_some_and(|s| s.played == 1));
        let [anns, bobs] = concede(ann, bob);

        // That was the match: another can be begun.
        assert!(crate::storage::load(RESUME_STORAGE_KEY).is_none());
        let mut bob = visitor(&host, "Bob", Arrival::PlayAgain(bobs));
        until(&mut bob, |w| players(w) == 1);
        let mut ann = visitor(&host, "Ann", Arrival::PlayAgain(anns));
        until(&mut ann, |w| players(w) == 2);
        assert_eq!(view(&ann), View::Table(Stage::Open));
        press(&mut ann, Act::Start);
        let [anns, bobs] = concede(ann, bob);

        // Ann leaves in the middle of that one, and Bob, who isn't kept
        // waiting for her, has nothing to change a deck for.
        let mut bob = visitor(&host, "Bob", Arrival::PlayAgain(bobs));
        until(&mut bob, |w| players(w) == 1);
        let mut ann = visitor(&host, "Ann", Arrival::PlayAgain(anns));
        until(&mut ann, |w| players(w) == 2);
        press(&mut bob, Act::Sideboard);
        until(&mut bob, at(AppState::DeckBuilder));
        press(&mut ann, Act::Leave);
        until(&mut ann, at(AppState::Menu));
        until(&mut bob, at(AppState::Lobby));
        assert_eq!(view(&bob), View::Table(Stage::Open));
        assert_eq!(bob.world().resource::<LobbyState>().last_error.as_deref(), Some("Ann left, so the match is over"));
    }

    /// Two friends and two bots at a tournament: after a match everyone is back at its
    /// table, from where they can watch the others, and the next round begins once
    /// both are ready.
    #[test]
    fn a_tournament_goes_on_at_its_table() {
        let host = LobbyHost::start(HostOptions { port: 0, name: "test".into(), save_dir: None, announce: false })
            .unwrap();
        let mut ann = visitor(&host, "Ann", Arrival::Create(MatchFormat::default()));
        until(&mut ann, |w| players(w) == 1);
        press(&mut ann, Act::ToggleTournament);
        until(&mut ann, |w| w.resource::<LobbyState>().joined.as_ref().is_some_and(|(info, _)| info.capacity == 4));
        let mut bob = visitor(&host, "Bob", Arrival::OnlyGame);
        until(&mut bob, |w| players(w) == 2);
        press(&mut ann, Act::Start);
        let event = |w: &World| w.resource::<LobbyState>().joined.as_ref()?.0.event.clone();
        let give_up = |app: &mut App| {
            // The match says so itself, a moment after it began.
            until(app, |w| started(w) && w.resource::<ServerLink>().table.is_some_and(|table| table.tournament));
            app.world().resource::<NetOutbox>().submit(crabomination::game::GameAction::Concede);
            until(app, |w| w.resource::<ResumeInfo>().again.is_some());
            let token = app.world().resource::<ResumeInfo>().again.clone().unwrap();
            let saved = crate::storage::load(RESUME_STORAGE_KEY).expect("a way back");
            assert_eq!(saved.lines().skip(1).collect::<Vec<_>>(), [&token, "Modern", "table"]);
            token
        };
        // Bob plays on while Ann is back.
        let anns = give_up(&mut ann);
        let mut ann = visitor(&host, "Ann", Arrival::PlayAgain(anns.clone()));
        until(&mut ann, |w| players(w) == 1);
        assert_eq!(view(&ann), View::Table(Stage::Event));
        let now = event(ann.world()).unwrap();
        assert_eq!((now.round, now.rounds, now.over, cup::between(&now)), (1, 3, false, false));
        assert_eq!(now.names[..2], ["Ann".to_string(), "Bob".to_string()]);
        let bobs_match = now.pairings.iter().find(|p| p.seats.contains(&1)).unwrap().match_id.unwrap();
        press(&mut ann, Act::Watch(bobs_match));
        until(&mut ann, |w| w.resource::<crate::net_plugin::CurrentView>().0.is_some());
        let back = ann.world().resource::<ResumeInfo>().way_back().cloned();
        assert_eq!(back, Some(anns.clone()), "to the tournament");
        let mut ann = visitor(&host, "Ann", Arrival::PlayAgain(anns.clone()));
        until(&mut ann, |w| players(w) == 1);

        let bobs = give_up(&mut bob);
        let mut bob = visitor(&host, "Bob", Arrival::PlayAgain(bobs));
        for app in [&mut bob, &mut ann] {
            until(app, |w| players(w) == 2 && event(w).is_some_and(|event| cup::between(&event) && event.next_in.is_some()));
            assert!(app.world().resource::<LobbyState>().round_due.is_some());
            let (info, me) = table(app);
            assert_eq!(cup::waits_for(info.event.as_ref().unwrap(), &info, me), "Round 2 begins once everyone is ready.");
            press(app, Act::Ready(true));
            // It is said before the other is looked at.
            app.update();
        }
        // Both lost, so they are against each other, before the pause is over.
        let due = ann.world().resource::<LobbyState>().round_due.unwrap();
        for app in [&mut ann, &mut bob] {
            until(app, started);
        }
        assert!(Instant::now() < due, "it began when both were ready");
        let [anns, bobs] = concede(ann, bob);
        let mut ann = visitor(&host, "Ann", Arrival::PlayAgain(anns));
        until(&mut ann, |w| event(w).is_some_and(|event| event.round == 2));
        // Whoever leaves it has a bot play the rest for them. (The two there are still
        // at it: they take a minute here.)
        press(&mut ann, Act::Leave);
        until(&mut ann, at(AppState::Menu));
        let mut bob = visitor(&host, "Bob", Arrival::PlayAgain(bobs));
        until(&mut bob, |w| players(w) == 1 && event(w).is_some_and(|event| event.round == 2));
        assert_eq!(view(&bob), View::Table(Stage::Event));
    }

    /// The pick the draft is at.
    fn pick(world: &World) -> u32 {
        world.resource::<LobbyState>().draft.as_ref().map_or(0, |(view, _)| view.pick)
    }

    /// Friends pick from the same packs, build, and play: the table takes them
    /// from screen to screen, and back if a connection drops.
    #[test]
    fn friends_draft_and_play_the_decks() {
        let host = LobbyHost::start(HostOptions { port: 0, name: "test".into(), save_dir: None, announce: false })
            .unwrap();
        let mut ann = visitor(&host, "Ann", Arrival::Create(MatchFormat::Cube));
        until(&mut ann, |w| players(w) == 1);
        assert!(ann.world().resource::<ServerLink>().has_drafts());
        press(&mut ann, Act::ToggleDraft);
        until(&mut ann, |w| w.resource::<LobbyState>().joined.as_ref().is_some_and(|(info, _)| info.settings.draft));
        let mut bob = visitor(&host, "Bob", Arrival::OnlyGame);
        until(&mut bob, |w| players(w) == 2);
        until(&mut ann, |w| players(w) == 2);
        press(&mut ann, Act::Start);
        for app in [&mut ann, &mut bob] {
            until(app, |w| at(AppState::Drafting)(w) && w.get_resource::<crate::systems::draft::DraftSession>().is_some());
        }
        // Bob's game is closed, and he opens it again. (The two of them have
        // one place to save things here, and his was saved last.)
        let saved = crate::storage::load(RESUME_STORAGE_KEY).expect("a way back");
        let [addr, token, "Cube", "table"] = saved.lines().collect::<Vec<_>>()[..] else { panic!("{saved}") };
        assert_eq!(addr, host.local_addr().to_string());
        drop(bob);
        let mut bob = visitor(&host, "Bob", Arrival::PlayAgain(token.into()));
        until(&mut bob, |w| at(AppState::Drafting)(w) && w.get_resource::<crate::systems::draft::DraftSession>().is_some());
        assert_eq!(crate::storage::load(RESUME_STORAGE_KEY).as_ref(), Some(&saved));
        let mut dropped = false;
        while !at(AppState::DeckBuilder)(ann.world()) {
            let now = pick(ann.world());
            if now == 5 {
                let socket = bob.world().resource::<NetConnection>().0.as_ref().and_then(|s| s.try_clone().ok());
                socket.unwrap().shutdown(std::net::Shutdown::Both).unwrap();
                let seen = until(&mut bob, |w| w.resource::<Visit>().lost.is_some());
                assert!(!seen.contains(&View::Games), "{seen:?}");
                until(&mut bob, |w| w.resource::<Visit>().arriving.is_none() && at(AppState::Drafting)(w));
                dropped = pick(bob.world()) == 5;
                // They can talk about it.
                bob.world().resource::<NetOutbox>().submit_msg(ClientMsg::Chat { text: "Back!".into() });
                until(&mut ann, |w| w.resource::<Visit>().talk.said == [("Bob".to_string(), "Back!".to_string())]);
            }
            for app in [&ann, &bob] {
                app.world().resource::<NetOutbox>().submit_msg(ClientMsg::DraftPick { pick: now, card: 0, also: None });
            }
            for app in [&mut ann, &mut bob] {
                until(app, |w| pick(w) > now || at(AppState::DeckBuilder)(w));
            }
            // The server hangs up on anyone who sends forty things in five
            // seconds.
            std::thread::sleep(Duration::from_millis(120));
        }
        assert!(dropped, "back at the pick that was waiting");
        for app in [&mut ann, &mut bob] {
            until(app, at(AppState::DeckBuilder));
            assert!(matches!(app.world().resource::<ToBuild>(), ToBuild::Sideboard));
        }
        // Ann goes to look at the table, and Bob is done with his deck there.
        ann.world_mut().resource_mut::<NextState<AppState>>().set(AppState::Lobby);
        until(&mut ann, at(AppState::Lobby));
        assert_eq!(view(&ann), View::Table(Stage::Drafted));
        press(&mut ann, Act::Ready(true));
        let anns_ready = |w: &World| screen::ready(&w.resource::<LobbyState>().joined.as_ref().unwrap().0) == [true, false];
        until(&mut ann, anns_ready);
        until(&mut bob, anns_ready);
        bob.world().resource::<NetOutbox>().submit_msg(ClientMsg::NextGame { ready: true, go_first: true });
        let [anns, bobs] = concede(ann, bob);

        // The same decks again, or others.
        let mut bob = visitor(&host, "Bob", Arrival::PlayAgain(bobs));
        until(&mut bob, |w| players(w) == 1);
        let mut ann = visitor(&host, "Ann", Arrival::PlayAgain(anns));
        until(&mut ann, |w| players(w) == 2);
        assert_eq!(view(&ann), View::Table(Stage::Drafted));
        press(&mut bob, Act::Sideboard);
        until(&mut bob, at(AppState::DeckBuilder));
        press(&mut ann, Act::NewDraft);
        until(&mut ann, |w| w.resource::<LobbyState>().joined.as_ref().is_some_and(|(info, _)| info.draft.is_none()));
        until(&mut bob, at(AppState::Lobby));
        assert_eq!(view(&bob), View::Table(Stage::Open));

        // Bob leaves in the middle of that one: for the menu, as he came.
        press(&mut ann, Act::Start);
        until(&mut ann, at(AppState::Drafting));
        until(&mut bob, at(AppState::Drafting));
        assert!(crate::storage::load(RESUME_STORAGE_KEY).is_some());
        leave_draft(bob.world_mut());
        until(&mut bob, at(AppState::Menu));
        assert!(crate::storage::load(RESUME_STORAGE_KEY).is_none(), "nothing to go back to");
        until(&mut ann, |w| w.resource::<LobbyState>().last_error.is_some());
        let said = ann.world().resource::<LobbyState>().last_error.clone();
        assert_eq!(said.as_deref(), Some("Bob left: a bot has their seat now"));
        assert!(at(AppState::Drafting)(ann.world()));
    }

    /// A Commander draft with friends and bots: two cards at a time, a deck with a commander
    /// to change as one likes, and a game for the four of them.
    #[test]
    fn friends_draft_commander_decks() {
        let host = LobbyHost::start(HostOptions { port: 0, name: "test".into(), save_dir: None, announce: false })
            .unwrap();
        let format = MatchFormat::Commander(CommanderKind::Draft);
        let mut ann = visitor(&host, "Ann", Arrival::Create(format));
        let set = crabomination::command_draft::sets().last().unwrap();
        *ann.world_mut().resource_mut::<MenuFields>() = MenuFields { format, kind: CommanderKind::Draft, pod_set: set, ..default() };
        until(&mut ann, |w| players(w) == 1);
        let (info, _) = table(&ann);
        assert_eq!((MatchFormat::from(&info), info.capacity), (format, 4));
        assert!(info.settings.draft && info.settings.set == SealedSet::Printed(set));
        // Any other kind is for decks that players bring, and back again.
        for kind in [CommanderKind::Brawl, CommanderKind::Draft] {
            press(&mut ann, Act::SetKind(kind));
            until(&mut ann, |w| w.resource::<LobbyState>().joined.as_ref().is_some_and(|(info, _)| info.settings.kind == kind));
            assert_eq!(table(&ann).0.settings.draft, kind == CommanderKind::Draft);
        }
        assert_eq!(table(&ann).0.settings, info.settings);
        let mut bob = visitor(&host, "Bob", Arrival::OnlyGame);
        for app in [&mut bob, &mut ann] {
            until(app, |w| players(w) == 2);
        }
        press(&mut ann, Act::Start);
        for app in [&mut ann, &mut bob] {
            until(app, at(AppState::Drafting));
        }
        while !at(AppState::DeckBuilder)(ann.world()) {
            let now = pick(ann.world());
            for app in [&ann, &bob] {
                app.world().resource::<NetOutbox>().submit_msg(ClientMsg::DraftPick { pick: now, card: 2, also: Some(0) });
            }
            for app in [&mut ann, &mut bob] {
                until(app, |w| pick(w) > now || at(AppState::DeckBuilder)(w));
            }
            // As in the test above.
            std::thread::sleep(Duration::from_millis(120));
        }
        for app in [&mut ann, &mut bob] {
            until(app, at(AppState::DeckBuilder));
            let Some(DraftStage::Built { your_deck, .. }) = table(app).0.draft else { panic!("it is built") };
            let deck = crate::deck_import::import_deck(&your_deck, format).unwrap_or_else(|e| panic!("{}", e.summary));
            assert!(!deck.commanders.is_empty());
            assert_eq!(deck.commanders.len() + deck.main.len(), 60);
            app.world().resource::<NetOutbox>().submit_msg(ClientMsg::NextGame { ready: true, go_first: true });
        }
        for app in [&mut ann, &mut bob] {
            until(app, started);
        }
    }

    /// Friends open packs of their own, and each is taken to build a deck of
    /// them once: not again after a look at the table.
    #[test]
    fn friends_open_packs_and_play_the_decks() {
        use crabomination::cube::card_def;
        let host = LobbyHost::start(HostOptions { port: 0, name: "test".into(), save_dir: None, announce: false })
            .unwrap();
        let mut ann = visitor(&host, "Ann", Arrival::Create(MatchFormat::Sealed));
        until(&mut ann, |w| players(w) == 1);
        assert!(ann.world().resource::<ServerLink>().speaks(LobbyFormat::Sealed.since()));
        press(&mut ann, Act::SetPacks(SealedSet::Fra));
        until(&mut ann, |w| {
            w.resource::<LobbyState>().joined.as_ref().is_some_and(|(info, _)| info.settings.set == SealedSet::Fra)
        });
        let mut bob = visitor(&host, "Bob", Arrival::OnlyGame);
        until(&mut bob, |w| players(w) == 2);
        until(&mut ann, |w| players(w) == 2);
        press(&mut ann, Act::Start);
        let mut pools = vec![];
        for app in [&mut ann, &mut bob] {
            until(app, at(AppState::DeckBuilder));
            assert!(matches!(app.world().resource::<ToBuild>(), ToBuild::Sideboard));
            let (info, _) = table(app);
            pools.push(unbuilt_pool(&info).expect("no deck yet").to_string());
        }
        ann.world().resource::<NetOutbox>().submit_msg(ClientMsg::Chat { text: "Good luck!".into() });
        until(&mut bob, |w| w.resource::<Visit>().talk.said == [("Ann".to_string(), "Good luck!".to_string())]);
        assert_ne!(pools[0], pools[1]);
        // Ann looks at the table, and stays there.
        ann.world_mut().resource_mut::<NextState<AppState>>().set(AppState::Lobby);
        until(&mut ann, at(AppState::Lobby));
        for _ in 0..5 {
            ann.update();
        }
        assert!(at(AppState::Lobby)(ann.world()) && view(&ann) == View::Table(Stage::Drafted));

        // Bob is taken back to the deck he is at if his connection drops, and
        // also if he closes the game and opens it again.
        let decklist = pools[1].replace("Sideboard\n", "Deck\n3 Swamp\n\nSideboard\n");
        bob.world().resource::<NetOutbox>().submit_msg(ClientMsg::DeckSoFar { decklist: decklist.clone() });
        let socket = bob.world().resource::<NetConnection>().0.as_ref().and_then(|s| s.try_clone().ok());
        bob.world().resource::<NetOutbox>().submit_msg(ClientMsg::Chat { text: "Wait for me.".into() });
        until(&mut ann, |w| w.resource::<Visit>().talk.said.len() == 2);
        socket.unwrap().shutdown(std::net::Shutdown::Both).unwrap();
        until(&mut bob, |w| w.resource::<Visit>().lost.is_some());
        until(&mut bob, |w| w.resource::<Visit>().arriving.is_none() && at(AppState::DeckBuilder)(w));
        let had = |app: &App| begun(app.world().resource::<LobbyState>()).map(String::from);
        assert_eq!(had(&bob).as_ref(), Some(&decklist));
        let token = bob.world().resource::<Visit>().token.clone().expect("he used it just now");
        drop(bob);
        let mut bob = visitor(&host, "Bob", Arrival::PlayAgain(token));
        until(&mut bob, at(AppState::DeckBuilder));
        assert_eq!((had(&bob), had(&ann)), (Some(decklist), None));
        until(&mut ann, |w| players(w) == 2);

        for (app, pool) in [&ann, &bob].into_iter().zip(&pools) {
            let pool = crabomination::decklist::parse_decklist(pool).sideboard;
            let names: Vec<_> = pool.iter().map(|make| card_def(*make).name).collect();
            let decklist = format!("Deck\n40 Swamp\n\nSideboard\n1 {}\n", names.join("\n1 "));
            app.world().resource::<NetOutbox>().submit_msg(ClientMsg::Sideboard { decklist });
            app.world().resource::<NetOutbox>().submit_msg(ClientMsg::NextGame { ready: true, go_first: true });
        }
        let [anns, bobs] = concede(ann, bob);

        // They are at the table with those decks, or open new packs.
        let mut bob = visitor(&host, "Bob", Arrival::PlayAgain(bobs));
        until(&mut bob, |w| players(w) == 1);
        let mut ann = visitor(&host, "Ann", Arrival::PlayAgain(anns));
        until(&mut ann, |w| players(w) == 2);
        assert!(at(AppState::Lobby)(ann.world()) && view(&ann) == View::Table(Stage::Drafted));
        assert_eq!(unbuilt_pool(&table(&ann).0), None);
        press(&mut ann, Act::NewDraft);
        until(&mut ann, |w| w.resource::<LobbyState>().joined.as_ref().is_some_and(|(info, _)| info.draft.is_none()));
        press(&mut ann, Act::Start);
        for app in [&mut ann, &mut bob] {
            until(app, at(AppState::DeckBuilder));
            assert!(unbuilt_pool(&table(app).0).is_some());
        }
    }
}
