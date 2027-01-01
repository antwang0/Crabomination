//! Your decks: every decklist that imports is kept, and the menu lists them.
//!
//! A list read from a file or the clipboard was gone the moment the match
//! started; playing it again meant finding the file or copying it again.
//! Each one that imports is now saved as a plain text file under the config
//! directory (`<config>/crabomination/decks/<name>.txt`), named for its
//! commanders, the name an Arena export carries, or the file it came from.
//! "Your Decks" in the menu lists them — a click plays one in the selected
//! format — and the Commander deck picker deals a saved Commander list to
//! any seat, bots included. A list dropped into the folder by hand shows up
//! the same way. The same cards imported twice are saved once. The deck
//! builder ([`crate::deck_builder`]) makes and changes them. A browser has no
//! folder, and keeps them in its storage.

use std::path::Path;
use std::sync::Arc;

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use crate::ui_button::{Button, Interaction};
use crabomination::cube::CardFactory;
use crabomination::format::CommanderKind;

use crate::deck_builder::ToBuild;
use crate::deck_import::{ImportReport, import_deck};
use crate::deck_versions;
#[cfg(not(target_arch = "wasm32"))]
use crate::deck_versions::VERSIONS;
use crate::deck_tile::{DeckFace, colors_of, deck_tile};
use crate::menu::{AppState, ImportedDeck, MenuFields, MenuRoot, MenuStatus, NetMode, PendingNetMode};
use crate::theme::{
    self, BUTTON_DANGER_BG, BUTTON_INFO_BG, BUTTON_NEUTRAL_BG, BUTTON_PRIMARY_BG, HoverTint, RADIUS_BUTTON, RADIUS_PANEL, UiFonts,
};
use crate::systems::hover_tip::HoverTip;
use crate::ui_kit::{column, row, text};

/// One saved decklist.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SavedDeck {
    /// The file's stem, which is how the menu names it.
    pub(crate) name: String,
    pub(crate) text: String,
}

impl SavedDeck {
    /// The deck as "Your Decks" shows it.
    fn listed(self) -> ListedDeck {
        let parsed = crabomination::decklist::parse_decklist(&self.text);
        let cards = parsed.main.len() + parsed.commanders.len();
        let mut about = crate::ui_kit::count(cards, "card");
        if !parsed.unknown.is_empty() {
            about = format!("{about}, {} unknown", parsed.unknown.len());
        }
        let commanders = led_by(&parsed);
        ListedDeck {
            face: DeckFace::of(&parsed.commanders, &parsed.main, Some(colors_of(&parsed.commanders, &parsed.main))),
            about,
            led_by: (!commanders.is_empty() && commanders != self.name).then_some(commanders),
            deck: self,
        }
    }

    /// Its commanders, as a table names the deck: "Krark, the Thumbless + …".
    pub(crate) fn commanders(&self) -> String {
        led_by(&crabomination::decklist::parse_decklist(&self.text))
    }

    /// The deck as a seat of a table that plays that kind of Commander —
    /// `(commanders, main)` — when it is legal there.
    pub(crate) fn commander_seat(&self, kind: CommanderKind) -> Option<(Vec<CardFactory>, Vec<CardFactory>)> {
        let parsed = crabomination::decklist::parse_decklist(&self.text);
        if !parsed.unknown.is_empty() {
            return None;
        }
        parsed.command_list(kind).ok().map(|l| (l.commanders, l.main))
    }
}

/// A saved deck, as the panel shows it.
struct ListedDeck {
    deck: SavedDeck,
    face: DeckFace,
    /// "60 cards", "60 cards, 2 unknown".
    about: String,
    /// Its commanders, if it isn't named for them.
    led_by: Option<String>,
}

fn led_by(deck: &crabomination::decklist::DecklistParse) -> String {
    deck.commanders.iter().map(|f| f().name).collect::<Vec<_>>().join(" + ")
}

/// Where decks are kept, `<config>/crabomination/decks`, or cubes
/// (`crate::cubes`) and the versions of a deck (`crate::deck_versions`), in the same way:
/// a folder, and what its files end in.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct Shelf(std::path::PathBuf, &'static str);

const DECKS: &str = "decks";

#[cfg(not(target_arch = "wasm32"))]
fn ending(what: &str) -> &'static str {
    if what == VERSIONS { "json" } else { "txt" }
}

#[cfg(not(target_arch = "wasm32"))]
impl Shelf {
    #[cfg(not(test))]
    pub(crate) fn open(what: &str) -> Option<Shelf> {
        Some(Shelf(dirs::config_dir()?.join("crabomination").join(what), ending(what)))
    }

    /// The real one is the player's.
    #[cfg(test)]
    pub(crate) fn open(what: &str) -> Option<Shelf> {
        Some(Shelf(std::env::temp_dir().join(format!("crab-{what}-{}", std::process::id())), ending(what)))
    }

    fn file(&self, name: &str) -> std::path::PathBuf {
        self.0.join(format!("{name}.{}", self.1))
    }

    /// What is kept under this name.
    pub(crate) fn get(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.file(name)).ok()
    }

    /// Every deck, in no order.
    pub(crate) fn read(&self) -> Vec<SavedDeck> {
        let Ok(entries) = std::fs::read_dir(&self.0) else { return Vec::new() };
        entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == self.1))
            .filter_map(|path| {
                let name = path.file_stem()?.to_str()?.to_string();
                let text = std::fs::read_to_string(&path).ok()?;
                Some(SavedDeck { name, text })
            })
            .collect()
    }

    /// Written whole and then renamed, so a crash mid-write can't leave half
    /// a list.
    pub(crate) fn write(&self, name: &str, text: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.0)?;
        let part = self.0.join(format!("{name}.{}.part", self.1));
        std::fs::write(&part, text)?;
        std::fs::rename(&part, self.file(name))
    }

    pub(crate) fn rename(&self, from: &str, to: &str) -> std::io::Result<()> {
        std::fs::rename(self.file(from), self.file(to))
    }

    pub(crate) fn remove(&self, name: &str) -> std::io::Result<()> {
        std::fs::remove_file(self.file(name))
    }

    /// For the panel to say.
    pub(crate) fn place(&self) -> String {
        self.0.display().to_string()
    }
}

/// An empty shelf, to this test until it drops it.
#[cfg(test)]
pub(crate) struct TestShelf(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);

#[cfg(test)]
impl TestShelf {
    pub(crate) fn take() -> TestShelf {
        static TAKEN: std::sync::Mutex<()> = std::sync::Mutex::new(());
        TestShelf(TAKEN.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

#[cfg(test)]
impl Drop for TestShelf {
    fn drop(&mut self) {
        for shelf in [DECKS, VERSIONS, crate::cubes::CUBES].into_iter().filter_map(Shelf::open) {
            let _ = std::fs::remove_dir_all(shelf.0);
        }
    }
}

/// The browser's storage, an entry a deck.
#[cfg(target_arch = "wasm32")]
pub(crate) struct Shelf(String);

#[cfg(target_arch = "wasm32")]
impl Shelf {
    pub(crate) fn open(what: &str) -> Option<Shelf> {
        Some(Shelf(format!("{what}/")))
    }

    pub(crate) fn get(&self, name: &str) -> Option<String> {
        crate::storage::load(&format!("{}{name}", self.0))
    }

    pub(crate) fn read(&self) -> Vec<SavedDeck> {
        crate::storage::keys(&self.0)
            .into_iter()
            .filter_map(|key| {
                let text = crate::storage::load(&key)?;
                Some(SavedDeck { name: key[self.0.len()..].to_string(), text })
            })
            .collect()
    }

    pub(crate) fn write(&self, name: &str, text: &str) -> std::io::Result<()> {
        if crate::storage::save(&format!("{}{name}", self.0), text) {
            Ok(())
        } else {
            Err(std::io::Error::other("the browser won't keep it"))
        }
    }

    pub(crate) fn rename(&self, from: &str, to: &str) -> std::io::Result<()> {
        let from = format!("{}{from}", self.0);
        self.write(to, &crate::storage::load(&from).unwrap_or_default())?;
        crate::storage::remove(&from);
        Ok(())
    }

    pub(crate) fn remove(&self, name: &str) -> std::io::Result<()> {
        crate::storage::remove(&format!("{}{name}", self.0));
        Ok(())
    }

    pub(crate) fn place(&self) -> String {
        "Kept in this browser".into()
    }
}

fn shelf() -> std::io::Result<Shelf> {
    Shelf::open(DECKS).ok_or_else(|| std::io::Error::other("no config directory"))
}

/// Every saved deck, by name in any case.
pub(crate) fn load_all() -> Vec<SavedDeck> {
    let mut decks = Shelf::open(DECKS).map(|s| s.read()).unwrap_or_default();
    decks.sort_by_key(|d| d.name.to_lowercase());
    decks
}

/// The saved deck called `name`.
pub(crate) fn find(name: &str) -> Option<SavedDeck> {
    load_all().into_iter().find(|d| d.name == name)
}

/// Keep `text`, an imported list, unless the same cards are already saved.
/// `file` is the path it was read from, when it came from one. Returns the
/// name it is saved under.
pub(crate) fn save(text: &str, file: Option<&Path>) -> std::io::Result<String> {
    save_new(&suggested_name(text, file), text)
}

/// Keep `text` as `name`, or that and a number if there is one already,
/// unless the same cards are saved. Returns the name it is saved under.
pub(crate) fn save_new(name: &str, text: &str) -> std::io::Result<String> {
    let key = card_key(text);
    let existing = load_all();
    if let Some(same) = existing.iter().find(|d| card_key(&d.text) == key) {
        return Ok(same.name.clone());
    }
    let name = unused(&file_safe(name), &existing);
    shelf()?.write(&name, text)?;
    deck_versions::begin(&name, text);
    Ok(name)
}

/// `base`, or "`base` (2)" and so on until no deck has it.
fn unused(base: &str, existing: &[SavedDeck]) -> String {
    std::iter::once(base.to_string())
        .chain((2..).map(|n| format!("{base} ({n})")))
        .find(|n| !taken(n, existing))
        .expect("an unused name")
}

/// `name`, or it and a number, for a deck that isn't saved yet.
pub(crate) fn new_name(name: &str) -> String {
    unused(&file_safe(name), &load_all())
}

/// Some file systems tell "Burn" from "burn", and some don't.
fn taken(name: &str, existing: &[SavedDeck]) -> bool {
    existing.iter().any(|d| d.name.to_lowercase() == name.to_lowercase())
}

/// Save a deck being edited: `was` is the name it has, if it was saved
/// before, and is saved over. With no `name` it gets one. Another deck's name
/// is refused. Returns the name it is saved under, or why it isn't.
pub(crate) fn save_as(name: &str, text: &str, was: Option<&str>) -> Result<String, String> {
    let mut others = load_all();
    others.retain(|d| Some(d.name.as_str()) != was);
    let name = if name.trim().is_empty() {
        unused(&file_safe(&suggested_name(text, None)), &others)
    } else {
        file_safe(name)
    };
    if taken(&name, &others) {
        return Err(format!("You have another deck called \"{name}\"."));
    }
    let before = was.and_then(find);
    let save = || {
        let shelf = shelf()?;
        // Renamed first: on a disk that can't tell "burn" from "Burn",
        // removing the old one afterwards would remove the new one.
        if let Some(before) = before.as_ref().filter(|before| before.name != name) {
            shelf.rename(&before.name, &name)?;
            deck_versions::rename(&before.name, &name);
        }
        shelf.write(&name, text)
    };
    save().map_err(|e| format!("Can't save it: {e}."))?;
    match before {
        Some(before) => deck_versions::add(&name, &before.text, text),
        None => deck_versions::begin(&name, text),
    }
    Ok(name)
}

/// Delete a saved deck, and its versions.
pub(crate) fn delete(deck: &SavedDeck) -> std::io::Result<()> {
    shelf()?.remove(&deck.name)?;
    deck_versions::remove(&deck.name);
    Ok(())
}

/// The cards a list names, each with the board it is on, in a fixed order —
/// two lists with the same key are the same deck however they were written.
pub(crate) fn card_key(text: &str) -> Vec<(usize, &'static str)> {
    let parsed = crabomination::decklist::parse_decklist(text);
    let mut key: Vec<(usize, &'static str)> = [&parsed.commanders, &parsed.main, &parsed.sideboard]
        .into_iter()
        .enumerate()
        .flat_map(|(board, cards)| cards.iter().map(move |f| (board, f().name)))
        .collect();
    key.sort_unstable();
    key
}

/// What to call a list: the name an Arena export's `About` header gives it,
/// else its commanders, else the file it came from (unless that is the
/// menu's default `deck.txt`), else its most-played spell.
pub(crate) fn suggested_name(text: &str, file: Option<&Path>) -> String {
    let mut lines = text.lines().map(str::trim);
    if lines.by_ref().any(|l| l.eq_ignore_ascii_case("about"))
        && let Some(name) = lines.take_while(|l| !l.is_empty()).find_map(|l| l.strip_prefix("Name "))
        && !name.trim().is_empty()
    {
        return name.trim().to_string();
    }
    let parsed = crabomination::decklist::parse_decklist(text);
    let commanders = match parsed.commander_list() {
        Ok(list) => list.commanders,
        Err(_) => parsed.commanders.clone(),
    };
    if !commanders.is_empty() {
        return commanders.iter().map(|f| f().name).collect::<Vec<_>>().join(" + ");
    }
    if let Some(stem) = file.and_then(|f| f.file_stem()).and_then(|s| s.to_str())
        && !["deck", "decklist", "list"].contains(&stem.to_lowercase().as_str())
    {
        return stem.to_string();
    }
    let mut counts: Vec<(&'static str, usize)> = Vec::new();
    for def in parsed.main.iter().map(|f| f()).filter(|d| !d.is_land()) {
        match counts.iter_mut().find(|(n, _)| *n == def.name) {
            Some((_, c)) => *c += 1,
            None => counts.push((def.name, 1)),
        }
    }
    // The first listed of the most-played, so a list names the same way
    // every time.
    let top = counts.iter().rev().max_by_key(|(_, c)| *c).map(|(n, _)| *n);
    match top {
        Some(card) => format!("{card} deck"),
        None => "Imported deck".to_string(),
    }
}

/// `name` as a file name every desktop accepts: no path separators or
/// reserved characters, no leading dot, not empty, not too long.
pub(crate) fn file_safe(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.').trim();
    let cleaned: String = cleaned.chars().take(80).collect();
    if cleaned.is_empty() { "Imported deck".to_string() } else { cleaned }
}

// ── The "Your Decks" overlay ────────────────────────────────────────────────

/// "Your Decks" in the menu's decklist section.
#[derive(Component)]
pub(crate) struct SavedDecksButton;

/// The overlay's state: open or not, the decks it lists, and the deck whose
/// Delete was pressed once (a second press deletes it).
#[derive(Resource, Default)]
pub(crate) struct SavedDecksPanel {
    open: bool,
    decks: Vec<ListedDeck>,
    confirm_delete: Option<usize>,
}

#[derive(Component)]
pub(crate) struct SavedDecksRoot;

#[derive(Component)]
pub(crate) struct PlayDeckRow(usize);

/// Opens the deck in the deck builder.
#[derive(Component)]
pub(crate) struct EditDeckButton(usize);

/// Opens it there on its versions.
#[derive(Component)]
pub(crate) struct DeckVersionsButton(usize);

#[derive(Component)]
pub(crate) struct NewDeckButton;

#[derive(Component)]
pub(crate) struct DeleteDeckButton(usize);

#[derive(Component)]
pub(crate) struct CloseDecksButton;

impl SavedDecksPanel {
    /// Open over the decks on disk now.
    pub(crate) fn open(&mut self) {
        *self = SavedDecksPanel { open: true, ..default() };
        self.list();
    }

    fn list(&mut self) {
        self.decks = load_all().into_iter().map(SavedDeck::listed).collect();
        self.confirm_delete = None;
    }
}

/// "Your Decks" opens the overlay.
pub(crate) fn open_saved_decks(
    q: Query<&Interaction, (Changed<Interaction>, With<SavedDecksButton>)>,
    mut panel: ResMut<SavedDecksPanel>,
) {
    if q.iter().any(|i| *i == Interaction::Pressed) {
        panel.open();
    }
}

/// Leaving the menu closes the overlay (it goes with the menu).
pub(crate) fn close_saved_decks(mut panel: ResMut<SavedDecksPanel>) {
    panel.open = false;
}

/// Rebuild the overlay whenever what it shows changes.
pub(crate) fn sync_saved_decks(
    mut commands: Commands,
    panel: Res<SavedDecksPanel>,
    fields: Res<MenuFields>,
    ui_fonts: Res<UiFonts>,
    roots: Query<Entity, With<SavedDecksRoot>>,
) {
    if !panel.is_changed() && !fields.is_changed() {
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }
    if panel.open {
        spawn_panel(&mut commands, &ui_fonts, &panel, fields.format.label());
    }
}

const COLUMNS: f32 = 4.0;
const TILE: f32 = 200.0;
const GAP: f32 = 10.0;

fn spawn_panel(commands: &mut Commands, ui_fonts: &UiFonts, panel: &SavedDecksPanel, format: &str) {
    let tf = &|size: f32| ui_fonts.tf(size);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(theme::OVERLAY_BG_HEAVY),
            GlobalZIndex(theme::layer::MODAL),
            SavedDecksRoot,
            MenuRoot,
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(10.0),
                    padding: UiRect::all(Val::Px(20.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(RADIUS_PANEL),
                    ..default()
                },
                BackgroundColor(theme::PANEL_BG_RAISED),
                BorderColor::all(theme::ACCENT_GOLD),
            ))
            .with_children(|p| {
                p.spawn((Text::new("Your decks"), ui_fonts.title(22.0), TextColor(theme::ACCENT_GOLD)));
                let note = if panel.decks.is_empty() {
                    "None yet. Build one, and it is kept here, like the decklists you paste or open.".to_string()
                } else {
                    format!("Click a deck to play it as {format}.")
                };
                p.spawn((Text::new(note), tf(13.0), TextColor(theme::text_body())));
                p.spawn((
                    Node {
                        width: Val::Px(COLUMNS * TILE + (COLUMNS - 1.0) * GAP),
                        flex_wrap: FlexWrap::Wrap,
                        align_content: AlignContent::FlexStart,
                        column_gap: Val::Px(GAP),
                        row_gap: Val::Px(GAP),
                        max_height: Val::Px(440.0),
                        min_height: Val::Px(0.0),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                    bevy::ui_widgets::ScrollArea,
                ))
                .with_children(|list| {
                    for (i, deck) in panel.decks.iter().enumerate() {
                        saved_tile(list, ui_fonts, i, deck, panel.confirm_delete == Some(i));
                    }
                });
                p.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(10.0),
                    ..default()
                })
                .with_children(|row| {
                    let place = Shelf::open(DECKS).map(|s| s.place()).unwrap_or_default();
                    row.spawn((
                        crate::keybinds::esc_text(format!("{place} · Esc closes")),
                        tf(12.0),
                        TextColor(theme::text_muted()),
                        Node { flex_grow: 1.0, flex_shrink: 1.0, ..default() },
                    ));
                    panel_button(row, tf, "New Deck", BUTTON_PRIMARY_BG, NewDeckButton);
                    panel_button(row, tf, "Close", BUTTON_INFO_BG, CloseDecksButton);
                });
            });
        });
}

fn panel_button(
    row: &mut ChildSpawnerCommands,
    tf: &impl Fn(f32) -> TextFont,
    label: &str,
    bg: Color,
    marker: impl Component,
) {
    row.spawn((
        Button,
        Node {
            padding: UiRect::axes(Val::Px(18.0), Val::Px(8.0)),
            border_radius: BorderRadius::all(RADIUS_BUTTON),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(bg),
        HoverTint::new(bg),
        marker,
        children![(Text::new(label), tf(15.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE)],
    ));
}

/// A deck's tile, to press and play, with an Edit under it, its Versions, and a
/// Delete that asks once.
fn saved_tile(l: &mut ChildSpawnerCommands, f: &UiFonts, i: usize, listed: &ListedDeck, confirming: bool) {
    l.spawn(Node { width: Val::Px(TILE), flex_shrink: 0.0, ..column(4.0) }).with_children(|cell| {
        let name = &listed.deck.name;
        let mut tile = deck_tile(cell, f, TILE, &listed.face, name, &listed.about, None);
        tile.insert(PlayDeckRow(i));
        // The name may be cut short.
        tile.insert(HoverTip::new(match &listed.led_by {
            Some(commanders) => format!("{name}: {commanders}"),
            None => name.clone(),
        }));
        cell.spawn(row(4.0)).with_children(|r| {
            let mut side = |label: &str, bg: Color, marker: Side| {
                let mut button = r.spawn((
                    Button,
                    Node {
                        padding: UiRect::vertical(Val::Px(4.0)),
                        border_radius: BorderRadius::all(RADIUS_BUTTON),
                        justify_content: JustifyContent::Center,
                        flex_grow: 1.0,
                        flex_basis: Val::Px(0.0),
                        ..default()
                    },
                    BackgroundColor(bg),
                    HoverTint::new(bg),
                    children![text(f, label, 12.0, theme::TEXT_PRIMARY)],
                ));
                match marker {
                    Side::Edit => button.insert(EditDeckButton(i)),
                    Side::Versions => button.insert(DeckVersionsButton(i)),
                    Side::Delete => button.insert(DeleteDeckButton(i)),
                };
            };
            side("Edit", BUTTON_NEUTRAL_BG, Side::Edit);
            side("Versions", BUTTON_NEUTRAL_BG, Side::Versions);
            let (label, bg) = if confirming { ("Delete?", BUTTON_DANGER_BG) } else { ("Delete", BUTTON_NEUTRAL_BG) };
            side(label, bg, Side::Delete);
        });
    });
}

enum Side {
    Edit,
    Versions,
    Delete,
}

/// A row plays its deck in the menu's format — or, when the deck can't play
/// there, closes the overlay on the import report saying why. Edit and New
/// Deck go to the deck builder. Delete asks once and then removes the file;
/// Close or Esc closes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_saved_decks(
    mut commands: Commands,
    mut panel: ResMut<SavedDecksPanel>,
    mut next_state: ResMut<NextState<AppState>>,
    mut pending: ResMut<PendingNetMode>,
    mut status: ResMut<MenuStatus>,
    mut report: ResMut<ImportReport>,
    mut build: ResMut<ToBuild>,
    fields: Res<MenuFields>,
    mut keys: MessageReader<KeyboardInput>,
    play_q: Query<(&Interaction, &PlayDeckRow), Changed<Interaction>>,
    edit_q: Query<(&Interaction, &EditDeckButton), Changed<Interaction>>,
    versions_q: Query<(&Interaction, &DeckVersionsButton), Changed<Interaction>>,
    new_q: Query<&Interaction, (Changed<Interaction>, With<NewDeckButton>)>,
    delete_q: Query<(&Interaction, &DeleteDeckButton), Changed<Interaction>>,
    close_q: Query<&Interaction, (Changed<Interaction>, With<CloseDecksButton>)>,
) {
    let esc = keys.read().any(|k| k.state.is_pressed() && k.logical_key == Key::Escape);
    if !panel.open {
        return;
    }
    if esc || close_q.iter().any(|i| *i == Interaction::Pressed) {
        panel.open = false;
        return;
    }
    for (interaction, del) in &delete_q {
        if *interaction != Interaction::Pressed {
            continue;
        }
        if panel.confirm_delete != Some(del.0) {
            panel.confirm_delete = Some(del.0);
            continue;
        }
        if let Some(ListedDeck { deck, .. }) = panel.decks.get(del.0) {
            match delete(deck) {
                Ok(()) => status.0 = format!("Deleted \"{}\".", deck.name),
                Err(e) => status.0 = format!("Can't delete \"{}\": {e}", deck.name),
            }
        }
        panel.list();
    }
    if new_q.iter().any(|i| *i == Interaction::Pressed) {
        *build = ToBuild::New;
        next_state.set(AppState::DeckBuilder);
        return;
    }
    if let Some((_, DeckVersionsButton(i))) = versions_q.iter().find(|(i, _)| **i == Interaction::Pressed)
        && let Some(listed) = panel.decks.get(*i)
    {
        *build = ToBuild::Versions(listed.deck.clone());
        next_state.set(AppState::DeckBuilder);
        return;
    }
    let edit = edit_q.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, row)| row.0);
    let play = play_q.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, row)| row.0);
    let Some(deck) = edit.or(play).and_then(|i| panel.decks.get(i)).map(|d| d.deck.clone()) else { return };
    if edit.is_some() {
        *build = ToBuild::Saved(deck);
        next_state.set(AppState::DeckBuilder);
        return;
    }
    match import_deck(&deck.text, fields.format) {
        Ok(imported) => {
            status.0.clear();
            commands.insert_resource(ImportedDeck { name: deck.name, ..imported });
            pending.0 = Some((NetMode::LocalBot, fields.format));
            next_state.set(AppState::InGame);
        }
        Err(problems) => {
            status.0 = format!("\"{}\": {}", deck.name, problems.summary);
            report.show(problems, ToBuild::Saved(deck));
            panel.open = false;
        }
    }
}

/// A shared saved-deck name, as a Commander seat's choice holds it.
pub(crate) type DeckName = Arc<str>;

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        load_all().into_iter().map(|d| d.name).collect()
    }

    const BURN: &str = "20 Mountain\n4 Lightning Bolt\n4 Lava Spike\n4 Rift Bolt\n4 Chain Lightning\n";

    /// An import is saved once however often it comes back, named for what
    /// it is, and a different list under a taken name gets a numbered one.
    #[test]
    fn an_imported_list_is_saved_once_under_a_name_that_fits() {
        let _shelf = TestShelf::take();
        assert_eq!(save(BURN, None).unwrap(), "Lightning Bolt deck");
        // Same cards, written another way: no second copy.
        let reordered = "4 Chain Lightning\n4x Rift Bolt\n4 Lava Spike\n4 Lightning Bolt\n20 Mountain\n";
        assert_eq!(save(reordered, None).unwrap(), "Lightning Bolt deck");
        assert_eq!(names().len(), 1);
        // A different list whose best name is taken.
        let more = format!("{BURN}4 Lightning Bolt\n");
        assert_eq!(save(&more, None).unwrap(), "Lightning Bolt deck (2)");
        // The same cards with some moved to the sideboard are another deck.
        let moved = BURN.replace("4 Lava Spike\n", "") + "\nSideboard\n4 Lava Spike\n";
        assert_eq!(save(&moved, None).unwrap(), "Lightning Bolt deck (3)");
        delete(&find("Lightning Bolt deck (3)").unwrap()).unwrap();
        // A file's own name; the menu's default deck.txt says nothing.
        let mono = "40 Forest\n";
        assert_eq!(save(mono, Some(Path::new("/tmp/Green Stompy.txt"))).unwrap(), "Green Stompy");
        assert_eq!(names(), ["Green Stompy", "Lightning Bolt deck", "Lightning Bolt deck (2)"]);
        assert_eq!(load_all()[1].text, BURN, "saved as it was imported");
    }

    /// Saving an edited deck saves over it, under its new name if it has one,
    /// and never over another deck.
    #[test]
    fn an_edited_deck_is_saved_over_itself_and_no_other() {
        let _shelf = TestShelf::take();
        assert_eq!(save_as("Burn", BURN, None).unwrap(), "Burn");
        assert_eq!(save_as("Burn", "1 Shock\n", Some("Burn")).unwrap(), "Burn");
        assert_eq!(find("Burn").unwrap().text, "1 Shock\n");
        assert_eq!(save_as("burn", "2 Shock\n", Some("Burn")).unwrap(), "burn");
        assert_eq!(save_as("Red/Deck", "3 Shock\n", Some("burn")).unwrap(), "Red_Deck");
        assert_eq!((names(), find("Red_Deck").unwrap().text), (vec!["Red_Deck".to_string()], "3 Shock\n".into()));

        let why = save_as("red_deck", BURN, None).unwrap_err();
        assert_eq!(why, "You have another deck called \"red_deck\".");
        assert_eq!(find("Red_Deck").unwrap().text, "3 Shock\n");
        // Without a name it gets one.
        assert_eq!(save_as(" ", BURN, None).unwrap(), "Lightning Bolt deck");
        // Deleted behind the builder's back, it is saved anew.
        delete(&find("Red_Deck").unwrap()).unwrap();
        assert_eq!(save_as("Red", BURN, Some("Red_Deck")).unwrap(), "Red");
    }

    #[test]
    fn a_list_is_named_by_its_header_or_its_commanders() {
        let arena = "About\nName Izzet: Burn/Tempo?\n\nDeck\n4 Lightning Bolt\n";
        assert_eq!(suggested_name(arena, None), "Izzet: Burn/Tempo?");
        assert_eq!(file_safe(&suggested_name(arena, None)), "Izzet_ Burn_Tempo_");
        let cmdr = "Commander\n1 Atraxa, Praetors' Voice\n\nDeck\n1 Sol Ring\n";
        assert_eq!(suggested_name(cmdr, Some(Path::new("deck.txt"))), "Atraxa, Praetors' Voice");
        assert_eq!(suggested_name("40 Forest\n", Some(Path::new("deck.txt"))), "Imported deck");
        assert_eq!(file_safe(" ..hidden "), "hidden");
    }

    /// A stock Commander list written out and read back is a pod seat; a
    /// 60-card list isn't.
    #[test]
    fn a_saved_commander_list_is_a_pod_seat() {
        let stock = crabomination::pod::target_decks()[4];
        let mut text = String::from("Commander\n");
        for f in stock.commanders {
            text.push_str(&format!("1 {}\n", f().name));
        }
        text.push_str("\nDeck\n");
        for f in stock.main {
            text.push_str(&format!("1 {}\n", f().name));
        }
        let mut deck = SavedDeck { name: "Krark".into(), text };
        let (commanders, main) = deck.commander_seat(CommanderKind::Commander).expect("a legal list");
        assert_eq!(commanders.len(), 2);
        assert_eq!(commanders.len() + main.len(), 100);
        let both = "Krark, the Thumbless + Rograkh, Son of Rohgahh";
        let listed = deck.clone().listed();
        assert_eq!((listed.about.as_str(), listed.led_by.as_deref()), ("100 cards", Some(both)));
        assert_eq!((listed.face.card, listed.face.symbols()), (Some("Krark, the Thumbless"), "{R}".into()));
        deck.name = both.into();
        assert_eq!(deck.listed().led_by, None, "not the name twice");
        let burn = SavedDeck { name: "Burn".into(), text: BURN.into() };
        assert!(burn.commander_seat(CommanderKind::Commander).is_none());
        let listed = burn.listed();
        assert_eq!((listed.about.as_str(), listed.face.card), ("36 cards", Some("Lightning Bolt")));
    }
}
