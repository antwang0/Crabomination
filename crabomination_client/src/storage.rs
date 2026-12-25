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
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::sync::mpsc::{Sender, channel};
    use std::sync::{Mutex, OnceLock};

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

    fn key_path(key: &str) -> Option<PathBuf> {
        let dir = dir()?;
        Some(dir.join(format!("{key}.storage")))
    }

    pub fn load(key: &str) -> Option<String> {
        std::fs::read_to_string(key_path(key)?).ok()
    }

    pub fn save(key: &str, value: &str) -> bool {
        key_path(key).is_some_and(|path| write_whole(&path, value).is_ok())
    }

    pub fn remove(key: &str) {
        if let Some(path) = key_path(key) {
            let _ = std::fs::remove_file(path);
        }
    }

    /// What to do on the writer's thread.
    enum Job {
        Write(PathBuf, String),
        Remove(PathBuf),
        #[cfg(test)]
        Tell(Sender<()>),
    }

    /// Copy the file at `path`, which can't be read, to `<its name>.bad`,
    /// before the next save replaces it.
    pub fn keep_bad(path: &Path) {
        let mut bad = path.as_os_str().to_owned();
        bad.push(".bad");
        if let Err(e) = std::fs::copy(path, &bad) {
            eprintln!("storage: can't keep a copy of {}: {e}", path.display());
        }
    }

    pub fn write_whole(path: &Path, value: &str) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Beside it first: a crash halfway leaves the one there was. A name of
        // its own, as the writer's thread may be at the same file.
        static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let part = path.with_extension(format!("{}.part", WRITES.fetch_add(1, Relaxed)));
        let mut file = std::fs::File::create(&part)?;
        file.write_all(value.as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&part, path)
    }

    fn writer() -> &'static Mutex<Sender<Job>> {
        static WRITER: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
        WRITER.get_or_init(|| {
            let (tx, rx) = channel();
            let work = move || {
                for job in rx {
                    match job {
                        Job::Write(path, value) => {
                            if let Err(e) = write_whole(&path, &value) {
                                eprintln!("storage: can't write {}: {e}", path.display());
                            }
                        }
                        Job::Remove(path) => _ = std::fs::remove_file(path),
                        #[cfg(test)]
                        Job::Tell(done) => _ = done.send(()),
                    }
                }
            };
            if let Err(e) = std::thread::Builder::new().name("crab-storage".into()).spawn(work) {
                eprintln!("storage: no thread to write with: {e}");
            }
            Mutex::new(tx)
        })
    }

    fn later(job: Job) {
        let _ = writer().lock().unwrap_or_else(|e| e.into_inner()).send(job);
    }

    /// Have `value` kept under `key`, or with `None` nothing, without waiting
    /// for the disk. They are done one after another, each whole or not at
    /// all.
    pub fn save_later(key: &str, value: Option<String>) {
        let Some(path) = key_path(key) else { return };
        later(match value {
            Some(value) => Job::Write(path, value),
            None => Job::Remove(path),
        });
    }

    /// Have the file at `path` deleted, once all that was asked for before is
    /// done.
    pub fn delete_later(path: PathBuf) {
        later(Job::Remove(path));
    }

    /// Wait until all that was asked for is done.
    #[cfg(test)]
    pub fn settle() {
        let (tx, rx) = channel();
        later(Job::Tell(tx));
        rx.recv().unwrap();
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

    /// A browser's store is written at once, and has no files.
    pub fn save_later(key: &str, value: Option<String>) {
        match value {
            Some(value) => _ = save(key, &value),
            None => remove(key),
        }
    }

    pub fn delete_later(_: std::path::PathBuf) {}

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
#[cfg(all(test, not(target_arch = "wasm32")))]
pub use imp::settle;
#[cfg(not(target_arch = "wasm32"))]
pub use imp::{games, keep_apart, keep_bad, write_whole};
pub use imp::{delete_later, load, remove, save, save_later};

/// The JSON kept under `key`. What is there and doesn't parse is copied to
/// `<key>.bad`: the next save replaces it.
pub fn load_json<T: serde::de::DeserializeOwned>(key: &str) -> Option<T> {
    let text = load(key)?;
    match serde_json::from_str(&text) {
        Ok(value) => Some(value),
        Err(e) => {
            eprintln!("storage: {key} is unreadable ({e}); kept as {key}.bad");
            save(&format!("{key}.bad"), &text);
            None
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    /// A file that doesn't parse was replaced by the next save, and what was
    /// in it was gone.
    #[test]
    fn what_does_not_parse_is_kept_aside() {
        save("history", "[1, 2");
        assert_eq!(load_json::<Vec<u32>>("history"), None);
        save("history", "[3]");
        assert_eq!(load_json::<Vec<u32>>("history"), Some(vec![3]));
        assert_eq!(load("history.bad").as_deref(), Some("[1, 2"));
    }
}
