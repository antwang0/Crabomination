//! What the TCP and WebSocket transports share: the opening handshake, the
//! heartbeat, and the compressed server stream. All three live in the
//! transport, below the lobby and the match, so every server mode has them and
//! neither sees a `Hello`, a `Ping` or a `Pong`.
//!
//! **Handshake.** A client opens with [`ClientMsg::Hello`]; the server answers
//! [`ServerMsg::Welcome`]. Two builds that can't play together
//! ([`Version::check`]) part there, with a reason the client can show. A peer
//! that says nothing is a build from before the handshake: it gets the plain
//! stream, without the messages it couldn't decode ([`ServerMsg::since`]), and
//! no heartbeat.
//!
//! **Heartbeat.** The server pings every [`PING_EVERY`]; either side that hears
//! nothing at all for [`SILENCE_LIMIT`] closes the connection. OS keepalive
//! takes about two minutes to notice a pulled cable and a browser has none, and
//! until the server notices, the table waits on an empty chair.
//!
//! **Compression.** Every update carries the whole [`ClientView`], and
//! consecutive ones are nearly identical. After a `Welcome` that says so, each
//! server payload is compressed against the ones before it (how, and to what
//! size, in [`Compressor`]). It sits behind the outbox, which may drop or
//! merge queued updates: the stream only ever holds what was sent.
//! Client-to-server messages are small and stay plain JSON.
//!
//! [`ClientView`]: crate::net::ClientView

// A browser is only ever the client's end.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use web_time::Instant;

use crate::net::{ClientMsg, ServerMsg, Version};

/// How often the server pings a client that said hello.
pub const PING_EVERY: Duration = Duration::from_secs(5);

/// How long a connection may be silent before it is closed: four pings. Only
/// applied to a peer known to answer pings.
pub const SILENCE_LIMIT: Duration = Duration::from_secs(20);

/// Largest payload either transport accepts, before and after decompression.
pub const MAX_PAYLOAD: usize = 16 * 1024 * 1024;

/// Largest payload the server accepts from a client: a pasted cube list is a
/// few hundred KB at most, and everything else is far smaller.
pub(super) const MAX_CLIENT_PAYLOAD: usize = 1024 * 1024;

/// How many messages a client may send that the server can't read before it is
/// disconnected: a newer client's unknown request is worth answering, a stream
/// of garbage is not.
pub(super) const MAX_UNREADABLE: u32 = 20;

/// The client's opening message.
pub fn hello() -> ClientMsg {
    ClientMsg::Hello { version: Version::OURS, compression: true, build: crate::VERSION.into() }
}

/// The server's answer to a client at `version`, and whether to keep the
/// connection.
pub(super) fn welcome(version: Version, compression: bool) -> (ServerMsg, bool) {
    let compatible = Version::OURS.check(version).is_ok();
    let build = crate::VERSION.into();
    (ServerMsg::Welcome { version: Version::OURS, compression: compression && compatible, build }, compatible)
}

/// What a connection's threads and the match actor share about it: which
/// protocol the peer announced, when it was last heard from, and its latest
/// round trip.
#[derive(Debug)]
pub struct Link {
    opened: Instant,
    /// The peer's announced protocol; `0` until it says hello.
    protocol: AtomicU32,
    /// When the peer was last heard from, in milliseconds since `opened`.
    heard: AtomicU64,
    /// The latest round trip in milliseconds; `u32::MAX` before the first.
    rtt: AtomicU32,
    /// The ping out: its id and when it went.
    ping: Mutex<(u64, Option<Instant>)>,
}

impl Link {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self {
            opened: Instant::now(),
            protocol: AtomicU32::new(0),
            heard: AtomicU64::new(0),
            rtt: AtomicU32::new(u32::MAX),
            ping: Mutex::new((0, None)),
        }
    }

    /// Bytes arrived from the peer.
    pub(super) fn heard(&self) {
        self.heard.store(self.opened.elapsed().as_millis() as u64, Ordering::Relaxed);
    }

    /// How long the peer has been silent.
    pub(super) fn silent_for(&self) -> Duration {
        self.opened.elapsed().saturating_sub(Duration::from_millis(self.heard.load(Ordering::Relaxed)))
    }

    pub(super) fn set_protocol(&self, protocol: u32) {
        self.protocol.store(protocol, Ordering::Release);
    }

    pub(super) fn protocol(&self) -> u32 {
        self.protocol.load(Ordering::Acquire)
    }

    /// Start a ping: its id. An unanswered one is forgotten; the silence limit
    /// deals with a peer that stopped answering.
    pub(super) fn ping(&self) -> u64 {
        let mut ping = self.ping.lock().unwrap_or_else(|e| e.into_inner());
        *ping = (ping.0 + 1, Some(Instant::now()));
        ping.0
    }

    /// The peer answered ping `id`.
    pub(super) fn pong(&self, id: u64) {
        let mut ping = self.ping.lock().unwrap_or_else(|e| e.into_inner());
        if ping.0 == id
            && let Some(sent) = ping.1.take()
        {
            let ms = sent.elapsed().as_millis().min(u128::from(u32::MAX - 1)) as u32;
            self.rtt.store(ms, Ordering::Relaxed);
        }
    }

    /// The peer's latest round trip in milliseconds, once it has answered a
    /// ping.
    pub fn rtt_ms(&self) -> Option<u32> {
        Some(self.rtt.load(Ordering::Relaxed)).filter(|ms| *ms != u32::MAX)
    }
}

/// How much of the stream before a message is there to refer back to. An
/// update repeats most of the board from the last one, so this wants to hold
/// a whole update (43 KB on average in a duel, 90 KB late in a pod game) with
/// room to spare.
const HISTORY: usize = 256 * 1024;

/// The last [`HISTORY`] bytes of the uncompressed stream, kept alike at both
/// ends.
#[derive(Default)]
struct History(Vec<u8>);

impl History {
    fn push(&mut self, payload: &[u8]) {
        let payload = &payload[payload.len().saturating_sub(HISTORY)..];
        let over = (self.0.len() + payload.len()).saturating_sub(HISTORY);
        self.0.drain(..over);
        self.0.extend_from_slice(payload);
    }
}

/// The server's half of a compressed stream: each message a zstd frame of its
/// own, with the stream before it as the dictionary.
///
/// One long frame, flushed per message, would be simpler, but the pure Rust
/// decoder the browser needs (`ruzstd`) keeps back the last window of an
/// unfinished frame. Measured on seat 0's stream of four recorded bot games
/// (2026-12-22, 24-65 MB each): 0.11-0.19 % of the size, 0.13 ms to compress
/// a message and 0.04 ms to read it back. Level 3 saves another 7 % for three
/// times the work; brotli, pure Rust on both sides, took 0.7-1 % and 1.5-2 ms.
#[cfg(not(target_arch = "wasm32"))]
pub struct Compressor {
    ctx: zstd::zstd_safe::CCtx<'static>,
    history: History,
}

#[cfg(not(target_arch = "wasm32"))]
impl Compressor {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let mut ctx = zstd::zstd_safe::CCtx::create();
        ctx.set_parameter(zstd::zstd_safe::CParameter::CompressionLevel(1)).expect("level 1 exists");
        Self { ctx, history: History::default() }
    }

    /// The next piece of the stream, which a [`Decompressor`] fed every piece
    /// before it turns back into `payload`.
    pub fn compress(&mut self, payload: &[u8]) -> std::io::Result<Vec<u8>> {
        let failed = |code| std::io::Error::other(zstd::zstd_safe::get_error_name(code));
        let mut out = Vec::with_capacity(zstd::zstd_safe::compress_bound(payload.len()));
        self.ctx.load_dictionary(&self.history.0).map_err(failed)?;
        self.ctx.compress2(&mut out, payload).map_err(failed)?;
        self.history.push(payload);
        Ok(out)
    }
}

/// The client's half, native and browser alike.
#[derive(Default)]
pub struct Decompressor {
    frames: ruzstd::decoding::FrameDecoder,
    history: History,
}

impl Decompressor {
    /// The payload whose compressed form `piece` is.
    pub fn decompress(&mut self, piece: &[u8]) -> std::io::Result<Vec<u8>> {
        use ruzstd::decoding::{BlockDecodingStrategy, Dictionary};
        let bad = |why: String| std::io::Error::new(std::io::ErrorKind::InvalidData, why);
        let mut rest = piece;
        self.frames.reset(&mut rest).map_err(|e| bad(e.to_string()))?;
        if !self.history.0.is_empty() {
            const ID: u32 = 1;
            // Plain content: no tables, and the offsets every frame starts with.
            let dictionary = Dictionary {
                id: ID,
                fse: Default::default(),
                huf: Default::default(),
                dict_content: self.history.0.clone(),
                offset_hist: [1, 4, 8],
            };
            self.frames.add_dict(dictionary).map_err(|e| bad(e.to_string()))?;
            self.frames.force_dict(ID).map_err(|e| bad(e.to_string()))?;
        }
        // Bounded, so a hostile server can't unpack a few bytes into all of
        // memory.
        let whole = self
            .frames
            .decode_blocks(&mut rest, BlockDecodingStrategy::UptoBytes(MAX_PAYLOAD))
            .map_err(|e| bad(e.to_string()))?;
        if !whole {
            return Err(bad("message too large".into()));
        }
        let payload = self.frames.collect().unwrap_or_default();
        self.history.push(&payload);
        Ok(payload)
    }
}

/// What the client's transport does with one payload from the server.
pub enum Received {
    /// Hand it to the game.
    Msg(Box<ServerMsg>),
    /// Hand it to the game, then close: the server can't play with this build.
    Last(Box<ServerMsg>),
    /// Answer it ([`ClientMsg::Pong`]).
    Ping(u64),
    /// The stream itself is broken; close.
    Broken(std::io::Error),
}

/// The client's reading half: decompresses once the server says it will
/// compress, and picks out what the transport handles itself. Shared by the
/// native reader thread and the browser's message callback.
#[derive(Default)]
pub struct ClientStream {
    decompressor: Option<Decompressor>,
}

impl ClientStream {
    /// `#[inline]`: the `ServerMsg` decoder is codegen'd by the program that
    /// opens a connection, not by the engine (see `tcp::tcp_seat`).
    #[inline]
    pub fn receive(&mut self, payload: &[u8]) -> Received {
        let unpacked;
        let json = match self.decompressor.as_mut() {
            Some(d) => match d.decompress(payload) {
                Ok(bytes) => {
                    unpacked = bytes;
                    &unpacked[..]
                }
                Err(e) => return Received::Broken(e),
            },
            None => payload,
        };
        match serde_json::from_slice::<ServerMsg>(json) {
            Ok(ServerMsg::Ping { id }) => Received::Ping(id),
            Ok(msg @ ServerMsg::Welcome { version, compression, .. }) => {
                if compression {
                    self.decompressor = Some(Decompressor::default());
                }
                match Version::OURS.check(version) {
                    Ok(()) => Received::Msg(Box::new(msg)),
                    Err(_) => Received::Last(Box::new(msg)),
                }
            }
            Ok(msg) => Received::Msg(Box::new(msg)),
            Err(e) => {
                // The same message a server sends for what it can't read: the
                // two builds don't know the same game.
                eprintln!("net: can't read a message from the server: {e}");
                Received::Msg(Box::new(ServerMsg::NotUnderstood))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_apart_by_more_than_either_supports_part_with_a_reason() {
        use crate::net::VersionMismatch::*;
        let v = |protocol, oldest| Version { protocol, oldest };
        assert_eq!(v(3, 1).check(v(3, 1)), Ok(()));
        assert_eq!(v(3, 1).check(v(1, 1)), Ok(()), "older, but still supported");
        assert_eq!(v(1, 1).check(v(3, 1)), Ok(()), "newer, and it still supports us");
        assert_eq!(v(3, 2).check(v(1, 1)), Err(PeerTooOld));
        assert_eq!(v(1, 1).check(v(3, 2)), Err(WeAreTooOld));
    }

    #[test]
    fn each_piece_of_a_compressed_stream_is_readable_as_it_arrives() {
        let mut out = Compressor::new();
        let mut back = Decompressor::default();
        let big: Vec<u8> = (0..60_000u32).flat_map(|i| (i.wrapping_mul(2_654_435_761)).to_le_bytes()).collect();
        let huge = big.repeat(3);
        assert!(huge.len() > 2 * HISTORY);
        let payloads = [&b"{}"[..], &big, b"", &big, b"\"after\"", &huge, &big, b"{}"];
        let mut sizes = Vec::new();
        for p in payloads {
            let piece = out.compress(p).unwrap();
            assert_eq!(back.decompress(&piece).unwrap(), p, "readable without anything after it");
            sizes.push(piece.len());
        }
        assert!(sizes[3] < sizes[1] / 50, "a repeat costs almost nothing: {sizes:?}");
        assert!(sizes[6] < sizes[1] / 50, "past the end of the history too: {sizes:?}");
    }

    #[test]
    fn a_broken_or_oversized_piece_is_refused() {
        assert!(Decompressor::default().decompress(b"not a frame").is_err());
        assert!(Decompressor::default().decompress(b"").is_err());
        let bomb = Compressor::new().compress(&vec![b' '; MAX_PAYLOAD + 200_000]).unwrap();
        assert!(bomb.len() < 100_000);
        assert!(Decompressor::default().decompress(&bomb).is_err());
    }

    #[test]
    fn a_ping_answered_out_of_turn_is_not_a_round_trip() {
        let link = Link::new();
        let first = link.ping();
        let second = link.ping();
        link.pong(first);
        assert_eq!(link.rtt_ms(), None, "the late answer to an older ping");
        link.pong(second);
        assert!(link.rtt_ms().is_some());
    }

    #[test]
    fn the_client_answers_pings_and_reports_what_it_cannot_read() {
        let mut stream = ClientStream::default();
        let mut feed = |json: &str| stream.receive(json.as_bytes());
        assert!(matches!(feed(r#"{"Ping":{"id":7}}"#), Received::Ping(7)));
        assert!(matches!(feed(r#"{"FromTheFuture":1}"#), Received::Msg(m) if matches!(*m, ServerMsg::NotUnderstood)));
        let welcome = |protocol, oldest| {
            serde_json::to_string(&ServerMsg::Welcome { version: Version { protocol, oldest }, compression: false, build: String::new() }).unwrap()
        };
        assert!(matches!(feed(&welcome(1, 0)), Received::Msg(_)));
        assert!(matches!(feed(&welcome(99, 99)), Received::Last(_)), "the server is too new for this build");
    }
}
