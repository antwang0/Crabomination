//! Cards in another language than English: the picture of a printing in it, where there
//! is one, and the English one where there isn't.
//!
//! No file of Scryfall's that is small enough to load says which cards those are, so it
//! is asked for the ones that are wanted, as many at once as a search can name ([`question`],
//! [`answer`]). The browser build asks it the same way (`crabomination_client`'s
//! `scryfall`).

use super::{Images, Printing, scryfall_lookup_name, urlenccode};

/// What Scryfall calls each, and what the settings do.
pub const LANGUAGES: [(&str, &str); 11] = [
    ("en", "English"),
    ("de", "German"),
    ("fr", "French"),
    ("es", "Spanish"),
    ("it", "Italian"),
    ("pt", "Portuguese"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("ru", "Russian"),
    ("zhs", "Chinese (simplified)"),
    ("zht", "Chinese (traditional)"),
];

pub const ENGLISH: &str = "en";

/// One of [`LANGUAGES`] by what Scryfall calls it: English if it is none.
pub fn language(code: &str) -> (&'static str, &'static str) {
    LANGUAGES.into_iter().find(|(c, _)| *c == code).unwrap_or(LANGUAGES[0])
}

/// The one after it, from the last the first.
pub fn next(code: &str) -> &'static str {
    let at = LANGUAGES.iter().position(|(c, _)| *c == code).unwrap_or(0);
    LANGUAGES[(at + 1) % LANGUAGES.len()].0
}

/// Scryfall reads this much of a search and no more.
const LONGEST: usize = 1000;

/// Left out: sets whose frames can't be read at a table, as `scripts/full_art.py`
/// has them.
const UNREADABLE: &str = "-set:mp2 -set:otp -set:slz";

/// Whether a search can name it.
fn can_be_asked(name: &str) -> bool {
    !name.contains('"')
}

/// How many of `names` one [`question`] has room for, the first at least.
pub fn that_fit(names: &[&str]) -> usize {
    let mut room = LONGEST - 140;
    let fits = |name: &&&str| {
        let takes = scryfall_lookup_name(name).chars().count() + 7;
        let fits = room >= takes;
        room = room.saturating_sub(takes);
        fits
    };
    names.iter().take_while(fits).count().max(1)
}

/// The address that says where the pictures of the cards `names` are in `language`: of
/// their full art printings, or of any. `None` if there is nothing to ask.
pub fn question(language: &str, full_art: bool, names: &[&str]) -> Option<String> {
    let names: Vec<String> =
        names.iter().filter(|name| can_be_asked(name)).map(|name| format!("!\"{}\"", scryfall_lookup_name(name))).collect();
    if names.is_empty() {
        return None;
    }
    let kind = if full_art { " (is:full or border:borderless) -is:ub" } else { "" };
    // One printing a card, Magic's own before one of another world.
    let query = format!("lang:{language} game:paper prefer:notub {UNREADABLE}{kind} ({})", names.join(" or "));
    Some(format!("https://api.scryfall.com/cards/search?unique=cards&order=name&q={}", urlenccode(&query)))
}

/// The pictures of a card's sides.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sides {
    pub front: Option<String>,
    pub back: Option<String>,
}

/// What came back for a [`question`], for each of its `names`: nothing for one that isn't
/// printed in the language, or only in another world than Magic's own though the card
/// belongs to both.
pub fn answer(json: &[u8], names: &[&str]) -> Result<Vec<Option<Sides>>, String> {
    #[derive(serde::Deserialize)]
    struct Found {
        data: Vec<Printing>,
    }
    let found: Found = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    // By each of its names: of the card itself before a card that has it as its other half.
    let mut by_name: std::collections::HashMap<String, (bool, Images)> = Default::default();
    for printing in found.data {
        if matches!(printing.image_status.as_str(), "missing" | "placeholder") || printing.textless {
            continue;
        }
        let (whole, sides) =
            (printing.name.to_lowercase(), printing.card_faces.iter().map(|f| f.name.to_lowercase()).collect::<Vec<_>>());
        let images = printing.images();
        if images.crossover {
            continue;
        }
        for (i, name) in std::iter::once(whole).chain(sides).enumerate() {
            let other_half = i > 1;
            let had = by_name.get(&name).is_some_and(|(half, _)| *half <= other_half);
            if !had {
                by_name.insert(name, (other_half, images.clone()));
            }
        }
    }
    let sides = |name: &&str| {
        let (_, images) = by_name.get(&scryfall_lookup_name(name).to_lowercase())?;
        let side = |i: usize| images.faces.get(i).cloned().flatten();
        Some(Sides { front: images.whole.clone().or_else(|| side(0)), back: side(1) })
    };
    Ok(names.iter().map(sides).collect())
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) use native::{find, shown, speak};

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::super::full_art::{Look, look};
    use super::super::{CardImage, LookupError, TokenArtFace, find_token, scryfall_get_bytes, scryfall_lookup_name};
    use super::{ENGLISH, LANGUAGES, Sides, answer, question, that_fit};

    /// The language of the pictures, in [`LANGUAGES`].
    static SPOKEN: AtomicUsize = AtomicUsize::new(0);

    pub(in super::super) fn shown() -> &'static str {
        LANGUAGES[SPOKEN.load(Ordering::Relaxed)].0
    }

    /// Whether that changes with `code`.
    pub(in super::super) fn speak(code: &str) -> bool {
        let at = LANGUAGES.iter().position(|(c, _)| *c == code).unwrap_or(0);
        SPOKEN.swap(at, Ordering::Relaxed) != at
    }

    /// What Scryfall has said, of pictures that look like this.
    #[derive(Default)]
    struct Known {
        look: Option<Look>,
        cards: HashMap<&'static str, Option<Sides>>,
    }

    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

    /// Where the picture of `spec` is in the language that is shown. `None` in English, and
    /// for what isn't printed in it. A question is about as many of `others` as it has room
    /// for: the next to be asked for.
    pub(in super::super) fn find<'a>(
        spec: &CardImage,
        others: &dyn Fn() -> Vec<&'a CardImage>,
    ) -> Result<Option<(String, Option<TokenArtFace>)>, LookupError> {
        let look = look();
        if look.language == ENGLISH {
            return Ok(None);
        }
        let name = |spec: &CardImage| match spec {
            CardImage::Token { .. } => None,
            CardImage::Front(name) | CardImage::MdfcBack { front: name, .. } => Some(scryfall_lookup_name(name)),
        };
        let Some(wanted) = name(spec) else {
            let CardImage::Token { name } = spec else { return Ok(None) };
            return match find_token(name, Some(look.language)) {
                Ok((url, face)) => Ok(Some((url, Some(face)))),
                Err(LookupError::NotFound | LookupError::Unavailable) => Ok(None),
                Err(e) => Err(e),
            };
        };
        // Whoever else wants to know waits here, and then most likely finds it.
        let mut known = KNOWN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let known = known.get_or_insert_default();
        if known.look != Some(look) {
            *known = Known { look: Some(look), cards: HashMap::new() };
        }
        if !known.cards.contains_key(wanted) {
            let mut names = vec![wanted];
            for other in others().into_iter().filter_map(name) {
                if !known.cards.contains_key(other) && !names.contains(&other) {
                    names.push(other);
                }
            }
            names.truncate(that_fit(&names));
            let mut found = vec![None; names.len()];
            if look.full {
                fill(&mut found, ask(look.language, true, &names)?);
            }
            fill(&mut found, ask(look.language, false, &names)?);
            known.cards.extend(names.into_iter().zip(found));
        }
        let sides = known.cards.get(wanted).cloned().flatten();
        let url = sides.and_then(|sides| if matches!(spec, CardImage::MdfcBack { .. }) { sides.back } else { sides.front });
        Ok(url.map(|url| (url, None)))
    }

    fn fill(found: &mut [Option<Sides>], more: Vec<Option<Sides>>) {
        for (have, more) in found.iter_mut().zip(more) {
            if have.is_none() {
                *have = more;
            }
        }
    }

    fn ask(language: &str, full_art: bool, names: &[&str]) -> Result<Vec<Option<Sides>>, LookupError> {
        let Some(question) = question(language, full_art, names) else { return Ok(vec![None; names.len()]) };
        match scryfall_get_bytes(&question) {
            Ok(json) => answer(&json, names).map_err(LookupError::Other),
            Err(LookupError::NotFound | LookupError::Unavailable) => Ok(vec![None; names.len()]),
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_names_as_many_cards_as_scryfall_reads() {
        let names = vec!["Our Market Research Shows"; 60];
        let fit = that_fit(&names);
        assert!((20..40).contains(&fit), "{fit}");
        let query = |names: &[&str]| question("zhs", true, names).unwrap().split_once("&q=").unwrap().1.to_string();
        // A sign is written as three.
        let long = |encoded: String| encoded.split('%').count() + encoded.len() - 3 * (encoded.split('%').count() - 1);
        assert!(long(query(&names[..fit])) < LONGEST);
        assert_eq!(that_fit(&["x".repeat(2000).as_str(), "y"]), 1);
        // The catalog's own name for a card isn't printed on it.
        assert_eq!(
            question("de", false, &["Putrefy (Modern)", "Henzie \"Toolbox\" Torre"]).unwrap(),
            "https://api.scryfall.com/cards/search?unique=cards&order=name&\
             q=lang%3Ade+game%3Apaper+prefer%3Anotub+-set%3Amp2+-set%3Aotp+-set%3Aslz+%28%21%22Putrefy%22%29"
        );
        assert_eq!(question("de", false, &["Henzie \"Toolbox\" Torre"]), None);
    }

    #[test]
    fn an_answer_says_which_cards_there_are_in_the_language() {
        let card = |name: &str, status: &str, more: &str| {
            format!(
                r#"{{"name": "{name}", "layout": "normal", "image_status": "{status}", "image_uris": {{"large": "{name}!"}} {more}}}"#
            )
        };
        let half = r#", "card_faces": [{"name": "Emeritus of Conflict"}, {"name": "Lightning Bolt"}]"#;
        let two = r#"{"name": "Delver of Secrets // Insectile Aberration", "layout": "transform", "image_status": "lowres",
            "card_faces": [{"name": "Delver of Secrets", "image_uris": {"large": "a"}},
                           {"name": "Insectile Aberration", "image_uris": {"large": "b"}}]}"#;
        let beyond = r#", "promo_types": ["universesbeyond"]"#;
        let json = format!(
            r#"{{"data": [{}]}}"#,
            [
                card("Emeritus of Conflict // Lightning Bolt", "lowres", half),
                card("Lightning Bolt", "lowres", ""),
                card("Shock", "placeholder", ""),
                card("Sol Ring", "highres_scan", beyond),
                two.to_string(),
            ]
            .join(",")
        );
        let names = ["Lightning Bolt (Modern)", "Shock", "Sol Ring", "Delver of Secrets", "Emeritus of Conflict", "Ponder"];
        let one = |url: &str| Some(Sides { front: Some(url.into()), back: None });
        assert_eq!(
            answer(json.as_bytes(), &names).unwrap(),
            [
                one("Lightning Bolt!"),
                None,
                None,
                Some(Sides { front: Some("a".into()), back: Some("b".into()) }),
                one("Emeritus of Conflict // Lightning Bolt!"),
                None,
            ]
        );
        assert!(answer(b"<html>", &names).is_err());
    }

    #[test]
    fn every_language_comes_up_once() {
        let mut code = ENGLISH;
        for (this, name) in LANGUAGES {
            assert_eq!((code, language(code).1), (this, name));
            code = next(code);
        }
        assert_eq!(code, ENGLISH);
        assert_eq!(language("tlh"), ("en", "English"));
    }
}
