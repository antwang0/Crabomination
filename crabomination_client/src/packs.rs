//! The packs of Jumpstart (`crabomination::jumpstart`) to pick two of: for the
//! games here from the menu ([`MenuFields::packs`]), and for one's seat at a table.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use crabomination::jumpstart::{self, THEMES, Theme};

use crate::deck_tile::{DeckFace, deck_tile};
use crate::menu::{AppState, MenuFields};
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{Look, button, button_with, panel, row, set_text, text, with_node};

/// These were picked; `None`: any two.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub(crate) struct PacksPicked(pub(crate) Option<[usize; 2]>);

/// Opens the packs for the games of the menu.
#[derive(Component)]
pub(crate) struct PacksButton;
/// A text that says what the menu has.
#[derive(Component)]
pub(crate) struct PacksText;

pub(crate) fn packs_button(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    button_with(p, f, "", Look::Plain, PacksButton, PacksText);
}

/// The packs, while they are open.
#[derive(Resource, Default)]
pub(crate) struct PackPicker {
    open: bool,
    /// What is picked of them so far. One can be picked twice.
    picked: Vec<usize>,
}

impl PackPicker {
    pub(crate) fn open(&mut self, now: Option<[usize; 2]>) {
        *self = PackPicker { open: true, picked: now.map(Vec::from).unwrap_or_default() };
    }

    /// Another, in place of the first of two.
    fn pick(&mut self, pack: usize) {
        if self.picked.len() == 2 {
            self.picked.remove(0);
        }
        self.picked.push(pack);
    }
}

#[derive(Component)]
struct Root;
/// Says what is picked.
#[derive(Component)]
struct Line;
/// The button that is for when there are two.
#[derive(Component)]
struct Done;

#[derive(Component, Clone, Copy, PartialEq)]
enum Act {
    Pick(usize),
    Take,
    Surprise,
    Close,
}

pub(crate) struct PacksPlugin;

impl Plugin for PacksPlugin {
    fn build(&self, app: &mut App) {
        let here = |s: Res<State<AppState>>| matches!(s.get(), AppState::Menu | AppState::Lobby);
        app.init_resource::<PackPicker>()
            .add_message::<PacksPicked>()
            .add_systems(OnExit(AppState::Menu), close)
            .add_systems(OnExit(AppState::Lobby), close)
            .add_systems(Update, (open, act, keep, sync, mark, say).chain().run_if(here));
    }
}

fn open(
    buttons: Query<&Interaction, (Changed<Interaction>, With<PacksButton>)>,
    fields: Res<MenuFields>,
    mut picker: ResMut<PackPicker>,
) {
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        picker.open(fields.packs);
    }
}

fn close(mut picker: ResMut<PackPicker>, mut commands: Commands, roots: Query<Entity, With<Root>>) {
    picker.open = false;
    for root in &roots {
        commands.entity(root).despawn();
    }
}

fn act(
    pressed: Query<(&Interaction, &Act), Changed<Interaction>>,
    mut keys: MessageReader<KeyboardInput>,
    mut picker: ResMut<PackPicker>,
    mut picked: MessageWriter<PacksPicked>,
) {
    let esc = keys.read().any(|k| k.state.is_pressed() && k.logical_key == Key::Escape);
    if !picker.open {
        return;
    }
    let pressed = pressed.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, act)| *act);
    match pressed.or(esc.then_some(Act::Close)) {
        None => return,
        Some(Act::Pick(pack)) => return picker.pick(pack),
        Some(Act::Take) => match picker.picked[..] {
            [a, b] => _ = picked.write(PacksPicked(Some([a, b]))),
            _ => return,
        },
        Some(Act::Surprise) => _ = picked.write(PacksPicked(None)),
        Some(Act::Close) => {}
    }
    picker.open = false;
}

/// Keep what is picked for the games of the menu, where it is for one of those.
fn keep(mut picked: MessageReader<PacksPicked>, state: Res<State<AppState>>, mut fields: ResMut<MenuFields>) {
    for PacksPicked(packs) in picked.read() {
        if *state.get() == AppState::Menu {
            fields.packs = *packs;
        }
    }
}

fn say(fields: Res<MenuFields>, mut texts: Query<&mut Text, With<PacksText>>) {
    for mut text in &mut texts {
        set_text(&mut text, fields.packs.map_or("Any Two".into(), jumpstart::name));
    }
}

const TILE: f32 = 146.0;

fn sync(mut commands: Commands, picker: Res<PackPicker>, fonts: Res<UiFonts>, roots: Query<Entity, With<Root>>) {
    if picker.open != roots.is_empty() {
        return;
    }
    for root in &roots {
        commands.entity(root).despawn();
    }
    if !picker.open {
        return;
    }
    let f = &*fonts;
    let whole = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        padding: UiRect::all(Val::Px(16.0)),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    };
    let above = GlobalZIndex(theme::layer::MODAL + 1);
    commands.spawn((whole, BackgroundColor(theme::OVERLAY_BG_HEAVY), above, Root)).with_children(|root| {
        let window = panel(root, f, "Pick two packs", |p| {
            p.spawn((text(f, "", 14.0, theme::text_body()), Line));
            let tiles = Node {
                flex_wrap: FlexWrap::Wrap,
                row_gap: Val::Px(8.0),
                min_height: Val::ZERO,
                flex_shrink: 1.0,
                align_items: AlignItems::FlexStart,
                overflow: Overflow::scroll_y(),
                ..row(8.0)
            };
            p.spawn((tiles, bevy::ui_widgets::ScrollArea)).with_children(|tiles| {
                for (at, theme) in THEMES.iter().enumerate() {
                    let edge = Node {
                        border: UiRect::all(Val::Px(2.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        flex_shrink: 0.0,
                        ..default()
                    };
                    tiles.spawn((edge, BorderColor::all(Color::NONE), Edge(at))).with_children(|edge| {
                        deck_tile(edge, f, TILE, &face(theme), theme.name, "", None).insert(Act::Pick(at));
                    });
                }
            });
            p.spawn(Node { flex_shrink: 0.0, justify_content: JustifyContent::SpaceBetween, ..row(8.0) }).with_children(|r| {
                r.spawn(row(8.0)).with_children(|r| {
                    button(r, f, "Take These", Look::Main, (Act::Take, Done));
                    button(r, f, "Surprise Me", Look::Plain, Act::Surprise);
                });
                button(r, f, "Cancel", Look::Quiet, Act::Close);
            });
        });
        // Six to a row, a row for each color.
        let width = 6.0 * (TILE + 4.0 + 8.0) + 40.0;
        with_node(window, move |mut n| (n.width, n.max_width, n.max_height) = (Val::Px(width), Val::Percent(100.0), Val::Percent(100.0)));
    });
}

fn face(theme: &Theme) -> DeckFace {
    DeckFace { card: Some(theme.cards[0]), colors: Some(crabomination::mana::ColorSet::single(theme.color)) }
}

/// Around the pack at that place.
#[derive(Component)]
struct Edge(usize);

/// Mark what is picked, and say what it is.
fn mark(
    picker: Res<PackPicker>,
    mut edges: Query<(&Edge, &mut BorderColor)>,
    mut lines: Query<&mut Text, With<Line>>,
    mut done: Query<&mut Node, With<Done>>,
) {
    for (edge, mut border) in &mut edges {
        let color = if picker.picked.contains(&edge.0) { theme::ACCENT_GOLD } else { Color::NONE };
        border.set_if_neq(BorderColor::all(color));
    }
    for mut line in &mut lines {
        set_text(&mut line, match picker.picked[..] {
            [a, b] => format!("{}. Another pack takes the place of the first.", jumpstart::name([a, b])),
            [a] => format!("{}, and? Picking it again gives you two of it.", THEMES[a].name),
            _ => "Twenty cards each, with their own lands. Your deck is both of them, shuffled together.".into(),
        });
    }
    for mut node in &mut done {
        crate::ui_kit::show(&mut node, picker.picked.len() == 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_third_pack_takes_the_place_of_the_first() {
        let mut picker = PackPicker::default();
        picker.open(Some([1, 2]));
        picker.pick(3);
        assert_eq!(picker.picked, [2, 3]);
        picker.open(None);
        picker.pick(4);
        picker.pick(4);
        assert_eq!(picker.picked, [4, 4]);
    }
}
