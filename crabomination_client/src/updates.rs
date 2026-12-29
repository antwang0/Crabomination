//! A downloaded game says when a newer version is out, and gets it.
//!
//! It asks GitHub once per start, in the background, where the page of the
//! latest release is: the answer is a redirect to `.../releases/tag/v0.2.0`,
//! and nothing about the player goes along with the question. "Look for new
//! versions" in Settings turns it off. Nothing downloads by itself: the menu
//! offers it, and a press downloads the same file as the page has, tries the
//! program in it, and puts it where this one is ([`crate::install::Place`]).
//! The next start is the new version.

#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use bevy::prelude::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(not(target_arch = "wasm32"))]
use crate::install::{DOWNLOADED, Place, VERSION};

/// Whoever opens this gets the newest version there is.
const RELEASES: &str = "https://github.com/antwang0/crabomination/releases/latest";

/// `CRAB_RELEASES`: what stands in for GitHub in a trial (`packaging/try.py`).
pub fn page() -> String {
    std::env::var("CRAB_RELEASES").unwrap_or_else(|_| RELEASES.to_string())
}

/// How far the update is.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Step {
    #[default]
    Offered,
    /// So many percent of it are here.
    Loading(u8),
    /// It is being unpacked and tried.
    Trying,
    /// It is in place of the one that runs.
    Ready,
    /// Why not.
    Failed(String),
}

/// The version GitHub has, once it answered with one newer than this, and how
/// far getting it is.
#[derive(Resource, Default, Clone)]
pub struct NewVersion {
    found: Arc<OnceLock<String>>,
    step: Arc<Mutex<Step>>,
    /// A server that the player wanted on needs it.
    needed: Arc<AtomicBool>,
}

impl NewVersion {
    /// The newer version, unless the player turned that one down and can do
    /// without.
    pub fn to_offer(&self, skipped: &str) -> Option<&str> {
        self.found.get().map(String::as_str).filter(|v| *v != skipped || self.is_needed())
    }

    pub fn is_needed(&self) -> bool {
        self.needed.load(Ordering::Relaxed)
    }

    pub fn step(&self) -> Step {
        self.step.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    fn set(&self, step: Step) {
        *self.step.lock().unwrap_or_else(|p| p.into_inner()) = step;
    }

    /// The player can't do without a newer one: a server runs that.
    pub fn need(&self) {
        self.needed.store(true, Ordering::Relaxed);
        #[cfg(not(target_arch = "wasm32"))]
        if DOWNLOADED && self.found.get().is_none() {
            self.ask();
        }
    }

    /// The player turned it down.
    pub fn skip(&self) {
        self.needed.store(false, Ordering::Relaxed);
        self.set(Step::Offered);
    }

    /// Ask what the latest version is, in the background.
    #[cfg(not(target_arch = "wasm32"))]
    fn ask(&self) {
        let new = self.clone();
        std::thread::spawn(move || match latest(&page()) {
            Ok(Some(version)) if is_newer(&version, VERSION) => {
                let _ = new.found.set(version);
            }
            Ok(_) => {}
            // Offline, most likely. Not worth a word on screen.
            Err(e) => eprintln!("looking for a new version: {e}"),
        });
    }

    /// Download it and put it in place of this one, in the background.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn get(&self) {
        let Some(version) = self.found.get().cloned() else { return };
        {
            let mut step = self.step.lock().unwrap_or_else(|p| p.into_inner());
            if !matches!(*step, Step::Offered | Step::Failed(_)) {
                return;
            }
            *step = Step::Loading(0);
        }
        let new = self.clone();
        std::thread::spawn(move || {
            let done = replace(&version, |step| new.set(step));
            new.set(match done {
                Ok(()) => Step::Ready,
                Err(why) => {
                    eprintln!("update to {version}: {why}");
                    Step::Failed(why)
                }
            });
        });
    }
    #[cfg(target_arch = "wasm32")]
    pub fn get(&self) {}
}

#[cfg(target_arch = "wasm32")]
pub fn look(_found: Res<NewVersion>, _store: Res<crate::config::ConfigStore>) {}

#[cfg(not(target_arch = "wasm32"))]
pub fn look(found: Res<NewVersion>, store: Res<crate::config::ConfigStore>) {
    if !DOWNLOADED {
        return;
    }
    if let Ok(place) = Place::here() {
        // The version before this one, if it has just made way.
        std::thread::spawn(move || place.clean_up());
    }
    if store.0.gameplay.look_for_updates {
        found.ask();
    }
}

/// Download `version` and put it in place of this program. `at`: what is being
/// done.
#[cfg(not(target_arch = "wasm32"))]
fn replace(version: &str, at: impl Fn(Step)) -> Result<(), String> {
    let url = file_url(&page(), version);
    Place::here()?.update(|file| download(&url, file, |part| at(Step::Loading(part))), || at(Step::Trying))
}

/// `--update`: get the newest version now, for someone at a terminal. What came
/// of it.
#[cfg(not(target_arch = "wasm32"))]
pub fn from_terminal() -> Result<String, String> {
    if !DOWNLOADED {
        return Err("This one was built from the source, and is updated there.".into());
    }
    match latest(&page()).map_err(|e| format!("Can't ask for the newest version: {e}"))? {
        Some(version) if is_newer(&version, VERSION) => {
            println!("Getting version {version}…");
            replace(&version, |_| {}).map_err(|why| format!("It couldn't be put in place: {why}."))?;
            Ok(format!("Version {version} is in place of {VERSION}."))
        }
        _ => Ok(format!("Version {VERSION} is the newest.")),
    }
}
#[cfg(target_arch = "wasm32")]
pub fn from_terminal() -> Result<String, String> {
    Err(String::new())
}

/// Where the download of `version` for this system is, if `page` leads to it.
#[cfg(not(target_arch = "wasm32"))]
fn file_url(page: &str, version: &str) -> String {
    let releases = page.trim_end_matches("/latest");
    format!("{releases}/download/v{version}/{}", crate::install::ARCHIVE)
}

/// Download `url` to `file`, and tell `part` how many percent of it are here.
#[cfg(not(target_arch = "wasm32"))]
fn download(url: &str, file: &std::path::Path, part: impl Fn(u8)) -> Result<(), String> {
    use std::io::{Read, Write};
    use std::time::Duration;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        // It is a program: from GitHub, and nobody between.
        .https_only(url.starts_with("https:"))
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .build()
        .into();
    let failed = |e: &dyn std::fmt::Display| format!("the download didn't work: {e}");
    let answer = agent.get(url).call().map_err(|e| failed(&e))?;
    let size: Option<u64> = answer.headers().get("content-length").and_then(|n| n.to_str().ok()?.parse().ok());
    let mut from = answer.into_body().into_reader();
    let mut to = std::fs::File::create(file).map_err(|e| failed(&e))?;
    let (mut buffer, mut had, mut told) = (vec![0; 1 << 16], 0u64, 0);
    loop {
        let n = from.read(&mut buffer).map_err(|e| failed(&e))?;
        if n == 0 {
            break;
        }
        to.write_all(&buffer[..n]).map_err(|e| failed(&e))?;
        had += n as u64;
        let now = size.map_or(0, |size| (had * 100 / size.max(1)).min(100) as u8);
        if now != told {
            told = now;
            part(now);
        }
    }
    match size {
        Some(size) if size != had => Err("the download was cut short".into()),
        _ => to.sync_all().map_err(|e| failed(&e)),
    }
}

/// The version of the release that `page` leads to, if there is one.
#[cfg(not(target_arch = "wasm32"))]
fn latest(page: &str) -> Result<Option<String>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(20)))
        .build()
        .into();
    let answer = agent.head(page).call().map_err(|e| e.to_string())?;
    let to = answer.headers().get("location").and_then(|to| to.to_str().ok());
    Ok(to.and_then(version_in).map(str::to_string))
}

/// `0.2.0` of `https://github.com/.../releases/tag/v0.2.0`. A repository
/// without releases answers `.../releases`.
fn version_in(url: &str) -> Option<&str> {
    let version = url.rsplit_once("/releases/tag/v")?.1;
    numbers(version).map(|_| version)
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|part| part.parse().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

fn is_newer(version: &str, than: &str) -> bool {
    numbers(version) > numbers(than)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_release_is_read_from_where_its_page_is() {
        for (url, version) in [
            ("https://github.com/a/b/releases/tag/v0.2.0", Some("0.2.0")),
            ("/a/b/releases/tag/v10.0.13", Some("10.0.13")),
            ("https://github.com/a/b/releases", None),
            ("https://github.com/a/b/releases/tag/nightly", None),
            ("https://github.com/a/b/releases/tag/v0.2", None),
            ("https://github.com/a/b/releases/tag/v0.2.0.1", None),
            ("https://github.com/a/b/releases/tag/v0.2.0-beta", None),
        ] {
            assert_eq!(version_in(url), version, "{url}");
        }
    }

    #[test]
    fn only_a_later_version_is_news() {
        for (version, than, newer) in [
            ("0.2.0", "0.1.9", true),
            ("0.10.0", "0.9.0", true),
            ("1.0.0", "0.99.99", true),
            ("0.1.0", "0.1.0", false),
            ("0.1.0", "0.2.0", false),
        ] {
            assert_eq!(is_newer(version, than), newer, "{version} after {than}");
        }
        // This build's own version has to be one that can be compared.
        assert!(numbers(VERSION).is_some());
    }

    #[test]
    fn a_version_turned_down_is_not_offered_again() {
        let found = NewVersion::default();
        assert_eq!(found.to_offer(""), None);
        found.found.set("0.2.0".to_string()).unwrap();
        assert_eq!(found.to_offer(""), Some("0.2.0"));
        assert_eq!(found.to_offer("0.2.0"), None);
        assert_eq!(found.to_offer("0.1.5"), Some("0.2.0"));
        found.need();
        assert_eq!(found.to_offer("0.2.0"), Some("0.2.0"), "a server they want on runs it");
        found.skip();
        assert_eq!(found.to_offer("0.2.0"), None);
    }

    #[test]
    fn the_download_is_beside_the_page_of_its_version() {
        let url = file_url(RELEASES, "0.2.0");
        let start = "https://github.com/antwang0/crabomination/releases/download/v0.2.0/crabomination-";
        assert!(url.starts_with(start) && !url.ends_with('/'), "{url}");
    }

    /// The whole file, or a reason why not.
    #[test]
    fn a_download_is_whole_or_it_failed() {
        use std::io::{Read, Write};
        let sent: Vec<u8> = (0..300_000u32).map(|i| i as u8).collect();
        let ask = |says: usize, sends: usize| {
            let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/file", server.local_addr().unwrap());
            let body = sent[..sends].to_vec();
            std::thread::spawn(move || {
                let (mut stream, _) = server.accept().unwrap();
                let _ = stream.read(&mut [0; 2048]).unwrap();
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {says}\r\nConnection: close\r\n\r\n");
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(&body).unwrap();
            });
            let file = std::env::temp_dir().join(format!("crab-download-{}-{sends}", std::process::id()));
            let parts = Mutex::new(vec![]);
            let done = download(&url, &file, |part| parts.lock().unwrap().push(part));
            let got = std::fs::read(&file).unwrap_or_default();
            let _ = std::fs::remove_file(&file);
            (done, got, parts.into_inner().unwrap())
        };
        let (done, got, parts) = ask(sent.len(), sent.len());
        assert_eq!((done, got == sent, parts.last()), (Ok(()), true, Some(&100)));
        assert!(parts.is_sorted());
        assert!(ask(sent.len(), 200_000).0.unwrap_err().contains("download"), "cut short");
    }

    /// Asks a server standing in for GitHub, over a real connection.
    #[test]
    fn the_answer_is_a_redirect_that_isnt_followed() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let page = format!("http://{}/a/b/releases/latest", server.local_addr().unwrap());
        let asked = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut request = [0; 2048];
            let n = stream.read(&mut request).unwrap();
            stream
                .write_all(b"HTTP/1.1 302 Found\r\nLocation: https://github.com/a/b/releases/tag/v3.1.4\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .unwrap();
            String::from_utf8_lossy(&request[..n]).to_lowercase()
        });
        assert_eq!(latest(&page), Ok(Some("3.1.4".to_string())));
        let request = asked.join().unwrap();
        assert!(request.starts_with("head /a/b/releases/latest"), "{request}");
        assert!(!request.contains("crab") && !request.contains(VERSION), "says who asks: {request}");
    }
}
