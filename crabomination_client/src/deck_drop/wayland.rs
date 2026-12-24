//! Files dropped on the window on Wayland, which winit 0.30 doesn't report.
//!
//! A second listener on the window library's own connection to the desktop:
//! its event queue is ours, so nothing the library hears goes missing. winit
//! reads the socket for every queue there is, and each frame takes what is in
//! this one. What comes in goes out as the same [`FileDragAndDrop`] the other
//! desktops send. Goes when winit does this itself.

use std::ffi::OsString;
use std::io::Read;
use std::mem::ManuallyDrop;
use std::os::fd::AsFd;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
use bevy::window::{FileDragAndDrop, PrimaryWindow};
use bevy::winit::WINIT_WINDOWS;
use wayland_client::protocol::wl_data_device::{self, WlDataDevice};
use wayland_client::protocol::wl_data_device_manager::{DndAction, WlDataDeviceManager};
use wayland_client::protocol::wl_data_offer::{self, WlDataOffer};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, backend::Backend, delegate_noop};
use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};

/// How a desktop hands over files.
const FILES: &str = "text/uri-list";

/// The names of a few thousand files.
const MAX_NAMES_BYTES: u64 = 1024 * 1024;

#[derive(Default)]
pub(super) enum Ears {
    #[default]
    NotAsked,
    /// Another kind of desktop, where the window library hears drops itself.
    NotNeeded,
    /// Never dropped: the connection is winit's, and gone by the time the
    /// game's own things are put away on the way out.
    Open(ManuallyDrop<Box<Listening>>),
}

pub(super) struct Listening {
    connection: Connection,
    queue: EventQueue<Drops>,
    drops: Drops,
}

/// What the desktop has said of files over the window.
#[derive(Default)]
struct Drops {
    devices: Option<WlDataDeviceManager>,
    seats: Vec<WlSeat>,
    /// The files over the window.
    held: Option<WlDataOffer>,
    /// Dropped files whose names are on their way.
    coming: Vec<(WlDataOffer, Mutex<Receiver<Vec<u8>>>)>,
    heard: Vec<Heard>,
}

#[derive(Debug, PartialEq, Eq)]
enum Heard {
    Over,
    Gone,
    Dropped(PathBuf),
}

/// Whether an offer has files in it.
#[derive(Default)]
struct HasFiles(AtomicBool);

/// Pass on what is dropped on the window. The marker keeps it on the main
/// thread, where winit's windows are.
pub(super) fn hear_drops(
    _main_thread: NonSendMarker,
    window: Query<Entity, With<PrimaryWindow>>,
    mut ears: Local<Ears>,
    mut files: MessageWriter<FileDragAndDrop>,
) {
    let Ok(window) = window.single() else { return };
    if matches!(*ears, Ears::NotAsked) {
        let display = WINIT_WINDOWS.with_borrow(|windows| {
            Some(windows.get_window(window)?.display_handle().ok()?.as_raw())
        });
        *ears = match display {
            // The window isn't there yet.
            None => Ears::NotAsked,
            Some(RawDisplayHandle::Wayland(display)) => {
                // SAFETY: it is the display of a window that is open, and
                // `Ears::Open` is never dropped, so nothing is asked of it
                // once winit has closed it.
                let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
                Ears::Open(ManuallyDrop::new(Box::new(Listening::on(Connection::from_backend(backend)))))
            }
            Some(_) => Ears::NotNeeded,
        };
    }
    let Ears::Open(listening) = &mut *ears else { return };
    files.write_batch(listening.hear().into_iter().map(|heard| match heard {
        // It isn't said which file until it is dropped.
        Heard::Over => FileDragAndDrop::HoveredFile { window, path_buf: PathBuf::new() },
        Heard::Gone => FileDragAndDrop::HoveredFileCanceled { window },
        Heard::Dropped(path_buf) => FileDragAndDrop::DroppedFile { window, path_buf },
    }));
}

impl Listening {
    fn on(connection: Connection) -> Listening {
        let queue = connection.new_event_queue();
        connection.display().get_registry(&queue.handle(), ());
        let _ = connection.flush();
        Listening { connection, queue, drops: Drops::default() }
    }

    fn hear(&mut self) -> Vec<Heard> {
        // A lost connection is winit's to say.
        let _ = self.queue.dispatch_pending(&mut self.drops);
        self.drops.collect();
        let _ = self.connection.flush();
        std::mem::take(&mut self.drops.heard)
    }
}

impl Drops {
    /// Take in the names that have arrived.
    fn collect(&mut self) {
        let heard = &mut self.heard;
        self.coming.retain_mut(|(offer, names)| {
            let names = match names.get_mut().map(|names| names.try_recv()) {
                Ok(Err(TryRecvError::Empty)) => return true,
                Ok(Ok(names)) => names,
                _ => Vec::new(),
            };
            // Not before: whoever offered them may stop writing them then.
            if offer.version() >= wl_data_offer::REQ_FINISH_SINCE {
                offer.finish();
            }
            offer.destroy();
            heard.extend(paths(&names).into_iter().map(Heard::Dropped));
            false
        });
    }

    /// Ask for the names of the files dropped. Whoever offered them writes
    /// them when it gets to it, which is not to be waited for here.
    fn receive(&mut self, offer: WlDataOffer) {
        let Ok((names, theirs)) = std::io::pipe() else { return offer.destroy() };
        offer.receive(FILES.into(), theirs.as_fd());
        let (tx, rx) = channel();
        let read = std::thread::Builder::new().name("crab-drop".into()).spawn(move || {
            let mut bytes = Vec::new();
            let _ = names.take(MAX_NAMES_BYTES).read_to_end(&mut bytes);
            let _ = tx.send(bytes);
        });
        match read {
            Ok(_) => self.coming.push((offer, Mutex::new(rx))),
            Err(_) => offer.destroy(),
        }
    }
}

/// The files a `text/uri-list` names.
fn paths(names: &[u8]) -> Vec<PathBuf> {
    let lines = names.split(|b| matches!(b, b'\r' | b'\n' | 0));
    lines
        .filter_map(|line| {
            let rest = line.strip_prefix(b"file://")?;
            // After the machine it is on, which is this one.
            let path = &rest[rest.iter().position(|b| *b == b'/')?..];
            Some(OsString::from_vec(unescape(path)).into())
        })
        .collect()
}

/// `%20` is a space.
fn unescape(path: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(path.len());
    let mut at = 0;
    while at < path.len() {
        let hex = |i: usize| (*path.get(at + i)? as char).to_digit(16);
        match (path[at], hex(1), hex(2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                at += 3;
            }
            (byte, ..) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    out
}

impl Dispatch<WlRegistry, ()> for Drops {
    fn event(
        drops: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global { name, interface, version } = event else { return };
        if interface == WlSeat::interface().name {
            drops.seats.push(registry.bind(name, 1, queue, ()));
        } else if interface == WlDataDeviceManager::interface().name {
            drops.devices = Some(registry.bind(name, version.min(3), queue, ()));
        }
        // In whichever order they come.
        if let Some(devices) = &drops.devices {
            for seat in drops.seats.drain(..) {
                devices.get_data_device(&seat, queue, ());
            }
        }
    }
}

impl Dispatch<WlDataDevice, ()> for Drops {
    fn event(
        drops: &mut Self,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::Enter { serial, id: Some(offer), .. } => {
                let files = offer.data::<HasFiles>().is_some_and(|has| has.0.load(Ordering::Relaxed));
                offer.accept(serial, files.then(|| FILES.into()));
                if files {
                    if offer.version() >= wl_data_offer::REQ_SET_ACTIONS_SINCE {
                        offer.set_actions(DndAction::Copy, DndAction::Copy);
                    }
                    drops.heard.push(Heard::Over);
                }
                if let Some(old) = drops.held.replace(offer) {
                    old.destroy();
                }
            }
            wl_data_device::Event::Leave => {
                if let Some(offer) = drops.held.take() {
                    offer.destroy();
                    drops.heard.push(Heard::Gone);
                }
            }
            wl_data_device::Event::Drop => {
                if let Some(offer) = drops.held.take() {
                    drops.heard.push(Heard::Gone);
                    drops.receive(offer);
                }
            }
            // What was copied somewhere: `bevy_clipboard` reads that.
            wl_data_device::Event::Selection { id: Some(offer) } => offer.destroy(),
            _ => {}
        }
    }

    wayland_client::event_created_child!(Drops, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, HasFiles::default()),
    ]);
}

impl Dispatch<WlDataOffer, HasFiles> for Drops {
    fn event(
        _: &mut Self,
        _: &WlDataOffer,
        event: wl_data_offer::Event,
        has: &HasFiles,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, wl_data_offer::Event::Offer { mime_type } if mime_type == FILES) {
            has.0.store(true, Ordering::Relaxed);
        }
    }
}

delegate_noop!(Drops: ignore WlSeat);
delegate_noop!(Drops: WlDataDeviceManager);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_files_are_named_as_the_desktop_writes_them() {
        let list = b"# from the desktop\r\nfile:///home/me/My%20Decks/J%C3%B6tun.txt\r\n\
                     file://this-machine/tmp/100%25.txt\r\nhttps://example.com/deck.txt\r\n\0";
        assert_eq!(paths(list), [PathBuf::from("/home/me/My Decks/Jötun.txt"), PathBuf::from("/tmp/100%.txt")]);
        assert_eq!(paths(b"file:///a%2"), [PathBuf::from("/a%2")], "cut short");
        assert!(paths(b"").is_empty());
    }
}
