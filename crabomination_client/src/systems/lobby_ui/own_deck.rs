//! The deck you bring to a table: your seat says which it is, and a button
//! there opens all of yours to choose from.

use bevy::prelude::*;

use super::{Act, Stage, View, Visit};
use crate::deck_import::import_deck;
use crate::deck_tile::{DeckFace, colors_of, deck_tile, without_colors};
use crate::menu::{MatchFormat, MenuFields};
use crate::net_plugin::LobbyState;
use crate::saved_decks::SavedDeck;
use crate::systems::hover_tip::HoverTip;
use crate::theme::{self, UiFonts};
use crate::ui_kit::{Look, button, note, panel, row, with_node};

/// One of your saved decks, for the format of the table.
pub(super) struct OwnDeck {
    pub(super) saved: SavedDeck,
    /// What the table calls it: by its commanders, or by its name.
    pub(super) label: String,
    pub(super) face: DeckFace,
}

/// Your saved decks that can be played in `format`.
pub(super) fn own_decks(format: MatchFormat) -> Vec<OwnDeck> {
    let own = |saved: SavedDeck| {
        let (commanders, main, label) = match format {
            MatchFormat::Commander(kind) => {
                let (commanders, main) = saved.commander_seat(kind)?;
                (commanders, main, saved.commanders())
            }
            // One of Commander may be legal in the others, but is not for them.
            _ if !saved.commanders().is_empty() => return None,
            _ => (Vec::new(), import_deck(&saved.text, format).ok()?.main, saved.name.clone()),
        };
        let face = DeckFace::of(&commanders, &main, Some(colors_of(&commanders, &main)));
        Some(OwnDeck { saved, label, face })
    };
    crate::saved_decks::load_all().into_iter().filter_map(own).collect()
}

/// The deck that a table calls `label`, by a card of it. One of yours has its
/// colors too.
pub(super) fn face_of(label: &str, decks: &[OwnDeck]) -> DeckFace {
    if let Some(deck) = decks.iter().find(|d| d.label == label) {
        return deck.face.clone();
    }
    let commander = label.split(" + ").next().and_then(crabomination::catalog::lookup_by_name);
    DeckFace { card: commander.map(|def| def.name), colors: None }
}

#[derive(Component)]
pub(super) struct Chooser;

/// Four of them to a row.
const TILE: f32 = 172.0;
const GAP: f32 = 8.0;

/// Show the decks over the table while the player chooses one.
pub(super) fn show_chooser(
    mut commands: Commands,
    mut visit: ResMut<Visit>,
    lobby: Res<LobbyState>,
    fields: Res<MenuFields>,
    fonts: Res<UiFonts>,
    keyboard: Res<ButtonInput<KeyCode>>,
    shown: Query<Entity, With<Chooser>>,
) {
    let there = visit.view == Some(View::Table(Stage::Open));
    if visit.choosing && (!there || keyboard.just_pressed(KeyCode::Escape)) {
        visit.choosing = false;
    }
    if visit.choosing != shown.is_empty() {
        return;
    }
    if !visit.choosing {
        for e in &shown {
            commands.entity(e).despawn();
        }
        return;
    }
    let playing = lobby.joined.as_ref().and_then(|(info, me)| super::screen::own_label(info, *me));
    let file = std::path::Path::new(fields.deck_path.trim()).file_name().unwrap_or_default().to_string_lossy();
    chooser(&mut commands, &fonts, &visit.decks, playing, &file);
}

fn chooser(commands: &mut Commands, f: &UiFonts, decks: &[OwnDeck], playing: Option<&str>, file: &str) {
    let whole = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    };
    let root = (whole, BackgroundColor(theme::OVERLAY_BG_HEAVY), GlobalZIndex(theme::layer::MODAL), Chooser);
    commands.spawn(root).with_children(|root| {
        let window = panel(root, f, "Your deck", |p| {
            p.spawn((
                Node {
                    width: Val::Px(4.0 * TILE + 3.0 * GAP),
                    max_height: Val::Px(480.0),
                    min_height: Val::ZERO,
                    flex_wrap: FlexWrap::Wrap,
                    align_content: AlignContent::FlexStart,
                    column_gap: Val::Px(GAP),
                    row_gap: Val::Px(GAP),
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
                bevy::ui_widgets::ScrollArea,
            ))
            .with_children(|list| {
                let mark = |on: bool| on.then_some("Playing");
                let any = DeckFace::default();
                deck_tile(list, f, TILE, &any, "Deal Me One", "one of the game's decks", mark(playing.is_none()))
                    .insert(Act::PlayStock);
                for (i, deck) in decks.iter().enumerate() {
                    let name = without_colors(&deck.saved.name);
                    // Its name says it, unless it is named otherwise.
                    let detail = if deck.label == deck.saved.name { "" } else { &deck.label };
                    let mark = mark(playing == Some(&*deck.label));
                    let mut tile = deck_tile(list, f, TILE, &deck.face, name, detail, mark);
                    tile.insert(Act::PlaySaved(i));
                    if !detail.is_empty() {
                        tile.insert(HoverTip::new(format!("{}: {detail}", deck.saved.name)));
                    }
                }
            });
            if decks.is_empty() {
                p.spawn(note(f, "Decks that you save are listed here, if they can be played at this table."));
            }
            p.spawn(Node { flex_shrink: 0.0, ..row(8.0) }).with_children(|r| {
                button(r, f, "Paste a Decklist", Look::Plain, Act::PlayPasted);
                if super::screen::NATIVE && !file.is_empty() {
                    button(r, f, format!("Open {file}"), Look::Plain, Act::PlayFile);
                }
                r.spawn(Node { flex_grow: 1.0, ..default() });
                button(r, f, "Close", Look::Plain, Act::ChooseDeck(false));
            });
        });
        with_node(window, |mut n| n.max_height = Val::Vh(98.0));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seats_deck_shows_its_commander() {
        let face = face_of("Krenko, Mob Boss + Nobody", &[]);
        assert_eq!((face.card, face.colors), (Some("Krenko, Mob Boss"), None));
        assert_eq!(face_of("Tuesday's brew", &[]), DeckFace::default());
        let own = OwnDeck {
            saved: SavedDeck { name: "Tuesday's brew".into(), text: String::new() },
            label: "Tuesday's brew".into(),
            face: DeckFace { card: Some("Shock"), colors: None },
        };
        assert_eq!(face_of("Tuesday's brew", &[own]).card, Some("Shock"));
    }
}
