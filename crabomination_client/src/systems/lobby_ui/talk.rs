//! What the people at a table say to each other, away from the match. On the
//! table's own page the chat is a panel ([`super::screen`]). Over the draft
//! and the deck builder it is a button at the bottom left, the [`Dock`] over
//! it with the same chat, and until that is open each new line for a moment.
//!
//! The table takes its players from one screen to the next when it is time to,
//! so a line that is being typed goes along.

use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform, UiSystems};

use crabomination::net::ClientMsg;

use super::Visit;
use super::screen::{self, ChatField, Seat, seats};
use crate::keybinds::{Action, Keybinds};
use crate::menu::AppState;
use crate::net_plugin::{ChatInbox, LobbyState, NetOutbox, ServerLink};
use crate::systems::reactions::{Muted, REACTIONS, mute_label, stays_up};
use crate::systems::scroll::KeepEnd;
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{
    FieldEntered, FieldFocus, Look, TextField, TypingSet, button, button_with, column, heading, not_typing, row,
    set_text, show, text, with_node,
};

pub(super) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(AppState::Drafting), spawn_dock)
        .add_systems(OnExit(AppState::Drafting), despawn_dock)
        .add_systems(OnEnter(AppState::DeckBuilder), spawn_dock)
        .add_systems(OnExit(AppState::DeckBuilder), despawn_dock)
        .add_systems(
        Update,
        (
            bring_line.before(TypingSet),
            // The key after the fields have read it, or it would be typed too.
            (press, open_by_key.run_if(not_typing), send, keep_line, hear).chain().after(TypingSet),
        )
            .run_if(super::on_a_visit),
    )
    // After the draft has drawn itself anew, with the button in it.
    .add_systems(PostUpdate, (draw_button, place, draw_dock).before(UiSystems::Prepare).run_if(away_from_table));
}

fn away_from_table(state: Res<State<AppState>>) -> bool {
    matches!(state.get(), AppState::Drafting | AppState::DeckBuilder)
}

/// The talk at the table we are at.
#[derive(Default)]
pub(super) struct Talk {
    /// What was said, as (who, what).
    pub(super) said: Vec<(String, String)>,
    /// What is typed, and whether the keyboard is still at it.
    line: String,
    typing: bool,
    /// Whether the dock is open, and what came in while it wasn't.
    open: bool,
    unread: usize,
    /// The latest of that, to be seen until then.
    fresh: Vec<(f64, String, String)>,
    /// How much of `said` a match's log has.
    logged: usize,
}

/// How much of the chat is kept, to scroll back through.
const LINES: usize = 300;
/// How many new lines are shown over the button at once.
const FRESH: usize = 3;

impl Talk {
    fn open(&mut self) {
        self.open = true;
        self.read();
    }

    fn read(&mut self) {
        self.unread = 0;
        self.fresh.clear();
    }

    /// `name` said `text`. `news`: it isn't on the screen already.
    fn hear(&mut self, name: String, text: String, news: bool, now: f64) {
        if news {
            self.unread += 1;
            self.fresh.push((now + stays_up(&text), name.clone(), text.clone()));
            let over = self.fresh.len().saturating_sub(FRESH);
            self.fresh.drain(..over);
        }
        self.said.push((name, text));
        let over = self.said.len().saturating_sub(LINES);
        self.said.drain(..over);
        self.logged = self.logged.saturating_sub(over);
    }

    /// What was said since the last match began.
    pub(super) fn for_the_log(&mut self) -> Vec<(String, String)> {
        let new = self.said[self.logged..].to_vec();
        self.logged = self.said.len();
        new
    }
}

/// The other people at our table, by seat.
fn others(lobby: &LobbyState) -> Vec<(usize, &str)> {
    let Some((info, me)) = &lobby.joined else { return vec![] };
    let person = |(seat, who)| match who {
        Seat::Player { name, you: false, .. } => Some((seat, name)),
        _ => None,
    };
    seats(info, *me).into_iter().enumerate().filter_map(person).collect()
}

// ── Typing, saying and hearing ───────────────────────────────────────────────

/// A new screen's field goes on with the line begun on the last.
fn bring_line(
    mut fields: Query<(Entity, &mut TextField), Added<ChatField>>,
    mut focus: ResMut<FieldFocus>,
    mut visit: ResMut<Visit>,
) {
    for (e, mut field) in &mut fields {
        field.text.clone_from(&visit.talk.line);
        if visit.talk.typing {
            focus.0 = Some(e);
            visit.talk.open();
        }
    }
}

/// Keep what is typed for that, and close the dock with Esc.
fn keep_line(
    keyboard: Res<ButtonInput<KeyCode>>,
    fields: Query<(Entity, &TextField), With<ChatField>>,
    focus: Res<FieldFocus>,
    mut visit: ResMut<Visit>,
) {
    let (Ok((e, field)), talk) = (fields.single(), &mut visit.talk) else { return };
    if talk.line != field.text {
        talk.line.clone_from(&field.text);
    }
    // The field has let go of the keyboard by now.
    if talk.typing && keyboard.just_pressed(KeyCode::Escape) {
        talk.open = false;
    }
    talk.typing = focus.0 == Some(e);
}

/// The key that opens the chat in a match opens this one too.
fn open_by_key(
    keyboard: Res<ButtonInput<KeyCode>>,
    binds: Res<Keybinds>,
    lobby: Res<LobbyState>,
    fields: Query<Entity, With<ChatField>>,
    docks: Query<(), With<Dock>>,
    mut focus: ResMut<FieldFocus>,
    mut visit: ResMut<Visit>,
) {
    if !binds.just_pressed(&keyboard, Action::Chat) {
        return;
    }
    let Ok(field) = fields.single() else { return };
    if docks.is_empty() {
        focus.0 = Some(field);
    } else if in_use(&visit.talk, &lobby) {
        focus.0 = Some(field);
        visit.talk.open();
    }
}

/// What a press in the dock, or on its button, does.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Press {
    OpenOrClose,
    /// The reaction of this number.
    Say(usize),
    /// Mute this seat's player, or hear them again.
    Mute(usize),
}

fn press(
    presses: Query<(Ref<Interaction>, &Press)>,
    fields: Query<Entity, With<ChatField>>,
    mut lobby: ResMut<LobbyState>,
    outbox: Option<Res<NetOutbox>>,
    mut muted: ResMut<Muted>,
    mut focus: ResMut<FieldFocus>,
    mut visit: ResMut<Visit>,
) {
    let Some((_, press)) = presses.iter().find(|(i, _)| i.is_changed() && **i == Interaction::Pressed) else { return };
    match *press {
        Press::OpenOrClose if visit.talk.open => {
            visit.talk.open = false;
            if focus.0.is_some_and(|e| fields.contains(e)) {
                focus.0 = None;
            }
        }
        Press::OpenOrClose => {
            visit.talk.open();
            focus.0 = fields.single().ok();
        }
        Press::Say(i) => {
            if let Some(outbox) = outbox {
                say(REACTIONS[i].into(), &outbox, &mut lobby);
            }
        }
        Press::Mute(seat) => {
            if let Some((_, name)) = others(&lobby).into_iter().find(|(s, _)| *s == seat) {
                muted.toggle(seat, name);
            }
        }
    }
}

fn say(text: String, outbox: &NetOutbox, lobby: &mut ResMut<LobbyState>) {
    // As with anything else we do, what went wrong before is no longer news.
    if lobby.last_error.is_some() {
        lobby.last_error = None;
    }
    outbox.submit_msg(ClientMsg::Chat { text });
}

/// Enter says it, and stays for the next line; with nothing typed, we are done.
fn send(
    mut entered: MessageReader<FieldEntered>,
    mut fields: Query<&mut TextField, With<ChatField>>,
    mut focus: ResMut<FieldFocus>,
    mut lobby: ResMut<LobbyState>,
    mut visit: ResMut<Visit>,
    outbox: Option<Res<NetOutbox>>,
) {
    for FieldEntered(field) in entered.read() {
        let (Ok(mut line), Some(outbox)) = (fields.get_mut(*field), &outbox) else { continue };
        let text = std::mem::take(&mut line.text).trim().to_string();
        if text.is_empty() {
            visit.talk.open = false;
        } else {
            say(text, outbox, &mut lobby);
            focus.0 = Some(*field);
        }
    }
}

pub(super) fn hear(
    mut inbox: ResMut<ChatInbox>,
    mut visit: ResMut<Visit>,
    muted: Res<Muted>,
    lobby: Res<LobbyState>,
    state: Res<State<AppState>>,
    time: Res<Time>,
) {
    let now = time.elapsed_secs_f64();
    let at_table = *state.get() == AppState::Lobby;
    let talk = &mut visit.talk;
    if at_table && talk.unread > 0 {
        talk.read();
    }
    talk.fresh.retain(|(until, ..)| *until > now);
    if inbox.0.is_empty() {
        return;
    }
    let us = lobby.joined.as_ref().map(|(_, me)| *me);
    for (seat, name, text) in inbox.0.drain(..).filter(|(seat, name, _)| !muted.is(*seat, name)) {
        let news = !at_table && !talk.open && us != Some(seat);
        talk.hear(name, text, news, now);
    }
}

// ── The dock ─────────────────────────────────────────────────────────────────

/// Over the whole window, and out of the pointer's way but for the chat in it.
#[derive(Component)]
struct Dock;

/// What is in it, with what it shows written out, which is what tells whether
/// that has changed.
#[derive(Component)]
struct Part(Shows, String);

#[derive(Clone, Copy, PartialEq)]
enum Shows {
    /// The chat, when it is open.
    Panel,
    /// The new lines, when it isn't.
    Fresh,
    Said,
    Mutes,
}

#[derive(Component)]
struct DockButton;
#[derive(Component)]
struct DockLabel;

const DOCK_W: f32 = 348.0;

/// The way into the chat, for the bottom of a screen. It isn't there while
/// there is nobody to talk to.
pub(crate) fn chat_button(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    let button = button_with(p, f, "Chat", Look::Plain, (Press::OpenOrClose, DockButton), DockLabel);
    with_node(button, |mut n| {
        n.padding = UiRect::axes(Val::Px(11.0), Val::Px(4.0));
        // So that what is next to it stays put when there is news.
        n.min_width = Val::Px(100.0);
        n.display = Display::None;
    });
}

fn spawn_dock(mut commands: Commands, fonts: Res<UiFonts>, lobby: Res<LobbyState>, link: Res<ServerLink>) {
    if !link.remote || lobby.joined.is_none() {
        return;
    }
    let f = &*fonts;
    let window = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        justify_content: JustifyContent::FlexEnd,
        align_items: AlignItems::FlexStart,
        padding: UiRect { left: Val::Px(14.0), bottom: Val::Px(56.0), ..default() },
        ..column(6.0)
    };
    let part = |shows: Shows| Part(shows, String::new());
    commands.spawn((window, Dock, Pickable::IGNORE, GlobalZIndex(theme::layer::MODAL - 1))).with_children(|p| {
        let lines = Node { max_width: Val::Px(DOCK_W), align_items: AlignItems::FlexStart, ..column(5.0) };
        p.spawn((lines, part(Shows::Fresh), Pickable::IGNORE));
        let mut panel = crate::ui_kit::panel(p, f, "", |p| {
            p.spawn(row(6.0)).with_children(|r| {
                r.spawn(heading(f, "Chat", 16.0));
                let mutes = Node {
                    flex_grow: 1.0,
                    flex_basis: Val::Px(0.0),
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::FlexEnd,
                    ..row(4.0)
                };
                r.spawn((mutes, part(Shows::Mutes)));
                button(r, f, "Close", Look::Faint, Press::OpenOrClose);
            });
            // As high as it takes, as there are cards behind it.
            let lines = Node { max_height: Val::Px(170.0), overflow: Overflow::scroll_y(), ..column(4.0) };
            p.spawn((lines, part(Shows::Said), KeepEnd::default()));
            p.spawn(row(0.0)).with_children(|r| screen::chat_field(r, f));
            p.spawn(Node { flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(5.0), ..row(5.0) }).with_children(|r| {
                for (i, words) in REACTIONS.iter().enumerate() {
                    let mut chip = button(r, f, *words, Look::Faint, Press::Say(i));
                    chip.insert((BackgroundColor(theme::FIELD_BG), HoverTint::new(theme::FIELD_BG)));
                    with_node(chip, |mut n| n.padding = UiRect::axes(Val::Px(8.0), Val::Px(4.0)));
                }
            });
        });
        panel.insert((part(Shows::Panel), BackgroundColor(over_cards())));
        with_node(panel, |mut n| {
            n.width = Val::Px(DOCK_W);
            n.padding = UiRect::all(Val::Px(12.0));
            n.row_gap = Val::Px(8.0);
            n.display = Display::None;
        });
    });
}

/// A panel that the cards behind it don't show through.
fn over_cards() -> Color {
    theme::panel_bg().with_alpha(1.0)
}

fn despawn_dock(mut commands: Commands, docks: Query<Entity, With<Dock>>) {
    docks.iter().for_each(|e| commands.entity(e).despawn());
}

/// Whether there is anyone to talk to, or was.
fn in_use(talk: &Talk, lobby: &LobbyState) -> bool {
    !talk.said.is_empty() || !others(lobby).is_empty()
}

fn draw_button(
    visit: Res<Visit>,
    lobby: Res<LobbyState>,
    state: Res<State<AppState>>,
    binds: Res<Keybinds>,
    docks: Query<(), With<Dock>>,
    mut buttons: Query<&mut Node, With<DockButton>>,
    mut labels: Query<(&mut Text, &mut TextColor), With<DockLabel>>,
) {
    let there = !docks.is_empty() && in_use(&visit.talk, &lobby);
    for mut node in &mut buttons {
        show(&mut node, there);
    }
    for (mut text, mut color) in &mut labels {
        let (label, tint) = match visit.talk.unread {
            // In the deck builder the keys find cards.
            0 if *state.get() == AppState::DeckBuilder => ("Chat".into(), theme::TEXT_PRIMARY),
            0 => (format!("Chat ({})", binds.label(Action::Chat)), theme::TEXT_PRIMARY),
            n => (format!("Chat: {n} new"), theme::ACCENT_GOLD),
        };
        set_text(&mut text, label);
        color.set_if_neq(TextColor(tint));
    }
}

/// Keep the dock right over its button, wherever its screen has that.
fn place(
    mut docks: Query<(&mut Node, &ComputedNode), With<Dock>>,
    buttons: Query<(&ComputedNode, &UiGlobalTransform), With<DockButton>>,
) {
    let (Ok((mut dock, window)), Ok((button, at))) = (docks.single_mut(), buttons.single()) else { return };
    // The draft's is a new one with each pick, and not laid out yet.
    if window.is_empty() || button.is_empty() {
        return;
    }
    let corner = at.translation - button.size / 2.0;
    let left = Val::Px((corner.x * window.inverse_scale_factor).round());
    let bottom = Val::Px(((window.size.y - corner.y) * window.inverse_scale_factor).round() + 8.0);
    if (dock.padding.left, dock.padding.bottom) != (left, bottom) {
        (dock.padding.left, dock.padding.bottom) = (left, bottom);
    }
}

fn draw_dock(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    visit: Res<Visit>,
    lobby: Res<LobbyState>,
    muted: Res<Muted>,
    mut parts: Query<(Entity, &mut Part, &mut Node)>,
) {
    let (f, talk) = (&*fonts, &visit.talk);
    let open = talk.open && in_use(talk, &lobby);
    for (e, mut part, mut node) in &mut parts {
        let what = part.0;
        let mut fill = |shows: String, fill: &dyn Fn(&mut ChildSpawnerCommands)| {
            if part.1 != shows {
                part.1 = shows;
                commands.entity(e).despawn_related::<Children>().with_children(|p| fill(p));
            }
        };
        match what {
            Shows::Panel => show(&mut node, open),
            Shows::Fresh => {
                show(&mut node, !open);
                fill(format!("{:?}", talk.fresh), &|p| {
                    for (_, name, line) in &talk.fresh {
                        fresh_line(p, f, name, line);
                    }
                });
            }
            Shows::Said => fill(format!("said {:?}", talk.said), &|p| screen::chat(p, f, &talk.said)),
            Shows::Mutes => {
                let people: Vec<_> =
                    others(&lobby).into_iter().map(|(seat, name)| (seat, name, muted.is(seat, name))).collect();
                fill(format!("{people:?}"), &|p| {
                    for (seat, name, is) in &people {
                        button(p, f, format!("{} {name}", mute_label(*is)), Look::Faint, Press::Mute(*seat));
                    }
                });
            }
        }
    }
}

fn fresh_line(p: &mut ChildSpawnerCommands, f: &UiFonts, name: &str, line: &str) {
    let look = Node {
        padding: UiRect::axes(Val::Px(11.0), Val::Px(6.0)),
        border: UiRect::all(Val::Px(1.0)),
        border_radius: BorderRadius::all(Val::Px(12.0)),
        ..default()
    };
    let colors = (BackgroundColor(over_cards()), BorderColor::all(theme::ACCENT_GOLD));
    p.spawn((look, colors, Pickable::IGNORE)).with_children(|p| {
        p.spawn(text(f, format!("{name}: "), 14.0, theme::ACCENT_GOLD))
            .with_child((TextSpan::new(line), f.tf(14.0), TextColor(theme::TEXT_PRIMARY)));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::ButtonState;
    use bevy::input::keyboard::{Key, KeyboardInput};
    use crabomination::net::LobbyInfo;
    use std::sync::mpsc::Receiver;

    /// At the draft's screen, without the draft: us in the first seat, Bob in
    /// the second, a bot in the third.
    fn drafting(names: &[&str]) -> (App, Receiver<ClientMsg>) {
        let table = serde_json::json!({
            "id": 1, "name": "", "format": "Cube", "players": names.len(), "capacity": 3, "member_names": names,
            "bot_seats": [{ "slot": 2, "kind": crabomination::net::BotKind::default() }],
        });
        let table: LobbyInfo = serde_json::from_value(table).unwrap();
        let (tx, sent) = std::sync::mpsc::channel();
        let mut link = ServerLink::default();
        link.remote = true;
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .insert_state(AppState::Drafting)
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Touches>()
            .init_resource::<Time>()
            .init_resource::<UiFonts>()
            .init_resource::<Keybinds>()
            .init_resource::<ChatInbox>()
            .init_resource::<Muted>()
            .init_resource::<Visit>()
            .insert_resource(link)
            .insert_resource(LobbyState { joined: Some((table, 0)), ..default() })
            .insert_resource(NetOutbox::new(tx))
            .add_message::<KeyboardInput>()
            .add_plugins((crate::ui_kit::UiKitPlugin, plugin));
        app.update();
        (app, sent)
    }

    fn key(app: &mut App, key_code: KeyCode, logical_key: Key) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
        keys.press(key_code);
        let (state, window) = (ButtonState::Pressed, Entity::PLACEHOLDER);
        app.world_mut().write_message(KeyboardInput { key_code, logical_key, state, text: None, repeat: false, window });
        app.update();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().reset_all();
    }

    fn letters(app: &mut App, words: &str) {
        words.chars().for_each(|c| key(app, KeyCode::KeyT, Key::Character(c.to_string().into())));
    }

    fn go(app: &mut App, to: AppState) {
        app.world_mut().resource_mut::<NextState<AppState>>().set(to);
        app.update();
    }

    fn hears(app: &mut App, seat: usize, name: &str, text: &str) {
        app.world_mut().resource_mut::<ChatInbox>().0.push((seat, name.into(), text.into()));
        app.update();
    }

    fn talk(app: &App) -> &Talk {
        &app.world().resource::<Visit>().talk
    }

    /// The text in the chat's field, if the keyboard goes to it.
    fn typing(app: &mut App) -> Option<String> {
        let at = app.world().resource::<FieldFocus>().0?;
        let mut fields = app.world_mut().query_filtered::<&TextField, With<ChatField>>();
        fields.get(app.world(), at).ok().map(|field| field.text.clone())
    }

    /// The label of the button, if it is there.
    fn button_says(app: &mut App) -> Option<String> {
        let at = app.world().resource::<State<AppState>>().get().clone();
        let fonts = UiFonts::default();
        // The draft puts up another with each pick.
        let mut old = app.world_mut().query_filtered::<Entity, With<DockButton>>();
        for e in old.iter(app.world()).collect::<Vec<_>>() {
            app.world_mut().despawn(e);
        }
        app.world_mut().commands().spawn(DespawnOnExit(at)).with_children(|p| chat_button(p, &fonts));
        app.update();
        let shown = app.world_mut().query_filtered::<&Node, With<DockButton>>().single(app.world()).unwrap().display;
        let label = app.world_mut().query_filtered::<&Text, With<DockLabel>>().single(app.world()).unwrap().0.clone();
        (shown == Display::Flex).then_some(label)
    }

    /// The last pick is made in the middle of a sentence, and the rest of it
    /// isn't a search for cards in the deck builder.
    #[test]
    fn a_match_logs_what_was_said_before_it_once() {
        let mut talk = Talk::default();
        let line = |who: &str, what: &str| (who.to_string(), what.to_string());
        talk.hear("Ann".into(), "hi".into(), false, 0.0);
        assert_eq!(talk.for_the_log(), vec![line("Ann", "hi")]);
        talk.hear("Bob".into(), "again?".into(), false, 0.0);
        assert_eq!(talk.for_the_log(), vec![line("Bob", "again?")]);
        for i in 0..LINES {
            talk.hear("Ann".into(), i.to_string(), false, 0.0);
        }
        assert_eq!(talk.for_the_log().len(), LINES);
        assert!(talk.for_the_log().is_empty());
    }

    #[test]
    fn a_line_goes_along_to_the_next_screen() {
        let (mut app, sent) = drafting(&["Ann", "Bob"]);
        key(&mut app, KeyCode::KeyT, Key::Character("t".into()));
        assert_eq!(typing(&mut app).as_deref(), Some(""), "the key isn't typed too");
        assert!(talk(&app).open);
        letters(&mut app, "good");
        go(&mut app, AppState::DeckBuilder);
        assert_eq!(typing(&mut app).as_deref(), Some("good"));
        assert!(talk(&app).open);
        key(&mut app, KeyCode::Space, Key::Space);
        letters(&mut app, "luck");
        key(&mut app, KeyCode::Enter, Key::Enter);
        assert!(matches!(&sent.try_iter().collect::<Vec<_>>()[..], [ClientMsg::Chat { text }] if text == "good luck"));
        assert_eq!(typing(&mut app).as_deref(), Some(""), "for the next line");
        key(&mut app, KeyCode::Enter, Key::Enter);
        assert!(!talk(&app).open && typing(&mut app).is_none() && sent.try_recv().is_err());

        // Esc leaves a line for later.
        key(&mut app, KeyCode::KeyT, Key::Character("t".into()));
        letters(&mut app, "brb");
        key(&mut app, KeyCode::Escape, Key::Escape);
        assert!(!talk(&app).open && typing(&mut app).is_none());
        go(&mut app, AppState::Drafting);
        assert!(!talk(&app).open && typing(&mut app).is_none());
        key(&mut app, KeyCode::KeyT, Key::Character("t".into()));
        assert_eq!(typing(&mut app).as_deref(), Some("brb"));
    }

    /// While the chat is closed, its button counts what the others say.
    #[test]
    fn news_is_what_you_have_not_seen() {
        let (mut app, sent) = drafting(&["Ann", "Bob"]);
        assert_eq!(button_says(&mut app).as_deref(), Some("Chat (T)"));
        hears(&mut app, 1, "Bob", "Nice pack!");
        hears(&mut app, 0, "Ann", "Mine too.");
        assert_eq!((talk(&app).said.len(), talk(&app).unread, talk(&app).fresh.len()), (2, 1, 1));
        assert_eq!(button_says(&mut app).as_deref(), Some("Chat: 1 new"));
        // A line is up for a while, and counted until it is read.
        for _ in 0..FRESH + 1 {
            hears(&mut app, 1, "Bob", "Hello?");
        }
        assert_eq!(talk(&app).fresh.len(), FRESH);
        app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_secs(10));
        app.update();
        assert_eq!((talk(&app).fresh.len(), talk(&app).unread), (0, FRESH + 2));

        let press = |app: &mut App, press: Press| {
            let e = app.world_mut().spawn((Interaction::Pressed, press)).id();
            app.update();
            app.world_mut().despawn(e);
        };
        press(&mut app, Press::OpenOrClose);
        assert!(talk(&app).open && typing(&mut app).is_some());
        hears(&mut app, 1, "Bob", "There you are.");
        assert_eq!((talk(&app).unread, talk(&app).fresh.len()), (0, 0));
        press(&mut app, Press::Say(2));
        assert!(matches!(&sent.try_iter().collect::<Vec<_>>()[..], [ClientMsg::Chat { text }] if text == "Nice!"));
        press(&mut app, Press::OpenOrClose);
        press(&mut app, Press::Mute(1));
        let said = talk(&app).said.len();
        hears(&mut app, 1, "Bob", "Psst!");
        assert_eq!((talk(&app).said.len(), talk(&app).unread), (said, 0));
        press(&mut app, Press::Mute(1));

        // The table's page has the chat on it.
        hears(&mut app, 1, "Bob", "Ready?");
        go(&mut app, AppState::DeckBuilder);
        assert_eq!(button_says(&mut app).as_deref(), Some("Chat: 1 new"));
        go(&mut app, AppState::Lobby);
        hears(&mut app, 1, "Bob", "I am.");
        go(&mut app, AppState::DeckBuilder);
        assert_eq!(button_says(&mut app).as_deref(), Some("Chat"), "typing finds cards there");
    }

    #[test]
    fn there_is_no_chat_with_bots() {
        let (mut app, _sent) = drafting(&["Ann"]);
        assert_eq!(button_says(&mut app), None);
        key(&mut app, KeyCode::KeyT, Key::Character("t".into()));
        assert!(!talk(&app).open && typing(&mut app).is_none());
        // Who was there may still have said something.
        hears(&mut app, 1, "Bob", "Have to go, sorry!");
        assert_eq!(button_says(&mut app).as_deref(), Some("Chat: 1 new"));
    }
}
