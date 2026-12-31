//! Where Scryfall keeps each card's picture: a list written when a website is
//! built (`fill_art --links`), for the browser build to show them from there.
//! The browser keeps those it has shown, as it does any site's pictures.
//!
//! A line is a file of `cards/` and, after a tab, the printing whose picture it
//! is, by the side: `delver_of_secrets.jpg` and `front/<id>`. Of a token it also
//! says what the token there looks like ([`TokenArtFace`]).

use std::collections::HashMap;

use super::TokenArtFace;

/// The list, in the assets that a page is served with.
pub const LINKS_FILE: &str = "cards/links.txt";

/// The host that a [`Links::path`] is on. It wants no pause between requests,
/// and lets any page have its pictures.
pub const PICTURES: &str = "https://cards.scryfall.io/large";

#[derive(Debug, Default)]
pub struct Links(HashMap<String, Link>);

#[derive(Debug, Clone, PartialEq)]
struct Link {
    /// `front/<id>` or `back/<id>`.
    side: String,
    token: Option<TokenArtFace>,
}

impl Links {
    pub fn parse(text: &str) -> Links {
        let line = |line: &str| {
            let mut columns = line.split('\t');
            let (file, side) = (columns.next()?, columns.next()?);
            side.split_once('/').filter(|(_, id)| id.len() > 1 && id.is_ascii())?;
            let token = columns.next().zip(columns.next()).zip(columns.next()).map(|((colors, power), toughness)| {
                TokenArtFace { colors: colors.into(), power: power.into(), toughness: toughness.into() }
            });
            Some((file.to_string(), Link { side: side.into(), token }))
        };
        Links(text.lines().filter_map(line).collect())
    }

    /// Where on [`PICTURES`] the picture is that `cards/<file>` stands for.
    pub fn path(&self, file: &str) -> Option<String> {
        let (side, id) = self.0.get(file)?.side.split_once('/')?;
        Some(format!("{side}/{}/{}/{id}.jpg", &id[..1], &id[1..2]))
    }

    pub fn has(&self, file: &str) -> bool {
        self.0.contains_key(file)
    }

    /// What the token in `cards/<file>` looks like.
    pub fn token(&self, file: &str) -> Option<&TokenArtFace> {
        self.0.get(file)?.token.as_ref()
    }
}

/// The line about `file`, whose picture is at `url`. `None` for an address
/// that isn't as Scryfall's have been.
#[cfg(not(target_arch = "wasm32"))]
fn line(file: &str, url: &str, token: Option<&TokenArtFace>) -> Option<String> {
    let mut parts = url.strip_prefix("https://cards.scryfall.io/")?.split(['/', '?']);
    let (_size, side) = (parts.next()?, parts.next()?);
    let id = parts.nth(2)?.split_once('.')?.0;
    let token = token.map(|t| format!("\t{}\t{}\t{}", t.colors, t.power, t.toughness)).unwrap_or_default();
    Some(format!("{file}\t{side}/{id}{token}\n"))
}

/// Write the list for `specs` into `assets_dir`. It asks Scryfall once for
/// every token, and for the few cards its bulk file is no help with.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_links(specs: &[super::CardImage], assets_dir: &std::path::Path) -> Result<String, String> {
    use super::{BulkIndex, LookupError, find_picture};
    let bulk = BulkIndex::download()?;
    let (mut lines, mut without, mut failed) = (Vec::new(), 0, 0);
    for spec in specs.iter().filter(|spec| !spec.is_fictional()) {
        match find_picture(spec, Some(&bulk)) {
            Ok((url, token)) => match line(&spec.filename(), &url, token.as_ref()) {
                Some(line) => lines.push(line),
                None => failed += 1,
            },
            Err(LookupError::NotFound | LookupError::Unavailable) => without += 1,
            Err(LookupError::Other(why)) => {
                eprintln!("  {}: {why}", spec.label());
                failed += 1;
            }
        }
    }
    // The same cards make the same file. Of a token and a card of one name the
    // one that is listed last counts.
    lines.sort();
    // One this short is Scryfall's trouble, and not to be published.
    if lines.len() < specs.len() / 2 {
        return Err(format!("only {} of {} pictures were found", lines.len(), specs.len()));
    }
    let to = assets_dir.join(LINKS_FILE);
    std::fs::create_dir_all(to.parent().expect("a file in a directory"))
        .and_then(|()| std::fs::write(&to, lines.concat()))
        .map_err(|e| format!("{}: {e}", to.display()))?;
    Ok(format!("{}: {} pictures ({without} cards have none, {failed} couldn't be looked up)", to.display(), lines.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_says_where_the_pictures_are() {
        let id = "11bf83bb-c95b-4b4f-9a56-ce7a1816307a";
        let front = format!("https://cards.scryfall.io/large/front/1/1/{id}.jpg?1562439743");
        let back = format!("https://cards.scryfall.io/large/back/1/1/{id}.jpg");
        let soldier = TokenArtFace { colors: "W".into(), power: "1".into(), toughness: "1".into() };
        // It has no colour, and no power or toughness either.
        let clue = TokenArtFace { colors: "".into(), power: "".into(), toughness: "".into() };
        let text = [
            line("delver_of_secrets.jpg", &front, None),
            line("insectile_aberration_back.jpg", &back, None),
            line("soldier.jpg", &front, Some(&soldier)),
            line("clue.jpg", &front, Some(&clue)),
        ]
        .map(Option::unwrap)
        .concat();
        assert_eq!(line("odd.jpg", "https://example.com/large/front/1/1/x.jpg", None), None);
        let links = Links::parse(&format!("{text}\nnot a line\nodd.jpg\tfront/\n"));
        assert_eq!(links.0.len(), 4);
        assert_eq!(links.path("delver_of_secrets.jpg").unwrap(), format!("front/1/1/{id}.jpg"));
        assert_eq!(links.path("insectile_aberration_back.jpg").unwrap(), format!("back/1/1/{id}.jpg"));
        assert_eq!((links.token("soldier.jpg"), links.token("clue.jpg")), (Some(&soldier), Some(&clue)));
        assert!(links.token("delver_of_secrets.jpg").is_none() && !links.has("odd.jpg"));
    }
}
