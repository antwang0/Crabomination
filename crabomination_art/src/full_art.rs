//! A card's full art printing, if it has one: what it looks like unless the
//! player chooses another ([`super::choose`]). `scripts/full_art.py` writes
//! the list, which says what counts.
//!
//! The player can have the usual frames instead ([`super::show_full_art`]).
//! The pictures of those cards then change places with the ones of the other
//! kind, which are kept, so going back and forth fetches each of them once.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{CardImage, scryfall_lookup_name};

/// Whether cards look like their full art printing.
static SHOWN: AtomicBool = AtomicBool::new(true);

pub(super) fn shown() -> bool {
    SHOWN.load(Ordering::Relaxed)
}

/// Whether that changes with `on`.
pub(super) fn show(on: bool) -> bool {
    SHOWN.swap(on, Ordering::Relaxed) != on
}

/// Beside the pictures, when they are of the usual frames.
const USUAL_MARKER: &str = ".usual_frames";
/// Where the pictures of the kind that isn't shown are kept.
const KEPT_USUAL: &str = "usual";
const KEPT_FULL: &str = "full_art";

/// Which kind of pictures `cards_dir` has, for whoever has no setting to go by.
pub(super) fn is_shown_in(cards_dir: &Path) -> bool {
    !cards_dir.join(USUAL_MARKER).exists()
}

/// Bring the pictures in `cards_dir` in line with what is shown: those of
/// `specs` that come in two kinds change places, but for the ones the player
/// has chosen, and any that `keep` says are of the right kind as they are.
/// Returns the files that changed and are there, and those there are no
/// pictures of now.
pub(super) fn settle<'a>(
    cards_dir: &Path,
    specs: impl Iterator<Item = &'a CardImage>,
    keep: impl Fn(&CardImage) -> bool,
) -> (Vec<String>, Vec<String>) {
    let (mut there, mut gone) = (Vec::new(), Vec::new());
    let full = shown();
    if is_shown_in(cards_dir) == full {
        return (there, gone);
    }
    let (away, back) = if full { (KEPT_USUAL, KEPT_FULL) } else { (KEPT_FULL, KEPT_USUAL) };
    let marker = cards_dir.join(USUAL_MARKER);
    let marked = if full { fs::remove_file(&marker) } else { fs::write(&marker, "These are pictures of the usual frames.\n") };
    if let Err(e) = marked.and_then(|()| fs::create_dir_all(cards_dir.join(away))) {
        eprintln!("the card pictures stay as they are: {}: {e}", cards_dir.display());
        return (there, gone);
    }
    for spec in specs.filter(|spec| address(spec).is_some() && !keep(spec)) {
        let file = spec.filename();
        let at = cards_dir.join(&file);
        let had = fs::rename(&at, cards_dir.join(away).join(&file)).is_ok();
        if fs::rename(cards_dir.join(back).join(&file), &at).is_ok() {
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
    /// comes in one kind only, stays. A test of its own process would do for
    /// the switch; this one puts it back.
    #[test]
    fn pictures_change_places_and_back() {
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
        assert!(!is_shown_in(&cards));
        fs::write(cards.join(ring.filename()), "usual").unwrap();

        assert!(show(true));
        assert_eq!(settle(), (vec![ring.filename()], vec![]));
        assert_eq!(read(&ring), "full");
        show(false);
        assert_eq!(settle(), (vec![ring.filename()], vec![]));
        assert_eq!(read(&ring), "usual");
        show(true);
        let _ = fs::remove_dir_all(&cards);
    }

    #[test]
    fn a_full_art_printing_is_found_by_the_name_of_its_card() {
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
