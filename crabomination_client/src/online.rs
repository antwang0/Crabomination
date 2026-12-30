//! Getting to a game server: connecting to one without freezing the window,
//! running one here ("Host LAN Game"), finding the ones on this network, and
//! the invites that name a lobby on one (`crabomination::invite`).
//!
//! The session itself, once connected, is `net_plugin`'s.

#[cfg(not(target_arch = "wasm32"))]
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{atomic::{AtomicBool, Ordering}, mpsc};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

use bevy::prelude::*;
use crabomination::invite;
use crabomination::server::handover::Handing;
#[cfg(not(target_arch = "wasm32"))]
use crabomination::server::{discovery, host::{HostOptions, LobbyHost}, lobby::left_a_game, port_map, tcp_client, ClientChannel};

use crate::net_plugin::ServerLink;
#[cfg(not(target_arch = "wasm32"))]
use crate::net_plugin::{NetConnection, NetInbox, NetOutbox};

/// The port a server address without one means: the server's TCP port, or the
/// one it listens for browsers on.
#[cfg(not(target_arch = "wasm32"))]
const DEFAULT_PORT: u16 = crabomination::server::host::DEFAULT_PORT;
#[cfg(target_arch = "wasm32")]
const DEFAULT_PORT: u16 = 7778;

// ── Connecting ───────────────────────────────────────────────────────────────

/// A connection being made. Native: on a thread, since resolving a name and
/// waiting out a dead address take seconds, and on the main thread that is a
/// frozen window. Dropping it calls the attempt off.
pub(crate) struct Dial {
    #[cfg(not(target_arch = "wasm32"))]
    done: Mutex<mpsc::Receiver<std::io::Result<TcpStream>>>,
    #[cfg(target_arch = "wasm32")]
    addr: String,
}

impl Dial {
    pub(crate) fn start(addr: &str) -> Self {
        let addr = with_port(addr);
        #[cfg(target_arch = "wasm32")]
        return Self { addr };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (tx, done) = mpsc::channel();
            let failed = tx.clone();
            let spawned = std::thread::Builder::new().name("dial".into()).spawn(move || {
                let _ = tx.send(connect(&addr));
            });
            if let Err(e) = spawned {
                let _ = failed.send(Err(e));
            }
            Self { done: Mutex::new(done) }
        }
    }

    /// `None` while still connecting. `Ok` once the session's resources
    /// (`NetOutbox`, `NetInbox`, `NetConnection`) are the new connection's.
    /// In a browser that is at once, and a server that isn't there shows up
    /// as a lost connection.
    pub(crate) fn poll(&self, world: &mut World) -> Option<Result<(), String>> {
        let connected = self.connected(world)?;
        if connected.is_ok() {
            world.resource_mut::<ServerLink>().open();
        }
        Some(connected)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn connected(&self, world: &mut World) -> Option<Result<(), String>> {
        let stream = match self.done.lock().unwrap_or_else(|p| p.into_inner()).try_recv() {
            Ok(connected) => connected,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Err(std::io::Error::other("the attempt was cut short")),
        };
        let installed = stream.and_then(|stream| {
            // A clone, so leaving can close the socket at once rather than
            // when the server next notices.
            let handle = stream.try_clone().ok();
            let ClientChannel { tx, rx } = tcp_client(stream)?;
            world.insert_resource(NetOutbox::new(tx));
            world.insert_resource(NetInbox(Mutex::new(rx)));
            world.insert_resource(NetConnection(handle));
            Ok(())
        });
        Some(installed.map_err(|e| e.to_string()))
    }

    #[cfg(target_arch = "wasm32")]
    fn connected(&self, world: &mut World) -> Option<Result<(), String>> {
        Some(crate::ws_client::ws_connect(&self.addr).map(|(outbox, inbox, socket)| {
            world.insert_resource(outbox);
            world.insert_resource(inbox);
            world.insert_resource(crate::net_plugin::NetConnection::default());
            world.insert_non_send(socket);
        }))
    }
}

/// `addr` with the default port if it names none.
fn with_port(addr: &str) -> String {
    on_port(addr, DEFAULT_PORT)
}

/// `addr` with `port` if it names none.
fn on_port(addr: &str, port: u16) -> String {
    let addr = addr.trim();
    if addr.parse::<std::net::Ipv6Addr>().is_ok() {
        return format!("[{addr}]:{port}");
    }
    // Past the brackets of `[::1]:7777`, a colon is the port's.
    let has_port = addr.rsplit(']').next().is_some_and(|rest| rest.contains(':'));
    if addr.is_empty() || has_port { addr.to_string() } else { format!("{addr}:{port}") }
}

/// Connect, giving each address the name resolves to three seconds.
#[cfg(not(target_arch = "wasm32"))]
fn connect(addr: &str) -> std::io::Result<TcpStream> {
    use std::net::ToSocketAddrs;
    if addr.contains("://") {
        return Err(std::io::Error::other("that address is for the browser version of the game"));
    }
    let mut last_err = None;
    for sa in addr.to_socket_addrs()? {
        match TcpStream::connect_timeout(&sa, Duration::from_secs(3)) {
            Ok(s) => return Ok(s),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| std::io::Error::other("no such server")))
}

// ── Hosting ──────────────────────────────────────────────────────────────────

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use port_map::State as Router;
#[cfg(target_arch = "wasm32")]
pub(crate) type Router = std::convert::Infallible;

/// The server this client runs for its network, if any. It outlives the match
/// and the lobby: others may still be playing on it. "Stop Hosting" or
/// quitting ends it.
#[derive(Resource)]
#[cfg_attr(target_arch = "wasm32", derive(Default))]
pub(crate) struct Hosting {
    #[cfg(not(target_arch = "wasm32"))]
    on: Option<Hosted>,
    /// Where it keeps its running matches, the games put aside, and tables with a
    /// draft or decks being built.
    #[cfg(not(target_arch = "wasm32"))]
    dir: Option<std::path::PathBuf>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Default for Hosting {
    fn default() -> Self {
        Self { on: None, dir: dirs::data_dir().map(|d| d.join("crabomination").join("hosted_matches")) }
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct Hosted {
    host: LobbyHost,
    port: u16,
    /// The router, if it is to let players from the internet in.
    router: Option<port_map::Opened>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Hosted {
    /// Have the router let players in, or not any more. One that said no is
    /// asked again. A host who forwards the port themselves needs no help.
    fn let_in(&mut self, online: bool) {
        let refused = |router: &port_map::Opened| matches!(router.state(), port_map::State::Refused(..));
        if !online || public_addr().is_some() {
            self.router = None;
        } else if self.router.as_ref().is_none_or(refused) {
            // Browsers use the next port up, if it was free.
            let ports = if self.host.ws_port().is_some() { 2 } else { 1 };
            self.router = port_map::open(self.port, ports, self.host.takes_ipv6()).inspect_err(|e| eprintln!("host: {e}")).ok();
        }
    }
}

/// `CRAB_PUBLIC_ADDR`: what a host whose router forwards the port is reached by.
#[cfg(not(target_arch = "wasm32"))]
fn public_addr() -> Option<String> {
    std::env::var("CRAB_PUBLIC_ADDR").ok().filter(|a| !a.trim().is_empty())
}

#[cfg(not(target_arch = "wasm32"))]
impl Hosting {
    /// Host on `port` as `player`'s game, or carry on if already doing so, for
    /// this network or for the internet too. Returns where this client
    /// connects.
    pub(crate) fn start(&mut self, port: u16, player: &str, online: bool) -> Result<String, String> {
        if let Some(hosted) = self.on.as_mut().filter(|hosted| hosted.port == port) {
            hosted.let_in(online);
            return Ok(hosted.host.local_addr().to_string());
        }
        self.on = None;
        let options = HostOptions {
            port,
            name: format!("{player}'s game"),
            save_dir: self.dir.clone(),
            announce: true,
        };
        // Its bots play with the nets, as the ones you play here do.
        crate::menu::spawn_match_thread(|| {
            crate::menu::load_champion_once();
            crate::menu::load_policy_net_once();
            crate::menu::load_fra_net_once();
        });
        let host = LobbyHost::start(options).map_err(|e| match e.kind() {
            std::io::ErrorKind::AddrInUse => {
                format!("Port {port} is in use, maybe by a server already running here. Join that, or host on another port.")
            }
            _ => format!("Can't host on port {port}: {e}"),
        })?;
        let addr = host.local_addr().to_string();
        // The system picks one for port 0.
        let mut hosted = Hosted { port: host.local_addr().port(), host, router: None };
        hosted.let_in(online);
        self.on = Some(hosted);
        Ok(addr)
    }

    /// Before going back to a match or a table at `addr`: if this client was its
    /// server and went down with it, host again, which picks it up where it was.
    pub(crate) fn host_again(&mut self, addr: &str, player: &str, online: bool) {
        if self.dir.as_deref().is_some_and(left_a_game) {
            self.host_for(addr, player, online);
        }
    }

    /// Host again if `addr` is this client's own server and it isn't on.
    pub(crate) fn host_for(&mut self, addr: &str, player: &str, online: bool) {
        let Ok(at) = addr.parse::<std::net::SocketAddr>() else { return };
        if !self.is_on() && at.ip().is_loopback() {
            // An error is a server already on that port: the one to rejoin.
            if let Err(e) = self.start(at.port(), player, online) {
                eprintln!("host: {e}");
            }
        }
    }

    pub(crate) fn stop(&mut self) {
        self.on = None;
    }

    /// "Hosting on port 7777, 1 match being played", for the menu.
    pub(crate) fn summary(&self) -> Option<String> {
        let port = self.on.as_ref()?.port;
        let playing = match self.playing() {
            0 => String::new(),
            1 => ", 1 match being played".to_string(),
            n => format!(", {n} matches being played"),
        };
        let online = match self.router() {
            None => String::new(),
            Some(Router::Asking) => ". Asking your router to let players in".to_string(),
            Some(Router::Open(_)) => ", open to the internet".to_string(),
            Some(Router::Refused(why, _)) => format!(", for your network only. {why}"),
        };
        Some(format!("Hosting on port {port}{playing}{online}"))
    }

    /// How it goes with the router, if it was asked.
    pub(crate) fn router(&self) -> Option<Router> {
        self.on.as_ref()?.router.as_ref().map(port_map::Opened::state)
    }

    /// Whether the router has yet to say if it lets players in.
    pub(crate) fn asks_router(&self) -> bool {
        matches!(self.router(), Some(Router::Asking))
    }

    pub(crate) const CAN: bool = true;

    /// With `dir` for what it keeps.
    #[cfg(test)]
    pub(crate) fn keeping(dir: std::path::PathBuf) -> Self {
        Self { on: None, dir: Some(dir) }
    }

    /// Host for the other players of a game whose host leaves: on the usual port,
    /// or on another one if something else is on that.
    pub(crate) fn open_for_all(&mut self, player: &str, online: bool) -> Result<(), String> {
        if let Some(hosted) = &mut self.on {
            // Never less than it was.
            if online {
                hosted.let_in(true);
            }
            return Ok(());
        }
        let usual = self.start(DEFAULT_PORT, player, online);
        usual.or_else(|_| self.start(DEFAULT_PORT + 10, player, online)).or_else(|_| self.start(0, player, online)).map(|_| ())
    }

    /// Where the others reach it, whichever network they are on: the best first.
    pub(crate) fn addresses(&self) -> Vec<String> {
        let Some(hosted) = &self.on else { return vec![] };
        let on_our_port = |ip| std::net::SocketAddr::new(ip, hosted.port).to_string();
        let near = discovery::local_ip().map_or_else(|| hosted.host.local_addr().to_string(), on_our_port);
        let public = public_addr().map(|a| on_port(&a, hosted.port));
        let opened = match self.router() {
            Some(Router::Open(at)) => Some(at.to_string()),
            _ => None,
        };
        [Some(near), public, opened].into_iter().flatten().collect()
    }

    /// Keep a game that came from another host, to go on with it here.
    pub(crate) fn receive(&self, game: &str, record: &str) -> bool {
        let Some(dir) = &self.dir else { return false };
        let kept = crabomination::server::aside::Shelf::new(dir).receive(game, record);
        kept.inspect_err(|e| eprintln!("host: can't keep a game: {e}")).is_ok()
    }

    /// Where we reach it ourselves.
    pub(crate) fn local_addr(&self) -> Option<String> {
        Some(self.on.as_ref()?.host.local_addr().to_string())
    }

    /// The others who play on it: all but the one whose seat has this `token`.
    pub(crate) fn company(&self, token: Option<&str>) -> Vec<String> {
        self.on.as_ref().map_or_else(Vec::new, |hosted| hosted.host.leaving().company(token))
    }

    /// Of those, the ones in a tournament.
    pub(crate) fn in_event(&self, token: Option<&str>) -> Vec<String> {
        self.on.as_ref().map_or_else(Vec::new, |hosted| hosted.host.leaving().in_event(token))
    }

    /// Have their games go on at their computers. `by` is us.
    pub(crate) fn hand_over(&self, token: Option<String>, by: String) -> Option<Handing> {
        let hosted = self.on.as_ref()?;
        let online = hosted.router.is_some() || public_addr().is_some();
        Some(hosted.host.leaving().hand_over(token, by, online))
    }

    /// We stay after all.
    pub(crate) fn stay(&self) {
        if let Some(hosted) = &self.on {
            hosted.host.leaving().stay();
        }
    }

    /// Matches being played on it right now.
    pub(crate) fn playing(&self) -> usize {
        self.on.as_ref().map_or(0, |hosted| hosted.host.playing())
    }

    pub(crate) fn is_on(&self) -> bool {
        self.on.is_some()
    }
}

/// Whether we reach another player's server. Dropping it calls it off.
pub(crate) struct Reaching(#[cfg(not(target_arch = "wasm32"))] Mutex<mpsc::Receiver<Option<usize>>>);

impl Reaching {
    /// Try all these addresses at once.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn start(at: Vec<String>) -> Self {
        let (tx, done) = mpsc::channel();
        crate::menu::spawn_match_thread(move || {
            let tries: Vec<_> =
                at.into_iter().map(|a| std::thread::spawn(move || connect(&with_port(&a)).is_ok())).collect();
            let _ = tx.send(tries.into_iter().position(|t| t.join().unwrap_or(false)));
        });
        Self(Mutex::new(done))
    }

    /// `None` until it is known: then the first of them where one answers.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn done(&self) -> Option<Option<usize>> {
        match self.0.lock().unwrap_or_else(|p| p.into_inner()).try_recv() {
            Ok(nth) => Some(nth),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(None),
        }
    }

    /// A browser reaches a server at another port, and only through a web page's
    /// kind of connection: it doesn't come along.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn start(_at: Vec<String>) -> Self {
        Self()
    }
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn done(&self) -> Option<Option<usize>> {
        Some(None)
    }
}

/// A browser can't listen for connections.
#[cfg(target_arch = "wasm32")]
impl Hosting {
    pub(crate) const CAN: bool = false;
    pub(crate) fn open_for_all(&mut self, _player: &str, _online: bool) -> Result<(), String> {
        Err("Hosting isn't available in the browser version.".into())
    }
    pub(crate) fn addresses(&self) -> Vec<String> {
        vec![]
    }
    pub(crate) fn receive(&self, _game: &str, _record: &str) -> bool {
        false
    }
    pub(crate) fn local_addr(&self) -> Option<String> {
        None
    }
    pub(crate) fn in_event(&self, _token: Option<&str>) -> Vec<String> {
        Vec::new()
    }

    pub(crate) fn company(&self, _token: Option<&str>) -> Vec<String> {
        vec![]
    }
    pub(crate) fn hand_over(&self, _token: Option<String>, _by: String) -> Option<Handing> {
        None
    }
    pub(crate) fn stay(&self) {}
    pub(crate) fn is_on(&self) -> bool {
        false
    }
    pub(crate) fn start(&mut self, _port: u16, _player: &str, _online: bool) -> Result<String, String> {
        Err("Hosting isn't available in the browser version.".into())
    }
    pub(crate) fn host_again(&mut self, _addr: &str, _player: &str, _online: bool) {}
    pub(crate) fn host_for(&mut self, _addr: &str, _player: &str, _online: bool) {}
    pub(crate) fn stop(&mut self) {}
    pub(crate) fn summary(&self) -> Option<String> {
        None
    }
    pub(crate) fn router(&self) -> Option<Router> {
        None
    }

    pub(crate) fn asks_router(&self) -> bool {
        false
    }
    pub(crate) fn playing(&self) -> usize {
        0
    }
}

// ── Games on this network ────────────────────────────────────────────────────

/// A server found on this network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LanGame {
    pub(crate) name: String,
    pub(crate) addr: String,
    /// "1 open game, 2 matches being played".
    pub(crate) about: String,
    /// Whether it has a game waiting for players.
    pub(crate) open: bool,
    /// Whether its build can play with this one.
    pub(crate) compatible: bool,
}

/// The servers on this network, looked for every few seconds while the menu is
/// up. A browser can't look.
#[derive(Resource, Default)]
pub(crate) struct LanGames {
    found: Arc<Mutex<Option<Vec<LanGame>>>>,
    #[cfg(not(target_arch = "wasm32"))]
    searching: Arc<AtomicBool>,
}

impl LanGames {
    /// `None` until the first search is done.
    pub(crate) fn found(&self) -> Option<Vec<LanGame>> {
        self.found.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn start_lan_search(mut games: ResMut<LanGames>) {
    // A flag per search: the last one may still be winding down.
    let searching = Arc::new(AtomicBool::new(true));
    games.searching = Arc::clone(&searching);
    let found = Arc::clone(&games.found);
    let _ = std::thread::Builder::new().name("lan-search".into()).spawn(move || {
        while searching.load(Ordering::Relaxed) {
            // No network: nothing to list.
            let servers = discovery::search(Duration::from_secs(1)).unwrap_or_default();
            *found.lock().unwrap_or_else(|p| p.into_inner()) =
                Some(servers.iter().map(lan_game).collect());
            for _ in 0..30 {
                if !searching.load(Ordering::Relaxed) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn stop_lan_search(games: Res<LanGames>) {
    games.searching.store(false, Ordering::Relaxed);
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn start_lan_search() {}
#[cfg(target_arch = "wasm32")]
pub(crate) fn stop_lan_search() {}

#[cfg(not(target_arch = "wasm32"))]
fn lan_game(s: &discovery::FoundServer) -> LanGame {
    let compatible = crabomination::net::Version::OURS.check(s.version).is_ok();
    let count = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    };
    let parts = [
        (!compatible).then(|| "another version of the game".to_string()),
        count(s.open, "open game", "open games"),
        count(s.playing, "match being played", "matches being played"),
    ];
    let about = parts.into_iter().flatten().collect::<Vec<_>>().join(", ");
    LanGame {
        name: s.name.clone(),
        addr: s.addr.to_string(),
        about: if about.is_empty() { "no open games".into() } else { about },
        open: s.open > 0,
        compatible,
    }
}

// ── Invites ──────────────────────────────────────────────────────────────────

/// An invite's server, as this build connects to it (a browser uses another
/// port).
pub(crate) fn dial_addr(invited: &str) -> String {
    if cfg!(target_arch = "wasm32") { invite::browser_addr(invited) } else { invited.to_string() }
}

/// Whether the server at `addr` is on this machine.
pub(crate) fn is_here(addr: &str) -> bool {
    let ip = addr.parse::<std::net::SocketAddr>().map(|a| a.ip()).or_else(|_| addr.parse::<std::net::IpAddr>());
    ip.map_or_else(|_| addr.split(':').next() == Some("localhost"), |ip| ip.is_loopback())
}

/// Whom an invite is good for.
#[derive(Clone, PartialEq, Eq, Debug)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) enum Reach {
    /// Anyone who can reach the server it names.
    Anyone,
    /// Anyone, since the router lets them in; or anyone who has IPv6.
    Internet { ipv6: bool },
    /// Only sure to work on this network.
    Network,
    /// As that, and the router hasn't said yet whether it lets others in.
    Asking,
    /// As that, since the router doesn't: why. The other invite is by IPv6,
    /// for a friend who has it: it may work, and nobody here can tell.
    Refused(String, Option<String>),
}

/// The invite to lobby `code` on the server this client reached at
/// `server_addr`, and whom it is good for. `router` is [`Hosting::router`].
pub(crate) fn invite_to(server_addr: &str, code: &str, router: Option<&Router>) -> (String, Reach) {
    let addr = with_port(server_addr);
    #[cfg(target_arch = "wasm32")]
    let (addr, here, network) = (invite::server_addr(&addr), false, router.map_or(Reach::Network, |never| match *never {}));
    #[cfg(not(target_arch = "wasm32"))]
    let (addr, here, network) = {
        let ours = is_here(&addr);
        let public = match router {
            Some(Router::Open(at)) if ours => Some(at.to_string()),
            _ => public_addr().filter(|_| ours),
        };
        let network = match router {
            Some(Router::Open(at)) if ours => Reach::Internet { ipv6: at.is_ipv6() },
            Some(Router::Asking) => Reach::Asking,
            Some(Router::Refused(why, maybe)) => {
                Reach::Refused(why.to_string(), maybe.map(|at| invite::invite(&at.to_string(), code)))
            }
            _ => Reach::Network,
        };
        let (addr, here) = match (public, addr.parse::<std::net::SocketAddr>()) {
            (Some(public), at) => (on_port(&public, at.map_or(DEFAULT_PORT, |sa| sa.port())), false),
            // "This computer" means another one to whoever gets the invite.
            (None, Ok(sa)) if sa.ip().is_loopback() => match discovery::local_ip() {
                Some(ip) => (std::net::SocketAddr::new(ip, sa.port()).to_string(), true),
                None => (addr, true),
            },
            _ => (addr, false),
        };
        (addr, here, network)
    };
    let private = addr.parse::<std::net::SocketAddrV4>().is_ok_and(|a| {
        a.ip().is_private() || a.ip().is_loopback() || a.ip().is_link_local()
    });
    let known = here || private || matches!(network, Reach::Internet { .. });
    (invite::invite(&addr, code), if known { network } else { Reach::Anyone })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_gets_the_default_port_when_it_has_none() {
        for (typed, dialed) in [
            ("192.168.1.4", "192.168.1.4:7777"),
            (" play.example.com ", "play.example.com:7777"),
            ("play.example.com:9000", "play.example.com:9000"),
            ("::1", "[::1]:7777"),
            ("[::1]", "[::1]:7777"),
            ("[::1]:9000", "[::1]:9000"),
            ("wss://play.example.com", "wss://play.example.com"),
            ("", ""),
        ] {
            assert_eq!(with_port(typed), dialed, "{typed:?}");
        }
    }

    /// An invite to a public server is good anywhere; one to this machine or
    /// this network says so, and never names "127.0.0.1" if there is a better
    /// address.
    #[test]
    fn an_invite_says_whether_it_leaves_the_network() {
        let (text, reach) = invite_to("203.0.113.7:7777", "K7QF2", None);
        assert_eq!(reach, Reach::Anyone);
        let Some(invite::JoinTarget::Invite { addr, code }) = invite::parse(&text) else { panic!("{text}") };
        assert_eq!((addr.as_str(), code.as_str()), ("203.0.113.7:7777", "K7QF2"));

        // Whatever address this machine has, it may not be one the internet
        // can reach.
        let (text, reach) = invite_to("127.0.0.1:7777", "K7QF2", None);
        assert_eq!(reach, Reach::Network);
        let Some(invite::JoinTarget::Invite { addr, .. }) = invite::parse(&text) else { panic!("{text}") };
        assert_eq!(addr.starts_with("127."), discovery::local_ip().is_none(), "{addr}");
        assert!(addr.ends_with(":7777"));
    }

    /// Once the router has opened a port, the invite to a game hosted here
    /// names it, and that to someone else's server stays as it was.
    #[test]
    fn an_open_router_is_what_an_invite_names() {
        let open = Router::Open("203.0.113.7:27777".parse().unwrap());
        for (server, invited) in [("127.0.0.1:7777", "203.0.113.7:27777"), ("198.51.100.1:7777", "198.51.100.1:7777")] {
            let (text, reach) = invite_to(server, "K7QF2", Some(&open));
            let whom = if server.starts_with("127.") { Reach::Internet { ipv6: false } } else { Reach::Anyone };
            assert_eq!((text, reach), (invite::invite(invited, "K7QF2"), whom));
        }
        let ask = |router| invite_to("127.0.0.1:7777", "K7QF2", Some(&router)).1;
        assert_eq!(ask(Router::Asking), Reach::Asking);
        let refused = |maybe| ask(Router::Refused(port_map::Refusal::NoRouter, maybe));
        assert!(matches!(refused(None), Reach::Refused(why, None) if why.contains("UPnP")));

        // By IPv6 it is spelled out, and what may work is a second one.
        let at = "[2a00:1450:4001::1]:7777";
        let spelled = format!("{at}/K7QF2");
        let open = Router::Open(at.parse().unwrap());
        assert_eq!(invite_to("127.0.0.1:7777", "K7QF2", Some(&open)), (spelled.clone(), Reach::Internet { ipv6: true }));
        assert_eq!(invite::parse(&spelled), Some(invite::JoinTarget::Invite { addr: at.into(), code: "K7QF2".into() }));
        let maybe = Router::Refused(port_map::Refusal::NoRouter, Some(at.parse().unwrap()));
        let (text, reach) = invite_to("127.0.0.1:7777", "K7QF2", Some(&maybe));
        assert!(!text.contains('['), "the first is for this network: {text}");
        assert!(matches!(reach, Reach::Refused(_, Some(other)) if other == spelled));
    }
}
