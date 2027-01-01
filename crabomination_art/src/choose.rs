//! Choosing the printing whose picture a card has, in place of the one found
//! for it. The picture takes the place of the usual one in the asset dir, so
//! whatever shows the card shows it, and [`CHOSEN`] says where it came from,
//! for a dir that has lost it.

use std::fs;
use std::path::Path;

use super::{
    CardImage, LookupError, Printing, Progress, card_back_face_filename, card_filename, languages, printings,
    scryfall_get_bytes, scryfall_lookup_name,
};

/// Beside the pictures: a line for each that was chosen, with its file, the
/// printing's id and its address.
const CHOSEN: &str = ".chosen_art.txt";

/// A printing of a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Art {
    /// Scryfall's.
    pub id: String,
    /// `Modern Horizons 2`.
    pub set: String,
    /// `#123, 2021`, and its language if it isn't English.
    pub about: String,
    /// The addresses of its picture, as small as will do to choose by, and as
    /// it is kept: of both sides, if it has two.
    small: String,
    front: String,
    back: Option<String>,
}

/// Some printings, the newest first.
#[derive(Debug, Default, Clone)]
pub struct Found {
    pub arts: Vec<Art>,
    /// There is a page after this one.
    pub more: bool,
}

/// The printings of the card named `name`, by the page: the first is 1.
pub fn arts_of(name: &str, page: usize) -> Result<Found, String> {
    let name = scryfall_lookup_name(name);
    let language = match languages::shown() {
        languages::ENGLISH => String::new(),
        code => format!(" (lang:en or lang:{code})"),
    };
    match printings(&format!("!\"{name}\"{language}"), page) {
        Ok(found) => {
            let is = |other: &str| other.eq_ignore_ascii_case(name);
            // The search also finds cards that have it as part of theirs, or
            // as the name of their other half.
            let named = |p: &Printing| is(&p.name) || p.card_faces.first().is_some_and(|f| is(&f.name));
            let seen = |p: &Printing| !matches!(p.image_status.as_str(), "missing" | "placeholder");
            let arts = found.data.into_iter().filter(|p| named(p) && seen(p)).filter_map(Art::of).collect();
            Ok(Found { arts, more: found.has_more })
        }
        Err(LookupError::NotFound | LookupError::Unavailable) => Ok(Found::default()),
        Err(e) => Err(e.to_string()),
    }
}

impl Art {
    fn of(printing: Printing) -> Option<Art> {
        let small = printing.small()?;
        let year = printing.released_at.get(..4).unwrap_or_default();
        let language = languages::language(&printing.lang);
        let language = if language.0 == languages::ENGLISH { String::new() } else { format!(", {}", language.1) };
        let about = format!("#{}, {year}{language}", printing.collector_number);
        let (id, set) = (printing.id.clone(), printing.set_name.clone());
        let images = printing.images();
        Some(Art {
            front: images.url(&CardImage::Front(""))?.to_string(),
            back: images.url(&CardImage::MdfcBack { front: "", back: "" }).map(str::to_string),
            id,
            set,
            about,
            small,
        })
    }

    /// Its picture, to choose by: a JPEG.
    pub fn picture(&self) -> Result<Vec<u8>, String> {
        scryfall_get_bytes(&self.small).map_err(|e| e.to_string())
    }
}

/// A card whose picture is chosen, by its name and its other side's.
#[derive(Debug, Clone, Copy)]
pub struct Sides {
    pub front: &'static str,
    pub back: Option<&'static str>,
}

/// Have the card look like `art`, or as it does if nothing is chosen. The
/// pictures are there when this returns, and announced through `progress`.
pub fn choose(assets_dir: &Path, card: Sides, art: Option<&Art>, progress: &Progress) -> Result<(), String> {
    let cards_dir = assets_dir.join("cards");
    let front = (CardImage::Front(card.front), art.map(|art| art.front.as_str()));
    let back = card.back.map(|back| {
        (CardImage::MdfcBack { front: card.front, back }, art.and_then(|art| art.back.as_deref()))
    });
    // All of them before the first is kept: it doesn't end up with the sides
    // of two printings.
    let mut pictures = Vec::new();
    for (spec, url) in std::iter::once(front).chain(back) {
        let bytes = match url {
            Some(url) => fetch(url),
            None if art.is_some() => continue,
            None => super::download_card_image(&spec, None, &Vec::new).map(|(bytes, _)| bytes),
        };
        pictures.push((spec.filename(), bytes.map_err(|e| e.to_string())?, url));
    }
    for (file, bytes, url) in pictures {
        note(&cards_dir, &file, art.zip(url).map(|(art, url)| (art.id.as_str(), url))).map_err(|e| e.to_string())?;
        super::write_whole(&cards_dir.join(&file), &bytes).map_err(|e| e.to_string())?;
        if let Ok(mut completed) = progress.completed.lock() {
            completed.push(format!("cards/{file}"));
        }
    }
    Ok(())
}

/// The id of the printing chosen for the card named `name`.
pub fn chosen(assets_dir: &Path, name: &str) -> Option<String> {
    let [file, id, _] = line_of(&assets_dir.join("cards"), &card_filename(name))?;
    (!file.is_empty()).then_some(id)
}

/// The files whose picture the player has chosen.
pub(super) fn chosen_files(cards_dir: &Path) -> std::collections::HashSet<String> {
    lines(cards_dir).into_iter().map(|[file, ..]| file).collect()
}

/// The picture chosen for `spec`, for a dir that doesn't have it (any more).
/// One that is gone is as good as none.
pub(super) fn fetch_chosen(cards_dir: &Path, spec: &CardImage) -> Option<Vec<u8>> {
    let file = match spec {
        CardImage::Front(name) => card_filename(name),
        CardImage::MdfcBack { back, .. } => card_back_face_filename(back),
        CardImage::Token { .. } => return None,
    };
    let [_, _, url] = line_of(cards_dir, &file)?;
    fetch(&url).ok()
}

fn fetch(url: &str) -> Result<Vec<u8>, LookupError> {
    super::as_jpeg(scryfall_get_bytes(url)?).map_err(LookupError::Other)
}

fn lines(cards_dir: &Path) -> Vec<[String; 3]> {
    let text = fs::read_to_string(cards_dir.join(CHOSEN)).unwrap_or_default();
    text.lines().filter_map(|line| line.split('\t').map(str::to_string).collect::<Vec<_>>().try_into().ok()).collect()
}

fn line_of(cards_dir: &Path, file: &str) -> Option<[String; 3]> {
    lines(cards_dir).into_iter().find(|[of, ..]| of == file)
}

/// Write down which printing's `file` is, or that it is the usual one.
fn note(cards_dir: &Path, file: &str, printing: Option<(&str, &str)>) -> std::io::Result<()> {
    let mut all = lines(cards_dir);
    all.retain(|[of, ..]| of != file);
    all.extend(printing.map(|(id, url)| [file, id, url].map(str::to_string)));
    let text: String = all.iter().map(|line| line.join("\t") + "\n").collect();
    super::write_whole(&cards_dir.join(CHOSEN), text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn printing(json: &str) -> Printing {
        serde_json::from_str(json).unwrap()
    }

    /// A card of one side has one picture, whatever faces it has; one of two
    /// has one for each.
    #[test]
    fn a_printing_says_where_its_pictures_are() {
        let uris = |of: &str| format!(r#"{{"small": "{of}/s", "normal": "{of}/n", "large": "{of}/l"}}"#);
        let split = printing(&format!(
            r#"{{"id": "7", "name": "Fire // Ice", "layout": "split", "set_name": "Apocalypse", "collector_number": "128",
                "released_at": "2001-06-04", "image_uris": {}, "card_faces": [{{"name": "Fire"}}, {{"name": "Ice"}}]}}"#,
            uris("a"),
        ));
        let split = Art::of(split).unwrap();
        assert_eq!((split.front.as_str(), split.small.as_str(), split.back), ("a/l", "a/n", None));
        assert_eq!((split.set.as_str(), split.about.as_str()), ("Apocalypse", "#128, 2001"));

        let two = printing(&format!(
            r#"{{"id": "8", "name": "Delver of Secrets // Insectile Aberration", "layout": "transform",
                "card_faces": [{{"name": "Delver of Secrets", "image_uris": {}}}, {{"name": "Insectile Aberration", "image_uris": {}}}]}}"#,
            uris("a"),
            uris("b"),
        ));
        let two = Art::of(two).unwrap();
        assert_eq!((two.front.as_str(), two.small.as_str(), two.back.as_deref()), ("a/l", "a/n", Some("b/l")));
    }

    #[test]
    fn a_choice_is_kept_until_there_is_another() {
        let dir = std::env::temp_dir().join(format!("crab-chosen-{}", std::process::id()));
        let cards = dir.join("cards");
        fs::create_dir_all(&cards).unwrap();
        assert_eq!(chosen(&dir, "Lightning Bolt"), None);
        note(&cards, "lightning_bolt.jpg", Some(("one", "https://x/1"))).unwrap();
        note(&cards, "counterspell.jpg", Some(("two", "https://x/2"))).unwrap();
        note(&cards, "lightning_bolt.jpg", Some(("three", "https://x/3"))).unwrap();
        assert_eq!(chosen(&dir, "Lightning Bolt").as_deref(), Some("three"));
        assert_eq!(line_of(&cards, "lightning_bolt.jpg").unwrap()[2], "https://x/3");
        note(&cards, "lightning_bolt.jpg", None).unwrap();
        assert_eq!((chosen(&dir, "Lightning Bolt"), chosen(&dir, "Counterspell").as_deref()), (None, Some("two")));
        fs::remove_dir_all(dir).unwrap();
    }
}
