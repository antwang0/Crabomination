//! Bring your own deck to a local match, and say in full why one can't play.
//!
//! The menu's decklist buttons: "Open File" reads the file named in the field
//! beside it; "Paste a Decklist" reads the clipboard, so a list copied off Moxfield,
//! Archidekt or an Arena export needs no file. A link to a deck does in either place,
//! if it is one the game can open ([`crate::deck_link`]). Either way the deck has to be
//! all catalog cards and legal for the menu's format ([`import_deck`]). When
//! it isn't, the status line says so in brief and the import report lists
//! every problem — each unknown card with the names it probably meant — with
//! a button that copies the list, and one that opens the deck in the deck
//! builder to put it right. The status line used to name four unknown
//! cards and stop, so a list with forty had to be fixed four at a time.
//! A list that imports is kept for next time ([`crate::saved_decks`]).

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use crate::ui_button::{Button, Interaction};

use crate::deck_builder::ToBuild;
use crate::deck_link::{Got, Incoming, is_link};
use crate::menu::{
    AppState, ImportedDeck, MatchFormat, MenuFields, MenuRoot, MenuStatus, NetMode, PendingNetMode,
};
use crate::theme::{self, HoverTint, UiFonts, BUTTON_INFO_BG, BUTTON_NEUTRAL_BG, RADIUS_BUTTON, RADIUS_PANEL};

/// Why a decklist can't be played: the menu's status line, and every
/// problem one per line for the import report (empty when the one line
/// says it all, like an unreadable file).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ImportProblems {
    pub(crate) summary: String,
    /// The report's heading over `lines`.
    pub(crate) heading: String,
    pub(crate) lines: Vec<String>,
}

impl ImportProblems {
    fn one_line(summary: impl Into<String>) -> Self {
        Self { summary: summary.into(), heading: String::new(), lines: Vec::new() }
    }

    fn listed<E: std::fmt::Display>(heading: String, errs: &[E]) -> Self {
        Self {
            summary: crabomination::format::error_summary(errs, 2),
            heading,
            lines: errs.iter().map(ToString::to_string).collect(),
        }
    }
}

/// Read `text` as the deck the player brings to a `format` match against
/// the bot: every card in the catalog, and legal for the format — a
/// Commander list by CR 903's rules, the rest by their constructed or
/// limited deck rules.
pub(crate) fn import_deck(text: &str, format: MatchFormat) -> Result<ImportedDeck, ImportProblems> {
    let parsed = crabomination::decklist::parse_decklist(text);
    if !parsed.unknown.is_empty() {
        let n = parsed.unknown.len();
        let cards = if n == 1 { "card isn't" } else { "cards aren't" };
        let mut problems = ImportProblems::listed(format!("{n} {cards} in the catalog yet:"), &parsed.unknown);
        problems.summary = format!("{n} {cards} in the catalog: {}", problems.summary);
        return Err(problems);
    }
    if parsed.main.is_empty() && parsed.commanders.is_empty() {
        return Err(ImportProblems::one_line("No cards found — is that a decklist?"));
    }
    if let MatchFormat::Commander(kind) = format {
        // CR 903 — the commander section, pair, identity, size and
        // singleton rules, all checked by the engine.
        return match parsed.command_list(kind) {
            Ok(list) => Ok(ImportedDeck { main: list.main, commanders: list.commanders, ..default() }),
            Err(errs) => Err(ImportProblems::listed(illegal(format), &errs)),
        };
    }
    let main: Vec<_> = parsed.main.iter().map(|f| f()).collect();
    match crabomination::format::validate_deck(&main, rules(format)) {
        Ok(()) => Ok(ImportedDeck { main: parsed.main, side: parsed.sideboard, ..default() }),
        Err(errs) => Err(ImportProblems::listed(illegal(format), &errs)),
    }
}

/// The deck-building rules `format` goes by.
pub(crate) fn rules(format: MatchFormat) -> crabomination::format::Format {
    use crabomination::format::Format;
    match format {
        MatchFormat::Constructed(pool) => pool.format(),
        MatchFormat::Commander(kind) => kind.format(),
        // Cube / SoS pools and sealed lists play limited-style 40-card rules.
        MatchFormat::Cube | MatchFormat::Sos | MatchFormat::Sealed => Format::Draft,
    }
}

fn illegal(format: MatchFormat) -> String {
    format!("It isn't a legal {} deck:", format.label())
}

/// "Open File" — reads the decklist file named in the field beside it and
/// starts a local-bot match with it.
#[derive(Component)]
pub(crate) struct ImportDeckButton;

/// "Paste a Decklist" — the same, reading the clipboard.
#[derive(Component)]
pub(crate) struct PasteDeckButton;

/// The import report on screen, if any, and the deck it is about.
#[derive(Resource, Default)]
pub(crate) struct ImportReport(Option<(ImportProblems, ToBuild)>);

impl ImportReport {
    /// Show what is wrong with `deck`, if there is more to it than the status
    /// line says.
    pub(crate) fn show(&mut self, problems: ImportProblems, deck: ToBuild) {
        self.0 = (!problems.lines.is_empty()).then_some((problems, deck));
    }
}

#[derive(Component)]
pub(crate) struct ImportReportRoot;

#[derive(Component)]
pub(crate) struct CopyReportButton;

#[derive(Component)]
pub(crate) struct CopyReportText;

#[derive(Component)]
pub(crate) struct CloseReportButton;

/// Opens the deck in the deck builder.
#[derive(Component)]
pub(crate) struct FixDeckButton;

/// The decklist in the file at `path`, or why there isn't one.
pub(crate) fn read_deck_file(path: &str) -> Result<String, String> {
    if path.is_empty() {
        return Err("Name the file your decklist is in.".into());
    }
    read_list(&crate::menu::resolve_deck_path(path.into()))
}

/// The most a decklist takes, notes and all.
const MAX_LIST_BYTES: u64 = 64 * 1024;

/// How a message names the file at `path`.
pub(crate) fn file_name(path: &std::path::Path) -> std::borrow::Cow<'_, str> {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy()
}

/// The text of the decklist file at `path`, or why there is none.
pub(crate) fn read_list(path: &std::path::Path) -> Result<String, String> {
    use std::io::{ErrorKind, Read};
    let name = file_name(path);
    let trouble = |e: std::io::Error| match e.kind() {
        // A bare name is looked for wherever the game was started from.
        ErrorKind::NotFound => {
            let full = std::path::absolute(path).unwrap_or_else(|_| path.into());
            format!("There's no file at {}.", full.display())
        }
        _ => format!("Can't read {name}: {e}."),
    };
    let found = std::fs::metadata(path).map_err(trouble)?;
    if found.is_dir() {
        return Err(format!("{name} is a folder, not a decklist."));
    }
    if !found.is_file() {
        return Err(format!("{name} isn't a text file."));
    }
    if found.len() > MAX_LIST_BYTES {
        return Err(format!("{name} is too big to be a decklist."));
    }
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).map_err(trouble)?;
    file.take(MAX_LIST_BYTES).read_to_end(&mut bytes).map_err(trouble)?;
    text_of(&bytes).ok_or_else(|| format!("{name} isn't a text file."))
}

/// What a text file says, however it was saved: Notepad marks the start of
/// one, and older programs write "Jötun" and "Urza's" in one byte a letter.
fn text_of(bytes: &[u8]) -> Option<String> {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        String::from_utf16(&rest.as_chunks::<2>().0.iter().map(|pair| unit(*pair)).collect::<Vec<_>>()).ok()
    };
    let text = match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8(rest.to_vec()).ok()?,
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes)?,
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes)?,
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.into(),
            Err(_) => bytes.iter().map(|byte| if *byte == 0x92 { '\'' } else { *byte as char }).collect(),
        },
    };
    (!text.chars().any(|ch| ch.is_control() && !ch.is_whitespace())).then_some(text)
}

/// Whether `text` is a decklist at all, and not some other file: it has cards
/// in it, and not one in a page of prose.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn looks_like_a_list(text: &str) -> bool {
    let list = crabomination::decklist::parse_decklist(text);
    let mut known: Vec<_> = [&list.main, &list.commanders, &list.sideboard, &list.attractions, &list.contraptions]
        .into_iter()
        .flatten()
        .map(|card| card().name)
        .collect();
    known.sort_unstable();
    known.dedup();
    !known.is_empty() && list.unknown.len() <= 10 * known.len()
}

/// Read the deck a button asks for and start the match, or report why not.
#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_import_buttons(
    mut commands: Commands,
    mut next_state: ResMut<NextState<AppState>>,
    mut pending: ResMut<PendingNetMode>,
    mut status: ResMut<MenuStatus>,
    mut report: ResMut<ImportReport>,
    mut clipboard: ResMut<bevy::clipboard::Clipboard>,
    fields: Res<MenuFields>,
    import_q: Query<&Interaction, (Changed<Interaction>, With<ImportDeckButton>)>,
    paste_q: Query<&Interaction, (Changed<Interaction>, With<PasteDeckButton>)>,
    mut incoming: Local<Option<Incoming>>,
) {
    let mut file = None;
    if import_q.iter().any(|i| *i == Interaction::Pressed) {
        let path = fields.deck_path.trim();
        let text = if is_link(path) {
            path.to_string()
        } else {
            file = Some(std::path::PathBuf::from(path));
            match read_deck_file(path) {
                Ok(text) => text,
                Err(why) => {
                    status.0 = why;
                    return;
                }
            }
        };
        *incoming = Some(Incoming::Text(text));
    } else if paste_q.iter().any(|i| *i == Interaction::Pressed) {
        *incoming = Some(Incoming::Clipboard(clipboard.fetch_text()));
    }
    let text = match incoming.as_mut().and_then(Incoming::poll) {
        None => return,
        Some(Got::Soon(what)) => {
            status.0 = what;
            return;
        }
        Some(Got::Not(why)) => {
            *incoming = None;
            status.0 = why;
            return;
        }
        Some(Got::List(text)) => {
            *incoming = None;
            text
        }
    };
    match import_deck(&text, fields.format) {
        Ok(mut deck) => {
            // Kept for "Your Decks" (`saved_decks`); a failed save costs
            // only the copy.
            match crate::saved_decks::save(&text, file.as_deref()) {
                Ok(name) => deck.name = name,
                Err(e) => eprintln!("saved decks: can't keep the list ({e})"),
            }
            status.0.clear();
            commands.insert_resource(deck);
            pending.0 = Some((NetMode::LocalBot, fields.format));
            next_state.set(AppState::InGame);
        }
        Err(problems) => {
            status.0 = problems.summary.clone();
            let name = file.as_deref().map(|f| crate::saved_decks::suggested_name(&text, Some(f)));
            report.show(problems, ToBuild::List { name, text });
        }
    }
}

/// Spawn the report when there is one and drop it when it closes.
pub(crate) fn sync_import_report(
    mut commands: Commands,
    report: Res<ImportReport>,
    ui_fonts: Res<UiFonts>,
    roots: Query<Entity, With<ImportReportRoot>>,
) {
    if !report.is_changed() {
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }
    if let Some((problems, _)) = report.0.as_ref() {
        spawn_report(&mut commands, &ui_fonts, problems);
    }
}

/// Leaving the menu closes the report (its overlay goes with the menu).
pub(crate) fn close_import_report(mut report: ResMut<ImportReport>) {
    report.0 = None;
}

fn spawn_report(commands: &mut Commands, ui_fonts: &UiFonts, problems: &ImportProblems) {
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
            ImportReportRoot,
            MenuRoot,
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(10.0),
                    padding: UiRect::all(Val::Px(20.0)),
                    width: Val::Px(620.0),
                    border: UiRect::all(Val::Px(2.0)),
                    border_radius: BorderRadius::all(RADIUS_PANEL),
                    ..default()
                },
                BackgroundColor(theme::PANEL_BG_RAISED),
                BorderColor::all(theme::ACCENT_ORANGE),
            ))
            .with_children(|p| {
                p.spawn((Text::new("This deck can't be played"), ui_fonts.title(22.0), TextColor(theme::ACCENT_ORANGE)));
                p.spawn((Text::new(problems.heading.clone()), tf(14.0), TextColor(theme::text_body())));
                p.spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(4.0),
                        max_height: Val::Px(420.0),
                        min_height: Val::Px(0.0),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                    bevy::ui_widgets::ScrollArea,
                ))
                .with_children(|list| {
                    for line in &problems.lines {
                        list.spawn((
                            Text::new(line.clone()),
                            tf(13.0),
                            TextColor(theme::TEXT_PRIMARY),
                            Node { flex_shrink: 0.0, ..default() },
                        ));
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
                    row.spawn((
                        crate::keybinds::esc_text("Esc closes"),
                        tf(12.0),
                        TextColor(theme::text_muted()),
                    ));
                    row.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(8.0), ..default() })
                        .with_children(|buttons| {
                            report_button(buttons, tf, "Copy list", BUTTON_NEUTRAL_BG, CopyReportButton, Some(CopyReportText));
                            report_button(buttons, tf, "Close", BUTTON_NEUTRAL_BG, CloseReportButton, None::<CopyReportText>);
                            report_button(buttons, tf, "Fix It in the Deck Builder", BUTTON_INFO_BG, FixDeckButton, None::<CopyReportText>);
                        });
                });
            });
        });
}

fn report_button<M: Component, T: Component>(
    parent: &mut ChildSpawnerCommands,
    tf: &impl Fn(f32) -> TextFont,
    label: &str,
    bg: Color,
    marker: M,
    text_marker: Option<T>,
) {
    parent
        .spawn((
            Button,
            Node {
                padding: UiRect::axes(Val::Px(18.0), Val::Px(8.0)),
                border_radius: BorderRadius::all(RADIUS_BUTTON),
                ..default()
            },
            BackgroundColor(bg),
            HoverTint::new(bg),
            marker,
        ))
        .with_children(|b| {
            let mut text = b.spawn((Text::new(label), tf(15.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE));
            if let Some(m) = text_marker {
                text.insert(m);
            }
        });
}

/// Copy puts the list on the clipboard (heading first, one problem a line);
/// Close or Esc dismisses the report, and the other goes to the deck builder.
#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_import_report(
    mut report: ResMut<ImportReport>,
    mut build: ResMut<ToBuild>,
    mut next_state: ResMut<NextState<AppState>>,
    mut clipboard: ResMut<bevy::clipboard::Clipboard>,
    mut keys: MessageReader<KeyboardInput>,
    copy_q: Query<&Interaction, (Changed<Interaction>, With<CopyReportButton>)>,
    close_q: Query<&Interaction, (Changed<Interaction>, With<CloseReportButton>)>,
    fix_q: Query<&Interaction, (Changed<Interaction>, With<FixDeckButton>)>,
    mut copy_text: Query<&mut Text, With<CopyReportText>>,
) {
    let esc = keys.read().any(|k| k.state.is_pressed() && k.logical_key == Key::Escape);
    let Some((problems, deck)) = report.0.as_ref() else { return };
    if fix_q.iter().any(|i| *i == Interaction::Pressed) {
        *build = deck.clone();
        next_state.set(AppState::DeckBuilder);
        return;
    }
    if copy_q.iter().any(|i| *i == Interaction::Pressed) {
        let body = std::iter::once(problems.heading.as_str())
            .chain(problems.lines.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join("\n");
        let label = if clipboard.set_text(body).is_ok() { "Copied" } else { "Can't copy" };
        for mut t in &mut copy_text {
            t.0 = label.into();
        }
    }
    if esc || close_q.iter().any(|i| *i == Interaction::Pressed) {
        report.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "No such file or directory (os error 2)" doesn't say where the game
    /// looked.
    #[test]
    fn a_missing_deck_file_says_where_it_was_looked_for() {
        let why = read_deck_file("no-such-deck.txt").unwrap_err();
        let here = std::env::current_dir().unwrap();
        assert_eq!(why, format!("There's no file at {}.", here.join("no-such-deck.txt").display()));
        assert!(read_deck_file("").is_err());
    }

    /// A list reads the same however it was saved, and a picture isn't one.
    #[test]
    fn a_text_file_is_read_however_it_was_saved() {
        let list = "1 Jötun Grunt\r\n";
        let wide = |mark: [u8; 2], unit: fn(u16) -> [u8; 2]| {
            mark.into_iter().chain(list.encode_utf16().flat_map(unit)).collect::<Vec<u8>>()
        };
        let one_byte: Vec<u8> = list.chars().map(|ch| ch as u8).collect();
        let marked = [b"\xEF\xBB\xBF", list.as_bytes()].concat();
        for bytes in [
            list.as_bytes().to_vec(),
            marked,
            wide([0xFF, 0xFE], u16::to_le_bytes),
            wide([0xFE, 0xFF], u16::to_be_bytes),
            one_byte,
        ] {
            assert_eq!(text_of(&bytes).as_deref(), Some(list), "{bytes:?}");
        }
        assert_eq!(text_of(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"), None);
    }

    /// Every unknown card is listed, each with what it probably meant — not
    /// the first four and "+N more".
    #[test]
    fn an_import_lists_every_unknown_card_with_its_suggestion() {
        let mut text = String::from("4 Lightnig Bolt\n");
        for i in 0..9 {
            text.push_str(&format!("1 Madeup Card Number {i}\n"));
        }
        let Err(problems) = import_deck(&text, MatchFormat::default()) else { panic!("imported") };
        assert_eq!(problems.heading, "10 cards aren't in the catalog yet:");
        assert_eq!(problems.lines.len(), 10);
        assert_eq!(problems.lines[0], "4x Lightnig Bolt (did you mean Lightning Bolt?)");
        assert!(
            problems.summary.starts_with("10 cards aren't in the catalog: 4x Lightnig Bolt (did you mean"),
            "{}",
            problems.summary,
        );
        assert!(problems.summary.ends_with("(+8 more)"), "{}", problems.summary);
    }

    /// A list of known cards that breaks the format's rules lists each rule
    /// it breaks; one with no cards at all says so on the status line alone.
    #[test]
    fn an_illegal_or_empty_list_says_why() {
        let Err(problems) = import_deck("4 Lightning Bolt\n", MatchFormat::default()) else { panic!("imported") };
        assert_eq!(problems.heading, "It isn't a legal Modern deck:");
        assert!(!problems.lines.is_empty());

        let Err(problems) = import_deck("Commander\n1 Lightning Bolt\n", MatchFormat::COMMANDER) else {
            panic!("imported")
        };
        assert_eq!(problems.heading, "It isn't a legal Commander deck:");

        let Err(problems) = import_deck("# just a comment\n\n", MatchFormat::default()) else { panic!("imported") };
        assert!(problems.lines.is_empty());
        assert_eq!(problems.summary, "No cards found — is that a decklist?");
    }

    #[test]
    fn a_legal_list_imports() {
        let text = "20 Mountain\n4 Lightning Bolt\n4 Lava Spike\n4 Rift Bolt\n4 Boros Charm\n\
                    4 Skewer the Critics\n4 Monastery Swiftspear\n4 Goblin Guide\n4 Eidolon of the Great Revel\n\
                    4 Searing Blaze\n4 Lightning Helix\n";
        let parsed = crabomination::decklist::parse_decklist(text);
        if !parsed.unknown.is_empty() {
            // The fixture leans on a handful of staples; name any the catalog lacks.
            panic!("fixture cards missing: {:?}", parsed.unknown);
        }
        let deck = import_deck(text, MatchFormat::default()).expect("a legal 60");
        assert_eq!(deck.main.len(), 60);
        assert!(deck.commanders.is_empty());
    }
}
