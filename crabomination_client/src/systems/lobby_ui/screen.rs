//! The lobby on screen. Each [`View`] is laid out once, from [`Part`]s that are
//! filled again when what they show has changed, so that what doesn't (a line
//! being typed, a button under the pointer) is left alone.

use bevy::platform::time::Instant;
use bevy::prelude::*;

use crabomination::turn_draft::DraftStyle;
use crabomination::format::{CardPool, CommanderKind};
use crabomination::fra_mode::SealedSet;
use crabomination::net::{
    BotKind, CubeInfo, DraftStage, HeldSeat, LobbyBotInfo, LobbyFormat, LobbyInfo, Odds, SeriesInfo, TableSettings,
};
use crabomination::horde::Army;
use crabomination::variant::Variant;

use super::{aside, cup};
use super::own_deck::{OwnDeck, face_of, own_decks};
use super::{Act, Stage, View, Visit};
use crate::cubes::{ChosenCube, CubesButton};
use crate::deck_builder::unbuilt_pool;
use crate::look_back::{LastDraft, LookBackButton};
use crate::menu::{AppState, MatchFormat, MenuFields};
use crate::net_plugin::{Invitation, LobbyState, ResumeInfo, ServerLink};
use crate::systems::hover_tip::HoverTip;
use crate::systems::reactions::{Muted, mute_label};
use crate::systems::scroll::KeepEnd;
use crate::online::{Hosting, Reach};
use crate::players::Players;
use crate::theme::{self, UiFonts};
use crate::ui_kit::{self as ui, Look, TextField, body, button, column, note, panel, row, text, with_node};

/// Can run bots and read files.
pub(super) const NATIVE: bool = cfg!(not(target_arch = "wasm32"));

#[derive(Component)]
pub(super) struct LobbyRoot;
/// Where a lobby code is typed.
#[derive(Component)]
pub(super) struct CodeField;
/// Where a line of chat is typed.
#[derive(Component)]
pub(super) struct ChatField;

/// A piece of the screen that follows what the server says.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Part {
    /// What went wrong last.
    Trouble,
    // The games on the server.
    /// Those someone there invites us to.
    Invited,
    OpenGames,
    Matches,
    NewRules,
    // The table of one.
    Title,
    Seats,
    /// The button for each deck's chance to win.
    Odds,
    Invite,
    /// Who else is on the server, to invite.
    Around,
    Rules,
    Chat,
    Start,
    /// Who goes first in the next game of a match, and its deck.
    NextGame,
    /// The deck you drafted, or opened the cards for.
    Drafted,
    /// A tournament: everyone's place in it, and the duels of the round.
    Standings,
    Round,
    /// How the last one here ended.
    LastEvent,
}

/// The lobby at its widest.
const LOBBY_W: f32 = 1080.0;
const SIDE_W: f32 = 372.0;

pub(super) fn despawn(mut commands: Commands, q: Query<Entity, With<LobbyRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

/// Put up the view the player is at, if it isn't the one that is up.
pub(super) fn show_view(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    lobby: Res<LobbyState>,
    resume: Res<ResumeInfo>,
    hosting: Res<Hosting>,
    link: Res<ServerLink>,
    mut visit: ResMut<Visit>,
    roots: Query<Entity, With<LobbyRoot>>,
    next: Res<NextState<AppState>>,
) {
    // On the way out there is nothing more to show.
    if !matches!(*next, NextState::Unchanged) {
        return;
    }
    let view = visit.wants(&lobby);
    let plays = lobby.joined.as_ref().map(|(info, _)| MatchFormat::from(info));
    let brings = lobby.joined.as_ref().is_some_and(|(info, _)| brings_decks(info, link.has_table_rules()));
    // The host may change what cards they play with.
    if matches!(view, View::Table(_)) && brings && (visit.view.as_ref() != Some(&view) || visit.decks_for != plays)
        && let Some(format) = plays
    {
        visit.decks = own_decks(format);
        visit.decks_for = plays;
    }
    if visit.view.as_ref() == Some(&view) {
        return;
    }
    despawn(commands.reborrow(), roots);
    let f = &*fonts;
    let server = resume.server_addr.as_deref().unwrap_or("the server");
    match &view {
        View::Connecting(addr) => {
            let line = match addr {
                Some(addr) => format!("Connecting to {addr}…"),
                None => "The connection dropped. Getting back to your table…".into(),
            };
            frame(&mut commands, |p| connecting(p, f, line));
        }
        View::Games => {
            visit.seen_games = true;
            visit.talk = Default::default();
            frame(&mut commands, |p| games(p, f, &games_on(server, hosting.summary().is_some())));
        }
        View::Table(stage) => {
            frame(&mut commands, |p| table(p, f, *stage));
        }
    }
    visit.view = Some(view);
}

/// Whether the players of a table can bring their own decks: the other formats
/// deal them or have them drafted, and an older server takes them in Commander only.
fn brings_decks(info: &LobbyInfo, new_server: bool) -> bool {
    match info.format {
        LobbyFormat::Commander => !is_pod_draft(info.format, info.settings),
        LobbyFormat::Constructed => new_server,
        _ => false,
    }
}

/// What the server makes of these rules for a table of `format`: a Commander draft is
/// always drafted, from sets of its own.
pub(super) fn tidy(format: LobbyFormat, rules: TableSettings) -> TableSettings {
    if !is_pod_draft(format, rules) {
        return rules;
    }
    let set = SealedSet::Printed(crabomination::command_draft::set(rules.set.code()));
    TableSettings { draft: true, set, style: DraftStyle::default(), ..rules }
}

/// Whether a table with these rules drafts Commander decks.
fn is_pod_draft(format: LobbyFormat, rules: TableSettings) -> bool {
    format == LobbyFormat::Commander && rules.kind == CommanderKind::Draft
}

fn games_on(server: &str, hosting: bool) -> String {
    match (crate::online::is_here(server), hosting) {
        (true, true) => "Games on your server".into(),
        (true, false) => "Games on this computer's server".into(),
        (false, _) => format!("Games on {server}"),
    }
}

fn frame(commands: &mut Commands, fill: impl FnOnce(&mut ChildSpawnerCommands)) {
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
            BackgroundColor(theme::overlay_bg()),
            LobbyRoot,
        ))
        .with_children(|root| {
            root.spawn(Node {
                width: Val::Percent(100.0),
                max_width: Val::Px(LOBBY_W),
                max_height: Val::Percent(100.0),
                padding: UiRect::axes(Val::Px(24.0), Val::Px(12.0)),
                ..column(12.0)
            })
            .with_children(fill);
        });
}

/// The two columns: `main` takes what the side leaves. In a window too short
/// for one it scrolls, on its own: a host's rules are long, and the chat stays
/// where it is beside them. What is above and below stays put: starting the
/// game is down there.
fn columns(
    p: &mut ChildSpawnerCommands,
    main: impl FnOnce(&mut ChildSpawnerCommands),
    side: impl FnOnce(&mut ChildSpawnerCommands),
) {
    // The padding keeps the panels' lower edge from being clipped when the UI
    // size isn't a whole number.
    let scrolls = || Node {
        padding: UiRect::bottom(Val::Px(2.0)),
        overflow: Overflow::scroll_y(),
        ..column(14.0)
    };
    p.spawn(Node { column_gap: Val::Px(14.0), min_height: Val::Px(0.0), ..default() }).with_children(|p| {
        p.spawn((Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::ZERO, ..scrolls() }, bevy::ui_widgets::ScrollArea))
            .with_children(main);
        p.spawn((Node { width: Val::Px(SIDE_W), flex_shrink: 0.0, ..scrolls() }, bevy::ui_widgets::ScrollArea))
            .with_children(side);
    });
}

fn connecting(p: &mut ChildSpawnerCommands, f: &UiFonts, line: String) {
    let panel = panel(p, f, "", |p| {
        p.spawn(text(f, line, 18.0, theme::TEXT_PRIMARY));
        button(p, f, "Cancel", Look::Plain, Act::ToMenu);
    });
    with_node(panel, |mut n| {
        n.align_self = AlignSelf::Center;
        n.align_items = AlignItems::Center;
        n.min_width = Val::Px(420.0);
        n.padding = UiRect::all(Val::Px(28.0));
        n.row_gap = Val::Px(20.0);
    });
}

fn part(which: Part, node: Node) -> impl Bundle {
    (which, node)
}

// ── The games on a server ────────────────────────────────────────────────────

fn games(p: &mut ChildSpawnerCommands, f: &UiFonts, title: &str) {
    p.spawn(Node { justify_content: JustifyContent::SpaceBetween, flex_shrink: 0.0, ..row(12.0) }).with_children(|h| {
        h.spawn((ui::heading(f, title, 26.0), Node { flex_shrink: 1.0, ..default() }));
        button(h, f, "Back to Menu", Look::Plain, Act::ToMenu);
    });
    p.spawn(part(Part::Invited, Node { flex_shrink: 0.0, ..column(8.0) }));
    columns(
        p,
        |main| {
            let open = panel(main, f, "Waiting for players", |p| {
                p.spawn(part(Part::OpenGames, column(8.0)));
            });
            with_node(open, |mut n| n.flex_grow = 1.0);
            panel(main, f, "Being played", |p| {
                p.spawn(part(Part::Matches, column(8.0)));
            });
        },
        |side| {
            panel(side, f, "Start a game", |p| {
                crate::menu::format_picks(p, f);
                p.spawn(part(Part::NewRules, column(6.0)));
                button(p, f, "Create Game", Look::Main, Act::Create);
            });
            panel(side, f, "Have a code?", |p| {
                p.spawn(row(8.0)).with_children(|r| {
                    let field = TextField {
                        text: String::new(),
                        hint: "Like K7QF2",
                        // An invite does too: its code is what counts here.
                        max: 80,
                        accepts: |ch| ch.is_ascii_graphic() || ch == ' ',
                    };
                    ui::text_field(r, f, field, CodeField);
                    button(r, f, "Join", Look::Primary, Act::JoinCode);
                });
            });
        },
    );
    p.spawn(part(Part::Trouble, Node { min_height: Val::Px(20.0), flex_shrink: 0.0, ..default() }));
}

fn open_games(p: &mut ChildSpawnerCommands, f: &UiFonts, lobbies: &[LobbyInfo]) {
    if lobbies.is_empty() {
        p.spawn(body(f, "Nobody is waiting for players right now. Start a game, and others here can join it."));
    }
    for info in lobbies {
        game_row(
            p,
            f,
            |r| pips(r, info),
            &title(info, false),
            &about(info),
            |r| {
                if open_seats(info) > 0 {
                    button(r, f, "Join", Look::Primary, Act::Join(info.id));
                } else {
                    r.spawn(note(f, "Full"));
                }
            },
        );
    }
}

fn matches(p: &mut ChildSpawnerCommands, f: &UiFonts, matches: &[crabomination::net::SpectatableInfo]) {
    if matches.is_empty() {
        p.spawn(note(f, "No matches right now. You can watch the ones that show up here."));
    }
    for info in matches {
        // A server that is older says no more of it than its format.
        let mut about = match info.settings {
            settings if settings == TableSettings::default() => MatchFormat::at_table(info.format, settings).kind().into(),
            settings => what(info.format, settings),
        };
        if info.turn > 0 {
            about += &format!(" · turn {}", info.turn);
        }
        let act = |seat: &usize| Act::TakeSeat { match_id: info.match_id, seat: *seat };
        game_row(p, f, |_| {}, &versus(&info.seat_labels), &about, |r| {
            if let [seat] = &info.open[..] {
                button(r, f, "Play for the Bot", Look::Primary, act(seat));
            }
            button(r, f, "Watch", Look::Plain, Act::Watch(info.match_id));
        });
        if info.open.len() > 1 {
            p.spawn(Node { flex_wrap: FlexWrap::Wrap, padding: UiRect::left(Val::Px(12.0)), row_gap: Val::Px(6.0), ..row(8.0) })
                .with_children(|r| {
                    r.spawn(note(f, "Play for"));
                    for seat in &info.open {
                        button(r, f, info.seat_labels.get(*seat).map_or("a bot", |label| label), Look::Plain, act(seat));
                    }
                });
        }
    }
}

/// "Ann vs Bob vs 2 bots": a bot's label goes on to name its deck, which is
/// more than a list of matches has room for.
fn versus(labels: &[String]) -> String {
    let is_bot = |l: &&String| {
        crabomination::characters::by_label(l).is_some()
            || l.strip_prefix("Bot").is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', ':']))
    };
    let mut sides: Vec<String> = labels.iter().filter(|l| !is_bot(l)).cloned().collect();
    match labels.iter().filter(is_bot).count() {
        0 => {}
        1 => sides.push("a bot".into()),
        n => sides.push(format!("{n} bots")),
    }
    if sides.is_empty() { "A match".into() } else { sides.join(" vs ") }
}

fn game_row(
    p: &mut ChildSpawnerCommands,
    f: &UiFonts,
    before: impl FnOnce(&mut ChildSpawnerCommands),
    title: &str,
    about: &str,
    after: impl FnOnce(&mut ChildSpawnerCommands),
) {
    p.spawn(raised_row()).with_children(|r| {
        before(r);
        r.spawn(Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::ZERO, ..column(2.0) }).with_children(|c| {
            c.spawn(text(f, title, 15.0, theme::TEXT_PRIMARY));
            c.spawn(note(f, about));
        });
        after(r);
    });
}

fn raised_row() -> impl Bundle {
    (
        Node {
            padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
            min_height: Val::Px(50.0),
            border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
            ..row(12.0)
        },
        BackgroundColor(theme::PANEL_BG_RAISED),
    )
}

/// Seats that anyone can still take.
pub(super) fn open_seats(info: &LobbyInfo) -> usize {
    info.capacity.saturating_sub(info.players + info.bots + info.held_seats.len())
}

/// A dot for each seat: gold for a player, blue for a bot, grey for someone who
/// may come back, hollow while open.
fn pips(p: &mut ChildSpawnerCommands, info: &LobbyInfo) {
    p.spawn(Node { width: Val::Px(28.0), flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(4.0), ..row(4.0) })
        .with_children(|r| {
            for seat in 0..info.capacity {
                let (fill, edge) = match seat {
                    n if n < info.players => (theme::ACCENT_GOLD, theme::ACCENT_GOLD),
                    n if n < info.players + info.bots => (theme::ACCENT_BLUE, theme::ACCENT_BLUE),
                    n if n < info.capacity - open_seats(info) => (theme::text_muted(), theme::text_muted()),
                    _ => (Color::NONE, theme::text_muted()),
                };
                r.spawn((
                    Node {
                        width: Val::Px(12.0),
                        height: Val::Px(12.0),
                        border: UiRect::all(Val::Px(1.5)),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(fill),
                    BorderColor::all(edge),
                ));
            }
        });
}

/// "Ann's game", or for its own table "Ann's Commander game".
fn title(info: &LobbyInfo, in_full: bool) -> String {
    match (info.host_name.as_str(), in_full) {
        ("", _) => info.name.clone(),
        (host, false) => format!("{host}'s game"),
        (host, true) => format!("{host}'s {}", kind(info)),
    }
}

/// "Commander game", "Cube draft".
fn kind(info: &LobbyInfo) -> String {
    game_of(info.format, info.settings)
}

fn game_of(format: LobbyFormat, settings: TableSettings) -> String {
    if is_pod_draft(format, settings) {
        return "Commander draft".into();
    }
    let what = match settings {
        TableSettings { tournament: true, .. } => "tournament",
        TableSettings { draft: true, .. } => "draft",
        _ => "game",
    };
    format!("{} {what}", MatchFormat::at_table(format, settings).title())
}

/// "Brawl, Kingdoms", "Foundations draft · best of three".
fn what(format: LobbyFormat, settings: TableSettings) -> String {
    let title = MatchFormat::at_table(format, settings).title();
    let TableSettings { set, style, draft, .. } = settings;
    let game = match format {
        LobbyFormat::Commander if is_pod_draft(format, settings) => {
            format!("Commander draft, {}", crate::sets::short(set.code()))
        }
        LobbyFormat::Sealed if draft => {
            let style = if style.takes_turns() { format!("{} ", style.label()) } else { String::new() };
            format!("{} {style}draft", set.title())
        }
        _ if draft && style.takes_turns() => format!("{title} {} draft", style.label()),
        _ if settings.tournament || draft => game_of(format, settings),
        LobbyFormat::Sealed => format!("Sealed, {}", set.title()),
        _ => title.into(),
    };
    let variant = match settings.variant {
        Variant::None => String::new(),
        variant => format!(", {}", variant.label()),
    };
    let best = if settings.best_of_three { " · best of three" } else { "" };
    format!("{game}{variant}{best}")
}

/// "Commander · 2 of 4 seats taken, 1 by a bot · cheats on".
fn about(info: &LobbyInfo) -> String {
    let bots = match info.bots {
        0 => String::new(),
        1 => ", 1 by a bot".into(),
        n => format!(", {n} by bots"),
    };
    let cheats = if info.settings.allow_cheats { " · cheats on" } else { "" };
    let beyond = if info.settings.no_universes_beyond { " · no Universes Beyond" } else { "" };
    let bracket = match info.settings.max_bracket {
        0 => String::new(),
        n => format!(" · up to bracket {n}"),
    };
    let timer = match info.settings.move_seconds {
        0 => String::new(),
        secs => format!(" · {} a move", timer_label(secs)),
    };
    let house = match crate::house::in_short(info.settings.house, "") {
        rules if rules.is_empty() => rules,
        rules => format!(" · {rules}"),
    };
    let what = what(info.format, info.settings);
    format!("{what} · {} of {} seats taken{bots}{timer}{house}{bracket}{beyond}{cheats}", info.players + info.bots, info.capacity)
}

/// What the host may set the timer to, in seconds.
const TIMERS: [u16; 5] = [0, 30, 60, 120, 300];

fn timer_label(secs: u16) -> String {
    match secs {
        0 => "Off".into(),
        secs if secs % 60 == 0 => format!("{} min", secs / 60),
        secs => format!("{secs} s"),
    }
}

/// What the host may limit the building of the decks to, in minutes.
const BUILD_TIMES: [u8; 5] = [0, 5, 10, 15, 30];

/// What a deck in bracket `n` may have, as a rule for those at the table.
fn bracket_rule(n: u8) -> String {
    use crabomination::bracket;
    format!("{}: {}.", bracket::name(n), bracket::allows(n))
}

/// The rules there are to set, besides those of every table.
#[derive(Debug)]
struct ToSet {
    /// Which Commander it is.
    kinds: bool,
    /// What cards the decks may have.
    cards: bool,
    /// The host's own cube.
    cube: bool,
    /// How many seats the table has, and what else it could have, where there
    /// is a choice.
    seats: Option<(u8, Vec<u8>)>,
    /// Whether to play a tournament.
    tournament: bool,
    /// The ways to play that there are, besides the usual one.
    variants: Vec<Variant>,
    /// Whose packs to open, and whether that can be any set.
    packs: bool,
    any_set: bool,
    /// Or which of the sets that a Commander draft is made of.
    pod_sets: bool,
    /// Whether to draft the decks, and how.
    draft: bool,
    styles: bool,
    house: bool,
    /// How long there is to build the decks.
    build: bool,
    timer: bool,
    /// Best of three.
    matches: bool,
    /// Whether to ban Universes Beyond.
    beyond: bool,
    /// Whether someone can take a bot's seat later on.
    late: bool,
    /// The highest bracket for a deck.
    brackets: bool,
    /// Someone could still join.
    open: bool,
}

/// The cards of a Constructed game, as a rule for those at the table.
fn cards_rule(pool: CardPool) -> String {
    format!("{}: {}.", pool.label(), pool.about().to_lowercase())
}

/// Who may lead at a table of `seats`, or be the first seat's partner: the seat
/// to set ([`TableSettings::lead`]), and what to call it. `name`: of who is in a seat.
fn leads(variant: Variant, seats: u8, name: impl Fn(usize) -> Option<String>) -> Vec<(u8, String)> {
    match variant {
        Variant::None | Variant::Planechase | Variant::Kingdoms => vec![],
        Variant::Horde => {
            let armies = Army::ALL.iter().zip(1..).map(|(army, n)| (n, army.label().to_string()));
            std::iter::once((0, "Any".to_string())).chain(armies).collect()
        }
        Variant::Archenemy => {
            let seat = |n: u8| (n, name(usize::from(n) - 1).unwrap_or_else(|| format!("Seat {n}")));
            std::iter::once((0, "Anyone".to_string())).chain((1..=seats).map(seat)).collect()
        }
        // Of the first seat.
        Variant::TwoHeadedGiant => {
            (2..=seats).map(|n| (n, name(usize::from(n) - 1).unwrap_or_else(|| format!("Seat {n}")))).collect()
        }
        // The other one sits across from them.
        Variant::Emperor => (1..=seats / 2).map(|n| (n, format!("{n} and {}", n + seats / 2))).collect(),
    }
}

/// What the player in seat `slot` is, where not everyone is for themselves.
fn role(settings: TableSettings, slot: usize) -> Option<(String, bool)> {
    // Nobody knows yet who it will be.
    let lead = usize::from(settings.lead).checked_sub(1)?;
    let (side, leads) = settings.variant.side(slot, lead)?;
    // As in the game (`team_label`).
    let team = (b'A' + side as u8) as char;
    match settings.variant {
        Variant::Archenemy => leads.then(|| ("Archenemy".into(), true)),
        _ if leads => Some((format!("Emperor {team}"), true)),
        _ => Some((format!("Team {team}"), false)),
    }
}

/// The rules the host sets. `table`: the one they are for, once there is one.
fn rule_switches(
    p: &mut ChildSpawnerCommands,
    f: &UiFonts,
    rules: TableSettings,
    to_set: &ToSet,
    table: Option<(&LobbyInfo, usize)>,
) {
    if to_set.kinds {
        let kinds = CommanderKind::ALL.map(|kind| (kind.label().to_string(), kind == rules.kind, Act::SetKind(kind)));
        ui::choice(p, f, "Kind", kinds);
        p.spawn(note(f, rules.kind.about()));
    }
    if to_set.cards {
        let pools = CardPool::ALL.map(|pool| (pool.label().to_string(), pool == rules.cards, Act::SetCards(pool)));
        ui::choice(p, f, "Cards", pools);
        p.spawn(note(f, cards_rule(rules.cards)));
    }
    if to_set.cube {
        p.spawn(Node { padding: UiRect::left(Val::Px(12.0)), justify_content: JustifyContent::SpaceBetween, ..row(8.0) })
            .with_children(|r| {
                r.spawn(text(f, "Cube", 14.0, theme::TEXT_PRIMARY));
                ui::button_with(r, f, "", Look::Plain, CubesButton, ChosenCube);
            });
    }
    if !to_set.variants.is_empty() {
        let variants = to_set.variants.iter().map(|v| (v.label().to_string(), *v == rules.variant, Act::SetVariant(*v)));
        ui::choice(p, f, "Variant", variants);
        if rules.variant != Variant::None {
            p.spawn(note(f, rules.variant.about()));
        }
        if let Some((info, me)) = table {
            let seats = seats(info, me);
            let name = |slot: usize| match seats.get(slot)? {
                Seat::Player { you: true, .. } => Some("You".to_string()),
                Seat::Player { name, .. } => Some(name.to_string()),
                Seat::Held(held) => Some(held.name.clone()),
                Seat::Bot(_) => Some(format!("Bot in seat {}", slot + 1)),
                Seat::Open => None,
            };
            let options = leads(rules.variant, info.capacity as u8, name);
            if !options.is_empty() {
                let label = match rules.variant {
                    Variant::Emperor => "Emperors in seats",
                    Variant::TwoHeadedGiant if me == 0 => "Your partner",
                    Variant::TwoHeadedGiant => "Partner of seat 1",
                    Variant::Horde => "Who comes",
                    _ => "Archenemy",
                };
                ui::choice(p, f, label, options.into_iter().map(|(n, label)| (label, n == rules.lead, Act::SetLead(n))));
            }
        }
    }
    if to_set.tournament {
        ui::switch(p, f, "Tournament", cup::ABOUT, rules.tournament, Act::ToggleTournament);
    }
    if to_set.draft {
        let about = "Everyone picks cards from the same packs, then builds a deck of them.";
        ui::switch(p, f, "Draft", about, rules.draft, Act::ToggleDraft);
    }
    if to_set.styles {
        let styles = DraftStyle::ALL.map(|style| (style.label().to_string(), style == rules.style, Act::SetStyle(style)));
        ui::choice(p, f, "How", styles);
        if rules.style.takes_turns() {
            p.spawn(note(f, rules.style.about()));
        }
    }
    if let Some((seats, all)) = &to_set.seats {
        ui::choice(p, f, "Seats", all.iter().map(|n| (n.to_string(), n == seats, Act::SetSeats(*n))));
    }
    let opens = |p: &mut ChildSpawnerCommands, what: &str, now: &str, act: Act| {
        p.spawn(Node { padding: UiRect::left(Val::Px(12.0)), justify_content: JustifyContent::SpaceBetween, ..row(8.0) })
            .with_children(|r| {
                r.spawn(text(f, what, 14.0, theme::TEXT_PRIMARY));
                button(r, f, now, Look::Plain, act);
            });
    };
    if to_set.packs && to_set.any_set {
        opens(p, "Packs", &rules.set.title(), Act::ChooseSet);
    } else if to_set.packs {
        let sets = [SealedSet::Sos, SealedSet::Fra];
        ui::choice(p, f, "Packs", sets.map(|set| (set.title().to_string(), set == rules.set, Act::SetPacks(set))));
    }
    if to_set.pod_sets {
        let sets = crabomination::command_draft::sets().map(|set| {
            (crate::sets::short(set), set == rules.set.code(), Act::SetPacks(SealedSet::Printed(set)))
        });
        ui::choice(p, f, "Packs", sets);
    }
    if to_set.matches {
        ui::switch(p, f, "Best of three", "A match: the first to win two games.", rules.best_of_three, Act::ToggleMatch);
    }
    if to_set.build {
        let own = Some(rules.build_minutes).filter(|m| !BUILD_TIMES.contains(m));
        let label = |minutes: u8| if minutes == 0 { "Off".into() } else { minutes.to_string() };
        let options = BUILD_TIMES.into_iter().chain(own);
        ui::choice(p, f, "Minutes to build", options.map(|m| (label(m), m == rules.build_minutes, Act::SetBuildTime(m))));
        if rules.build_minutes > 0 {
            p.spawn(note(f, "For the decks. When it runs out, the server finishes those that aren't done, and the game starts."));
        }
    }
    if to_set.timer {
        // One the server set for all its tables may be none of these.
        let own = Some(rules.move_seconds).filter(|s| !TIMERS.contains(s));
        let options = TIMERS.into_iter().chain(own);
        ui::choice(p, f, "Timer", options.map(|s| (timer_label(s).replace(" min", " m"), s == rules.move_seconds, Act::SetTimer(s))));
        if rules.move_seconds > 0 {
            p.spawn(note(f, if rules.draft {
                "For each pick and each move. When it runs out, the server picks or passes for that player."
            } else {
                "For each move. When it runs out, the server passes for that player."
            }));
        }
    }
    if to_set.house {
        opens(p, "House rules", &crate::house::in_short(rules.house, "As usual"), Act::House);
    }
    if to_set.brackets {
        let label = |n: u8| if n == 0 { "Any".into() } else { n.to_string() };
        ui::choice(p, f, "Highest bracket", [0, 2, 3, 4].map(|n| (label(n), n == rules.max_bracket, Act::SetBracket(n))));
        if rules.max_bracket > 0 {
            p.spawn(note(f, bracket_rule(rules.max_bracket)));
        }
    }
    if to_set.beyond {
        let about = "No cards from other worlds, such as Marvel or Final Fantasy.";
        ui::switch(p, f, "Ban Universes Beyond", about, rules.no_universes_beyond, Act::ToggleBeyond);
    }
    if to_set.open {
        ui::switch(p, f, "Invite only", "Not listed: others need the invite.", rules.private, Act::TogglePrivate);
    }
    if to_set.late {
        let about = "Someone can take a bot's seat while the game is on.";
        ui::switch(p, f, "Latecomers", about, !rules.no_latecomers, Act::ToggleLatecomers);
    }
    ui::switch(p, f, "Cheats", "The debug console, for everyone.", rules.allow_cheats, Act::ToggleCheats);
}

// ── A table ──────────────────────────────────────────────────────────────────

fn table(p: &mut ChildSpawnerCommands, f: &UiFonts, stage: Stage) {
    let event = stage == Stage::Event;
    p.spawn(Node { justify_content: JustifyContent::SpaceBetween, flex_shrink: 0.0, ..row(12.0) }).with_children(|h| {
        h.spawn(part(Part::Title, Node { flex_shrink: 1.0, ..row(10.0) }));
        h.spawn(Node { flex_shrink: 0.0, align_items: AlignItems::Stretch, ..row(8.0) }).with_children(|h| {
            aside::put_aside_button(h, f);
            button(h, f, match stage {
                Stage::Between => "Leave Match",
                Stage::Event => "Leave Tournament",
                Stage::Open | Stage::Drafted => "Leave",
            }, Look::Plain, Act::Leave);
        });
    });
    columns(
        p,
        |main| {
            // Where both don't fit, the players scroll: the field to write in
            // is at the bottom of the chat.
            let scrolls = Node { min_height: Val::Px(150.0), overflow: Overflow::scroll_y(), ..column(0.0) };
            main.spawn((scrolls, bevy::ui_widgets::ScrollArea)).with_children(|main| {
                if event {
                    panel(main, f, "Standings", |p| {
                        p.spawn(part(Part::Standings, column(6.0)));
                    });
                    return;
                }
                main.spawn(part(Part::LastEvent, column(0.0)));
                panel(main, f, "Players", |p| {
                    p.spawn(part(Part::Seats, column(6.0)));
                    p.spawn(part(Part::Odds, row(12.0)));
                });
            });
            let chat = panel(main, f, "Chat", |p| {
                // The latest at the bottom, and what doesn't fit scrolled
                // out of sight above it.
                let lines = Node {
                    flex_grow: 1.0,
                    // Not less than the panel is given: it counts this one.
                    flex_basis: Val::Px(54.0),
                    min_height: Val::Px(54.0),
                    overflow: Overflow::scroll_y(),
                    ..column(4.0)
                };
                p.spawn((part(Part::Chat, lines), KeepEnd::default()));
                p.spawn(row(0.0)).with_children(|r| chat_field(r, f));
            });
            with_node(chat, |mut n| (n.flex_grow, n.flex_shrink) = (1.0, 0.0));
        },
        |side| {
            // Nobody else can come into a match, or play without a deck.
            match stage {
                Stage::Between => panel(side, f, "Next game", |p| {
                    p.spawn(part(Part::NextGame, column(10.0)));
                }),
                Stage::Drafted => panel(side, f, "Your deck", |p| {
                    p.spawn(deck_clock(f, true));
                    p.spawn(part(Part::Drafted, column(10.0)));
                }),
                Stage::Event => panel(side, f, "This round", |p| {
                    p.spawn(part(Part::Round, column(6.0)));
                }),
                Stage::Open => panel(side, f, "Invite others", |p| {
                    p.spawn(part(Part::Invite, column(8.0)));
                    p.spawn(part(Part::Around, column(6.0)));
                }),
            };
            panel(side, f, "Rules", |p| {
                p.spawn(part(Part::Rules, column(6.0)));
            });
        },
    );
    p.spawn(Node { min_height: Val::Px(48.0), flex_shrink: 0.0, ..row(16.0) }).with_children(|bar| {
        bar.spawn(part(Part::Trouble, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }));
        bar.spawn(part(Part::Start, Node { flex_shrink: 1.0, ..row(16.0) }));
    });
}

/// Who is in a seat.
#[derive(Debug, PartialEq)]
pub(super) enum Seat<'a> {
    Player {
        name: &'a str,
        /// Which of the players it is, the host first ([`LobbyInfo::member_names`]).
        member: usize,
        /// The deck they brought, by its commanders in Commander.
        deck: Option<&'a str>,
        you: bool,
    },
    Bot(&'a LobbyBotInfo),
    /// Kept for a player of the last game here.
    Held(&'a HeldSeat),
    Open,
}

/// Every seat of the table, in order, for the player in seat `me`. The server
/// lists its bots by seat, and the players in the order they sit.
pub(super) fn seats(info: &LobbyInfo, me: usize) -> Vec<Seat<'_>> {
    let mut players = info.member_names.iter().enumerate();
    (0..info.capacity)
        .map(|slot| match (info.bot_seats.iter().find(|b| b.slot == slot), info.held_seats.iter().find(|h| h.slot == slot)) {
            (Some(bot), _) => Seat::Bot(bot),
            (_, Some(held)) => Seat::Held(held),
            _ => players.next().map_or(Seat::Open, |(i, name)| Seat::Player {
                name,
                member: i,
                deck: info.member_decks.get(i).and_then(Option::as_deref),
                you: slot == me,
            }),
        })
        .collect()
}

/// The deck that the player in seat `me` brought, as the table calls it.
pub(super) fn own_label(info: &LobbyInfo, me: usize) -> Option<&str> {
    seats(info, me).into_iter().find_map(|seat| match seat {
        Seat::Player { you: true, deck, .. } => deck,
        _ => None,
    })
}

/// Whether the player in seat `me` is the host: the first player there.
pub(super) fn hosts(info: &LobbyInfo, me: usize) -> bool {
    seats(info, me).iter().any(|s| matches!(s, Seat::Player { member: 0, you: true, .. }))
}

/// Who is ready for the next game, by seat, at a table where that is what
/// starts it.
pub(super) fn ready(info: &LobbyInfo) -> &[bool] {
    match (&info.series, cup::on(info), &info.draft) {
        (Some(series), ..) => &series.ready,
        (_, Some(event), _) if cup::between(event) => &event.ready,
        (_, Some(_), _) => &[],
        (.., Some(DraftStage::Built { ready, .. })) => ready,
        _ => &[],
    }
}

/// The bracket of the deck in seat `slot`, and why it isn't a lower one.
fn bracket_line(info: &LobbyInfo, slot: usize) -> Option<String> {
    let deck = info.brackets.get(slot)?.as_ref()?;
    let name = crabomination::bracket::name(deck.bracket);
    let why = if deck.why.is_empty() { String::new() } else { format!(": {}", deck.why.join("; ")) };
    Some(format!("Bracket {}, {name}{why}", deck.bracket))
}

/// [`bracket_line`] on one line, and in full under the pointer: why a deck is
/// in its bracket can take six.
fn bracket_note(c: &mut ChildSpawnerCommands, f: &UiFonts, info: &LobbyInfo, slot: usize) {
    let Some(line) = bracket_line(info, slot) else { return };
    let clipped = Node { width: Val::Percent(100.0), overflow: Overflow::clip(), ..default() };
    c.spawn((clipped, HoverTip::new(line.clone()))).with_child((note(f, line), TextLayout::no_wrap()));
}

/// How likely the deck in seat `slot` is to win, if we asked.
fn odds_of(r: &mut ChildSpawnerCommands, f: &UiFonts, info: &LobbyInfo, slot: usize) {
    if let Odds::Shown(odds) = &info.odds
        && let Some(odds) = odds.get(slot)
    {
        r.spawn((
            text(f, format!("{}%", (odds + 5) / 10), 18.0, theme::ACCENT_GOLD),
            // All of them in one column.
            Node { flex_shrink: 0.0, width: Val::Px(44.0), ..default() },
        ));
    }
}

/// The button that shows each deck's chance to win. `open`: a seat has nobody
/// in it, and still a chance.
fn odds_box(p: &mut ChildSpawnerCommands, f: &UiFonts, shown: bool, open: bool) {
    button(p, f, if shown { "Hide Win Odds" } else { "Show Win Odds" }, Look::Plain, Act::WinOdds(!shown));
    p.spawn((
        note(f, match (shown, open) {
            (false, _) => "How likely each deck is to win, by a model that learned from the bots' games.",
            (true, false) => "An estimate for the decks alone, as if the same bot played each of them.",
            (true, true) => {
                "An estimate for the decks alone, as if the same bot played each of them. An open seat has the \
                 deck that a bot would play there."
            }
        }),
        Node { flex_shrink: 1.0, ..default() },
    ));
}

/// `new_server`: it lets the host free any seat, not just the last bot's.
fn seat_rows(
    p: &mut ChildSpawnerCommands,
    f: &UiFonts,
    info: &LobbyInfo,
    me: usize,
    new_server: bool,
    muted: &Muted,
    decks: &[OwnDeck],
    copied: Option<&str>,
) {
    // Whoever leaves a match of a tournament has lost it: the server sees to that.
    let hosting = hosts(info, me) && !cup::duel(info);
    let packs = info.format == LobbyFormat::Jumpstart;
    let own_decks = brings_decks(info, new_server) || packs;
    let mut offered = false;
    for (slot, seat) in seats(info, me).into_iter().enumerate() {
        let ready = ready(info).get(slot).copied();
        p.spawn(raised_row()).with_children(|r| match seat {
            Seat::Player { name, member, deck, you } => {
                let initial = name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
                match info.member_looks.get(member).filter(|look| !look.portrait.is_empty()) {
                    Some(look) => {
                        let art = crate::deck_tile::CardArt::of(&look.portrait);
                        badge(r, f, "", theme::PANEL_BG_SUNKEN, theme::ACCENT_GOLD).insert(art);
                    }
                    None => _ = badge(r, f, &initial, theme::ACCENT_GOLD, theme::panel_bg()),
                }
                odds_of(r, f, info, slot);
                r.spawn(Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::ZERO, ..column(2.0) }).with_children(|c| {
                    c.spawn(text(f, name, 15.0, theme::TEXT_PRIMARY));
                    if packs && deck.is_none() {
                        c.spawn(note(f, "Will be given two packs"));
                    } else if own_decks {
                        deck_line(c, f, deck, decks);
                    } else if ready == Some(false) && info.series.is_none() {
                        c.spawn(note(f, "Building a deck"));
                    } else if info.draft == Some(DraftStage::Opening) {
                        c.spawn(note(f, "Opening packs"));
                    }
                    bracket_note(c, f, info, slot);
                });
                if own_decks {
                    deck_art(r, deck, decks);
                }
                if you && own_decks && Stage::of(info) == Stage::Open {
                    let (label, act) = if packs { ("Pick Packs", Act::ChoosePacks) } else { ("Choose Deck", Act::ChooseDeck(true)) };
                    button(r, f, label, Look::Plain, act);
                }
                if !you {
                    button(r, f, mute_label(muted.is(slot, name)), Look::Quiet, Act::Mute(slot));
                }
                if hosting && !you && new_server {
                    button(r, f, "Remove", Look::Quiet, Act::Remove(slot));
                }
                role_tag(r, f, info, slot);
                if ready == Some(true) {
                    ui::tag(r, f, "Ready", theme::chip_resource());
                }
                if member == 0 {
                    ui::tag(r, f, "Host", theme::chip_status());
                }
                if you {
                    ui::tag(r, f, "You", theme::chip_lock());
                }
            }
            Seat::Bot(bot) => {
                let initial = bot.name.chars().next().map_or("Bot".into(), String::from);
                badge(r, f, &initial, theme::chip_ward(), theme::TEXT_PRIMARY);
                odds_of(r, f, info, slot);
                bot_seat(r, f, info, bot, me, hosting);
                role_tag(r, f, info, slot);
                // One that drafted a deck stays to play it.
                if hosting && info.draft.is_none() && (new_server || info.bot_seats.iter().all(|b| b.slot <= slot)) {
                    button(r, f, "Remove", Look::Quiet, Act::Remove(slot));
                }
            }
            Seat::Held(held) => {
                badge(r, f, "", Color::NONE, theme::text_muted());
                odds_of(r, f, info, slot);
                r.spawn(Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::ZERO, ..column(2.0) }).with_children(|c| {
                    c.spawn(text(f, format!("{} isn't back yet", held.name), 15.0, theme::text_muted()));
                    c.spawn(note(f, if info.waits {
                        "The table waits for them."
                    } else {
                        "Their seat is kept for a few minutes."
                    }));
                });
                if info.waits {
                    button(r, f, aside::invite_label(info, copied), Look::Plain, aside::Press::Invite);
                }
                if hosting {
                    let label = match Stage::of(info) {
                        Stage::Between => "End Match",
                        Stage::Drafted | Stage::Event => "Seat a Bot",
                        Stage::Open => "Open Seat",
                    };
                    button(r, f, label, Look::Plain, Act::Remove(slot));
                }
            }
            Seat::Open => {
                badge(r, f, "", Color::NONE, theme::text_muted());
                odds_of(r, f, info, slot);
                r.spawn((
                    text(f, "Open seat", 15.0, theme::text_muted()),
                    Node { flex_grow: 1.0, ..default() },
                ));
                role_tag(r, f, info, slot);
                if hosting && !offered && (info.server_bots || info.volunteer_bots) {
                    button(r, f, "Add Bot", Look::Plain, Act::AddBot);
                    offered = true;
                }
            }
        });
    }
}

/// What the player in a seat plays, with its colors where they are known.
fn deck_line(c: &mut ChildSpawnerCommands, f: &UiFonts, deck: Option<&str>, decks: &[OwnDeck]) {
    let Some(deck) = deck else {
        c.spawn(note(f, "Will be dealt a deck"));
        return;
    };
    let colors = face_of(deck, decks).symbols();
    c.spawn(row(6.0)).with_children(|r| {
        r.spawn(note(f, crate::deck_tile::without_colors(deck)));
        if !colors.is_empty() {
            let symbols = crate::mana_text::ManaText::new(colors, 12.0, theme::text_body());
            r.spawn((Node { flex_shrink: 0.0, ..default() }, symbols));
        }
    });
}

/// The art of the card that the deck is about.
fn deck_art(r: &mut ChildSpawnerCommands, deck: Option<&str>, decks: &[OwnDeck]) {
    let Some(card) = deck.and_then(|deck| face_of(deck, decks).card) else { return };
    let node = Node {
        width: Val::Px(66.0),
        height: Val::Px(38.0),
        flex_shrink: 0.0,
        border_radius: BorderRadius::all(Val::Px(3.0)),
        ..default()
    };
    r.spawn((node, BackgroundColor(theme::PANEL_BG_SUNKEN), crate::deck_tile::CardArt::of(card)));
}

fn role_tag(r: &mut ChildSpawnerCommands, f: &UiFonts, info: &LobbyInfo, slot: usize) {
    if let Some((role, leads)) = role(info.settings, slot) {
        ui::tag(r, f, &role, if leads { theme::chip_status() } else { theme::chip_ward() });
    }
}

/// A round mark at the start of a seat's row: an initial, "Bot", or an empty ring.
fn badge<'a>(
    r: &'a mut ChildSpawnerCommands,
    f: &UiFonts,
    label: &str,
    bg: Color,
    fg: Color,
) -> EntityCommands<'a> {
    r.spawn((
        Node {
            width: Val::Px(32.0),
            height: Val::Px(32.0),
            flex_shrink: 0.0,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(1.5)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(bg),
        BorderColor::all(if label.is_empty() { fg } else { bg }),
        children![text(f, label, if label.chars().count() > 1 { 12.0 } else { 16.0 }, fg)],
    ))
}

/// A bot, and what this player may do with it: the host with any, anyone else
/// with one the server runs or they do (the server's rule,
/// `LobbyManager::configure_bot`).
fn bot_seat(
    r: &mut ChildSpawnerCommands,
    f: &UiFonts,
    info: &LobbyInfo,
    bot: &LobbyBotInfo,
    me: usize,
    host: bool,
) {
    let mine = bot.runner == Some(me);
    let runs = match (&bot.runner, &bot.runner_name) {
        (None, _) => "on the server".to_string(),
        (Some(_), _) if mine => "runs here".to_string(),
        (Some(_), Some(name)) => format!("on {name}'s computer"),
        (Some(_), None) => "on a player's computer".to_string(),
    };
    let (kind, skill) = match bot.kind {
        BotKind::Standard => ("Standard bot", "Strongest"),
        BotKind::Search => ("Search bot", "Quicker"),
        BotKind::Heuristic => ("Simple bot", "Easiest to beat"),
    };
    let who = crabomination::characters::by_label(&bot.name);
    r.spawn(Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::ZERO, ..column(2.0) }).with_children(|c| {
        match who {
            Some(who) => {
                let name = format!("{}, {}", who.name, who.style.label().to_lowercase());
                c.spawn((crate::ui_button::Button, HoverTip::new(format!("{} {}", who.about, who.style.about()))))
                    .with_child(text(f, name, 15.0, theme::TEXT_PRIMARY));
                c.spawn(note(f, format!("{kind} · {skill} · {runs}")));
            }
            None => {
                c.spawn(text(f, kind, 15.0, theme::TEXT_PRIMARY));
                c.spawn(note(f, format!("{skill} · {runs}")));
            }
        }
        bracket_note(c, f, info, bot.slot);
    });
    let may = host || bot.runner.is_none() || mine;
    // Only a bot the server or this player runs, so that a change never takes
    // one off someone else's computer.
    if may && (bot.runner.is_none() || mine) {
        button(r, f, "Change", Look::Plain, Act::NextBot(bot.slot));
    }
    if may && !mine && info.volunteer_bots && NATIVE {
        button(r, f, "Run It Here", Look::Plain, Act::RunBot { slot: bot.slot, here: true });
    }
    if may && bot.runner.is_some() && info.server_bots {
        button(r, f, "Run on Server", Look::Plain, Act::RunBot { slot: bot.slot, here: false });
    }
}

/// The games that someone on the server invites us to.
fn invitations(p: &mut ChildSpawnerCommands, f: &UiFonts, invited: &[Invitation]) {
    for (nth, Invitation { by, lobby, .. }) in invited.iter().enumerate() {
        let title = format!("{by} invites you to {}", if by == &lobby.host_name { "their game" } else { "a game" });
        game_row(p, f, |r| pips(r, lobby), &title, &about(lobby), |r| {
            button(r, f, "Join", Look::Primary, Act::Answer { nth, join: true });
            button(r, f, "Not Now", Look::Quiet, Act::Answer { nth, join: false });
        });
    }
}

/// As many of those on the server as the table lists.
const AROUND: usize = 5;

/// Who else is on the server and at no table, those we know first.
fn around(p: &mut ChildSpawnerCommands, f: &UiFonts, names: &[String], asked: &[String], players: &Players) {
    if names.is_empty() {
        return;
    }
    p.spawn(note(f, "Looking for a game on this server:"));
    let now = crate::systems::match_history::now_secs();
    for (name, known) in players.known_first(names).into_iter().take(AROUND) {
        p.spawn(row(8.0)).with_children(|r| {
            r.spawn(Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::ZERO, ..column(0.0) }).with_children(|c| {
                c.spawn(text(f, name, 15.0, theme::TEXT_PRIMARY));
                if let Some(known) = known {
                    c.spawn(note(f, format!("You played {}", known.about(now))));
                }
            });
            if asked.iter().any(|a| a == name) {
                r.spawn(note(f, "Invited"));
            } else if let Some(nth) = names.iter().position(|n| n == name) {
                button(r, f, "Invite", Look::Plain, Act::Invite(nth));
            }
        });
    }
    if names.len() > AROUND {
        p.spawn(note(f, format!("And {} more.", names.len() - AROUND)));
    }
}

/// `whom`: the one it is to go to.
fn invite_box(
    p: &mut ChildSpawnerCommands,
    f: &UiFonts,
    code: &str,
    invite: &super::Invite,
    copied: Option<&str>,
    whom: Option<&str>,
) {
    let has = |text: &str| copied == Some(text);
    let copied = has(&invite.text);
    if let Some(whom) = whom {
        p.spawn(body(f, match copied {
            true => format!("The invite is copied. Send it to {whom}:"),
            false => format!("Send this invite to {whom}:"),
        }));
    }
    // Big enough to read out.
    p.spawn(text(f, invite.text.clone(), 21.0, theme::TEXT_PRIMARY));
    let reach = match &invite.reach {
        // The menus of those on the network list it.
        Reach::Internet { ipv6: false } => "It works over the internet.".to_string(),
        Reach::Internet { ipv6: true } => {
            "It works over the internet for friends whose connection has IPv6. Most have, and yours lets others in no other way.".to_string()
        }
        Reach::Anyone => "It works for anyone who can reach this server.".to_string(),
        Reach::Network => "It works on your network.".to_string(),
        Reach::Asking => "It works on your network. Asking your router to let others in…".to_string(),
        Reach::Refused(why, _) => format!("It works on your network only. {why}."),
    };
    p.spawn(note(f, format!("{reach} Players already on this server only need the code {code}.")));
    button(p, f, if copied { "Copied" } else { "Copy Invite" }, Look::Primary, Act::CopyInvite);
    if let Reach::Refused(_, Some(other)) = &invite.reach {
        p.spawn(note(f, "There is another for a friend elsewhere whose connection has IPv6, as yours does. It works if your router lets them in."));
        button(p, f, if has(other) { "Copied" } else { "Copy IPv6 Invite" }, Look::Plain, Act::CopyOther);
    }
}

fn rules(p: &mut ChildSpawnerCommands, f: &UiFonts, info: &LobbyInfo, me: usize, link: &ServerLink) {
    let rules = info.settings;
    if hosts(info, me) {
        return rule_switches(p, f, rules, &to_set(info.format, rules, link, Stage::of(info)), Some((info, me)));
    }
    if info.format == LobbyFormat::Constructed {
        p.spawn(body(f, cards_rule(rules.cards)));
    }
    if rules.kind != CommanderKind::Commander {
        p.spawn(body(f, format!("{}: {}", rules.kind.label(), rules.kind.about())));
    }
    for rule in rules.house.lines() {
        p.spawn(body(f, format!("{rule}.")));
    }
    if let Some(CubeInfo { name, cards }) = &info.cube {
        p.spawn(body(f, format!("The cube is {name}, with {}.", ui::count(*cards, "card"))));
    }
    if rules.variant != Variant::None {
        p.spawn(body(f, format!("{}. {}", rules.variant.label(), rules.variant.about())));
        if rules.variant == Variant::Horde && let Some(army) = usize::from(rules.lead).checked_sub(1).and_then(|n| Army::ALL.get(n)) {
            p.spawn(body(f, format!("{}. {}", army.label(), army.about())));
        }
    }
    if rules.tournament {
        p.spawn(body(f, cup::rule(info.format, rules.draft)));
    }
    if is_pod_draft(info.format, rules) {
        p.spawn(body(f, format!("The packs are from {}.", rules.set.title())));
    } else if rules.draft && info.draft.is_none() {
        let of = if info.format == LobbyFormat::Sealed { format!(" of {}", rules.set.title()) } else { String::new() };
        p.spawn(body(f, match rules.style {
            DraftStyle::Booster => format!("You draft your decks first: everyone picks cards from the same packs{of}."),
            style => format!("You draft your decks{of} first, {} style. {}", style.label(), style.about()),
        }));
    } else if info.format == LobbyFormat::Sealed && info.draft.is_none() {
        p.spawn(body(f, format!("Everyone opens six packs of {} and builds a deck from them.", rules.set.title())));
    }
    if rules.best_of_three {
        p.spawn(body(f, "Best of three: the first to win two games wins the match."));
    }
    if rules.build_minutes > 0 && !matches!(Stage::of(info), Stage::Between | Stage::Event) {
        let time = rules.build_minutes;
        p.spawn(body(f, format!("You have {time} minutes to build your deck. Then the server finishes it, and the game starts.")));
    }
    if rules.move_seconds > 0 {
        let time = timer_label(rules.move_seconds);
        p.spawn(body(f, if rules.draft {
            format!("You have {time} for each pick and each move. Then the server picks or passes for you.")
        } else {
            format!("You have {time} for each move. Then the server passes for you.")
        }));
    }
    if rules.max_bracket > 0 {
        let n = rules.max_bracket;
        p.spawn(body(f, format!("Decks up to bracket {n}. {}", bracket_rule(n))));
    }
    if rules.no_universes_beyond {
        p.spawn(body(f, "Universes Beyond is banned: no cards from other worlds, such as Marvel or Final Fantasy."));
    }
    if Stage::of(info) == Stage::Open {
        p.spawn(body(f, if rules.private { "Invite only." } else { "Anyone on this server can join." }));
    }
    p.spawn(body(f, if rules.allow_cheats { "Cheats are on: everyone may use the debug console." } else { "No cheats." }));
}

/// Whether a table with these `rules` can play `variant`. An older server
/// (`!new`) has two at a table where nobody makes a deck.
fn has_variant(format: LobbyFormat, rules: TableSettings, variant: Variant, new: bool) -> bool {
    let drafts = rules.draft && drafts(format);
    match format {
        LobbyFormat::Commander => true,
        _ if drafts && rules.style.takes_turns() => variant.for_limited() && !drafting(rules.style, variant).is_empty(),
        _ if new || drafts || format == LobbyFormat::Sealed => variant.for_limited(),
        _ => variant.for_two(),
    }
}

/// How many can draft that way and play that.
fn drafting(style: DraftStyle, variant: Variant) -> std::ops::RangeInclusive<usize> {
    let (all, some) = (variant.limited_seats(), style.seats());
    *all.start().max(some.start())..=*all.end().min(some.end())
}

/// Whether the decks of `format` can be drafted.
fn drafts(format: LobbyFormat) -> bool {
    matches!(format, LobbyFormat::Cube | LobbyFormat::Sos | LobbyFormat::Sealed)
}

/// What there is to set of these `rules`. Nobody joins a match or a draft,
/// and a match goes on as it began.
fn to_set(format: LobbyFormat, rules: TableSettings, link: &ServerLink, stage: Stage) -> ToSet {
    let (pod, timer, open) = (format == LobbyFormat::Commander, link.has_table_rules(), stage == Stage::Open);
    // Which has any set, any number of seats, and rules of the house.
    let newest = link.speaks(13);
    let draft = drafts(format) && link.has_drafts() && (newest || format != LobbyFormat::Sealed);
    let packs = format == LobbyFormat::Sealed;
    let pod_draft = is_pod_draft(format, rules);
    // The packs of the others have no such cards.
    let beyond = matches!(format, LobbyFormat::Constructed | LobbyFormat::Commander | LobbyFormat::Cube | LobbyFormat::Momir) && !pod_draft;
    let momir = format == LobbyFormat::Momir;
    // Of decks that are made at the table.
    let made = draft && rules.draft || packs || pod_draft;
    let new = open && link.has_variants();
    let cup = rules.tournament && !pod;
    let sizes = match pod {
        true => rules.variant.seats(),
        false if draft && rules.draft && !cup => drafting(rules.style, rules.variant),
        false => rules.variant.limited_seats(),
    };
    let sizes = (*sizes.start()).max(2)..=*sizes.end();
    // An older server has four at most, but for an Emperor's six.
    let most = if newest || *sizes.start() > 4 { 6 } else { 4 };
    let sizes: Vec<u8> = match cup {
        true => cup::SIZES.to_vec(),
        false => sizes.filter(|n| *n <= most).map(|n| n as u8).collect(),
    };
    // Nobody has said anything yet: the server's choice.
    let seats = match rules.seats {
        0 if pod => 4.clamp(sizes[0], sizes[sizes.len() - 1]),
        n => n.clamp(sizes[0], sizes[sizes.len() - 1]),
    };
    ToSet {
        kinds: open && pod && newest,
        cards: new && format == LobbyFormat::Constructed,
        cube: new && format == LobbyFormat::Cube,
        variants: Variant::ALL.into_iter().filter(|v| new && !cup && link.speaks(v.since()) && has_variant(format, rules, *v, newest)).collect(),
        seats: (open && timer && (pod || made || cup || newest) && sizes.len() > 1).then_some((seats, sizes)),
        tournament: open && !pod && !momir && newest,
        packs: open && packs,
        any_set: newest,
        pod_sets: open && pod_draft,
        draft: open && draft,
        styles: open && draft && rules.draft && newest,
        house: open && newest,
        build: made && link.has_deck_limit() && !matches!(stage, Stage::Between | Stage::Event),
        timer,
        matches: link.has_matches()
            && !pod
            && !momir
            && rules.variant != Variant::Horde
            && !matches!(stage, Stage::Between | Stage::Event)
            && (cup || seats == 2),
        beyond: open && beyond && link.has_beyond_ban(),
        late: newest && !cup && !matches!(stage, Stage::Event),
        brackets: open && pod && rules.kind == CommanderKind::Commander && link.has_brackets(),
        open,
    }
}

/// The next game of the match, for the player in seat `me`.
fn next_game(p: &mut ChildSpawnerCommands, f: &UiFonts, info: &LobbyInfo, series: &SeriesInfo, me: usize) {
    let them = opponent(info, me);
    let first = series.first == me;
    if series.standing.chooses == me {
        let picks = [("You".to_string(), first, Act::GoFirst(true)), (them, !first, Act::GoFirst(false))];
        ui::choice(p, f, "Goes first", picks);
        p.spawn(note(f, "It's your choice."));
    } else {
        p.spawn(body(f, if first { "You go first.".into() } else { format!("{them} goes first.") }));
        p.spawn(note(f, format!("It's {them}'s choice.")));
    }
    if !series.your_deck.is_empty() {
        p.spawn(row(12.0)).with_children(|r| {
            button(r, f, "Sideboard", Look::Primary, Act::Sideboard);
            r.spawn((note(f, "Trade cards of your deck for ones you kept aside."), Node { flex_shrink: 1.0, ..default() }));
        });
    }
}

/// Says how long there still is to build the decks at our table, while there is
/// a limit.
#[derive(Component)]
pub(crate) struct DeckClock {
    /// In a sentence.
    full: bool,
}

pub(crate) fn deck_clock(f: &UiFonts, full: bool) -> impl Bundle {
    let node = Node { display: Display::None, flex_shrink: 0.0, ..default() };
    (text(f, "", if full { 15.0 } else { 16.0 }, theme::TEXT_PRIMARY), node, DeckClock { full })
}

pub(super) fn show_clock(lobby: Res<LobbyState>, mut clocks: Query<(&DeckClock, &mut Text, &mut TextColor, &mut Node)>) {
    let left = lobby.deck_seconds(Instant::now());
    for (clock, mut text, mut color, mut node) in &mut clocks {
        let display = if left.is_some() { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        let Some(left) = left else { continue };
        let line = match (left, clock.full) {
            (0, _) => "Time's up".into(),
            (left, false) => format!("{}:{:02} left", left / 60, left % 60),
            (left, true) => format!("{}:{:02} left to build the decks", left / 60, left % 60),
        };
        ui::set_text(&mut text, line);
        color.set_if_neq(TextColor(if left <= LAST_MINUTE { theme::ACCENT_ORANGE } else { theme::TEXT_PRIMARY }));
    }
}

const LAST_MINUTE: u32 = 60;

/// Whether the players of a table have had their time for the decks, and the
/// game is about to start.
pub(super) fn time_is_up(info: &LobbyInfo) -> bool {
    matches!(info.draft, Some(DraftStage::Built { seconds: Some(0), .. }))
}

/// The deck that `yours` lists, of what the player drafted or opened, or what
/// there is to build one of. `late`: it is too late to change it. `looks`: we
/// know the picks it is of.
fn drafted(p: &mut ChildSpawnerCommands, f: &UiFonts, yours: &str, host: bool, sealed: bool, [late, looks]: [bool; 2]) {
    use crabomination::cube::card_def;
    let deck = crabomination::decklist::parse_decklist(yours);
    let built = !deck.main.is_empty();
    p.spawn(body(f, if built {
        let lands = deck.main.iter().filter(|make| card_def(**make).is_land()).count();
        let cards = ui::count(deck.commanders.len() + deck.main.len(), "card");
        let leads: Vec<_> = deck.commanders.iter().map(|make| card_def(*make).name).collect();
        let led = if leads.is_empty() { String::new() } else { format!(" {} the deck.", ui::all_of(&leads) + if leads.len() == 1 { " leads" } else { " lead" }) };
        format!("{cards}, {lands} of them lands.{led} You kept {} aside.", deck.sideboard.len())
    } else {
        let cards = ui::count(deck.sideboard.len(), "card");
        let what = "Build a deck of 40 from them, with as many basic lands as you like.";
        format!("You opened {cards}. {}", if late { "" } else { what })
    }));
    if late {
        return;
    }
    p.spawn(Node { flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(8.0), ..row(8.0) }).with_children(|r| {
        button(r, f, if built { "Change Deck" } else { "Build Deck" }, Look::Primary, Act::Sideboard);
        if looks {
            button(r, f, "Look Back at the Draft", Look::Plain, LookBackButton);
        }
        if host {
            button(r, f, if sealed { "New Packs" } else { "New Draft" }, Look::Plain, Act::NewDraft);
        }
    });
    if host {
        p.spawn(note(f, if sealed {
            "New packs put everyone's decks away. Others can join before you open them."
        } else {
            "A new draft puts everyone's decks away. Others can join before you start it."
        }));
    }
}

/// How the draft at our table stands, in a line, for the player who is
/// picking; and whether they had better hurry.
pub(crate) fn draft_line(lobby: &LobbyState, now: Instant) -> (String, bool) {
    let (Some((info, me)), Some((view, heard))) = (&lobby.joined, &lobby.draft) else { return Default::default() };
    if view.pack.is_empty() {
        return ("That was the last pick. Building the decks…".into(), false);
    }
    let left = view.seconds.map(|s| s.saturating_sub(now.saturating_duration_since(*heard).as_secs() as u32));
    let clock = left.map(|s| format!("{}:{:02}", s / 60, s % 60));
    let mine = view.waiting.contains(me);
    let line = if mine {
        match (clock, &view.waiting[..]) {
            (Some(clock), _) => format!("{clock} to pick"),
            (None, [_]) if info.players + info.held_seats.len() > 1 => "Everyone else has picked".into(),
            (None, _) => String::new(),
        }
    } else {
        let seats = seats(info, *me);
        let names = view.waiting.iter().filter_map(|seat| match seats.get(*seat)? {
            Seat::Player { name, .. } => Some(*name),
            Seat::Held(held) => Some(held.name.as_str()),
            _ => None,
        });
        let gone = view.waiting.iter().all(|seat| matches!(seats.get(*seat), Some(Seat::Held(_))));
        let to = if gone { " to come back" } else { "" };
        let line = format!("Waiting for {}{to}", ui::all_of(&names.collect::<Vec<_>>()));
        clock.map_or(line.clone(), |clock| format!("{line}: {clock}"))
    };
    (line, mine && left.is_some_and(|s| s <= 10))
}

/// What to call who the player in seat `me` of two plays against.
fn opponent(info: &LobbyInfo, me: usize) -> String {
    others(info, me).into_iter().next().unwrap_or_else(|| "The bot".into())
}

/// What the others at the table are called, from who sits after `me`.
pub(crate) fn others(info: &LobbyInfo, me: usize) -> Vec<String> {
    let seats = seats(info, me);
    let name = |after: usize| match &seats[(me + after) % seats.len()] {
        Seat::Player { name, .. } => name.to_string(),
        Seat::Held(held) => held.name.clone(),
        _ if seats.len() > 2 => format!("Bot {after}"),
        _ => "The bot".into(),
    };
    (1..seats.len()).map(name).collect()
}

pub(super) fn chat_field(r: &mut ChildSpawnerCommands, f: &UiFonts) {
    let field = TextField { text: String::new(), hint: "Say something", max: 200, accepts: |ch| !ch.is_control() };
    ui::text_field(r, f, field, ChatField);
}

pub(super) fn chat(p: &mut ChildSpawnerCommands, f: &UiFonts, said: &[(String, String)]) {
    // What there is, at the bottom.
    p.spawn(Node { flex_grow: 1.0, ..default() });
    if said.is_empty() {
        p.spawn(note(f, "Nobody has said anything yet."));
    }
    for (name, line) in said {
        p.spawn((text(f, format!("{name}: "), 14.0, theme::ACCENT_GOLD), Node { flex_shrink: 0.0, ..default() }))
            .with_child((TextSpan::new(line.clone()), f.tf(14.0), TextColor(theme::text_body())));
    }
}

/// What starting takes.
#[derive(Debug, PartialEq)]
pub(super) enum Start {
    /// Not ours to do.
    WaitFor(String),
    /// Everyone is here, or bots take this many seats, `away` of them kept for
    /// these players.
    Ready { bots: usize, away: Vec<String> },
    /// This many seats are open, and the server has no bots for them.
    NeedPlayers(usize),
}

pub(super) fn start(info: &LobbyInfo, me: usize) -> Start {
    let open = info.capacity.saturating_sub(info.players + info.bots);
    if !hosts(info, me) {
        Start::WaitFor(if info.host_name.is_empty() { "the host".into() } else { info.host_name.clone() })
    } else if open > 0 && !(info.server_bots || info.volunteer_bots) {
        Start::NeedPlayers(open)
    } else {
        Start::Ready { bots: open, away: info.held_seats.iter().map(|h| h.name.clone()).collect() }
    }
}

/// What a game that starts once everyone is ready is waiting for.
fn ready_line(info: &LobbyInfo, me: usize) -> String {
    if let Some(event) = cup::on(info).filter(|_| info.series.is_none()) {
        return cup::waits_for(event, info, me);
    }
    let ready = |seat: usize| ready(info).get(seat) == Some(&true);
    let (mut away, mut set, mut busy) = (vec![], vec![], vec![]);
    for (seat, s) in seats(info, me).into_iter().enumerate() {
        match s {
            Seat::Held(held) => away.push(held.name.as_str()),
            Seat::Player { name, you: false, .. } if ready(seat) => set.push(name),
            Seat::Player { name, you: false, .. } => busy.push(name),
            _ => {}
        }
    }
    let are = |names: &[&str]| if names.len() == 1 { "is" } else { "are" };
    if time_is_up(info) && !ready(me) {
        "The decks are being finished.".into()
    } else if unbuilt_pool(info).is_some() {
        "Build your deck to be ready.".into()
    } else if !away.is_empty() {
        let back = if away.len() == 1 { "isn't" } else { "aren't" };
        format!("{} {back} back yet.", ui::all_of(&away))
    } else if !busy.is_empty() && ready(me) {
        format!("Waiting for {} to be ready.", ui::all_of(&busy))
    } else if !busy.is_empty() {
        let all = if info.players == 2 { "you're both" } else { "everyone is" };
        let what = if info.settings.tournament && info.series.is_none() { "tournament" } else { "game" };
        format!("The {what} starts when {all} ready.")
    } else if !set.is_empty() {
        format!("{} {} ready.", ui::all_of(&set), are(&set))
    } else if info.bots == 1 {
        "The bot is ready.".into()
    } else {
        "The bots are ready.".into()
    }
}

/// The bar before a game that starts once everyone is ready.
fn ready_bar(p: &mut ChildSpawnerCommands, f: &UiFonts, info: &LobbyInfo, me: usize) {
    p.spawn((body(f, ready_line(info, me)), Node { flex_shrink: 1.0, ..default() }));
    if cup::on(info).is_some() {
        p.spawn(cup::round_clock(f));
        if ready(info).is_empty() {
            return;
        }
    }
    if time_is_up(info) {
        return;
    }
    if ready(info).get(me) == Some(&true) {
        button(p, f, "Not Ready", Look::Plain, Act::Ready(false));
    } else if unbuilt_pool(info).is_none() {
        button(p, f, "Ready", Look::Main, Act::Ready(true));
    }
}

/// What a table that is all here does first, and the button for it.
fn begins(info: &LobbyInfo) -> (&'static str, &'static str) {
    match info.format {
        _ if info.settings.draft => ("start the draft", "Start Draft"),
        LobbyFormat::Sealed => ("open the packs", "Open Packs"),
        _ if info.settings.tournament => ("start the tournament", "Start Tournament"),
        _ => ("start the game", "Start Game"),
    }
}

fn start_bar(p: &mut ChildSpawnerCommands, f: &UiFonts, start: &Start, (begins, press): (&str, &str)) {
    let line = match start {
        Start::WaitFor(host) => format!("Waiting for {host} to {begins}."),
        Start::NeedPlayers(1) => "One more player has to join before you can start.".into(),
        Start::NeedPlayers(n) => format!("{n} more players have to join before you can start."),
        Start::Ready { bots: 0, .. } => "Everyone is here.".into(),
        Start::Ready { bots, away } => {
            let wait = match &away[..] {
                [] => String::new(),
                [one] => format!("{one} isn't back yet. "),
                all => format!("{} aren't back yet. ", ui::all_of(&all.iter().map(String::as_str).collect::<Vec<_>>())),
            };
            match bots {
                1 => format!("{wait}Start now, and a bot takes the open seat."),
                n => format!("{wait}Start now, and bots take the {n} open seats."),
            }
        }
    };
    p.spawn((body(f, line), Node { flex_shrink: 1.0, ..default() }));
    if matches!(start, Start::Ready { .. }) {
        button(p, f, press, Look::Main, Act::Start);
    }
}

// ── Keeping it current ───────────────────────────────────────────────────────

/// The server's words for what went wrong, as a sentence.
pub(crate) fn sentence(problem: &str) -> String {
    let mut chars = problem.chars();
    let first = chars.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    let end = if problem.ends_with(['.', '!', '?']) { "" } else { "." };
    format!("{first}{}{end}", chars.as_str())
}

/// Fill the parts whose content has changed.
#[allow(clippy::too_many_arguments)]
pub(super) fn fill_parts(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    lobby: Res<LobbyState>,
    link: Res<ServerLink>,
    visit: Res<Visit>,
    fields: Res<MenuFields>,
    muted: Res<Muted>,
    (players, last): (Res<Players>, Res<LastDraft>),
    parts: Query<(Entity, &Part)>,
    mut drawn: Local<bevy::platform::collections::HashMap<Entity, String>>,
) {
    if parts.is_empty() {
        drawn.clear();
        return;
    }
    let f = &*fonts;
    // What a part shows, written out, is what tells whether it has changed.
    let mut fill = |e: Entity, shows: String, fill: &mut dyn FnMut(&mut ChildSpawnerCommands)| {
        if drawn.get(&e) != Some(&shows) {
            drawn.insert(e, shows);
            commands.entity(e).despawn_related::<Children>().with_children(|p| fill(p));
        }
    };
    let table = lobby.joined.as_ref();
    let new_server = link.has_table_rules();
    for (e, part) in &parts {
        match (part, table) {
            (Part::Trouble, _) => {
                // Something that takes a moment is no trouble yet.
                let (mark, color) = match &lobby.last_error {
                    Some(e) if e.ends_with('…') => ("", theme::text_secondary()),
                    _ => ("⚠ ", theme::ACCENT_ORANGE),
                };
                let trouble = lobby.last_error.as_deref().map(|e| format!("{mark}{}", sentence(e))).unwrap_or_default();
                fill(e, trouble.clone(), &mut |p| {
                    p.spawn(text(f, trouble.clone(), 14.0, color));
                });
            }
            (Part::Invited, _) => {
                fill(e, format!("{:?}", lobby.invited), &mut |p| invitations(p, f, &lobby.invited));
            }
            (Part::OpenGames, _) => {
                fill(e, format!("{:?}", lobby.lobbies), &mut |p| open_games(p, f, &lobby.lobbies));
            }
            (Part::Matches, _) => {
                fill(e, format!("{:?}", lobby.spectatable), &mut |p| matches(p, f, &lobby.spectatable));
            }
            (Part::NewRules, _) => {
                let mut rules = tidy(fields.format.to_lobby_format(), visit.new_table);
                if !has_variant(fields.format.to_lobby_format(), rules, rules.variant, link.speaks(13)) {
                    rules.variant = Variant::None;
                }
                let to_set = to_set(fields.format.to_lobby_format(), rules, &link, Stage::Open);
                fill(e, format!("{rules:?} {to_set:?}"), &mut |p| rule_switches(p, f, rules, &to_set, None));
            }
            (Part::Chat, _) => fill(e, format!("{:?}", visit.talk.said), &mut |p| chat(p, f, &visit.talk.said)),
            (_, None) => {}
            (Part::Title, Some((info, me))) => {
                let title = match &info.series {
                    Some(series) => crate::series::game_line(&series.standing, *me, &[]),
                    None => title(info, true),
                };
                fill(e, title.clone(), &mut |p| {
                    p.spawn(ui::heading(f, title.clone(), 26.0));
                });
            }
            (Part::Seats, Some((info, me))) => {
                let copied = visit.copied.as_deref().filter(|_| info.waits);
                fill(e, format!("{info:?} {me} {muted:?} {} {copied:?}", visit.decks.len()), &mut |p| {
                    seat_rows(p, f, info, *me, new_server, &muted, &visit.decks, copied)
                });
            }
            (Part::Odds, Some((info, me))) => {
                let shown = match &info.odds {
                    Odds::None => None,
                    odds => Some(*odds != Odds::Ask),
                };
                let open = seats(info, *me).iter().any(|s| matches!(s, Seat::Open));
                fill(e, format!("{shown:?} {open}"), &mut |p| {
                    if let Some(shown) = shown {
                        odds_box(p, f, shown, open);
                    }
                });
            }
            (Part::Invite, Some((info, _))) => {
                if let Some(invite) = &visit.invite {
                    let copied = visit.copied.as_deref();
                    // They may be here by now.
                    let whom = visit.whom.as_deref().filter(|whom| !info.member_names.iter().any(|n| n == whom));
                    fill(e, format!("{invite:?} {copied:?} {whom:?}"), &mut |p| {
                        invite_box(p, f, &info.code, invite, copied, whom)
                    });
                }
            }
            (Part::Around, Some(_)) => {
                let shows = format!("{:?} {:?}", lobby.around, visit.asked);
                fill(e, shows, &mut |p| around(p, f, &lobby.around, &visit.asked, &players));
            }
            (Part::Rules, Some((info, me))) => {
                let shows = format!("{info:?} {me} {:?}", link.version);
                fill(e, shows, &mut |p| rules(p, f, info, *me, &link));
            }
            (Part::NextGame, Some((info, me))) => {
                if let Some(series) = &info.series {
                    fill(e, format!("{info:?}"), &mut |p| next_game(p, f, info, series, *me));
                }
            }
            (Part::Drafted, Some((info, me))) => match &info.draft {
                Some(DraftStage::Built { your_deck, .. }) => {
                    let (host, sealed, late) = (hosts(info, *me), info.format == LobbyFormat::Sealed, time_is_up(info));
                    let looks = info.settings.draft && last.was_at(&info.code);
                    let shows = format!("{your_deck} {host} {late} {looks}");
                    fill(e, shows, &mut |p| drafted(p, f, your_deck, host, sealed, [late, looks]));
                }
                Some(DraftStage::Opening) => fill(e, "opening".into(), &mut |p| {
                    p.spawn(body(f, "Your packs are being opened…"));
                }),
                _ => {}
            },
            (Part::Standings, Some((info, me))) => {
                if let Some(event) = &info.event {
                    let shows = format!("{event:?} {:?} {:?} {me}", info.held_seats, info.bot_seats);
                    fill(e, shows, &mut |p| cup::standings(p, f, event, info, *me));
                }
            }
            (Part::LastEvent, Some((info, me))) => {
                fill(e, format!("{:?} {me}", info.event), &mut |p| {
                    if let Some(event) = &info.event {
                        let panel = panel(p, f, "The tournament", |p| cup::standings(p, f, event, info, *me));
                        with_node(panel, |mut n| n.margin.bottom = Val::Px(14.0));
                    }
                });
            }
            (Part::Round, Some((info, me))) => {
                if let Some(event) = &info.event {
                    fill(e, format!("{} {:?} {me}", event.round, event.pairings), &mut |p| {
                        p.spawn(text(f, cup::round_title(event), 16.0, theme::TEXT_PRIMARY));
                        cup::round(p, f, event, *me);
                    });
                }
            }
            (Part::Start, Some((info, me))) => match ready(info) {
                [] if cup::on(info).is_some() => {
                    let shows = ready_line(info, *me);
                    fill(e, shows, &mut |p| ready_bar(p, f, info, *me));
                }
                [] if info.draft.is_some() => fill(e, String::new(), &mut |_| {}),
                [] => {
                    let (start, begins) = (start(info, *me), begins(info));
                    fill(e, format!("{start:?} {begins:?}"), &mut |p| start_bar(p, f, &start, begins));
                }
                _ => fill(e, format!("{info:?}"), &mut |p| ready_bar(p, f, info, *me)),
            },
        }
    }
    drawn.retain(|e, _| parts.contains(*e));
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in super::super) fn lobby(names: &[&str], bot_slots: &[usize], capacity: usize) -> LobbyInfo {
        let bots: Vec<_> = bot_slots
            .iter()
            .map(|slot| serde_json::json!({ "slot": slot, "kind": "Standard", "runner": null }))
            .collect();
        let info = serde_json::json!({
            "id": 1, "name": "", "format": "Commander", "players": names.len(), "bots": bots.len(),
            "capacity": capacity, "host_name": names[0], "member_names": names, "bot_seats": bots,
            "server_bots": true,
        });
        serde_json::from_value(info).unwrap()
    }

    #[test]
    fn every_seat_shows_who_is_in_it() {
        let mut info = lobby(&["Ann", "Bob"], &[1], 4);
        info.member_decks = vec![Some("Krark + Rograkh".into()), None];
        let player = |name, deck, member, you| Seat::Player { name, member, deck, you };
        assert_eq!(seats(&info, 2), [
            player("Ann", Some("Krark + Rograkh"), 0, false),
            Seat::Bot(&info.bot_seats[0]),
            player("Bob", None, 1, true),
            Seat::Open,
        ]);
        // One of them has yet to come back from the last game.
        info.held_seats = vec![HeldSeat { slot: 0, name: "Cleo".into() }];
        assert_eq!(seats(&info, 2)[0], Seat::Held(&info.held_seats[0]));
        assert_eq!(open_seats(&info), 0);
        assert_eq!(start(&info, 2), Start::Ready { bots: 1, away: vec!["Cleo".into()] });
        info.held_seats.clear();
        // An older server sends no decks at all.
        info.member_decks.clear();
        assert_eq!(seats(&info, 0)[0], player("Ann", None, 0, true));
    }

    /// The bracket of each deck that somebody has.
    #[test]
    fn a_seat_tells_its_decks_bracket() {
        let mut info = lobby(&["Ann"], &[1], 4);
        assert_eq!(bracket_line(&info, 0), None, "an older server");
        let deck = |bracket, why: &[&str]| {
            Some(crabomination::net::SeatBracket { bracket, why: why.iter().map(|s| s.to_string()).collect() })
        };
        info.brackets = vec![deck(4, &["5 Game Changers", "a two-card combo"]), deck(2, &[]), None, None];
        let lines = [0, 1, 2].map(|slot| bracket_line(&info, slot));
        assert_eq!(lines[0].as_deref(), Some("Bracket 4, High-Power: 5 Game Changers; a two-card combo"));
        assert_eq!(lines[1].as_deref(), Some("Bracket 2, Battlecruiser"));
        assert_eq!(lines[2], None);
    }

    /// Every kind of seat can be put up, of whatever table it is: a bot by its name too.
    #[test]
    fn a_table_shows_all_of_its_seats() {
        use bevy::ecs::system::RunSystemOnce;
        let mut info = lobby(&["Ann", "Bob"], &[1, 2], 5);
        info.bot_seats[1].name = crabomination::characters::CHARACTERS[0].name.into();
        info.held_seats = vec![HeldSeat { slot: 4, name: "Cleo".into() }];
        info.capacity = 6;
        let pods = tidy(LobbyFormat::Commander, TableSettings { kind: CommanderKind::Draft, ..Default::default() });
        let built = DraftStage::Built { ready: vec![false; 6], your_deck: String::new(), begun: String::new(), seconds: None };
        for (settings, draft) in [(info.settings, None), (pods, None), (pods, Some(built))] {
            let info = LobbyInfo { settings, draft, ..info.clone() };
            for me in [0, 3] {
                let mut app = App::new();
                let list = app.world_mut().spawn(Node::default()).id();
                let info = info.clone();
                let put_up = move |mut commands: Commands| {
                    let (f, muted) = (UiFonts::default(), Muted::default());
                    commands.entity(list).with_children(|p| seat_rows(p, &f, &info, me, true, &muted, &[], None));
                };
                app.world_mut().run_system_once(put_up).unwrap();
                assert_eq!(app.world().get::<Children>(list).map(|rows| rows.len()), Some(6));
                let said: Vec<_> = app.world_mut().query::<&Text>().iter(app.world()).map(|text| text.0.clone()).collect();
                let name = crabomination::characters::CHARACTERS[0].name;
                assert!(said.iter().any(|line| line.starts_with(name)), "{said:?}");
                let to_choose = said.iter().any(|line| line == "Choose Deck");
                assert_eq!(to_choose, settings.kind != CommanderKind::Draft);
            }
        }
    }

    /// The rules and starting are the host's; everyone else reads along.
    #[test]
    fn only_the_host_starts_the_game() {
        let mut info = lobby(&["Ann", "Bob"], &[], 4);
        assert!(hosts(&info, 0) && !hosts(&info, 1));
        assert_eq!(start(&info, 0), Start::Ready { bots: 2, away: vec![] });
        assert_eq!(start(&info, 1), Start::WaitFor("Ann".into()));
        info.server_bots = false;
        assert_eq!(start(&info, 0), Start::NeedPlayers(2));
        info.capacity = 2;
        assert_eq!(start(&info, 0), Start::Ready { bots: 0, away: vec![] });
        // Seat 0 left and a bot has it: the first player still there hosts.
        let handed_on = lobby(&["Bob"], &[0], 4);
        assert!(hosts(&handed_on, 1));
        assert_eq!(start(&handed_on, 1), Start::Ready { bots: 2, away: vec![] });
    }

    /// Where there are packs a host can have a draft, and then says how many
    /// play: two of them may play a match. None of that changes later on.
    #[test]
    fn a_draft_is_for_the_formats_with_packs() {
        let link = |protocol| {
            let mut link = ServerLink::default();
            link.remote = true;
            link.version = Some(crabomination::net::Version { protocol, oldest: 1 });
            link
        };
        let set = |format, rules, protocol, stage| {
            let to_set = to_set(format, rules, &link(protocol), stage);
            (to_set.draft, to_set.seats.map(|(n, _)| n), to_set.matches)
        };
        let dealt = TableSettings::default();
        let draft = TableSettings { draft: true, ..dealt };
        assert_eq!(set(LobbyFormat::Cube, dealt, 5, Stage::Open), (true, None, true));
        assert_eq!(set(LobbyFormat::Cube, dealt, 4, Stage::Open), (false, None, true), "an older server");
        assert_eq!(set(LobbyFormat::Sos, draft, 5, Stage::Open), (true, Some(2), true));
        let three = TableSettings { seats: 3, ..draft };
        assert_eq!(set(LobbyFormat::Sos, three, 5, Stage::Open), (true, Some(3), false));
        assert_eq!(set(LobbyFormat::Sos, draft, 5, Stage::Drafted), (false, None, true));
        assert_eq!(set(LobbyFormat::Commander, draft, 5, Stage::Open), (false, Some(4), false));
        assert_eq!(set(LobbyFormat::Constructed, draft, 5, Stage::Open), (false, None, true));
        // In Sealed there is no other way, but there is whose packs.
        assert_eq!(set(LobbyFormat::Sealed, dealt, 6, Stage::Open), (false, Some(2), true));
        assert_eq!(set(LobbyFormat::Sealed, three, 6, Stage::Open), (false, Some(3), false));
        assert_eq!(set(LobbyFormat::Sealed, dealt, 6, Stage::Drafted), (false, None, true));
        let packs = |format, stage| to_set(format, dealt, &link(6), stage).packs;
        assert!(packs(LobbyFormat::Sealed, Stage::Open) && !packs(LobbyFormat::Sealed, Stage::Drafted));
        assert!(!packs(LobbyFormat::Cube, Stage::Open));
        // And how long there is for the decks, as long as there are any to build.
        let build = |format, rules, protocol, stage| to_set(format, rules, &link(protocol), stage).build;
        assert!(build(LobbyFormat::Sealed, dealt, 7, Stage::Open) && !build(LobbyFormat::Sealed, dealt, 6, Stage::Open));
        assert!(build(LobbyFormat::Cube, draft, 7, Stage::Drafted) && !build(LobbyFormat::Cube, dealt, 7, Stage::Open));
        assert!(!build(LobbyFormat::Sealed, dealt, 7, Stage::Between));
        // And whether to ban cards there may be in them.
        let beyond = |format, protocol, stage| to_set(format, dealt, &link(protocol), stage).beyond;
        assert!([LobbyFormat::Constructed, LobbyFormat::Commander, LobbyFormat::Cube].iter().all(|f| beyond(*f, 8, Stage::Open)));
        assert!(!beyond(LobbyFormat::Sealed, 8, Stage::Open) && !beyond(LobbyFormat::Sos, 8, Stage::Open));
        assert!(!beyond(LobbyFormat::Cube, 8, Stage::Drafted) && !beyond(LobbyFormat::Cube, 7, Stage::Open));
        let brackets = |format, protocol| to_set(format, dealt, &link(protocol), Stage::Open).brackets;
        assert!(brackets(LobbyFormat::Commander, 9) && !brackets(LobbyFormat::Commander, 8));
        assert!(!brackets(LobbyFormat::Constructed, 9));
        // One kind of Commander is always drafted, from sets of its own.
        let pods = tidy(LobbyFormat::Commander, TableSettings { kind: CommanderKind::Draft, ..dealt });
        assert!(pods.draft && pods.set.code() == crabomination::command_draft::newest());
        assert!(!tidy(LobbyFormat::Cube, TableSettings { kind: CommanderKind::Draft, ..dealt }).draft);
        let pod = to_set(LobbyFormat::Commander, pods, &link(13), Stage::Open);
        assert!(pod.kinds && pod.pod_sets && pod.build && !(pod.draft || pod.packs || pod.beyond || pod.brackets));
        assert_eq!(pod.seats, Some((4, vec![2, 3, 4, 5, 6])));
        assert_eq!(what(LobbyFormat::Commander, pods), format!("Commander draft, {}", crate::sets::short(pods.set.code())));
        let info = LobbyInfo { format: LobbyFormat::Commander, settings: pods, ..lobby(&["Ann"], &[], 4) };
        assert!(!brings_decks(&info, true));
        let brawl = LobbyInfo { settings: TableSettings { kind: CommanderKind::Brawl, ..dealt }, ..info };
        assert!(brings_decks(&brawl, true));
    }

    /// On the table's page and in the deck builder.
    #[test]
    fn the_time_for_the_decks_is_there_to_see() {
        let mut app = App::new();
        app.init_resource::<LobbyState>().add_systems(Update, show_clock);
        let clocks = [true, false].map(|full| {
            app.world_mut().spawn((Text::default(), TextColor::default(), Node::default(), DeckClock { full })).id()
        });
        let mut shows = |seconds| {
            let mut info = lobby(&["Ann", "Bob"], &[], 2);
            info.draft = Some(DraftStage::Built { ready: vec![false; 2], your_deck: String::new(), begun: String::new(), seconds });
            app.world_mut().resource_mut::<LobbyState>().sit(info, 0);
            app.update();
            clocks.map(|e| {
                let e = app.world().entity(e);
                let shown = e.get::<Node>().unwrap().display != Display::None;
                (shown.then(|| e.get::<Text>().unwrap().0.clone()), e.get::<TextColor>().unwrap().0 == theme::ACCENT_ORANGE)
            })
        };
        let some = |line: &str, hurry| (Some(line.to_string()), hurry);
        assert_eq!(shows(Some(605)), [some("10:05 left to build the decks", false), some("10:05 left", false)]);
        assert_eq!(shows(Some(60))[1], some("1:00 left", true));
        assert_eq!(shows(Some(0)), [some("Time's up", true), some("Time's up", true)]);
        assert_eq!(shows(None).map(|(line, _)| line), [None, None]);
    }

    #[test]
    fn a_table_says_whom_it_waits_for() {
        let mut info = lobby(&["Ann", "Bob", "Cy"], &[2], 4);
        let ready = |info: &mut LobbyInfo, ready: [bool; 4]| {
            info.draft = Some(DraftStage::Built { ready: ready.to_vec(), your_deck: String::new(), begun: String::new(), seconds: None });
        };
        ready(&mut info, [false; 4]);
        assert_eq!(ready_line(&info, 0), "The game starts when everyone is ready.");
        ready(&mut info, [true, false, false, false]);
        assert_eq!(ready_line(&info, 0), "Waiting for Bob and Cy to be ready.");
        ready(&mut info, [false, true, false, true]);
        assert_eq!(ready_line(&info, 0), "Bob and Cy are ready.");
        assert_eq!(ready_line(&lobby(&["Ann"], &[1], 2), 0), "The bot is ready.");
        // Nobody else waits for a deck to be built from a pool.
        let mut sealed = lobby(&["Ann", "Bob"], &[], 2);
        let timed = |list: &str, seconds| Some(DraftStage::Built { ready: vec![false, true], your_deck: list.into(), begun: String::new(), seconds });
        let deck = |list: &str| timed(list, None);
        sealed.draft = deck("Deck\n\nSideboard\n1 Shock\n");
        assert_eq!(ready_line(&sealed, 0), "Build your deck to be ready.");
        sealed.draft = deck("Deck\n40 Swamp\n\nSideboard\n1 Shock\n");
        assert_eq!(ready_line(&sealed, 0), "Bob is ready.");
        // Until there is no more time for that.
        sealed.draft = timed("Deck\n\nSideboard\n1 Shock\n", Some(1));
        assert_eq!(ready_line(&sealed, 0), "Build your deck to be ready.");
        sealed.draft = timed("Deck\n\nSideboard\n1 Shock\n", Some(0));
        assert_eq!(ready_line(&sealed, 0), "The decks are being finished.");

        // In the draft: seat 1 is Bob's, 3 Cy's.
        info.draft = Some(DraftStage::Picking);
        let now = Instant::now();
        let line = |info: &LobbyInfo, waiting: &[usize], seconds, me| {
            let pack = vec!["Shock".to_string()];
            let view = crabomination::net::DraftView { pack, seconds, waiting: waiting.to_vec(), ..seen() };
            let state = LobbyState { joined: Some((info.clone(), me)), draft: Some((view, now)), ..default() };
            draft_line(&state, now + std::time::Duration::from_secs(5))
        };
        assert_eq!(line(&info, &[0, 1, 3], Some(65), 0), ("1:00 to pick".into(), false));
        assert_eq!(line(&info, &[0, 1, 3], Some(15), 0), ("0:10 to pick".into(), true));
        assert_eq!(line(&info, &[0, 1], None, 0), (String::new(), false));
        assert_eq!(line(&info, &[0], None, 0).0, "Everyone else has picked");
        assert_eq!(line(&info, &[1, 3], Some(12), 0), ("Waiting for Bob and Cy: 0:07".into(), false));
        info.held_seats = vec![HeldSeat { slot: 0, name: "Ann".into() }];
        info.member_names.remove(0);
        assert_eq!(line(&info, &[0], None, 1).0, "Waiting for Ann to come back");
        // Alone with bots there is nobody to say it of.
        assert_eq!(line(&lobby(&["Ann"], &[1], 2), &[0], None, 0).0, "");
    }

    fn seen() -> crabomination::net::DraftView {
        crabomination::net::DraftView {
            pick: 1,
            pack: vec![],
            taking: None,
            also: None,
            picks: vec![],
            waiting: vec![],
            seconds: None,
            turns: None,
        }
    }

    #[test]
    fn a_listed_game_says_what_joining_gets_you() {
        let mut info = lobby(&["Ann"], &[1], 4);
        info.settings.allow_cheats = true;
        assert_eq!(title(&info, false), "Ann's game");
        assert_eq!(title(&info, true), "Ann's Commander game");
        assert_eq!(about(&info), "Commander · 2 of 4 seats taken, 1 by a bot · cheats on");
        info.settings.move_seconds = 90;
        assert_eq!(about(&info), "Commander · 2 of 4 seats taken, 1 by a bot · 90 s a move · cheats on");
        (info.settings.move_seconds, info.settings.no_universes_beyond) = (120, true);
        assert!(about(&info).ends_with(" · 2 min a move · no Universes Beyond · cheats on"));
        info.settings.max_bracket = 3;
        assert!(about(&info).contains(" · up to bracket 3 · no Universes Beyond"));
        info.settings.best_of_three = true;
        assert!(about(&info).starts_with("Commander · best of three · 2 of 4"));
        (info.format, info.settings.draft) = (LobbyFormat::Cube, true);
        assert!(about(&info).starts_with("Cube draft · best of three · "));
        assert_eq!(title(&info, true), "Ann's Cube draft");
        assert_eq!(begins(&info).1, "Start Draft");
        (info.format, info.settings.draft, info.settings.set) = (LobbyFormat::Sealed, false, SealedSet::Fra);
        assert!(about(&info).starts_with("Sealed, Reality Fracture · best of three · "));
        assert_eq!((title(&info, true).as_str(), begins(&info).1), ("Ann's Sealed game", "Open Packs"));
        assert_eq!(sentence("lobby is full"), "Lobby is full.");
        let labels = ["Ann", "Bot 1: Zellix (UR)", "Bottle", "Bot 2: Vraan (B)"].map(String::from);
        assert_eq!(versus(&labels), "Ann vs Bottle vs 2 bots");
        assert_eq!(versus(&["Ann".into(), "Bot".into()]), "Ann vs a bot");
    }
}
