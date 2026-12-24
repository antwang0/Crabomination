//! What a card looks like: its printings, to choose the one whose picture it
//! has ([`crabomination_art::choose`]). That is looked up and downloaded on
//! threads, so [`Arts`] is what there is of it so far.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use crabomination_art::choose::{self, Art, Found, Sides};

use super::cards;
use super::net::Thought;
use super::screen::{NATIVE, TALL};
use super::{Act, Bench, Do, Over};
use crate::scryfall::{CardArtDir, ImagePrefetch};
use crate::theme::{self, HoverTint, RADIUS_BUTTON, UiFonts};
use crate::ui_button::{Button, Interaction};
use crate::ui_kit::{Look, button, column, note, panel, row, set_text, text, with_node};

const ACROSS: usize = 5;
/// How many are on a page.
const PAGE: usize = 2 * ACROSS;
const WIDTH: f32 = 140.0;
const GAP: f32 = 10.0;

enum Picture {
    Coming(Thought<Option<Image>>),
    There(Handle<Image>),
    Gone,
}

/// The printings of the card that is about, and their pictures.
#[derive(Resource, Default)]
pub(super) struct Arts {
    card: Option<&'static str>,
    found: Vec<Art>,
    asking: Option<Thought<Result<Found, String>>>,
    /// Which page of the search to ask for when these have been seen.
    next: Option<usize>,
    page: usize,
    pictures: HashMap<String, Picture>,
    /// The id of the one it has, if that was chosen.
    chosen: Option<String>,
    /// On its way to being that, or to being as it was.
    choosing: Option<(Option<String>, Thought<Result<(), String>>)>,
    said: String,
}

impl Arts {
    fn of(card: &'static str, chosen: Option<String>) -> Arts {
        let asking = Some(Thought::about(move || choose::arts_of(card, 1)));
        Arts { card: Some(card), asking, next: Some(2), chosen, ..default() }
    }

    fn here(&self) -> impl Iterator<Item = (usize, &Art)> {
        self.found.iter().enumerate().skip(self.page * PAGE).take(PAGE)
    }

    fn pages(&self) -> usize {
        self.found.len().div_ceil(PAGE).max(1)
    }

    /// Take up what the threads have come to. Whether that was anything.
    fn take_up(&mut self, images: &mut Assets<Image>) -> bool {
        let mut news = false;
        if let Some(answer) = self.asking.as_ref().and_then(Thought::answer).cloned() {
            (self.asking, news) = (None, true);
            match answer {
                Ok(found) => {
                    self.next = self.next.filter(|_| found.more);
                    self.found.extend(found.arts);
                }
                Err(why) => (self.next, self.said) = (None, format!("Can't look them up: {why}.")),
            }
        }
        if let Some((id, answer)) = self.choosing.as_ref().and_then(|(id, saved)| Some((id.clone(), saved.answer()?.clone()))) {
            (self.choosing, news) = (None, true);
            self.said = match answer {
                Ok(()) => {
                    let usual = id.is_none();
                    self.chosen = id;
                    if usual { "It looks as it did.".into() } else { "It looks like that wherever you see it.".into() }
                }
                Err(why) => format!("That didn't work: {why}."),
            };
        }
        for picture in self.pictures.values_mut() {
            let Picture::Coming(coming) = &*picture else { continue };
            if let Some(image) = coming.answer() {
                *picture = image.clone().map_or(Picture::Gone, |image| Picture::There(images.add(image)));
                news = true;
            }
        }
        news
    }

    /// Ask for what this page still needs. Whether that was anything.
    fn ask(&mut self) -> bool {
        let new: Vec<Art> =
            self.here().map(|(_, art)| art).filter(|art| !self.pictures.contains_key(&art.id)).cloned().collect();
        let mut asked = !new.is_empty();
        for art in new {
            let id = art.id.clone();
            self.pictures.insert(id, Picture::Coming(Thought::about(move || read(&art.picture().ok()?))));
        }
        // The rest of the printings before the last page of these is up.
        if let (Some(card), Some(page), None) = (self.card, self.next, &self.asking)
            && self.page + 2 >= self.pages()
        {
            self.asking = Some(Thought::about(move || choose::arts_of(card, page)));
            self.next = Some(page + 1);
            asked = true;
        }
        asked
    }
}

fn read(jpeg: &[u8]) -> Option<Image> {
    let image = image::load_from_memory(jpeg).ok()?;
    Some(Image::from_dynamic(image, true, RenderAssetUsages::RENDER_WORLD))
}

/// Look up the card the bench asks about, and go on with what that needs.
pub(super) fn look_up(
    bench: Res<Bench>,
    mut arts: ResMut<Arts>,
    dir: Option<Res<CardArtDir>>,
    images: Option<ResMut<Assets<Image>>>,
) {
    let (Some(dir), Some(mut images)) = (dir, images) else { return };
    let Some(Over::Art(card)) = &bench.over else {
        if arts.card.is_some() {
            *arts = Arts::default();
        }
        return;
    };
    if arts.card != Some(card) {
        *arts = Arts::of(card, choose::chosen(&dir.0, card));
    }
    let now = arts.bypass_change_detection();
    // Both, whatever the first says.
    if now.take_up(&mut images) | now.ask() {
        arts.set_changed();
    }
}

/// What the buttons of the choice do.
pub(super) fn act(
    mut todo: MessageReader<Do>,
    mut arts: ResMut<Arts>,
    dir: Option<Res<CardArtDir>>,
    prefetch: Option<Res<ImagePrefetch>>,
) {
    for Do(act) in todo.read() {
        let art = match *act {
            Act::TurnArt(by) => {
                arts.page = arts.page.saturating_add_signed(by as isize).min(arts.pages() - 1);
                continue;
            }
            Act::Art(i) => match arts.found.get(i) {
                Some(art) => Some(art.clone()),
                None => continue,
            },
            Act::UsualArt => None,
            _ => continue,
        };
        // One at a time: they are of the same files.
        let (Some(dir), Some(prefetch), None) = (&dir, &prefetch, &arts.choosing) else { continue };
        let Some(card) = arts.card.and_then(|name| cards::ready()?.get(name)) else { continue };
        let sides = Sides { front: card.name, back: (card.make)().back_face.map(|back| back.name) };
        let (dir, progress, id) = (dir.0.clone(), prefetch.0.clone(), art.as_ref().map(|art| art.id.clone()));
        arts.said = "Getting it…".into();
        arts.choosing = Some((id, Thought::about(move || choose::choose(&dir, sides, art.as_ref(), &progress))));
    }
}

#[derive(Component)]
pub(super) struct ArtGrid;

#[derive(Component)]
pub(super) enum ArtSays {
    Status,
    Page,
}

/// The frame of it; [`draw`] fills it in.
pub(super) fn spawn(p: &mut ChildSpawnerCommands, f: &UiFonts, name: &str) {
    let mut choice = panel(p, f, name, |p| {
        p.spawn(note(f, "Choose what it looks like. It is only for you to see: others have their own."));
        p.spawn((
            Node {
                flex_wrap: FlexWrap::Wrap,
                align_content: AlignContent::FlexStart,
                column_gap: Val::Px(GAP),
                row_gap: Val::Px(GAP),
                flex_grow: 1.0,
                min_height: Val::Px(0.0),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            bevy::ui_widgets::ScrollArea,
            ArtGrid,
        ));
        p.spawn(Node { flex_shrink: 0.0, ..row(8.0) }).with_children(|r| {
            r.spawn((text(f, "", 14.0, theme::text_body()), Node { flex_grow: 1.0, ..default() }, ArtSays::Status));
            button(r, f, "Previous", Look::Faint, Act::TurnArt(-1));
            r.spawn((note(f, ""), ArtSays::Page));
            button(r, f, "Next", Look::Faint, Act::TurnArt(1));
            button(r, f, "Usual Art", Look::Plain, Act::UsualArt);
            button(r, f, "Close", Look::Primary, Act::CloseOver);
        });
    });
    choice.insert(super::screen::OPAQUE);
    with_node(choice, |mut n| {
        n.width = Val::Px(ACROSS as f32 * (WIDTH + GAP) - GAP + 34.0);
        n.height = Val::Px(620.0);
        n.max_height = Val::Percent(100.0);
    });
}

pub(super) fn draw(
    mut commands: Commands,
    arts: Res<Arts>,
    fonts: Res<UiFonts>,
    grid: Query<(Entity, Ref<ArtGrid>)>,
    mut says: Query<(&ArtSays, &mut Text)>,
) {
    let Ok((grid, new)) = grid.single() else { return };
    if !arts.is_changed() && !new.is_added() {
        return;
    }
    for (says, mut text) in &mut says {
        set_text(&mut text, match says {
            ArtSays::Status if arts.said.is_empty() && arts.found.is_empty() => {
                if arts.asking.is_some() { "Looking up its printings…" } else { "There is no other picture of it." }
            }
            ArtSays::Status => &arts.said,
            ArtSays::Page => "",
        });
        if matches!(says, ArtSays::Page) && arts.pages() > 1 {
            set_text(&mut text, &format!("{} of {}", arts.page + 1, arts.pages()));
        }
    }
    commands.entity(grid).despawn_related::<Children>().with_children(|p| {
        for (i, art) in arts.here() {
            let chosen = arts.chosen.as_ref() == Some(&art.id);
            printing(p, &fonts, i, art, arts.pictures.get(&art.id), chosen);
        }
    });
}

fn printing(p: &mut ChildSpawnerCommands, f: &UiFonts, i: usize, art: &Art, picture: Option<&Picture>, chosen: bool) {
    let idle = if chosen { theme::ACCENT_GOLD } else { Color::NONE };
    p.spawn((
        Button,
        Node {
            width: Val::Px(WIDTH),
            padding: UiRect::all(Val::Px(3.0)),
            border_radius: BorderRadius::all(RADIUS_BUTTON),
            flex_shrink: 0.0,
            ..column(2.0)
        },
        BackgroundColor(idle),
        HoverTint { idle, hot: theme::ACCENT_GOLD.with_alpha(0.6) },
        Act::Art(i),
    ))
    .with_children(|tile| {
        let whole = Node {
            width: Val::Percent(100.0),
            height: Val::Px((WIDTH - 6.0) * TALL),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        };
        let mut shown = tile.spawn((whole, BackgroundColor(theme::PANEL_BG_RAISED), Pickable::IGNORE));
        match picture {
            Some(Picture::There(image)) => _ = shown.insert(ImageNode::new(image.clone())),
            Some(Picture::Gone) => _ = shown.with_child(note(f, "No picture")),
            _ => _ = shown.with_child(note(f, "…")),
        }
        let ink = if chosen { Color::srgb(0.1, 0.08, 0.02) } else { theme::TEXT_PRIMARY };
        tile.spawn((Node { height: Val::Px(30.0), overflow: Overflow::clip(), ..column(0.0) }, Pickable::IGNORE))
            .with_children(|c| {
                c.spawn((text(f, art.set.clone(), 11.0, ink), TextLayout::no_wrap()));
                c.spawn((text(f, art.about.clone(), 11.0, ink), TextLayout::no_wrap()));
            });
    });
}

/// On a card in the grid while the pointer is on it: the way here.
#[derive(Component)]
pub(super) struct ArtChip;

pub(super) fn chip(tile: &mut ChildSpawnerCommands, f: &UiFonts, name: &'static str, extra: impl Bundle) {
    if !NATIVE {
        return;
    }
    tile.spawn((
        Button,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(8.0),
            bottom: Val::Px(8.0),
            padding: UiRect::axes(Val::Px(9.0), Val::Px(3.0)),
            border_radius: BorderRadius::all(Val::Px(6.0)),
            display: Display::None,
            ..default()
        },
        BackgroundColor(theme::PANEL_BG_SUNKEN),
        HoverTint::new(theme::PANEL_BG_SUNKEN),
        Act::ChooseArt(name),
        ArtChip,
        extra,
    ))
    .with_child(text(f, "Art", 13.0, theme::TEXT_PRIMARY));
}

/// The pointer on the chip isn't on the card.
pub(super) fn show_chips(
    changed: Query<(), (Changed<Interaction>, Or<(With<ArtChip>, With<Act>)>)>,
    mut chips: Query<(&Interaction, &ChildOf, &mut Node), With<ArtChip>>,
    tiles: Query<&Interaction, Without<ArtChip>>,
) {
    if changed.is_empty() {
        return;
    }
    for (on_it, tile, mut node) in &mut chips {
        let on = |i: &Interaction| *i != Interaction::None;
        crate::ui_kit::show(&mut node, on(on_it) || tiles.get(tile.parent()).is_ok_and(on));
    }
}
