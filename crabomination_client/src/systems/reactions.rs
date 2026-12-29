//! Saying something without typing it: the reactions, one key or click each
//! (`Y`, or React in the corner), and who you'd rather not hear.
//!
//! A reaction is a chat line like any other ([`ClientMsg::Chat`]), so an older
//! client reads it in its log. Here whatever a player says also shows in a
//! bubble over their deck for a few seconds: over the table, and over the end
//! screen, where the server lets the players talk on for a while
//! (`server::talk`).
//!
//! Muting is this client's own doing: the muted player isn't told.

use bevy::prelude::*;
use crate::card::Table;
use crabomination::net::{ClientMsg, ClientView, SPECTATOR_SEAT};

use crate::keybinds::{Action, Keybinds, key_text};
use crate::net_plugin::{CurrentView, MatchEnded, NetOutbox, ServerLink};
use crate::systems::chat::ChatInputState;
use crate::systems::esc::{EscFocus, EscSurface};
use crate::systems::game_ui::InGameRoot;
use crate::systems::game_ui::table_awareness::{seat_color, seat_label};
use crate::systems::input_guard::TextInputGuard;
use crate::systems::watching::is_watching;
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::{Button, Interaction};

/// What there is to say, on the keys 1 to 8.
pub const REACTIONS: [&str; 8] =
    ["Hello!", "Good luck!", "Nice!", "Thinking…", "Oops!", "Thanks!", "Wow!", "Good game!"];

const DIGITS: [KeyCode; REACTIONS.len()] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
];

// ── Muting ───────────────────────────────────────────────────────────────────

/// The players whose chat isn't shown, until we are back in the menu. By seat
/// and name: a table keeps both from one game to the next, and at one full of
/// people called "Player" the name alone would mute them all.
#[derive(Resource, Default, Debug)]
pub struct Muted(Vec<(usize, String)>);

impl Muted {
    pub fn is(&self, seat: usize, name: &str) -> bool {
        self.0.iter().any(|(s, n)| *s == seat && n == name)
    }

    pub fn toggle(&mut self, seat: usize, name: &str) {
        if self.is(seat, name) {
            self.0.retain(|(s, n)| *s != seat || n != name);
        } else {
            self.0.push((seat, name.to_string()));
        }
    }
}

pub fn hear_everyone_again(mut muted: ResMut<Muted>) {
    muted.0.clear();
}

/// The button's label for a player who `is` muted, or not.
pub fn mute_label(is: bool) -> &'static str {
    if is { "Unmute" } else { "Mute" }
}

// ── The corner and its menu ──────────────────────────────────────────────────

/// Whether the reactions are open.
#[derive(Resource, Default)]
pub struct ReactionMenu {
    pub open: bool,
    /// It was open when this frame began.
    began_open: bool,
}

impl ReactionMenu {
    /// Whether this frame's keys are the menu's. A key that closes it is too:
    /// `2` said "Good luck!" and turned the camera to the second player.
    pub fn has_keys(&self) -> bool {
        self.open || self.began_open
    }
}

pub fn hold_the_keys(mut menu: ResMut<ReactionMenu>) {
    if menu.began_open != menu.open {
        menu.began_open = menu.open;
    }
}

/// What we can do about the others at the table.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Corner {
    /// There is someone to listen to, or not to.
    people: bool,
    /// They hear us too. Someone watching wasn't, by a server of before
    /// protocol 12.
    talk: bool,
    /// Someone to make a deal with, a bot too.
    deals: bool,
}

/// The people at the table besides us.
fn others<'a>(cv: &'a ClientView, link: &ServerLink) -> impl Iterator<Item = &'a crabomination::net::PlayerView> {
    let people = (0..cv.players.len()).filter(|&seat| seat != cv.your_seat && link.has_player(seat)).collect::<Vec<_>>();
    cv.players.iter().filter(move |p| people.contains(&p.seat))
}

/// Who is watching, without us.
fn watchers<'a>(cv: &ClientView, link: &'a ServerLink, me: &str) -> impl Iterator<Item = &'a String> {
    let us = is_watching(cv).then(|| link.watchers.iter().position(|name| name == me)).flatten();
    link.watchers.iter().enumerate().filter(move |(i, _)| Some(*i) != us).map(|(_, name)| name)
}

fn corner(view: &CurrentView, link: &ServerLink, me: &str) -> Option<Corner> {
    let cv = view.0.as_ref().filter(|cv| !cv.read_only && !link.lost)?;
    let people = link.remote && (others(cv, link).next().is_some() || watchers(cv, link, me).next().is_some());
    let talk = people && (!is_watching(cv) || link.speaks(12));
    let corner = Corner { people, talk, deals: !crate::systems::deals::partners(cv, link).is_empty() };
    (corner != Corner::default()).then_some(corner)
}

/// The line that says who is watching.
fn watched_by(names: &[&String]) -> Option<String> {
    match names {
        [] => None,
        [one] => Some(format!("👁 {} is watching", crate::systems::game_ui::table_awareness::short_name(one))),
        many => Some(format!("👁 {} are watching", many.len())),
    }
}

/// The two buttons in the corner.
#[derive(Component)]
pub struct TalkCorner;

/// The open menu.
#[derive(Component)]
pub struct ReactionPanel;

/// What a press does.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum Press {
    Chat,
    OpenOrClose,
    /// The reaction of this number.
    Say(usize),
    /// Mute this seat's player, or hear them again.
    Mute(usize),
    /// The same for the one with this number among those who watch.
    MuteWatcher(usize),
    /// The menu between its buttons: nothing.
    Panel,
}

/// Chat and React in the corner, while there is someone to talk to, Deal while
/// there is someone to make one with, and who is watching. The last of the
/// control column, under the turn buttons; over the end screen, once that is up.
pub fn sync_talk_corner(
    mut commands: Commands,
    view: Res<CurrentView>,
    link: Res<ServerLink>,
    ended: Res<MatchEnded>,
    fonts: Res<UiFonts>,
    existing: Query<Entity, With<TalkCorner>>,
    column: Query<Entity, With<crate::systems::game_ui::ControlColumn>>,
    gameplay: Res<crate::config::GameplayConfig>,
    mut shown: Local<Option<(Corner, bool, Vec<String>)>>,
) {
    let over = ended.0.is_some() || view.0.as_ref().is_some_and(|cv| cv.game_over.is_some());
    let me = &gameplay.player_name;
    let want = corner(&view, &link, me).zip(view.0.as_ref()).map(|(corner, cv)| {
        (corner, over, watchers(cv, &link, me).cloned().collect::<Vec<_>>())
    });
    if want == *shown && existing.is_empty() == want.is_none() {
        return;
    }
    shown.clone_from(&want);
    existing.iter().for_each(|e| commands.entity(e).despawn());
    let Some((corner, over, watching)) = want else { return };
    let row = Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), ..default() };
    let mut corner_row = commands.spawn((row, TalkCorner, Pickable::IGNORE));
    if over {
        corner_row.insert(GlobalZIndex(theme::layer::BANNER));
    }
    if let Ok(column) = column.single() {
        corner_row.insert(ChildOf(column));
    }
    corner_row.with_children(|column| {
        if let Some(line) = watched_by(&watching.iter().collect::<Vec<_>>()) {
            // A button for its tip only.
            let tip = crate::systems::hover_tip::HoverTip::new(watching.join(", "));
            let node = Node { padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)), ..default() };
            column.spawn((Button, tip, node, BackgroundColor(theme::hud_bg()))).with_child((
                Text::new(line),
                fonts.tf(12.5),
                TextColor(theme::TEXT_INFO),
                Pickable::IGNORE,
            ));
        }
        column.spawn(Node { column_gap: Val::Px(6.0), ..default() }).with_children(|row| {
        let mut button = |press: Option<Press>, action: Action, words: &'static str| {
            let node = Node { flex_grow: 1.0, ..crate::systems::game_ui::action_node(26.0) };
            let bg = theme::BUTTON_NEUTRAL_BG;
            let mut button = row.spawn((Button, node, BackgroundColor(bg), HoverTint::new(bg)));
            button.with_child((key_text(action, words), fonts.tf(13.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE));
            match press {
                Some(press) => button.insert(press),
                None => button.insert(crate::systems::deals::Press::OpenOrClose),
            };
        };
        if corner.talk {
            button(Some(Press::Chat), Action::Chat, "Chat ({})");
        }
        if corner.people {
            button(Some(Press::OpenOrClose), Action::React, if corner.talk { "React ({})" } else { "Mute ({})" });
        }
        if corner.deals && !over {
            button(None, Action::Deal, "Deal ({})");
        }
        });
    });
}

/// Open and close the menu, and do what is picked in it. A reaction closes it;
/// so does a click anywhere else, as it has the keyboard while it is open.
#[allow(clippy::too_many_arguments)]
pub fn use_reaction_menu(
    keyboard: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    binds: Res<Keybinds>,
    text_input: TextInputGuard,
    esc: Res<EscFocus>,
    view: Res<CurrentView>,
    link: Res<ServerLink>,
    outbox: Option<Res<NetOutbox>>,
    presses: Query<(Ref<Interaction>, &Press)>,
    gameplay: Option<Res<crate::config::GameplayConfig>>,
    mut menu: ResMut<ReactionMenu>,
    mut muted: ResMut<Muted>,
) {
    let mut open = menu.open;
    let me = gameplay.as_ref().map_or("", |g| g.player_name.as_str());
    match corner(&view, &link, me).filter(|c| c.people) {
        Some(corner) if !text_input.typing() => {
            let press = presses.iter().find(|(i, _)| i.is_changed() && **i == Interaction::Pressed).map(|(_, press)| *press);
            let clicked = mouse.just_pressed(MouseButton::Left) || touches.any_just_pressed();
            let digit = DIGITS.iter().position(|key| open && keyboard.just_pressed(*key)).map(Press::Say);
            if press == Some(Press::OpenOrClose) || binds.just_pressed(&keyboard, Action::React) {
                open = !open;
            } else if esc.owns(EscSurface::Reactions) || (clicked && press.is_none()) {
                open = false;
            }
            match press.or(digit) {
                Some(Press::Say(i)) if corner.talk => {
                    if let Some(outbox) = outbox {
                        outbox.submit_msg(ClientMsg::Chat { text: REACTIONS[i].into() });
                    }
                    open = false;
                }
                Some(Press::Mute(seat)) => {
                    if let Some(p) = view.0.as_ref().and_then(|cv| cv.players.get(seat)) {
                        muted.toggle(seat, &p.name);
                    }
                }
                Some(Press::MuteWatcher(i)) => {
                    if let Some(name) = link.watchers.get(i) {
                        muted.toggle(SPECTATOR_SEAT, name);
                    }
                }
                _ => {}
            }
        }
        // Nobody is left to talk to, or the chat has the keyboard.
        _ => open = false,
    }
    if menu.open != open {
        menu.open = open;
    }
}

/// The menu over the corner: the reactions with their keys, and the others.
#[allow(clippy::type_complexity)]
pub fn sync_reaction_panel(
    mut commands: Commands,
    menu: Res<ReactionMenu>,
    view: Res<CurrentView>,
    link: Res<ServerLink>,
    muted: Res<Muted>,
    fonts: Res<UiFonts>,
    gameplay: Res<crate::config::GameplayConfig>,
    existing: Query<Entity, With<ReactionPanel>>,
    mut shown: Local<Option<(Corner, Vec<(Press, String, bool)>)>>,
) {
    let me = &gameplay.player_name;
    let want = corner(&view, &link, me).filter(|c| menu.open && c.people).zip(view.0.as_ref()).map(|(corner, cv)| {
        let row = |p: &crabomination::net::PlayerView| {
            (Press::Mute(p.seat), seat_label(&cv.players, cv.your_seat, p.seat), muted.is(p.seat, &p.name))
        };
        let mut rows: Vec<_> = others(cv, &link).map(row).collect();
        let watching: Vec<&String> = watchers(cv, &link, me).collect();
        for (i, name) in link.watchers.iter().enumerate().filter(|(_, name)| watching.iter().any(|w| std::ptr::eq(*w, *name))) {
            let label = format!("{} (watching)", crate::systems::game_ui::table_awareness::short_name(name));
            rows.push((Press::MuteWatcher(i), label, muted.is(SPECTATOR_SEAT, name)));
        }
        (corner, rows)
    });
    if want == *shown && existing.is_empty() == want.is_none() {
        return;
    }
    existing.iter().for_each(|e| commands.entity(e).despawn());
    if let Some((corner, others)) = &want {
        let panel = Node {
            position_type: PositionType::Absolute,
            // Beside the control column.
            bottom: Val::Px(10.0),
            right: Val::Px(crate::systems::game_ui::COLUMN_WIDTH + 18.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(5.0),
            padding: UiRect::all(Val::Px(8.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        };
        // A button itself, so that a click between the others isn't one
        // anywhere else.
        let root = (ReactionPanel, Button, Press::Panel, InGameRoot, GlobalZIndex(theme::layer::CHAT));
        let look = (BackgroundColor(theme::panel_bg()), BorderColor::all(theme::BUTTON_NEUTRAL_BG));
        commands.spawn((panel, root, look)).with_children(|p| {
            if corner.talk {
                for pair in [0, 2, 4, 6] {
                    p.spawn(Node { column_gap: Val::Px(5.0), ..default() }).with_children(|r| {
                        for i in [pair, pair + 1] {
                            menu_button(r, &fonts, Press::Say(i), &format!("{}  {}", i + 1, REACTIONS[i]), Val::Px(142.0));
                        }
                    });
                }
            }
            for (press, name, is_muted) in others {
                let ink = if let Press::Mute(seat) = press { seat_color(*seat) } else { theme::text_body() };
                let row = Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), ..default() };
                p.spawn(row).with_children(|r| {
                    r.spawn((
                        Text::new(name),
                        fonts.tf(14.0),
                        TextColor(ink),
                        Node { flex_grow: 1.0, ..default() },
                        Pickable::IGNORE,
                    ));
                    menu_button(r, &fonts, *press, mute_label(*is_muted), Val::Px(70.0));
                });
            }
        });
    }
    *shown = want;
}

fn menu_button(parent: &mut ChildSpawnerCommands, fonts: &UiFonts, press: Press, label: &str, min_width: Val) {
    let node = Node {
        min_width,
        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
        ..default()
    };
    let bg = theme::BUTTON_NEUTRAL_BG;
    parent.spawn((Button, press, node, BackgroundColor(bg), HoverTint::new(bg))).with_child((
        Text::new(label),
        fonts.tf(14.0),
        TextColor(theme::TEXT_PRIMARY),
        TextLayout::no_wrap(),
        Pickable::IGNORE,
    ));
}

/// The Chat button: the same as its key.
pub fn chat_button(presses: Query<(&Interaction, &Press), Changed<Interaction>>, mut chat: ResMut<ChatInputState>) {
    if !chat.open && presses.iter().any(|(i, press)| *i == Interaction::Pressed && *press == Press::Chat) {
        chat.open = true;
        chat.buffer.clear();
    }
}

// ── Bubbles ──────────────────────────────────────────────────────────────────

/// How long a line stays up: this, and a moment more for each letter.
const SHOW_SECS: f64 = 3.5;
const PER_LETTER: f64 = 0.04;
/// What fits; the log has the rest.
const BUBBLE_LETTERS: usize = 90;
const BUBBLE_WIDTH: f32 = 230.0;

/// How long `text` is there to be read.
pub fn stays_up(text: &str) -> f64 {
    SHOW_SECS + PER_LETTER * text.chars().count().min(BUBBLE_LETTERS) as f64
}

/// The latest line of each seat, while it is up.
#[derive(Resource, Default)]
pub struct Bubbles {
    up: Vec<Bubble>,
    /// How many there have been.
    count: u64,
}

struct Bubble {
    seat: usize,
    text: String,
    until: f64,
    number: u64,
}

impl Bubbles {
    /// `seat` said `text`, at `now`.
    pub fn say(&mut self, seat: usize, text: &str, now: f64) {
        self.up.retain(|b| b.seat != seat);
        let until = now + stays_up(text);
        let letters = text.chars().count();
        let text = match letters {
            0..=BUBBLE_LETTERS => text.to_string(),
            _ => format!("{}…", text.chars().take(BUBBLE_LETTERS - 1).collect::<String>().trim_end()),
        };
        self.count += 1;
        self.up.push(Bubble { seat, text, until, number: self.count });
    }
}

#[derive(Component)]
pub struct BubbleNode(u64);

/// Put each line over its player's deck, and take it down in time.
#[allow(clippy::too_many_arguments)]
pub fn sync_bubbles(
    mut commands: Commands,
    time: Res<Time>,
    view: Res<CurrentView>,
    fonts: Res<UiFonts>,
    camera: Query<(&Camera, &GlobalTransform), With<crate::MainCamera>>,
    ui_scale: Res<UiScale>,
    mut bubbles: ResMut<Bubbles>,
    mut nodes: Query<(Entity, &BubbleNode, &mut Node)>,
) {
    if bubbles.up.is_empty() && nodes.is_empty() {
        return;
    }
    let now = time.elapsed_secs_f64();
    bubbles.up.retain(|b| b.until > now);
    let at = |seat: usize| -> Option<Vec2> {
        let (cv, (camera, eye)) = (view.0.as_ref()?, camera.single().ok()?);
        let p = cv.players.get(seat)?;
        let deck = crate::card::layout::deck_position(seat, Table::of(cv));
        let top = deck + Vec3::Y * crate::card::pile_height(p.library.size);
        let window = camera.logical_viewport_size()? / ui_scale.0;
        let over = theme::project_to_ui(camera, eye, &ui_scale, top)? - Vec2::Y * 18.0;
        let edge = BUBBLE_WIDTH / 2.0 + 8.0;
        Some(Vec2::new(over.x.clamp(edge, (window.x - edge).max(edge)), over.y.clamp(80.0, window.y.max(80.0))))
    };
    for (e, node, mut place) in &mut nodes {
        match bubbles.up.iter().find(|b| b.number == node.0) {
            Some(b) => theme::place_overlay(&mut place, at(b.seat)),
            None => commands.entity(e).despawn(),
        }
    }
    let Some(cv) = &view.0 else { return };
    for b in &bubbles.up {
        if nodes.iter().any(|(_, node, _)| node.0 == b.number) {
            continue;
        }
        let Some(at) = at(b.seat) else { continue };
        let place = Node {
            position_type: PositionType::Absolute,
            left: Val::Px(at.x),
            top: Val::Px(at.y),
            flex_direction: FlexDirection::Column,
            max_width: Val::Px(BUBBLE_WIDTH),
            padding: UiRect::axes(Val::Px(11.0), Val::Px(6.0)),
            border: UiRect::all(Val::Px(2.0)),
            border_radius: BorderRadius::all(Val::Px(12.0)),
            ..default()
        };
        let color = seat_color(b.seat);
        let look = (BackgroundColor(theme::panel_bg()), BorderColor::all(color));
        let over_it = UiTransform { translation: Val2::percent(-50.0, -100.0), ..UiTransform::IDENTITY };
        let root = (BubbleNode(b.number), InGameRoot, Pickable::IGNORE, GlobalZIndex(theme::layer::BANNER));
        commands.spawn((place, look, over_it, root)).with_children(|p| {
            let who = seat_label(&cv.players, cv.your_seat, b.seat);
            p.spawn((Text::new(who), fonts.tf(12.0), TextColor(color), Pickable::IGNORE));
            p.spawn((Text::new(&b.text), fonts.tf(16.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::player::Player;

    fn table(you: usize) -> CurrentView {
        let names = ["Ann", "Player", "Player"].into_iter().enumerate();
        let state = crabomination::game::GameState::new(names.map(|(i, name)| Player::new(i, name)).collect());
        CurrentView(Some(match you {
            SPECTATOR_SEAT => crabomination::server::view::project_spectator(&state),
            _ => crabomination::server::project(&state, you),
        }))
    }

    /// A match on a server, whose seats are this far away: `None` for a bot.
    fn server(rtt_ms: Vec<Option<u32>>) -> ServerLink {
        let mut link = ServerLink::default();
        link.remote = true;
        link.rtt_ms = rtt_ms;
        link
    }

    #[test]
    fn two_players_of_one_name_are_muted_apart() {
        let mut muted = Muted::default();
        muted.toggle(1, "Player");
        assert!(muted.is(1, "Player") && !muted.is(2, "Player"));
        assert!(!muted.is(1, "Bob"), "someone else sat down there");
        muted.toggle(1, "Player");
        assert!(!muted.is(1, "Player"));
    }

    /// Against bots alone, on this machine or on a server, there is nobody to
    /// talk to, but bots make deals too. A watcher talks as well, if the server
    /// passes that on.
    #[test]
    fn the_corner_is_there_for_people() {
        let mut duel = table(0);
        duel.0.as_mut().unwrap().players.pop();
        let mut ann = table(0);
        let corner = |view: &CurrentView, link: &ServerLink| corner(view, link, "Eve").map(|c| (c.people, c.talk, c.deals));
        assert_eq!(corner(&duel, &ServerLink::default()), None);
        assert_eq!(corner(&ann, &ServerLink::default()), Some((false, false, true)));
        assert_eq!(corner(&ann, &server(vec![Some(3), None, None])), None, "a server of before deals");
        let mut link = server(vec![Some(3), None, Some(40)]);
        assert_eq!(corner(&ann, &link), Some((true, true, false)));
        let who: Vec<usize> = others(ann.0.as_ref().unwrap(), &link).map(|p| p.seat).collect();
        assert_eq!(who, [2], "not the bot, and not ourselves");
        assert_eq!(corner(&table(SPECTATOR_SEAT), &link), Some((true, false, false)));
        link.version = Some(crabomination::net::Version::OURS);
        assert_eq!(corner(&table(SPECTATOR_SEAT), &link), Some((true, true, false)));
        link.lost = true;
        assert_eq!(corner(&ann, &link), None);

        // Someone who watches is someone to talk to, but not we ourselves.
        let mut alone = server(vec![Some(3), None, None]);
        alone.watchers = vec!["Eve".into()];
        assert_eq!(corner(&ann, &alone), Some((true, true, false)));
        assert_eq!(corner(&table(SPECTATOR_SEAT), &server(vec![None; 3])), None);
        let watched = |view: &CurrentView| {
            watchers(view.0.as_ref().unwrap(), &alone, "Eve").cloned().collect::<Vec<_>>()
        };
        assert_eq!((watched(&ann).len(), watched(&table(SPECTATOR_SEAT)).len()), (1, 0));
        alone.watchers.push("Eve".into());
        assert_eq!(watchers(table(SPECTATOR_SEAT).0.as_ref().unwrap(), &alone, "Eve").count(), 1, "one of two is us");
        ann.0.as_mut().unwrap().read_only = true;
        assert_eq!(corner(&ann, &alone), None, "a replay");
    }

    /// Under the column's own layer they would be drawn, and never hear of the
    /// mouse, which the column has.
    #[test]
    fn the_buttons_are_in_reach_of_the_mouse() {
        use crate::systems::game_ui::ControlColumn;
        let mut app = App::new();
        app.insert_resource(table(0)).insert_resource(server(vec![Some(1), Some(2), None]));
        app.init_resource::<MatchEnded>().init_resource::<UiFonts>().init_resource::<crate::config::GameplayConfig>();
        let column = app.world_mut().spawn((Node::default(), ControlColumn)).id();
        app.add_systems(Update, sync_talk_corner);
        app.update();
        let corner = app.world_mut().query_filtered::<Entity, With<TalkCorner>>().single(app.world()).unwrap();
        assert_eq!(app.world().get::<ChildOf>(corner).map(|c| c.0), Some(column));
        assert!(app.world().get::<GlobalZIndex>(corner).is_none_or(|z| z.0 > theme::layer::HUD));
    }

    #[test]
    fn a_new_line_takes_the_place_of_the_last() {
        let mut bubbles = Bubbles::default();
        bubbles.say(1, "Nice!", 10.0);
        bubbles.say(0, "Thanks!", 10.0);
        bubbles.say(1, &"far too long ".repeat(12), 11.0);
        assert_eq!(bubbles.up.len(), 2);
        let last = bubbles.up.last().unwrap();
        assert!(last.text.chars().count() <= BUBBLE_LETTERS && last.text.ends_with('…'), "{}", last.text);
        assert!(last.until < 11.0 + 8.0, "nobody's line stays up for long");
    }

    /// Y opens it, a number says it and closes it, and outside it a number
    /// says nothing.
    #[test]
    fn a_reaction_is_two_keys() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.init_resource::<ButtonInput<KeyCode>>();
        world.init_resource::<ButtonInput<MouseButton>>();
        world.init_resource::<Touches>();
        world.init_resource::<Keybinds>();
        world.init_resource::<EscFocus>();
        world.init_resource::<ReactionMenu>();
        world.init_resource::<crate::systems::camera_zoom::CameraFocusSeat>();
        world.init_resource::<Muted>();
        world.init_resource::<ChatInputState>();
        world.init_resource::<crate::systems::debug_console::DebugConsoleState>();
        world.init_resource::<crate::systems::report::ReportState>();
        world.init_resource::<crate::systems::game_over::AutoRematchState>();
        world.insert_resource(table(0));
        world.insert_resource(server(vec![Some(3), Some(9), None]));
        let (tx, rx) = std::sync::mpsc::channel();
        world.insert_resource(NetOutbox::new(tx));
        let mut press = |key: KeyCode| {
            let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(key);
            world.run_system_once(hold_the_keys).unwrap();
            world.run_system_once(use_reaction_menu).unwrap();
            world.run_system_once(crate::systems::camera_zoom::camera_focus_hotkeys).unwrap();
            assert_eq!(world.resource::<crate::systems::camera_zoom::CameraFocusSeat>().0, None, "{key:?} was the menu's");
            let said = rx.try_iter().map(|m| match m {
                ClientMsg::Chat { text } => text,
                other => panic!("{other:?}"),
            });
            (world.resource::<ReactionMenu>().open, said.collect::<Vec<_>>())
        };
        assert_eq!(press(KeyCode::Digit8), (false, vec![]));
        assert_eq!(press(KeyCode::KeyY), (true, vec![]));
        assert_eq!(press(KeyCode::Digit2), (false, vec!["Good luck!".to_string()]));
        assert_eq!(press(KeyCode::KeyY), (true, vec![]));
        assert_eq!(press(KeyCode::Digit8), (false, vec!["Good game!".to_string()]));
        assert_eq!(press(KeyCode::KeyY), (true, vec![]));
        assert_eq!(press(KeyCode::KeyY), (false, vec![]));
    }
}
