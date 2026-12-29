//! A lobby server inside another program: the client's "Host LAN Game". The
//! same lobby, matches and reconnecting as the standalone `crabomination_server`,
//! without its command line, telemetry and per-address limits.

use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

use super::lobby::{spawn_lobbies, ConnId, LobbyActivity, LobbyOptions};
use super::{discovery, handover, tcp_seat, ws_seat, SeatChannel};

/// The port players connect to unless told otherwise. Browsers use the next
/// one (`crate::invite::browser_addr`).
pub const DEFAULT_PORT: u16 = 7777;

/// Connections at a time: a full pod game and a crowd watching it.
const MAX_CONNS: usize = 64;

pub struct HostOptions {
    /// The TCP port; browsers get the next one up. 0 picks free ones.
    pub port: u16,
    /// What the server is called in others' LAN lists.
    pub name: String,
    /// `LobbyOptions::save_dir`.
    pub save_dir: Option<PathBuf>,
    /// Answer LAN searches (`super::discovery`).
    pub announce: bool,
}

/// A running lobby server. Dropping it stops taking connections and closes the
/// open lobbies; matches being played go on to their end, as long as the
/// program does.
pub struct LobbyHost {
    port: u16,
    ws_port: Option<u16>,
    ipv6: bool,
    activity: Arc<LobbyActivity>,
    leaving: Arc<handover::Leaving>,
    stop: Arc<AtomicBool>,
    announcer: Option<discovery::Announcer>,
}

impl Drop for LobbyHost {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Holds one of the [`MAX_CONNS`] places.
struct Place(#[allow(dead_code)] Arc<()>);

type NewConn = (ConnId, SeatChannel, Place);

impl LobbyHost {
    /// Start one. Fails if the port is taken; a server without browsers or
    /// LAN search is still a server, so those only print a warning.
    pub fn start(options: HostOptions) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, options.port))?;
        let port = listener.local_addr()?.port();
        let ws_listener = port
            .checked_add(1)
            .ok_or_else(|| io::ErrorKind::AddrNotAvailable.into())
            .and_then(|p| TcpListener::bind((Ipv4Addr::UNSPECIFIED, p)))
            .inspect_err(|e| eprintln!("host: browsers can't join: {e}"))
            .ok();
        let ws_port = ws_listener.as_ref().and_then(|l| l.local_addr().ok()).map(|a| a.port());
        // A machine without IPv6 has nobody to miss there.
        let listener_6 = listen_6(port).ok();
        let ws_listener_6 = ws_port.filter(|_| listener_6.is_some()).and_then(|p| listen_6(p).ok());

        let activity: Arc<LobbyActivity> = Arc::default();
        let leaving: Arc<handover::Leaving> = Arc::default();
        let stop: Arc<AtomicBool> = Arc::default();
        let (conn_tx, conn_rx) = mpsc::channel::<NewConn>();
        let lobby = LobbyOptions {
            save_dir: options.save_dir,
            activity: Arc::clone(&activity),
            leaving: Arc::clone(&leaving),
            stop: Arc::clone(&stop),
            ..LobbyOptions::default()
        };
        spawn_lobbies(conn_rx, lobby)?;
        let accept = Accept {
            conn_tx,
            next_id: Arc::default(),
            places: Arc::default(),
            stop: Arc::clone(&stop),
        };
        let ipv6 = listener_6.is_some();
        for l in ws_listener.into_iter().chain(ws_listener_6) {
            accept.clone().spawn(l, ws_seat)?;
        }
        for l in std::iter::once(listener).chain(listener_6) {
            accept.clone().spawn(l, tcp_seat)?;
        }

        let announcer = options
            .announce
            .then(|| discovery::announce(&options.name, port, Arc::clone(&activity)))
            .transpose()
            .inspect_err(|e| eprintln!("host: LAN search won't find this game: {e}"))
            .unwrap_or_default();
        Ok(Self { port, ws_port, ipv6, activity, leaving, stop, announcer })
    }

    /// Where a client on this machine connects.
    pub fn local_addr(&self) -> SocketAddr {
        (Ipv4Addr::LOCALHOST, self.port).into()
    }

    /// Where a client elsewhere on the network connects, if this machine is on
    /// one.
    pub fn lan_addr(&self) -> Option<SocketAddr> {
        discovery::local_ip().map(|ip| SocketAddr::new(ip, self.port))
    }

    /// The browsers' port, if there is one.
    pub fn ws_port(&self) -> Option<u16> {
        self.ws_port
    }

    /// Whether players can come by IPv6 as well.
    pub fn takes_ipv6(&self) -> bool {
        self.ipv6
    }

    /// Whether LAN searches find it.
    pub fn is_announced(&self) -> bool {
        self.announcer.is_some()
    }

    /// To leave without ending the games that others play here.
    pub fn leaving(&self) -> &handover::Leaving {
        &self.leaving
    }

    /// Matches being played.
    pub fn playing(&self) -> usize {
        self.activity.playing.load(Ordering::Relaxed)
    }
}

/// Listen on `port` by IPv6 alone: the same number by IPv4 is taken already,
/// by us.
fn listen_6(port: u16) -> io::Result<TcpListener> {
    use socket2::{Domain, Protocol, Socket, Type};
    let socket = Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP))?;
    socket.set_only_v6(true)?;
    // As the standard library does for the other, so that a game hosted again
    // needn't wait for the connections of the last. On Windows it means that
    // two programs can have the port.
    #[cfg(not(windows))]
    socket.set_reuse_address(true)?;
    socket.bind(&SocketAddr::from((Ipv6Addr::UNSPECIFIED, port)).into())?;
    socket.listen(128)?;
    Ok(socket.into())
}

/// What the accept loops share.
#[derive(Clone)]
struct Accept {
    conn_tx: mpsc::Sender<NewConn>,
    next_id: Arc<AtomicU64>,
    places: Arc<()>,
    stop: Arc<AtomicBool>,
}

impl Accept {
    fn spawn(self, listener: TcpListener, seat: fn(TcpStream) -> io::Result<SeatChannel>) -> io::Result<()> {
        // Polled, to notice `stop`: nothing portable wakes a blocked accept.
        listener.set_nonblocking(true)?;
        thread::Builder::new().name("crab-accept".into()).spawn(move || {
            while !self.stop.load(Ordering::Relaxed) {
                let Ok((stream, peer)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(50));
                    continue;
                };
                let place = Place(Arc::clone(&self.places));
                // Itself among them, and each loop's own: four at most.
                if Arc::strong_count(&self.places) > MAX_CONNS + 5 {
                    eprintln!("host: refusing {peer}: {MAX_CONNS} connections already");
                    continue;
                }
                // On its own thread: a browser's handshake waits for the
                // browser. Nobody is there to hear of it once the lobby is
                // gone, and then `stop` ends this loop.
                let (conn_tx, next_id) = (self.conn_tx.clone(), Arc::clone(&self.next_id));
                thread::spawn(move || {
                    // Some platforms hand down the listener's mode.
                    match stream.set_nonblocking(false).and_then(|()| seat(stream)) {
                        Ok(ch) => {
                            let id = ConnId(next_id.fetch_add(1, Ordering::Relaxed));
                            let _ = conn_tx.send((id, ch, place));
                        }
                        Err(e) => eprintln!("host: {peer} didn't connect: {e}"),
                    }
                });
            }
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::{ClientMsg, LobbyFormat, ServerMsg, TableSettings};
    use crate::server::tcp_client;

    fn hosted() -> LobbyHost {
        LobbyHost::start(HostOptions { port: 0, name: "test".into(), save_dir: None, announce: false }).unwrap()
    }

    /// The first message `pick` takes, within five seconds.
    fn wait_for<T>(rx: &mpsc::Receiver<ServerMsg>, mut pick: impl FnMut(ServerMsg) -> Option<T>) -> T {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if let Some(t) = pick(rx.recv_timeout(left).expect("still connected, and in time")) {
                return t;
            }
        }
    }

    /// Two players on real sockets: the host makes a private lobby, the guest
    /// joins with its code, and they are in a match.
    #[test]
    fn a_guest_joins_a_hosted_game_by_its_code() {
        let host = hosted();
        let join = || tcp_client(TcpStream::connect(host.local_addr()).unwrap()).unwrap();
        let (alice, bob) = (join(), join());
        alice.tx.send(ClientMsg::CreateLobby {
            name: "ours".into(),
            format: LobbyFormat::Constructed,
            settings: TableSettings { private: true, ..Default::default() },
        }).unwrap();
        let code = wait_for(&alice.rx, |m| match m {
            ServerMsg::LobbyJoined { lobby, .. } => Some(lobby.code),
            _ => None,
        });
        bob.tx.send(ClientMsg::ListLobbies).unwrap();
        let listed = wait_for(&bob.rx, |m| match m {
            ServerMsg::LobbyList { lobbies } => Some(lobbies.len()),
            _ => None,
        });
        assert_eq!(listed, 0, "a private lobby isn't listed");
        bob.tx.send(ClientMsg::JoinByCode { code: code.to_lowercase() }).unwrap();
        wait_for(&alice.rx, |m| {
            matches!(&m, ServerMsg::LobbyJoined { lobby, .. } if lobby.players == 2).then_some(())
        });
        alice.tx.send(ClientMsg::StartLobby).unwrap();
        for c in [&alice, &bob] {
            wait_for(&c.rx, |m| matches!(m, ServerMsg::MatchStarted { .. }).then_some(()));
        }
    }

    /// Where the machine has IPv6, a player comes to the same port by it.
    #[test]
    fn a_guest_comes_by_ipv6() {
        let host = hosted();
        let here = TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).is_ok();
        assert_eq!(host.takes_ipv6(), here);
        if here {
            let guest = tcp_client(TcpStream::connect((Ipv6Addr::LOCALHOST, host.port)).unwrap()).unwrap();
            wait_for(&guest.rx, |m| matches!(m, ServerMsg::Welcome { .. }).then_some(()));
            assert!(TcpStream::connect((Ipv6Addr::LOCALHOST, host.ws_port().unwrap())).is_ok());
        }
    }

    /// Stopping frees the ports for the next game and closes waiting
    /// connections.
    #[test]
    fn a_stopped_host_lets_go() {
        let host = hosted();
        let (port, ws_port) = (host.port, host.ws_port());
        let waiting = tcp_client(TcpStream::connect(host.local_addr()).unwrap()).unwrap();
        wait_for(&waiting.rx, |m| matches!(m, ServerMsg::LobbyList { .. }).then_some(()));
        drop(host);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while waiting.rx.recv_timeout(Duration::from_secs(5)).is_ok() {
            assert!(std::time::Instant::now() < deadline);
        }
        for p in [Some(port), ws_port].into_iter().flatten() {
            while TcpStream::connect(("127.0.0.1", p)).is_ok() {
                assert!(std::time::Instant::now() < deadline, "port {p} still open");
                thread::sleep(Duration::from_millis(20));
            }
        }
    }
}
