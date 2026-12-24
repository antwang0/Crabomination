//! Your cubes: lists of cards to draft from, or to be dealt decks of, in place
//! of the built-in cube (`crabomination::own_cube`). "Cube" in the menu and at
//! a table you host opens them. A list is pasted from the clipboard, as
//! CubeCobra and other sites export them, and kept beside the decks
//! ([`Shelf`]), `<config>/crabomination/cubes/<name>.txt`.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use crabomination::own_cube::OwnCube;

use crate::menu::{AppState, MenuFields};
use crate::saved_decks::{DeckName, Shelf, file_safe};
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{
    FieldFocus, Look, Pick, TextField, button, column, count, note, panel, pick, row, set_text, text, text_field,
    with_node,
};

/// The folder they are in.
pub(crate) const CUBES: &str = "cubes";

/// The cube called `name`, if it is still there.
pub(crate) fn find(name: &str) -> Option<OwnCube> {
    let saved = Shelf::open(CUBES)?.read().into_iter().find(|c| c.name == name)?;
    Some(OwnCube::read(&saved.name, &saved.text).ok()?.0)
}

/// Every cube, by name, and how many cards it has.
fn load_all() -> Vec<(DeckName, usize)> {
    let saved = Shelf::open(CUBES).map(|shelf| shelf.read()).unwrap_or_default();
    let mut cubes: Vec<(DeckName, usize)> = saved
        .iter()
        .filter_map(|c| Some((c.name.as_str().into(), OwnCube::read(&c.name, &c.text).ok()?.0.cards.len())))
        .collect();
    cubes.sort_by_key(|(name, _)| name.to_lowercase());
    cubes
}

/// Keep the cube that `text` lists as `name`, over the one that had it. Returns
/// what it is called, and a line about it; or why it isn't a cube.
fn keep(name: &str, text: &str) -> Result<(DeckName, String), String> {
    if text.trim().is_empty() {
        return Err("The clipboard has no text. Copy your cube's list first, a card a line.".into());
    }
    let name = if name.trim().is_empty() { "Your cube".into() } else { file_safe(name) };
    let (cube, unknown) = OwnCube::read(&name, text).map_err(|why| format!("Not a cube: {why}."))?;
    let shelf = Shelf::open(CUBES).ok_or("There is no folder to keep it in.")?;
    shelf.write(&name, &cube.list()).map_err(|e| format!("Can't save it: {e}."))?;
    let mut line = format!("{name} has {}.", count(cube.cards.len(), "card"));
    if !unknown.is_empty() {
        let names: Vec<&str> = unknown.iter().take(4).map(|u| u.name.as_str()).collect();
        let more = if unknown.len() > names.len() { "…" } else { "" };
        let some = count(unknown.len(), "card");
        line += &format!(" {some} of the list can't be found, and aren't in it: {}{more}", names.join(", "));
    }
    Ok((name.as_str().into(), line))
}

impl MenuFields {
    /// The cube that is picked, unless it is the built-in one.
    pub(crate) fn own_cube(&self) -> Option<OwnCube> {
        find(self.cube.as_deref()?)
    }
}

/// What the button that opens them says.
pub(crate) fn chosen(fields: &MenuFields) -> &str {
    fields.cube.as_deref().unwrap_or(BUILT_IN)
}

const BUILT_IN: &str = "Built-in Cube";

/// Opens the panel.
#[derive(Component)]
pub(crate) struct CubesButton;
/// Its label.
#[derive(Component)]
pub(crate) struct ChosenCube;

/// The panel, while it is open.
#[derive(Resource, Default)]
struct CubesPanel {
    open: bool,
    cubes: Vec<(DeckName, usize)>,
    /// What came of the last thing pressed.
    said: String,
    /// Its Delete was pressed once; again deletes it.
    sure: Option<DeckName>,
}

#[derive(Component)]
struct Root;
#[derive(Component)]
struct NameField;

#[derive(Component, Clone, PartialEq)]
enum Act {
    /// Play this one, or the built-in cube.
    Choose(Option<DeckName>),
    Delete(DeckName),
    Paste,
    Close,
}

pub(crate) struct CubesPlugin;

impl Plugin for CubesPlugin {
    fn build(&self, app: &mut App) {
        let here = |s: Res<State<AppState>>| matches!(s.get(), AppState::Menu | AppState::Lobby);
        app.init_resource::<CubesPanel>()
            .add_systems(OnExit(AppState::Menu), close)
            .add_systems(OnExit(AppState::Lobby), close)
            .add_systems(Update, (open, act, sync, say_chosen).chain().run_if(here));
    }
}

fn open(buttons: Query<&Interaction, (Changed<Interaction>, With<CubesButton>)>, mut cubes: ResMut<CubesPanel>) {
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        *cubes = CubesPanel { open: true, cubes: load_all(), ..default() };
    }
}

fn close(mut cubes: ResMut<CubesPanel>, mut commands: Commands, roots: Query<Entity, With<Root>>) {
    cubes.open = false;
    for root in &roots {
        commands.entity(root).despawn();
    }
}

fn act(
    pressed: Query<(&Interaction, &Act), Changed<Interaction>>,
    names: Query<&TextField, With<NameField>>,
    mut keys: MessageReader<KeyboardInput>,
    focus: Res<FieldFocus>,
    mut clipboard: ResMut<bevy::clipboard::Clipboard>,
    mut waiting: Local<Option<bevy::clipboard::ClipboardRead>>,
    mut cubes: ResMut<CubesPanel>,
    mut fields: ResMut<MenuFields>,
) {
    let esc = keys.read().any(|k| k.state.is_pressed() && k.logical_key == Key::Escape);
    if !cubes.open {
        *waiting = None;
        return;
    }
    if esc && !focus.has_keys() {
        cubes.open = false;
        return;
    }
    // A browser takes a while to hand it over.
    if let Some(read) = waiting.as_mut()
        && let Some(pasted) = read.poll_result()
    {
        *waiting = None;
        let name = names.iter().next().map_or("", |field| field.text.as_str());
        match keep(name, &pasted.unwrap_or_default()) {
            Ok((name, line)) => {
                cubes.said = line;
                fields.cube = Some(name);
                cubes.cubes = load_all();
            }
            Err(why) => cubes.said = why,
        }
    }
    let Some((_, act)) = pressed.iter().find(|(i, _)| **i == Interaction::Pressed) else { return };
    let sure = cubes.sure.take();
    match act {
        Act::Choose(cube) => {
            fields.cube = cube.clone();
            cubes.open = false;
        }
        Act::Delete(name) if sure.as_ref() != Some(name) => cubes.sure = Some(name.clone()),
        Act::Delete(name) => {
            if let Err(e) = Shelf::open(CUBES).map_or(Ok(()), |shelf| shelf.remove(name)) {
                cubes.said = format!("Can't delete it: {e}.");
            }
            if fields.cube.as_ref() == Some(name) {
                fields.cube = None;
            }
            cubes.cubes = load_all();
        }
        Act::Paste => *waiting = Some(clipboard.fetch_text()),
        Act::Close => cubes.open = false,
    }
}

fn say_chosen(fields: Res<MenuFields>, mut labels: Query<&mut Text, With<ChosenCube>>) {
    for mut label in &mut labels {
        set_text(&mut label, chosen(&fields));
    }
}

/// Build the panel anew when what it shows changes.
fn sync(
    mut commands: Commands,
    cubes: Res<CubesPanel>,
    fields: Res<MenuFields>,
    fonts: Res<UiFonts>,
    roots: Query<Entity, With<Root>>,
    names: Query<&TextField, With<NameField>>,
) {
    if !cubes.is_changed() {
        return;
    }
    let typed = names.iter().next().map_or(String::new(), |field| field.text.clone());
    for root in &roots {
        commands.entity(root).despawn();
    }
    if !cubes.open {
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
    commands.spawn((whole, BackgroundColor(theme::OVERLAY_BG_HEAVY), GlobalZIndex(theme::layer::MODAL), Root)).with_children(
        |root| {
            let window = panel(root, f, "Cubes", |p| {
                p.spawn(note(f, "A cube is a pile of cards to draft from, or to be dealt decks of."));
                let list = Node { max_height: Val::Vh(44.0), overflow: Overflow::scroll_y(), ..column(4.0) };
                p.spawn((list, bevy::ui_widgets::ScrollArea)).with_children(|list| {
                    let picked = |cube: Option<&DeckName>| Pick(cube == fields.cube.as_ref());
                    let wide = |mut n: Mut<Node>| {
                        n.flex_grow = 1.0;
                        n.flex_shrink = 1.0;
                    };
                    let mut own = pick(list, f, BUILT_IN, Some("Powerful cards from all of the game"), Act::Choose(None));
                    own.insert(picked(None));
                    for (name, cards) in &cubes.cubes {
                        list.spawn(Node { flex_shrink: 0.0, ..row(6.0) }).with_children(|r| {
                            let about = count(*cards, "card");
                            let mut cube = pick(r, f, name, Some(&about), Act::Choose(Some(name.clone())));
                            cube.insert(picked(Some(name)));
                            with_node(cube, wide);
                            let sure = cubes.sure.as_ref() == Some(name);
                            button(r, f, if sure { "Delete?" } else { "Delete" }, Look::Quiet, Act::Delete(name.clone()));
                        });
                    }
                });
                p.spawn(text(f, "Add one of your own", 14.0, theme::ACCENT_GOLD));
                p.spawn(row(8.0)).with_children(|r| {
                    let field = TextField { text: typed, hint: "Its name", max: 40, accepts: |ch| !ch.is_control() };
                    text_field(r, f, field, NameField);
                    button(r, f, "Paste Its List", Look::Primary, Act::Paste);
                });
                p.spawn(note(f, "Copy the list first: a card a line, as CubeCobra and other sites export it."));
                if !cubes.said.is_empty() {
                    p.spawn(text(f, cubes.said.clone(), 13.0, theme::ACCENT_ORANGE));
                }
                p.spawn(Node { justify_content: JustifyContent::FlexEnd, ..row(8.0) })
                    .with_children(|r| {
                        button(r, f, "Close", Look::Plain, Act::Close);
                    });
            });
            with_node(window, |mut n| n.width = Val::Px(520.0));
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saved_decks::TestShelf;

    #[test]
    fn a_pasted_list_becomes_a_cube() {
        let _shelf = TestShelf::take();
        assert!(keep("Mine", " ").unwrap_err().contains("clipboard"));
        assert!(keep("Mine", "1 Shock\n").unwrap_err().starts_with("Not a cube"));
        let mut names: Vec<&str> =
            crabomination::draft::DraftPool::Cube.factories().iter().map(|make| make().name).take(120).collect();
        names.push("No Such Card, Surely");
        let (name, line) = keep(" My/Cube ", &names.join("\n")).unwrap();
        assert_eq!(&*name, "My_Cube");
        assert!(line.starts_with("My_Cube has 1") && line.contains("1 card of the list"), "{line}");
        let mut fields = MenuFields { cube: Some(name), ..default() };
        let cube = fields.own_cube().unwrap();
        assert_eq!(load_all(), [("My_Cube".into(), cube.cards.len())]);
        // One that is gone is the built-in one.
        fields.cube = Some("gone".into());
        assert!(fields.own_cube().is_none());
    }
}
