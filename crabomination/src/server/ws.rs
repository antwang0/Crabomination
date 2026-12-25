//! WebSocket transport for the match server.
//!
//! Browsers can't open raw TCP sockets. Wire format: each WebSocket
//! **binary message** carries exactly one [`ClientMsg`] / [`ServerMsg`]
//! payload — the frame layer replaces the TCP transport's 4-byte length
//! prefix and the payload is identical (`super::wire`). Text messages are
//! accepted and parsed the same way (some JS clients send text).
//!
//! The heartbeat also goes out as a WebSocket ping frame, which the browser
//! answers itself: a player's tab in the background, whose page barely runs,
//! still counts as there, whatever build it is.
//!
//! [`ws_seat`] mirrors [`super::tcp::tcp_seat`]. tungstenite's `WebSocket`
//! owns the whole connection (reads and writes share framing state), so one
//! socket thread multiplexes both on a short read-timeout tick instead of a
//! reader + writer pair. The coalescing [`Outbox`](super::tcp::Outbox) is
//! reused unchanged, so slow browser peers get TCP's bounded-memory,
//! latest-View-wins behaviour.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

use tungstenite::protocol::{Message, WebSocket};

use crate::net::{ClientMsg, ServerMsg};

use super::tcp::{enable_keepalive, receive_client_msg, OutStream, Outbox, MAX_PENDING_IN};
use super::wire::{Link, MAX_CLIENT_PAYLOAD, PING_EVERY, SILENCE_LIMIT};
use super::SeatChannel;

/// Read-timeout tick for the multiplexing socket thread: the upper bound on
/// added outbound latency (a queued `ServerMsg` waits at most this long for
/// the blocked `read` to time out before being written).
const TICK: Duration = Duration::from_millis(15);

/// How long the whole HTTP upgrade may take. Seconds are plenty for a request
/// of a few hundred bytes; one sent byte by byte would take for ever.
const HANDSHAKE_LIMIT: Duration = Duration::from_secs(5);

/// Perform the server side of the WebSocket handshake on `stream` and wrap
/// the connection into a [`SeatChannel`]. Mirrors
/// [`tcp_seat`](super::tcp::tcp_seat), but the handshake waits for the peer,
/// up to [`HANDSHAKE_LIMIT`]: call it off the accept loop. `#[inline]` for the
/// reason `tcp_seat` gives: the `ClientMsg` decoder is codegen'd by the
/// binary that calls this, not by the engine lib.
#[inline]
pub fn ws_seat(stream: TcpStream) -> io::Result<SeatChannel> {
    ws_seat_with(stream, PING_EVERY, SILENCE_LIMIT, HANDSHAKE_LIMIT)
}

#[inline]
fn ws_seat_with(
    stream: TcpStream,
    ping_every: Duration,
    silence_limit: Duration,
    handshake_limit: Duration,
) -> io::Result<SeatChannel> {
    stream.set_nodelay(true)?;
    enable_keepalive(&stream)?;
    // A read timeout alone starts over with every byte, so a second thread
    // cuts the connection when the time is up. `done` is dropped, either way,
    // before the upgrade's result is used.
    let (done, is_done) = mpsc::channel::<()>();
    let watched = stream.try_clone()?;
    thread::spawn(move || {
        if is_done.recv_timeout(handshake_limit) == Err(mpsc::RecvTimeoutError::Timeout) {
            let _ = watched.shutdown(Shutdown::Both);
        }
    });
    let upgraded = tungstenite::accept_with_config(
        stream,
        Some(
            tungstenite::protocol::WebSocketConfig::default()
                .max_message_size(Some(MAX_CLIENT_PAYLOAD))
                .max_frame_size(Some(MAX_CLIENT_PAYLOAD)),
        ),
    );
    drop(done);
    let mut ws = upgraded.map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    // Post-handshake: switch to the short multiplexing tick.
    ws.get_ref().set_read_timeout(Some(TICK))?;
    ws.get_ref().set_write_timeout(Some(silence_limit))?;

    let (in_tx, in_rx) = mpsc::sync_channel::<ClientMsg>(MAX_PENDING_IN);
    let (out_tx, out_rx) = mpsc::channel::<ServerMsg>();

    // Coalescer: actor mpsc → bounded outbox (same shape as the TCP
    // transport's coalescer thread).
    let outbox = Outbox::<ServerMsg>::new();
    let producer = Arc::clone(&outbox);
    thread::spawn(move || {
        while let Ok(msg) = out_rx.recv() {
            if !producer.push(msg) {
                break;
            }
        }
        producer.close();
    });

    // Socket thread: multiplex outbox → socket and socket → in_tx.
    let consumer = outbox;
    let link = Arc::new(Link::new());
    let socket_link = Arc::clone(&link);
    thread::spawn(move || {
        run_socket_loop(&mut ws, &consumer, &in_tx, &socket_link, ping_every, silence_limit);
        consumer.close();
        let _ = ws.close(None);
        // Best-effort: flush the close frame so the browser sees a clean
        // shutdown; ignore errors (the peer may already be gone).
        let _ = ws.flush();
    });

    Ok(SeatChannel { tx: out_tx, rx: in_rx, link: Some(link) })
}

/// Pump the connection until either side goes away: write everything queued
/// in the outbox, then block in `read` for at most [`TICK`]. A peer that sends
/// nothing for `silence_limit`, not even the pong its browser owes every
/// `ping_every`, is gone.
fn run_socket_loop<S: Read + Write>(
    ws: &mut WebSocket<S>,
    outbox: &Outbox<ServerMsg>,
    in_tx: &mpsc::SyncSender<ClientMsg>,
    link: &Arc<Link>,
    ping_every: Duration,
    silence_limit: Duration,
) {
    let mut out = OutStream::new(Arc::clone(link));
    let mut next_ping = std::time::Instant::now() + ping_every;
    let mut unreadable = 0;
    loop {
        let now = std::time::Instant::now();
        if link.silent_for() > silence_limit {
            return;
        }
        // Both kinds carry the same id, and the first answer is the round
        // trip. The message is for the client, which has no other way to see
        // that the server is still there (`Outboxable::since` leaves it out
        // for one that never said hello).
        if now >= next_ping {
            next_ping = now + ping_every;
            let id = link.ping();
            outbox.push(ServerMsg::Ping { id });
            if ws.send(Message::Ping(id.to_be_bytes().to_vec().into())).is_err() {
                return;
            }
        }
        // Outbound: drain everything currently queued. `write` feeds
        // tungstenite's send queue; the explicit `flush` pushes it onto the
        // socket (and also flushes any auto-queued pong replies).
        let mut wrote = false;
        while let Some(msg) = outbox.try_pop() {
            let payload = match out.payload(&msg) {
                Ok(Some(p)) => p,
                Ok(None) => continue,
                Err(e) => {
                    eprintln!("net: can't encode a message: {e}");
                    return;
                }
            };
            if ws.write(Message::binary(payload)).is_err() {
                return;
            }
            wrote = true;
        }
        if wrote && ws.flush().is_err() {
            return;
        }
        if outbox.is_finished() {
            // Actor hung up and everything was delivered.
            return;
        }

        // Inbound: block for at most TICK. tungstenite buffers partial
        // frames internally, so a timeout mid-frame just resumes on the
        // next call. Ping/close are handled inside `read` (pong is queued
        // automatically and flushed above).
        let received = match ws.read() {
            Ok(Message::Binary(payload)) => serde_json::from_slice::<ClientMsg>(&payload),
            Ok(Message::Text(payload)) => serde_json::from_slice::<ClientMsg>(payload.as_bytes()),
            Ok(Message::Pong(payload)) => {
                link.heard();
                if let Ok(id) = <[u8; 8]>::try_from(&payload[..]) {
                    link.pong(u64::from_be_bytes(id));
                }
                continue;
            }
            // Control frames tungstenite surfaces after handling.
            Ok(Message::Ping(_) | Message::Frame(_)) => {
                link.heard();
                continue;
            }
            Ok(Message::Close(_)) => return,
            Err(tungstenite::Error::Io(e))
                if e.kind() == io::ErrorKind::WouldBlock
                    || e.kind() == io::ErrorKind::TimedOut =>
            {
                // Read tick elapsed with no data — loop to service writes.
                continue;
            }
            Err(_) => return,
        };
        link.heard();
        // An incompatible client's `Welcome` is still in the outbox, now
        // closed: the next turn sends it and ends.
        if !receive_client_msg(received, link, outbox, in_tx, &mut unreadable) && !outbox.is_closed() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// Client side of the handshake for tests, using tungstenite's client.
    fn ws_connect(addr: std::net::SocketAddr) -> WebSocket<TcpStream> {
        let stream = TcpStream::connect(addr).expect("connect");
        let (ws, _resp) =
            tungstenite::client(format!("ws://{addr}/"), stream).expect("handshake");
        ws
    }

    #[test]
    fn round_trips_client_and_server_messages() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept");
            let seat = ws_seat(stream).expect("ws_seat");
            // Echo protocol for the test: expect a JoinMatch, answer Chat.
            let msg = seat.rx.recv_timeout(Duration::from_secs(5)).expect("client msg");
            let ClientMsg::JoinMatch { name } = msg else { panic!("expected JoinMatch") };
            assert_eq!(name, "webby");
            seat.tx
                .send(ServerMsg::Chat { seat: 0, name: "srv".into(), text: "hello".into() })
                .expect("send");
            // Keep the channel alive until the client has read the reply.
            thread::sleep(Duration::from_millis(300));
        });

        let mut client = ws_connect(addr);
        let payload =
            serde_json::to_vec(&ClientMsg::JoinMatch { name: "webby".into() }).unwrap();
        client.send(Message::binary(payload)).expect("send");
        let reply = loop {
            match client.read().expect("read") {
                Message::Binary(b) => break serde_json::from_slice::<ServerMsg>(&b).unwrap(),
                _ => continue,
            }
        };
        let ServerMsg::Chat { text, .. } = reply else { panic!("expected Chat") };
        assert_eq!(text, "hello");
        server.join().unwrap();
    }

    #[test]
    fn text_messages_parse_like_binary() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept");
            let seat = ws_seat(stream).expect("ws_seat");
            seat.rx.recv_timeout(Duration::from_secs(5)).expect("client msg")
        });
        let mut client = ws_connect(addr);
        let json = serde_json::to_string(&ClientMsg::ListLobbies).unwrap();
        client.send(Message::text(json)).expect("send");
        let got = server.join().unwrap();
        assert!(matches!(got, ClientMsg::ListLobbies));
    }

    #[test]
    fn dropping_the_seat_closes_the_socket() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept");
            let seat = ws_seat(stream).expect("ws_seat");
            drop(seat); // actor goes away immediately
        });
        let mut client = ws_connect(addr);
        server.join().unwrap();
        // The client should observe a close (or an error), not hang.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            assert!(std::time::Instant::now() < deadline, "no close observed");
            match client.read() {
                Ok(Message::Close(_)) | Err(_) => break,
                Ok(_) => continue,
            }
        }
    }

    /// A browser answers WebSocket pings by itself, so one whose page is
    /// frozen in the background keeps its seat; a machine that has gone does
    /// not.
    #[test]
    fn a_vanished_browser_is_dropped_and_a_background_tab_is_not() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().unwrap();
        let seat = || {
            let stream = thread::spawn(move || ws_connect(addr));
            let (far, _) = listener.accept().expect("accept");
            let seat = ws_seat_with(far, Duration::from_millis(20), Duration::from_millis(300), HANDSHAKE_LIMIT).expect("ws_seat");
            (seat, stream.join().unwrap())
        };
        let (vanished, _silent) = seat();
        let (tab, mut socket) = seat();
        // Reading is what answers the pings.
        thread::spawn(move || while socket.read().is_ok() {});
        let gone = vanished.rx.recv_timeout(Duration::from_secs(3));
        assert_eq!(gone.err(), Some(mpsc::RecvTimeoutError::Disconnected));
        thread::sleep(Duration::from_millis(400));
        assert!(matches!(tab.rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        assert!(tab.link.as_ref().unwrap().rtt_ms().is_some());
    }

    /// Hello, a welcome, then compressed messages, one per binary frame.
    #[test]
    fn a_browser_that_says_hello_gets_the_compressed_stream() {
        use super::super::wire::{self, ClientStream, Received};
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().unwrap();
        let client = thread::spawn(move || {
            let mut ws = ws_connect(addr);
            ws.send(Message::binary(serde_json::to_vec(&wire::hello()).unwrap())).expect("send");
            let mut stream = ClientStream::default();
            let mut got = Vec::new();
            while got.len() < 2 {
                if let Message::Binary(payload) = ws.read().expect("read") {
                    match stream.receive(&payload) {
                        Received::Msg(msg) => got.push((*msg, payload.len())),
                        Received::Ping(_) => {}
                        _ => panic!("unexpected end of stream"),
                    }
                }
            }
            got
        });
        let (far, _) = listener.accept().expect("accept");
        let seat = ws_seat(far).expect("ws_seat");
        // Wait for the hello, which the transport keeps to itself.
        let link = seat.link.clone().unwrap();
        while link.protocol() == 0 {
            thread::sleep(Duration::from_millis(5));
        }
        thread::sleep(Duration::from_millis(50));
        seat.tx.send(ServerMsg::Notice { text: "ha".repeat(5000) }).unwrap();
        let got = client.join().unwrap();
        assert!(matches!(got[0].0, ServerMsg::Welcome { compression: true, .. }));
        assert!(matches!(&got[1].0, ServerMsg::Notice { text } if text.len() == 10_000));
        assert!(got[1].1 < 100, "{} bytes", got[1].1);
    }

    /// An upgrade request that trickles in is cut off at the limit.
    #[test]
    fn a_slow_handshake_runs_out_of_time() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            let mut s = TcpStream::connect(addr).expect("connect");
            for byte in b"GET / HTTP/1.1\r\n".iter().cycle() {
                if s.write_all(&[*byte]).is_err() {
                    return;
                }
                thread::sleep(Duration::from_millis(10));
            }
        });
        let (stream, _) = listener.accept().expect("accept");
        let began = std::time::Instant::now();
        assert!(ws_seat_with(stream, PING_EVERY, SILENCE_LIMIT, Duration::from_millis(200)).is_err());
        assert!(began.elapsed() < Duration::from_secs(3), "{:?}", began.elapsed());
    }

    #[test]
    fn garbage_handshake_is_rejected() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().unwrap();
        let client = thread::spawn(move || {
            let mut s = TcpStream::connect(addr).expect("connect");
            s.write_all(b"not an http upgrade\r\n\r\n").expect("write");
        });
        let (stream, _) = listener.accept().expect("accept");
        assert!(ws_seat(stream).is_err());
        client.join().unwrap();
    }
}
