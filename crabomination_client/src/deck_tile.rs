//! Decks as they are picked from: a picture of the card each is about, its
//! colors as mana symbols, and its name.
//!
//! The pictures ([`CardArt`]) are the art alone, cut out of the card's picture
//! as the table's faces have it (`card::table_face`). They are asked for only
//! once they come into view: a list can have a hundred decks, whose cards may
//! all have to be downloaded.

use bevy::ecs::system::{EntityCommands, SystemParam};
use bevy::prelude::*;
use bevy::ui::{CalculatedClip, CalculatedClipRect, ComputedNode, UiGlobalTransform};
use crabomination::cube::{CardFactory, card_def};
use crabomination::mana::{Color as ManaColor, ColorSet, ManaSymbol};

use crate::mana_text::ManaText;
use crate::scryfall::{CardArtDir, card_front_asset_path};
use crate::theme::{self, HoverTint, RADIUS_BUTTON, UiFonts};
use crate::ui_button::Button;
use crate::ui_kit::{column, row, text};

/// What stands for a deck.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DeckFace {
    /// Its commander, or else its first card that isn't a land.
    pub(crate) card: Option<&'static str>,
    pub(crate) colors: Option<ColorSet>,
}

impl DeckFace {
    /// Of a deck of `cards`, commanders first, whose colors are `colors`.
    pub(crate) fn of(commanders: &[CardFactory], main: &[CardFactory], colors: Option<ColorSet>) -> Self {
        let first = commanders.first().map(|f| card_def(*f));
        let card = first.or_else(|| main.iter().map(|f| card_def(*f)).find(|def| !def.is_land()));
        DeckFace { card: card.map(|def| def.name), colors }
    }

    /// The colors as mana text: "{W}{U}". A deck of none has the colorless
    /// symbol; one whose colors aren't known yet has nothing.
    pub(crate) fn symbols(&self) -> String {
        let Some(colors) = self.colors else { return String::new() };
        let letters: String = colors.iter().map(|c| format!("{{{}}}", c.short_name())).collect();
        if letters.is_empty() { "{C}".into() } else { letters }
    }
}

/// The colors a deck is: those of the mana symbols on its cards. One that is
/// on fewer than a card in twenty doesn't count in a deck without commanders,
/// where any card can be. Nor do those that can be paid in another way.
pub(crate) fn colors_of(commanders: &[CardFactory], main: &[CardFactory]) -> ColorSet {
    let mut cards = [0usize; 5];
    for def in commanders.iter().chain(main).map(|f| card_def(*f)) {
        let has = |color: &ManaColor| def.cost.symbols.contains(&ManaSymbol::Colored(*color));
        for color in COLORS.iter().filter(|c| has(c)) {
            cards[*color as usize] += 1;
        }
    }
    let least = if commanders.is_empty() { main.len().div_ceil(20) } else { 1 };
    COLORS.into_iter().filter(|c| cards[*c as usize] >= least.max(1)).collect()
}

const COLORS: [ManaColor; 5] = [ManaColor::White, ManaColor::Blue, ManaColor::Black, ManaColor::Red, ManaColor::Green];

/// A card's art, filling its node, once the card's picture is there.
#[derive(Component)]
pub(crate) struct CardArt(Picture);

impl CardArt {
    pub(crate) fn of(name: impl Into<String>) -> Self {
        CardArt(Picture::new(name))
    }
}

/// A card's picture, being waited for ([`Pictures::get`]).
#[derive(Default)]
pub(crate) struct Picture {
    name: String,
    /// While it is loaded.
    image: Option<Handle<Image>>,
    /// Seconds until the next look for its file.
    wait: f32,
}

impl Picture {
    pub(crate) fn new(name: impl Into<String>) -> Self {
        Picture { name: name.into(), ..Self::default() }
    }

    /// The card it is of.
    pub(crate) fn of(&self) -> &str {
        &self.name
    }
}

/// A card's picture that is there.
pub(crate) struct Shown {
    pub(crate) image: Handle<Image>,
    pub(crate) size: Vec2,
    /// Where the art is on it.
    pub(crate) art: Rect,
}

#[derive(SystemParam)]
pub(crate) struct Pictures<'w> {
    dir: Res<'w, CardArtDir>,
    assets: Res<'w, AssetServer>,
    images: Res<'w, Assets<Image>>,
    time: Res<'w, Time<Real>>,
}

impl Pictures<'_> {
    /// `of`, once it is there: to be asked for each frame until then.
    pub(crate) fn get(&self, of: &mut Picture) -> Option<Shown> {
        if of.image.is_none() {
            of.wait -= self.time.delta_secs();
            if of.wait > 0.0 {
                return None;
            }
            of.wait = LOOK_AGAIN;
            // Naming its file is what asks for the download. A browser is
            // sent the picture, and can't look for it.
            let path = card_front_asset_path(&of.name);
            if cfg!(not(target_arch = "wasm32")) && !self.dir.has_art(&of.name) {
                return None;
            }
            of.image = Some(self.assets.load(path));
        }
        let image = of.image.clone()?;
        let size = self.images.get(&image)?.size_f32();
        let [left, right, top, bottom] = crate::card::table_face::upright_art(&of.name);
        Some(Shown { image, size, art: Rect::new(left * size.x, top * size.y, right * size.x, bottom * size.y) })
    }
}

/// How often a picture that is being downloaded is looked for.
const LOOK_AGAIN: f32 = 0.5;

/// Whether any of the node is on the screen, as far as what it is in clips it.
fn in_view(node: &ComputedNode, at: &UiGlobalTransform, clip: Option<&CalculatedClip>) -> bool {
    if node.size().min_element() <= 0.0 {
        return false;
    }
    let sees = |c: &CalculatedClipRect| {
        let at = c.world_to_clip_local.transform_point2(at.translation);
        !c.rect.intersect(Rect::from_center_size(at, node.size())).is_empty()
    };
    match clip {
        None => true,
        Some(CalculatedClip::Rects(clips)) => clips.iter().all(sees),
        Some(CalculatedClip::FullyClipped) => false,
    }
}

/// Give every [`CardArt`] in view its picture.
///
/// A picture stays for a moment after the last node that showed it. A screen
/// that is built anew (a draft, after each pick) would otherwise let go of all
/// of them and read them from their files again.
#[allow(clippy::type_complexity)]
pub(crate) fn show_card_art(
    mut commands: Commands,
    mut arts: Query<
        (Entity, &mut CardArt, &ComputedNode, &UiGlobalTransform, Option<&CalculatedClip>),
        Without<ImageNode>,
    >,
    shown: Query<&ImageNode, With<CardArt>>,
    mut lately: Local<[Vec<Handle<Image>>; 3]>,
    pictures: Pictures,
) {
    lately.rotate_right(1);
    lately[0].clear();
    lately[0].extend(shown.iter().map(|node| node.image.clone()));
    for (entity, mut art, node, at, clip) in &mut arts {
        if in_view(node, at, clip)
            && let Some(Shown { image, art, .. }) = pictures.get(&mut art.0)
        {
            let rect = Some(middle_of(art, node.size()));
            commands.entity(entity).insert(ImageNode { image, rect, ..default() });
        }
    }
}

/// The largest part of `window` in the shape of `size`, from its middle.
pub(crate) fn middle_of(window: Rect, size: Vec2) -> Rect {
    let scale = (window.size() / size).min_element();
    Rect::from_center_size(window.center(), size * scale)
}

/// The space inside a tile's edge.
const PAD: f32 = 5.0;
/// Of a tile's art, its height by its width.
const ART_TALL: f32 = 0.56;

/// A deck to press, `width` wide: its art, its name, and under it its colors
/// and `detail`. `mark` is set on the art.
pub(crate) fn deck_tile<'a>(
    p: &'a mut ChildSpawnerCommands,
    f: &UiFonts,
    width: f32,
    face: &DeckFace,
    name: &str,
    detail: &str,
    mark: Option<&str>,
) -> EntityCommands<'a> {
    let inner = width - 2.0 * PAD;
    let mut tile = p.spawn((
        Button,
        Node {
            width: Val::Px(width),
            padding: UiRect::all(Val::Px(PAD)),
            border_radius: BorderRadius::all(RADIUS_BUTTON),
            flex_shrink: 0.0,
            ..column(4.0)
        },
        BackgroundColor(theme::FIELD_BG),
        HoverTint::new(theme::FIELD_BG),
    ));
    tile.with_children(|tile| {
        let art = Node {
            width: Val::Px(inner),
            height: Val::Px((inner * ART_TALL).round()),
            justify_content: JustifyContent::FlexEnd,
            align_items: AlignItems::FlexStart,
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        };
        let mut art = tile.spawn((art, BackgroundColor(theme::PANEL_BG_RAISED), Pickable::IGNORE));
        match face.card {
            Some(card) => _ = art.insert(CardArt::of(card)),
            // Any deck.
            None => {
                let middle = Node { position_type: PositionType::Absolute, justify_content: JustifyContent::Center, ..row(0.0) };
                art.with_child((
                    Node { width: Val::Percent(100.0), height: Val::Percent(100.0), left: Val::ZERO, top: Val::ZERO, ..middle },
                    Pickable::IGNORE,
                    children![text(f, "?", 40.0, theme::ACCENT_GOLD)],
                ));
            }
        }
        if let Some(mark) = mark {
            art.with_child((
                Node {
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(1.0)),
                    margin: UiRect::all(Val::Px(4.0)),
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    ..default()
                },
                BackgroundColor(Color::BLACK.with_alpha(0.9)),
                Pickable::IGNORE,
                children![(text(f, mark, 11.0, theme::ACCENT_GOLD), TextLayout::no_wrap())],
            ));
        }
        let line = Node { width: Val::Px(inner), overflow: Overflow::clip(), ..row(6.0) };
        tile.spawn((line.clone(), Pickable::IGNORE))
            .with_child((text(f, name, 13.0, theme::TEXT_PRIMARY), TextLayout::no_wrap()));
        tile.spawn((Node { justify_content: JustifyContent::SpaceBetween, column_gap: Val::Px(3.0), ..line }, Pickable::IGNORE)).with_children(|r| {
            if face.colors.is_some() {
                let symbols = ManaText::new(face.symbols(), 12.0, theme::text_body());
                r.spawn((Node { flex_shrink: 0.0, ..default() }, symbols, Pickable::IGNORE));
            }
            // The longest names have to fit beside the colors on a narrow one.
            let size = if width < 150.0 { 11.0 } else { 12.0 };
            r.spawn((text(f, detail, size, theme::text_secondary()), TextLayout::no_wrap()));
        });
    });
    tile
}

/// `name` without the colors behind it, "Sigarda (GW)": a tile shows those.
pub(crate) fn without_colors(name: &str) -> &str {
    match name.strip_suffix(')').and_then(|n| n.rsplit_once(" (")) {
        Some((bare, colors)) if !colors.is_empty() && colors.chars().all(|c| "WUBRGC".contains(c)) => bare,
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::stock_decks::STOCK_DECKS;

    #[test]
    fn a_deck_has_the_face_and_the_colors_it_is_known_by() {
        let sigarda = crabomination::pod::target_decks()[0];
        let colors = colors_of(sigarda.commanders, sigarda.main);
        let face = DeckFace::of(sigarda.commanders, sigarda.main, Some(colors));
        assert!(face.card.is_some_and(|c| c.starts_with("Sigarda")), "{face:?}");
        assert_eq!(face.symbols(), "{W}{G}");
        assert_eq!(without_colors(sigarda.name), "Sigarda");
        assert_eq!(without_colors("Urza (the First)"), "Urza (the First)");

        for deck in STOCK_DECKS.iter() {
            let face = DeckFace::of(&[], &deck.main, Some(colors_of(&[], &deck.main)));
            assert!(face.card.is_some(), "{}", deck.name);
            if deck.name.starts_with("Mono-Red") {
                assert_eq!(face.symbols(), "{R}", "{}", deck.name);
            }
        }
        assert_eq!(DeckFace::default().symbols(), "");
        assert_eq!(DeckFace { colors: Some(ColorSet::empty()), ..default() }.symbols(), "{C}");
    }

    #[test]
    fn a_screen_built_anew_keeps_its_pictures() {
        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default(), bevy::time::TimePlugin));
        app.init_asset::<Image>().insert_resource(CardArtDir(std::path::PathBuf::new()));
        app.add_systems(Update, show_card_art);
        let image = app.world_mut().resource_mut::<Assets<Image>>().add(Image::default());
        let id = image.id();
        let bolt = || CardArt::of("Lightning Bolt");
        let node = app.world_mut().spawn((bolt(), ImageNode { image: image.clone(), ..default() })).id();
        drop(image);
        app.update();
        let there = |app: &App| app.world().resource::<Assets<Image>>().contains(id);

        // The new screen has no picture until its nodes have been laid out.
        app.world_mut().despawn(node);
        app.update();
        app.update();
        assert!(there(&app), "gone before the new screen could ask for it");
        for _ in 0..3 {
            app.update();
        }
        assert!(!there(&app), "nobody shows it any more");
    }

    #[test]
    fn art_is_cut_in_the_shape_of_what_it_fills() {
        let wide = middle_of(Rect::new(0.0, 100.0, 400.0, 400.0), Vec2::new(200.0, 100.0));
        assert_eq!(wide, Rect::new(0.0, 150.0, 400.0, 350.0));
        let tall = middle_of(Rect::new(0.0, 0.0, 400.0, 300.0), Vec2::new(50.0, 100.0));
        assert_eq!(tall, Rect::new(125.0, 0.0, 275.0, 300.0));
    }
}
