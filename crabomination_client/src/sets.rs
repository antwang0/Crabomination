//! The set to draft or to open packs of: a list of all those the game can make
//! boosters of (`crabomination::boosters`), to search in. The menu, a table you
//! host and the deck builder open it with a [`SetButton`], and what is picked
//! is kept for the next time ([`MenuFields::set`]).

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use crabomination::boosters::{self, Boosters, SetCode};
use crabomination::decklist::fold_name;
use crabomination::fra_mode::SealedSet;

use crate::menu::{AppState, MenuFields};
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{
    FieldEntered, FieldFocus, Look, Pick, TextField, button, button_with, column, count, note, panel, pick, row, set_text,
    text, text_field, with_node,
};

/// What a set's packs are to a Sealed table or pool: those of the two sets that
/// the nets learned from are as they saw them.
pub(crate) fn sealed(code: SetCode) -> SealedSet {
    [SealedSet::Sos, SealedSet::Fra].into_iter().find(|set| set.code() == code).unwrap_or(SealedSet::Printed(code))
}

/// A set's name, without the line it is from: "Battle for Baldur's Gate".
pub(crate) fn short(code: SetCode) -> String {
    let title = code.title();
    title.split_once(": ").map_or(&*title, |(_, name)| name).into()
}

/// The set of the config's `code`, or the one the game is newest to.
pub(crate) fn last_picked(code: &str) -> SetCode {
    SetCode::new(code).filter(|code| boosters::of(*code).is_some()).unwrap_or_else(|| SealedSet::Sos.code())
}

/// A set was picked.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub(crate) struct SetPicked(pub(crate) SetCode);

/// Opens the list.
#[derive(Component)]
pub(crate) struct SetButton;
/// A text that says which is picked.
#[derive(Component)]
pub(crate) struct ChosenSet;

/// A button that says which set is picked, and opens the list.
pub(crate) fn set_button(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    button_with(p, f, "", Look::Plain, SetButton, ChosenSet);
}

/// The list, while it is open.
#[derive(Resource, Default)]
pub(crate) struct SetPicker {
    open: bool,
    /// The one marked in it.
    now: Option<SetCode>,
}

impl SetPicker {
    /// Open it with `now` marked.
    pub(crate) fn open(&mut self, now: SetCode) {
        *self = SetPicker { open: true, now: Some(now) };
    }
}

/// Run condition: the keys aren't the list's.
pub(crate) fn not_picking(picker: Option<Res<SetPicker>>, mut wait: Local<u8>) -> bool {
    crate::ui_kit::keys_are_free(picker.is_some_and(|picker| picker.open), &mut wait)
}

#[derive(Component)]
struct Root;
#[derive(Component)]
struct Search;
#[derive(Component)]
struct List;

#[derive(Component, Clone, Copy)]
enum Act {
    Pick(SetCode),
    /// Any of them.
    Surprise,
    Close,
}

pub(crate) struct SetsPlugin;

impl Plugin for SetsPlugin {
    fn build(&self, app: &mut App) {
        let here = |s: Res<State<AppState>>| matches!(s.get(), AppState::Menu | AppState::Lobby | AppState::DeckBuilder);
        app.init_resource::<SetPicker>()
            .add_message::<SetPicked>()
            .add_systems(OnExit(AppState::Menu), close)
            .add_systems(OnExit(AppState::Lobby), close)
            .add_systems(OnExit(AppState::DeckBuilder), close)
            .add_systems(Update, (open, act, keep, sync, list, say_chosen).chain().run_if(here));
    }
}

fn open(
    buttons: Query<&Interaction, (Changed<Interaction>, With<SetButton>)>,
    fields: Res<MenuFields>,
    mut picker: ResMut<SetPicker>,
) {
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        picker.open(fields.set);
    }
}

fn close(mut picker: ResMut<SetPicker>, mut commands: Commands, roots: Query<Entity, With<Root>>) {
    picker.open = false;
    for root in &roots {
        commands.entity(root).despawn();
    }
}

/// The sets that `words` are of, the newest first; one by its code before the
/// others.
fn like(words: &str) -> Vec<&'static Boosters> {
    let words = fold_name(words.trim());
    let mut found: Vec<&Boosters> = boosters::sets()
        .iter()
        .filter(|one| one.set.code == words || fold_name(one.set.name).contains(&words) || one.set.released.starts_with(&words))
        .collect();
    found.sort_by_key(|one| one.set.code != words);
    found
}

fn act(
    pressed: Query<(&Interaction, &Act), Changed<Interaction>>,
    search: Query<&TextField, With<Search>>,
    mut entered: MessageReader<FieldEntered>,
    mut keys: MessageReader<KeyboardInput>,
    focus: Res<FieldFocus>,
    mut picker: ResMut<SetPicker>,
    mut picked: MessageWriter<SetPicked>,
) {
    let esc = keys.read().any(|k| k.state.is_pressed() && k.logical_key == Key::Escape);
    let entered = entered.read().find_map(|e| search.get(e.0).ok());
    if !picker.open {
        return;
    }
    let pressed = pressed.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, act)| *act);
    let first = || Some(Act::Pick(like(&entered?.text).first()?.code()));
    let act = pressed.or_else(first).or((esc && !focus.has_keys()).then_some(Act::Close));
    let code = match act {
        None => return,
        Some(Act::Close) => None,
        Some(Act::Pick(code)) => Some(code),
        Some(Act::Surprise) => {
            use rand::seq::IndexedRandom;
            boosters::sets().choose(&mut rand::rng()).map(Boosters::code)
        }
    };
    picker.open = false;
    picked.write_batch(code.map(SetPicked));
}

/// Keep what is picked for the next time.
fn keep(
    mut picked: MessageReader<SetPicked>,
    mut fields: ResMut<MenuFields>,
    mut config: ResMut<crate::config::ConfigStore>,
) {
    for SetPicked(code) in picked.read() {
        fields.set = *code;
        crate::config::update_store(&mut config, |c| c.gameplay.set = code.as_str().into());
    }
}

fn say_chosen(fields: Res<MenuFields>, mut labels: Query<&mut Text, With<ChosenSet>>) {
    for mut label in &mut labels {
        set_text(&mut label, fields.set.title());
    }
}

fn sync(
    mut commands: Commands,
    picker: Res<SetPicker>,
    fonts: Res<UiFonts>,
    roots: Query<Entity, With<Root>>,
    #[cfg(not(target_arch = "wasm32"))] mut focus: ResMut<FieldFocus>,
) {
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
        let window = panel(root, f, "Which set?", |p| {
            let field = TextField { text: String::new(), hint: "A set's name, code or year", max: 40, accepts: |c| !c.is_control() };
            let mut field = text_field(p, f, field, Search);
            // Not every device has keys to type with, and those that do go there.
            #[cfg(not(target_arch = "wasm32"))]
            {
                focus.0 = Some(field.id());
            }
            with_node(field.reborrow(), |mut n| (n.flex_shrink, n.flex_grow, n.flex_basis) = (0.0, 0.0, Val::Auto));
            let rows = Node { min_height: Val::Px(0.0), flex_grow: 1.0, overflow: Overflow::scroll_y(), ..column(3.0) };
            p.spawn((rows, bevy::ui_widgets::ScrollArea, List));
            p.spawn(note(f, "Fifteen cards a pack, as rare as they were in the set's own."));
            p.spawn(Node { flex_shrink: 0.0, justify_content: JustifyContent::SpaceBetween, ..row(8.0) }).with_children(|r| {
                button(r, f, "Surprise Me", Look::Plain, Act::Surprise);
                button(r, f, "Cancel", Look::Quiet, Act::Close);
            });
        });
        with_node(window, |mut n| (n.width, n.height, n.max_height) = (Val::Px(500.0), Val::Percent(100.0), Val::Px(760.0)));
    });
}

/// "ZEN · 2009 · 229 cards", and how many of them the game doesn't have.
fn about(one: &Boosters) -> String {
    let missing = match one.missing {
        0 => String::new(),
        n => format!(" · {n} more aren't in the game yet"),
    };
    let year = one.set.released.get(..4).unwrap_or_default();
    format!("{} · {year} · {}{missing}", one.set.code.to_uppercase(), count(one.len(), "card"))
}

/// The sets for what is typed.
fn list(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    picker: Res<SetPicker>,
    search: Query<&TextField, (With<Search>, Changed<TextField>)>,
    list: Query<Entity, With<List>>,
) {
    let (Ok(search), Ok(list)) = (search.single(), list.single()) else { return };
    commands.entity(list).insert(ScrollPosition::default()).despawn_related::<Children>().with_children(|p| {
        let found = like(&search.text);
        for one in &found {
            let mut row = pick(p, &fonts, one.set.name, Some(&about(one)), Act::Pick(one.code()));
            row.insert(Pick(picker.now == Some(one.code())));
            with_node(row, |mut n| n.flex_shrink = 0.0);
        }
        if found.is_empty() {
            p.spawn(text(&fonts, "No set like that has enough of its cards in the game to open packs of it.", 13.0, theme::text_muted()));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_is_found_by_its_name_code_or_year() {
        let names = |words: &str| like(words).into_iter().map(|one| one.set.name).collect::<Vec<_>>();
        assert_eq!(names("zen").first(), Some(&"Zendikar"), "its code comes first");
        assert!(names("zendikar").contains(&"Zendikar Rising") && names("2009").contains(&"Zendikar"));
        assert_eq!(names("").len(), boosters::sets().len());
        assert!(names("no such set").is_empty());
        assert_eq!(last_picked("zen").title(), "Zendikar");
        assert_eq!(last_picked("abcd"), last_picked(""), "one that isn't there is as good as none");
        assert_eq!((sealed(last_picked("fra")), sealed(last_picked("zen"))), (SealedSet::Fra, SealedSet::Printed(last_picked("zen"))));
    }
}
