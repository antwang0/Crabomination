//! Browser (wasm32) WebSocket transport.
//!
//! Mirrors the native TCP transport in `net_plugin`/`lobby_ui`: produces the
//! same `(NetOutbox, NetInbox)` mpsc pair the rest of the client consumes,
//! backed by the browser's WebSocket API instead of a `TcpStream` + threads.
//! Wire format matches the server's `ws.rs`: one WebSocket binary message =
//! one JSON `ClientMsg`, or one `ServerMsg` as `server::wire` packs it. The
//! opening `Hello` and the answers to pings are this transport's, as they are
//! the native one's.
//!
//! There are no threads on wasm: the `onmessage` callback runs on the main
//! JS thread between frames and pushes decoded `ServerMsg`s straight into
//! the inbox mpsc, while [`pump_ws`] (a Bevy system) drains the outbox mpsc
//! into `WebSocket::send` each frame. Because `connect()` is asynchronous
//! in the browser, outbound messages queue in the mpsc until `onopen` fires
//! — nothing is lost, just deferred a few frames.
//!
//! Disconnect detection mirrors the native reader-thread convention: when
//! the socket closes/errors, [`pump_ws`] drops the [`WsSocket`] resource,
//! which drops the `onmessage` closure and with it the inbox sender — so
//! `NetInbox::drain` reports `disconnected` exactly like it does natively. A
//! browser doesn't notice a server that vanished, so a silent one counts too.

#![cfg(target_arch = "wasm32")]

use std::cell::Cell;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use bevy::platform::time::Instant;
use bevy::prelude::*;
use crabomination::net::{ClientMsg, ServerMsg};
use crabomination::server::wire::{self, ClientStream, Received};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{BinaryType, MessageEvent, WebSocket};

use crate::net_plugin::{NetInbox, NetOutbox};

/// How long the browser gets to open the socket. Its own limit is minutes, and
/// a reconnect waits on the answer.
const OPEN_WITHIN: Duration = Duration::from_secs(10);

/// The live browser socket plus the JS callbacks keeping it fed. A NonSend
/// resource (`web_sys::WebSocket` is not `Send`); dropped to close the
/// connection and signal disconnect to the inbox.
pub struct WsSocket {
    socket: WebSocket,
    out_rx: mpsc::Receiver<ClientMsg>,
    open: Rc<Cell<bool>>,
    closed: Rc<Cell<bool>>,
    started: Instant,
    /// When a server that pings was last heard from.
    heard: Rc<Cell<Option<Instant>>>,
    /// The last frame's, to tell a silent server from a tab that slept.
    pumped: Cell<Instant>,
    // Keep the callbacks alive for the socket's lifetime; dropping them
    // unregisters the handlers (and drops the inbox sender they hold).
    _onmessage: Closure<dyn FnMut(MessageEvent)>,
    _onopen: Closure<dyn FnMut()>,
    _onclose: Closure<dyn FnMut()>,
    _onerror: Closure<dyn FnMut()>,
}

impl Drop for WsSocket {
    fn drop(&mut self) {
        // Detach handlers before the closures die so the browser can't call
        // into freed memory, then close politely.
        self.socket.set_onmessage(None);
        self.socket.set_onopen(None);
        self.socket.set_onclose(None);
        self.socket.set_onerror(None);
        let _ = self.socket.close();
    }
}

/// Normalize a user-entered address into a WebSocket URL: `host:port` →
/// `ws://host:port`, keeping explicit `ws://`/`wss://` untouched. Pages
/// served over HTTPS can only open `wss://`, so an explicit scheme wins.
fn ws_url(addr: &str) -> String {
    if addr.starts_with("ws://") || addr.starts_with("wss://") {
        addr.to_string()
    } else {
        format!("ws://{addr}")
    }
}

fn page_is_https() -> bool {
    web_sys::window().and_then(|w| w.location().protocol().ok()).is_some_and(|p| p == "https:")
}

/// Open a WebSocket to `addr` and wrap it into the client channel pair.
/// Returns the same `(NetOutbox, NetInbox)` the native `tcp_client` path
/// produces, plus the [`WsSocket`] to insert as a NonSend resource (its drop
/// closes the connection). Fails only on an invalid URL — connection
/// failures surface asynchronously as a disconnect.
pub fn ws_connect(addr: &str) -> Result<(NetOutbox, NetInbox, WsSocket), String> {
    let url = ws_url(addr);
    let socket = WebSocket::new(&url).map_err(|e| match url.starts_with("ws://") && page_is_https() {
        true => "from this page, a browser only connects to a server whose address begins with wss://".into(),
        false => format!("{e:?}"),
    })?;
    socket.set_binary_type(BinaryType::Arraybuffer);

    let (in_tx, in_rx) = mpsc::channel::<ServerMsg>();
    let (out_tx, out_rx) = mpsc::channel::<ClientMsg>();
    let open = Rc::new(Cell::new(false));
    let closed = Rc::new(Cell::new(false));
    let heard: Rc<Cell<Option<Instant>>> = Rc::default();
    let _ = out_tx.send(wire::hello());

    let onmessage = {
        let in_tx = in_tx;
        let socket = socket.clone();
        let (closed, heard) = (Rc::clone(&closed), Rc::clone(&heard));
        let mut stream = ClientStream::default();
        Closure::<dyn FnMut(MessageEvent)>::new(move |ev: MessageEvent| {
            let data = ev.data();
            let bytes: Vec<u8> = if let Ok(buf) = data.clone().dyn_into::<js_sys::ArrayBuffer>() {
                js_sys::Uint8Array::new(&buf).to_vec()
            } else if let Some(text) = data.as_string() {
                text.into_bytes()
            } else {
                return;
            };
            if heard.get().is_some() {
                heard.set(Some(Instant::now()));
            }
            let (msg, last) = match stream.receive(&bytes) {
                Received::Ping(id) => {
                    // From here rather than `pump_ws`: a background tab gets
                    // messages but no frames.
                    if let Ok(pong) = serde_json::to_vec(&ClientMsg::Pong { id }) {
                        let _ = socket.send_with_u8_array(&pong);
                    }
                    return;
                }
                Received::Msg(msg) => (msg, false),
                Received::Last(msg) => (msg, true),
                Received::Broken(e) => {
                    warn!("ws: the server's stream is broken: {e}");
                    closed.set(true);
                    return;
                }
            };
            // From here the server's silence means it is gone.
            if matches!(&*msg, ServerMsg::Welcome { .. }) {
                heard.set(Some(Instant::now()));
            }
            crate::systems::attention::heard(&msg);
            let _ = in_tx.send(*msg);
            if last {
                closed.set(true);
            }
        })
    };
    let onopen = {
        let open = Rc::clone(&open);
        Closure::<dyn FnMut()>::new(move || open.set(true))
    };
    let onclose = {
        let closed = Rc::clone(&closed);
        Closure::<dyn FnMut()>::new(move || closed.set(true))
    };
    let onerror = {
        let closed = Rc::clone(&closed);
        Closure::<dyn FnMut()>::new(move || closed.set(true))
    };
    socket.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
    socket.set_onopen(Some(onopen.as_ref().unchecked_ref()));
    socket.set_onclose(Some(onclose.as_ref().unchecked_ref()));
    socket.set_onerror(Some(onerror.as_ref().unchecked_ref()));

    Ok((
        NetOutbox::new(out_tx),
        NetInbox(std::sync::Mutex::new(in_rx)),
        WsSocket {
            socket,
            out_rx,
            open,
            closed,
            started: Instant::now(),
            heard,
            pumped: Cell::new(Instant::now()),
            _onmessage: onmessage,
            _onopen: onopen,
            _onclose: onclose,
            _onerror: onerror,
        },
    ))
}

/// Per-frame pump: once the socket is open, drain queued outbound
/// `ClientMsg`s into `WebSocket::send`; when the socket dies, remove the
/// [`WsSocket`] resource so the inbox reports disconnected (the reconnect /
/// menu-return flows key off that, same as native). Exclusive system so it
/// can remove the NonSend resource itself.
pub fn pump_ws(world: &mut World) {
    let Some(ws) = world.get_non_send::<WsSocket>() else { return };
    if ws.closed.get() {
        world.remove_non_send::<WsSocket>();
        return;
    }
    if !ws.open.get() {
        // Still connecting; outbound messages wait in the mpsc.
        if ws.started.elapsed() > OPEN_WITHIN {
            world.remove_non_send::<WsSocket>();
        }
        return;
    }
    // A tab that slept (a closed laptop) has been deaf, not the server mute:
    // give it a fresh start, and the server's pings the time to arrive.
    let now = Instant::now();
    if now.duration_since(ws.pumped.replace(now)) > wire::PING_EVERY && ws.heard.get().is_some() {
        ws.heard.set(Some(now));
    }
    if ws.heard.get().is_some_and(|t| now.duration_since(t) > wire::SILENCE_LIMIT) {
        warn!("ws: nothing from the server for {} s", wire::SILENCE_LIMIT.as_secs());
        world.remove_non_send::<WsSocket>();
        return;
    }
    let mut dead = false;
    while let Ok(msg) = ws.out_rx.try_recv() {
        let Ok(payload) = serde_json::to_vec(&msg) else { continue };
        if ws.socket.send_with_u8_array(&payload).is_err() {
            dead = true;
            break;
        }
    }
    if dead {
        world.remove_non_send::<WsSocket>();
    }
}
