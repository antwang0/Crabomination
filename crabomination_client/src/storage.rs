//! Tiny persistent key-value storage, portable across native and browser.
//!
//! Native: one file per key under the OS config dir (same location
//! `config.rs` already uses). Browser (wasm32): `window.localStorage`,
//! which survives reloads and browser restarts (~5 MB quota, plenty for
//! config + resume tokens).
//!
//! Values are strings; callers serialize structure (TOML/JSON) themselves.

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

    /// Each test its own: the real one is the player's.
    #[cfg(test)]
    fn dir() -> Option<PathBuf> {
        let test = format!("crab-storage-{}-{:?}", std::process::id(), std::thread::current().id());
        Some(std::env::temp_dir().join(test))
    }

    #[cfg(not(test))]
    fn dir() -> Option<PathBuf> {
        (!APART.load(Relaxed)).then(|| Some(dirs::config_dir()?.join("crabomination")))?
    }

    static APART: AtomicBool = AtomicBool::new(false);

    /// This run plays no game of the player's: a picture of the client, or a
    /// made-up board. It reads nothing here and writes nothing (their games
    /// folder had the starts of 35 picture runs in it on 2026-12-24).
    pub fn keep_apart() {
        APART.store(true, Relaxed);
    }

    /// Where the games to replay are (`server::game_record`,
    /// `replay::seen`).
    pub fn games() -> Option<PathBuf> {
        Some(dir()?.join("games"))
    }

    /// Where games to go on with are (`crate::unfinished`).
    pub fn unfinished() -> Option<PathBuf> {
        Some(dir()?.join("unfinished"))
    }

    fn key_path(key: &str) -> Option<PathBuf> {
        let dir = dir()?;
        Some(dir.join(format!("{key}.storage")))
    }

    pub fn load(key: &str) -> Option<String> {
        std::fs::read_to_string(key_path(key)?).ok()
    }

    pub fn save(key: &str, value: &str) -> bool {
        let Some(path) = key_path(key) else { return false };
        if let Some(parent) = path.parent()
            && std::fs::create_dir_all(parent).is_err()
        {
            return false;
        }
        std::fs::write(&path, value).is_ok()
    }

    pub fn remove(key: &str) {
        if let Some(path) = key_path(key) {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[allow(dead_code)]
#[cfg(target_arch = "wasm32")]
mod imp {
    fn local_storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    fn namespaced(key: &str) -> String {
        format!("crabomination.{key}")
    }

    /// A browser runs no game of its own, and has none to keep.
    pub fn unfinished() -> Option<std::path::PathBuf> {
        None
    }

    pub fn load(key: &str) -> Option<String> {
        local_storage()?.get_item(&namespaced(key)).ok().flatten()
    }

    pub fn save(key: &str, value: &str) -> bool {
        local_storage()
            .map(|s| s.set_item(&namespaced(key), value).is_ok())
            .unwrap_or(false)
    }

    pub fn remove(key: &str) {
        if let Some(s) = local_storage() {
            let _ = s.remove_item(&namespaced(key));
        }
    }

    /// The keys that start with `prefix`.
    pub fn keys(prefix: &str) -> Vec<String> {
        let Some(s) = local_storage() else { return Vec::new() };
        (0..s.length().unwrap_or(0))
            .filter_map(|i| s.key(i).ok().flatten())
            .filter_map(|key| Some(key.strip_prefix(&namespaced(""))?.to_string()))
            .filter(|key| key.starts_with(prefix))
            .collect()
    }
}

#[cfg(target_arch = "wasm32")]
pub use imp::keys;
#[cfg(not(target_arch = "wasm32"))]
pub use imp::{games, keep_apart};
pub use imp::{load, remove, save, unfinished};
