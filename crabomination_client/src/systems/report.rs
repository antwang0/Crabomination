//! "Report a Problem", from the Esc menu, the end screen or the `X` key: what
//! went wrong in the player's words, and what goes with it, for them to read
//! first. Then their browser opens a report on GitHub that has all of it filled
//! in, and nothing is sent until they submit it there. The game itself is
//! saved to a file ([`crate::debug_export`]) for them to add, or not.
//!
//! While it is up it takes the keyboard: everything else that reads keys asks
//! [`ReportState::active`] (`systems::input_guard`).

use std::path::PathBuf;

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;

use crabomination::net::ClientView;

use crate::debug_export;
use crate::game::{GameLog, LogTopic};
use crate::net_plugin::{CurrentView, ServerLink};
use crate::systems::game_over::ActiveMatchFormat;
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{self as ui, Look, body, button, column, note, row, text};

/// Where a report is written. `CRAB_REPORTS` puts another page in its place.
const NEW_REPORT: &str = "https://github.com/antwang0/crabomination/issues/new";
/// GitHub refuses an address much longer than this.
const MOST_IN_ADDRESS: usize = 7000;
/// How long the player's own words can be.
const MAX_MESSAGE_LEN: usize = 600;
/// How many lines of the log go along.
const LOG_LINES: usize = 25;

/// The report being written, if one is.
#[derive(Resource, Default)]
pub struct ReportState {
    pub active: bool,
    pub message: String,
    /// Opened since it last read the keyboard.
    fresh: bool,
    /// What came of it.
    done: Option<Done>,
}

#[derive(Clone, Debug)]
struct Done {
    /// The report is open in the browser, or `false`: that couldn't be opened.
    /// `None`: only the file was asked for.
    opened: Option<bool>,
    file: Result<PathBuf, String>,
}

#[derive(Component)]
#[require(crate::systems::game_ui::InGameRoot)]
pub struct ReportRoot;

/// The player's words.
#[derive(Component)]
pub struct ReportWords;

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Press {
    Open,
    /// Only write the file.
    Save,
    /// See the file in its folder.
    Folder,
    Close,
}

pub fn open(state: &mut ReportState) {
    *state = ReportState { active: true, fresh: true, ..default() };
}

// ── What it says ─────────────────────────────────────────────────────────────

/// `line` with the players called by their seats: a report is public, and the
/// others weren't asked.
fn nameless(line: &str, cv: &ClientView) -> String {
    let mut seats: Vec<_> = cv.players.iter().filter(|p| !p.name.is_empty()).map(|p| (p.name.as_str(), p.seat)).collect();
    // "Ann" is in "Ann Lee" too.
    seats.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
    let mut out = String::new();
    let mut rest = line;
    'line: while let Some(first) = rest.chars().next() {
        let starts = out.chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        for (name, seat) in &seats {
            if starts
                && let Some(after) = rest.strip_prefix(name)
                && after.chars().next().is_none_or(|c| !c.is_alphanumeric())
            {
                out += &format!("Player {}", seat + 1);
                rest = after;
                continue 'line;
            }
        }
        out.push(first);
        rest = &rest[first.len_utf8()..];
    }
    out
}

/// The build, and what it runs on.
fn build() -> String {
    let from = if crate::install::DOWNLOADED { "" } else { " built from the source" };
    format!("Crabomination {}{from}, {} {}", crate::install::VERSION, std::env::consts::OS, std::env::consts::ARCH)
}

/// Where in which game it is.
fn place(cv: &ClientView, format: Option<&ActiveMatchFormat>, link: &ServerLink) -> String {
    let game = format.map_or("Magic", |f| f.0.title());
    let how = match link.remote {
        true => "online",
        false => "against bots",
    };
    let me = match cv.players.get(cv.your_seat) {
        Some(_) => format!("The report is by player {}.", cv.your_seat + 1),
        None => "The report is by someone watching.".into(),
    };
    let step = crate::systems::game_ui::step_name(cv.step);
    format!(
        "A {game} game {how} with {} players: turn {}, player {}'s, {step}. {me}",
        cv.players.len(),
        cv.turn,
        cv.active_player + 1,
    )
}

/// What goes along with the player's words, for them to see. `lines`: how many
/// of the log's last ones.
fn along(cv: &ClientView, log: &GameLog, format: Option<&ActiveMatchFormat>, link: &ServerLink, lines: usize) -> String {
    let said = log.entries.iter().filter(|e| e.about != LogTopic::Chat).map(|e| nameless(&e.text, cv));
    let skip = said.clone().count().saturating_sub(lines);
    let said: Vec<String> = said.skip(skip).collect();
    let last = if said.is_empty() { String::new() } else { format!("\n\nThe last lines of the log:\n{}", said.join("\n")) };
    format!("{}\n{}{last}", build(), place(cv, format, link))
}

/// What the report is called: the start of what the player says.
fn title(message: &str) -> String {
    let first = message.split(['.', '\n']).next().unwrap_or_default().trim();
    match first.chars().count() {
        0 => "A problem in a game".into(),
        1..=80 => first.into(),
        _ => format!("{}…", first.chars().take(79).collect::<String>().trim_end()),
    }
}

/// The address of a new report with this in it.
fn address(title: &str, text: &str) -> String {
    let page = std::env::var("CRAB_REPORTS").unwrap_or_else(|_| NEW_REPORT.into());
    format!("{page}?title={}&body={}", encoded(title), encoded(text))
}

fn encoded(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(char::from(byte)),
            _ => out += &format!("%{byte:02X}"),
        }
    }
    out
}

/// The report about a game, with as much of the log as an address can hold.
fn report(
    message: &str,
    cv: &ClientView,
    log: &GameLog,
    format: Option<&ActiveMatchFormat>,
    link: &ServerLink,
) -> String {
    let message = message.trim();
    let what = if message.is_empty() { "(Say here what went wrong, and what should have happened.)" } else { message };
    let mut lines = LOG_LINES;
    loop {
        let text = format!("{what}\n\n```\n{}\n```\n", along(cv, log, format, link, lines));
        let address = address(&title(message), &text);
        if address.len() <= MOST_IN_ADDRESS || lines == 0 {
            return address;
        }
        lines -= 1;
    }
}

/// The report about the last crash: `text` is what the game left behind of it.
pub fn of_crash(text: &str) -> String {
    // The folders are called by the player's name on most computers.
    #[cfg(not(target_arch = "wasm32"))]
    let text = match dirs::home_dir() {
        Some(home) => text.replace(&*home.to_string_lossy(), "~"),
        None => text.to_string(),
    };
    #[cfg(target_arch = "wasm32")]
    let text = text.to_string();
    let mut kept = text.trim();
    loop {
        let body = format!("(Say here what you were doing, if you remember.)\n\n```\n{kept}\n```\n");
        let address = address("The game closed by itself", &body);
        if address.len() <= MOST_IN_ADDRESS {
            return address;
        }
        // The start says what it was.
        kept = &kept[..kept.floor_char_boundary(kept.len() * 9 / 10)];
    }
}

// ── What is pressed ──────────────────────────────────────────────────────────

fn add(message: &mut String, typed: &str) {
    for ch in typed.chars().filter(|ch| !ch.is_control()) {
        if message.len() < MAX_MESSAGE_LEN {
            message.push(ch);
        }
    }
}

/// Take what is typed and pressed while the report is up. Whoever else reads
/// keys leaves them alone for as long.
#[allow(clippy::too_many_arguments)]
pub fn write_report(
    mut state: ResMut<ReportState>,
    mut events: MessageReader<KeyboardInput>,
    pressed: Query<(&Interaction, &Press), Changed<Interaction>>,
    view: Res<CurrentView>,
    snapshot: Option<Res<crate::menu::LatestSnapshot>>,
    mut log: ResMut<GameLog>,
    format: Option<Res<ActiveMatchFormat>>,
    link: Res<ServerLink>,
    keys: Res<ButtonInput<KeyCode>>,
    mut clipboard: ResMut<bevy::clipboard::Clipboard>,
    mut pasting: Local<Option<bevy::clipboard::ClipboardRead>>,
) {
    if !state.active {
        // Drain otherwise-stale events so the next one starts clean.
        events.clear();
        *pasting = None;
        return;
    }
    if state.fresh {
        // The key that opened it: the message started with an "x".
        state.fresh = false;
        events.clear();
        return;
    }
    let mut press = pressed.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, press)| *press);
    for ev in events.read().filter(|ev| ev.state.is_pressed()) {
        match &ev.logical_key {
            Key::Escape => press = Some(Press::Close),
            Key::Enter => press = Some(if state.done.is_some() { Press::Close } else { Press::Open }),
            _ if state.done.is_some() => {}
            Key::Backspace => _ = state.message.pop(),
            Key::Space => add(&mut state.message, " "),
            Key::Character(typed) => {
                let ctrl = [KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight];
                if !keys.any_pressed(ctrl) {
                    add(&mut state.message, typed);
                } else if typed.eq_ignore_ascii_case("v") {
                    *pasting = Some(clipboard.fetch_text());
                }
            }
            _ => {}
        }
    }
    // A browser hands the clipboard over some frames later.
    if let Some(read) = pasting.as_mut()
        && let Some(read) = read.poll_result()
    {
        if let Ok(pasted) = read {
            add(&mut state.message, &pasted.split_whitespace().collect::<Vec<_>>().join(" "));
        }
        *pasting = None;
    }
    match press {
        None => {}
        Some(Press::Close) => {
            // Where the file went, for later.
            if let Some(Done { file: Ok(file), .. }) = &state.done {
                log.push(format!("The game is saved in {}", file.display()));
            }
            state.active = false;
        }
        Some(Press::Folder) => {
            if let Some(Done { file: Ok(file), .. }) = &state.done
                && let Some(folder) = file.parent()
            {
                crate::install::open_page(&folder.to_string_lossy());
            }
        }
        Some(press @ (Press::Open | Press::Save)) => {
            let Some(cv) = view.0.as_ref() else {
                state.active = false;
                return;
            };
            let sink = snapshot.as_ref().map(|s| s.read()).unwrap_or_default();
            let file = debug_export::export_full(cv, &state.message, sink.snapshot(), sink.full_state());
            let opened = (press == Press::Open).then(|| {
                let address = report(&state.message, cv, &log, format.as_deref(), &link);
                let opened = crate::install::open_page(&address);
                if !opened {
                    let _ = clipboard.set_text(address);
                }
                opened
            });
            state.done = Some(Done { opened, file });
        }
    }
}

// ── What is on screen ────────────────────────────────────────────────────────

pub fn show_report(
    mut commands: Commands,
    state: Res<ReportState>,
    fonts: Res<UiFonts>,
    view: Res<CurrentView>,
    log: Res<GameLog>,
    format: Option<Res<ActiveMatchFormat>>,
    link: Res<ServerLink>,
    existing: Query<Entity, With<ReportRoot>>,
    mut words: Query<&mut Text, With<ReportWords>>,
    // Which of its two pages is up.
    mut shown: Local<Option<bool>>,
) {
    let page = state.active.then_some(state.done.is_some());
    if existing.is_empty() {
        *shown = None;
    }
    if *shown != page {
        *shown = page;
        for e in &existing {
            commands.entity(e).despawn();
        }
        let Some(cv) = view.0.as_ref().filter(|_| state.active) else { return };
        let f = &*fonts;
        frame(&mut commands, |p| match &state.done {
            None => write_page(p, f, &state.message, along(cv, &log, format.as_deref(), &link, LOG_LINES)),
            Some(done) => done_page(p, f, done),
        });
    } else if state.is_changed()
        && let Ok(mut words) = words.single_mut()
    {
        words.0 = format!("{}|", state.message);
    }
}

fn frame(commands: &mut Commands, fill: impl FnOnce(&mut ChildSpawnerCommands)) {
    let whole = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    };
    // Above the end screen, which can open it.
    let layer = bevy::ui::GlobalZIndex(theme::layer::TOP_PROMPT);
    commands.spawn((whole, layer, BackgroundColor(theme::OVERLAY_BG_HEAVY), ReportRoot)).with_children(|root| {
        let node = Node {
            width: Val::Percent(100.0),
            max_width: Val::Px(620.0),
            max_height: Val::Percent(96.0),
            padding: UiRect::all(Val::Px(24.0)),
            border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
            ..column(12.0)
        };
        root.spawn((node, BackgroundColor(theme::panel_bg()))).with_children(fill);
    });
}

fn write_page(p: &mut ChildSpawnerCommands, f: &UiFonts, message: &str, along: String) {
    p.spawn(ui::heading(f, "Report a problem", 22.0));
    p.spawn(body(f, "What went wrong, and what should have happened?"));
    let field = |height| Node {
        min_height: Val::Px(height),
        flex_shrink: 0.0,
        padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
        ..default()
    };
    p.spawn((field(64.0), BackgroundColor(theme::FIELD_BG_FOCUSED)))
        .with_child((text(f, format!("{message}|"), 14.0, theme::TEXT_PRIMARY), ReportWords));
    p.spawn(note(f, "This goes with it:"));
    let scrolls = Node { flex_shrink: 1.0, min_height: Val::Px(60.0), max_height: Val::Px(210.0), overflow: Overflow::scroll_y(), ..field(60.0) };
    let scrolls = Node { flex_direction: FlexDirection::Column, ..scrolls };
    let end = crate::systems::scroll::KeepEnd::default();
    p.spawn((scrolls, bevy::ui_widgets::ScrollArea, end, BackgroundColor(theme::FIELD_BG)))
        .with_child((text(f, along, 12.0, theme::text_secondary()), Node { flex_shrink: 0.0, ..default() }));
    p.spawn(body(
        f,
        "The report opens in your browser, on GitHub, filled in like this. Nothing is sent until you submit it there, \
         and then anyone can read it.",
    ));
    if cfg!(not(target_arch = "wasm32")) {
        p.spawn(note(
            f,
            "The game is also saved to a file on this computer, with everyone's name and cards in it. Adding that to \
             the report is up to you.",
        ));
    }
    p.spawn(row(10.0)).with_children(|r| {
        button(r, f, "Open the Report", Look::Primary, Press::Open);
        if cfg!(not(target_arch = "wasm32")) {
            button(r, f, "Only Save the Game", Look::Plain, Press::Save);
        }
        button(r, f, "Cancel", Look::Quiet, Press::Close);
    });
}

fn done_page(p: &mut ChildSpawnerCommands, f: &UiFonts, done: &Done) {
    let (heading, line) = match done.opened {
        Some(true) => ("Thank you", "The report is open in your browser. Look it over, and submit it there."),
        Some(false) => (
            "Your browser didn't open",
            "The report's address is on the clipboard. Paste it into a browser, look the report over, and submit it there.",
        ),
        None => ("The game is saved", ""),
    };
    p.spawn(ui::heading(f, heading, 22.0));
    if !line.is_empty() {
        p.spawn(body(f, line));
    }
    // A browser has no files to keep it in.
    if cfg!(not(target_arch = "wasm32")) {
        match &done.file {
            Ok(file) => {
                if done.opened.is_some() {
                    p.spawn(body(f, "If the game shows the problem, drag this file onto the report as well:"));
                }
                p.spawn(note(f, file.display().to_string()));
            }
            Err(why) => _ = p.spawn(text(f, format!("The game couldn't be saved: {why}"), 14.0, theme::ACCENT_ORANGE)),
        }
    }
    p.spawn(row(10.0)).with_children(|r| {
        button(r, f, "Done", Look::Primary, Press::Close);
        if cfg!(not(target_arch = "wasm32")) && done.file.is_ok() {
            button(r, f, "Open Folder", Look::Plain, Press::Folder);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(names: &[&str]) -> ClientView {
        let mut cv = crabomination::server::view::project(&crabomination::demo::build_demo_state_seeded(7), 0);
        for (player, name) in cv.players.iter_mut().zip(names) {
            player.name = name.to_string();
        }
        cv
    }

    /// The `X` that opens it isn't typed into it, the second time either.
    #[test]
    fn the_opening_key_is_not_typed() {
        let mut app = App::new();
        app.add_message::<KeyboardInput>()
            .init_resource::<ReportState>()
            .init_resource::<CurrentView>()
            .init_resource::<ServerLink>()
            .init_resource::<GameLog>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<bevy::clipboard::Clipboard>()
            .add_systems(Update, write_report);
        let window = app.world_mut().spawn_empty().id();
        let key = |logical_key: Key| KeyboardInput {
            key_code: KeyCode::KeyX,
            logical_key,
            state: bevy::input::ButtonState::Pressed,
            text: None,
            repeat: false,
            window,
        };
        for _ in 0..2 {
            open(&mut app.world_mut().resource_mut::<ReportState>());
            app.world_mut().write_message(key(Key::Character("x".into())));
            app.update();
            app.world_mut().write_message(key(Key::Character("a".into())));
            app.update();
            assert_eq!(app.world().resource::<ReportState>().message, "a");
            app.world_mut().write_message(key(Key::Escape));
            app.update();
            app.update();
            assert!(!app.world().resource::<ReportState>().active);
        }
    }

    /// A report is public: it names nobody, and leaves out what they said.
    #[test]
    fn nobody_is_named() {
        let cv = view(&["Ann", "Ann Lee"]);
        let mut log = GameLog::default();
        log.push("Ann Lee attacks Ann with Annex Sentry");
        log.push_chat("Ann Lee", "my address is 12 Oak Street");
        let text = along(&cv, &log, None, &ServerLink::default(), LOG_LINES);
        assert!(text.contains("Player 2 attacks Player 1 with Annex Sentry"), "{text}");
        assert!(!text.contains("Ann ") && !text.contains("Oak"), "{text}");
        assert!(text.contains(crate::install::VERSION) && text.contains(std::env::consts::OS), "{text}");
    }

    /// GitHub takes the whole address, however long the log's lines are.
    #[test]
    fn the_address_is_not_too_long() {
        let cv = view(&["Ann", "Bob"]);
        let mut log = GameLog::default();
        for i in 0..200 {
            log.push(format!("Bob does a thing with number {i}: {}", "é ".repeat(40)));
        }
        let message = "ü".repeat(MAX_MESSAGE_LEN);
        let mut typed = String::new();
        add(&mut typed, &message);
        let address = report(&typed, &cv, &log, None, &ServerLink::default());
        assert!(address.len() <= MOST_IN_ADDRESS, "{}", address.len());
        assert!(address.contains("number%20199"), "the end of the log is what it is about");
        assert!(address.starts_with("https://github.com/") && address.is_ascii());
        let crash = of_crash(&format!("Crabomination 0.1.0\n\nindex out of bounds\n{}", "at some place\n".repeat(900)));
        assert!(crash.len() <= MOST_IN_ADDRESS && crash.contains("out%20of%20bounds"), "{}", crash.len());
    }

    #[test]
    fn a_report_is_called_by_its_first_sentence() {
        assert_eq!(title("Bolt did nothing. It should deal 3."), "Bolt did nothing");
        assert_eq!(title("  "), "A problem in a game");
        let long = title(&"a long story ".repeat(20));
        assert!(long.chars().count() == 80 && long.ends_with('…'), "{long}");
    }
}
