//! What the menu and the lobby are built from: panels, buttons, text fields,
//! switches, and choices drawn as picked or not. A screen spawns them with a
//! marker of its own and reads that; how they look, and typing, live here.

use bevy::clipboard::{Clipboard, ClipboardRead};
use bevy::ecs::system::EntityCommands;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::ui::{ComputedNode, UiGlobalTransform};

use crate::theme::{self, HoverTint, UiFonts, RADIUS_BUTTON, RADIUS_PANEL};
use crate::systems::ui_card_hover::UiCardHover;
use crate::ui_button::{Button, Interaction};

pub(crate) struct UiKitPlugin;

impl Plugin for UiKitPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FieldFocus>()
            .add_message::<FieldEntered>()
            .add_systems(PreUpdate, note_focus)
            .add_systems(Update, (focus_fields, type_in_field).chain().in_set(TypingSet))
            .add_systems(PostUpdate, (draw_fields, draw_switches, draw_picks).before(bevy::ui::UiSystems::Prepare));
    }
}

/// Reads the keyboard into the focused [`TextField`].
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct TypingSet;

/// A count with its noun, plural when it is one: "1 card", "3 cards".
pub(crate) fn count(n: usize, noun: &str) -> String {
    if n == 1 { format!("1 {noun}") } else { format!("{n} {noun}s") }
}

// ── Text and panels ──────────────────────────────────────────────────────────

/// "Ann", "Ann and Bob", "Ann, Bob and Cy".
pub(crate) fn all_of(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Text that leaves the pointer to what it sits on.
pub(crate) fn text(f: &UiFonts, s: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (Text::new(s), f.tf(size), TextColor(color), Pickable::IGNORE)
}

/// The heading of a page or a panel.
pub(crate) fn heading(f: &UiFonts, s: impl Into<String>, size: f32) -> impl Bundle {
    (Text::new(s), f.title(size), TextColor(theme::ACCENT_GOLD), Pickable::IGNORE)
}

pub(crate) fn body(f: &UiFonts, s: impl Into<String>) -> impl Bundle {
    text(f, s, 14.0, theme::text_body())
}

/// The small print.
pub(crate) fn note(f: &UiFonts, s: impl Into<String>) -> impl Bundle {
    text(f, s, 12.0, theme::text_secondary())
}

/// A row of things side by side.
pub(crate) fn row(gap: f32) -> Node {
    Node { align_items: AlignItems::Center, column_gap: Val::Px(gap), ..default() }
}

/// A stack of things.
pub(crate) fn column(gap: f32) -> Node {
    Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(gap), ..default() }
}

/// A panel with a title.
pub(crate) fn panel<'a>(
    parent: &'a mut ChildSpawnerCommands,
    f: &UiFonts,
    title: &str,
    fill: impl FnOnce(&mut ChildSpawnerCommands),
) -> EntityCommands<'a> {
    let mut panel = parent.spawn((
        Node {
            padding: UiRect::all(Val::Px(16.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(RADIUS_PANEL),
            ..column(10.0)
        },
        BackgroundColor(theme::panel_bg()),
        BorderColor::all(hairline()),
    ));
    panel.with_children(|p| {
        if !title.is_empty() {
            p.spawn(heading(f, title, 16.0));
        }
        fill(p);
    });
    panel
}

/// The faint edge around panels and fields.
pub(crate) fn hairline() -> Color {
    crate::colors::Tone::Hairline.color()
}

/// A card `w` wide, shown large when pointed at: its name, until its picture is there.
/// What is put in it goes on top.
pub(crate) fn card<'a>(p: &'a mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, name: &str, w: f32) -> EntityCommands<'a> {
    let node = Node {
        width: Val::Px(w),
        height: Val::Px((w * 88.0 / 63.0).round()),
        border_radius: BorderRadius::all(Val::Percent(5.6)),
        flex_shrink: 0.0,
        ..default()
    };
    let whole = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() };
    let named = Node { padding: UiRect::all(Val::Px((w / 20.0).round())), overflow: Overflow::clip(), ..whole.clone() };
    let image = ImageNode { image: assets.load(crate::scryfall::card_asset_path(name)), ..default() };
    let mut card = p.spawn((Button, node, BackgroundColor(theme::FIELD_BG), UiCardHover::card(name, None)));
    card.with_children(|card| {
        card.spawn((named, Pickable::IGNORE)).with_child(text(f, name, if w < 100.0 { 10.0 } else { 12.0 }, theme::text_body()));
        card.spawn((image, whole, Pickable::IGNORE));
    });
    card
}

/// The same with how many there are of it, if that isn't one.
pub(crate) fn counted_card<'a>(
    p: &'a mut ChildSpawnerCommands,
    f: &UiFonts,
    assets: &AssetServer,
    name: &str,
    n: u32,
    w: f32,
) -> EntityCommands<'a> {
    let mut card = card(p, f, assets, name, w);
    if n != 1 {
        let chip = Node {
            position_type: PositionType::Absolute,
            right: Val::Px(3.0),
            bottom: Val::Px(3.0),
            padding: UiRect::axes(Val::Px(5.0), Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        };
        let label = (text(f, format!("×{n}"), 12.0, theme::ACCENT_GOLD), TextLayout::no_wrap());
        card.with_child((chip, BackgroundColor(Color::BLACK.with_alpha(0.9)), Pickable::IGNORE, children![label]));
    }
    card
}

/// Set part of a node just spawned.
pub(crate) fn with_node(mut e: EntityCommands, change: impl FnOnce(Mut<Node>) + Send + Sync + 'static) {
    e.entry::<Node>().and_modify(change);
}

/// Show or hide a node, writing only a change.
pub(crate) fn show(node: &mut Mut<Node>, on: bool) {
    let display = if on { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
}

/// Set a text, writing only a change.
pub(crate) fn set_text(text: &mut Mut<Text>, to: impl AsRef<str>) {
    if text.0 != to.as_ref() {
        text.0 = to.as_ref().to_string();
    }
}

// ── Buttons ──────────────────────────────────────────────────────────────────

/// How much a button asks to be pressed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Look {
    /// The one thing the screen is for.
    Main,
    /// A yes among lesser buttons.
    Primary,
    Plain,
    /// Hardly a button until hovered.
    Quiet,
    /// A quiet one that few need.
    Faint,
}

/// Whether a screen below a panel can have the keys again. The one that closed
/// the panel is still there to read for two frames. `wait` is the caller's own.
pub(crate) fn keys_are_free(open: bool, wait: &mut u8) -> bool {
    *wait = if open { 2 } else { wait.saturating_sub(1) };
    !open && *wait == 0
}

pub(crate) fn button<'a>(
    parent: &'a mut ChildSpawnerCommands,
    f: &UiFonts,
    label: impl Into<String>,
    look: Look,
    marker: impl Bundle,
) -> EntityCommands<'a> {
    button_with(parent, f, label, look, marker, ())
}

/// A [`button`] whose label is found again by `on_label`.
pub(crate) fn button_with<'a>(
    parent: &'a mut ChildSpawnerCommands,
    f: &UiFonts,
    label: impl Into<String>,
    look: Look,
    marker: impl Bundle,
    on_label: impl Bundle,
) -> EntityCommands<'a> {
    let (size, pad) = match look {
        Look::Main => (18.0, UiRect::axes(Val::Px(28.0), Val::Px(12.0))),
        Look::Faint => (12.0, UiRect::axes(Val::Px(10.0), Val::Px(6.0))),
        _ => (14.0, UiRect::axes(Val::Px(14.0), Val::Px(8.0))),
    };
    let tint = match look {
        Look::Main | Look::Primary => HoverTint::new(theme::BUTTON_PRIMARY_BG),
        Look::Plain => HoverTint::new(theme::BUTTON_NEUTRAL_BG),
        Look::Quiet | Look::Faint => HoverTint { idle: Color::NONE, hot: theme::BUTTON_NEUTRAL_BG },
    };
    let color = match look {
        Look::Quiet => theme::text_body(),
        Look::Faint => theme::text_secondary(),
        _ => theme::TEXT_PRIMARY,
    };
    let mut button = parent.spawn((
        Button,
        Node {
            padding: pad,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            flex_shrink: 0.0,
            border_radius: BorderRadius::all(RADIUS_BUTTON),
            ..default()
        },
        BackgroundColor(tint.idle),
        tint,
        marker,
    ));
    let label = label.into();
    let names_esc = label.contains("Esc").then(|| crate::keybinds::names_esc(label.clone()));
    button.with_children(|b| {
        let mut said = b.spawn((text(f, label, size, color), TextLayout::no_wrap(), on_label));
        if let Some(names_esc) = names_esc {
            said.insert(names_esc);
        }
    });
    button
}

/// A small label on what it sits next to.
pub(crate) fn tag(parent: &mut ChildSpawnerCommands, f: &UiFonts, label: &str, bg: Color) {
    parent.spawn((
        Node {
            padding: UiRect::axes(Val::Px(7.0), Val::Px(2.0)),
            border_radius: BorderRadius::all(RADIUS_BUTTON),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(bg),
        children![text(f, label, 12.0, theme::TEXT_PRIMARY)],
    ));
}

// ── Choices ──────────────────────────────────────────────────────────────────

/// One of several choices, picked or not.
#[derive(Component, Default, Clone, Copy, PartialEq, Eq)]
#[require(Button)]
pub(crate) struct Pick(pub(crate) bool);

/// A choice, with a line about it if there is one.
pub(crate) fn pick<'a>(
    parent: &'a mut ChildSpawnerCommands,
    f: &UiFonts,
    label: &str,
    about: Option<&str>,
    marker: impl Bundle,
) -> EntityCommands<'a> {
    let mut pick = parent.spawn((
        Pick(false),
        Node {
            padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(RADIUS_BUTTON),
            ..column(2.0)
        },
        BackgroundColor(theme::FIELD_BG),
        BorderColor::all(Color::NONE),
        HoverTint::new(theme::FIELD_BG),
        marker,
    ));
    pick.with_children(|p| {
        p.spawn(text(f, label, if about.is_some() { 15.0 } else { 14.0 }, theme::TEXT_PRIMARY));
        if let Some(about) = about {
            p.spawn(note(f, about));
        }
    });
    pick
}

fn draw_picks(mut q: Query<(&Pick, &mut HoverTint, &mut BackgroundColor, &mut BorderColor), Changed<Pick>>) {
    for (pick, mut tint, mut bg, mut border) in &mut q {
        let (idle, edge) = if pick.0 {
            (theme::FIELD_BG_FOCUSED, theme::ACCENT_GOLD)
        } else {
            (theme::FIELD_BG, Color::NONE)
        };
        *tint = HoverTint::new(idle);
        bg.0 = idle;
        *border = BorderColor::all(edge);
    }
}

/// Something with a few settings, in a row: what it sets, and a [`Pick`] for
/// each of them.
pub(crate) fn choice<M: Bundle>(
    parent: &mut ChildSpawnerCommands,
    f: &UiFonts,
    label: &str,
    options: impl IntoIterator<Item = (String, bool, M)>,
) {
    parent
        .spawn((
            Node {
                padding: UiRect::new(Val::Px(12.0), Val::Px(6.0), Val::Px(5.0), Val::Px(5.0)),
                justify_content: JustifyContent::SpaceBetween,
                border_radius: BorderRadius::all(RADIUS_BUTTON),
                ..row(8.0)
            },
            BackgroundColor(theme::FIELD_BG),
        ))
        .with_children(|c| {
            c.spawn((text(f, label, 14.0, theme::TEXT_PRIMARY), Node { flex_shrink: 0.0, ..default() }));
            // More of them than fit go on a second line.
            let options_node = Node {
                flex_shrink: 1.0,
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::FlexEnd,
                row_gap: Val::Px(4.0),
                ..row(4.0)
            };
            c.spawn(options_node).with_children(|r| {
                for (label, picked, marker) in options {
                    let mut option = pick(r, f, &label, None, marker);
                    option.insert(Pick(picked));
                    with_node(option, |mut n| n.padding = UiRect::axes(Val::Px(8.0), Val::Px(4.0)));
                }
            });
        });
}

// ── Switches ─────────────────────────────────────────────────────────────────

/// Something that is on or off. Pressing it is the screen's to act on.
#[derive(Component, Default, Clone, Copy, PartialEq, Eq)]
#[require(Button)]
struct Switch(bool);

#[derive(Component)]
struct SwitchTrack;

/// A switch, with what it switches and a line about it.
pub(crate) fn switch(
    parent: &mut ChildSpawnerCommands,
    f: &UiFonts,
    label: &str,
    about: &str,
    on: bool,
    marker: impl Bundle,
) {
    parent
        .spawn((
            Switch(on),
            Node {
                padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
                justify_content: JustifyContent::SpaceBetween,
                border_radius: BorderRadius::all(RADIUS_BUTTON),
                ..row(12.0)
            },
            BackgroundColor(theme::FIELD_BG),
            HoverTint::new(theme::FIELD_BG),
            marker,
        ))
        .with_children(|s| {
            s.spawn((Node { flex_shrink: 1.0, ..column(2.0) }, Pickable::IGNORE)).with_children(|c| {
                c.spawn(text(f, label, 14.0, theme::TEXT_PRIMARY));
                c.spawn(note(f, about));
            });
            s.spawn((
                Node {
                    width: Val::Px(40.0),
                    height: Val::Px(22.0),
                    padding: UiRect::all(Val::Px(3.0)),
                    flex_shrink: 0.0,
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(theme::BUTTON_NEUTRAL_HOT),
                SwitchTrack,
                Pickable::IGNORE,
                children![(
                    Node { width: Val::Px(16.0), height: Val::Px(16.0), border_radius: BorderRadius::MAX, ..default() },
                    BackgroundColor(theme::TEXT_PRIMARY),
                    Pickable::IGNORE,
                )],
            ));
        });
}

fn draw_switches(
    switches: Query<(&Switch, &Children), Changed<Switch>>,
    mut tracks: Query<(&mut Node, &mut BackgroundColor), With<SwitchTrack>>,
) {
    for (switch, children) in &switches {
        for part in children {
            if let Ok((mut node, mut bg)) = tracks.get_mut(*part) {
                node.justify_content = if switch.0 { JustifyContent::FlexEnd } else { JustifyContent::FlexStart };
                bg.0 = if switch.0 { theme::accent_green() } else { theme::BUTTON_NEUTRAL_HOT };
            }
        }
    }
}

// ── Text fields ──────────────────────────────────────────────────────────────

/// A line of text to type in. A click focuses it, a click elsewhere or Esc
/// leaves it, Tab goes to the next one, and Enter sends [`FieldEntered`].
/// There is no selecting, so pasting replaces what was there: an invite pasted
/// after an old address was neither.
#[derive(Component, Clone)]
#[require(Button)]
pub(crate) struct TextField {
    pub(crate) text: String,
    /// Shown while it is empty.
    pub(crate) hint: &'static str,
    pub(crate) max: usize,
    pub(crate) accepts: fn(char) -> bool,
}

impl TextField {
    fn push(&mut self, ch: char) {
        if (self.accepts)(ch) && self.text.chars().count() < self.max {
            self.text.push(ch);
        }
    }

    fn paste(&mut self, pasted: &str) {
        self.text.clear();
        for ch in pasted.trim().chars() {
            self.push(ch);
        }
    }
}

/// The [`TextField`] the keyboard goes to.
#[derive(Resource, Default)]
pub(crate) struct FieldFocus(pub(crate) Option<Entity>, bool);

impl FieldFocus {
    /// Whether this frame's keys are a field's, the Enter or Esc that leaves
    /// it with them, whichever reads them first.
    pub(crate) fn has_keys(&self) -> bool {
        self.0.is_some() || self.1
    }
}

fn note_focus(mut focus: ResMut<FieldFocus>) {
    let had = focus.0.is_some();
    // No news to whoever draws the fields.
    focus.bypass_change_detection().1 = had;
}

/// Run condition: no [`TextField`] has the keyboard.
pub(crate) fn not_typing(focus: Res<FieldFocus>) -> bool {
    focus.0.is_none()
}

/// Enter was pressed in this field.
#[derive(Message)]
pub(crate) struct FieldEntered(pub(crate) Entity);

pub(crate) fn text_field<'a>(
    parent: &'a mut ChildSpawnerCommands,
    f: &UiFonts,
    field: TextField,
    marker: impl Bundle,
) -> EntityCommands<'a> {
    let mut entity = parent.spawn((
        field,
        Node {
            flex_grow: 1.0,
            flex_basis: Val::Px(0.0),
            min_width: Val::Px(0.0),
            padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(RADIUS_BUTTON),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(theme::FIELD_BG),
        BorderColor::all(hairline()),
        marker,
    ));
    entity.with_child((
        text(f, "", 14.0, theme::TEXT_PRIMARY),
        TextLayout::no_wrap(),
        Node { flex_shrink: 0.0, ..default() },
    ));
    entity
}

fn focus_fields(
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    fields: Query<(Entity, &Interaction), With<TextField>>,
    mut focus: ResMut<FieldFocus>,
) {
    let gone = focus.0.is_some_and(|e| !fields.contains(e));
    if gone || mouse.just_pressed(MouseButton::Left) || touches.any_just_pressed() {
        let clicked = fields.iter().find(|(_, i)| **i == Interaction::Pressed).map(|(e, _)| e);
        if focus.0 != clicked {
            focus.0 = clicked;
        }
    }
}

fn type_in_field(
    mut focus: ResMut<FieldFocus>,
    mut fields: Query<(Entity, &mut TextField, &ComputedNode, &UiGlobalTransform)>,
    mut events: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    clipboard: Option<ResMut<Clipboard>>,
    mut entered: MessageWriter<FieldEntered>,
    // A browser hands the clipboard over some frames later.
    mut pasting: Local<Option<(Entity, ClipboardRead)>>,
) {
    let Some(mut at) = focus.0 else {
        events.clear();
        *pasting = None;
        return;
    };
    let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight]);
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let mut clipboard = clipboard;
    for ev in events.read().filter(|ev| ev.state.is_pressed()) {
        match &ev.logical_key {
            Key::Tab => {
                // Down the screen, then across, whatever order they spawned in.
                let mut shown: Vec<_> = fields
                    .iter()
                    .filter(|(_, _, node, _)| !node.is_empty())
                    .map(|(e, _, _, t)| (t.translation.y.round() as i32, t.translation.x.round() as i32, e))
                    .collect();
                shown.sort_unstable();
                if let Some(i) = shown.iter().position(|(_, _, e)| *e == at) {
                    let next = if shift { i + shown.len() - 1 } else { i + 1 };
                    at = shown[next % shown.len()].2;
                    focus.0 = Some(at);
                }
            }
            Key::Escape => {
                focus.0 = None;
                return;
            }
            Key::Enter => {
                entered.write(FieldEntered(at));
                focus.0 = None;
                return;
            }
            Key::Character(c) if ctrl => {
                if c.eq_ignore_ascii_case("v")
                    && let Some(clipboard) = clipboard.as_mut()
                {
                    *pasting = Some((at, clipboard.fetch_text()));
                }
            }
            key => {
                let Ok((_, mut field, ..)) = fields.get_mut(at) else { return };
                match key {
                    Key::Backspace if ctrl => field.text.clear(),
                    Key::Backspace => _ = field.text.pop(),
                    Key::Space => field.push(' '),
                    Key::Character(typed) => typed.chars().for_each(|ch| field.push(ch)),
                    _ => {}
                }
            }
        }
    }
    if let Some((into, read)) = pasting.as_mut()
        && let Some(read) = read.poll_result()
    {
        if let (Ok(pasted), Ok((_, mut field, ..))) = (read, fields.get_mut(*into)) {
            field.paste(&pasted);
        }
        *pasting = None;
    }
}

fn draw_fields(
    focus: Res<FieldFocus>,
    mut fields: Query<(Entity, Ref<TextField>, &ComputedNode, &Children, &mut BackgroundColor, &mut BorderColor)>,
    mut lines: Query<(&mut Text, &mut TextColor, &mut Node, &ComputedNode), Without<TextField>>,
) {
    for (entity, field, outer, children, mut bg, mut border) in &mut fields {
        let focused = focus.0 == Some(entity);
        let Some(Ok((mut text, mut color, mut node, inner))) = children.first().map(|c| lines.get_mut(*c)) else {
            continue;
        };
        if field.is_changed() || focus.is_changed() {
            let (shown, tint) = match (focused, field.text.is_empty()) {
                (false, true) => (field.hint.to_string(), theme::text_placeholder()),
                (false, false) => (field.text.clone(), theme::TEXT_PRIMARY),
                (true, true) => (format!("|{}", field.hint), theme::text_placeholder()),
                (true, false) => (format!("{}|", field.text), theme::TEXT_PRIMARY),
            };
            set_text(&mut text, shown);
            color.0 = tint;
            bg.0 = if focused { theme::FIELD_BG_FOCUSED } else { theme::FIELD_BG };
            *border = BorderColor::all(if focused { theme::ACCENT_GOLD } else { hairline() });
        }
        // Keep the end in view while typing past the edge.
        let room = outer.size.x - outer.padding.min_inset.x - outer.padding.max_inset.x;
        let over = if focused && !field.text.is_empty() { ((inner.size.x - room) * outer.inverse_scale_factor).max(0.0) } else { 0.0 };
        let left = Val::Px(-over.round());
        if node.left != left {
            node.left = left;
        }
    }
}

/// "58%".
pub(crate) fn percent(share: f64) -> String {
    format!("{:.0}%", share * 100.0)
}

/// A bar as long as the share of games won, with a mark at the share that is `even`.
pub(crate) fn share_bar(p: &mut ChildSpawnerCommands, share: f64, even: f64, width: f32) {
    let node = Node {
        width: Val::Px(width),
        height: Val::Px(8.0),
        flex_shrink: 0.0,
        border_radius: BorderRadius::MAX,
        ..default()
    };
    p.spawn((node, BackgroundColor(theme::FIELD_BG))).with_children(|p| {
        let color = if share >= even { theme::chip_resource() } else { theme::ACCENT_ORANGE };
        p.spawn((
            Node {
                width: Val::Percent(share as f32 * 100.0),
                height: Val::Percent(100.0),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(color),
        ));
        // Where it would end for a deck as good as the others.
        p.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(even as f32 * 100.0),
                top: Val::Px(-3.0),
                width: Val::Px(2.0),
                height: Val::Px(14.0),
                ..default()
            },
            BackgroundColor(theme::TEXT_PRIMARY),
        ));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::ButtonState;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Touches>()
            .init_resource::<FieldFocus>()
            .add_message::<KeyboardInput>()
            .add_message::<FieldEntered>()
            .add_systems(Update, (focus_fields, type_in_field).chain());
        app
    }

    /// A field at height `y`; an empty `ComputedNode` is one not on screen.
    fn field(app: &mut App, y: f32, shown: bool, accepts: fn(char) -> bool) -> Entity {
        let node = ComputedNode { size: if shown { Vec2::ONE } else { Vec2::ZERO }, ..default() };
        let at = UiGlobalTransform::from_xy(0.0, y);
        app.world_mut().spawn((TextField { text: String::new(), hint: "", max: 5, accepts }, node, at)).id()
    }

    fn press(app: &mut App, key: Key) {
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::KeyA,
            logical_key: key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }

    fn typed(app: &App, e: Entity) -> &str {
        &app.world().get::<TextField>(e).unwrap().text
    }

    #[test]
    fn a_field_takes_what_it_accepts_and_no_more() {
        let mut app = app();
        let port = field(&mut app, 0.0, true, |c| c.is_ascii_digit());
        press(&mut app, Key::Character("7".into()));
        assert_eq!(typed(&app, port), "", "nobody clicked it");
        app.world_mut().resource_mut::<FieldFocus>().0 = Some(port);
        for key in ["7", "x", "8", "9", "1", "2", "3"] {
            press(&mut app, Key::Character(key.into()));
        }
        assert_eq!(typed(&app, port), "78912");
        press(&mut app, Key::Backspace);
        assert_eq!(typed(&app, port), "7891");
        app.world_mut().get_mut::<TextField>(port).unwrap().paste(" 77 77 7777\n");
        assert_eq!(typed(&app, port), "77777", "pasting replaces");
    }

    /// Tab skips what isn't on screen, like the other page's fields.
    #[test]
    fn tab_goes_down_the_screen_and_a_click_elsewhere_leaves() {
        let mut app = app();
        let any: fn(char) -> bool = |_| true;
        let (low, _hidden, high) =
            (field(&mut app, 90.0, true, any), field(&mut app, 50.0, false, any), field(&mut app, 10.0, true, any));
        app.world_mut().resource_mut::<FieldFocus>().0 = Some(high);
        press(&mut app, Key::Tab);
        assert_eq!(app.world().resource::<FieldFocus>().0, Some(low));
        press(&mut app, Key::Tab);
        assert_eq!(app.world().resource::<FieldFocus>().0, Some(high));
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.update();
        assert_eq!(app.world().resource::<FieldFocus>().0, None);
    }
}
