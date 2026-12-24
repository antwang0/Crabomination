//! The main menu on screen, and what its buttons do.
//!
//! Two pages: **Play** picks a format and starts a game against the bots;
//! **Online** joins a game or hosts one. Settings, History and Puzzles open
//! over either. The browser build has no threads to run a match on and can't
//! listen for players, so it only has what joins a server.

use bevy::ui::UiTransform;

use super::*;
use crate::theme::{self, UiFonts};
use crate::ui_kit::{
    self as ui, FieldEntered, Look, Pick, TextField, TypingSet, body, button, column, note, row, set_text,
    show, text, with_node,
};

/// Can run matches here, read files, and listen for players.
const NATIVE: bool = cfg!(not(target_arch = "wasm32"));

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        let in_menu = || in_state(AppState::Menu);
        app.init_state::<AppState>()
            .init_resource::<PendingNetMode>()
            .init_resource::<PendingDraftFormat>()
            .init_resource::<PendingLobbyServer>()
            .init_resource::<MenuFields>()
            .init_resource::<MenuPage>()
            .init_resource::<MenuStatus>()
            .init_resource::<CliBootHint>()
            .init_resource::<CliBootFormat>()
            .init_resource::<crate::deck_picker::DeckPicker>()
            .init_resource::<crate::deck_import::ImportReport>()
            .init_resource::<crate::saved_decks::SavedDecksPanel>()
            .init_resource::<Hosting>()
            .init_resource::<LanGames>()
            .add_systems(OnEnter(AppState::Menu), (spawn_menu, crate::online::start_lan_search))
            .add_systems(
                OnExit(AppState::Menu),
                (
                    despawn_menu,
                    crate::online::stop_lan_search,
                    crate::deck_picker::close_deck_picker,
                    crate::deck_import::close_import_report,
                    crate::saved_decks::close_saved_decks,
                ),
            )
            // The lobby's "new game" and the deck builder have the same choice
            // of formats.
            .add_systems(
                Update,
                (pick_format, mark_format, describe_format)
                    .chain()
                    .run_if(|s: Res<State<AppState>>| matches!(s.get(), AppState::Menu | AppState::Lobby | AppState::DeckBuilder)),
            )
            .add_systems(
                Update,
                (
                    pick_page,
                    show_page,
                    keep_fields.after(TypingSet),
                    menu_actions.after(keep_fields),
                    join_lan_game,
                    (pick_pod_size, pick_best_of_three, pick_strength),
                    refresh_hosting,
                    refresh_lan_games,
                    refresh_status,
                    refresh_download_progress,
                    (fit_cards, deal_cards),
                    apply_cli_boot_hint,
                    start_picked_puzzle,
                )
                    .run_if(in_menu()),
            )
            .add_systems(
                Update,
                (
                    crate::deck_picker::open_deck_picker,
                    crate::deck_picker::deck_picker_keys,
                    crate::deck_picker::handle_deck_picker_clicks,
                    crate::deck_picker::sync_deck_picker,
                    crate::deck_picker::refresh_deck_picker,
                )
                    .chain()
                    .run_if(in_menu()),
            )
            .add_systems(
                Update,
                (
                    crate::deck_import::handle_import_buttons.after(keep_fields),
                    crate::saved_decks::open_saved_decks,
                    crate::saved_decks::handle_saved_decks,
                    crate::saved_decks::sync_saved_decks,
                    crate::deck_import::handle_import_report,
                    crate::deck_import::sync_import_report,
                )
                    .chain()
                    .run_if(in_menu()),
            );
    }
}

// ── What is on it ────────────────────────────────────────────────────────────

/// The page showing. Coming back from a game or a server finds it as it was.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MenuPage {
    Play,
    Online,
}

impl Default for MenuPage {
    fn default() -> Self {
        if NATIVE { MenuPage::Play } else { MenuPage::Online }
    }
}

/// What a page has on it.
#[derive(Component)]
struct PageBox(MenuPage);
/// Goes to a page.
#[derive(Component)]
struct PageTab(MenuPage);

/// What a button does when pressed.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum MenuAction {
    Play,
    Draft,
    WatchBots,
    /// The guided first game.
    Learn,
    /// Stop offering it.
    NotNow,
    Host,
    StopHosting,
    Join,
    Rejoin,
    /// Stop offering to rejoin.
    ForgetMatch,
    AuditCards,
    LoadDebugState,
    Quit,
}

/// Picks a format, to play here or online.
#[derive(Component)]
pub(crate) struct FormatPick {
    pub(crate) format: MatchFormat,
}

/// A text about the picked format.
#[derive(Component)]
enum FormatText {
    Title,
    About,
    /// How many play it online.
    Online,
}

/// Shown while this holds of the picked format.
#[derive(Component)]
struct ShownFor(fn(MatchFormat) -> bool);

#[derive(Component)]
struct PodSizePick(usize);
/// Play best of three, or one game.
#[derive(Component)]
struct BestOfThree(bool);
/// How strong the bots play (`GameplayConfig::bot_strength`).
#[derive(Component)]
struct StrengthPick(BotStrength);
/// What the picked strength means at the picked table, where it isn't plain.
#[derive(Component)]
struct StrengthNote;
/// Opens the deck picker (`deck_picker`), where each seat's deck is chosen.
#[derive(Component)]
pub(crate) struct PodDecksButton;
#[derive(Component)]
struct PodDecksLabel;

/// Which of the menu's texts a [`TextField`] edits.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum MenuField {
    PlayerName,
    HostPort,
    JoinAddr,
    DeckPath,
}

/// The line under "Host Game" while hosting.
#[derive(Component)]
struct HostingRow;
#[derive(Component)]
struct HostingText;
/// The games found on this network ([`LanGames`]).
#[derive(Component)]
struct LanGamesPanel;
/// Joins the game on the server at `.0`.
#[derive(Component)]
struct LanJoinButton(String);
#[derive(Component)]
struct RejoinBanner;

/// The offer of a guided game.
#[derive(Component)]
struct LearnBanner;
/// Feedback on the last action: [`MenuStatus`].
#[derive(Component)]
struct StatusText;
/// "Downloading card art… 120/1500".
#[derive(Component)]
struct DownloadText;

/// The menu at its widest, cards and all.
const MENU_W: f32 = 1200.0;

fn spawn_menu(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    fields: Res<MenuFields>,
    assets: Res<AssetServer>,
    store: Res<crate::config::ConfigStore>,
) {
    let f = &*fonts;
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                overflow: Overflow::scroll_y(),
                ..default()
            },
            BackgroundColor(theme::overlay_bg()),
            bevy::ui_widgets::ScrollArea,
            MenuRoot,
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: Val::Percent(100.0),
                max_width: Val::Px(MENU_W),
                // Auto margins centre it while it fits, and park it at the
                // top, scrollable, in a window too short for it.
                margin: UiRect::all(Val::Auto),
                flex_shrink: 0.0,
                padding: UiRect::axes(Val::Px(24.0), Val::Px(16.0)),
                ..column(14.0)
            })
            .with_children(|p| {
                header(p, f);
                if let Some(seat) = SavedSeat::load() {
                    rejoin_banner(p, f, &seat);
                }
                let gameplay = &store.0.gameplay;
                if NATIVE && !gameplay.seen_intro && !gameplay.lesson_declined {
                    learn_banner(p, f);
                }
                p.spawn(Node { align_items: AlignItems::Stretch, column_gap: Val::Px(20.0), ..default() })
                    .with_children(|main| {
                        // The pages take turns in one box, so that neither
                        // moves the rest of the menu.
                        main.spawn(Node {
                            flex_grow: 1.0,
                            flex_basis: Val::Px(0.0),
                            min_height: Val::Px(446.0),
                            align_items: AlignItems::Stretch,
                            ..default()
                        })
                        .with_children(|pages| {
                            if NATIVE {
                                play_page(pages, f, &fields);
                            }
                            online_page(pages, f, &fields);
                        });
                        card_fan(main, &assets);
                    });
                p.spawn((
                    text(f, "", 14.0, theme::ACCENT_ORANGE),
                    Node { min_height: Val::Px(18.0), ..default() },
                    StatusText,
                ));
                footer(p, f);
            });
        });
}

fn header(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    p.spawn(row(22.0)).with_children(|h| {
        h.spawn(ui::heading(f, "Crabomination", 30.0));
        if NATIVE {
            h.spawn(row(4.0)).with_children(|tabs| {
                for (page, label) in [(MenuPage::Play, "Play"), (MenuPage::Online, "Online")] {
                    tabs.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                            border: UiRect::bottom(Val::Px(2.0)),
                            ..default()
                        },
                        BorderColor::all(Color::NONE),
                        PageTab(page),
                        children![text(f, label, 18.0, theme::text_secondary())],
                    ));
                }
            });
        }
        h.spawn(Node { flex_grow: 1.0, ..default() });
        h.spawn(row(2.0)).with_children(|r| {
            if NATIVE {
                button(r, f, "Learn to Play", Look::Quiet, MenuAction::Learn);
                button(r, f, "Puzzles", Look::Quiet, crate::systems::puzzles::OpenPuzzlesButton);
            } else {
                // The Play page has them, and a browser doesn't have that.
                button(r, f, "Decks", Look::Quiet, crate::saved_decks::SavedDecksButton);
            }
            button(r, f, "History", Look::Quiet, crate::systems::match_history::OpenHistoryButton);
            button(r, f, "Settings", Look::Quiet, crate::systems::settings_menu::OpenSettingsButton);
            if NATIVE {
                button(r, f, "Quit", Look::Quiet, MenuAction::Quit);
            }
        });
    });
}

/// Offered when the last match on a server didn't end, or a draft at a table
/// there: the game crashed, or gave up on the connection.
fn rejoin_banner(p: &mut ChildSpawnerCommands, f: &UiFonts, seat: &SavedSeat) {
    p.spawn((
        Node {
            padding: UiRect::axes(Val::Px(16.0), Val::Px(8.0)),
            border_radius: BorderRadius::all(theme::RADIUS_PANEL),
            ..row(10.0)
        },
        BackgroundColor(theme::BUTTON_WARN_BG),
        RejoinBanner,
    ))
    .with_children(|b| {
        let place = if crate::online::is_here(&seat.addr) { "this computer" } else { &seat.addr };
        let (what, way_back) = if seat.at_table {
            (format!("You were at a table on {place}, with a game to come."), "Back to the Table")
        } else {
            (format!("Your last match, on {place}, didn't finish."), "Rejoin Last Match")
        };
        b.spawn((body(f, what), Node { flex_grow: 1.0, ..default() }));
        button(b, f, way_back, Look::Primary, MenuAction::Rejoin);
        button(b, f, "Dismiss", Look::Quiet, MenuAction::ForgetMatch);
    });
}

/// Offered to someone who hasn't played a game here.
fn learn_banner(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    p.spawn((
        Node {
            padding: UiRect::axes(Val::Px(16.0), Val::Px(8.0)),
            border_radius: BorderRadius::all(theme::RADIUS_PANEL),
            ..row(10.0)
        },
        BackgroundColor(theme::BUTTON_INFO_BG),
        LearnBanner,
    ))
    .with_children(|b| {
        let what = "New here? A short guided game explains the rules and the controls as you play.";
        b.spawn((body(f, what), Node { flex_grow: 1.0, ..default() }));
        button(b, f, "Learn to Play", Look::Primary, MenuAction::Learn);
        button(b, f, "Not Now", Look::Quiet, MenuAction::NotNow);
    });
}

/// Pick a format on the left; what it is and how to start it on the right.
fn play_page(p: &mut ChildSpawnerCommands, f: &UiFonts, fields: &MenuFields) {
    let page = ui::panel(p, f, "", |p| {
        p.spawn(Node { flex_grow: 1.0, column_gap: Val::Px(22.0), ..default() }).with_children(|p| {
            p.spawn(Node { width: Val::Px(228.0), flex_shrink: 0.0, ..column(6.0) }).with_children(|list| {
                for format in MatchFormat::ALL {
                    ui::pick(list, f, format.title(), Some(format.tagline()), FormatPick { format });
                }
            });
            p.spawn(Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..column(12.0) }).with_children(|d| {
                d.spawn((ui::heading(f, "", 22.0), FormatText::Title));
                d.spawn((body(f, ""), FormatText::About));
                pod_options(d, f);
                match_options(d, f);
                strength_options(d, f);
                with_node(button(d, f, "Play vs Bots", Look::Main, MenuAction::Play), |mut n| {
                    n.margin.top = Val::Px(4.0);
                });
                d.spawn(Node { flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(8.0), ..row(8.0) }).with_children(|r| {
                    button(r, f, "Draft a Deck First", Look::Plain, (MenuAction::Draft, ShownFor(MatchFormat::has_draft)));
                    let sealed = ShownFor(|format| format == MatchFormat::Sealed);
                    button(r, f, "Open a Sealed Pool", Look::Plain, (crate::deck_builder::NewDeck::Pool, sealed));
                    button(r, f, "Watch Bots Play", Look::Plain, MenuAction::WatchBots);
                });
                // Down at the bottom, whatever the format has above it.
                d.spawn(Node { flex_grow: 1.0, ..default() });
                own_deck(d, f, fields);
            });
        });
    });
    fill_page(page, MenuPage::Play);
}

/// Commander's: how many play, and what they play. They apply to a decklist
/// you bring too.
fn pod_options(d: &mut ChildSpawnerCommands, f: &UiFonts) {
    d.spawn((column(8.0), ShownFor(|format| format == MatchFormat::Commander))).with_children(|o| {
        o.spawn(row(8.0)).with_children(|r| {
            r.spawn((body(f, "Players"), Node { width: Val::Px(70.0), ..default() }));
            for size in POD_SIZES {
                ui::pick(r, f, &size.to_string(), None, PodSizePick(size));
            }
        });
        o.spawn(row(8.0)).with_children(|r| {
            r.spawn((body(f, "Decks"), Node { width: Val::Px(70.0), ..default() }));
            ui::button_with(r, f, "", Look::Plain, PodDecksButton, PodDecksLabel);
        });
    });
}

/// A duel's: one game, or a match of them.
fn match_options(d: &mut ChildSpawnerCommands, f: &UiFonts) {
    d.spawn((row(8.0), ShownFor(|format| format != MatchFormat::Commander))).with_children(|r| {
        r.spawn((body(f, "Match"), Node { width: Val::Px(70.0), ..default() }));
        ui::pick(r, f, "One Game", None, BestOfThree(false));
        ui::pick(r, f, "Best of Three", None, BestOfThree(true));
    });
}

/// How strong the bots are, whatever the format.
fn strength_options(d: &mut ChildSpawnerCommands, f: &UiFonts) {
    d.spawn(row(8.0)).with_children(|r| {
        r.spawn((body(f, "Bots"), Node { width: Val::Px(70.0), ..default() }));
        for strength in BotStrength::ALL {
            ui::pick(r, f, strength.label(), None, StrengthPick(strength));
        }
        r.spawn((note(f, ""), StrengthNote));
    });
}

/// Play a decklist of your own (`deck_import`): from the ones kept
/// (`saved_decks`), one built here (`deck_builder`), off the clipboard, or a
/// file.
fn own_deck(d: &mut ChildSpawnerCommands, f: &UiFonts, fields: &MenuFields) {
    d.spawn(text(f, "Or play a deck of your own", 14.0, theme::ACCENT_GOLD));
    d.spawn(row(8.0)).with_children(|r| {
        button(r, f, "Your Decks", Look::Plain, crate::saved_decks::SavedDecksButton);
        button(r, f, "Build a Deck", Look::Plain, crate::deck_builder::NewDeck::Empty);
        button(r, f, "Paste a Decklist", Look::Plain, crate::deck_import::PasteDeckButton);
    });
    d.spawn(row(8.0)).with_children(|r| {
        menu_field(r, f, fields, MenuField::DeckPath);
        button(r, f, "Open File", Look::Plain, crate::deck_import::ImportDeckButton);
    });
}

fn online_page(p: &mut ChildSpawnerCommands, f: &UiFonts, fields: &MenuFields) {
    let mut page = p.spawn(column(14.0));
    page.with_children(|p| {
        let name = ui::panel(p, f, "", |n| {
            n.spawn(row(12.0)).with_children(|r| {
                r.spawn(body(f, "Your name"));
                menu_field(r, f, fields, MenuField::PlayerName);
            });
        });
        with_node(name, |mut n| n.padding = UiRect::axes(Val::Px(16.0), Val::Px(10.0)));
        p.spawn(Node { flex_grow: 1.0, column_gap: Val::Px(14.0), ..default() }).with_children(|p| {
            let half = |mut n: Mut<Node>| {
                n.flex_grow = 1.0;
                n.flex_basis = Val::Px(0.0);
            };
            let join = ui::panel(p, f, "Join a game", |j| {
                // Browsers can't search the network.
                if NATIVE {
                    j.spawn((column(6.0), LanGamesPanel));
                }
                j.spawn(Node { flex_grow: 1.0, ..default() });
                j.spawn(body(f, "Have an invite?"));
                j.spawn(row(8.0)).with_children(|r| {
                    menu_field(r, f, fields, MenuField::JoinAddr);
                    button(r, f, "Join Game", Look::Primary, MenuAction::Join);
                });
                j.spawn(note(f, "A server's address works too, and shows the games on it."));
            });
            with_node(join, half);
            if NATIVE {
                with_node(ui::panel(p, f, "Host a game", |h| host_panel(h, f, fields)), half);
            }
        });
    });
    fill_page(page, MenuPage::Online);
}

fn host_panel(h: &mut ChildSpawnerCommands, f: &UiFonts, fields: &MenuFields) {
    format_picks(h, f);
    button(h, f, "Host Game", Look::Main, MenuAction::Host);
    h.spawn((
        Node { justify_content: JustifyContent::SpaceBetween, display: Display::None, ..row(8.0) },
        HostingRow,
    ))
    .with_children(|r| {
        r.spawn((text(f, "", 13.0, theme::TEXT_INFO), Node { flex_shrink: 1.0, ..default() }, HostingText));
        button(r, f, "Stop Hosting", Look::Plain, MenuAction::StopHosting);
    });
    h.spawn(Node { flex_grow: 1.0, ..default() });
    h.spawn(note(f, "Players on your network see your game in their menu. For anyone else, you get an invite to send."));
    h.spawn(row(8.0)).with_children(|r| {
        r.spawn(note(f, "Port"));
        r.spawn(Node { width: Val::Px(90.0), ..default() })
            .with_children(|r| menu_field(r, f, fields, MenuField::HostPort));
    });
}

/// The formats a server can deal, to host or make a game of, and a line about
/// the one picked.
pub(crate) fn format_picks(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    p.spawn(Node { flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(6.0), ..row(6.0) }).with_children(|r| {
        for format in MatchFormat::ALL {
            ui::pick(r, f, format.title(), None, FormatPick { format });
        }
    });
    p.spawn((note(f, ""), FormatText::Online));
}

/// Give a page the whole box, and its turn in it.
fn fill_page(mut page: bevy::ecs::system::EntityCommands, which: MenuPage) {
    page.insert(PageBox(which));
    with_node(page, |mut n| {
        n.flex_grow = 1.0;
        n.flex_basis = Val::Px(0.0);
    });
}

fn menu_field(p: &mut ChildSpawnerCommands, f: &UiFonts, fields: &MenuFields, which: MenuField) {
    let field = TextField {
        text: fields.get(which).clone(),
        hint: match which {
            MenuField::PlayerName => "Player",
            MenuField::HostPort => "7777",
            MenuField::JoinAddr => "Paste it here",
            MenuField::DeckPath => "deck.txt",
        },
        max: match which {
            MenuField::PlayerName => MAX_PLAYER_NAME_LEN,
            MenuField::HostPort => 5,
            MenuField::JoinAddr => 80,
            MenuField::DeckPath => 160,
        },
        accepts: match which {
            MenuField::PlayerName => |ch| ch.is_ascii_alphanumeric() || " -_.".contains(ch),
            MenuField::HostPort => |ch| ch.is_ascii_digit(),
            MenuField::JoinAddr => accepts_in_address,
            MenuField::DeckPath => |ch| !ch.is_control(),
        },
    };
    ui::text_field(p, f, field, which);
}

/// An invite, a host name, an IPv6 address, a `wss://` one.
pub(super) fn accepts_in_address(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ".:-_/[] ".contains(ch)
}

fn footer(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    p.spawn(Node { min_height: Val::Px(32.0), ..row(6.0) }).with_children(|r| {
        r.spawn((note(f, ""), Node { flex_grow: 1.0, flex_shrink: 1.0, ..default() }, DownloadText));
        if NATIVE {
            r.spawn(note(f, "Developer tools:"));
            button(r, f, "Audit Cards", Look::Faint, MenuAction::AuditCards);
            button(r, f, "Load Latest Debug State", Look::Faint, MenuAction::LoadDebugState);
        }
    });
}

fn despawn_menu(mut commands: Commands, q: Query<Entity, With<MenuRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

// ── The cards beside the pages ───────────────────────────────────────────────

/// A fan of three cards from the picked format, or in Commander the table's
/// commanders: yours in front.
#[derive(Component)]
struct CardFan;

/// 0 is the one in front.
#[derive(Component)]
struct FanCard(usize);

const FAN_W: f32 = 380.0;
const FAN_H: f32 = 400.0;
const FAN_CARD: Vec2 = Vec2::new(212.0, 296.0);
/// The narrowest window, in UI px, with room for the fan beside the pages.
const FAN_FITS: f32 = 1160.0;

fn card_fan(p: &mut ChildSpawnerCommands, assets: &AssetServer) {
    p.spawn((
        Node {
            width: Val::Px(FAN_W),
            height: Val::Px(FAN_H),
            flex_shrink: 0.0,
            align_self: AlignSelf::Center,
            ..default()
        },
        Pickable::IGNORE,
        CardFan,
    ))
    .with_children(|fan| {
        for (place, x, y, turn, light) in [(1, -72.0, 20.0, -0.16, 0.7), (2, 72.0, 20.0, 0.16, 0.7), (0, 0.0, 0.0, 0.0, 1.0)] {
            fan.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px((FAN_W - FAN_CARD.x) / 2.0),
                    top: Val::Px((FAN_H - FAN_CARD.y) / 2.0),
                    width: Val::Px(FAN_CARD.x),
                    height: Val::Px(FAN_CARD.y),
                    border_radius: BorderRadius::all(Val::Px(11.0)),
                    ..default()
                },
                ImageNode { image: assets.load(CARD_BACK), color: Color::srgb(light, light, light), ..default() },
                UiTransform {
                    translation: bevy::ui::Val2::px(x, y),
                    rotation: Rot2::radians(turn),
                    ..UiTransform::IDENTITY
                },
                BoxShadow::new(Color::BLACK.with_alpha(0.6), Val::ZERO, Val::Px(6.0), Val::ZERO, Val::Px(16.0)),
                Pickable::IGNORE,
                FanCard(place),
            ));
        }
    });
}

const CARD_BACK: &str = "cardback.png";

fn fit_cards(windows: Query<&Window>, scale: Res<UiScale>, mut fans: Query<&mut Node, With<CardFan>>) {
    let Ok(window) = windows.single() else { return };
    for mut node in &mut fans {
        show(&mut node, window.width() / scale.0 >= FAN_FITS);
    }
}

/// Turn up the cards of the picked format. One whose art isn't on disk yet
/// stays face down while it downloads.
fn deal_cards(
    fields: Res<MenuFields>,
    art: Res<crate::scryfall::CardArtDir>,
    assets: Res<AssetServer>,
    time: Res<Time<Real>>,
    mut cards: Query<(Ref<FanCard>, &mut ImageNode)>,
    mut dealt: Local<Option<(MatchFormat, usize, PodDecks)>>,
    mut waiting: Local<[Option<String>; 3]>,
    mut look_again: Local<f32>,
) {
    let now = (fields.format, fields.pod_size, fields.pod_decks.clone());
    if dealt.as_ref() != Some(&now) || cards.iter().any(|(c, _)| c.is_added()) {
        *waiting = fan_cards(&fields);
        *dealt = Some(now);
        *look_again = 0.0;
        for (card, mut image) in &mut cards {
            // The back, until the front turns out to be there.
            if waiting[card.0].is_none() {
                image.image = assets.load(CARD_BACK);
            }
        }
    }
    *look_again -= time.delta_secs();
    if *look_again > 0.0 || waiting.iter().all(Option::is_none) {
        return;
    }
    *look_again = 1.0;
    for (card, mut image) in &mut cards {
        let Some(name) = &waiting[card.0] else { continue };
        // Naming its file is what asks for the download.
        let front = crate::scryfall::card_front_asset_path(name);
        if art.has_art(name) {
            image.image = assets.load(front);
            waiting[card.0] = None;
        } else {
            image.image = assets.load(CARD_BACK);
        }
    }
}

/// The fan's cards, front first; `None` is face down.
fn fan_cards(fields: &MenuFields) -> [Option<String>; 3] {
    let named = |names: [&str; 3]| names.map(|n| Some(n.to_string()));
    match fields.format {
        MatchFormat::Modern => named(["Tarmogoyf", "Devourer of Destiny", "Goryo's Vengeance"]),
        MatchFormat::Cube => named(["Crabomination", "Ragavan, Nimble Pilferer", "Swords to Plowshares"]),
        MatchFormat::Sos => named(["Quandrix, the Proof", "Witherbloom, the Balancer", "Lorehold, the Historian"]),
        MatchFormat::Sealed => {
            named(["Prismari, the Inspiration", "Silverquill, the Disputant", "Quandrix, the Proof"])
        }
        MatchFormat::Commander => {
            let mut commanders = (0..fields.pod_size.min(3)).map(|seat| fields.pod_decks.seat(seat).commander());
            std::array::from_fn(|_| commanders.next().flatten())
        }
    }
}

impl DeckChoice {
    /// The (first) commander it is led by; `None` if that isn't settled yet.
    fn commander(&self) -> Option<String> {
        let first = match self {
            DeckChoice::Random => return None,
            DeckChoice::Stock(i) => crabomination::pod::target_decks().get(*i)?.commanders.first().copied()?,
            DeckChoice::Saved(name) => crate::saved_decks::find(name)?.commander_seat()?.0.first().copied()?,
        };
        Some(first().name.to_string())
    }
}

// ── Keeping it current ───────────────────────────────────────────────────────

fn pick_page(tabs: Query<(&Interaction, &PageTab), Changed<Interaction>>, mut page: ResMut<MenuPage>) {
    if let Some((_, tab)) = tabs.iter().find(|(i, _)| **i == Interaction::Pressed) {
        page.set_if_neq(tab.0);
    }
}

fn show_page(
    page: Res<MenuPage>,
    mut pages: Query<(&PageBox, &mut Node)>,
    mut tabs: Query<(&PageTab, &Interaction, &Children, &mut BorderColor)>,
    mut labels: Query<&mut TextColor>,
) {
    for (it, mut node) in &mut pages {
        show(&mut node, it.0 == *page);
    }
    for (tab, interaction, children, mut border) in &mut tabs {
        let (edge, color) = match (tab.0 == *page, *interaction) {
            (true, _) => (theme::ACCENT_GOLD, theme::ACCENT_GOLD),
            (false, Interaction::None) => (Color::NONE, theme::text_secondary()),
            (false, _) => (theme::text_muted(), theme::TEXT_PRIMARY),
        };
        border.set_if_neq(BorderColor::all(edge));
        for label in children {
            if let Ok(mut label) = labels.get_mut(*label) {
                label.set_if_neq(TextColor(color));
            }
        }
    }
}

impl MenuFields {
    fn get(&self, which: MenuField) -> &String {
        match which {
            MenuField::PlayerName => &self.player_name,
            MenuField::HostPort => &self.host_port,
            MenuField::JoinAddr => &self.join_addr,
            MenuField::DeckPath => &self.deck_path,
        }
    }
}

/// Take in what is typed, and keep it for the next launch.
fn keep_fields(
    typed: Query<(&TextField, &MenuField), Changed<TextField>>,
    mut fields: ResMut<MenuFields>,
    mut status: ResMut<MenuStatus>,
    mut config: ResMut<crate::config::ConfigStore>,
) {
    for (field, which) in &typed {
        if *fields.get(*which) == field.text {
            continue;
        }
        let text = field.text.clone();
        // The last action's complaint may be about what is being fixed.
        status.0.clear();
        match which {
            MenuField::PlayerName => fields.player_name = text.clone(),
            MenuField::HostPort => fields.host_port = text.clone(),
            MenuField::JoinAddr => fields.join_addr = text.clone(),
            MenuField::DeckPath => fields.deck_path = text.clone(),
        }
        // Through the live document: editing the file directly would be
        // undone by the next save.
        crate::config::update_store(&mut config, |c| match which {
            MenuField::PlayerName => c.gameplay.player_name = text,
            MenuField::HostPort => {}
            MenuField::JoinAddr => c.gameplay.join_addr = address_to_keep(&text),
            MenuField::DeckPath => c.gameplay.deck_path = text,
        });
    }
}

fn pick_format(
    picks: Query<(&Interaction, &FormatPick), Changed<Interaction>>,
    mut fields: ResMut<MenuFields>,
    mut status: ResMut<MenuStatus>,
) {
    if let Some((_, pick)) = picks.iter().find(|(i, p)| **i == Interaction::Pressed && fields.format != p.format) {
        fields.format = pick.format;
        // Such as why a decklist isn't legal in the last one.
        status.0.clear();
    }
}

fn mark_format(fields: Res<MenuFields>, mut picks: Query<(&FormatPick, &mut Pick)>) {
    for (it, mut pick) in &mut picks {
        pick.set_if_neq(Pick(fields.format == it.format));
    }
}

fn pick_best_of_three(
    pressed: Query<(&Interaction, &BestOfThree), Changed<Interaction>>,
    mut picks: Query<(&BestOfThree, &mut Pick)>,
    mut fields: ResMut<MenuFields>,
    mut config: ResMut<crate::config::ConfigStore>,
) {
    if let Some((_, it)) = pressed.iter().find(|(i, it)| **i == Interaction::Pressed && it.0 != fields.best_of_three) {
        fields.best_of_three = it.0;
        crate::config::update_store(&mut config, |c| c.gameplay.best_of_three = it.0);
    }
    for (it, mut pick) in &mut picks {
        pick.set_if_neq(Pick(it.0 == fields.best_of_three));
    }
}

fn pick_strength(
    pressed: Query<(&Interaction, &StrengthPick), Changed<Interaction>>,
    mut picks: Query<(&StrengthPick, &mut Pick)>,
    mut notes: Query<&mut Text, With<StrengthNote>>,
    fields: Res<MenuFields>,
    mut config: ResMut<crate::config::ConfigStore>,
) {
    if let Some((_, it)) = pressed.iter().find(|(i, _)| **i == Interaction::Pressed)
        && it.0 != config.0.gameplay.bot_strength
    {
        crate::config::update_store(&mut config, |c| c.gameplay.bot_strength = it.0);
    }
    let strength = config.0.gameplay.bot_strength;
    for (it, mut pick) in &mut picks {
        pick.set_if_neq(Pick(it.0 == strength));
    }
    let seats = if fields.format == MatchFormat::Commander { fields.pod_size } else { 2 };
    for mut text in &mut notes {
        set_text(&mut text, strength.note(seats));
    }
}

fn pick_pod_size(mut picks: Query<(Ref<Interaction>, &PodSizePick, &mut Pick)>, mut fields: ResMut<MenuFields>) {
    for (interaction, size, _) in &picks {
        if interaction.is_changed() && *interaction == Interaction::Pressed {
            fields.pod_size = size.0;
        }
    }
    for (_, size, mut pick) in &mut picks {
        pick.set_if_neq(Pick(size.0 == fields.pod_size));
    }
}

/// The picked format's words and options. The menu is new each time, so this
/// can't wait for `MenuFields` to change.
fn describe_format(
    fields: Res<MenuFields>,
    mut texts: Query<(&FormatText, &mut Text), Without<PodDecksLabel>>,
    mut parts: Query<(&ShownFor, &mut Node)>,
    mut decks: Query<&mut Text, With<PodDecksLabel>>,
) {
    let format = fields.format;
    for (which, mut text) in &mut texts {
        match which {
            FormatText::Title => set_text(&mut text, format.title()),
            FormatText::About => set_text(&mut text, format.about()),
            FormatText::Online => set_text(&mut text, online_note(format)),
        }
    }
    for (shown_for, mut node) in &mut parts {
        show(&mut node, shown_for.0(format));
    }
    for mut label in &mut decks {
        set_text(&mut label, crate::deck_picker::decks_summary(&fields.pod_decks, fields.pod_size));
    }
}

/// What playing `format` on a server means.
fn online_note(format: MatchFormat) -> &'static str {
    match format {
        MatchFormat::Commander => "For 2 to 4 players. Bots can fill the empty seats, and you can bring your own deck.",
        MatchFormat::Modern => "For 2 players. You can bring your own deck, or be dealt one.",
        MatchFormat::Sealed => "For 2 to 4 players. Everyone opens six packs and builds a deck from them, bots too.",
        _ => "For 2 players, each dealt a deck. Or 2 to 4 of you draft your own.",
    }
}

fn refresh_hosting(
    hosting: Res<Hosting>,
    mut rows: Query<&mut Node, With<HostingRow>>,
    mut texts: Query<&mut Text, With<HostingText>>,
) {
    let summary = hosting.summary();
    for mut node in &mut rows {
        show(&mut node, summary.is_some());
    }
    for mut text in &mut texts {
        set_text(&mut text, summary.as_deref().unwrap_or_default());
    }
}

/// List the games on this network as the search finds them.
fn refresh_lan_games(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    games: Res<LanGames>,
    panel_q: Query<(Entity, Ref<LanGamesPanel>)>,
    mut shown: Local<Option<Vec<crate::online::LanGame>>>,
) {
    let Ok((panel, marker)) = panel_q.single() else { return };
    let found = games.found();
    if *shown == found && !marker.is_added() {
        return;
    }
    let f = &*fonts;
    commands.entity(panel).despawn_related::<Children>().with_children(|p| {
        let heading = match &found {
            None => "Looking for games on your network…",
            Some(games) if games.is_empty() => "No games on your network yet. New ones show up here.",
            Some(_) => "On your network",
        };
        p.spawn(note(f, heading));
        for game in found.iter().flatten() {
            p.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                    justify_content: JustifyContent::SpaceBetween,
                    border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                    ..row(10.0)
                },
                BackgroundColor(theme::PANEL_BG_RAISED),
            ))
            .with_children(|r| {
                r.spawn(Node { flex_shrink: 1.0, ..column(2.0) }).with_children(|c| {
                    c.spawn(text(f, game.name.clone(), 15.0, theme::TEXT_PRIMARY));
                    c.spawn(note(f, format!("{} · {}", game.about, game.addr)));
                });
                if game.compatible {
                    // With nothing to join there is still a match to watch,
                    // or a game to start.
                    let (label, look) = if game.open { ("Join", Look::Primary) } else { ("Look In", Look::Plain) };
                    button(r, f, label, look, LanJoinButton(game.addr.clone()));
                }
            });
        }
    });
    *shown = found;
}

fn refresh_status(status: Res<MenuStatus>, mut q: Query<&mut Text, With<StatusText>>) {
    for mut text in &mut q {
        set_text(&mut text, &status.0);
    }
}

/// What the art downloads are doing; silent when they aren't.
fn refresh_download_progress(
    prefetch: Option<Res<crate::scryfall::ImagePrefetch>>,
    mut q: Query<&mut Text, With<DownloadText>>,
) {
    use std::sync::atomic::Ordering;
    let Some(prefetch) = prefetch else { return };
    let total = prefetch.total.load(Ordering::Relaxed);
    let done = prefetch.done.load(Ordering::Relaxed);
    let finished = prefetch.finished.load(Ordering::Relaxed);
    // `done == total` too: the on-demand downloader never finishes, it idles.
    let label = if finished || done >= total {
        String::new()
    } else if prefetch.converting.load(Ordering::Relaxed) {
        format!("Converting cached card art to JPEG…  {done}/{total} (once only)")
    } else {
        format!("Downloading card art…  {done}/{total}. You can play meanwhile.")
    };
    for mut text in &mut q {
        set_text(&mut text, &label);
    }
}

// ── What the buttons do ──────────────────────────────────────────────────────

/// The ways online from the menu. Each ends up in the lobby screen, which does
/// the connecting, or says in the menu's status line why not.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct GoOnline<'w> {
    next_state: ResMut<'w, NextState<AppState>>,
    lobby_server: ResMut<'w, PendingLobbyServer>,
    status: ResMut<'w, MenuStatus>,
    hosting: ResMut<'w, Hosting>,
    page: ResMut<'w, MenuPage>,
}

impl GoOnline<'_> {
    /// Host on the port in `fields`, or carry on hosting, and make a game of
    /// the menu's format there.
    pub(crate) fn host(&mut self, fields: &MenuFields) {
        let name = sanitize_name(&fields.player_name);
        let port = if fields.host_port.is_empty() { DEFAULT_HOST_PORT } else { &fields.host_port };
        let hosted = match port.parse::<u16>() {
            Ok(port) if port > 0 => self.hosting.start(port, &name),
            _ => Err(format!("{port} isn't a port. Use a number from 1 to 65535.")),
        };
        self.go(fields, hosted.map(|addr| (addr, Arrival::Create(fields.format))));
    }

    /// Join by what the player typed: an invite or a server's address.
    pub(crate) fn join(&mut self, fields: &MenuFields, typed: &str) {
        self.go(fields, join_target(typed));
    }

    fn go(&mut self, fields: &MenuFields, to: Result<(String, Arrival), String>) {
        self.page.set_if_neq(MenuPage::Online);
        match to {
            Ok((addr, then)) => {
                self.status.0.clear();
                self.lobby_server.0 = Some(LobbyConnect { addr, name: sanitize_name(&fields.player_name), then });
                self.next_state.set(AppState::Lobby);
            }
            Err(why) => self.status.0 = why,
        }
    }
}

/// What the join field starts with next time. An invite's game is over by
/// then, but its server may have another one.
fn address_to_keep(typed: &str) -> String {
    match invite::parse(typed) {
        Some(JoinTarget::Invite { addr, .. }) => crate::online::dial_addr(&addr),
        _ => typed.to_string(),
    }
}

/// Where the join field leads.
pub(super) fn join_target(typed: &str) -> Result<(String, Arrival), String> {
    match invite::parse(typed) {
        None => Err("Enter an invite, or a server's address, to join.".into()),
        Some(JoinTarget::Code(code)) => Err(format!(
            "{code} is a lobby's code, which doesn't say what server it is on. Ask for the whole invite, or \
             join the server and enter the code there."
        )),
        Some(JoinTarget::Invite { addr, code }) => Ok((crate::online::dial_addr(&addr), Arrival::Join(code))),
        Some(JoinTarget::Server(addr)) if addr.contains(char::is_whitespace) => {
            Err(format!("\"{addr}\" isn't an invite or a server's address. Check that all of it is there."))
        }
        Some(JoinTarget::Server(addr)) => Ok((addr, Arrival::Browse)),
    }
}

#[allow(clippy::too_many_arguments)]
fn menu_actions(
    mut commands: Commands,
    mut online: GoOnline,
    mut pending: ResMut<PendingNetMode>,
    mut pending_draft: ResMut<PendingDraftFormat>,
    fields: Res<MenuFields>,
    buttons: Query<(&Interaction, &MenuAction), Changed<Interaction>>,
    mut entered: MessageReader<FieldEntered>,
    typed_in: Query<&MenuField>,
    banners: Query<Entity, With<RejoinBanner>>,
    offers: Query<Entity, With<LearnBanner>>,
    mut store: ResMut<crate::config::ConfigStore>,
    mut exit: MessageWriter<AppExit>,
    mut warned: Local<bool>,
) {
    let pressed = buttons.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, action)| *action);
    let entered = entered
        .read()
        .any(|e| typed_in.get(e.0) == Ok(&MenuField::JoinAddr))
        .then_some(MenuAction::Join);
    let Some(action) = pressed.or(entered) else { return };
    let format = fields.format;
    let play = match action {
        MenuAction::Play => NetMode::LocalBot,
        MenuAction::WatchBots => NetMode::SpectateBots,
        MenuAction::Learn => NetMode::Lesson,
        MenuAction::NotNow => {
            crate::config::update_store(&mut store, |config| config.gameplay.lesson_declined = true);
            for offer in &offers {
                commands.entity(offer).despawn();
            }
            return;
        }
        MenuAction::Draft => {
            // The draft reads its format on entry, and the match after it
            // takes the decks it leaves behind.
            pending_draft.0 = format;
            pending.0 = Some((NetMode::LocalBot, format));
            online.next_state.set(AppState::Drafting);
            return;
        }
        MenuAction::Rejoin => match SavedSeat::load() {
            Some(SavedSeat { addr, token, at_table: true, .. }) => {
                online.hosting.host_again(&addr, &sanitize_name(&fields.player_name));
                return online.go(&fields, Ok((addr, Arrival::PlayAgain(token))));
            }
            Some(SavedSeat { addr, token, format, .. }) => {
                pending.0 = Some((NetMode::Rejoin { addr, token }, format));
                online.next_state.set(AppState::InGame);
                return;
            }
            None => {
                online.status.0 = "Can't rejoin: that match's details are gone.".into();
                return;
            }
        },
        MenuAction::LoadDebugState => match crate::debug_export::list_exports().into_iter().next() {
            Some(path) => NetMode::LoadDebugState { path },
            None => {
                online.status.0 = "No debug state files found in <repo>/debug/.".into();
                return;
            }
        },
        MenuAction::ForgetMatch => {
            crate::storage::remove(crate::net_plugin::RESUME_STORAGE_KEY);
            for banner in &banners {
                commands.entity(banner).despawn();
            }
            return;
        }
        MenuAction::AuditCards => return online.next_state.set(AppState::Audit),
        MenuAction::Host => return online.host(&fields),
        MenuAction::StopHosting => return online.hosting.stop(),
        MenuAction::Join => return online.join(&fields, &fields.join_addr),
        MenuAction::Quit => {
            if online.hosting.playing() > 0 && !std::mem::replace(&mut *warned, true) {
                online.status.0 =
                    "People are still playing on your server, and quitting stops it. Press Quit again to quit.".into();
            } else {
                exit.write(AppExit::Success);
            }
            return;
        }
    };
    pending.0 = Some((play, format));
    online.next_state.set(AppState::InGame);
}

fn join_lan_game(
    mut online: GoOnline,
    fields: Res<MenuFields>,
    games: Query<(&Interaction, &LanJoinButton), Changed<Interaction>>,
) {
    if let Some((_, game)) = games.iter().find(|(i, _)| **i == Interaction::Pressed) {
        online.go(&fields, Ok((game.0.clone(), Arrival::OnlyGame)));
    }
}

/// A puzzle picked in Puzzles starts its match.
fn start_picked_puzzle(
    mut picked: ResMut<crate::systems::puzzles::PickedPuzzle>,
    mut pending: ResMut<PendingNetMode>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    if let Some(index) = picked.0.take() {
        pending.0 = Some((NetMode::Puzzle { index }, MatchFormat::Modern));
        next_state.set(AppState::InGame);
    }
}

/// One-shot: launched with `--load-state <path>`, `--play <format>` or a
/// layout fixture, go straight into that match.
fn apply_cli_boot_hint(
    mut hint: ResMut<CliBootHint>,
    mut boot_format: ResMut<CliBootFormat>,
    mut pending: ResMut<PendingNetMode>,
    mut next_state: ResMut<NextState<AppState>>,
    fields: Res<MenuFields>,
    mut harness: ResMut<crate::layout_harness::HarnessArgs>,
) {
    pending.0 = Some(if let Some(format) = boot_format.0.take() {
        (NetMode::LocalBot, format)
    } else if let Some(seats) = harness.fixture_seats.take() {
        (NetMode::LayoutFixture { seats }, if seats > 2 { MatchFormat::Commander } else { MatchFormat::Modern })
    } else if std::mem::take(&mut harness.lesson) {
        (NetMode::Lesson, MatchFormat::Modern)
    } else if let Some(path) = hint.0.take() {
        (NetMode::LoadDebugState { path }, fields.format)
    } else {
        return;
    });
    next_state.set(AppState::InGame);
}

/// The seat a crash left behind (`net_plugin::RESUME_STORAGE_KEY`).
struct SavedSeat {
    addr: String,
    token: String,
    format: MatchFormat,
    /// At a table in the lobby, rather than in a match.
    at_table: bool,
}

impl SavedSeat {
    fn load() -> Option<SavedSeat> {
        let raw = crate::storage::load(crate::net_plugin::RESUME_STORAGE_KEY)?;
        let mut lines = raw.lines().map(str::trim);
        let [addr, token] = [lines.next()?.to_string(), lines.next()?.to_string()];
        if addr.is_empty() || token.is_empty() {
            return None;
        }
        let format = match lines.next().unwrap_or_default() {
            "Cube" => MatchFormat::Cube,
            "Sos" => MatchFormat::Sos,
            "Sealed" => MatchFormat::Sealed,
            "Commander" => MatchFormat::Commander,
            _ => MatchFormat::Modern,
        };
        Some(SavedSeat { addr, token, format, at_table: lines.next() == Some("table") })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A misspelt card would sit face down for good.
    #[test]
    fn the_fan_shows_cards_the_game_has() {
        for format in MatchFormat::ALL {
            let mut fields = MenuFields { format, ..default() };
            fields.pod_decks.bots[0] = DeckChoice::Stock(0);
            let cards = fan_cards(&fields);
            for name in cards.iter().flatten() {
                assert!(crabomination::catalog::lookup_by_name(name).is_some(), "{name}");
            }
            // The other bots' decks are dealt when the game starts.
            let face_up = if format == MatchFormat::Commander { 2 } else { 3 };
            assert_eq!(cards.iter().flatten().count(), face_up, "{format:?}");
        }
    }

    /// An invite is for one game, which is over by the time the field is
    /// filled in again: its server is what's worth keeping.
    #[test]
    fn the_join_field_keeps_the_server_and_not_the_invite() {
        assert_eq!(address_to_keep("192.0.2.7:7777/K7QF2"), "192.0.2.7:7777");
        assert_eq!(address_to_keep("crab.example.net"), "crab.example.net");
        assert!(join_target("join my game").unwrap_err().contains("isn't an invite"));
    }

    /// A hosted "Sealed" game once dealt Strixhaven decks: what is picked is
    /// what the server is asked for, and what is played.
    #[test]
    fn a_server_plays_the_format_that_is_picked() {
        for format in MatchFormat::ALL {
            assert_eq!(MatchFormat::from(format.to_lobby_format()), format);
        }
    }
}
