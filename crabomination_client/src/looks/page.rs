//! Your Look, the page where you pick the cards whose art is on your
//! portrait, your playmat and the backs of your cards. The menu opens it.

use bevy::prelude::*;
use crabomination::look::Look;

use crate::config::{ConfigStore, update_store};
use crate::deck_tile::CardArt;
use crate::menu::{AppState, MenuFields};
use crate::theme::{self, HoverTint, RADIUS_BUTTON, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{self as ui, FieldFocus, Pick, TextField, button, column, note, row, set_text, text, text_field};

pub(super) struct LookPagePlugin;

impl Plugin for LookPagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LookPage>()
            .add_systems(OnExit(AppState::Menu), |mut page: ResMut<LookPage>| page.open = false)
            .add_systems(
                Update,
                (press, search, draw_page, draw_parts, draw_cards).chain().run_if(in_state(AppState::Menu)),
            )
            .add_systems(OnExit(AppState::Menu), draw_page.after(press));
    }
}

/// Opens the page.
#[derive(Component)]
pub struct YourLookButton;

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Part {
    #[default]
    Portrait,
    Mat,
    Back,
}

impl Part {
    const ALL: [Part; 3] = [Part::Portrait, Part::Mat, Part::Back];

    fn label(self) -> &'static str {
        match self {
            Part::Portrait => "Portrait",
            Part::Mat => "Playmat",
            Part::Back => "Card Back",
        }
    }

    /// What it is where no card is picked.
    fn usual(self) -> &'static str {
        match self {
            Part::Portrait => "Your initial",
            Part::Mat => "Plain felt",
            Part::Back => "The koi",
        }
    }

    fn of(self, look: &Look) -> &str {
        match self {
            Part::Portrait => &look.portrait,
            Part::Mat => &look.mat,
            Part::Back => &look.back,
        }
    }

    fn set(self, look: &mut Look, card: &str) {
        let place = match self {
            Part::Portrait => &mut look.portrait,
            Part::Mat => &mut look.mat,
            Part::Back => &mut look.back,
        };
        *place = card.into();
    }

    /// Cards to begin with, before anything is typed.
    fn ideas(self) -> &'static [&'static str] {
        match self {
            Part::Portrait => &[
                "Ruin Crab",
                "Hedron Crab",
                "Charix, the Raging Isle",
                "Goblin Guide",
                "Snapcaster Mage",
                "Dark Confidant",
                "Serra Angel",
                "Birds of Paradise",
                "Jace, the Mind Sculptor",
                "Liliana of the Veil",
                "Chandra, Torch of Defiance",
                "Teferi, Hero of Dominaria",
                "Ragavan, Nimble Pilferer",
                "Thalia, Guardian of Thraben",
                "Sheoldred, the Apocalypse",
            ],
            Part::Mat => &[
                "Island",
                "Forest",
                "Mountain",
                "Plains",
                "Swamp",
                "Misty Rainforest",
                "Scalding Tarn",
                "Polluted Delta",
                "Ancient Tomb",
                "Wasteland",
                "Celestial Colonnade",
                "Raging Ravine",
                "Field of the Dead",
                "Cabal Coffers",
                "Maze of Ith",
            ],
            Part::Back => &[
                "Black Lotus",
                "Sol Ring",
                "Brainstorm",
                "Ponder",
                "Lightning Bolt",
                "Counterspell",
                "Dark Ritual",
                "Swords to Plowshares",
                "Blood Moon",
                "Rhystic Study",
                "Sylvan Library",
                "Aether Vial",
                "Chalice of the Void",
                "Ensnaring Bridge",
                "Damnation",
            ],
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct LookPage {
    open: bool,
    part: Part,
    /// What is typed to look for a card.
    typed: String,
    /// The cards it finds, or the ideas.
    cards: Vec<&'static str>,
}

impl LookPage {
    pub(crate) fn open(&mut self) {
        *self = LookPage { open: true, ..default() };
    }
}

/// How many cards are shown at most. Each is a picture to download.
const SHOWN: usize = 24;

#[derive(Component)]
struct Root;
#[derive(Component)]
struct Parts;
#[derive(Component)]
struct Cards;
#[derive(Component)]
struct SearchField;
/// The line over the cards.
#[derive(Component)]
struct About;

#[derive(Component, Clone, PartialEq, Debug)]
enum Act {
    Show(Part),
    /// Have this card for it, or none.
    Use(&'static str),
    Others,
    Close,
}

fn press(
    keyboard: Res<ButtonInput<KeyCode>>,
    focus: Res<FieldFocus>,
    opens: Query<&Interaction, (Changed<Interaction>, With<YourLookButton>)>,
    acts: Query<(&Interaction, &Act), Changed<Interaction>>,
    mut page: ResMut<LookPage>,
    mut store: ResMut<ConfigStore>,
) {
    if opens.iter().any(|i| *i == Interaction::Pressed) {
        page.open();
        return;
    }
    if !page.open {
        return;
    }
    if keyboard.just_pressed(KeyCode::Escape) && !focus.has_keys() {
        page.open = false;
    }
    let Some((_, act)) = acts.iter().find(|(i, _)| **i == Interaction::Pressed) else { return };
    match act {
        Act::Show(part) => page.part = *part,
        Act::Use(card) => update_store(&mut store, |config| page.part.set(&mut config.look.mine, card)),
        Act::Others => update_store(&mut store, |config| config.look.others = !config.look.others),
        Act::Close => page.open = false,
    }
}

/// Find the cards for what is typed, or for the part that is shown.
fn search(
    fields: Query<&TextField, With<SearchField>>,
    mut page: ResMut<LookPage>,
    mut found_for: Local<Option<(Part, String, bool)>>,
) {
    if !page.open {
        *found_for = None;
        return;
    }
    if let Some(field) = fields.iter().next()
        && page.typed != field.text
    {
        page.typed = field.text.clone();
    }
    let typed = page.typed.trim().to_string();
    // Reading them all takes a moment, and is only for a search.
    let ready = !typed.is_empty() && crate::deck_builder::cards_ready();
    let now = (page.part, typed, ready);
    if found_for.as_ref() == Some(&now) {
        return;
    }
    page.cards = match now.1.as_str() {
        "" => page.part.ideas().to_vec(),
        typed => crate::deck_builder::find_cards(typed, SHOWN),
    };
    *found_for = Some(now);
}

/// Build the page when it opens, and take it away.
fn draw_page(mut commands: Commands, page: Res<LookPage>, fonts: Res<UiFonts>, roots: Query<Entity, With<Root>>) {
    if page.open != roots.is_empty() {
        return;
    }
    for root in &roots {
        commands.entity(root).despawn();
    }
    if !page.open {
        return;
    }
    let f = &*fonts;
    let whole = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    };
    let back = (whole, BackgroundColor(theme::OVERLAY_BG_HEAVY), GlobalZIndex(theme::layer::MODAL), Root);
    commands.spawn(back).with_children(|root| {
        let window = Node {
            padding: UiRect::all(Val::Px(20.0)),
            width: Val::Px(940.0),
            height: Val::Percent(88.0),
            border_radius: BorderRadius::all(theme::RADIUS_PANEL),
            ..column(12.0)
        };
        root.spawn((window, BackgroundColor(theme::panel_bg()))).with_children(|p| {
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, flex_shrink: 0.0, ..row(16.0) }).with_children(|r| {
                r.spawn(Node { flex_shrink: 1.0, ..column(4.0) }).with_children(|c| {
                    c.spawn(ui::heading(f, "Your Look", 20.0));
                    c.spawn(note(f, "Pick a card, and its art is yours. The players you meet online see it too."));
                });
                button(r, f, "Done", ui::Look::Primary, Act::Close);
            });
            let halves = Node {
                column_gap: Val::Px(20.0),
                flex_grow: 1.0,
                flex_basis: Val::Px(0.0),
                min_height: Val::ZERO,
                ..default()
            };
            p.spawn(halves).with_children(|halves| {
                halves.spawn((Node { width: Val::Px(232.0), flex_shrink: 0.0, ..column(8.0) }, Parts));
                let right = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::ZERO, ..column(10.0) };
                halves.spawn(right).with_children(|c| {
                    c.spawn(Node { flex_shrink: 0.0, ..row(8.0) }).with_children(|r| {
                        let field = TextField {
                            text: String::new(),
                            hint: "Search any card",
                            max: 40,
                            accepts: |ch| !ch.is_control(),
                        };
                        text_field(r, f, field, SearchField);
                    });
                    c.spawn((note(f, ""), About));
                    let cards = Node {
                        flex_wrap: FlexWrap::Wrap,
                        align_content: AlignContent::FlexStart,
                        column_gap: Val::Px(8.0),
                        row_gap: Val::Px(8.0),
                        flex_grow: 1.0,
                        flex_basis: Val::Px(0.0),
                        min_height: Val::ZERO,
                        overflow: Overflow::scroll_y(),
                        ..default()
                    };
                    c.spawn((cards, Cards, bevy::ui_widgets::ScrollArea));
                });
            });
        });
    });
}

/// The three things to pick, as they are now.
#[allow(clippy::too_many_arguments)]
fn draw_parts(
    mut commands: Commands,
    page: Res<LookPage>,
    store: Res<ConfigStore>,
    fonts: Res<UiFonts>,
    server: Res<AssetServer>,
    fields: Res<MenuFields>,
    lists: Query<Entity, With<Parts>>,
    added: Query<(), Added<Parts>>,
    mut drawn: Local<Part>,
) {
    let Ok(list) = lists.single() else { return };
    if added.is_empty() && !store.is_changed() && *drawn == page.part {
        return;
    }
    *drawn = page.part;
    let f = &*fonts;
    let look = &store.0.look;
    let initial = fields.player_name.trim().chars().next().map_or("?".into(), |c| c.to_uppercase().to_string());
    commands.entity(list).despawn_children().with_children(|list| {
        for part in Part::ALL {
            let card = part.of(&look.mine);
            let tile = Node {
                padding: UiRect::all(Val::Px(8.0)),
                border: UiRect::all(Val::Px(1.0)),
                border_radius: BorderRadius::all(RADIUS_BUTTON),
                flex_shrink: 0.0,
                ..row(10.0)
            };
            let mut tile = list.spawn((
                Pick(part == page.part),
                tile,
                BackgroundColor(theme::FIELD_BG),
                BorderColor::all(Color::NONE),
                HoverTint::new(theme::FIELD_BG),
                Act::Show(part),
            ));
            tile.with_children(|tile| {
                sample(tile, f, part, card, &initial, &server);
                let words = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::ZERO, ..column(2.0) };
                tile.spawn((words, Pickable::IGNORE)).with_children(|c| {
                    c.spawn(text(f, part.label(), 15.0, theme::TEXT_PRIMARY));
                    c.spawn(note(f, if card.is_empty() { part.usual() } else { card }));
                });
            });
        }
        ui::switch(list, f, "Others' looks", "Show their playmats and card backs", look.others, Act::Others);
    });
}

/// A small picture of `part` with the art of `card` on it. The portrait of a
/// player without one is their `initial`.
fn sample(p: &mut ChildSpawnerCommands, f: &UiFonts, part: Part, card: &str, initial: &str, server: &AssetServer) {
    let (w, h, radius) = match part {
        Part::Portrait => (64.0, 64.0, Val::Px(10.0)),
        Part::Mat => (92.0, 46.0, Val::Px(6.0)),
        Part::Back => (64.0, 87.0, Val::Px(4.0)),
    };
    let node = Node {
        width: Val::Px(w),
        height: Val::Px(h),
        flex_shrink: 0.0,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        border_radius: BorderRadius::all(radius),
        ..default()
    };
    let mut sample = p.spawn((node, Pickable::IGNORE));
    match (part, card) {
        (Part::Back, "") => _ = sample.insert(ImageNode::new(server.load(crate::card::CARD_BACK_PATH))),
        (Part::Back, card) => _ = sample.insert(ImageNode::new(server.load(crate::card::back::path(card)))),
        (Part::Portrait, "") => {
            sample.insert(BackgroundColor(crate::systems::game_ui::table_awareness::seat_color(0)));
            sample.with_child(text(f, initial, 30.0, Color::srgb(0.08, 0.08, 0.10)));
        }
        (Part::Mat, "") => _ = sample.insert(BackgroundColor(crate::systems::table_tint::tint_color(0))),
        (_, card) => _ = sample.insert((BackgroundColor(theme::PANEL_BG_RAISED), CardArt::of(card))),
    }
}

/// The cards to pick from.
#[allow(clippy::too_many_arguments)]
fn draw_cards(
    mut commands: Commands,
    page: Res<LookPage>,
    store: Res<ConfigStore>,
    fonts: Res<UiFonts>,
    lists: Query<Entity, With<Cards>>,
    added: Query<(), Added<Cards>>,
    mut tiles: Query<(&Act, &mut Pick), Without<Parts>>,
    mut about: Query<&mut Text, With<About>>,
    mut drawn: Local<Vec<&'static str>>,
) {
    let Ok(list) = lists.single() else { return };
    let chosen = page.part.of(&store.0.look.mine);
    let fresh = !added.is_empty();
    if page.is_changed() || fresh {
        let says = match (page.typed.trim(), page.cards.len()) {
            ("", _) => "Some to begin with".to_string(),
            (_, 0) if !crate::deck_builder::cards_ready() => "Looking…".to_string(),
            (typed, 0) => format!("No card is called \"{typed}\""),
            (_, SHOWN) => format!("The first {SHOWN}"),
            (_, n) => ui::count(n, "card"),
        };
        for mut line in &mut about {
            set_text(&mut line, &says);
        }
    }
    let now: Vec<&'static str> = std::iter::once("").chain(page.cards.iter().copied()).collect();
    if *drawn == now && !fresh {
        for (act, mut pick) in &mut tiles {
            if let Act::Use(card) = act {
                pick.set_if_neq(Pick(*card == chosen));
            }
        }
        return;
    }
    let f = &*fonts;
    commands.entity(list).despawn_children().with_children(|list| {
        for &card in &now {
            let tile = Node {
                width: Val::Px(154.0),
                padding: UiRect::all(Val::Px(4.0)),
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::all(RADIUS_BUTTON),
                flex_shrink: 0.0,
                ..column(4.0)
            };
            let mut tile = list.spawn((
                Pick(card == chosen),
                tile,
                BackgroundColor(theme::FIELD_BG),
                BorderColor::all(Color::NONE),
                HoverTint::new(theme::FIELD_BG),
                Act::Use(card),
            ));
            tile.with_children(|tile| {
                let art = Node {
                    height: Val::Px(88.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    ..default()
                };
                let mut art = tile.spawn((art, BackgroundColor(theme::PANEL_BG_RAISED), Pickable::IGNORE));
                if card.is_empty() {
                    art.with_child(text(f, "None", 16.0, theme::text_secondary()));
                } else {
                    art.insert(CardArt::of(card));
                }
                let line = Node { overflow: Overflow::clip(), min_width: Val::ZERO, ..default() };
                let label = if card.is_empty() { page.part.usual() } else { card };
                tile.spawn((line, Pickable::IGNORE))
                    .with_child((text(f, label, 12.0, theme::TEXT_PRIMARY), TextLayout::no_wrap()));
            });
        }
    });
    *drawn = now;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is offered to begin with are cards of the game, and none of
    /// another world's.
    #[test]
    fn the_first_cards_are_real() {
        for part in Part::ALL {
            for card in part.ideas() {
                let mut look = Look::default();
                part.set(&mut look, card);
                assert_eq!(part.of(&look.known()), *card, "{part:?}");
                assert!(!crabomination::is_universes_beyond(card), "{card}");
            }
        }
    }

    /// Picking a card keeps it for the part that is shown; None takes it off.
    #[test]
    fn a_picked_card_is_kept_for_its_part() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<FieldFocus>()
            .init_resource::<LookPage>()
            .insert_resource(ConfigStore(Default::default()))
            .insert_resource(UiFonts::default())
            .add_systems(Update, (press, search, draw_page, draw_cards).chain());
        let click = |app: &mut App, act: Act| {
            let mut buttons = app.world_mut().query::<(Entity, &Act)>();
            let button = buttons.iter(app.world()).find(|(_, a)| **a == act).map(|(e, _)| e);
            let button = button.unwrap_or_else(|| app.world_mut().spawn(act).id());
            app.world_mut().entity_mut(button).insert(Interaction::Pressed);
            app.update();
            if let Ok(mut button) = app.world_mut().get_entity_mut(button) {
                button.insert(Interaction::None);
            }
            app.update();
        };
        let mine = |app: &App| app.world().resource::<ConfigStore>().0.look.mine.clone();
        app.world_mut().spawn((YourLookButton, Interaction::Pressed));
        app.update();
        app.update();
        click(&mut app, Act::Use("Ruin Crab"));
        click(&mut app, Act::Show(Part::Mat));
        click(&mut app, Act::Use("Island"));
        assert_eq!(mine(&app), Look { portrait: "Ruin Crab".into(), mat: "Island".into(), back: String::new() });
        let picked = |app: &mut App| {
            let mut tiles = app.world_mut().query::<(&Act, &Pick)>();
            tiles.iter(app.world()).filter(|(_, p)| p.0).map(|(a, _)| a.clone()).collect::<Vec<_>>()
        };
        assert_eq!(picked(&mut app), [Act::Use("Island")]);
        click(&mut app, Act::Use(""));
        assert_eq!((mine(&app).mat, mine(&app).portrait), (String::new(), "Ruin Crab".to_string()));
        assert_eq!(picked(&mut app), [Act::Use("")]);
        click(&mut app, Act::Close);
        assert_eq!(app.world_mut().query::<&Root>().iter(app.world()).count(), 0);
    }
}
