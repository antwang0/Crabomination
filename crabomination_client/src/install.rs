//! What is different about a game that was downloaded rather than built from
//! the repository (the `download` feature): it can be in a folder it may not
//! write to, there is no repository around it, and nobody watches a terminal.
//! What it saves goes in the player's own data folder, and a crash leaves a
//! report there and says so.

#[cfg(not(target_arch = "wasm32"))]
use bevy::{ecs::system::NonSendMarker, prelude::*, window::PrimaryWindow};
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

pub const DOWNLOADED: bool = cfg!(feature = "download");

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where a downloaded game keeps card pictures, debug exports and the crash
/// report. (Settings, decks and games to replay are in the config folder,
/// whichever build it is: `storage`.)
/// - Windows:  %LOCALAPPDATA%\crabomination
/// - Linux:    ~/.local/share/crabomination
/// - macOS:    ~/Library/Application Support/crabomination
#[cfg(not(target_arch = "wasm32"))]
pub fn data_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("crabomination")
}

/// Before anything can go wrong: where the engine writes down a game it gave
/// up on, and what happens on a crash.
#[cfg(not(target_arch = "wasm32"))]
pub fn set_up() {
    if !DOWNLOADED {
        return;
    }
    crabomination::server::set_dump_dir(data_dir().join("debug"));
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        use std::sync::atomic::{AtomicBool, Ordering};
        static FIRST: AtomicBool = AtomicBool::new(true);
        print(panic);
        // The first panic ends the program; others on the way out are noise.
        if !FIRST.swap(false, Ordering::SeqCst) {
            return;
        }
        let path = data_dir().join("crash.txt");
        let written = std::fs::create_dir_all(data_dir())
            .and_then(|()| std::fs::write(&path, crash_report(&panic.to_string())))
            .is_ok();
        // A run for a screenshot has nobody to tell.
        if !std::env::args().any(|a| a == "--screenshot") {
            let what = panic.payload_as_str().unwrap_or("Something went wrong.");
            let details = if written { format!("\n\nThe details are in {}", path.display()) } else { String::new() };
            // On its own thread: the box takes the window's messages, which
            // the thread that crashed may be in the middle of.
            let text = format!("{what}{details}");
            let _ = std::thread::spawn(move || say("Crabomination has to close", &text)).join();
        }
    }));
}

#[cfg(not(target_arch = "wasm32"))]
fn crash_report(panic: &str) -> String {
    let games = crate::storage::games().map(|dir| dir.display().to_string()).unwrap_or_default();
    format!(
        "Crabomination {VERSION} ({} {})\n\n{panic}\n\nThe newest file in {games} is the game that was being played.\n",
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
}

/// A message box, and wait for it. On Linux there is no one way to show one;
/// the terminal has it.
#[cfg(windows)]
fn say(title: &str, text: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(window: *const u8, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    const ICON_ERROR: u32 = 0x10;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide(title));
    // SAFETY: both strings end in a zero and outlive the call; no owner window.
    unsafe { MessageBoxW(std::ptr::null(), text.as_ptr(), title.as_ptr(), ICON_ERROR) };
}

#[cfg(target_os = "macos")]
fn say(title: &str, text: &str) {
    let script = ["on run argv", "display alert (item 1 of argv) message (item 2 of argv) as critical", "end run"];
    let mut alert = std::process::Command::new("osascript");
    for line in script {
        alert.args(["-e", line]);
    }
    let _ = alert.args([title, text]).status();
}

#[cfg(not(any(windows, target_os = "macos", target_arch = "wasm32")))]
fn say(title: &str, text: &str) {
    eprintln!("{title}: {text}");
}

/// A page of the game in a browser never has a newer version to offer.
#[cfg(target_arch = "wasm32")]
pub fn open_page(_url: &str) -> bool {
    false
}

/// Open a page in the player's browser; whether that could be started.
#[cfg(not(target_arch = "wasm32"))]
pub fn open_page(url: &str) -> bool {
    let (program, args): (&str, &[&str]) = if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else if cfg!(target_os = "macos") {
        ("open", &[])
    } else {
        ("xdg-open", &[])
    };
    match std::process::Command::new(program).args(args).arg(url).spawn() {
        Ok(mut opening) => {
            // Only so that it isn't left unreaped while the game runs.
            std::thread::spawn(move || opening.wait());
            true
        }
        Err(e) => {
            eprintln!("{program}: {e}");
            false
        }
    }
}

/// Give the window the game's icon, once there is a window. A Mac has it from
/// the app.
#[cfg(not(target_arch = "wasm32"))]
pub fn show_icon(
    windows: Query<Entity, With<PrimaryWindow>>,
    mut done: Local<bool>,
    // The window is found on the main thread only.
    _: NonSendMarker,
) {
    if *done {
        return;
    }
    let Ok(window) = windows.single() else { return };
    bevy::winit::WINIT_WINDOWS.with_borrow(|all| {
        let Some(window) = all.get_window(window) else { return };
        *done = true;
        window.set_window_icon(icon());
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn icon() -> Option<winit::window::Icon> {
    let icon = image::load_from_memory(include_bytes!("../../packaging/icon.png")).ok()?;
    let icon = icon.resize_exact(128, 128, image::imageops::FilterType::Triangle).into_rgba8();
    let (width, height) = icon.dimensions();
    winit::window::Icon::from_rgba(icon.into_raw(), width, height).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_has_an_icon() {
        assert!(icon().is_some());
    }

    #[test]
    fn a_crash_report_says_which_build_and_what_happened() {
        let report = crash_report("panicked at src/x.rs:3:4:\nno such card");
        for part in [VERSION, std::env::consts::OS, "src/x.rs:3:4", "no such card", "games"] {
            assert!(report.contains(part), "{part:?} is missing from {report:?}");
        }
    }
}
