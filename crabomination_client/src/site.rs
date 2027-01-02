//! Asking a site that lets programs read it, on a thread: a browser has no way to.

use std::time::Duration;

/// What is at `url`, if it is no more than `most` bytes: most sites answer with JSON.
pub(crate) fn ask(url: &str, most: u64) -> Result<Vec<u8>, ureq::Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(url.starts_with("https:"))
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let answer = agent
        .get(url)
        .header("User-Agent", concat!("Crabomination/", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/json")
        .call()?;
    answer.into_body().into_with_config().limit(most).read_to_vec()
}

/// Why a site called `name` had no answer, for the player.
pub(crate) fn why_not(name: &str, e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(429 | 500..) => format!("{name} is busy. Try again in a while."),
        e => format!("{name} can't be reached: {e}."),
    }
}
