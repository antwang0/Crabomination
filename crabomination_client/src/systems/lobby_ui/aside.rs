//! Putting the table aside for another day while something goes on at it, and
//! coming back to it (`crate::asides`): on its own page as over the draft and the
//! deck builder. The button for it, what the others are asked then, and once the
//! table is open again, whom it waits for.

use bevy::prelude::*;
use bevy::ui::UiSystems;

use crabomination::draft::PACK_SIZE;
use crabomination::net::{AsideAsked, ClientMsg, DraftStage, LobbyFormat, LobbyInfo};

use super::screen::{self, Seat, hosts, seats};
use super::{Stage, Visit, back_to_menu, cup};
use crate::asides::{self, Asides, Table};
use crate::menu::{AppState, MatchFormat};
use crate::online::{Hosting, invite_to};
use crate::net_plugin::{LobbyState, NetOutbox, ResumeInfo, ServerLink, leave_match};
use crate::systems::draft::PICKS_W;
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{Look, all_of, button, column, row, show, text, with_node};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(Update, press.run_if(super::on_a_visit))
        // On every screen, or it would stay up over the next.
        .add_systems(Update, (show_bar, make_room).chain())
        // After the draft has drawn itself anew, with the button in it.
        .add_systems(PostUpdate, draw_button.before(UiSystems::Prepare).run_if(super::on_a_visit));
}

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Press {
    PutAside,
    Answer(bool),
    /// Copy the invite: with it they join as always, and have their seat back.
    Invite,
    /// For everyone who isn't back.
    SeatBots,
}

#[derive(Component)]
struct AsideButton;

/// "Put Aside", for the top of a screen. It is there while the table can be.
pub(crate) fn put_aside_button(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    let button = button(p, f, "Put Aside", Look::Plain, (Press::PutAside, AsideButton));
    with_node(button, |mut n| {
        n.padding = UiRect::axes(Val::Px(11.0), Val::Px(4.0));
        n.display = Display::None;
    });
}

/// Whether there is something to go on with another day, and the table can stop
/// now.
fn can_rest(info: &LobbyInfo, link: &ServerLink) -> bool {
    let pause = match cup::on(info) {
        Some(event) => cup::between(event) && info.series.is_none(),
        None => Stage::of(info) != Stage::Open && !screen::time_is_up(info),
    };
    pause && link.puts_tables_aside() && link.aside.is_none()
}

fn draw_button(lobby: Res<LobbyState>, link: Res<ServerLink>, mut buttons: Query<&mut Node, With<AsideButton>>) {
    let can = lobby.joined.as_ref().is_some_and(|(info, _)| can_rest(info, &link));
    buttons.iter_mut().for_each(|mut node| show(&mut node, can));
}

fn press(
    buttons: Query<(&Interaction, &Press), Changed<Interaction>>,
    mut lobby: ResMut<LobbyState>,
    mut visit: ResMut<Visit>,
    resume: Res<ResumeInfo>,
    hosting: Res<Hosting>,
    mut clipboard: ResMut<bevy::clipboard::Clipboard>,
    outbox: Option<Res<NetOutbox>>,
) {
    let Some((_, press)) = buttons.iter().find(|(i, _)| **i == Interaction::Pressed) else { return };
    let Some(outbox) = outbox else { return };
    if lobby.last_error.is_some() {
        lobby.last_error = None;
    }
    match press {
        Press::PutAside => outbox.submit_msg(ClientMsg::PutAside { yes: true }),
        Press::Answer(yes) => outbox.submit_msg(ClientMsg::PutAside { yes: *yes }),
        Press::Invite => {
            let (Some((info, _)), Some(server)) = (&lobby.joined, &resume.server_addr) else { return };
            let (invite, _) = invite_to(server, &info.code, hosting.router().as_ref());
            match clipboard.set_text(invite.clone()) {
                Ok(()) => visit.copied = Some(invite),
                Err(_) => lobby.last_error = Some(format!("can't reach the clipboard. The invite is {invite}")),
            }
        }
        Press::SeatBots => {
            for held in lobby.joined.iter().flat_map(|(info, _)| &info.held_seats) {
                outbox.submit_msg(ClientMsg::RemoveFromLobby { slot: held.slot, name: Some(held.name.clone()) });
            }
        }
    }
}

/// What there is at the table to put aside.
fn what(info: &LobbyInfo) -> &'static str {
    match Stage::of(info) {
        Stage::Between => "match",
        Stage::Event => "tournament",
        Stage::Drafted if info.format != LobbyFormat::Sealed => "draft",
        Stage::Drafted | Stage::Open => "table",
    }
}

type Bar = (String, Vec<(&'static str, Look, Press)>);

/// What the table is asked, for the player in seat `me`.
fn question(asked: &AsideAsked, info: &LobbyInfo, me: usize) -> Bar {
    let seats = seats(info, me);
    let name = |seat: usize| match seats.get(seat) {
        Some(Seat::Player { name, .. }) => *name,
        _ => "Someone",
    };
    let what = what(info);
    if asked.waiting.contains(&me) {
        let text = format!("{} would like to put the {what} aside, and go on with it another day.", name(asked.by));
        let buttons = [("Put It Aside", Look::Primary, Press::Answer(true)), ("Go On", Look::Plain, Press::Answer(false))];
        return (text, buttons.to_vec());
    }
    let waiting: Vec<&str> = asked.waiting.iter().map(|&seat| name(seat)).collect();
    let text = format!("Put the {what} aside? Waiting for {}.", all_of(&waiting));
    (text, vec![("Go On", Look::Plain, Press::Answer(false))])
}

/// "Copy Invite", or that it is.
pub(super) fn invite_label(info: &LobbyInfo, copied: Option<&str>) -> &'static str {
    if copied.is_some_and(|invite| invite.ends_with(&info.code)) { "Copied" } else { "Copy Invite" }
}

/// Whom the table waits for.
fn away(info: &LobbyInfo, me: usize, copied: Option<&str>) -> Option<Bar> {
    let names: Vec<&str> = info.held_seats.iter().map(|held| held.name.as_str()).collect();
    if !info.waits || names.is_empty() {
        return None;
    }
    let bots = if names.len() == 1 { "Seat a Bot" } else { "Seat Bots" };
    let mut buttons = vec![(invite_label(info, copied), Look::Plain, Press::Invite)];
    if hosts(info, me) {
        buttons.push((bots, Look::Plain, Press::SeatBots));
    }
    Some((format!("The table waits for {} to come back.", all_of(&names)), buttons))
}

#[derive(Component)]
struct AsideBar;

fn show_bar(
    mut commands: Commands,
    lobby: Res<LobbyState>,
    link: Res<ServerLink>,
    visit: Res<Visit>,
    state: Res<State<AppState>>,
    fonts: Res<UiFonts>,
    bars: Query<Entity, With<AsideBar>>,
    mut shown: Local<Option<(String, AppState)>>,
) {
    let screen = state.get().clone();
    let here = super::on_a_visit(state) && !link.lost && !lobby.match_started;
    let table = lobby.joined.as_ref().filter(|_| here);
    let bar = table.and_then(|(info, me)| match &link.aside {
        Some(asked) => Some(question(asked, info, *me)),
        // The table's page says so itself, but for a tournament's.
        None if screen == AppState::Lobby && cup::on(info).is_none() => None,
        None => away(info, *me, visit.copied.as_deref()),
    });
    let shows = bar.as_ref().map(|(text, buttons)| (format!("{text} {buttons:?}"), screen.clone()));
    if *shown == shows && bars.is_empty() == bar.is_none() {
        return;
    }
    *shown = shows;
    bars.iter().for_each(|e| commands.entity(e).despawn());
    let Some((line, buttons)) = bar else { return };
    let f = &*fonts;
    // At the bottom, clear of what can be pressed there: it may stay for as long
    // as someone is away. In a draft below the picks, for all that is beside
    // them is the pack; at a deck above the footer, beside the deck.
    let drafting = screen == AppState::Drafting;
    let (left, right, bottom) = match screen {
        AppState::Drafting => (Val::Auto, 10.0, 10.0),
        AppState::DeckBuilder => (Val::ZERO, crate::deck_builder::SIDE_W + 14.0, 52.0),
        _ => (Val::ZERO, 0.0, 10.0),
    };
    let window = Node {
        position_type: PositionType::Absolute,
        width: if drafting { Val::Px(PICKS_W - 20.0) } else { Val::Auto },
        left,
        right: Val::Px(right),
        bottom: Val::Px(bottom),
        justify_content: JustifyContent::Center,
        ..default()
    };
    commands.spawn((window, AsideBar, Pickable::IGNORE, GlobalZIndex(theme::layer::MODAL - 1))).with_children(|p| {
        let bar = Node {
            max_width: Val::Percent(if drafting { 100.0 } else { 94.0 }),
            padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..if drafting { column(8.0) } else { row(12.0) }
        };
        let look = (BackgroundColor(theme::panel_bg().with_alpha(1.0)), BorderColor::all(theme::ACCENT_GOLD));
        p.spawn((bar, look)).with_children(|p| {
            p.spawn((text(f, line, 15.0, theme::TEXT_PRIMARY), Node { flex_shrink: 1.0, ..default() }));
            p.spawn(Node { flex_shrink: 0.0, ..row(12.0) }).with_children(|p| {
                for (label, look, press) in buttons {
                    button(p, f, label, look, press);
                }
            });
        });
    });
}

/// What the bar takes of the table's page, its own margin aside.
const BAR_H: f32 = 52.0;

/// The table's page moves up for the bar where it would cover the lowest line.
fn make_room(
    bars: Query<(), With<AsideBar>>,
    mut roots: Query<(&mut Node, &ComputedNode, &Children), With<screen::LobbyRoot>>,
    pages: Query<&ComputedNode>,
) {
    for (mut node, root, children) in &mut roots {
        let page = children.iter().find_map(|child| pages.get(child).ok()).map_or(0.0, |page| page.size().y);
        let below = (root.size().y - page) * root.inverse_scale_factor() / 2.0;
        // What it takes doesn't change the answer: a page is at most as high as
        // what is left.
        let room = Val::Px(if bars.is_empty() || below >= BAR_H { 0.0 } else { BAR_H });
        if node.padding.bottom != room {
            node.padding.bottom = room;
        }
    }
}

/// How far the table had come, for the list of what was put aside.
fn stage_of(lobby: &LobbyState) -> String {
    let Some((info, me)) = &lobby.joined else { return String::new() };
    if let Some(series) = &info.series {
        let [a, b] = series.standing.wins;
        let (mine, theirs) = if *me == 0 { (a, b) } else { (b, a) };
        return format!("Between games, {mine}–{theirs}");
    }
    if let Some(event) = cup::on(info) {
        return format!("Tournament, after round {} of {}", event.round, event.rounds);
    }
    match (&info.draft, &lobby.draft) {
        (Some(DraftStage::Picking), Some((view, _))) => {
            let pick = view.pick.saturating_sub(1);
            let size = PACK_SIZE as u32;
            format!("Drafting, pack {}, pick {}", pick / size + 1, pick % size + 1)
        }
        (Some(DraftStage::Built { ready, .. }), _) if ready.iter().all(|r| !r) => "Building decks".into(),
        (Some(DraftStage::Built { .. }), _) => "Before the game".into(),
        (Some(DraftStage::Opening), _) => "Opening packs".into(),
        _ => String::new(),
    }
}

/// `ServerMsg::PutAside` at a table, or on the way back to one: note where it is,
/// and go back to the menu.
pub(crate) fn table_put_aside(world: &mut World, code: String) {
    let lobby = world.resource::<LobbyState>();
    let token = world.resource::<Visit>().seat(lobby).cloned();
    let addr = world.resource::<ResumeInfo>().server_addr.clone();
    let table = lobby.joined.as_ref().map(|(info, me)| {
        let with: Vec<String> = seats(info, *me)
            .into_iter()
            .filter_map(|seat| match seat {
                Seat::Player { name, you: false, .. } => Some(name.to_string()),
                Seat::Held(held) => Some(held.name.clone()),
                _ => None,
            })
            .collect();
        Table { format: MatchFormat::from(info).key(), with, stage: stage_of(lobby) }
    });
    if let (Some(token), Some(addr)) = (token, addr) {
        // We may hear it on our way back from the last game.
        let table = table.or_else(|| world.resource::<Asides>().table(&token)).unwrap_or_else(|| Table {
            format: asides::format_of(world),
            with: asides::players_of(world).unwrap_or_default(),
            stage: String::new(),
        });
        world.resource_mut::<Asides>().keep_table(code, addr, token, table);
    }
    back_to_menu(world);
    leave_match(world, "The table is put aside. Go on with it under Online, whenever everyone has time.".into());
}

/// Whether leaving our table is for good: it doesn't wait for anyone, and isn't put
/// aside again, as it would be if there was nobody but us.
pub(super) fn for_good(lobby: &LobbyState) -> bool {
    lobby.joined.as_ref().is_some_and(|(info, _)| !info.waits && info.players > 1)
}

#[cfg(test)]
mod tests {
    use super::super::screen::tests::lobby;
    use super::*;
    use crabomination::net::{DraftView, HeldSeat, SeriesInfo};

    fn at(info: LobbyInfo, me: usize) -> LobbyState {
        LobbyState { joined: Some((info, me)), ..Default::default() }
    }

    #[test]
    fn the_others_are_asked() {
        let mut info = lobby(&["Ann", "Bob", "Cid"], &[], 3);
        info.draft = Some(DraftStage::Picking);
        let asked = AsideAsked { by: 0, waiting: vec![1, 2] };
        let says = |me: usize| {
            let (text, buttons) = question(&asked, &info, me);
            (text, buttons.len())
        };
        assert_eq!(says(0), ("Put the draft aside? Waiting for Bob and Cid.".into(), 1));
        assert_eq!(says(1), ("Ann would like to put the draft aside, and go on with it another day.".into(), 2));
        assert_eq!(what(&LobbyInfo { format: LobbyFormat::Sealed, ..info.clone() }), "table");
    }

    /// Whoever hosts can go on without the ones who aren't back.
    #[test]
    fn the_table_says_whom_it_waits_for() {
        let mut info = lobby(&["Ann"], &[], 2);
        info.held_seats = vec![HeldSeat { slot: 1, name: "Bob".into() }];
        assert!(away(&info, 0, None).is_none(), "he only dropped");
        (info.waits, info.code) = (true, "K7QF2".into());
        let (text, buttons) = away(&info, 0, None).unwrap();
        let labels = |buttons: &[(&'static str, Look, Press)]| buttons.iter().map(|b| b.0).collect::<Vec<_>>();
        assert_eq!((text.as_str(), labels(&buttons)), ("The table waits for Bob to come back.", vec!["Copy Invite", "Seat a Bot"]));
        let (_, buttons) = away(&info, 0, Some("CQRSC-P2Z7S-K7QF2")).unwrap();
        assert_eq!(labels(&buttons), ["Copied", "Seat a Bot"]);
        info.held_seats.clear();
        assert!(away(&info, 0, None).is_none());
    }

    #[test]
    fn a_table_is_put_aside_where_it_was() {
        let mut info = lobby(&["Ann", "Bob"], &[], 2);
        let link = |protocol| {
            let mut link = ServerLink::default();
            link.version = Some(crabomination::net::Version { protocol, oldest: 0 });
            link
        };
        assert!(!can_rest(&info, &link(13)), "nothing has begun");
        info.draft = Some(DraftStage::Picking);
        assert!(can_rest(&info, &link(13)) && !can_rest(&info, &link(12)));
        let mut drafting = at(info.clone(), 0);
        let view = DraftView { pick: 20, pack: vec![], taking: None, also: None, picks: vec![], waiting: vec![], seconds: None, turns: None };
        drafting.draft = Some((view, std::time::Instant::now()));
        assert_eq!(stage_of(&drafting), "Drafting, pack 2, pick 5");
        let built = |seconds| DraftStage::Built { ready: vec![false; 2], your_deck: String::new(), begun: String::new(), seconds };
        info.draft = Some(built(Some(90)));
        assert!(can_rest(&info, &link(13)));
        assert_eq!(stage_of(&at(info.clone(), 0)), "Building decks");
        info.draft = Some(built(Some(0)));
        assert!(!can_rest(&info, &link(13)), "the game is about to start");
        info.series = Some(SeriesInfo {
            standing: crabomination::series::Standing { wins: [1, 0], played: 1, chooses: 1 },
            first: 0,
            ready: [false; 2],
            your_deck: String::new(),
        });
        assert_eq!(stage_of(&at(info, 1)), "Between games, 0–1");
    }
}
