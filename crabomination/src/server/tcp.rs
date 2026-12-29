//! TCP transport for the match server.
//!
//! Each TCP connection is wrapped into a [`SeatChannel`] (server side) or a
//! [`ClientChannel`] (client side) by spawning a reader thread (socket → mpsc)
//! and a writer thread (mpsc → socket). The match actor then talks to the
//! socket-backed channels exactly as it does to in-process ones.
//!
//! Wire format: 4-byte big-endian length prefix followed by a payload: a
//! JSON [`ClientMsg`] / [`ServerMsg`], compressed in the server's direction
//! once the two have shaken hands (`super::wire`, which also has the
//! heartbeat).

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use socket2::{SockRef, TcpKeepalive};

use crate::net::{ClientMsg, ServerMsg};

use super::wire::{self, ClientStream, Compressor, Link, Received, MAX_CLIENT_PAYLOAD, MAX_PAYLOAD, PING_EVERY, SILENCE_LIMIT};
use super::{ClientChannel, SeatChannel};

/// How many outbound messages may queue for one connection before the
/// coalescer sheds the oldest *streaming* message (`View` / `Events`).
/// Control messages (seat assignment, match start/over, action errors) are
/// never shed and consecutive `View`s collapse first, so it only bites when
/// a wedged socket piles up distinct `Events`. Bounds per-seat memory to
/// O(cap) however long a write blocks.
const MAX_PENDING_OUT: usize = 256;

/// How many messages with nothing to shed among them may queue before the
/// peer is given up on: it keeps asking and never reads an answer.
const MAX_UNREAD: usize = 16 * MAX_PENDING_OUT;

/// How many of a client's messages may wait to be handled. Past it the socket
/// isn't read, which slows the sender down instead of filling our memory.
pub(super) const MAX_PENDING_IN: usize = 256;

/// How long a peer has to close its end after we ended ours.
const LINGER: Duration = Duration::from_secs(2);

/// TCP keepalive parameters: the OS reports a peer that stops responding
/// (killed, crashed, NAT eviction, cable pulled) dead after roughly
/// `idle + interval * retries` ≈ 60 s + 60 s = ~2 min, rather than a match
/// thread blocking forever on a dead socket. The backstop for a peer that
/// doesn't answer pings; one that does is dropped after
/// [`SILENCE_LIMIT`].
const KEEPALIVE_IDLE: Duration = Duration::from_secs(60);
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(15);
const KEEPALIVE_RETRIES: u32 = 4;

/// Read the keepalive idle time from `CRAB_KEEPALIVE_IDLE_SECS`, falling back
/// to [`KEEPALIVE_IDLE`] when unset, zero, or unparseable. Lets operators tune
/// dead-peer detection (a LAN match wants a tighter idle than the ~2-minute
/// WAN default) without a recompile. Mirrors the server's
/// `pairing_timeout_from_env` pattern.
fn keepalive_idle_from_env() -> Duration {
    match std::env::var("CRAB_KEEPALIVE_IDLE_SECS").ok().and_then(|s| s.parse::<u64>().ok()) {
        Some(secs) if secs > 0 => Duration::from_secs(secs),
        _ => KEEPALIVE_IDLE,
    }
}

/// Enable OS-level TCP keepalive with aggressive defaults so dead peers are
/// detected within ~2 minutes instead of indefinitely. Best-effort: individual
/// `with_*` fields are silently unsupported on some platforms, so we apply
/// them through `socket2` which handles that portably. The idle time is
/// env-tunable via `CRAB_KEEPALIVE_IDLE_SECS`.
pub(super) fn enable_keepalive(stream: &TcpStream) -> io::Result<()> {
    let ka = TcpKeepalive::new()
        .with_time(keepalive_idle_from_env())
        .with_interval(KEEPALIVE_INTERVAL)
        .with_retries(KEEPALIVE_RETRIES);
    SockRef::from(stream).set_tcp_keepalive(&ka)
}

/// Read one length-prefixed payload of at most `max` bytes.
fn read_payload(stream: &mut TcpStream, max: usize) -> io::Result<Vec<u8>> {
    let mut len_buf = [0u8; 4];
    stream.read_exact(&mut len_buf)?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too large"));
    }
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload)?;
    Ok(payload)
}

/// Write one length-prefixed payload.
fn write_payload(stream: &mut TcpStream, payload: &[u8]) -> io::Result<()> {
    let len = u32::try_from(payload.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "frame too large"))?;
    stream.write_all(&len.to_be_bytes())?;
    stream.write_all(payload)?;
    stream.flush()
}

/// Read one length-prefixed JSON frame and decode it as `T`.
pub fn read_frame<T: for<'de> Deserialize<'de>>(stream: &mut TcpStream) -> io::Result<T> {
    let payload = read_payload(stream, MAX_PAYLOAD)?;
    serde_json::from_slice(&payload).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Encode `value` and write it as one length-prefixed JSON frame.
pub fn write_frame<T: Serialize>(stream: &mut TcpStream, value: &T) -> io::Result<()> {
    let payload = serde_json::to_vec(value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    write_payload(stream, &payload)
}

/// Outbound-message policy for the coalescing writer outbox. Lets the
/// generic [`Outbox`] treat server→client `View`s specially (only the latest
/// snapshot matters) without the queue knowing the concrete message type.
pub(super) trait Outboxable {
    /// True if `self`, arriving immediately behind an already-queued `prev`
    /// of the same kind, may *replace* it — i.e. `prev` is now stale and
    /// need never reach the wire. Used to collapse a run of consecutive
    /// `View`s to the newest one.
    fn supersedes(&self, prev: &Self) -> bool;
    /// True if this message may be dropped to stay under [`MAX_PENDING_OUT`]
    /// — stream data (`View`/`Events`) whose loss the next `View` repairs,
    /// as opposed to control messages that must be delivered.
    fn is_sheddable(&self) -> bool;
    /// The oldest protocol whose builds can read this message; a peer that
    /// announced an older one doesn't get it.
    fn since(&self) -> u32;
    /// What a peer at `protocol` gets in place of this message, if part of it
    /// is newer than that.
    fn cut_for(&self, _protocol: u32) -> Option<Self>
    where
        Self: Sized,
    {
        None
    }
    /// Everything after this message goes to the peer it answers, whose
    /// protocol is now known: compressed (`Some(true)`) or plain.
    fn opens_stream(&self) -> Option<bool>;
    /// The heartbeat message this side sends when it is `PING_EVERY` since
    /// the last; `None` for the side that only answers.
    fn ping(link: &Link) -> Option<Self>
    where
        Self: Sized;
}

impl Outboxable for ServerMsg {
    fn supersedes(&self, prev: &Self) -> bool {
        // A View fully describes authoritative state, so a newer View makes
        // an older still-unsent one redundant.
        matches!((self, prev), (ServerMsg::View(_), ServerMsg::View(_)))
    }
    fn is_sheddable(&self) -> bool {
        // Stream data the next update repairs: a standalone View/Events, or a
        // combined per-action Update. A combined Update is not coalesced
        // (it carries animation events), but it is sheddable under the cap
        // since a later Update/View re-establishes authoritative state.
        matches!(
            self,
            ServerMsg::View(_) | ServerMsg::Events(_) | ServerMsg::Update { .. }
        )
    }
    fn since(&self) -> u32 {
        ServerMsg::since(self)
    }
    fn cut_for(&self, protocol: u32) -> Option<Self> {
        ServerMsg::cut_for(self, protocol)
    }
    fn opens_stream(&self) -> Option<bool> {
        match self {
            ServerMsg::Welcome { compression, .. } => Some(*compression),
            _ => None,
        }
    }
    fn ping(link: &Link) -> Option<Self> {
        Some(ServerMsg::Ping { id: link.ping() })
    }
}

impl Outboxable for ClientMsg {
    // Client→server traffic is low-volume user input: never coalesce or drop
    // it. The outbox still bounds it, but nothing is sheddable so it simply
    // grows if a (misbehaving) peer floods — acceptable, since the real
    // flood risk is the server's per-action View stream in the other
    // direction.
    fn supersedes(&self, _prev: &Self) -> bool {
        false
    }
    fn is_sheddable(&self) -> bool {
        false
    }
    // A client only plays with a server that welcomed it, and a request that
    // server doesn't know is answered (`ServerMsg::NotUnderstood`).
    fn since(&self) -> u32 {
        0
    }
    fn opens_stream(&self) -> Option<bool> {
        None
    }
    fn ping(_link: &Link) -> Option<Self> {
        None
    }
}

/// Turns queued messages into the payloads one peer gets: leaves out what its
/// build can't read, and compresses once the stream is open. `None` for a
/// message left out.
pub(super) struct OutStream {
    link: Arc<Link>,
    protocol: u32,
    compressor: Option<Compressor>,
}

impl OutStream {
    pub(super) fn new(link: Arc<Link>) -> Self {
        Self { link, protocol: 0, compressor: None }
    }

    pub(super) fn payload<T: Outboxable + Serialize>(&mut self, msg: &T) -> io::Result<Option<Vec<u8>>> {
        let opens = msg.opens_stream();
        if opens.is_none() && msg.since() > self.protocol {
            return Ok(None);
        }
        let cut = msg.cut_for(self.protocol);
        let json = serde_json::to_vec(cut.as_ref().unwrap_or(msg)).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let payload = match self.compressor.as_mut() {
            Some(c) => c.compress(&json)?,
            None => json,
        };
        if let Some(compressed) = opens {
            self.protocol = self.link.protocol();
            self.compressor = compressed.then(Compressor::new);
        }
        Ok(Some(payload))
    }
}

/// What a side's timer says to do now ([`Heartbeat::beat`]).
pub(super) enum Beat<T> {
    /// Nothing until this long from now.
    Wait(Duration),
    Send(T),
    /// The peer has been silent too long: close.
    Dead,
}

/// One side's heartbeat: pings on time (the server), and gives up on a peer
/// that has gone silent. Quiet until the peer's protocol is known to have
/// pings.
pub(super) struct Heartbeat {
    link: Arc<Link>,
    next: Instant,
    every: Duration,
    limit: Duration,
}

impl Heartbeat {
    pub(super) fn new(link: Arc<Link>) -> Self {
        Self::with_times(link, PING_EVERY, SILENCE_LIMIT)
    }

    pub(super) fn with_times(link: Arc<Link>, every: Duration, limit: Duration) -> Self {
        Self { link, next: Instant::now(), every, limit }
    }

    pub(super) fn beat<T: Outboxable>(&mut self) -> Beat<T> {
        let now = Instant::now();
        if self.link.protocol() > 0 && self.link.silent_for() > self.limit {
            return Beat::Dead;
        }
        if now < self.next {
            return Beat::Wait(self.next - now);
        }
        self.next = now + self.every;
        match T::ping(&self.link).filter(|_| self.link.protocol() > 0) {
            Some(ping) => Beat::Send(ping),
            None => Beat::Wait(self.every),
        }
    }
}

/// A bounded, coalescing single-consumer mailbox sitting between the match
/// actor (which enqueues via an `mpsc::Sender` it never blocks on) and the
/// socket writer thread (which may block arbitrarily long on a slow peer).
///
/// A dedicated coalescer thread drains the actor's `mpsc` into this outbox
/// the instant messages arrive, so the actor-facing channel stays near-empty
/// even while a write is stuck; the outbox itself caps memory by collapsing
/// consecutive `View`s and shedding the oldest streaming message once over
/// [`MAX_PENDING_OUT`].
pub(super) struct Outbox<T> {
    inner: Mutex<OutboxInner<T>>,
    cv: Condvar,
}

/// The outbox was closed and is empty ([`Outbox::pop`]).
#[derive(Debug, PartialEq, Eq)]
struct Closed;

struct OutboxInner<T> {
    queue: VecDeque<T>,
    /// Set once the producer (coalescer) or consumer (writer) goes away, so
    /// the other side unblocks and winds down.
    closed: bool,
}

impl<T: Outboxable> Outbox<T> {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(OutboxInner {
                queue: VecDeque::new(),
                closed: false,
            }),
            cv: Condvar::new(),
        })
    }

    /// Enqueue `msg`, coalescing it onto the tail if it supersedes the last
    /// queued message, then shedding the oldest sheddable message while over
    /// the cap. Returns `false` if the consumer has closed the outbox (the
    /// writer thread exited), signalling the producer to stop.
    pub(super) fn push(&self, msg: T) -> bool {
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        if g.closed {
            return false;
        }
        match g.queue.back() {
            Some(prev) if msg.supersedes(prev) => {
                *g.queue.back_mut().unwrap() = msg;
            }
            _ => g.queue.push_back(msg),
        }
        while g.queue.len() > MAX_PENDING_OUT {
            // Drop the oldest sheddable (stream) message; never a control
            // message. If none is sheddable, stop and let the queue exceed
            // the cap rather than dropping something that must be delivered.
            match g.queue.iter().position(|m| m.is_sheddable()) {
                Some(idx) => {
                    g.queue.remove(idx);
                }
                None if g.queue.len() > MAX_UNREAD => {
                    g.queue.clear();
                    g.closed = true;
                    self.cv.notify_all();
                    return false;
                }
                None => break,
            }
        }
        self.cv.notify_one();
        true
    }

    /// Block until a message is available or `wait` is up (`Ok(None)`);
    /// `Err` once the outbox is closed *and* drained.
    fn pop(&self, wait: Duration) -> Result<Option<T>, Closed> {
        let deadline = Instant::now() + wait;
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            if let Some(m) = g.queue.pop_front() {
                return Ok(Some(m));
            }
            if g.closed {
                return Err(Closed);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            g = self.cv.wait_timeout(g, left).unwrap_or_else(|p| p.into_inner()).0;
        }
    }

    /// Non-blocking `pop`: `Some(msg)` if one is queued, `None` otherwise
    /// (whether empty or closed). Used by the WebSocket transport, whose
    /// single socket thread multiplexes reads and writes and must never
    /// park on the outbox.
    pub(super) fn try_pop(&self) -> Option<T> {
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        g.queue.pop_front()
    }

    /// True once `close()` was called and the queue is fully drained — the
    /// WebSocket thread's signal to wind down.
    pub(super) fn is_finished(&self) -> bool {
        let g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        g.closed && g.queue.is_empty()
    }

    /// True once `close()` was called; messages may still be queued.
    pub(super) fn is_closed(&self) -> bool {
        self.inner.lock().unwrap_or_else(|p| p.into_inner()).closed
    }

    pub(super) fn close(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        g.closed = true;
        self.cv.notify_all();
    }
}

/// Spawn the coalescer + writer thread pair that drains `out_rx` (the
/// actor-facing channel) through a bounded [`Outbox`] and onto `write_stream`
/// as length-prefixed frames. Used by both [`tcp_seat`] and [`tcp_client`],
/// whose reader threads put their own answers (`Welcome`, `Pong`) in the
/// returned outbox.
///
/// Two threads, not one, so that a write stuck on a slow/wedged peer can't
/// let `out_rx` grow without bound: the coalescer keeps draining + coalescing
/// into the capped outbox while the writer is parked in a write. The writer
/// also keeps the heartbeat, on `beat`'s clock.
///
/// `linger`: how long after the last message the peer may go on sending
/// before the whole connection is closed; `None` for as long as it likes.
fn spawn_coalescing_writer<T>(
    write_stream: TcpStream,
    out_rx: mpsc::Receiver<T>,
    link: Arc<Link>,
    mut beat: Heartbeat,
    linger: Option<Duration>,
) -> Arc<Outbox<T>>
where
    T: Outboxable + Serialize + Send + 'static,
{
    let outbox = Outbox::<T>::new();

    // Coalescer: actor mpsc → bounded outbox. Stops when the actor drops its
    // sender (recv errors) or the writer has closed the outbox.
    let producer = Arc::clone(&outbox);
    thread::spawn(move || {
        while let Ok(msg) = out_rx.recv() {
            if !producer.push(msg) {
                break;
            }
        }
        producer.close();
    });

    // Writer: bounded outbox → socket. Stops on any socket error (a peer that
    // took nothing for `SILENCE_LIMIT` included), on a silent peer, or once
    // the outbox is closed and drained.
    let consumer = Arc::clone(&outbox);
    thread::spawn(move || {
        let mut s = write_stream;
        let _ = s.set_write_timeout(Some(SILENCE_LIMIT));
        let mut out = OutStream::new(link);
        // Whether everything queued went out: then the peer gets a clean end
        // of stream after it, and otherwise the connection is cut.
        let drained = loop {
            let msg = match beat.beat::<T>() {
                Beat::Dead => break false,
                Beat::Send(ping) => ping,
                Beat::Wait(wait) => match consumer.pop(wait) {
                    Ok(Some(msg)) => msg,
                    Ok(None) => continue,
                    Err(Closed) => break true,
                },
            };
            match out.payload(&msg) {
                Ok(None) => {}
                Ok(Some(payload)) => {
                    if write_payload(&mut s, &payload).is_err() {
                        break false;
                    }
                }
                // A message that can't be encoded: the peer can't follow the
                // game without it.
                Err(e) => {
                    eprintln!("net: can't encode a message: {e}");
                    break false;
                }
            }
        };
        consumer.close();
        // The reader thread holds the socket too, so dropping this end closes
        // nothing: say so to the peer, or it waits on a connection nobody
        // serves.
        let _ = s.shutdown(if drained { Shutdown::Write } else { Shutdown::Both });
        // A peer that doesn't close its end in turn would keep the socket and
        // our reader thread for as long as it liked.
        if drained && let Some(linger) = linger {
            thread::sleep(linger);
            let _ = s.shutdown(Shutdown::Both);
        }
    });
    outbox
}

/// Wrap a [`TcpStream`] into a server-side [`SeatChannel`]: one reader
/// thread (socket → mpsc<ClientMsg>) plus a coalescing writer pair
/// (mpsc<ServerMsg> → bounded outbox → socket). The threads exit when either
/// side disconnects.
///
/// `#[inline]` is a codegen decision, not a speed one: the reader's
/// `serde_json::from_slice::<ClientMsg>` instantiates the whole
/// `Deserialize` tree, and an inlinable function with no in-crate caller is
/// codegen'd in no crate at all — so the wire decoder (~13 % of the engine's
/// LLVM IR) lands only in binaries that open a socket, never in `bot_ladder`
/// or `selfplay_train`. PERF "Serde derives".
#[inline]
pub fn tcp_seat(stream: TcpStream) -> io::Result<SeatChannel> {
    let link = Arc::new(Link::new());
    let beat = Heartbeat::new(Arc::clone(&link));
    tcp_seat_with(stream, link, beat)
}

#[inline]
fn tcp_seat_with(stream: TcpStream, link: Arc<Link>, beat: Heartbeat) -> io::Result<SeatChannel> {
    stream.set_nodelay(true)?;
    enable_keepalive(&stream)?;
    let read_stream = stream.try_clone()?;
    let write_stream = stream;

    let (in_tx, in_rx) = mpsc::sync_channel::<ClientMsg>(MAX_PENDING_IN);
    let (out_tx, out_rx) = mpsc::channel::<ServerMsg>();

    // Writer: out_rx → ServerMsg → bounded coalescing outbox → socket.
    let outbox = spawn_coalescing_writer(write_stream, out_rx, Arc::clone(&link), beat, Some(LINGER));

    // Reader: socket → ClientMsg → in_tx
    let reader_link = Arc::clone(&link);
    thread::spawn(move || {
        let mut s = read_stream;
        let mut unreadable = 0;
        while let Ok(payload) = read_payload(&mut s, MAX_CLIENT_PAYLOAD) {
            reader_link.heard();
            let msg = serde_json::from_slice::<ClientMsg>(&payload);
            if !receive_client_msg(msg, &reader_link, &outbox, &in_tx, &mut unreadable) {
                drain(&mut s);
                break;
            }
        }
    });

    Ok(SeatChannel { tx: out_tx, rx: in_rx, link: Some(link) })
}

/// Read and discard what the peer still sends, for at most two seconds.
/// Closing a socket with unread bytes in it resets the connection, and the
/// peer then loses the last thing we told it — why we are closing.
fn drain(stream: &mut TcpStream) {
    let until = Instant::now() + Duration::from_secs(2);
    let mut scrap = [0u8; 4096];
    while let left = until.saturating_duration_since(Instant::now())
        && !left.is_zero()
        && stream.set_read_timeout(Some(left)).is_ok()
        && matches!(stream.read(&mut scrap), Ok(n) if n > 0)
    {}
}

/// The server's reading half, for both transports: answer what belongs to the
/// connection (`Hello`, `Pong`, a message it can't read) and pass the rest on.
/// `false` when the connection is over.
pub(super) fn receive_client_msg(
    msg: serde_json::Result<ClientMsg>,
    link: &Link,
    outbox: &Outbox<ServerMsg>,
    in_tx: &mpsc::SyncSender<ClientMsg>,
    unreadable: &mut u32,
) -> bool {
    match msg {
        Ok(ClientMsg::Hello { version, compression, .. }) => {
            let (welcome, compatible) = wire::welcome(version, compression);
            link.set_protocol(version.protocol);
            outbox.push(welcome);
            if !compatible {
                eprintln!("net: a client speaks protocol {version:?}, not {:?}; told so", crate::net::Version::OURS);
                // The writer sends the `Welcome`, then ends the stream.
                outbox.close();
            }
            compatible
        }
        Ok(ClientMsg::Pong { id }) => {
            link.pong(id);
            true
        }
        Ok(msg) => in_tx.send(msg).is_ok(),
        Err(e) => {
            eprintln!("net: can't read a client's message: {e}");
            *unreadable += 1;
            outbox.push(ServerMsg::NotUnderstood);
            *unreadable < wire::MAX_UNREADABLE
        }
    }
}

/// Wrap a [`TcpStream`] into a client-side [`ClientChannel`]. Symmetric of
/// [`tcp_seat`]: reader thread converts incoming `ServerMsg` frames into the
/// inbox, writer thread serializes outbound `ClientMsg`s, after the opening
/// `Hello`. `#[inline]` for the reason `tcp_seat` gives (`ServerMsg` here).
#[inline]
pub fn tcp_client(stream: TcpStream) -> io::Result<ClientChannel> {
    let link = Arc::new(Link::new());
    let beat = Heartbeat::new(Arc::clone(&link));
    tcp_client_with(stream, link, beat)
}

#[inline]
fn tcp_client_with(stream: TcpStream, link: Arc<Link>, beat: Heartbeat) -> io::Result<ClientChannel> {
    stream.set_nodelay(true)?;
    enable_keepalive(&stream)?;
    let read_stream = stream.try_clone()?;
    let write_stream = stream;

    let (in_tx, in_rx) = mpsc::channel::<ServerMsg>();
    let (out_tx, out_rx) = mpsc::channel::<ClientMsg>();
    let _ = out_tx.send(wire::hello());

    // Writer: out_rx → ClientMsg → bounded coalescing outbox → socket.
    let outbox = spawn_coalescing_writer(write_stream, out_rx, Arc::clone(&link), beat, None);

    // Reader: socket → ServerMsg → in_tx
    thread::spawn(move || {
        let mut s = read_stream;
        let mut stream = ClientStream::default();
        while let Ok(payload) = read_payload(&mut s, MAX_PAYLOAD) {
            link.heard();
            let (msg, last) = match stream.receive(&payload) {
                Received::Ping(id) => {
                    outbox.push(ClientMsg::Pong { id });
                    continue;
                }
                Received::Msg(msg) => (msg, false),
                Received::Last(msg) => (msg, true),
                Received::Broken(e) => {
                    eprintln!("net: the server's stream is broken: {e}");
                    break;
                }
            };
            // From here the server's silence means it is gone.
            if let ServerMsg::Welcome { version, .. } = &*msg {
                link.set_protocol(version.protocol);
            }
            if in_tx.send(*msg).is_err() || last {
                break;
            }
        }
        // Whatever ended this side ends the other: the writer drains and
        // closes the socket.
        outbox.close();
    });

    Ok(ClientChannel { tx: out_tx, rx: in_rx })
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::net::{TcpListener, TcpStream};
    use std::time::{Duration, Instant};

    use crate::card::CardId;
    use crate::game::GameAction;
    use crate::net::{ClientMsg, PROTOCOL, ServerMsg, Version};

    use super::*;

    // Serializes the env-touching keepalive tests in this module.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn with_keepalive_env<R>(value: Option<&str>, f: impl FnOnce() -> R) -> R {
        let _g = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let key = "CRAB_KEEPALIVE_IDLE_SECS";
        let prev = std::env::var(key).ok();
        // SAFETY: ENV_LOCK serializes every env-touching test here.
        unsafe {
            match value {
                Some(v) => std::env::set_var(key, v),
                None => std::env::remove_var(key),
            }
        }
        let out = f();
        unsafe {
            match prev {
                Some(v) => std::env::set_var(key, v),
                None => std::env::remove_var(key),
            }
        }
        out
    }

    #[test]
    fn keepalive_idle_defaults_when_unset() {
        assert_eq!(with_keepalive_env(None, keepalive_idle_from_env), KEEPALIVE_IDLE);
    }

    #[test]
    fn keepalive_idle_parses_valid_seconds() {
        assert_eq!(
            with_keepalive_env(Some("30"), keepalive_idle_from_env),
            Duration::from_secs(30)
        );
    }

    #[test]
    fn keepalive_idle_rejects_zero_and_garbage() {
        assert_eq!(with_keepalive_env(Some("0"), keepalive_idle_from_env), KEEPALIVE_IDLE);
        assert_eq!(with_keepalive_env(Some("nope"), keepalive_idle_from_env), KEEPALIVE_IDLE);
    }

    /// Write a single frame to an in-memory `Cursor<Vec<u8>>`-style stream and
    /// read it back, verifying the wire format roundtrips.
    #[test]
    fn frame_roundtrip_in_memory() {
        // Use a paired TCP listener+stream so we exercise the real wire format
        // without needing the threaded reader/writer wrappers.
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let mut writer = TcpStream::connect(addr).expect("connect");
        let (mut reader, _) = listener.accept().expect("accept");

        let msg = ClientMsg::SubmitAction(GameAction::PlayLand(CardId(42)));
        write_frame(&mut writer, &msg).expect("write");

        let got: ClientMsg = read_frame(&mut reader).expect("read");
        assert!(matches!(
            got,
            ClientMsg::SubmitAction(GameAction::PlayLand(CardId(42)))
        ));
    }

    /// `tcp_seat` (server side) and `tcp_client` (client side) must form a
    /// bidirectional pipe: a `ClientMsg` sent from the client appears in the
    /// server's `SeatChannel` inbox, and a `ServerMsg` sent from the server
    /// appears in the client's `ClientChannel` inbox.
    #[test]
    fn tcp_seat_and_client_pair() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");

        // Client connects in a thread so we can accept on this thread.
        let client_thread = std::thread::spawn(move || {
            let stream = TcpStream::connect(addr).expect("client connect");
            tcp_client(stream).expect("wrap client")
        });

        let (server_stream, _) = listener.accept().expect("accept");
        let server_seat = tcp_seat(server_stream).expect("wrap seat");
        let client_chan = client_thread.join().expect("client thread");

        // Client → server.
        client_chan
            .tx
            .send(ClientMsg::JoinMatch { name: "alice".into() })
            .expect("send");

        let received = recv_within(&server_seat.rx, Duration::from_secs(2))
            .expect("server should receive ClientMsg");
        match received {
            ClientMsg::JoinMatch { name } => assert_eq!(name, "alice"),
            other => panic!("unexpected variant: {other:?}"),
        }

        // Server → client, after the greeting.
        let first = recv_within(&client_chan.rx, Duration::from_secs(2));
        assert!(matches!(first, Some(ServerMsg::Welcome { compression: true, .. })), "{first:?}");
        server_seat
            .tx
            .send(ServerMsg::YourSeat(1))
            .expect("send");

        let received = recv_within(&client_chan.rx, Duration::from_secs(2))
            .expect("client should receive ServerMsg");
        match received {
            ServerMsg::YourSeat(s) => assert_eq!(s, 1),
            other => panic!("unexpected variant: {other:?}"),
        }
    }

    /// `read_frame` must reject frames whose declared length exceeds
    /// `wire::MAX_PAYLOAD` rather than allocating gigabytes.
    #[test]
    fn read_frame_rejects_oversized_length() {
        // We can't easily exercise read_frame against an in-memory buffer
        // since it takes &mut TcpStream. Instead, send a 4-byte length
        // header that is larger than the limit and confirm read_frame errors.
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let mut writer = TcpStream::connect(addr).expect("connect");
        let (mut reader, _) = listener.accept().expect("accept");

        // Write a length prefix that's well over the cap.
        let oversized: u32 = (wire::MAX_PAYLOAD as u32).saturating_add(1);
        std::io::Write::write_all(&mut writer, &oversized.to_be_bytes()).expect("write");

        let result: std::io::Result<ClientMsg> = read_frame(&mut reader);
        assert!(result.is_err(), "expected error for oversized frame");

        // Suppress "in-memory cursor unused" warning so this builds even if
        // we add a Cursor-based helper later.
        let _ = Cursor::new(Vec::<u8>::new());
    }

    /// Block on the receiver until a message arrives or the timeout elapses.
    fn recv_within<T>(rx: &std::sync::mpsc::Receiver<T>, timeout: Duration) -> Option<T> {
        let deadline = Instant::now() + timeout;
        loop {
            match rx.try_recv() {
                Ok(v) => return Some(v),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    if Instant::now() >= deadline {
                        return None;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return None,
            }
        }
    }

    /// `read_frame` uses `read_exact`, so a peer that writes the length
    /// header and payload across multiple TCP segments (with delays in
    /// between) must still produce one complete decoded frame. Simulates a
    /// slow link by chunking each write and inserting small sleeps.
    #[test]
    fn read_frame_handles_fragmented_writes() {
        use std::io::Write;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");

        let writer_thread = thread::spawn(move || {
            let mut writer = TcpStream::connect(addr).expect("connect");
            let msg = ClientMsg::SubmitAction(GameAction::PlayLand(CardId(7)));
            let payload = serde_json::to_vec(&msg).unwrap();
            let len_bytes = (payload.len() as u32).to_be_bytes();
            // Header in two halves with a sleep between.
            writer.write_all(&len_bytes[..2]).unwrap();
            thread::sleep(Duration::from_millis(20));
            writer.write_all(&len_bytes[2..]).unwrap();
            thread::sleep(Duration::from_millis(20));
            // Payload in two halves.
            let mid = payload.len() / 2;
            writer.write_all(&payload[..mid]).unwrap();
            thread::sleep(Duration::from_millis(20));
            writer.write_all(&payload[mid..]).unwrap();
            writer.flush().unwrap();
        });

        let (mut reader, _) = listener.accept().expect("accept");
        let got: ClientMsg = read_frame(&mut reader).expect("read");
        assert!(matches!(
            got,
            ClientMsg::SubmitAction(GameAction::PlayLand(CardId(7)))
        ));
        writer_thread.join().unwrap();
    }

    /// When the peer closes the connection, the server's reader sees EOF,
    /// drops its `in_tx`, and `seat.rx` becomes `Disconnected`: peer loss is
    /// detectable by polling the receiver alone. Dropping the `ClientChannel`
    /// wrapper is not enough to close the socket (its reader thread still
    /// holds a clone of the stream), so the test forces `shutdown(Both)`.
    #[test]
    fn tcp_seat_rx_disconnects_on_peer_shutdown() {
        use std::net::Shutdown;
        use std::sync::mpsc::TryRecvError;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");

        let peer_thread = thread::spawn(move || {
            let stream = TcpStream::connect(addr).expect("connect");
            stream.shutdown(Shutdown::Both).expect("shutdown");
            // Hold the stream briefly so the server has time to detect EOF
            // before the OS could fold any subsequent connect attempts onto
            // the same port.
            thread::sleep(Duration::from_millis(100));
        });

        let (server_stream, _) = listener.accept().expect("accept");
        let server_seat = tcp_seat(server_stream).expect("wrap seat");

        let deadline = Instant::now() + Duration::from_secs(2);
        let disconnected = loop {
            match server_seat.rx.try_recv() {
                Ok(_) => panic!("server seat rx received unexpected message"),
                Err(TryRecvError::Disconnected) => break true,
                Err(TryRecvError::Empty) => {
                    if Instant::now() >= deadline {
                        break false;
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            }
        };
        assert!(
            disconnected,
            "server seat rx should disconnect after peer shutdown"
        );
        peer_thread.join().unwrap();
    }

    /// `tcp_seat` must enable OS-level TCP keepalive on the socket. Without
    /// it, a peer that disappears silently (process killed, NAT eviction)
    /// would leave the reader thread blocked in `read_exact` forever — the
    /// match thread would never observe the disconnect.
    #[test]
    fn tcp_seat_enables_keepalive() {
        use socket2::SockRef;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");

        let client_thread = std::thread::spawn(move || {
            TcpStream::connect(addr).expect("connect")
        });
        let (server_stream, _) = listener.accept().expect("accept");
        let _client = client_thread.join().expect("client");

        // Clone first so the wrapper can take ownership of the original.
        let probe = server_stream.try_clone().expect("clone");
        let _seat = tcp_seat(server_stream).expect("wrap seat");

        let sock = SockRef::from(&probe);
        assert!(
            sock.keepalive().expect("read keepalive"),
            "SO_KEEPALIVE should be enabled after tcp_seat"
        );
    }

    /// The reader thread inside `tcp_client` must keep up with a tight burst
    /// of `ServerMsg`s — N independent messages submitted back-to-back from
    /// the server thread arrive in order on the client receiver, none lost.
    /// Exercises the (server-writer thread → socket → client-reader thread →
    /// client mpsc → consumer) pipeline under sustained load.
    #[test]
    fn tcp_client_receives_burst_in_order() {
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");

        let client_thread = thread::spawn(move || {
            let stream = TcpStream::connect(addr).expect("connect");
            tcp_client(stream).expect("wrap client")
        });

        let (server_stream, _) = listener.accept().expect("accept");
        let server_seat = tcp_seat(server_stream).expect("wrap seat");
        let client_chan = client_thread.join().expect("client thread");

        const N: u32 = 50;
        let send_thread = thread::spawn(move || {
            for i in 0..N {
                server_seat.tx.send(ServerMsg::YourSeat(i as usize)).unwrap();
            }
            server_seat
        });

        let mut received = Vec::with_capacity(N as usize);
        let deadline = Instant::now() + Duration::from_secs(5);
        while (received.len() as u32) < N {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            match client_chan.rx.recv_timeout(deadline - now) {
                Ok(ServerMsg::YourSeat(s)) => received.push(s),
                Ok(ServerMsg::Welcome { .. }) => {}
                Ok(other) => panic!("unexpected message: {other:?}"),
                Err(_) => break,
            }
        }
        let _server_seat = send_thread.join().unwrap();

        assert_eq!(received.len(), N as usize, "lost messages: {received:?}");
        for (i, seat) in received.iter().enumerate() {
            assert_eq!(*seat, i, "out-of-order delivery at idx {i}: {received:?}");
        }
    }

    // ── Handshake, compression and heartbeat ────────────────────────────

    fn stream_pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let near = TcpStream::connect(listener.local_addr().expect("addr")).expect("connect");
        (listener.accept().expect("accept").0, near)
    }

    /// A seat whose heartbeat runs fast enough to test.
    fn fast_seat(stream: TcpStream) -> SeatChannel {
        let link = Arc::new(Link::new());
        let beat = Heartbeat::with_times(Arc::clone(&link), Duration::from_millis(20), Duration::from_millis(300));
        tcp_seat_with(stream, link, beat).expect("wrap seat")
    }

    fn disconnected<T>(rx: &std::sync::mpsc::Receiver<T>, within: Duration) -> bool {
        let deadline = Instant::now() + within;
        loop {
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(_) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return true,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => return false,
            }
        }
    }

    /// Once welcomed, a client that asked for it gets a compressed stream; the
    /// raw bytes on the wire say so.
    #[test]
    fn the_stream_is_compressed_after_the_welcome() {
        let (far, mut near) = stream_pair();
        let seat = tcp_seat(far).expect("wrap seat");
        write_frame(&mut near, &wire::hello()).unwrap();
        let mut stream = ClientStream::default();
        let mut next = |plain: bool| loop {
            let payload = read_payload(&mut near, MAX_PAYLOAD).expect("payload");
            assert_eq!(serde_json::from_slice::<ServerMsg>(&payload).is_ok(), plain);
            match stream.receive(&payload) {
                Received::Ping(_) => {}
                Received::Msg(msg) => break (*msg, payload.len()),
                _ => panic!("unexpected end of stream"),
            }
        };
        assert!(matches!(next(true).0, ServerMsg::Welcome { compression: true, .. }));
        let text = "all work and no play makes jack a dull boy. ".repeat(20);
        for _ in 0..3 {
            seat.tx.send(ServerMsg::Notice { text: text.clone() }).unwrap();
            let (msg, size) = next(false);
            assert!(matches!(msg, ServerMsg::Notice { text: t } if t == text));
            assert!(size < 150, "{size} bytes for {}", text.len());
        }
    }

    /// A build from before the handshake says nothing about itself: it gets
    /// plain JSON, none of the messages it can't read, and is not expected to
    /// answer pings.
    /// Dropping a seat closes the connection even if the peer keeps its end
    /// open, and frees the reader thread that held it.
    #[test]
    fn a_dropped_seat_lets_go_of_a_peer_that_stays() {
        let (near, mut far) = stream_pair();
        drop(super::tcp_seat(near).expect("seat"));
        let until = Instant::now() + super::LINGER + Duration::from_secs(5);
        // Writing fails once the server's end is closed, not just half of it.
        while write_frame(&mut far, &ClientMsg::Pong { id: 1 }).is_ok() {
            assert!(Instant::now() < until, "still connected");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// A flood nobody handles stops being read once the queue is full.
    #[test]
    fn a_flood_backs_up_to_the_sender() {
        use std::io::Write;
        let (near, mut far) = stream_pair();
        let seat = super::tcp_seat(near).expect("seat");
        far.set_write_timeout(Some(Duration::from_millis(500))).unwrap();
        let msg = serde_json::to_vec(&ClientMsg::Chat { text: "x".repeat(100_000) }).unwrap();
        let mut frame = (msg.len() as u32).to_be_bytes().to_vec();
        frame.extend(msg);
        let sent = (0..2_000).take_while(|_| far.write_all(&frame).is_ok()).count();
        assert!(sent < 2_000, "all 200 MB went in");
        assert!(seat.rx.try_iter().count() >= super::MAX_PENDING_IN);
    }

    #[test]
    fn a_client_that_never_says_hello_is_served_as_before() {
        let (far, mut near) = stream_pair();
        let seat = fast_seat(far);
        write_frame(&mut near, &ClientMsg::ListLobbies).unwrap();
        assert!(matches!(recv_within(&seat.rx, Duration::from_secs(2)), Some(ClientMsg::ListLobbies)));
        std::thread::sleep(Duration::from_millis(500));
        seat.tx.send(ServerMsg::Table { settings: Default::default(), play_again: false, series: None, code: None, format: None }).unwrap();
        seat.tx.send(ServerMsg::Links { rtt_ms: vec![None] }).unwrap();
        seat.tx.send(ServerMsg::YourSeat(1)).unwrap();
        let got: ServerMsg = read_frame(&mut near).expect("still connected, still plain");
        assert!(matches!(got, ServerMsg::YourSeat(1)), "{got:?}");
    }

    /// A build that can't read the name of a format gets the list of the other
    /// games, rather than one it can't read at all.
    #[test]
    fn an_older_client_is_not_sent_what_it_cannot_read() {
        use crate::net::LobbyFormat;
        let info = |format| {
            let info = serde_json::json!({ "id": 1, "name": "", "format": format, "players": 1, "capacity": 2 });
            serde_json::from_value(info).unwrap()
        };
        let lobbies: Vec<_> = [LobbyFormat::Cube, LobbyFormat::Sealed].map(info).into();
        for (protocol, sent) in [(5, 1), (PROTOCOL, 2)] {
            let (far, mut near) = stream_pair();
            let seat = tcp_seat(far).expect("wrap seat");
            let version = Version { protocol, ..Version::OURS };
            write_frame(&mut near, &ClientMsg::Hello { version, compression: false, build: String::new() }).unwrap();
            let welcome: ServerMsg = read_frame(&mut near).unwrap();
            assert!(matches!(welcome, ServerMsg::Welcome { .. }));
            seat.tx.send(ServerMsg::LobbyList { lobbies: lobbies.clone() }).unwrap();
            let got = loop {
                match read_frame(&mut near).unwrap() {
                    ServerMsg::LobbyList { lobbies } => break lobbies,
                    ServerMsg::Ping { .. } => {}
                    other => panic!("{other:?}"),
                }
            };
            assert_eq!(got.len(), sent, "protocol {protocol}");
        }
    }

    /// A client that says hello and then vanishes without closing its socket
    /// (a pulled cable) is let go; one that answers the pings stays, with its
    /// round trip known.
    #[test]
    fn a_silent_client_is_dropped_and_a_live_one_is_not() {
        let (far, mut near) = stream_pair();
        let vanished = fast_seat(far);
        write_frame(&mut near, &wire::hello()).unwrap();
        let (far, near2) = stream_pair();
        let alive = fast_seat(far);
        let client = tcp_client(near2).expect("wrap client");
        assert!(disconnected(&vanished.rx, Duration::from_secs(3)), "never noticed");
        assert!(!disconnected(&alive.rx, Duration::from_millis(600)), "dropped a live client");
        assert!(alive.link.as_ref().unwrap().rtt_ms().is_some());
        drop(client);
    }

    /// The same from the other side: a server that stops talking.
    #[test]
    fn a_silent_server_is_given_up_on() {
        let (mut far, near) = stream_pair();
        let link = Arc::new(Link::new());
        let beat = Heartbeat::with_times(Arc::clone(&link), Duration::from_millis(20), Duration::from_millis(300));
        let client = tcp_client_with(near, link, beat).expect("wrap client");
        let _: ClientMsg = read_frame(&mut far).expect("hello");
        write_frame(&mut far, &wire::welcome(crate::net::Version::OURS, true).0).unwrap();
        assert!(disconnected(&client.rx, Duration::from_secs(3)));
    }

    /// Builds that can't play together part with the reason in hand.
    #[test]
    fn an_incompatible_client_is_told_why_and_let_go() {
        let (far, mut near) = stream_pair();
        let seat = tcp_seat(far).expect("wrap seat");
        let version = crate::net::Version { protocol: 1000, oldest: 999 };
        write_frame(&mut near, &ClientMsg::Hello { version, compression: true, build: String::new() }).unwrap();
        // More on its way when the server closes: a reset would lose the
        // answer.
        write_frame(&mut near, &ClientMsg::ListLobbies).unwrap();
        let got: ServerMsg = read_frame(&mut near).expect("the answer arrives");
        assert!(matches!(got, ServerMsg::Welcome { .. }), "{got:?}");
        assert!(read_payload(&mut near, MAX_PAYLOAD).is_err(), "then the end");
        assert!(disconnected(&seat.rx, Duration::from_secs(3)));
    }

    // ── Coalescing outbox ────────────────────────────────────────────────

    /// Synthetic message type for exercising the generic `Outbox` mechanics
    /// without building heavyweight `ServerMsg::View` payloads.
    #[derive(Debug, Clone, PartialEq)]
    enum TestMsg {
        /// Stream snapshot: supersedes a trailing snapshot, sheddable.
        Snapshot(u32),
        /// Stream delta: never supersedes, but sheddable under the cap.
        Delta(u32),
        /// Control: never superseded, never shed.
        Control(u32),
    }

    impl Outboxable for TestMsg {
        fn supersedes(&self, prev: &Self) -> bool {
            matches!((self, prev), (TestMsg::Snapshot(_), TestMsg::Snapshot(_)))
        }
        fn is_sheddable(&self) -> bool {
            matches!(self, TestMsg::Snapshot(_) | TestMsg::Delta(_))
        }
        fn since(&self) -> u32 {
            0
        }
        fn opens_stream(&self) -> Option<bool> {
            None
        }
        fn ping(_: &Link) -> Option<Self> {
            None
        }
    }

    fn drain(outbox: &Outbox<TestMsg>) -> Vec<TestMsg> {
        let mut g = outbox.inner.lock().unwrap();
        g.queue.drain(..).collect()
    }

    /// Consecutive snapshots collapse to the latest; an interposed delta
    /// breaks the run so the earlier snapshot survives ahead of it.
    #[test]
    fn outbox_coalesces_trailing_snapshots() {
        let ob = Outbox::<TestMsg>::new();
        ob.push(TestMsg::Snapshot(1));
        ob.push(TestMsg::Snapshot(2));
        ob.push(TestMsg::Snapshot(3));
        assert_eq!(drain(&ob), vec![TestMsg::Snapshot(3)], "only latest survives");

        ob.push(TestMsg::Snapshot(1));
        ob.push(TestMsg::Delta(9)); // breaks the snapshot run
        ob.push(TestMsg::Snapshot(2));
        assert_eq!(
            drain(&ob),
            vec![TestMsg::Snapshot(1), TestMsg::Delta(9), TestMsg::Snapshot(2)],
            "a delta between snapshots prevents coalescing across it",
        );
    }

    /// Over the cap, the oldest *sheddable* message is dropped while control
    /// messages and the newest snapshot are retained.
    #[test]
    fn outbox_sheds_oldest_stream_message_over_cap() {
        let ob = Outbox::<TestMsg>::new();
        // A control message at the very front must never be shed.
        ob.push(TestMsg::Control(0));
        // Fill with distinct deltas (deltas don't coalesce) past the cap.
        for i in 0..(MAX_PENDING_OUT as u32 + 10) {
            ob.push(TestMsg::Delta(i));
        }
        let drained = drain(&ob);
        assert!(drained.len() <= MAX_PENDING_OUT, "queue stays within cap");
        assert_eq!(drained.first(), Some(&TestMsg::Control(0)), "control retained at front");
        // The most recent deltas survive; the oldest were shed.
        assert_eq!(
            drained.last(),
            Some(&TestMsg::Delta(MAX_PENDING_OUT as u32 + 9)),
            "newest stream message retained",
        );
    }

    /// Control messages are never shed even when they alone exceed the cap —
    /// the outbox grows rather than drop something that must be delivered.
    #[test]
    fn outbox_never_sheds_control_messages() {
        let ob = Outbox::<TestMsg>::new();
        let n = MAX_PENDING_OUT as u32 + 50;
        for i in 0..n {
            ob.push(TestMsg::Control(i));
        }
        let drained = drain(&ob);
        assert_eq!(drained.len(), n as usize, "no control message dropped");
    }

    /// `pop` hands over what is queued, then says when nothing is and when
    /// nothing will be.
    #[test]
    fn outbox_pop_drains_then_reports_close() {
        let ob = Outbox::<TestMsg>::new();
        ob.push(TestMsg::Delta(1));
        ob.push(TestMsg::Control(2));
        let wait = Duration::from_millis(1);
        assert_eq!(ob.pop(wait), Ok(Some(TestMsg::Delta(1))));
        assert_eq!(ob.pop(wait), Ok(Some(TestMsg::Control(2))));
        assert_eq!(ob.pop(wait), Ok(None), "nothing yet");
        ob.close();
        assert_eq!(ob.pop(wait), Err(Closed), "closed + drained");
        assert!(!ob.push(TestMsg::Delta(3)), "push after close is refused");
    }

    /// `ServerMsg`'s policy: only `View` supersedes `View`; `View`/`Events`
    /// are sheddable while control messages are not.
    #[test]
    fn servermsg_outbox_policy() {
        assert!(ServerMsg::Events(vec![]).is_sheddable());
        assert!(!ServerMsg::YourSeat(0).is_sheddable());
        assert!(!ServerMsg::MatchOver { winner: None }.is_sheddable());
        assert!(!ServerMsg::ActionError("x".into()).is_sheddable());
        // Events don't supersede each other (each frame is animation data).
        assert!(!ServerMsg::Events(vec![]).supersedes(&ServerMsg::Events(vec![])));
        assert!(!ServerMsg::YourSeat(1).supersedes(&ServerMsg::YourSeat(0)));

        // A combined Update is sheddable (a later update repairs state) but
        // never coalesced — it carries animation events that mustn't be lost
        // silently the way a superseded View can be.
        use crate::game::GameState;
        use crate::player::Player;
        let state = GameState::new(vec![Player::new(0, "P0"), Player::new(1, "P1")]);
        let mk_update = || ServerMsg::Update {
            events: vec![],
            view: Box::new(crate::server::view::project(&state, 0)),
        };
        assert!(mk_update().is_sheddable());
        assert!(!mk_update().supersedes(&mk_update()), "Updates never coalesce");

        // Two real Views coalesce to the latest in the outbox.
        let v1 = ServerMsg::View(Box::new(crate::server::view::project(&state, 0)));
        let v2 = ServerMsg::View(Box::new(crate::server::view::project(&state, 0)));
        let ob = Outbox::<ServerMsg>::new();
        ob.push(v1);
        ob.push(v2);
        {
            let mut g = ob.inner.lock().unwrap();
            assert_eq!(g.queue.len(), 1, "consecutive Views coalesce to one");
            assert!(matches!(g.queue.pop_front(), Some(ServerMsg::View(_))));
        }

        // Two Updates do NOT coalesce — both remain queued.
        let ob2 = Outbox::<ServerMsg>::new();
        ob2.push(mk_update());
        ob2.push(mk_update());
        assert_eq!(ob2.inner.lock().unwrap().queue.len(), 2, "Updates don't collapse");
    }
}
