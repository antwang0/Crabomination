//! A downloaded game says when a newer version is out.
//!
//! It asks GitHub once per start, in the background, where the page of the
//! latest release is: the answer is a redirect to `.../releases/tag/v0.2.0`,
//! and nothing about the player goes along with the question. "Look for new
//! versions" in Settings turns it off. Nothing downloads by itself; the menu
//! offers the page.

#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use bevy::prelude::*;
use std::sync::{Arc, OnceLock};

#[cfg(not(target_arch = "wasm32"))]
use crate::install::{DOWNLOADED, VERSION};

/// Whoever opens this gets the newest version there is.
const RELEASES: &str = "https://github.com/antwang0/crabomination/releases/latest";

pub fn page() -> String {
    std::env::var("CRAB_RELEASES").unwrap_or_else(|_| RELEASES.to_string())
}

/// The version GitHub has, once it answered with one newer than this.
#[derive(Resource, Default, Clone)]
pub struct NewVersion(Arc<OnceLock<String>>);

impl NewVersion {
    /// The newer version, unless the player turned that one down.
    pub fn to_offer(&self, skipped: &str) -> Option<&str> {
        self.0.get().map(String::as_str).filter(|v| *v != skipped)
    }
}

#[cfg(target_arch = "wasm32")]
pub fn look(_found: Res<NewVersion>, _store: Res<crate::config::ConfigStore>) {}

#[cfg(not(target_arch = "wasm32"))]
pub fn look(found: Res<NewVersion>, store: Res<crate::config::ConfigStore>) {
    if !DOWNLOADED || !store.0.gameplay.look_for_updates {
        return;
    }
    let found = found.clone();
    std::thread::spawn(move || match latest(&page()) {
        Ok(Some(version)) if is_newer(&version, VERSION) => {
            let _ = found.0.set(version);
        }
        Ok(_) => {}
        // Offline, most likely. Not worth a word on screen.
        Err(e) => eprintln!("looking for a new version: {e}"),
    });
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
        found.0.set("0.2.0".to_string()).unwrap();
        assert_eq!(found.to_offer(""), Some("0.2.0"));
        assert_eq!(found.to_offer("0.2.0"), None);
        assert_eq!(found.to_offer("0.1.5"), Some("0.2.0"));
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
