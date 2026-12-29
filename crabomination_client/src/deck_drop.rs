//! Drop a decklist on the window to open it.
//!
//! A file dropped on the menu opens in the deck builder, which says what is
//! wrong with it, plays it and keeps it. In the deck builder it takes the
//! place of the deck there, as a pasted one does, and at a table it is the
//! deck to play. A replay (`crate::replay::shared`) dropped on the menu is
//! shown. A file that isn't a decklist is said not to be one. Anywhere
//! else, in a match above all, a drop does nothing.
//!
//! The window library reports drops on Windows, macOS and X11. It doesn't on
//! Wayland, where [`wayland`] asks for them itself.

#[cfg(all(target_os = "linux", feature = "wayland"))]
mod wayland;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use bevy::prelude::*;
use bevy::window::FileDragAndDrop;
use crabomination::net::ClientMsg;

use crate::deck_builder::ToBuild;
use crate::menu::{AppState, MenuStatus};
use crate::net_plugin::{LobbyState, NetOutbox};
use crate::theme::{self, UiFonts};

pub(crate) struct DeckDropPlugin;

impl Plugin for DeckDropPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Reading>()
            .init_resource::<crate::replay::Asked>()
            .add_message::<FileDragAndDrop>()
            .add_systems(Update, (start_reading, open_what_was_read, show_hint).chain());
        #[cfg(all(target_os = "linux", feature = "wayland"))]
        app.add_systems(Update, wayland::hear_drops.before(start_reading));
    }
}

/// A decklist out of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DroppedList {
    pub(crate) name: String,
    pub(crate) text: String,
}

/// What came of a dropped file, for the deck builder to take in.
#[derive(Component)]
pub(crate) struct Dropped(pub(crate) Result<DroppedList, String>);

/// The dropped file being read. It may be on a slow disk, and looking up a
/// long list of cards takes a while: not something to hold a frame up with.
#[derive(Resource, Default)]
struct Reading(Option<Mutex<Receiver<Result<DroppedList, String>>>>);

/// Whether there is somewhere for a decklist to go.
fn takes_lists(state: &AppState) -> bool {
    matches!(state, AppState::Menu | AppState::DeckBuilder | AppState::Lobby)
}

fn read_dropped(path: &Path) -> Result<DroppedList, String> {
    let text = crate::deck_import::read_list(path)?;
    if !crate::deck_import::looks_like_a_list(&text) {
        return Err(format!("There's no decklist in {}.", crate::deck_import::file_name(path)));
    }
    Ok(DroppedList { name: crate::saved_decks::suggested_name(&text, Some(path)), text })
}

fn start_reading(
    mut files: MessageReader<FileDragAndDrop>,
    state: Res<State<AppState>>,
    mut reading: ResMut<Reading>,
    mut replay: ResMut<crate::replay::Asked>,
) {
    let dropped = files.read().filter_map(|event| match event {
        FileDragAndDrop::DroppedFile { path_buf, .. } => Some(path_buf.clone()),
        _ => None,
    });
    // Of several at once, one: there is one deck to open.
    let Some(path): Option<PathBuf> = dropped.into_iter().next() else { return };
    if crate::replay::shared::is_one(&path) {
        // Anywhere else there is something to come back to.
        if *state.get() == AppState::Menu {
            replay.0 = Some(path);
        }
        return;
    }
    if !takes_lists(state.get()) || reading.0.is_some() {
        return;
    }
    let (tx, rx) = channel();
    let read = std::thread::Builder::new().name("crab-deck-file".into()).spawn(move || {
        let _ = tx.send(read_dropped(&path));
    });
    match read {
        Ok(_) => reading.0 = Some(Mutex::new(rx)),
        Err(e) => eprintln!("could not start a thread to read a deck: {e}"),
    }
}

#[allow(clippy::too_many_arguments)]
fn open_what_was_read(
    mut commands: Commands,
    mut reading: ResMut<Reading>,
    state: Res<State<AppState>>,
    mut next_state: ResMut<NextState<AppState>>,
    mut to_build: ResMut<ToBuild>,
    mut status: ResMut<MenuStatus>,
    mut lobby: ResMut<LobbyState>,
    outbox: Option<Res<NetOutbox>>,
) {
    let Some(rx) = reading.bypass_change_detection().0.as_ref() else { return };
    let read = match rx.lock().map(|rx| rx.try_recv()) {
        Ok(Err(TryRecvError::Empty)) => return,
        Ok(Ok(read)) => read,
        _ => Err("Can't read that file.".into()),
    };
    reading.0 = None;
    // On the way somewhere else, such as into a match.
    if !matches!(*next_state, NextState::Unchanged) {
        return;
    }
    match (state.get(), read) {
        (AppState::Menu, Ok(DroppedList { name, text })) => {
            status.0.clear();
            *to_build = ToBuild::List { name: Some(name), text };
            next_state.set(AppState::DeckBuilder);
        }
        (AppState::Menu, Err(why)) => status.0 = why,
        (AppState::DeckBuilder, read) => _ = commands.spawn(Dropped(read)),
        (AppState::Lobby, read) => match (read, &outbox) {
            (Ok(DroppedList { name, text }), Some(outbox)) if lobby.joined.is_some() => {
                lobby.last_error = None;
                outbox.submit_msg(ClientMsg::SetLobbyDeck { decklist: text, name });
            }
            (Ok(_), _) => lobby.last_error = Some("join or start a game first, then drop your decklist on it".into()),
            (Err(why), _) => lobby.last_error = Some(why.trim_end_matches('.').into()),
        },
        _ => {}
    }
}

#[derive(Component)]
struct DropHint;

/// While a file is held over the window, what dropping it does.
fn show_hint(
    mut commands: Commands,
    mut files: MessageReader<FileDragAndDrop>,
    state: Res<State<AppState>>,
    ui_fonts: Res<UiFonts>,
    shown: Query<Entity, With<DropHint>>,
) {
    let last = files.read().last();
    let over = matches!(last, Some(FileDragAndDrop::HoveredFile { .. }));
    if (last.is_some() && !over) || !takes_lists(state.get()) {
        for hint in &shown {
            commands.entity(hint).despawn();
        }
        return;
    }
    let Some(FileDragAndDrop::HoveredFile { path_buf, .. }) = last else { return };
    let replay = crate::replay::shared::is_one(path_buf);
    if !shown.is_empty() || (replay && *state.get() != AppState::Menu) {
        return;
    }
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
            GlobalZIndex(theme::layer::TOP_PROMPT),
            Pickable::IGNORE,
            DropHint,
        ))
        .with_children(|root| {
            let does = if replay { "Drop the replay to watch it" } else { "Drop a decklist to open it" };
            let says = (Text::new(does), ui_fonts.title(28.0), TextColor(theme::ACCENT_GOLD));
            let panel = Node { padding: UiRect::axes(Val::Px(36.0), Val::Px(24.0)), ..default() };
            root.spawn((panel, BackgroundColor(theme::PANEL_BG_RAISED), Pickable::IGNORE)).with_child(says);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    const BURN: &str = "20 Mountain\n4 Lightning Bolt\n4 Goblin Guide\n1 Madeup Card\n";

    fn folder(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("crab-drop-{}-{test}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn app_in(state: AppState) -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .insert_state(state)
            .init_resource::<ToBuild>()
            .init_resource::<MenuStatus>()
            .init_resource::<LobbyState>()
            .insert_resource(UiFonts::default())
            .add_plugins(DeckDropPlugin);
        app
    }

    /// Drop `path` and wait until it has been dealt with.
    fn drop_on(app: &mut App, path: &Path) {
        app.world_mut().write_message(FileDragAndDrop::DroppedFile {
            window: Entity::PLACEHOLDER,
            path_buf: path.to_path_buf(),
        });
        app.update();
        let started = Instant::now();
        while app.world().resource::<Reading>().0.is_some() {
            assert!(started.elapsed() < Duration::from_secs(60), "read in time");
            std::thread::sleep(Duration::from_millis(5));
            app.update();
        }
        app.update();
    }

    fn state(app: &App) -> AppState {
        app.world().resource::<State<AppState>>().get().clone()
    }

    /// On the menu a list opens in the deck builder, cards the catalog lacks
    /// and all: that is where it can be put right.
    #[test]
    fn a_list_dropped_on_the_menu_opens_in_the_deck_builder() {
        let file = folder("menu").join("burn.txt");
        // As Notepad saves it.
        std::fs::write(&file, [b"\xef\xbb\xbf", BURN.as_bytes()].concat()).unwrap();
        let mut app = app_in(AppState::Menu);
        drop_on(&mut app, &file);
        assert_eq!(state(&app), AppState::DeckBuilder);
        let ToBuild::List { name, text } = app.world().resource::<ToBuild>() else { panic!("no list") };
        assert_eq!((name.as_deref(), text.as_str()), (Some("burn"), BURN));
    }

    #[test]
    fn a_file_that_is_no_decklist_is_said_not_to_be() {
        let dir = folder("bad");
        let file = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let cases = [
            (file("notes.txt", b"Buy milk.\nCall the bank.\n"), "There's no decklist in notes.txt."),
            (file("empty.txt", b""), "There's no decklist in empty.txt."),
            (file("card.png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"), "card.png isn't a text file."),
            (file("log.txt", &b"1 Lightning Bolt\n".repeat(9000)), "log.txt is too big to be a decklist."),
            (dir.clone(), "is a folder"),
            (dir.join("gone.txt"), "There's no file at"),
        ];
        for (path, why) in cases {
            let mut app = app_in(AppState::Menu);
            drop_on(&mut app, &path);
            assert_eq!(state(&app), AppState::Menu);
            let said = &app.world().resource::<MenuStatus>().0;
            assert!(said.contains(why), "{said:?} for {}", path.display());
        }
    }

    /// The board is what the mouse is for in a match.
    #[test]
    fn a_drop_in_a_match_does_nothing() {
        let file = folder("match").join("burn.txt");
        std::fs::write(&file, BURN).unwrap();
        for at in [AppState::InGame, AppState::Drafting, AppState::Audit] {
            let mut app = app_in(at.clone());
            drop_on(&mut app, &file);
            assert_eq!(state(&app), at);
            assert!(matches!(app.world().resource::<ToBuild>(), ToBuild::New));
            assert!(app.world().resource::<MenuStatus>().0.is_empty());
        }
    }

    /// The one going into a match when the file is still being read goes in.
    #[test]
    fn a_list_read_too_late_keeps_nobody_from_a_match() {
        let file = folder("late").join("burn.txt");
        std::fs::write(&file, BURN).unwrap();
        let mut app = app_in(AppState::Menu);
        let (tx, rx) = channel();
        app.insert_resource(Reading(Some(Mutex::new(rx))));
        tx.send(read_dropped(&file)).unwrap();
        app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::InGame);
        app.update();
        app.update();
        assert_eq!(state(&app), AppState::InGame);
    }

    /// At a table it is the deck to play; before one there is nobody to give
    /// it to.
    #[test]
    fn a_list_dropped_at_a_table_is_the_deck_to_play() {
        let file = folder("lobby").join("burn.txt");
        std::fs::write(&file, BURN).unwrap();
        let mut app = app_in(AppState::Lobby);
        let (tx, rx) = channel();
        app.insert_resource(NetOutbox::new(tx));
        drop_on(&mut app, &file);
        assert!(app.world().resource::<LobbyState>().last_error.as_ref().is_some_and(|e| e.contains("join or start")));
        assert!(rx.try_recv().is_err());

        let table = serde_json::json!({ "id": 1, "name": "", "format": "Modern", "players": 1, "capacity": 2 });
        app.world_mut().resource_mut::<LobbyState>().joined = Some((serde_json::from_value(table).unwrap(), 0));
        drop_on(&mut app, &file);
        assert_eq!(app.world().resource::<LobbyState>().last_error, None);
        let Ok(ClientMsg::SetLobbyDeck { decklist, name }) = rx.try_recv() else { panic!("nothing was sent") };
        assert_eq!((decklist.as_str(), name.as_str()), (BURN, "burn"));
    }

    /// The hint comes with a file held over the window, and goes with it.
    #[test]
    fn a_file_over_the_window_is_told_what_it_does() {
        let window = Entity::PLACEHOLDER;
        let mut app = app_in(AppState::Menu);
        let hints = |app: &mut App| app.world_mut().query::<&DropHint>().iter(app.world()).count();
        for (event, shown) in [
            (FileDragAndDrop::HoveredFile { window, path_buf: "burn.txt".into() }, 1),
            (FileDragAndDrop::HoveredFile { window, path_buf: "sligh.txt".into() }, 1),
            (FileDragAndDrop::HoveredFileCanceled { window }, 0),
        ] {
            app.world_mut().write_message(event);
            app.update();
            app.update();
            assert_eq!(hints(&mut app), shown);
        }
    }
}
