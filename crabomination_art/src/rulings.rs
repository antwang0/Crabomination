//! What Wizards' rules team has said about a card, from Scryfall, and kept on disk: it
//! seldom changes.

use serde::{Deserialize, Serialize};

/// One thing that was said.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ruling {
    /// Such as "2021-06-18".
    #[serde(rename = "published_at")]
    pub date: String,
    #[serde(rename = "comment")]
    pub text: String,
}

#[cfg(not(target_arch = "wasm32"))]
pub use looked_up::of;

#[cfg(not(target_arch = "wasm32"))]
mod looked_up {
    use super::*;
    use std::fs;
    use std::path::Path;
    use std::time::{SystemTime, UNIX_EPOCH};

    use crate::{LookupError, card_filename, scryfall_get_bytes, scryfall_lookup_name, urlenccode};

    /// After so many days they are asked for again.
    const KEEP_DAYS: u64 = 30;

    #[derive(Serialize, Deserialize)]
    struct Kept {
        /// When they were asked for, in days since 1970.
        day: u64,
        rulings: Vec<Ruling>,
    }

    fn today() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs() / 86_400)
    }

    /// The rulings about the card `name`, the newest first: none for one that Scryfall doesn't know.
    /// They are kept in `dir`. This waits for its turn at Scryfall. An error says why there is
    /// no answer, not even an old one.
    pub fn of(name: &str, dir: &Path) -> Result<Vec<Ruling>, String> {
        let file = dir.join(card_filename(name)).with_extension("json");
        let kept: Option<Kept> = fs::read(&file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
        if let Some(kept) = &kept
            && today().saturating_sub(kept.day) < KEEP_DAYS
        {
            return Ok(kept.rulings.clone());
        }
        let rulings = match (ask(scryfall_lookup_name(name)), kept) {
            (Ok(rulings), _) => rulings,
            (Err(LookupError::NotFound | LookupError::Unavailable), _) => Vec::new(),
            (Err(_), Some(kept)) => return Ok(kept.rulings),
            (Err(why), None) => return Err(why.to_string()),
        };
        let kept = Kept { day: today(), rulings };
        // Without it they are asked for again.
        let _ = fs::create_dir_all(dir).and_then(|()| fs::write(&file, serde_json::to_vec(&kept)?));
        Ok(kept.rulings)
    }

    fn ask(name: &str) -> Result<Vec<Ruling>, LookupError> {
        #[derive(Deserialize)]
        struct Card {
            id: String,
        }
        let card = scryfall_get_bytes(&format!("https://api.scryfall.com/cards/named?exact={}", urlenccode(name)))?;
        let card: Card = serde_json::from_slice(&card).map_err(|e| LookupError::Other(e.to_string()))?;
        let said = scryfall_get_bytes(&format!("https://api.scryfall.com/cards/{}/rulings", card.id))?;
        read(&said).map_err(|e| LookupError::Other(e.to_string()))
    }

    /// Of a list from Scryfall, what comes from Wizards.
    fn read(json: &[u8]) -> serde_json::Result<Vec<Ruling>> {
        #[derive(Deserialize)]
        struct Said {
            source: String,
            #[serde(flatten)]
            ruling: Ruling,
        }
        #[derive(Deserialize)]
        struct List {
            data: Vec<Said>,
        }
        let list: List = serde_json::from_slice(json)?;
        let mut rulings: Vec<Ruling> = list.data.into_iter().filter(|s| s.source == "wotc").map(|s| s.ruling).collect();
        rulings.sort_by(|a, b| b.date.cmp(&a.date));
        Ok(rulings)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn those_of_wizards_are_read_and_kept() {
            let json = br#"{"object":"list","has_more":false,"data":[
                {"object":"ruling","oracle_id":"x","source":"wotc","published_at":"2004-10-04","comment":"An old one."},
                {"object":"ruling","oracle_id":"x","source":"scryfall","published_at":"2020-01-01","comment":"A note."},
                {"object":"ruling","oracle_id":"x","source":"wotc","published_at":"2021-06-18","comment":"A new one."}]}"#;
            let rulings = read(json).unwrap();
            let ruling = |date: &str, text: &str| Ruling { date: date.into(), text: text.into() };
            assert_eq!(rulings, [ruling("2021-06-18", "A new one."), ruling("2004-10-04", "An old one.")]);

            let dir = std::env::temp_dir().join(format!("crab-rulings-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            let kept = Kept { day: today(), rulings: rulings.clone() };
            fs::write(dir.join(card_filename("Fire // Ice")).with_extension("json"), serde_json::to_vec(&kept).unwrap()).unwrap();
            assert_eq!(of("Fire // Ice", &dir).unwrap(), rulings, "without asking");
            fs::remove_dir_all(&dir).unwrap();
        }
    }
}
