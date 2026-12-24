//! A card's full art printing, if it has one: what it looks like unless the
//! player chooses another ([`super::choose`]). `scripts/full_art.py` writes
//! the list, which says what counts.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::{CardImage, scryfall_lookup_name};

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

/// The address of the picture `spec` names, of its card's full art printing.
/// It needs no lookup: Scryfall's image host files a picture by its printing.
pub(super) fn url(spec: &CardImage) -> Option<String> {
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
