//! Finding servers on the local network, so nobody types an IP address.
//!
//! A client shouts [`PROBE`] to its network over UDP; every server that hears
//! it answers with an [`Announcement`], and the address the answer comes from
//! is where the server is. Nothing is broadcast unasked, and a server answers
//! only private addresses: this is for the room, not for the internet.
//!
//! A server listens on the first free port of [`PORTS`], and a client asks all
//! of them, so several servers can share a machine. Networks that drop
//! broadcasts (many guest networks) defeat this; an invite
//! (`crate::invite`) works there.

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::net::Version;

use super::lobby::LobbyActivity;

/// Where servers listen for probes: the ports after the default game ones.
pub const PORTS: RangeInclusive<u16> = 7779..=7782;

/// What a client asks. The number is the format of the question, not the game
/// protocol, which the answer carries.
const PROBE: &[u8] = b"crabomination?1";

/// Longest server name shown to others.
const MAX_NAME_CHARS: usize = 40;

/// A server's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Announcement {
    /// Random per run: a server heard on two addresses is one server.
    instance: u64,
    name: String,
    /// Its TCP port, on the address the answer came from.
    port: u16,
    version: Version,
    /// Lobbies anyone can join.
    #[serde(default)]
    open: usize,
    /// Matches being played.
    #[serde(default)]
    playing: usize,
}

/// A server [`search`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundServer {
    pub name: String,
    pub addr: SocketAddr,
    pub version: Version,
    pub open: usize,
    pub playing: usize,
}

/// Answers probes until dropped.
pub struct Announcer {
    stop: Arc<AtomicBool>,
}

impl Drop for Announcer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Let clients on this network find the server called `name` whose TCP
/// listener is on `port`.
pub fn announce(name: &str, port: u16, activity: Arc<LobbyActivity>) -> io::Result<Announcer> {
    announce_on(PORTS, name, port, activity)
}

fn announce_on(
    ports: RangeInclusive<u16>,
    name: &str,
    port: u16,
    activity: Arc<LobbyActivity>,
) -> io::Result<Announcer> {
    let mut tried = Err(io::ErrorKind::AddrInUse.into());
    for p in ports {
        tried = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, p));
        if tried.is_ok() {
            break;
        }
    }
    let socket = tried?;
    // How soon a dropped `Announcer` is noticed.
    socket.set_read_timeout(Some(Duration::from_millis(500)))?;
    let instance = super::lobby::random_u64();
    let name = clean_name(name);
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    thread::Builder::new().name("crab-announce".into()).spawn(move || {
        let mut buf = [0u8; 64];
        while !stopped.load(Ordering::Relaxed) {
            // Timeouts, and the errors Windows reports here for an earlier
            // answer nobody received.
            let Ok((n, from)) = socket.recv_from(&mut buf) else { continue };
            if &buf[..n] != PROBE || !is_local(from.ip()) {
                continue;
            }
            let answer = Announcement {
                instance,
                name: name.clone(),
                port,
                version: Version::OURS,
                open: activity.open.load(Ordering::Relaxed),
                playing: activity.playing.load(Ordering::Relaxed),
            };
            if let Ok(json) = serde_json::to_vec(&answer) {
                let _ = socket.send_to(&json, from);
            }
        }
    })?;
    Ok(Announcer { stop })
}

/// Ask the local network for servers and collect the answers for `window`.
/// Sorted by name. Blocks: call it off the main thread.
pub fn search(window: Duration) -> io::Result<Vec<FoundServer>> {
    search_on(PORTS, window)
}

fn search_on(ports: RangeInclusive<u16>, window: Duration) -> io::Result<Vec<FoundServer>> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_broadcast(true)?;
    let mut targets = vec![Ipv4Addr::LOCALHOST, Ipv4Addr::BROADCAST];
    // Windows sends the limited broadcast out of one interface only, which may
    // be a virtual one; the subnet's own address goes to the right one. A home
    // network is a /24.
    if let Some(IpAddr::V4(ip)) = local_ip() {
        let [a, b, c, _] = ip.octets();
        targets.push(Ipv4Addr::new(a, b, c, 255));
    }
    let ask = || {
        for ip in &targets {
            for port in ports.clone() {
                // A target that can't be reached just doesn't answer.
                let _ = socket.send_to(PROBE, (*ip, port));
            }
        }
    };
    let start = Instant::now();
    ask();
    // Once more half way, for a packet lost on Wi-Fi.
    let mut again = Some(start + window / 2);
    let mut found: HashMap<u64, FoundServer> = HashMap::new();
    let mut buf = [0u8; 1024];
    while let left = (start + window).saturating_duration_since(Instant::now())
        && !left.is_zero()
    {
        if again.is_some_and(|at| Instant::now() >= at) {
            again = None;
            ask();
        }
        let until_again = again.map_or(left, |at| at.saturating_duration_since(Instant::now()).min(left));
        socket.set_read_timeout(Some(until_again.max(Duration::from_millis(1))))?;
        let Ok((n, from)) = socket.recv_from(&mut buf) else { continue };
        let Ok(a) = serde_json::from_slice::<Announcement>(&buf[..n]) else { continue };
        let server = FoundServer {
            name: clean_name(&a.name),
            addr: SocketAddr::new(from.ip(), a.port),
            version: a.version,
            open: a.open,
            playing: a.playing,
        };
        match found.get_mut(&a.instance) {
            // Heard on several addresses: keep one that others can use too.
            Some(known) if known.addr.ip().is_loopback() => *known = server,
            Some(_) => {}
            None => {
                found.insert(a.instance, server);
            }
        }
    }
    let mut found: Vec<FoundServer> = found.into_values().collect();
    found.sort_by(|a, b| (&a.name, a.addr).cmp(&(&b.name, b.addr)));
    Ok(found)
}

/// This machine's address on its network, for an invite to a game it hosts.
/// Picks the interface that would reach the internet; nothing is sent.
pub fn local_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // TEST-NET-1: an address nobody has.
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

/// Private, link-local or loopback.
fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback(),
    }
}

/// A name fit for a list: one line, no control characters, not too long.
fn clean_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(MAX_NAME_CHARS).collect();
    match name.trim() {
        "" => "Crabomination server".into(),
        name => name.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ports of this test's own, so a real server on this machine doesn't
    /// answer.
    fn free_ports() -> RangeInclusive<u16> {
        loop {
            let first = UdpSocket::bind("0.0.0.0:0").unwrap().local_addr().unwrap().port();
            if first < u16::MAX - 1 && UdpSocket::bind(("0.0.0.0", first + 1)).is_ok() {
                return first..=first + 1;
            }
        }
    }

    #[test]
    fn servers_on_one_machine_are_each_found_once_until_they_stop() {
        let ports = free_ports();
        let busy = Arc::new(LobbyActivity::default());
        busy.open.store(2, Ordering::Relaxed);
        busy.playing.store(1, Ordering::Relaxed);
        let b = announce_on(ports.clone(), "B\u{7}ob's\n game", 7777, busy).unwrap();
        let _a = announce_on(ports.clone(), "Alice's game", 7790, Arc::default()).unwrap();
        assert!(announce_on(ports.clone(), "no room", 1, Arc::default()).is_err());

        let found = search_on(ports.clone(), Duration::from_millis(400)).unwrap();
        let seen: Vec<_> = found.iter().map(|f| (f.name.as_str(), f.addr.port(), f.open, f.playing)).collect();
        assert_eq!(seen, [("Alice's game", 7790, 0, 0), ("Bob's game", 7777, 2, 1)]);
        assert!(found.iter().all(|f| f.version == Version::OURS));

        drop(b);
        thread::sleep(Duration::from_millis(700));
        let left = search_on(ports, Duration::from_millis(300)).unwrap();
        assert_eq!(left.len(), 1, "{left:?}");
    }

    #[test]
    fn only_the_room_is_answered() {
        for ip in ["127.0.0.1", "192.168.1.9", "10.1.2.3", "172.16.0.1", "169.254.3.4"] {
            assert!(is_local(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "172.32.0.1", "100.64.0.1", "2001:db8::1"] {
            assert!(!is_local(ip.parse().unwrap()), "{ip}");
        }
    }
}
