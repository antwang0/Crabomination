//! What is different about a game that was downloaded rather than built from
//! the repository (the `download` feature): it can be in a folder it may not
//! write to, there is no repository around it, and nobody watches a terminal.
//! What it saves goes in the player's own data folder, and a crash leaves a
//! report there and says so. A newer version takes its place ([`Place`]).

#[cfg(not(target_arch = "wasm32"))]
use bevy::{ecs::system::NonSendMarker, prelude::*, window::PrimaryWindow};
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};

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

/// What the game left behind when it last crashed, until the player has said
/// what to do with it ([`forget_crash`]).
#[cfg(not(target_arch = "wasm32"))]
pub fn last_crash() -> Option<String> {
    std::fs::read_to_string(data_dir().join("crash.txt")).ok().filter(|_| DOWNLOADED)
}
#[cfg(target_arch = "wasm32")]
pub fn last_crash() -> Option<String> {
    None
}

/// Don't bring it up again. The file stays, under another name.
pub fn forget_crash() {
    #[cfg(not(target_arch = "wasm32"))]
    let _ = std::fs::rename(data_dir().join("crash.txt"), data_dir().join("crash-seen.txt"));
}

#[cfg(not(target_arch = "wasm32"))]
fn crash_report(panic: &str) -> String {
    let games = crate::storage::games().map(|dir| dir.display().to_string()).unwrap_or_default();
    format!(
        "Crabomination {VERSION} ({} {})\n\n{panic}\n\nIf a game was being played, it is the newest file in {games}\n",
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

/// Another tab. A browser that takes it for an advertisement doesn't open it.
#[cfg(target_arch = "wasm32")]
pub fn open_page(url: &str) -> bool {
    let opened = web_sys::window().map(|w| w.open_with_url_and_target(url, "_blank"));
    matches!(opened, Some(Ok(Some(_))))
}

/// Open a page in the player's browser, or a folder in their file manager;
/// whether that could be started.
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

// ── A newer version in place of this one ─────────────────────────────────────

/// What `packaging/package.py` calls the download for this system, the folder
/// in it, and the program in that: on a Mac an app, which is a folder too.
#[cfg(windows)]
const PACKED: [&str; 3] = ["crabomination-windows.zip", "Crabomination", "Crabomination.exe"];
#[cfg(target_os = "macos")]
const PACKED: [&str; 3] = ["crabomination-mac.zip", "Crabomination", "Crabomination.app"];
#[cfg(not(any(windows, target_os = "macos", target_arch = "wasm32")))]
const PACKED: [&str; 3] = ["crabomination-linux.tar.gz", "crabomination", "crabomination"];
#[cfg(not(target_arch = "wasm32"))]
pub const ARCHIVE: &str = PACKED[0];

/// Where this program is, for a newer one to go there.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    folder: PathBuf,
    /// What it is called there: the player may have renamed it.
    program: std::ffi::OsString,
}

#[cfg(not(target_arch = "wasm32"))]
impl Place {
    pub fn here() -> Result<Place, String> {
        // Asked once: on Linux the answer is another after the program was
        // moved, as an update does.
        static HERE: std::sync::OnceLock<Option<Place>> = std::sync::OnceLock::new();
        let here = HERE.get_or_init(|| Place::of(&std::env::current_exe().ok()?));
        let here = here.clone().ok_or_else(|| "the game can't tell which folder it is in".to_string())?;
        // Where a Mac runs an app from that nobody has moved since it was
        // downloaded.
        if here.folder.components().any(|c| c.as_os_str() == "AppTranslocation") {
            return Err("first drag Crabomination to your Applications folder, and open it there".into());
        }
        Ok(here)
    }

    fn of(exe: &Path) -> Option<Place> {
        // In an app the program is in `Contents/MacOS`.
        let program = if cfg!(target_os = "macos") {
            exe.ancestors().nth(3).filter(|app| app.extension().is_some_and(|e| e == "app"))?
        } else {
            exe
        };
        Some(Place { folder: program.parent()?.to_path_buf(), program: program.file_name()?.to_os_string() })
    }

    /// For what an update leaves lying around: beside the program, so that
    /// moving a file from it is all or nothing.
    fn work(&self) -> PathBuf {
        self.folder.join(".crabomination-update")
    }

    /// Put a newer version here: `load` its archive into a file, unpack that,
    /// see that the program in it runs, and swap the two. Whatever goes wrong,
    /// the one that is here stays.
    pub fn update(&self, load: impl FnOnce(&Path) -> Result<(), String>, tried: impl FnOnce()) -> Result<(), String> {
        let work = self.work();
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir(&work)
            .map_err(|e| format!("the game can't write to the folder it is in, {} ({e})", self.folder.display()))?;
        let done = self.update_in(&work, load, tried);
        if done.is_err() {
            let _ = std::fs::remove_dir_all(&work);
        }
        done
    }

    fn update_in(&self, work: &Path, load: impl FnOnce(&Path) -> Result<(), String>, tried: impl FnOnce()) -> Result<(), String> {
        let [archive, folder, program] = PACKED;
        let archive = work.join(archive);
        load(&archive)?;
        tried();
        let new = work.join("new");
        unpack(&archive, &new).map_err(|e| format!("the download can't be unpacked: {e}"))?;
        let _ = std::fs::remove_file(&archive);
        let new = new.join(folder);
        let version = says_its_version(&new.join(program)).map_err(|e| format!("the new version doesn't run here: {e}"))?;
        eprintln!("update: it is {version}");
        self.swap(&new, &work.join("old")).map_err(|e| format!("the game can't be replaced: {e}"))
    }

    /// The files of `new` go where the ones here are, which go to `old`.
    fn swap(&self, new: &Path, old: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(old)?;
        let program = Path::new(PACKED[2]);
        let mut moves = vec![(new.join(program), self.folder.join(&self.program))];
        // The texts that came with it, unless the program was moved from them,
        // to the desktop maybe.
        let ours = std::fs::read_to_string(self.folder.join("README.txt")).is_ok_and(|text| text.starts_with("Crabomination "));
        if ours {
            for file in std::fs::read_dir(new)? {
                let name = file?.file_name();
                if name != program {
                    moves.push((new.join(&name), self.folder.join(&name)));
                }
            }
        }
        let mut undo: Vec<(PathBuf, PathBuf)> = vec![];
        let mut go = |from: &Path, to: &Path| {
            std::fs::rename(from, to)?;
            undo.push((to.to_path_buf(), from.to_path_buf()));
            Ok(())
        };
        let done = moves.iter().try_for_each(|(from, to)| {
            if to.exists() {
                // Windows lets a program that runs be moved, and not replaced.
                go(to, &old.join(to.file_name().unwrap_or_default()))?;
            }
            go(from, to)
        });
        if done.is_err() {
            for (now, before) in undo.iter().rev() {
                let _ = std::fs::rename(now, before);
            }
        }
        done
    }

    /// Clear away what an update left: the version before this one. Windows
    /// keeps that until it has ended.
    pub fn clean_up(&self) {
        let work = self.work();
        for _ in 0..20 {
            if !work.exists() || std::fs::remove_dir_all(&work).is_ok() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }

    /// Start the program that is here.
    pub fn start(&self) -> Result<(), String> {
        let program = self.folder.join(&self.program);
        let mut start = if cfg!(target_os = "macos") {
            let mut open = std::process::Command::new("/usr/bin/open");
            open.arg("-n");
            open.arg(program);
            open
        } else {
            std::process::Command::new(program)
        };
        start.spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

/// Start what is where this program was, which is the newer one by now.
#[cfg(not(target_arch = "wasm32"))]
pub fn restart() -> Result<(), String> {
    Place::here()?.start()
}
#[cfg(target_arch = "wasm32")]
pub fn restart() -> Result<(), String> {
    Err("a browser has the newest version when the page is opened again".into())
}

/// What `program`, or the one in the app `program`, says its version is.
#[cfg(not(target_arch = "wasm32"))]
fn says_its_version(program: &Path) -> Result<String, String> {
    let inside = program.join("Contents/MacOS/Crabomination");
    let mut ask = std::process::Command::new(if inside.exists() { &inside } else { program });
    let said = quiet(ask.arg("--version")).output().map_err(|e| e.to_string())?;
    let version = String::from_utf8_lossy(&said.stdout).trim().to_string();
    if said.status.success() && version.starts_with("Crabomination ") {
        return Ok(version);
    }
    let why = String::from_utf8_lossy(&said.stderr);
    Err(why.lines().next().map_or_else(|| said.status.to_string(), str::to_string))
}

/// Unpack an archive that `packaging/package.py` made, with what every system
/// has for it.
#[cfg(not(target_arch = "wasm32"))]
fn unpack(archive: &Path, to: &Path) -> Result<(), String> {
    use std::process::Command;
    std::fs::create_dir(to).map_err(|e| e.to_string())?;
    let mut unpack = if cfg!(target_os = "macos") {
        // It keeps what an app needs that others lose.
        let mut ditto = Command::new("/usr/bin/ditto");
        ditto.args(["-x", "-k"]).arg(archive).arg(to);
        ditto
    } else {
        // Windows' own reads a zip. One on the path may be another's, which
        // doesn't.
        let system = std::env::var_os("SystemRoot").map(|root| Path::new(&root).join("System32").join("tar.exe"));
        let mut tar = Command::new(system.filter(|_| cfg!(windows)).unwrap_or_else(|| "tar".into()));
        tar.arg("-xf").arg(archive).arg("-C").arg(to);
        tar
    };
    let done = quiet(&mut unpack).output().map_err(|e| e.to_string())?;
    match done.status.success() {
        true => Ok(()),
        false => Err(String::from_utf8_lossy(&done.stderr).lines().next().unwrap_or("no reason given").to_string()),
    }
}

/// No black window for a program that runs in one.
#[cfg(windows)]
fn quiet(command: &mut std::process::Command) -> &mut std::process::Command {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW)
}
#[cfg(not(any(windows, target_arch = "wasm32")))]
fn quiet(command: &mut std::process::Command) -> &mut std::process::Command {
    command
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

    /// The engine's version is what players of two versions are told apart by,
    /// and the client's is what a release is called.
    #[test]
    fn the_engine_has_the_same_version() {
        assert_eq!(crabomination::VERSION, VERSION);
    }

    /// A folder with a game in it, and the newer one's archive.
    #[cfg(target_os = "linux")]
    fn a_game(name: &str, says: &str) -> (PathBuf, Place, impl Fn(&Path) -> Result<(), String>) {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("crab-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let program = |folder: &Path, name: &str, says: &str| {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join(name), format!("#!/bin/sh\n{says}\n")).unwrap();
            std::fs::set_permissions(folder.join(name), PermissionsExt::from_mode(0o755)).unwrap();
        };
        let here = root.join("games");
        program(&here, "my crab", "echo Crabomination 0.1.0");
        std::fs::write(here.join("README.txt"), "Crabomination 0.1.0 for Linux").unwrap();
        let packed = root.join("packed");
        program(&packed.join("crabomination"), "crabomination", says);
        std::fs::write(packed.join("crabomination/README.txt"), "Crabomination 9.0.0 for Linux").unwrap();
        let place = Place::of(&here.join("my crab")).unwrap();
        (root, place, move |file: &Path| {
            let tar = std::process::Command::new("tar").arg("-czf").arg(file).arg("-C").arg(&packed).arg("crabomination").status();
            tar.map_err(|e| e.to_string()).map(|_| ())
        })
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_newer_version_takes_the_place_of_this_one() {
        let (root, place, load) = a_game("newer", "echo Crabomination 9.0.0");
        let here = root.join("games");
        place.update(load, || {}).unwrap();
        assert_eq!(says_its_version(&here.join("my crab")), Ok("Crabomination 9.0.0".into()), "under the name it has here");
        assert!(std::fs::read_to_string(here.join("README.txt")).unwrap().contains("9.0.0"));
        assert!(!here.join("crabomination").exists());
        place.clean_up();
        assert_eq!(std::fs::read_dir(&here).unwrap().count(), 2, "nothing is left over");

        // Moved to a folder with other things, the game is all there is of it.
        std::fs::write(here.join("README.txt"), "Shopping list").unwrap();
        let (other, _, load) = a_game("newest", "echo Crabomination 9.1.0");
        place.update(load, || {}).unwrap();
        assert_eq!(says_its_version(&here.join("my crab")), Ok("Crabomination 9.1.0".into()));
        assert_eq!(std::fs::read_to_string(here.join("README.txt")).unwrap(), "Shopping list");
        for root in [root, other] {
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    /// Whatever goes wrong, the game that is there is there still.
    #[cfg(target_os = "linux")]
    #[test]
    fn an_update_that_fails_changes_nothing() {
        let stays = |place: &Place, root: &Path| {
            let here = root.join("games");
            assert_eq!(says_its_version(&here.join("my crab")), Ok("Crabomination 0.1.0".into()));
            assert_eq!(std::fs::read_dir(&here).unwrap().count(), 2);
            assert!(!place.work().exists());
        };
        // A program for another system, say.
        let (root, place, load) = a_game("broken", "echo no such library >&2; exit 127");
        let why = place.update(load, || {}).unwrap_err();
        assert!(why.contains("doesn't run here") && why.contains("no such library"), "{why}");
        stays(&place, &root);
        let why = place.update(|_| Err("the download was cut short".into()), || {}).unwrap_err();
        assert!(why.contains("cut short"), "{why}");
        stays(&place, &root);
        let why = place.update(|file| std::fs::write(file, "not an archive").map_err(|e| e.to_string()), || {}).unwrap_err();
        assert!(why.contains("unpacked"), "{why}");
        stays(&place, &root);
        std::fs::remove_dir_all(root).unwrap();
        // Nobody may write to `/proc`, root neither.
        let place = Place { folder: "/proc".into(), program: "game".into() };
        assert!(place.update(|_| Ok(()), || {}).unwrap_err().contains("can't write to the folder"));
    }

    #[test]
    fn a_crash_report_says_which_build_and_what_happened() {
        let report = crash_report("panicked at src/x.rs:3:4:\nno such card");
        for part in [VERSION, std::env::consts::OS, "src/x.rs:3:4", "no such card", "games"] {
            assert!(report.contains(part), "{part:?} is missing from {report:?}");
        }
    }
}
