//! A card as it lies on the table: its name in letters that can be read from
//! there, the art over the rest, and for a creature, planeswalker or battle a
//! dark strip along the bottom for its live numbers.
//!
//! A whole card is about 100 px wide on a 1600 px window. Its name is 4 px
//! high there and its rules text two, so a board of them had to be hovered to
//! be known at all. The whole card is still what a hover, the hand, the stack
//! and the piles show.
//!
//! Like the drawn faces (`card::proxy`), a face is an asset path that says
//! what it shows ([`TableFace::path`]), so identical cards share a texture
//! and it gets its mips like any card image. The placeholder reader
//! (`scryfall::CardPlaceholderReader`) reads the card's picture for it and
//! cuts the art out ([`render`]). When that picture lands, [`made_from`] says
//! which faces want making again.

use std::collections::{BTreeSet, HashMap};
use std::sync::{LazyLock, Mutex};

use ab_glyph::{FontVec, PxScale};
use crabomination::mana::Color;
use crabomination::net::PermanentView;
use image::imageops::FilterType;
use image::{Rgba, RgbaImage};
use imageproc::drawing::{draw_filled_rect_mut, text_size};
use imageproc::rect::Rect;

use super::oracle;
use super::proxy::{bold_text, color_letter, escape, frame_colour, letter_color, mix, mix_rgb, unescape};

/// The face's size: about the art's own pixels, one to one.
const W: u32 = 420;
const H: u32 = 587;
/// The black edge, the frame inside it, the name bar and the strip.
const EDGE: u32 = 10;
const FRAME: u32 = 8;
const NAME_H: u32 = 58;
const STRIP_H: u32 = 84;

/// File-name prefix of an encoded face under `cards/`.
const PREFIX: &str = "table_";
/// The longest path component that opens everywhere.
const MAX_ENCODED: usize = 230;

/// Where a printed card has its art. The numbers are shares of its picture,
/// which is upright however the card reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArtWindow {
    /// The upper half, as on nearly every card.
    Usual,
    /// A Saga's right half.
    Right,
    /// A Class's or a Case's left half.
    Left,
    /// A battle: printed to be turned a quarter clockwise.
    Battle,
    /// A Room, turned like a battle, of whose two arts the first is shown.
    Room,
    /// A flip card, with the art across its middle.
    Middle,
    /// The same card flipped.
    MiddleFlipped,
    /// A planeswalker's, whose abilities leave it less.
    Planeswalker,
}

impl ArtWindow {
    const ALL: [(char, ArtWindow); 8] = [
        ('u', ArtWindow::Usual),
        ('r', ArtWindow::Right),
        ('l', ArtWindow::Left),
        ('b', ArtWindow::Battle),
        ('m', ArtWindow::Room),
        ('c', ArtWindow::Middle),
        ('f', ArtWindow::MiddleFlipped),
        ('p', ArtWindow::Planeswalker),
    ];

    /// `[left, right, top, bottom]`.
    fn area(self) -> [f32; 4] {
        match self {
            ArtWindow::Usual => [0.08, 0.92, 0.118, 0.545],
            ArtWindow::Planeswalker => [0.08, 0.92, 0.118, 0.49],
            ArtWindow::Right => [0.51, 0.91, 0.12, 0.83],
            ArtWindow::Left => [0.09, 0.49, 0.12, 0.83],
            ArtWindow::Battle => [0.15, 0.565, 0.07, 0.915],
            ArtWindow::Room => [0.15, 0.50, 0.52, 0.90],
            ArtWindow::Middle | ArtWindow::MiddleFlipped => [0.08, 0.92, 0.30, 0.585],
        }
    }

    pub(super) fn letter(self) -> char {
        Self::ALL.iter().find(|(_, w)| *w == self).map_or('u', |(l, _)| *l)
    }

    pub(super) fn by_letter(letter: char) -> Option<Self> {
        Some(Self::ALL.iter().find(|(l, _)| *l == letter)?.1)
    }

    /// The window of a card that is shown upright as it is: of one printed to
    /// be turned, the upper half.
    pub(super) fn upright(self) -> Self {
        match self {
            ArtWindow::Battle | ArtWindow::Room | ArtWindow::MiddleFlipped => ArtWindow::Usual,
            window => window,
        }
    }

    /// Whose art window the card shown as `name` has.
    pub(super) fn of(name: &str) -> Self {
        let Some(faces) = oracle::printed(name) else { return ArtWindow::Usual };
        let has = |word: &str| faces.iter().any(|f| f.type_line.contains(word));
        if has("Saga") {
            ArtWindow::Right
        } else if has("— Class") || has("— Case") {
            ArtWindow::Left
        } else if has("Battle") {
            ArtWindow::Battle
        } else if faces.iter().any(|f| f.name == name && f.type_line.contains("Planeswalker")) {
            ArtWindow::Planeswalker
        } else if has("Room") {
            ArtWindow::Room
        } else if let [front, back] = faces
            && front.paragraphs().any(|p| p.contains(" flip "))
            && !has("Adventure")
            && !has("Omen")
        {
            if back.name == name { ArtWindow::MiddleFlipped } else { ArtWindow::Middle }
        } else {
            ArtWindow::Usual
        }
    }
}

/// Where the art is on the picture of the card shown as `name`, `[left, right,
/// top, bottom]` in shares of it ([`ArtWindow::upright`]). The cards of the nineties have
/// a wider frame: of a newer one, this leaves out a little of the art.
pub fn upright_art(name: &str) -> [f32; 4] {
    let [left, right, top, bottom] = ArtWindow::of(name).upright().area();
    [left.max(0.115), right.min(0.885), top, bottom]
}

/// What a face on the table shows.
#[derive(Clone, Debug, PartialEq)]
pub struct TableFace {
    pub name: String,
    /// The frame's colors: a land's are those of its mana.
    pub colors: Vec<Color>,
    pub window: ArtWindow,
    /// With the strip for power and toughness, loyalty or defense.
    pub strip: bool,
    /// The card's picture, a file under `cards/`; empty for one that has none.
    pub art: String,
}

/// Whether `c` has numbers for the strip.
pub fn has_strip(c: &PermanentView) -> bool {
    use crabomination::card::CardType;
    c.is_creature() || c.is_planeswalker() || c.card_types.contains(&CardType::Battle)
}

impl TableFace {
    /// The face of `c`, whose whole card is at the asset path `card`.
    pub fn of(c: &PermanentView, card: &str) -> Self {
        let name = c.unstickered_name.as_deref().unwrap_or(&c.name);
        // A drawn card (`card::proxy`) is no picture to cut from.
        let art = card.strip_prefix("cards/").filter(|f| !f.starts_with("proxy_")).unwrap_or_default();
        TableFace {
            name: c.name.clone(),
            colors: if c.is_land() { land_colors(name) } else { c.colors.clone() },
            window: ArtWindow::of(name),
            strip: has_strip(c),
            art: art.to_string(),
        }
    }

    /// The asset path that draws this face, or `None` where it would make too
    /// long a file name.
    pub fn path(&self) -> Option<String> {
        let colors: String = self.colors.iter().map(|c| color_letter(*c)).collect();
        let window = self.window.letter();
        let strip = if self.strip { "s" } else { "" };
        let spec = escape(&format!("{}|{colors}|{window}|{strip}|{}", self.name, self.art));
        if spec.len() > MAX_ENCODED {
            return None;
        }
        let path = format!("cards/{PREFIX}{spec}.png");
        if !self.art.is_empty() {
            note_made(&format!("cards/{}", self.art), &path);
        }
        Some(path)
    }

    /// The face that a `cards/table_….png` file stem says.
    pub fn parse(stem: &str) -> Option<Self> {
        let spec = unescape(stem.strip_prefix(PREFIX)?)?;
        let mut parts = spec.rsplitn(5, '|');
        let art = parts.next()?.to_string();
        let strip = !parts.next()?.is_empty();
        let letter = parts.next()?.chars().next()?;
        let window = ArtWindow::by_letter(letter)?;
        let colors = parts.next()?.chars().filter_map(letter_color).collect();
        Some(TableFace { name: parts.next()?.to_string(), colors, window, strip, art })
    }
}

/// The faces, and the backs (`card::back`), made from each picture, by asset
/// path.
static MADE: LazyLock<Mutex<HashMap<String, BTreeSet<String>>>> = LazyLock::new(Default::default);

/// Note that what is at the asset path `made` is made from the picture at
/// `card`.
pub(super) fn note_made(card: &str, made: &str) {
    if let Ok(mut from) = MADE.lock() {
        from.entry(card.to_string()).or_default().insert(made.to_string());
    }
}

/// What shows the picture at the asset path `card`.
pub fn made_from(card: &str) -> Vec<String> {
    MADE.lock().ok().and_then(|made| Some(made.get(card)?.iter().cloned().collect())).unwrap_or_default()
}

/// The colors of the mana the land shown as `name` makes or fetches, as its
/// text and its types have them.
fn land_colors(name: &str) -> Vec<Color> {
    const SIGNS: [(Color, &str, &str); 5] = [
        (Color::White, "{W}", "Plains"),
        (Color::Blue, "{U}", "Island"),
        (Color::Black, "{B}", "Swamp"),
        (Color::Red, "{R}", "Mountain"),
        (Color::Green, "{G}", "Forest"),
    ];
    let Some(faces) = oracle::printed(name) else { return Vec::new() };
    SIGNS
        .into_iter()
        .filter(|(_, symbol, land)| {
            faces.iter().any(|f| {
                f.type_line.contains(land)
                    || f.paragraphs().any(|p| (p.contains(symbol) && p.contains("Add ")) || p.contains(land))
            })
        })
        .map(|(color, ..)| color)
        .collect()
}

/// The name as it goes on the bar, with its size: whole if it can be read so,
/// a legend's without its title, one door of a Room.
fn name_on_bar<'a>(font: &FontVec, name: &'a str, room: u32) -> (&'a str, f32) {
    let fits = |text: &str, size: f32| text_size(PxScale::from(size), font, text).0 <= room;
    let largest = |text: &str, from: f32, to: f32| {
        let mut size = from;
        while size > to && !fits(text, size) {
            size -= 1.0;
        }
        size
    };
    let whole = largest(name, NAME_SIZE, NAME_SIZE * 0.74);
    if fits(name, whole) {
        return (name, whole);
    }
    let short = name.split(" // ").next().and_then(|n| n.split(", ").next()).unwrap_or(name);
    (short, largest(short, NAME_SIZE, 18.0))
}

const NAME_SIZE: f32 = 46.0;

/// The part of `picture` in `window`, cut to `w` by `h` from its middle.
pub(super) fn cut_art(picture: &RgbaImage, window: ArtWindow, w: u32, h: u32) -> RgbaImage {
    let [left, right, top, bottom] = window.area();
    let (pw, ph) = (picture.width() as f32, picture.height() as f32);
    let turned = matches!(window, ArtWindow::Battle | ArtWindow::Room);
    // As cut, before a turned one is set upright.
    let (cw, ch) = if turned { (h, w) } else { (w, h) };
    let (aw, ah) = ((right - left) * pw, (bottom - top) * ph);
    let scale = (aw / cw as f32).min(ah / ch as f32);
    let (sw, sh) = (cw as f32 * scale, ch as f32 * scale);
    let x = left * pw + (aw - sw) / 2.0;
    let y = top * ph + (ah - sh) / 2.0;
    let part = image::imageops::crop_imm(picture, x as u32, y as u32, sw.max(1.0) as u32, sh.max(1.0) as u32);
    let art = image::imageops::resize(&*part, cw, ch, FilterType::Triangle);
    match window {
        ArtWindow::Battle | ArtWindow::Room => image::imageops::rotate90(&art),
        ArtWindow::MiddleFlipped => image::imageops::rotate180(&art),
        _ => art,
    }
}

/// Draw `face` with the art from its card's `picture`; without one, a large
/// initial on its color, as a drawn card has.
pub fn render(face: &TableFace, picture: Option<&RgbaImage>, font: Option<&FontVec>) -> RgbaImage {
    let dark = [18, 18, 20];
    let light = [246, 242, 232];
    // Two colors side by side, one running into the other; more are gold.
    let (one, other) = match face.colors[..] {
        [a, b] => (frame_colour(&[a]), frame_colour(&[b])),
        _ => (frame_colour(&face.colors), frame_colour(&face.colors)),
    };
    let at = |x: u32| {
        let t = ((x as f32 / W as f32 - 0.3) / 0.4).clamp(0.0, 1.0);
        mix_rgb(one, other, t)
    };
    let mut img = RgbaImage::from_pixel(W, H, Rgba([12, 12, 14, 255]));
    let inner = EDGE + FRAME;
    let bar = |x: u32| mix(dark, at(x), 0.2);
    for x in EDGE..W - EDGE {
        draw_filled_rect_mut(&mut img, Rect::at(x as i32, EDGE as i32).of_size(1, H - 2 * EDGE), mix(at(x), at(x), 0.0));
        if (inner..W - inner).contains(&x) {
            draw_filled_rect_mut(&mut img, Rect::at(x as i32, inner as i32).of_size(1, NAME_H), bar(x));
            if face.strip {
                let top = H - inner - STRIP_H;
                draw_filled_rect_mut(&mut img, Rect::at(x as i32, top as i32).of_size(1, STRIP_H), bar(x));
            }
        }
    }

    // The art, a thread of frame above it and above the strip.
    let gap = 4;
    let (art_x, art_y) = (inner, inner + NAME_H + gap);
    let art_w = W - 2 * inner;
    let art_h = H - inner - art_y - if face.strip { STRIP_H + gap } else { 0 };
    match picture {
        Some(picture) => {
            let art = cut_art(picture, face.window, art_w, art_h);
            image::imageops::replace(&mut img, &art, art_x as i64, art_y as i64);
        }
        None => {
            for row in 0..art_h {
                let t = row as f32 / art_h as f32;
                let colour = mix(mix_rgb(one, light, 0.35), mix_rgb(other, dark, 0.55), t);
                draw_filled_rect_mut(&mut img, Rect::at(art_x as i32, (art_y + row) as i32).of_size(art_w, 1), colour);
            }
        }
    }

    let Some(font) = font else { return img };
    if picture.is_none()
        && let Some(initial) = face.name.chars().find(|c| c.is_alphanumeric())
    {
        let initial = initial.to_uppercase().to_string();
        let scale = PxScale::from(art_h as f32 * 0.7);
        let (iw, ih) = text_size(scale, font, &initial);
        let (x, y) = ((W as i32 - iw as i32) / 2, art_y as i32 + (art_h as i32 - ih as i32) / 2 - 24);
        bold_text(&mut img, mix(one, light, 0.75), x, y, scale, font, &initial, 6);
    }
    let margin = 12;
    let (name, size) = name_on_bar(font, &face.name, art_w - 2 * margin);
    let scale = PxScale::from(size);
    // Set by the height of a capital, so that names line up along a row.
    let (_, cap) = text_size(scale, font, "H");
    let y = inner as i32 + (NAME_H as i32 - cap as i32) / 2 - (size * 0.13) as i32;
    bold_text(&mut img, Rgba([252, 250, 244, 255]), (inner + margin) as i32, y, scale, font, name, 1);
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(name: &str, art: &str) -> TableFace {
        TableFace {
            name: name.into(),
            colors: vec![Color::Red, Color::Green],
            window: ArtWindow::Battle,
            strip: true,
            art: art.into(),
        }
    }

    /// What the path says comes back out of it, and the picture knows which
    /// faces were made from it.
    #[test]
    fn a_path_says_the_whole_face() {
        for (name, art) in [("Fire // Ice", "fire____ice.jpg"), ("A|B: \"C\"", ""), ("Goblin", "goblin.jpg")] {
            let face = face(name, art);
            let path = face.path().unwrap();
            let stem = path.strip_prefix("cards/").unwrap().strip_suffix(".png").unwrap();
            assert!(stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'), "{stem}");
            assert_eq!(TableFace::parse(stem), Some(face));
            assert_eq!(made_from(&format!("cards/{art}")).contains(&path), !art.is_empty(), "{name}");
        }
        assert_eq!(TableFace::parse("proxy_Goblin"), None);
        assert_eq!(face(&"x".repeat(300), "").path(), None);
    }

    /// Each card's art is cut from where its layout has it, and a land's
    /// frame is the color of its mana.
    #[test]
    fn a_card_is_cut_by_its_layout_and_framed_by_its_color() {
        for (name, window) in [
            ("Llanowar Elves", ArtWindow::Usual),
            ("Bonecrusher Giant", ArtWindow::Usual),
            ("The Eldest Reborn", ArtWindow::Right),
            ("Urza's Saga", ArtWindow::Right),
            ("Artificer Class", ArtWindow::Left),
            ("Case of the Crimson Pulse", ArtWindow::Left),
            ("Invasion of Ikoria", ArtWindow::Battle),
            ("Akki Lavarunner", ArtWindow::Middle),
            ("Tok-Tok, Volcano Born", ArtWindow::MiddleFlipped),
            ("Nicol Bolas, Planeswalker", ArtWindow::Planeswalker),
            ("No Such Card", ArtWindow::Usual),
        ] {
            assert_eq!(ArtWindow::of(name), window, "{name}");
        }
        use Color::*;
        for (name, colors) in [
            ("Forest", vec![Green]),
            ("Stomping Ground", vec![Red, Green]),
            ("Wooded Foothills", vec![Red, Green]),
            ("Blooming Marsh", vec![Black, Green]),
            ("Wasteland", vec![]),
        ] {
            assert_eq!(land_colors(name), colors, "{name}");
        }
    }

    /// Every window can be cut from a picture of any size and fills the face.
    #[test]
    fn a_face_is_drawn_from_any_picture() {
        let picture = RgbaImage::from_pixel(672, 936, Rgba([200, 10, 10, 255]));
        for (_, window) in ArtWindow::ALL {
            for strip in [true, false] {
                let face = TableFace { window, strip, ..face("Goblin", "goblin.jpg") };
                let img = render(&face, Some(&picture), None);
                assert_eq!((img.width(), img.height()), (W, H));
                assert_eq!(img.get_pixel(W / 2, H / 2).0, [200, 10, 10, 255], "{window:?}");
                render(&face, Some(&RgbaImage::new(1, 1)), None);
                render(&face, None, None);
            }
        }
    }
}
