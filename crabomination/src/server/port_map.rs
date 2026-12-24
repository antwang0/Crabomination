//! Asking the router to let players in from the internet, by UPnP: what a home
//! router with "UPnP" switched on does for any game that asks. It passes a port
//! of its own on to this machine for as long as [`Opened`] is there.
//!
//! Three steps: a multicast question finds the router, the description it
//! names says where its commands go, and two of those give its public address
//! and open the port. Many routers have it switched off, and an address the
//! provider shares among customers can't be reached whatever the router does;
//! [`open`] says which it was.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream, UdpSocket};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// Where devices listen for the question.
const SEARCH: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(239, 255, 255, 250), 1900);
/// What a router is asked for by, and a stricter one's newer name.
const ROUTERS: [&str; 2] =
    ["urn:schemas-upnp-org:device:InternetGatewayDevice:1", "urn:schemas-upnp-org:device:InternetGatewayDevice:2"];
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
    Open(SocketAddrV4),
    Refused(Refusal),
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
/// on a thread that keeps them open afterwards.
pub fn open(port: u16, count: u16) -> io::Result<Opened> {
    open_at(SEARCH.into(), port, count)
}

fn open_at(search: SocketAddr, port: u16, count: u16) -> io::Result<Opened> {
    let state = Arc::new(Mutex::new(State::Asking));
    let (stay, left) = mpsc::channel::<()>();
    let shown = Arc::clone(&state);
    std::thread::Builder::new().name("crab-router".into()).spawn(move || {
        let say = |now| {
            if let Ok(mut state) = shown.lock() {
                *state = now;
            }
        };
        let (router, first) = match find(search).and_then(|router| Ok((router.open(port, count)?, router))) {
            Ok((public, router)) => {
                say(State::Open(public));
                (router, public.port())
            }
            Err(why) => return say(State::Refused(why)),
        };
        while left.recv_timeout(LEASE / 2) == Err(mpsc::RecvTimeoutError::Timeout) {
            // One that forgets, after losing its power for example, is told
            // again; one that refuses now may take it the next time.
            if let Err(why) = router.map_all(first, port, count) {
                eprintln!("router: the port isn't open any more: {why}");
            }
        }
        router.close(first, count);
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

/// The first router that answers and has a connection to open a port on.
fn find(search: SocketAddr) -> Result<Router, Refusal> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    for kind in ROUTERS {
        let ask = format!(
            "M-SEARCH * HTTP/1.1\r\nHOST: {}\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {kind}\r\n\r\n",
            SEARCH
        );
        // Without a network there is nobody to ask.
        socket.send_to(ask.as_bytes(), search).map_err(|_| Refusal::NoRouter)?;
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
        let Some(url) = header(&text, "location").and_then(Url::read) else { continue };
        // Its own word for where it is, and nobody else's.
        if url.addr.ip() != from.ip() || asked.contains(&url) {
            continue;
        }
        match describe(&url) {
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
        let addr = host.parse().or_else(|_| host.parse::<IpAddr>().map(|ip| SocketAddr::new(ip, 80))).ok()?;
        // It goes into a request as it is.
        (!path.contains(|c: char| c.is_whitespace() || c.is_control())).then_some(Url { addr, path })
    }
}

/// Read the description at `url` for the way to its internet connection.
fn describe(url: &Url) -> Result<Router, Refusal> {
    let (_, page) = request(url, "GET", "", "")?;
    for service in page.split("<service>").skip(1) {
        let service = service.split("</service>").next().unwrap_or_default();
        let (Some(kind), Some(control)) = (tag(service, "serviceType"), tag(service, "controlURL")) else { continue };
        // It goes into a header and into XML as it is.
        let named = kind.chars().all(|c| c.is_ascii_alphanumeric() || ":-_.".contains(c));
        if !named || !["WANIPConnection", "WANPPPConnection"].iter().any(|one| kind.contains(one)) {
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
    let text = format!(
        "{method} {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nContent-Length: {}\r\n{headers}\r\n{body}",
        url.path,
        url.addr,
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
                    (200, service("Layer3Forwarding", "/no") + &service("WANIPConnection", "/control"))
                } else {
                    assert!(text.starts_with("POST /control "), "{text}");
                    let name = header(&text, "soapaction").unwrap().split('#').nth(1).unwrap().trim_matches('"').to_string();
                    let port = tag(&text, "NewExternalPort").unwrap_or_default().to_string();
                    let to = tag(&text, "NewInternalPort").unwrap_or_default();
                    let lease = tag(&text, "NewLeaseDuration").unwrap_or_default();
                    asked.send(format!("{name} {port} {to} {lease}").trim_end().to_string()).unwrap();
                    answer(&name, &text)
                };
                let reply = format!("HTTP/1.1 {status} x\r\nContent-Length: {}\r\n\r\n{body}", body.len());
                stream.write_all(reply.as_bytes()).unwrap();
            }
        });
        (search, list)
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
        let opened = open_at(at, 7777, 2).unwrap();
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
        let opened = open_at(at, 7777, 2).unwrap();
        assert_eq!(settled(&opened), State::Open("8.8.4.4:27777".parse().unwrap()));
    }

    #[test]
    fn it_says_why_not() {
        let refused = |answer: fn(&str, &str) -> (u32, String)| match settled(&open_at(router(answer).0, 7777, 1).unwrap()) {
            State::Refused(why) => why,
            other => panic!("{other:?}"),
        };
        assert_eq!(refused(|_, _| address("100.72.1.1")), Refusal::Shared(Ipv4Addr::new(100, 72, 1, 1)));
        let no = |name: &str, _: &str| if name == "GetExternalIPAddress" { address("8.8.4.4") } else { error(606, "Action not authorized") };
        assert_eq!(refused(no), Refusal::Router("Action not authorized".into()));
        // Nobody there.
        let quiet = UdpSocket::bind("127.0.0.1:0").unwrap();
        let opened = open_at(quiet.local_addr().unwrap(), 7777, 1).unwrap();
        assert_eq!(settled(&opened), State::Refused(Refusal::NoRouter));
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
    }
}
