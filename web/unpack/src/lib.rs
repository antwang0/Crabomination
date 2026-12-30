//! What the page unpacks the game with while it loads (`web/index.html`).
//!
//! The game is packed with zstd, which looks back 64 MB. One card's code is
//! much like the next one's, and the gzip every browser has, which looks back
//! 32 KB, makes it three times as large.

use std::cell::RefCell;

use ruzstd::decoding::FrameDecoder;

/// Bytes handed out at a time. A block is no larger than 128 KB.
const PIECE: usize = 1 << 20;

#[derive(Default)]
struct Unpacker {
    frames: FrameDecoder,
    packed: Vec<u8>,
    /// So many of them are done with.
    used: usize,
    piece: Vec<u8>,
}

thread_local! {
    static UNPACKER: RefCell<Unpacker> = RefCell::default();
}

/// Where to put the next `len` packed bytes.
#[unsafe(no_mangle)]
pub extern "C" fn room(len: usize) -> *mut u8 {
    UNPACKER.with_borrow_mut(|u| {
        u.packed.drain(..u.used);
        u.used = 0;
        let had = u.packed.len();
        u.packed.resize(had + len, 0);
        u.packed[had..].as_mut_ptr()
    })
}

/// Unpack a piece of what there is, and say how long it is; it lies at
/// [`piece`]. 0: more is wanted, or that was all. Below 0: these are no such bytes.
#[unsafe(no_mangle)]
pub extern "C" fn unpack() -> isize {
    UNPACKER.with_borrow_mut(|u| {
        // Its header comes in one go.
        if u.packed.len() < 18 {
            return 0;
        }
        u.piece.resize(PIECE, 0);
        match u.frames.decode_from_to(&u.packed[u.used..], &mut u.piece) {
            Ok((read, written)) => {
                u.used += read;
                written as isize
            }
            Err(_) => -1,
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn piece() -> *const u8 {
    UNPACKER.with_borrow(|u| u.piece.as_ptr())
}
