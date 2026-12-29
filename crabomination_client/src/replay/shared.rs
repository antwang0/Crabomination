//! Replays as files to give away, and to open: `.crabreplay`.
//!
//! One you share goes in your Downloads folder, which is where most programs
//! put one that somebody sends you too, and History lists the ones there. One
//! from anywhere else can be dropped on the window, or the game started with
//! it. A browser has neither.

#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crabomination::server::film::SHARED;

/// As many as History lists.
const LISTED: usize = 30;

pub fn is_one(file: &Path) -> bool {
    file.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.ends_with(SHARED))
}

#[cfg(not(target_arch = "wasm32"))]
fn folder() -> PathBuf {
    // A test has a folder of its own for everything.
    #[cfg(test)]
    return crate::storage::games().unwrap_or_default().join("downloads");
    #[cfg(not(test))]
    dirs::download_dir().filter(|dir| dir.is_dir()).unwrap_or_else(|| crate::install::data_dir().join("replays"))
}
#[cfg(target_arch = "wasm32")]
fn folder() -> PathBuf {
    PathBuf::new()
}

/// "your Downloads folder", or which one it is on a system without.
pub fn folder_in_words() -> String {
    #[cfg(not(target_arch = "wasm32"))]
    if dirs::download_dir().is_none_or(|downloads| downloads != folder()) {
        return format!("the folder {}", folder().display());
    }
    "your Downloads folder".into()
}

/// Where to write the replay called `title`: nothing is there yet.
pub fn new_file(title: &str) -> PathBuf {
    let folder = folder();
    let _ = std::fs::create_dir_all(&folder);
    let name = file_name(title);
    (1..)
        .map(|n| folder.join(if n == 1 { format!("{name}{SHARED}") } else { format!("{name} ({n}){SHARED}") }))
        .find(|file| !file.exists())
        .unwrap_or_default()
}

/// `title` as far as every system takes it for the name of a file.
fn file_name(title: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || " -_,()'".contains(c);
    let name: String = title.chars().map(|c| if plain(c) { c } else { ' ' }).take(90).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ",");
    if name.is_empty() { "Replay".into() } else { name }
}

/// The replays in the Downloads folder, the newest first: the file, and what it
/// is called.
pub fn there() -> Vec<(PathBuf, String)> {
    let Ok(files) = std::fs::read_dir(folder()) else { return vec![] };
    let mut found: Vec<(PathBuf, SystemTime)> = files
        .filter_map(|file| file.ok())
        .filter(|file| is_one(&file.path()))
        .filter_map(|file| Some((file.path(), file.metadata().and_then(|m| m.modified()).ok()?)))
        .collect();
    found.sort_by_key(|(_, written)| std::cmp::Reverse(*written));
    let called = |file: &Path| file.file_name().unwrap_or_default().to_string_lossy().trim_end_matches(SHARED).to_string();
    found.into_iter().take(LISTED).map(|(file, _)| (file.clone(), called(&file))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_replay_gets_a_name_of_its_own() {
        assert_eq!(file_name("Modern vs Bot 1: Burn/Red?, 9 turns"), "Modern vs Bot 1 Burn Red, 9 turns");
        assert_eq!(file_name("../../etc"), "etc");
        assert_eq!(file_name("???"), "Replay");
        let first = new_file("Cube vs Ann");
        std::fs::write(&first, "").unwrap();
        let second = new_file("Cube vs Ann");
        assert!(second.ends_with(format!("Cube vs Ann (2){SHARED}")), "{second:?}");
        assert_eq!(there(), [(first.clone(), "Cube vs Ann".to_string())]);
        std::fs::remove_file(first).unwrap();
    }
}
