//! A decklist on its way into the game: the text that is pasted or typed, or, if that
//! is a link to a deck on a site that lets programs read it, the list from there.
//!
//! That is Archidekt, whose own page asks the same address for a deck
//! (`/api/decks/<id>/`) and whose makers don't mind others doing so. It isn't a
//! promise: the answer may look different one day, so whatever isn't understood is
//! said to be that, and the list can always be copied and pasted instead. That is also
//! what a link to any other site gets for an answer. Moxfield and most others have no
//! such address, or don't want it used.

use bevy::clipboard::ClipboardRead;

/// What [`Incoming::poll`] has to say.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Got {
    /// It takes a moment; to be shown meanwhile.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Soon(String),
    List(String),
    /// Why there is none.
    Not(String),
}

/// Asked for with a click, and here some frames later.
pub(crate) enum Incoming {
    Clipboard(ClipboardRead),
    /// Typed, or dropped.
    Text(String),
    #[cfg(not(target_arch = "wasm32"))]
    Archidekt(std::sync::Mutex<std::sync::mpsc::Receiver<Result<String, String>>>),
}

impl Incoming {
    /// What there is to say now, if anything. After a [`Got::List`] or [`Got::Not`]
    /// that is all.
    pub(crate) fn poll(&mut self) -> Option<Got> {
        let text = match self {
            Incoming::Clipboard(read) => match read.poll_result()? {
                Ok(text) if !text.trim().is_empty() => text,
                _ => return Some(Got::Not("The clipboard has no text. Copy a decklist first.".into())),
            },
            Incoming::Text(text) => std::mem::take(text),
            #[cfg(not(target_arch = "wasm32"))]
            Incoming::Archidekt(answer) => {
                use std::sync::mpsc::TryRecvError;
                let answer = answer.get_mut().unwrap_or_else(|e| e.into_inner()).try_recv();
                return match answer {
                    Ok(Ok(list)) => Some(Got::List(list)),
                    Ok(Err(why)) => Some(Got::Not(why)),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => Some(Got::Not("Archidekt didn't answer.".into())),
                };
            }
        };
        Some(match link_in(&text) {
            None => Got::List(text),
            Some(Err(why)) => Got::Not(why),
            Some(Ok(deck)) => self.fetch(deck),
        })
    }

    #[cfg(target_arch = "wasm32")]
    fn fetch(&mut self, _deck: u64) -> Got {
        Got::Not("The browser version can't open links. Copy the list itself, and paste that.".into())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fetch(&mut self, deck: u64) -> Got {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(archidekt::list("https://archidekt.com", deck)));
        *self = Incoming::Archidekt(std::sync::Mutex::new(rx));
        Got::Soon("Getting the deck from Archidekt…".into())
    }
}

/// Whether `text` is a link and nothing else.
pub(crate) fn is_link(text: &str) -> bool {
    link_in(text).is_some()
}

/// Sites that keep decks.
const SITES: [(&str, &str); 11] = [
    ("moxfield.com", "Moxfield"),
    ("tappedout.net", "TappedOut"),
    ("mtggoldfish.com", "MTGGoldfish"),
    ("deckstats.net", "Deckstats"),
    ("aetherhub.com", "AetherHub"),
    ("manabox.app", "ManaBox"),
    ("scryfall.com", "Scryfall"),
    ("mtgtop8.com", "MTGTop8"),
    ("edhrec.com", "EDHREC"),
    ("topdecked.com", "TopDecked"),
    ("melee.gg", "Melee"),
];

/// If `text` is a link: the number of a deck at Archidekt, or why it can't be opened.
fn link_in(text: &str) -> Option<Result<u64, String>> {
    let text = text.trim();
    let bare = text.strip_prefix("https://").or_else(|| text.strip_prefix("http://"));
    let rest = bare.unwrap_or(text);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let site = SITES.iter().find(|(domain, _)| *domain == host).map(|(_, name)| *name);
    let ours = host == "archidekt.com";
    if text.contains(char::is_whitespace) || (bare.is_none() && !ours && site.is_none()) {
        return None;
    }
    let instead = "copy the deck as text there, and paste that";
    if ours {
        let path = path.strip_prefix("api/").unwrap_or(path);
        let number = path.strip_prefix("decks/").map(|id| id.split(|ch: char| !ch.is_ascii_digit()).next());
        let number = number.flatten().and_then(|id| id.parse().ok());
        return Some(number.ok_or_else(|| {
            "That is a link to Archidekt, but not to a deck. Open the deck there, and copy the address of its page.".into()
        }));
    }
    Some(Err(match site {
        Some(site) => format!("The game can't open links to {site}. Instead, {instead}."),
        None => format!("The game can open links to decks on Archidekt. For any other site, {instead}."),
    }))
}

#[cfg(not(target_arch = "wasm32"))]
mod archidekt {
    use std::collections::HashSet;
    use std::fmt::Write;
    use std::time::Duration;

    use serde::Deserialize;

    /// The most an answer takes. A deck of a hundred cards, with all there is to know
    /// of each, is about a tenth of it.
    const MAX_BYTES: u64 = 8 << 20;

    // In a deck from before there was such a thing, or that nobody has changed since,
    // much of this is `null`.

    #[derive(Deserialize)]
    struct Deck {
        name: Option<String>,
        categories: Option<Vec<Category>>,
        cards: Vec<Entry>,
    }

    /// A pile the deck is sorted into.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Category {
        name: String,
        included_in_deck: Option<bool>,
        /// The commander's, as whoever built the deck may call it.
        is_premier: Option<bool>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Entry {
        quantity: u32,
        /// The first is the one that counts.
        categories: Option<Vec<String>>,
        companion: Option<bool>,
        deleted_at: Option<String>,
        card: Card,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Card {
        oracle_card: Oracle,
    }

    #[derive(Deserialize)]
    struct Oracle {
        name: String,
    }

    /// Deck `id` of the site at `base`, as a decklist, or why there is none.
    pub(super) fn list(base: &str, id: u64) -> Result<String, String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(base.starts_with("https:"))
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .into();
        let asked = agent
            .get(format!("{base}/api/decks/{id}/"))
            .header("User-Agent", concat!("Crabomination/", env!("CARGO_PKG_VERSION")))
            .header("Accept", "application/json")
            .call();
        let answer = asked.map_err(|e| match e {
            ureq::Error::StatusCode(401 | 403 | 404) => {
                "Archidekt has no such deck, or it is private. Its owner can make it public there.".into()
            }
            ureq::Error::StatusCode(429 | 500..) => "Archidekt is busy. Try again in a while.".into(),
            e => format!("Archidekt can't be reached: {e}."),
        })?;
        let read = answer.into_body().into_with_config().limit(MAX_BYTES).read_to_vec();
        let json = read.map_err(|e| format!("The deck didn't come through from Archidekt: {e}."))?;
        read_deck(&json).ok_or_else(|| {
            "Archidekt's answer isn't one this version of the game can read. Copy the deck as text there, and paste \
             that."
                .into()
        })
    }

    /// The decklist in one of Archidekt's answers.
    pub(super) fn read_deck(json: &[u8]) -> Option<String> {
        let deck: Deck = serde_json::from_slice(json).ok()?;
        let piles = deck.categories.unwrap_or_default();
        let named = |pick: fn(&Category) -> bool| -> HashSet<&str> {
            piles.iter().filter(|c| pick(c)).map(|c| c.name.as_str()).collect()
        };
        let (premier, left_out) = (named(|c| c.is_premier == Some(true)), named(|c| c.included_in_deck == Some(false)));
        let [mut commander, mut main, mut side] = [const { String::new() }; 3];
        for entry in deck.cards.iter().filter(|entry| entry.deleted_at.is_none() && entry.quantity > 0) {
            let pile = entry.categories.iter().flatten().next().map_or("", String::as_str);
            let part = if pile.eq_ignore_ascii_case("sideboard") || entry.companion == Some(true) {
                &mut side
            } else if premier.contains(pile) || pile.eq_ignore_ascii_case("commander") {
                &mut commander
            } else if left_out.contains(pile) || pile.eq_ignore_ascii_case("maybeboard") {
                continue;
            } else {
                &mut main
            };
            let _ = writeln!(part, "{} {}", entry.quantity, entry.card.oracle_card.name);
        }
        let mut list = String::new();
        let name = deck.name.unwrap_or_default();
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if !name.is_empty() {
            let _ = writeln!(list, "About\nName {name}\n");
        }
        for (title, part) in [("Commander", commander), ("Deck", main), ("Sideboard", side)] {
            if !part.is_empty() {
                let _ = writeln!(list, "{title}\n{part}");
            }
        }
        Some(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_told_from_a_list() {
        let deck = |link: &str| link_in(link).and_then(Result::ok);
        for link in [
            "https://archidekt.com/decks/123456/my_deck",
            "http://www.archidekt.com/decks/123456",
            " archidekt.com/decks/123456?view=text \n",
            "https://archidekt.com/api/decks/123456/",
        ] {
            assert_eq!(deck(link), Some(123456), "{link}");
        }
        for (link, says) in [
            ("https://moxfield.com/decks/abc", "Moxfield"),
            ("www.tappedout.net/mtg-decks/x/", "TappedOut"),
            ("https://archidekt.com/search/decks", "not to a deck"),
            ("https://example.com/deck.txt", "decks on Archidekt"),
        ] {
            let Some(Err(why)) = link_in(link) else { panic!("{link}") };
            assert!(why.contains(says), "{why}");
        }
        for list in ["4 Shock", "Shock", "4 Shock\nhttps://archidekt.com/decks/1", "", "Fire // Ice"] {
            assert_eq!(link_in(list), None, "{list}");
        }
    }

    /// Cards as Archidekt has them, with what matters here of what it says about them.
    #[cfg(not(target_arch = "wasm32"))]
    fn answer() -> Vec<u8> {
        let card = |quantity: u32, name: &str, categories: serde_json::Value| {
            serde_json::json!({
                "id": 1, "categories": categories, "companion": false, "quantity": quantity, "deletedAt": null,
                "modifier": "Normal", "label": ",#656565",
                "card": { "id": 2, "uid": "x", "edition": { "editioncode": "lea" }, "oracleCard": { "id": 3, "name": name } },
            })
        };
        let pile = |name: &str, deck: bool, premier: bool| {
            serde_json::json!({ "id": 4, "name": name, "includedInDeck": deck, "includedInPrice": deck, "isPremier": premier })
        };
        let mut gone = card(1, "Shock", serde_json::json!([]));
        gone["deletedAt"] = "2026-01-01T00:00:00Z".into();
        // As in decks from 2020.
        let mut old = card(30, "Forest", serde_json::json!(null));
        old["companion"] = serde_json::Value::Null;
        serde_json::to_vec(&serde_json::json!({
            "id": 7, "name": "Elves  of\nmine", "deckFormat": 3,
            "categories": [
                pile("The Boss", true, true), pile("Ramp", true, false), pile("Maybeboard", false, false),
                pile("Cut", false, false),
            ],
            "cards": [
                card(1, "Marwyn, the Nurturer", serde_json::json!(["The Boss", "Ramp"])),
                old,
                card(1, "Llanowar Elves", serde_json::json!(["Ramp", "Cut"])),
                card(1, "Lightning Bolt", serde_json::json!(["Maybeboard"])),
                card(1, "Counterspell", serde_json::json!(["Cut"])),
                card(2, "Naturalize", serde_json::json!(["Sideboard"])),
                gone,
            ],
        }))
        .unwrap()
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_deck_of_archidekts_is_read() {
        let list = archidekt::read_deck(&answer()).unwrap();
        assert_eq!(
            list,
            "About\nName Elves of mine\n\nCommander\n1 Marwyn, the Nurturer\n\nDeck\n30 Forest\n1 Llanowar Elves\n\n\
             Sideboard\n2 Naturalize\n\n"
        );
        let read = crabomination::decklist::parse_decklist(&list);
        assert_eq!((read.commanders.len(), read.main.len(), read.sideboard.len()), (1, 31, 2));
        assert!(read.unknown.is_empty());
        assert_eq!(crate::saved_decks::suggested_name(&list, None), "Elves of mine");
        assert_eq!(archidekt::read_deck(b"<html>"), None);
    }

    /// It is asked for by its number, and what goes wrong is said in words.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_deck_comes_from_the_site() {
        use std::io::{BufRead, BufReader, Write};
        let site = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", site.local_addr().unwrap());
        std::thread::spawn(move || {
            for at in site.incoming() {
                let Ok(mut at) = at else { return };
                let asked = BufReader::new(&at).lines().map_while(Result::ok).take_while(|l| !l.is_empty());
                let asked: Vec<_> = asked.collect();
                let (status, body) = match asked[0].split(' ').nth(1).unwrap() {
                    "/api/decks/7/" => ("200 OK", answer()),
                    "/api/decks/8/" => ("200 OK", b"{}".to_vec()),
                    "/api/decks/9/" => ("503 Busy", vec![]),
                    _ => ("404 Not Found", vec![]),
                };
                let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = at.write_all(&[head.into_bytes(), body].concat());
            }
        });
        assert!(archidekt::list(&base, 7).unwrap().contains("30 Forest"));
        for (id, says) in [(6, "private"), (8, "can read"), (9, "busy")] {
            let why = archidekt::list(&base, id).unwrap_err();
            assert!(why.contains(says), "{why}");
        }
    }

    #[test]
    fn what_is_typed_is_a_list_or_a_link() {
        let got = |text: &str| Incoming::Text(text.into()).poll();
        assert_eq!(got("4 Shock"), Some(Got::List("4 Shock".into())));
        assert!(matches!(got("https://moxfield.com/decks/x"), Some(Got::Not(_))));
        assert!(is_link("https://moxfield.com/decks/x") && !is_link("my-deck.txt"));
    }
}
