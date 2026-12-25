//! A card back with a card's art on it: the usual back, whose oval shows that
//! art. Like the faces on the table (`card::table_face`), it is an asset path
//! that says what it shows ([`path`]), and is drawn by the placeholder reader
//! (`scryfall::CardPlaceholderReader`) once the card's picture is there.

use image::RgbaImage;

use super::proxy::{escape, unescape};
use super::table_face::{ArtWindow, cut_art, note_made};

/// File-name prefix of an encoded back under `cards/`.
const PREFIX: &str = "cardback_";
/// The inside of the oval's rim on the usual back, `[left, right, top,
/// bottom]` in shares of the picture.
const OVAL: [f32; 4] = [0.152, 0.848, 0.116, 0.886];

/// The asset path of the back with the art of the card called `name`, and
/// asks for the card's picture.
pub fn path(name: &str) -> String {
    let picture = crate::scryfall::card_asset_path(name);
    let file = picture.strip_prefix("cards/").unwrap_or(&picture);
    let window = ArtWindow::of(name).upright().letter();
    let path = format!("cards/{PREFIX}{}.png", escape(&format!("{window}{file}")));
    note_made(&picture, &path);
    path
}

/// What a `cards/cardback_….png` file stem says: the art's place, and the
/// picture's file under `cards/`.
pub fn parse(stem: &str) -> Option<(ArtWindow, String)> {
    let spec = unescape(stem.strip_prefix(PREFIX)?)?;
    let window = ArtWindow::by_letter(spec.chars().next()?)?;
    Some((window, spec[1..].to_string()))
}

/// The `usual` back with the art in `window` of `picture` in its oval.
pub fn render(mut usual: RgbaImage, window: ArtWindow, picture: &RgbaImage) -> RgbaImage {
    let (w, h) = (usual.width() as f32, usual.height() as f32);
    let [left, right, top, bottom] = OVAL;
    let (x, y) = ((left * w) as u32, (top * h) as u32);
    let (across, down) = (((right - left) * w) as u32, ((bottom - top) * h) as u32);
    let art = cut_art(picture, window, across, down);
    for (ax, ay, ink) in art.enumerate_pixels() {
        // From the oval's middle, in its radii.
        let off = |at: u32, of: u32| (at as f32 + 0.5) / of as f32 * 2.0 - 1.0;
        let out = off(ax, across).hypot(off(ay, down));
        // Its edge falls over a pixel or so.
        let share = ((1.0 - out) * across as f32 / 3.0).clamp(0.0, 1.0);
        let under = usual.get_pixel_mut(x + ax, y + ay);
        for (u, i) in under.0.iter_mut().zip(ink.0).take(3) {
            *u = (*u as f32 + (i as f32 - *u as f32) * share) as u8;
        }
    }
    usual
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn a_back_says_whose_art_it_has() {
        let path = path("Ruin Crab");
        let stem = path.strip_prefix("cards/").and_then(|p| p.strip_suffix(".png")).expect("a file under cards/");
        let (window, picture) = parse(stem).expect("it says what it shows");
        assert_eq!((window, picture.starts_with("ruin_crab")), (ArtWindow::Usual, true), "{picture}");
        assert_eq!(super::super::table_face::made_from(&format!("cards/{picture}")), std::slice::from_ref(&path));
        assert!(parse("ruin_crab").is_none());
    }

    /// The art is in the oval, and the frame around it is as it was.
    #[test]
    fn the_art_fills_the_oval() {
        let frame = Rgba([90, 60, 20, 255]);
        let back = render(
            RgbaImage::from_pixel(488, 664, frame),
            ArtWindow::Usual,
            &RgbaImage::from_pixel(488, 680, Rgba([0, 0, 250, 255])),
        );
        assert_eq!((back.width(), back.height()), (488, 664));
        assert_eq!(*back.get_pixel(244, 332), Rgba([0, 0, 250, 255]));
        for (x, y) in [(5, 5), (244, 60), (60, 332), (100, 100), (400, 580)] {
            assert_eq!(*back.get_pixel(x, y), frame, "at {x}, {y}");
        }
    }
}
