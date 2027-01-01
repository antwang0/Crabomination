//! A card's full art printing, if it has one: what it looks like unless the
//! player chooses another ([`super::choose`]). `scripts/full_art.py` writes
//! the list, which says what counts.
//!
//! The player can have the usual frames instead ([`super::show_full_art`]), or
//! cards in another language ([`super::show_language`]). The pictures then
//! change places with the ones of the other kind, which are kept, so going
//! back and forth fetches each of them once.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use super::languages::{self, ENGLISH};
use super::{CardImage, scryfall_lookup_name};

/// Whether cards look like their full art printing.
static SHOWN: AtomicBool = AtomicBool::new(true);

fn shown() -> bool {
    SHOWN.load(Ordering::Relaxed)
}

/// Held by a test that turns the switches, or minds how they are.
#[cfg(test)]
pub(super) static SWITCHES: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// What the pictures are to look like.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Look {
    pub(super) full: bool,
    /// One of [`languages::LANGUAGES`].
    pub(super) language: &'static str,
}

pub(super) fn look() -> Look {
    Look { full: shown(), language: languages::shown() }
}

impl Look {
    /// Where pictures like this are kept while others are shown.
    fn kept(self) -> String {
        let kind = if self.full { "full_art" } else { "usual" };
        if self.language == ENGLISH { kind.into() } else { format!("{kind}_{}", self.language) }
    }
}

/// Whether that changes with `on`.
pub(super) fn show(on: bool) -> bool {
    SHOWN.swap(on, Ordering::Relaxed) != on
}

/// Beside the pictures, when they are of the usual frames.
const USUAL_MARKER: &str = ".usual_frames";
/// Beside them, when they aren't in English: what language they are in.
const LANGUAGE_MARKER: &str = ".language";

/// What the pictures in `cards_dir` look like.
pub(super) fn look_of(cards_dir: &Path) -> Look {
    let language = fs::read_to_string(cards_dir.join(LANGUAGE_MARKER)).unwrap_or_default();
    Look { full: !cards_dir.join(USUAL_MARKER).exists(), language: languages::language(language.trim()).0 }
}

/// Write down that they look like `look`.
fn mark(cards_dir: &Path, look: Look) -> std::io::Result<()> {
    let note = |marker: &str, text: Option<String>| {
        let marker = cards_dir.join(marker);
        match text {
            Some(text) => fs::write(marker, text),
            None if marker.exists() => fs::remove_file(marker),
            None => Ok(()),
        }
    };
    note(USUAL_MARKER, (!look.full).then(|| "These are pictures of the usual frames.\n".into()))?;
    note(LANGUAGE_MARKER, (look.language != ENGLISH).then(|| look.language.into()))
}

/// Bring the pictures in `cards_dir` in line with what is shown: those of
/// `specs` that come in two kinds change places, but for any that `keep` says
/// are of the right kind as they are: those the player has chosen.
/// Returns the files that changed and are there, and those there are no
/// pictures of now.
pub(super) fn settle<'a>(
    cards_dir: &Path,
    specs: impl Iterator<Item = &'a CardImage>,
    keep: impl Fn(&CardImage) -> bool,
) -> (Vec<String>, Vec<String>) {
    let (mut there, mut gone) = (Vec::new(), Vec::new());
    let (were, look) = (look_of(cards_dir), look());
    if were == look {
        return (there, gone);
    }
    let (away, back) = (cards_dir.join(were.kept()), cards_dir.join(look.kept()));
    if let Err(e) = mark(cards_dir, look).and_then(|()| fs::create_dir_all(&away)) {
        eprintln!("the card pictures stay as they are: {}: {e}", cards_dir.display());
        return (there, gone);
    }
    // In English most cards have one kind of picture. In another language nothing says
    // which do.
    let in_english = were.language == ENGLISH && look.language == ENGLISH;
    for spec in specs.filter(|spec| (!in_english || address(spec).is_some()) && !keep(spec)) {
        let file = spec.filename();
        // What a token's picture shows goes with it.
        let bring = |file: &str, from: &Path, to: &Path| fs::rename(from.join(file), to.join(file)).is_ok();
        let face = matches!(spec, CardImage::Token { .. }).then(|| format!("{file}.face"));
        let had = bring(&file, cards_dir, &away);
        face.iter().for_each(|face| _ = bring(face, cards_dir, &away));
        let is_back = bring(&file, &back, cards_dir);
        face.iter().for_each(|face| _ = bring(face, &back, cards_dir));
        if is_back {
            there.push(file);
        } else if had {
            gone.push(file);
        }
    }
    (there, gone)
}

/// By name: the printing's id on Scryfall, and whether its back has a picture.
static PRINTINGS: LazyLock<HashMap<&'static str, (&'static str, bool)>> = LazyLock::new(|| {
    include_str!("full_art.txt")
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            Some((fields.next()?, (fields.next()?, fields.next() == Some("2"))))
        })
        .collect()
});

/// The address of the picture `spec` names, of its card's full art printing,
/// if that is what it is to look like.
pub(super) fn url(spec: &CardImage) -> Option<String> {
    address(spec).filter(|_| shown())
}

/// It needs no lookup: Scryfall's image host files a picture by its printing.
fn address(spec: &CardImage) -> Option<String> {
    let (name, side) = match spec {
        CardImage::Front(name) => (name, "front"),
        CardImage::MdfcBack { front, .. } => (front, "back"),
        // One with another picture can be another token.
        CardImage::Token { .. } => return None,
    };
    let &(id, two_sided) = PRINTINGS.get(scryfall_lookup_name(name))?;
    (side == "front" || two_sided)
        .then(|| format!("https://cards.scryfall.io/large/{side}/{}/{}/{id}.jpg", &id[..1], &id[1..2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two kinds of a picture change places, and one that was chosen, or
    /// comes in one kind only, stays.
    #[test]
    fn pictures_change_places_and_back() {
        let _switches = SWITCHES.lock();
        let cards = std::env::temp_dir().join(format!("crab-usual-{}", std::process::id()));
        let _ = fs::remove_dir_all(&cards);
        fs::create_dir_all(&cards).unwrap();
        let [ring, bolt, bears] = ["The One Ring", "Lightning Bolt", "Balduvian Bears"].map(CardImage::Front);
        let specs = [&ring, &bolt, &bears];
        for spec in specs {
            fs::write(cards.join(spec.filename()), "full").unwrap();
        }
        let read = |spec: &CardImage| fs::read_to_string(cards.join(spec.filename())).unwrap_or_default();
        let settle = || settle(&cards, specs.into_iter(), |spec| spec.filename() == bolt.filename());
        assert_eq!(settle(), (vec![], vec![]), "they are of the right kind");

        assert!(show(false) && !show(false));
        assert!(url(&ring).is_none());
        assert_eq!(settle(), (vec![], vec![ring.filename()]));
        assert_eq!(specs.map(read), ["", "full", "full"]);
        assert!(!look_of(&cards).full);
        fs::write(cards.join(ring.filename()), "usual").unwrap();

        assert!(show(true));
        assert_eq!(settle(), (vec![ring.filename()], vec![]));
        assert_eq!(read(&ring), "full");
        show(false);
        assert_eq!(settle(), (vec![ring.filename()], vec![]));
        assert_eq!(read(&ring), "usual");
        show(true);
        settle();

        // In another language, any card has another picture. A token takes along what it
        // shows.
        let treasure = CardImage::Token { name: "Treasure" };
        let face = cards.join("treasure.jpg.face");
        fs::write(cards.join(treasure.filename()), "english").unwrap();
        fs::write(&face, "golden").unwrap();
        let specs = [&ring, &bolt, &bears, &treasure];
        let settle = || super::settle(&cards, specs.into_iter(), |spec| spec.filename() == bolt.filename());
        assert!(languages::speak("de") && !languages::speak("de"));
        assert_eq!(settle(), (vec![], vec![ring.filename(), bears.filename(), treasure.filename()]));
        assert_eq!(look_of(&cards), Look { full: true, language: "de" });
        assert_eq!((read(&bolt).as_str(), face.exists()), ("full", false));
        fs::write(cards.join(bears.filename()), "Bären").unwrap();
        languages::speak("en");
        assert_eq!(settle(), (vec![ring.filename(), bears.filename(), treasure.filename()], vec![]));
        assert_eq!((read(&bears).as_str(), face.exists()), ("full", true));
        languages::speak("de");
        settle();
        assert_eq!(read(&bears), "Bären");
        languages::speak("en");
        let _ = fs::remove_dir_all(&cards);
    }

    #[test]
    fn a_full_art_printing_is_found_by_the_name_of_its_card() {
        let _switches = SWITCHES.lock();
        let ids = PRINTINGS.values().map(|(id, _)| id);
        assert!(PRINTINGS.len() > 6000 && ids.clone().all(|id| id.len() == 36 && id.is_ascii()));
        let bolt = url(&CardImage::Front("Lightning Bolt")).unwrap();
        assert!(bolt.starts_with("https://cards.scryfall.io/large/front/"), "{bolt}");
        // Of the first letters of its id, the image host's folders.
        let parts: Vec<&str> = bolt.split('/').rev().collect();
        assert_eq!((parts[2], parts[1]), (&parts[0][..1], &parts[0][1..2]));
        let delver = |spec: CardImage| url(&spec).unwrap();
        let (front, back) = ("Delver of Secrets", "Insectile Aberration");
        assert_eq!(
            delver(CardImage::Front(front)).replace("/front/", "/back/"),
            delver(CardImage::MdfcBack { front, back }),
        );
        // It has one side, and the game's other half of it no picture.
        assert_eq!(url(&CardImage::MdfcBack { front: "Lightning Bolt", back: "" }), None);
        assert_eq!(url(&CardImage::Token { name: "Treasure" }), None);
        assert_eq!(url(&CardImage::Front("Zephyr Boots")), None);
    }
}
