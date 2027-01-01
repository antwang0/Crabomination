//! The versions of a deck: every save of one of "Your Decks" (`crate::saved_decks`) is
//! kept beside it, `<config>/crabomination/deck_versions/<name>.json`, or in the browser's
//! storage. The deck builder shows them (`deck_builder::versions`): what changed, how
//! each has done, and the way back.
//!
//! How a version has done is in the match history, which knows a list by its cards
//! ([`print_of`]): a deck that is renamed, or has the cards of an older version again,
//! keeps the matches played with them.

use serde::{Deserialize, Serialize};

use crate::saved_decks::{self, Shelf, card_key};
use crate::systems::match_history::now_secs;

pub(crate) const VERSIONS: &str = "deck_versions";

/// So many are kept: nobody gets there by saving.
const KEPT: usize = 1000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Version {
    /// When it was saved, in seconds since 1970; 0 for one that was there before its
    /// versions were kept.
    pub(crate) saved: u64,
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) tested: Option<Tested>,
}

/// How bots did with it (`deck_builder::trial`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Tested {
    pub(crate) won: u32,
    pub(crate) of: u32,
    /// At tables of so many.
    pub(crate) seats: usize,
}

/// The cards of a list, and which board each is on, as a number: the same for the same
/// cards however they are written down.
pub(crate) fn print_of(text: &str) -> u64 {
    // FNV-1a: it is written down, and has to be the same another day.
    let mut print = 0xcbf2_9ce4_8422_2325u64;
    for (board, name) in card_key(text) {
        for byte in [board as u8].into_iter().chain(name.bytes()).chain([0]) {
            print = (print ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    print
}

/// The list of the saved deck called `name`, if all of those `cards` are of it.
pub(crate) fn of_deal<'a>(name: &str, mut cards: impl Iterator<Item = &'a str>) -> Option<u64> {
    let saved = saved_decks::find(name)?;
    let key = card_key(&saved.text);
    cards.all(|card| key.iter().any(|(_, name)| *name == card)).then(|| print_of(&saved.text))
}

/// Every version of the saved deck called `name`, the first one first.
pub(crate) fn of(name: &str) -> Vec<Version> {
    saved_decks::find(name).map(|deck| up_to(name, &deck.text)).unwrap_or_default()
}

/// Those that are kept, and the deck as it was last if that isn't one: it was changed by
/// hand, or is from before there were versions.
fn up_to(name: &str, last: &str) -> Vec<Version> {
    let mut versions = kept(name);
    if versions.last().is_none_or(|version| print_of(&version.text) != print_of(last)) {
        versions.push(Version { text: last.into(), ..Version::default() });
    }
    versions
}

fn kept(name: &str) -> Vec<Version> {
    let Some(kept) = Shelf::open(VERSIONS).and_then(|shelf| shelf.get(name)) else { return Vec::new() };
    serde_json::from_str(&kept).unwrap_or_else(|why| {
        bevy::log::warn!("the versions of {name} can't be read: {why}");
        Vec::new()
    })
}

fn write(name: &str, versions: &[Version]) {
    let written = serde_json::to_string(versions).map_err(std::io::Error::other);
    let Some(shelf) = Shelf::open(VERSIONS) else { return };
    // The deck itself is saved.
    if let Err(why) = written.and_then(|text| shelf.write(name, &text)) {
        bevy::log::warn!("the versions of {name} can't be kept: {why}");
    }
}

/// A new deck is saved as `name`.
pub(crate) fn begin(name: &str, text: &str) {
    write(name, &[Version { saved: now_secs(), text: text.into(), tested: None }]);
}

/// The deck called `name`, which was `before` until now, is saved as `text`.
pub(crate) fn add(name: &str, before: &str, text: &str) {
    let mut versions = up_to(name, before);
    match versions.last_mut() {
        // Written in another order it is the same one.
        Some(last) if print_of(&last.text) == print_of(text) => last.text = text.into(),
        _ => versions.push(Version { saved: now_secs(), text: text.into(), tested: None }),
    }
    versions.drain(..versions.len().saturating_sub(KEPT));
    write(name, &versions);
}

pub(crate) fn rename(from: &str, to: &str) {
    // There are none of one that was never saved since they are kept.
    if let Some(shelf) = Shelf::open(VERSIONS).filter(|shelf| shelf.get(from).is_some()) {
        _ = shelf.rename(from, to);
    }
}

pub(crate) fn remove(name: &str) {
    if let Some(shelf) = Shelf::open(VERSIONS).filter(|shelf| shelf.get(name).is_some()) {
        _ = shelf.remove(name);
    }
}

/// Bots played the deck `name` as it is in `text`. They don't in a browser.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn tested(name: &str, text: &str, how: Tested) {
    let mut versions = of(name);
    let print = print_of(text);
    let Some(version) = versions.iter_mut().rev().find(|version| print_of(&version.text) == print) else { return };
    // What more games tell stays.
    if version.tested.is_none_or(|was| was.seats != how.seats || was.of <= how.of) {
        version.tested = Some(how);
        write(name, &versions);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saved_decks::{TestShelf, delete, find, save, save_as};

    fn texts(name: &str) -> Vec<String> {
        of(name).into_iter().map(|version| version.text).collect()
    }

    /// Every save with other cards is another version, under whatever name the deck has,
    /// and they go with it.
    #[test]
    fn every_save_is_kept() {
        let _shelf = TestShelf::take();
        save_as("Burn", "4 Shock\n", None).unwrap();
        save_as("Burn", "4 Lightning Bolt\n", Some("Burn")).unwrap();
        // The same cards, put another way.
        save_as("Burn", "3 Lightning Bolt\n1 Lightning Bolt\n", Some("Burn")).unwrap();
        assert_eq!(texts("Burn"), ["4 Shock\n", "3 Lightning Bolt\n1 Lightning Bolt\n"]);
        assert!(of("Burn").iter().all(|version| version.saved > 0));
        // And then the first again.
        save_as("Red", "4 Shock\n", Some("Burn")).unwrap();
        assert_eq!((texts("Red").len(), texts("Burn").len()), (3, 0));
        // Another deck by the old name has its own.
        assert_eq!(save("20 Mountain\n4 Shock\n", None).unwrap(), "Shock deck");
        save_as("Burn", "4 Lava Spike\n", None).unwrap();
        assert_eq!((texts("Burn").len(), texts("Shock deck").len()), (1, 1));
        delete(&find("Red").unwrap()).unwrap();
        assert!(texts("Red").is_empty());
    }

    /// A deck from before versions were kept, or one changed by hand in between, has what
    /// it was as a version too.
    #[test]
    fn what_was_there_before_is_a_version() {
        let _shelf = TestShelf::take();
        Shelf::open("decks").unwrap().write("Old", "4 Shock\n").unwrap();
        assert_eq!(texts("Old"), ["4 Shock\n"]);
        save_as("Old", "4 Lightning Bolt\n", Some("Old")).unwrap();
        assert_eq!(of("Old").iter().map(|version| version.saved > 0).collect::<Vec<_>>(), [false, true]);
        Shelf::open("decks").unwrap().write("Old", "4 Lava Spike\n").unwrap();
        save_as("Old", "4 Rift Bolt\n", Some("Old")).unwrap();
        assert_eq!(texts("Old"), ["4 Shock\n", "4 Lightning Bolt\n", "4 Lava Spike\n", "4 Rift Bolt\n"]);
    }

    /// The matches of a list are known by its cards, and a test by bots goes to the version
    /// they had.
    #[test]
    fn a_list_is_known_by_its_cards() {
        let _shelf = TestShelf::take();
        assert_eq!(print_of("4 Shock\n20 Mountain\n"), print_of("Deck\n20 Mountain\n4 Shock\n"));
        assert_ne!(print_of("4 Shock\n"), print_of("3 Shock\n"));
        assert_ne!(print_of("4 Shock\n\nSideboard\n1 Lava Spike\n"), print_of("4 Shock\n1 Lava Spike\n"));
        save_as("Burn", "4 Shock\n20 Mountain\n", None).unwrap();
        let now = Some(print_of("4 Shock\n20 Mountain\n"));
        assert_eq!(of_deal("Burn", ["Mountain", "Shock", "Shock"].into_iter()), now);
        assert_eq!(of_deal("Burn", ["Mountain", "Lava Spike"].into_iter()), None, "another deck of that name");

        save_as("Burn", "4 Shock\n21 Mountain\n", Some("Burn")).unwrap();
        let how = |won, of| Tested { won, of, seats: 2 };
        tested("Burn", "4 Shock\n20 Mountain\n", how(30, 60));
        tested("Burn", "4 Shock\n20 Mountain\n", how(3, 5));
        tested("Burn", "1 Shock\n", how(1, 1));
        assert_eq!(of("Burn").iter().map(|version| version.tested).collect::<Vec<_>>(), [Some(how(30, 60)), None]);
    }
}
