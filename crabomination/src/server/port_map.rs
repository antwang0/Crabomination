//! Asking the router to let players in from the internet, by UPnP: what a home
//! router with "UPnP" switched on does for any game that asks. It passes a port
//! of its own on to this machine for as long as [`Opened`] is there.
//!
//! Three steps: a multicast question finds the router, the description it
//! names says where its commands go, and two of those give its public address
//! and open the port. Many routers have it switched off, and an address the
//! provider shares among customers can't be reached whatever the router does;
//! [`open`] says which it was.
//!
//! IPv6 is another way in, and then the only one. There every machine has a
//! public address of its own, which no provider shares out, and the router only
//! keeps strangers off it. It is asked to let them in to these ports, by the
//! same protocol's newer service; one that doesn't know it may let them in
//! anyway, or never, and nobody in here can tell. A friend needs IPv6 too.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6, TcpStream, UdpSocket};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// Where devices listen for the question.
const SEARCH: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(239, 255, 255, 250), 1900);
/// The same over IPv6: this link, and this site.
const SEARCH_6: [Ipv6Addr; 2] = [Ipv6Addr::new(0xff02, 0, 0, 0, 0, 0, 0, 0xc), Ipv6Addr::new(0xff05, 0, 0, 0, 0, 0, 0, 0xc)];
/// What a router is asked for by, and a stricter one's newer name.
const ROUTERS: [&str; 2] =
    ["urn:schemas-upnp-org:device:InternetGatewayDevice:1", "urn:schemas-upnp-org:device:InternetGatewayDevice:2"];
/// What opens a port of its own to the internet, by any of its names, and what
/// lets the internet in to an address behind it.
const PORTS: &[&str] = &["WANIPConnection", "WANPPPConnection"];
const FIREWALL: &[&str] = &["WANIPv6FirewallControl"];
/// How long routers have to answer it.
const SEARCH_TIME: Duration = Duration::from_secs(3);
/// For each step of a conversation with one.
const TIMEOUT: Duration = Duration::from_secs(4);
/// A description or an answer is a few kilobytes.
const MAX_REPLY: u64 = 256 * 1024;
/// How long a port stays open if this program ends without closing it. It is
/// asked for again at half of that.
const LEASE: Duration = Duration::from_secs(2 * 60 * 60);
/// UPnP's errors for a port that goes to another machine, and for a router
/// that doesn't do leases.
const TAKEN: u32 = 718;
const ONLY_FOREVER: u32 = 725;

/// Why nobody can join from the internet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// No router answered: it has none, or UPnP is off.
    NoRouter,
    /// It said no, or nothing that could be read.
    Router(String),
    /// The router's own address isn't one of the internet's.
    Shared(Ipv4Addr),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::NoRouter => write!(f, "No router answered. Switch UPnP on in its settings, or forward the port there"),
            Refusal::Router(why) => write!(f, "The router didn't open the port: {why}"),
            Refusal::Shared(ip) => {
                write!(f, "Your router is behind another one, maybe your provider's, and nobody can reach it ({ip} isn't a public address)")
            }
        }
    }
}

impl From<io::Error> for Refusal {
    fn from(e: io::Error) -> Self {
        Refusal::Router(e.to_string())
    }
}

/// How the asking goes, for whoever shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Asking,
    /// Where players on the internet connect.
    Open(SocketAddr),
    /// Why they can't. With an address, nobody knows: a friend who has IPv6
    /// too may get in there, unless something on the way stops them.
    Refused(Refusal, Option<SocketAddrV6>),
}

/// Where the asking happens.
struct Network {
    search: SocketAddr,
    search_6: Vec<SocketAddr>,
    /// This machine's public address, if players can come in by it.
    here_6: Option<Ipv6Addr>,
}

/// Ports the router keeps open for this machine. Dropping it closes them.
pub struct Opened {
    state: Arc<Mutex<State>>,
    /// Hung up, it is time to close them.
    _stay: mpsc::Sender<()>,
}

impl Opened {
    pub fn state(&self) -> State {
        self.state.lock().map_or(State::Asking, |state| state.clone())
    }
}

/// Ask for `count` ports in a row to go to those from `port` of this machine,
/// on a thread that keeps them open afterwards. `ipv6`: this machine listens
/// there too.
pub fn open(port: u16, count: u16, ipv6: bool) -> io::Result<Opened> {
    // Which of a machine's networks a multicast goes out on is its number's
    // say. One that isn't there is an error at once.
    let on_every = |ip: Ipv6Addr| (0..64).map(move |network| SocketAddrV6::new(ip, SEARCH.port(), 0, network).into());
    let network = Network {
        search: SEARCH.into(),
        search_6: SEARCH_6.into_iter().flat_map(on_every).collect(),
        here_6: ipv6.then(public_ipv6).flatten(),
    };
    open_at(network, port, count)
}

/// The address of this machine that the internet's IPv6 sees, if it has any.
/// Nothing is sent.
fn public_ipv6() -> Option<Ipv6Addr> {
    let socket = UdpSocket::bind((Ipv6Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv6Addr::new(0x2001, 0x4860, 0x4860, 0, 0, 0, 0, 0x8888), 53)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V6(ip) if is_public_6(ip) => Some(ip),
        _ => None,
    }
}

/// What lets players in.
enum Way {
    /// Ports of the router's own, from this one on.
    Ports { router: Router, first: u16 },
    /// Its word that they may come to `at`, by the numbers it gave.
    Firewall { router: Router, at: SocketAddrV6, holes: Vec<String> },
    /// Nothing is in it.
    Free,
}

impl Way {
    fn find(network: &Network, port: u16, count: u16) -> Result<(SocketAddr, Way), State> {
        let why = match find(network.search, network.here_6, PORTS).and_then(|router| Ok((router.open(port, count)?, router))) {
            Ok((public, router)) => return Ok((public.into(), Way::Ports { router, first: public.port() })),
            Err(why) => why,
        };
        let Some(here) = network.here_6 else { return Err(State::Refused(why, None)) };
        // Most take the question only from the address that it is about, so by
        // IPv6; a few know the service and are found the old way.
        for search in [&network.search_6[..], &[network.search]] {
            let Ok(router) = find_any(search, network.here_6, FIREWALL) else { continue };
            match router.let_in(here, port, count) {
                Ok((at, holes)) => {
                    let way = if holes.is_empty() { Way::Free } else { Way::Firewall { router, at, holes } };
                    return Ok((at.into(), way));
                }
                Err(e) => eprintln!("router: IPv6 stays shut: {e}"),
            }
        }
        Err(State::Refused(why, Some(SocketAddrV6::new(here, port, 0, 0))))
    }

    /// Ask again before it runs out, and say where players come now if that
    /// has changed: an IPv6 address may last a day. A router that forgets,
    /// after losing its power for example, is told again.
    fn keep(&mut self, port: u16, count: u16) -> Result<Option<SocketAddr>, Refusal> {
        match self {
            Way::Ports { router, first } => router.map_all(*first, port, count)?,
            Way::Firewall { router, at, holes } => {
                let here = public_ipv6().unwrap_or(*at.ip());
                (*at, *holes) = router.let_in(here, port, count)?;
                return Ok(Some((*at).into()));
            }
            Way::Free => {}
        }
        Ok(None)
    }

    fn close(self, count: u16) {
        match self {
            Way::Ports { router, first } => router.close(first, count),
            Way::Firewall { router, holes, .. } => router.shut(&holes),
            Way::Free => {}
        }
    }
}

fn open_at(network: Network, port: u16, count: u16) -> io::Result<Opened> {
    let state = Arc::new(Mutex::new(State::Asking));
    let (stay, left) = mpsc::channel::<()>();
    let shown = Arc::clone(&state);
    std::thread::Builder::new().name("crab-router".into()).spawn(move || {
        let say = |now| {
            if let Ok(mut state) = shown.lock() {
                *state = now;
            }
        };
        let mut way = match Way::find(&network, port, count) {
            Ok((public, way)) => {
                say(State::Open(public));
                way
            }
            Err(refused) => return say(refused),
        };
        while left.recv_timeout(LEASE / 2) == Err(mpsc::RecvTimeoutError::Timeout) {
            // One that refuses now may take it the next time.
            match way.keep(port, count) {
                Ok(Some(public)) => say(State::Open(public)),
                Ok(None) => {}
                Err(why) => eprintln!("router: the port isn't open any more: {why}"),
            }
        }
        way.close(count);
    })?;
    Ok(Opened { state, _stay: stay })
}

/// Where a router takes its commands.
struct Router {
    addr: SocketAddr,
    path: String,
    /// Its kind of connection, which the commands name.
    service: String,
}

/// The first router asked at `search` that answers and has one of `services`.
/// `here`: as in [`Network`].
fn find(search: SocketAddr, here: Option<Ipv6Addr>, services: &[&str]) -> Result<Router, Refusal> {
    find_any(&[search], here, services)
}

fn find_any(search: &[SocketAddr], here: Option<Ipv6Addr>, services: &[&str]) -> Result<Router, Refusal> {
    let Some(first) = search.first() else { return Err(Refusal::NoRouter) };
    let any: IpAddr = if first.is_ipv6() { Ipv6Addr::UNSPECIFIED.into() } else { Ipv4Addr::UNSPECIFIED.into() };
    let socket = UdpSocket::bind((any, 0))?;
    let mut sent = false;
    for (at, kind) in search.iter().flat_map(|at| ROUTERS.map(|kind| (at, kind))) {
        let host = match at {
            SocketAddr::V4(_) => SEARCH.to_string(),
            SocketAddr::V6(at) => format!("[{}]:{}", at.ip(), SEARCH.port()),
        };
        let ask = format!("M-SEARCH * HTTP/1.1\r\nHOST: {host}\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {kind}\r\n\r\n");
        sent |= socket.send_to(ask.as_bytes(), at).is_ok();
    }
    // Without a network there is nobody to ask.
    if !sent {
        return Err(Refusal::NoRouter);
    }
    let until = Instant::now() + SEARCH_TIME;
    let mut asked = Vec::new();
    let mut why = Refusal::NoRouter;
    let mut reply = [0u8; 2048];
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(why);
        }
        socket.set_read_timeout(Some(left))?;
        let Ok((n, from)) = socket.recv_from(&mut reply) else { return Err(why) };
        let text = String::from_utf8_lossy(&reply[..n]);
        let Some(mut url) = header(&text, "location").and_then(Url::read) else { continue };
        // Its own word for where it is, and nobody else's. By IPv6 it has
        // several: that on this link, and those of the network this machine
        // has its own from.
        let its_own = match (url.addr.ip(), from.ip()) {
            (IpAddr::V6(ip), IpAddr::V6(_)) if here.is_some_and(|here| ip.segments()[..4] == here.segments()[..4]) => true,
            (ip, from) => ip == from,
        };
        if !its_own || asked.contains(&url) {
            continue;
        }
        if let (SocketAddr::V6(url), SocketAddr::V6(from)) = (&mut url.addr, from)
            && url.ip() == from.ip()
        {
            url.set_scope_id(from.scope_id());
        }
        match describe(&url, services) {
            Ok(router) => return Ok(router),
            Err(e) => why = e,
        }
        asked.push(url);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Url {
    addr: SocketAddr,
    path: String,
}

impl Url {
    /// `http://192.168.1.1:5000/desc.xml`. Routers go by their numbers.
    fn read(url: &str) -> Option<Url> {
        let rest = url.trim().strip_prefix("http://")?;
        let (host, path) = rest.split_once('/').map_or((rest, "/".to_string()), |(host, path)| (host, format!("/{path}")));
        let addr = host.parse().or_else(|_| host.trim_matches(['[', ']']).parse::<IpAddr>().map(|ip| SocketAddr::new(ip, 80)));
        let addr = addr.ok()?;
        // It goes into a request as it is.
        (!path.contains(|c: char| c.is_whitespace() || c.is_control())).then_some(Url { addr, path })
    }
}

/// Read the description at `url` for the way to one of `services`.
fn describe(url: &Url, services: &[&str]) -> Result<Router, Refusal> {
    let (_, page) = request(url, "GET", "", "")?;
    for service in page.split("<service>").skip(1) {
        let service = service.split("</service>").next().unwrap_or_default();
        let (Some(kind), Some(control)) = (tag(service, "serviceType"), tag(service, "controlURL")) else { continue };
        // It goes into a header and into XML as it is.
        let named = kind.chars().all(|c| c.is_ascii_alphanumeric() || ":-_.".contains(c));
        if !named || !services.iter().any(|one| kind.contains(one)) {
            continue;
        }
        let path = match Url::read(control) {
            Some(whole) if whole.addr == url.addr => whole.path,
            Some(_) => continue,
            None => format!("/{}", control.trim_start_matches('/')),
        };
        return Ok(Router { addr: url.addr, path, service: kind.to_string() });
    }
    Err(Refusal::Router("it has no internet connection".into()))
}

impl Router {
    /// Open `count` ports to those from `port` here, and say where that is.
    /// If the same numbers are taken, others.
    fn open(&self, port: u16, count: u16) -> Result<SocketAddrV4, Refusal> {
        let reply = self.command("GetExternalIPAddress", &[]).map_err(|(_, why)| Refusal::Router(why))?;
        let public: Ipv4Addr = tag(&reply, "NewExternalIPAddress")
            .and_then(|ip| ip.trim().parse().ok())
            .ok_or_else(|| Refusal::Router("it doesn't know its own address".into()))?;
        if !is_public(public) {
            return Err(Refusal::Shared(public));
        }
        let others = (0..4).map(|i| 20_000 + port % 10_000 + i * 100);
        let mut last = Refusal::NoRouter;
        for first in std::iter::once(port).chain(others) {
            match self.map_all(first, port, count) {
                Ok(()) => return Ok(SocketAddrV4::new(public, first)),
                Err(why) => {
                    self.close(first, count);
                    last = why;
                }
            }
        }
        Err(last)
    }

    fn map_all(&self, first: u16, port: u16, count: u16) -> Result<(), Refusal> {
        (0..count).try_for_each(|i| self.map(first + i, port + i))
    }

    fn map(&self, outside: u16, inside: u16) -> Result<(), Refusal> {
        // The address of this machine that the router sees.
        let here = TcpStream::connect_timeout(&self.addr, TIMEOUT)?.local_addr()?.ip().to_string();
        let ask = |lease: Duration| {
            self.command("AddPortMapping", &[
                ("NewRemoteHost", ""),
                ("NewExternalPort", &outside.to_string()),
                ("NewProtocol", "TCP"),
                ("NewInternalPort", &inside.to_string()),
                ("NewInternalClient", &here),
                ("NewEnabled", "1"),
                ("NewPortMappingDescription", "Crabomination"),
                ("NewLeaseDuration", &lease.as_secs().to_string()),
            ])
        };
        let answer = match ask(LEASE) {
            Err((ONLY_FOREVER, _)) => ask(Duration::ZERO),
            other => other,
        };
        match answer {
            Ok(_) => Ok(()),
            Err((TAKEN, _)) => Err(Refusal::Router(format!("port {outside} goes to another machine"))),
            Err((_, why)) => Err(Refusal::Router(why)),
        }
    }

    fn close(&self, first: u16, count: u16) {
        for port in first..first + count {
            let port = port.to_string();
            let _ = self.command(
                "DeletePortMapping",
                &[("NewRemoteHost", ""), ("NewExternalPort", &port), ("NewProtocol", "TCP")],
            );
        }
    }

    /// Let the internet in to `count` ports from `port` of this machine, whose
    /// public address is `here`, and say where that is and the numbers this goes
    /// by: none, if nobody is kept out. Asked again, it lasts longer.
    fn let_in(&self, here: Ipv6Addr, port: u16, count: u16) -> Result<(SocketAddrV6, Vec<String>), Refusal> {
        let said = |reply: &str, name: &str| tag(reply, name).map(|v| matches!(v.trim(), "1" | "true" | "yes"));
        let reply = self.command("GetFirewallStatus", &[]).map_err(|(_, why)| Refusal::Router(why))?;
        // A machine has several addresses: the one the router knows it by.
        let here = match TcpStream::connect_timeout(&self.addr, TIMEOUT)?.local_addr()?.ip() {
            IpAddr::V6(ip) if is_public_6(ip) => ip,
            _ => here,
        };
        let at = SocketAddrV6::new(here, port, 0, 0);
        if said(&reply, "FirewallEnabled") == Some(false) {
            return Ok((at, vec![]));
        }
        if said(&reply, "InboundPinholeAllowed") == Some(false) {
            return Err(Refusal::Router("it lets nobody in by IPv6".into()));
        }
        let mut holes = Vec::new();
        for port in port..port + count {
            let asked = self.command("AddPinhole", &[
                ("RemoteHost", ""),
                ("RemotePort", "0"),
                ("InternalClient", &here.to_string()),
                ("InternalPort", &port.to_string()),
                ("Protocol", "6"),
                ("LeaseTime", &LEASE.as_secs().to_string()),
            ]);
            match asked {
                Ok(reply) => {
                    // It goes into XML as it is.
                    let number = tag(&reply, "UniqueID").unwrap_or_default().trim();
                    holes.push(number.chars().filter(char::is_ascii_alphanumeric).collect());
                }
                Err((_, why)) => {
                    self.shut(&holes);
                    return Err(Refusal::Router(why));
                }
            }
        }
        Ok((at, holes))
    }

    fn shut(&self, holes: &[String]) {
        for hole in holes {
            let _ = self.command("DeletePinhole", &[("UniqueID", hole)]);
        }
    }

    /// The answer to a command, or UPnP's number for what is wrong and its
    /// words for it.
    fn command(&self, name: &str, with: &[(&str, &str)]) -> Result<String, (u32, String)> {
        let with: String = with.iter().map(|(key, value)| format!("<{key}>{value}</{key}>")).collect();
        let body = format!(
            "<?xml version=\"1.0\"?>\r\n<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
             s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:{name} xmlns:u=\"{service}\">\
             {with}</u:{name}></s:Body></s:Envelope>\r\n",
            service = self.service,
        );
        let headers =
            format!("Content-Type: text/xml; charset=\"utf-8\"\r\nSOAPAction: \"{}#{name}\"\r\n", self.service);
        let url = Url { addr: self.addr, path: self.path.clone() };
        let (status, reply) = request(&url, "POST", &headers, &body).map_err(|e| (0, e.to_string()))?;
        if status == 200 {
            return Ok(reply);
        }
        let number = tag(&reply, "errorCode").and_then(|n| n.trim().parse().ok()).unwrap_or(0);
        let words = tag(&reply, "errorDescription").map(str::trim).filter(|words| !words.is_empty());
        Err((number, words.map_or_else(|| format!("error {}", if number > 0 { number } else { status }), str::to_string)))
    }
}

/// One request and its answer: the status, and the body.
fn request(url: &Url, method: &str, headers: &str, body: &str) -> io::Result<(u32, String)> {
    let mut stream = TcpStream::connect_timeout(&url.addr, TIMEOUT)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    // Without the number of the network it is on, which only counts in here.
    let host = match url.addr {
        SocketAddr::V6(at) => format!("[{}]:{}", at.ip(), at.port()),
        at => at.to_string(),
    };
    let text = format!(
        "{method} {} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nContent-Length: {}\r\n{headers}\r\n{body}",
        url.path,
        body.len(),
    );
    stream.write_all(text.as_bytes())?;
    let until = Instant::now() + TIMEOUT;
    let mut reply = Vec::new();
    let mut part = [0u8; 4096];
    loop {
        // One that keeps the line open all the same has said how much there is.
        if whole(&reply) || reply.len() as u64 > MAX_REPLY || Instant::now() > until {
            break;
        }
        match stream.read(&mut part) {
            Ok(0) => break,
            Ok(n) => reply.extend_from_slice(&part[..n]),
            Err(e) if reply.is_empty() => return Err(e),
            Err(_) => break,
        }
    }
    let reply = String::from_utf8_lossy(&reply);
    let (head, body) = reply.split_once("\r\n\r\n").unwrap_or((&reply, ""));
    let status = head.split(' ').nth(1).and_then(|n| n.parse().ok()).ok_or(io::ErrorKind::InvalidData)?;
    let chunked = header(head, "transfer-encoding").is_some_and(|how| how.eq_ignore_ascii_case("chunked"));
    Ok((status, if chunked { unchunk(body) } else { body.to_string() }))
}

/// Whether `reply` is as long as it says it is.
fn whole(reply: &[u8]) -> bool {
    let Some(at) = reply.windows(4).position(|four| four == b"\r\n\r\n") else { return false };
    let head = String::from_utf8_lossy(&reply[..at]);
    let length = header(&head, "content-length").and_then(|n| n.parse::<usize>().ok());
    length.is_some_and(|n| reply.len() >= at + 4 + n)
}

fn unchunk(body: &str) -> String {
    let (mut out, mut rest) = (String::new(), body);
    while let Some((size, after)) = rest.split_once("\r\n") {
        let size = usize::from_str_radix(size.split(';').next().unwrap_or_default().trim(), 16).unwrap_or(0);
        let Some(part) = after.get(..size).filter(|_| size > 0) else { break };
        out.push_str(part);
        rest = after[size..].trim_start_matches("\r\n");
    }
    out
}

fn header<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

/// What is in the first `<name>`.
fn tag<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let from = xml.find(&format!("<{name}>"))? + name.len() + 2;
    let len = xml[from..].find(&format!("</{name}>"))?;
    Some(&xml[from..from + len])
}

/// Whether the rest of the internet can reach `ip`: not a home network's, nor
/// one of those a provider hands out behind a router of its own.
fn is_public(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    let shared = a == 100 && b & 0xC0 == 64 || (a, b, c) == (192, 0, 0);
    !(ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() || ip.is_broadcast() || shared)
}

/// The same for IPv6: not this link's own addresses, nor a home network's, nor
/// those that only wrap an IPv4 one.
fn is_public_6(ip: Ipv6Addr) -> bool {
    let [a, b, ..] = ip.segments();
    a & 0xE000 == 0x2000 && a != 0x2002 && !(a == 0x2001 && b < 0x200)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A router on this machine: it answers the search, and its commands as
    /// `answer` has them, which are listed. The list says what was asked.
    fn router(answer: impl Fn(&str, &str) -> (u32, String) + Send + 'static) -> (SocketAddr, mpsc::Receiver<String>) {
        let http = TcpListener::bind("127.0.0.1:0").unwrap();
        let ssdp = UdpSocket::bind("127.0.0.1:0").unwrap();
        let (at, search) = (http.local_addr().unwrap(), ssdp.local_addr().unwrap());
        std::thread::spawn(move || {
            let mut text = [0u8; 1024];
            while let Ok((_, from)) = ssdp.recv_from(&mut text) {
                // Someone else's address first, which nobody should go to.
                for url in ["http://10.9.8.7:1/x".to_string(), format!("http://{at}/desc.xml")] {
                    let _ = ssdp.send_to(format!("HTTP/1.1 200 OK\r\nLocation: {url}\r\n\r\n").as_bytes(), from);
                }
            }
        });
        let (asked, list) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in http.incoming() {
                let mut stream = stream.unwrap();
                let mut text = Vec::new();
                let mut part = [0u8; 4096];
                while !whole(&text) {
                    match stream.read(&mut part) {
                        Ok(n) if n > 0 => text.extend_from_slice(&part[..n]),
                        _ => break,
                    }
                }
                let text = String::from_utf8(text).unwrap();
                if text.is_empty() {
                    continue;
                }
                let (status, body) = if text.starts_with("GET /desc.xml ") {
                    let service = |kind: &str, url: &str| {
                        format!("<service><serviceType>urn:x:service:{kind}:1</serviceType><controlURL>{url}</controlURL></service>")
                    };
                    let firewall = service("WANIPv6FirewallControl", "/control");
                    (200, service("Layer3Forwarding", "/no") + &service("WANIPConnection", "/control") + &firewall)
                } else {
                    assert!(text.starts_with("POST /control "), "{text}");
                    let name = header(&text, "soapaction").unwrap().split('#').nth(1).unwrap().trim_matches('"').to_string();
                    let any = |names: [&str; 3]| names.into_iter().find_map(|name| tag(&text, name)).unwrap_or_default();
                    let port = any(["NewExternalPort", "InternalClient", "UniqueID"]);
                    let to = any(["NewInternalPort", "InternalPort", "-"]);
                    let lease = any(["NewLeaseDuration", "LeaseTime", "-"]);
                    asked.send(format!("{name} {port} {to} {lease}").trim_end().to_string()).unwrap();
                    answer(&name, &text)
                };
                let reply = format!("HTTP/1.1 {status} x\r\nContent-Length: {}\r\n\r\n{body}", body.len());
                stream.write_all(reply.as_bytes()).unwrap();
            }
        });
        (search, list)
    }

    /// A network with that router, on a machine without IPv6.
    fn only(search: SocketAddr) -> Network {
        Network { search, search_6: vec![], here_6: None }
    }

    fn settled(opened: &Opened) -> State {
        let until = Instant::now() + Duration::from_secs(10);
        while opened.state() == State::Asking && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        opened.state()
    }

    fn address(ip: &str) -> (u32, String) {
        (200, format!("<NewExternalIPAddress>{ip}</NewExternalIPAddress>"))
    }

    fn error(number: u32, words: &str) -> (u32, String) {
        (500, format!("<errorCode>{number}</errorCode><errorDescription>{words}</errorDescription>"))
    }

    /// The router opens both ports for as long as the game is hosted, and
    /// closes them after it.
    #[test]
    fn a_router_opens_the_ports_and_closes_them_again() {
        let (at, asked) = router(|name, _| if name == "GetExternalIPAddress" { address("8.8.4.4") } else { (200, String::new()) });
        let opened = open_at(only(at), 7777, 2).unwrap();
        assert_eq!(settled(&opened), State::Open("8.8.4.4:7777".parse().unwrap()));
        drop(opened);
        let all: Vec<_> = (0..5).map(|_| asked.recv_timeout(Duration::from_secs(5)).unwrap()).collect();
        assert_eq!(all, [
            "GetExternalIPAddress",
            "AddPortMapping 7777 7777 7200",
            "AddPortMapping 7778 7778 7200",
            "DeletePortMapping 7777",
            "DeletePortMapping 7778",
        ]);
    }

    /// A port that goes to someone else's machine makes way for another, and a
    /// router without leases opens it until it is told otherwise.
    #[test]
    fn a_taken_port_and_a_router_without_leases_are_no_obstacle() {
        let (at, _asked) = router(|name, text| match name {
            "GetExternalIPAddress" => address("8.8.4.4"),
            "AddPortMapping" if tag(text, "NewExternalPort") == Some("7778") => error(718, "ConflictInMappingEntry"),
            "AddPortMapping" if tag(text, "NewLeaseDuration") != Some("0") => error(725, "OnlyPermanentLeasesSupported"),
            _ => (200, String::new()),
        });
        let opened = open_at(only(at), 7777, 2).unwrap();
        assert_eq!(settled(&opened), State::Open("8.8.4.4:27777".parse().unwrap()));
    }

    #[test]
    fn it_says_why_not() {
        let refused = |answer: fn(&str, &str) -> (u32, String)| match settled(&open_at(only(router(answer).0), 7777, 1).unwrap()) {
            State::Refused(why, None) => why,
            other => panic!("{other:?}"),
        };
        assert_eq!(refused(|_, _| address("100.72.1.1")), Refusal::Shared(Ipv4Addr::new(100, 72, 1, 1)));
        let no = |name: &str, _: &str| if name == "GetExternalIPAddress" { address("8.8.4.4") } else { error(606, "Action not authorized") };
        assert_eq!(refused(no), Refusal::Router("Action not authorized".into()));
        // Nobody there.
        let quiet = UdpSocket::bind("127.0.0.1:0").unwrap();
        let opened = open_at(only(quiet.local_addr().unwrap()), 7777, 1).unwrap();
        assert_eq!(settled(&opened), State::Refused(Refusal::NoRouter, None));
    }

    /// Behind a provider's router the port is no use, and by IPv6 this machine
    /// can be reached if its own router lets strangers in to it.
    #[test]
    fn ipv6_is_a_way_in_where_the_port_is_none() {
        let here: Ipv6Addr = "2a00:1450:4001::1".parse().unwrap();
        let network = |search| Network { search, search_6: vec![], here_6: Some(here) };
        let shared = |name: &str, _: &str| match name {
            "GetExternalIPAddress" => address("100.72.1.1"),
            "GetFirewallStatus" => {
                (200, "<FirewallEnabled>1</FirewallEnabled><InboundPinholeAllowed>1</InboundPinholeAllowed>".into())
            }
            "AddPinhole" => (200, "<UniqueID>42</UniqueID>".into()),
            _ => (200, String::new()),
        };
        let (at, asked) = router(shared);
        let opened = open_at(network(at), 7777, 2).unwrap();
        assert_eq!(settled(&opened), State::Open("[2a00:1450:4001::1]:7777".parse().unwrap()));
        drop(opened);
        let all: Vec<_> = (0..6).map(|_| asked.recv_timeout(Duration::from_secs(5)).unwrap()).collect();
        assert_eq!(all, [
            "GetExternalIPAddress",
            "GetFirewallStatus",
            "AddPinhole 2a00:1450:4001::1 7777 7200",
            "AddPinhole 2a00:1450:4001::1 7778 7200",
            "DeletePinhole 42",
            "DeletePinhole 42",
        ]);

        // A router that keeps nobody out needs no asking. One that lets nobody
        // in leaves only the address, for a friend to try.
        let state = |answer| settled(&open_at(network(router(answer).0), 7777, 2).unwrap());
        let free = |name: &str, text: &str| match name {
            "GetFirewallStatus" => (200, "<FirewallEnabled>0</FirewallEnabled>".into()),
            "AddPinhole" => panic!("{text}"),
            _ => address("10.0.0.2"),
        };
        assert_eq!(state(free), State::Open("[2a00:1450:4001::1]:7777".parse().unwrap()));
        let no: fn(&str, &str) -> (u32, String) = |name, _| match name {
            "GetExternalIPAddress" => address("10.0.0.2"),
            _ => error(606, "Action not authorized"),
        };
        let maybe = Some("[2a00:1450:4001::1]:7777".parse().unwrap());
        assert_eq!(settled(&open_at(network(router(no).0), 7777, 2).unwrap()), State::Refused(Refusal::Shared(Ipv4Addr::new(10, 0, 0, 2)), maybe));
    }

    #[test]
    fn addresses_and_answers_are_read_as_routers_write_them() {
        let url = Url::read("http://192.168.1.1/a b");
        assert_eq!(url, None);
        assert_eq!(Url::read("http://192.168.1.1").unwrap().addr, "192.168.1.1:80".parse().unwrap());
        assert_eq!(Url::read("http://router.example/x"), None, "a name is somebody else's word");
        assert_eq!(unchunk("4\r\n<a>b\r\n5;x\r\n</a>c\r\n0\r\n\r\n"), "<a>b</a>c");
        for (ip, public) in [("8.8.8.8", true), ("192.168.0.1", false), ("100.64.0.1", false), ("100.128.0.1", true), ("10.0.0.1", false), ("192.0.0.2", false)] {
            assert_eq!(is_public(ip.parse().unwrap()), public, "{ip}");
        }
        for (ip, public) in [("2a00:1450::1", true), ("fe80::1", false), ("fd00::1", false), ("::1", false), ("2002:808:808::1", false), ("2001:0:1::1", false), ("::ffff:8.8.8.8", false)] {
            assert_eq!(is_public_6(ip.parse().unwrap()), public, "{ip}");
        }
        assert_eq!(Url::read("http://[2a00::1]:5000/x").unwrap().addr, "[2a00::1]:5000".parse().unwrap());
        assert_eq!(Url::read("http://[2a00::1]/x").unwrap().addr, "[2a00::1]:80".parse().unwrap());
    }
}
