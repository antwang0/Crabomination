//! Playing with a controller. It is a keyboard and a mouse at once, so no
//! screen has to know about it:
//!
//! * The left stick moves the pointer and A clicks with it, on every screen
//!   and on the table. The D-pad takes the pointer from button to button on
//!   a screen of buttons ([`Jump`]).
//! * On the table, and in a question there, the D-pad is the arrow keys,
//!   which the selection cursor (`kb_cursor`) and the ring in a prompt
//!   (`modal_keys`) follow; the pointer goes away, and A is Enter.
//! * The other buttons press the key they stand for
//!   ([`pad_button`](crate::keybinds::pad_button), the table in
//!   `keybinds::PAD_ROWS`).
//!
//! What it does goes in as the window's own messages would, at the start of a
//! frame ([`play_with_pad`]). Only the shortcuts don't: a Space from the
//! controller is Pass and not a space in the text being written, so those go
//! straight into `ButtonInput<KeyCode>` ([`press_pad_keys`]).
//!
//! The system's own pointer stays where it is and is hidden: Wayland and
//! browsers let no program move it. The game draws one ([`draw_pointer`]).
//!
//! While a controller is in hand ([`Keybinds::hold`]) every hint names its
//! buttons. A key or the mouse takes that back.

use bevy::ecs::message::{MessageCursor, MessageUpdateSystems};
use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{MouseButtonInput, MouseScrollUnit, MouseWheel};
use bevy::input::touch::TouchPhase;
use bevy::input::{ButtonState, InputSystems};
use bevy::picking::PickingSystems;
use bevy::prelude::*;
use bevy::ui::{CalculatedClip, ComputedNode, UiGlobalTransform, UiStack};
use bevy::window::{CursorOptions, PrimaryWindow, WindowEvent};

use crate::keybinds::{Action, Keybinds, PadMake, pad_button};
use crate::menu::AppState;
use crate::systems::esc::{EscSurface, EscSurfaceStates};
use crate::systems::input_guard::TextInputGuard;
use crate::ui_button::{Button, Interaction};

/// Pixels a second (of a window 1000 high) with the stick pushed all the way.
const SPEED: f32 = 1300.0;
/// The same for scrolling.
const SCROLL_SPEED: f32 = 1500.0;
/// How far a stick has to be pushed to count.
const REST: f32 = 0.18;
/// A direction held down goes on after this long, and then this often.
const REPEAT_AFTER: f32 = 0.38;
const REPEAT_EVERY: f32 = 0.11;
/// Frames in which a screen that opens may still lay out its buttons.
const SEEK_FRAMES: u8 = 60;
/// How far the mouse has to go to be the mouse again, in pixels.
const MOUSE_MOVED: f32 = 3.0;

/// The pointer that the controller moves.
#[derive(Resource, Default)]
pub struct PadPointer {
    /// Where it is, or was before it went away, in the window's pixels.
    at: Option<Vec2>,
    shown: bool,
    /// Where it was in the last few frames that it moved in.
    trail: Vec<Vec2>,
    /// The button the D-pad put it on, which it stays with.
    on: Option<Entity>,
    /// Frames left in which to look for a button to go to.
    seek: u8,
    /// Where the mouse was last.
    mouse: Option<Vec2>,
    /// A direction held down, and when it counts again.
    dpad: Option<(GamepadButton, f32)>,
    /// What each button held down does, to undo when it is let go.
    held: Vec<(GamepadButton, Does)>,
    /// Shortcuts to press and let go this frame ([`press_pad_keys`]).
    keys: Vec<(KeyCode, bool)>,
    jumped: bool,
    asked: bool,
    /// A controller is plugged in.
    pub plugged: bool,
}

/// What a button of the controller does.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Does {
    Click(MouseButton),
    /// A key that is read as text too, or by every screen.
    Type(KeyCode, Key),
    Shortcut(KeyCode),
}

/// What `button` does with the pointer on the screen, or without.
fn does(button: GamepadButton, pointing: bool, binds: &Keybinds) -> Option<Does> {
    use GamepadButton as B;
    let shortcut = |action| Some(Does::Shortcut(binds.key(action)));
    match button {
        B::South if pointing => Some(Does::Click(MouseButton::Left)),
        B::South => Some(Does::Type(KeyCode::Enter, Key::Enter)),
        B::East => Some(Does::Type(KeyCode::Escape, Key::Escape)),
        B::RightTrigger2 if pointing => Some(Does::Click(MouseButton::Right)),
        // The selected card's menu.
        B::RightTrigger2 => shortcut(Action::AbilityMenu),
        // Pointing out a card on the table, choosing a card's art elsewhere.
        B::LeftThumb if pointing => Some(Does::Click(MouseButton::Middle)),
        B::LeftTrigger2 => Some(Does::Shortcut(KeyCode::AltLeft)),
        _ => crate::keybinds::BINDINGS.iter().map(|b| b.action).find(|a| pad_button(*a) == Some(button)).and_then(shortcut),
    }
}

fn arrow(button: GamepadButton) -> Option<(KeyCode, Key, Vec2)> {
    Some(match button {
        GamepadButton::DPadUp => (KeyCode::ArrowUp, Key::ArrowUp, Vec2::NEG_Y),
        GamepadButton::DPadDown => (KeyCode::ArrowDown, Key::ArrowDown, Vec2::Y),
        GamepadButton::DPadLeft => (KeyCode::ArrowLeft, Key::ArrowLeft, Vec2::NEG_X),
        GamepadButton::DPadRight => (KeyCode::ArrowRight, Key::ArrowRight, Vec2::X),
        _ => return None,
    })
}

/// What the window tells of the mouse and the keys, and is told.
#[derive(SystemParam)]
pub struct Wire<'w, 's> {
    moved: ResMut<'w, Messages<CursorMoved>>,
    clicks: ResMut<'w, Messages<MouseButtonInput>>,
    typed: ResMut<'w, Messages<KeyboardInput>>,
    wheel: MessageWriter<'w, MouseWheel>,
    all: MessageWriter<'w, WindowEvent>,
    read: Local<'s, (MessageCursor<CursorMoved>, MessageCursor<MouseButtonInput>, MessageCursor<KeyboardInput>)>,
}

impl Wire<'_, '_> {
    /// The mouse or the keyboard is being used, and where the mouse is. `own` is
    /// where the pointer has been: the system's mouse may be brought along, and
    /// says so a little later.
    fn others(&mut self, mouse: &mut Option<Vec2>, own: &[Vec2]) -> bool {
        let (moves, clicks, keys) = &mut *self.read;
        let mut used = clicks.read(&self.clicks).count() + keys.read(&self.typed).count() > 0;
        for at in moves.read(&self.moved).map(|m| m.position) {
            // A pointer that is hidden can still tremble, or be told again.
            if mouse.is_none_or(|was| was.distance(at) > MOUSE_MOVED) {
                used |= mouse.is_some() && own.iter().all(|own| own.distance(at) > MOUSE_MOVED);
                *mouse = Some(at);
            }
        }
        used
    }

    /// Somebody else has clicked since [`Self::mark`].
    pub(super) fn clicked(&mut self) -> bool {
        let clicks = &mut self.read.1;
        clicks.read(&self.clicks).count() > 0
    }

    /// What has been written so far is our own.
    pub(super) fn mark(&mut self) {
        let (moves, clicks, keys) = &mut *self.read;
        moves.clear(&self.moved);
        clicks.clear(&self.clicks);
        keys.clear(&self.typed);
    }

    pub(super) fn point(&mut self, window: Entity, position: Vec2, delta: Option<Vec2>) {
        let event = CursorMoved { window, position, delta };
        self.moved.write(event.clone());
        self.all.write(event.into());
    }

    pub(super) fn act(&mut self, window: Entity, does: &Does, down: bool, keys: &mut Vec<(KeyCode, bool)>) {
        let state = if down { ButtonState::Pressed } else { ButtonState::Released };
        match does {
            Does::Click(button) => {
                let event = MouseButtonInput { button: *button, state, window };
                self.clicks.write(event);
                self.all.write(event.into());
            }
            Does::Type(key_code, logical_key) => {
                let (key_code, logical_key) = (*key_code, logical_key.clone());
                self.typed.write(KeyboardInput { key_code, logical_key, state, text: None, repeat: false, window });
            }
            Does::Shortcut(key) => keys.push((*key, down)),
        }
    }
}

/// The buttons on the screen, and which of them can be clicked where.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct Jump<'w, 's> {
    stack: Option<Res<'w, UiStack>>,
    nodes: Query<
        'w,
        's,
        (
            &'static ComputedNode,
            &'static UiGlobalTransform,
            &'static InheritedVisibility,
            Option<&'static CalculatedClip>,
            Option<&'static Pickable>,
        ),
    >,
    buttons: Query<'w, 's, Entity, With<Button>>,
    clickable: Query<'w, 's, (), With<Interaction>>,
    parents: Query<'w, 's, &'static ChildOf>,
    scrolls: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform), With<bevy::ui_widgets::ScrollArea>>,
}

impl Jump<'_, '_> {
    /// The part of a button that shows, in physical pixels.
    fn seen(&self, button: Entity) -> Option<Rect> {
        let (node, at, visible, clip, _) = self.nodes.get(button).ok()?;
        if !visible.get() || node.is_empty() {
            return None;
        }
        let mut rect = Rect::from_center_size(at.translation, node.size());
        let whole = rect.size();
        for clip in clip.map_or(Some(&[][..]), CalculatedClip::rects)? {
            let to_world = clip.world_to_clip_local.inverse();
            let (a, b) = (to_world.transform_point2(clip.rect.min), to_world.transform_point2(clip.rect.max));
            rect = rect.intersect(Rect::from_corners(a, b));
        }
        // A sliver at the edge of a list isn't there yet.
        (rect.height() > 0.55 * whole.y && rect.width() > 0.3 * whole.x).then_some(rect)
    }

    /// The button that a click at `point` would get.
    pub(super) fn hit(&self, point: Vec2) -> Option<Entity> {
        let top = self.stack.as_ref()?.uinodes.iter().rev().find(|e| {
            let Ok((node, at, visible, clip, pickable)) = self.nodes.get(**e) else { return false };
            pickable.is_none_or(|p| p.is_hoverable || p.should_block_lower)
                && visible.get()
                && node.contains_point(*at, point)
                && clip.is_none_or(|clip| clip.contains_point(point))
        })?;
        let mut up = *top;
        loop {
            if self.clickable.contains(up) {
                return Some(up);
            }
            up = self.parents.get(up).ok()?.parent();
        }
    }

    /// The button on a screen of `size` that costs least and has nothing over
    /// it. That is looked at last: a list can be thousands of rows long.
    fn best(&self, size: Vec2, cost: impl Fn(&Rect) -> Option<f32>) -> Option<Entity> {
        let screen = Rect::from_corners(Vec2::ZERO, size);
        let seen = self.buttons.iter().filter_map(|e| Some((e, self.seen(e)?)));
        let on_screen = seen.filter(|(_, rect)| screen.contains(rect.center()));
        let mut costs: Vec<_> = on_screen.filter_map(|(e, rect)| Some((cost(&rect)?, e, rect.center()))).collect();
        costs.sort_by(|a, b| a.0.total_cmp(&b.0));
        costs.into_iter().find(|(_, e, at)| self.hit(*at) == Some(*e)).map(|(_, e, _)| e)
    }

    /// The list around a button that could be scrolled up or down.
    pub(super) fn list_of(&self, button: Option<Entity>, point: Vec2, down: bool) -> Option<Rect> {
        let room = |(node, at): (&ComputedNode, &UiGlobalTransform)| {
            let left = node.content_size().y - node.size().y;
            let there = if down { left - node.scroll_position.y } else { node.scroll_position.y };
            (left > 1.0 && there > 1.0).then(|| Rect::from_center_size(at.translation, node.size()))
        };
        let around = button.into_iter().flat_map(|b| self.parents.iter_ancestors(b));
        let around = around.filter_map(|e| self.scrolls.get(e).ok()).find_map(room);
        around.or_else(|| self.scrolls.iter().filter_map(room).find(|rect| rect.contains(point)))
    }
}

/// How far it is from `from` to `rect` in direction `to`: near and in line
/// with it is less than beside it, and what is behind isn't there.
fn way_to(from: Rect, to: Vec2, rect: &Rect) -> Option<f32> {
    let along = |v: Vec2| v.dot(to);
    let across = Vec2::new(to.y.abs(), to.x.abs());
    let half = from.half_size();
    let way = rect.center() - from.center();
    let reach = (half + rect.half_size()).dot(to.abs());
    // Beside it, or the one that `from` is a part of.
    if along(way) <= 0.5 * reach.min(half.dot(to.abs()) * 2.0) {
        return None;
    }
    let gap = (along(way) - reach).max(0.0);
    let beside = (way.dot(across).abs() - (half + rect.half_size()).dot(across)).max(0.0);
    Some(gap + 3.0 * beside + 0.15 * way.dot(across).abs())
}

/// The surfaces on the table that are screens of buttons: the D-pad jumps
/// between those. Everything else there goes by the arrow keys.
fn has_buttons(surface: EscSurface) -> bool {
    use EscSurface as S;
    matches!(surface, S::PauseMenu | S::ShortcutHelp | S::GraveyardBrowser | S::ExileBrowser | S::UndoHistory | S::Repeat | S::Deals)
}

/// Bevy system, before anything reads the window's messages: what the
/// controller did in the last frame, as a mouse and a keyboard.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn play_with_pad(
    time: Res<Time<Real>>,
    pads: Query<&Gamepad>,
    mut windows: Query<(Entity, &mut Window, Option<&mut CursorOptions>), With<PrimaryWindow>>,
    mut pointer: ResMut<PadPointer>,
    mut binds: ResMut<Keybinds>,
    mut wire: Wire,
    jump: Jump,
    screen: Option<Res<State<AppState>>>,
    open: EscSurfaceStates,
    typing: TextInputGuard,
    questions: Query<(), crate::systems::modal_keys::ModalRoots>,
) {
    let Ok((window, mut win, cursor)) = windows.single_mut() else { return };
    let me = &mut *pointer;
    me.keys.clear();
    me.plugged = !pads.is_empty();
    let others = wire.others(&mut me.mouse, &me.trail);
    // A controller works whichever window is in front; we are not.
    let near: Vec<&Gamepad> = pads.iter().filter(|_| win.focused).collect();
    let pushed = |v: Vec2| if v.length() > REST { v.clamp_length_max(1.0) } else { Vec2::ZERO };
    let left = near.iter().map(|p| pushed(p.left_stick())).sum::<Vec2>();
    let right = near.iter().map(|p| pushed(p.right_stick())).sum::<Vec2>();
    let used = near.iter().find(|p| p.get_just_pressed().next().is_some()).copied();
    let stirred = used.or_else(|| near.first().copied().filter(|_| left != Vec2::ZERO || right != Vec2::ZERO));

    let was = binds.pad();
    let now = match stirred {
        Some(pad) => Some(PadMake::of(pad.vendor_id())),
        None if others => None,
        None => was,
    };
    if now != was {
        binds.hold(now);
        if let Some(mut cursor) = cursor {
            cursor.visible = now.is_none();
        }
        if now.is_none() {
            (me.shown, me.on, me.seek, me.dpad) = (false, None, 0, None);
        }
    }
    let scale = win.scale_factor();
    let size = Vec2::new(win.width(), win.height());
    // Let go of what was held, whatever else is going on.
    let gone = |b: &GamepadButton| !near.iter().any(|p| p.pressed(*b)) || near.iter().any(|p| p.just_released(*b));
    let (let_go, held): (Vec<_>, Vec<_>) = std::mem::take(&mut me.held).into_iter().partition(|(b, _)| gone(b));
    me.held = held;
    for (_, does) in &let_go {
        wire.act(window, does, false, &mut me.keys);
    }
    if now.is_none() {
        wire.mark();
        return;
    }

    let on_table = screen.is_some_and(|s| *s.get() == AppState::InGame);
    let jumps = !on_table || typing.typing() || open.topmost().is_some_and(has_buttons);
    let asks = on_table && !jumps && !questions.is_empty();
    let start = me.at.or(me.mouse).unwrap_or(size / 2.0);
    // A question has the keys: its first button is lit, and A presses it.
    if asks && !me.asked || !jumps && me.jumped {
        put_away(me, &mut win, &mut wire, window);
    }
    if jumps && !me.jumped && !me.shown {
        me.seek = SEEK_FRAMES;
    }
    (me.jumped, me.asked) = (jumps, asks);

    // The D-pad.
    let seconds = time.elapsed_secs();
    let pressed = near.iter().flat_map(|p| p.get_just_pressed()).copied().find(|b| arrow(*b).is_some());
    let step = match (pressed, me.dpad) {
        (Some(b), _) => {
            me.dpad = Some((b, seconds + REPEAT_AFTER));
            Some(b)
        }
        (None, Some((b, _))) if !near.iter().any(|p| p.pressed(b)) => {
            me.dpad = None;
            None
        }
        (None, Some((b, at))) if seconds >= at => {
            me.dpad = Some((b, seconds + REPEAT_EVERY));
            Some(b)
        }
        _ => None,
    };
    let mut to = None;
    if let Some((key, logical, way)) = step.and_then(arrow) {
        if jumps {
            let here = me.on.and_then(|e| jump.seen(e)).filter(|_| me.shown);
            let from = here.unwrap_or(Rect::from_center_size(start * scale, Vec2::splat(2.0)));
            let next = jump.best(size * scale, |rect| way_to(from, way, rect));
            // Within a list, the list goes on before what is under it is next.
            let list = (way.x == 0.0).then(|| jump.list_of(me.on, from.center(), way.y > 0.0)).flatten();
            let inside = |e: &Entity| list.is_none_or(|l| jump.seen(*e).is_some_and(|r| l.contains(r.center())));
            match next.filter(inside) {
                _ if me.seek > 0 => {}
                Some(next) => to = Some(next),
                None => {
                    if let Some(list) = list {
                        let by = -way.y * (0.6 * list.height() / scale);
                        scroll(&mut wire, window, by);
                        // The next one is there once it has scrolled.
                        me.dpad = me.dpad.map(|(b, _)| (b, seconds + 0.05));
                    }
                }
            }
            me.shown = true;
        } else {
            put_away(me, &mut win, &mut wire, window);
            // Let go first: held down, it would be one press.
            let does = Does::Type(key, logical);
            wire.act(window, &does, false, &mut me.keys);
            wire.act(window, &does, true, &mut me.keys);
            wire.act(window, &does, false, &mut me.keys);
        }
    }
    // A screen has opened, or what the pointer was on is gone.
    let there = me.on.and_then(|e| jump.seen(e).filter(|rect| jump.hit(rect.center()) == Some(e)));
    if me.on.is_some() && there.is_none() && to.is_none() {
        me.on = None;
        if jumps {
            me.seek = SEEK_FRAMES;
        }
    }
    if me.seek > 0 && jumps && to.is_none() {
        me.seek -= 1;
        to = jump.best(size * scale, |rect| Some(rect.center().distance_squared(start * scale)));
    }

    // The sticks.
    let mut at = start;
    let dt = time.delta_secs().min(0.05);
    if left != Vec2::ZERO {
        let by = left * left.length() * SPEED * (size.y / 1000.0) * dt;
        at = (start + Vec2::new(by.x, -by.y)).clamp(Vec2::ZERO, size - 1.0);
        (me.shown, me.on, me.seek, to) = (true, None, 0, None);
    }
    if let Some(next) = to {
        (me.on, me.shown, me.seek) = (Some(next), true, 0);
    }
    if let Some(rect) = me.on.and_then(|e| jump.seen(e)) {
        at = rect.center() / scale;
    }
    let holds_card = near.iter().any(|p| p.pressed(GamepadButton::LeftTrigger2));
    if right != Vec2::ZERO {
        // The large view of a card scrolls by itself.
        me.shown |= !holds_card;
        scroll(&mut wire, window, right.y * SCROLL_SPEED * dt);
    }
    if me.shown && win.cursor_position() != Some(at) {
        let by = me.at.map(|was| at - was);
        me.at = Some(at);
        me.trail.insert(0, at);
        me.trail.truncate(12);
        // Not seen as a change, which would move the system's pointer.
        win.bypass_change_detection().set_cursor_position(Some(at));
        wire.point(window, at, by);
    }

    for button in near.iter().flat_map(|p| p.get_just_pressed()).copied() {
        if let Some(does) = does(button, me.shown, &binds) {
            wire.act(window, &does, true, &mut me.keys);
            me.held.push((button, does));
        }
    }
    wire.mark();
}

pub(super) fn scroll(wire: &mut Wire, window: Entity, y: f32) {
    let wheel = MouseWheel { unit: MouseScrollUnit::Pixel, x: 0.0, y, window, phase: TouchPhase::Moved };
    wire.wheel.write(wheel);
    wire.all.write(wheel.into());
}

/// The pointer leaves the screen: nothing is under it, and A is Enter.
fn put_away(me: &mut PadPointer, win: &mut Mut<Window>, wire: &mut Wire, window: Entity) {
    if me.shown {
        (me.shown, me.on, me.seek) = (false, None, 0);
        win.bypass_change_detection().set_cursor_position(None);
        // It didn't move: that would take the selection from the keys.
        wire.point(window, Vec2::splat(-1000.0), None);
    }
}

/// Bevy system: the controller's shortcuts, as fresh key presses.
pub fn press_pad_keys(mut pointer: ResMut<PadPointer>, mut keys: ResMut<ButtonInput<KeyCode>>) {
    if pointer.keys.is_empty() {
        return;
    }
    for (key, down) in std::mem::take(&mut pointer.keys) {
        if down { keys.press(key) } else { keys.release(key) }
    }
}

/// The pointer as it is drawn: a ring, or a frame around the button it is on.
#[derive(Component)]
struct PointerMark;

fn draw_pointer(
    mut commands: Commands,
    pointer: Res<PadPointer>,
    jump: Jump,
    scale: Option<Res<UiScale>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut marks: Query<&mut Node, With<PointerMark>>,
) {
    let Ok(window) = windows.single() else { return };
    let Ok(mut mark) = marks.single_mut() else {
        if pointer.shown {
            commands.spawn((
                PointerMark,
                Node { position_type: PositionType::Absolute, border: UiRect::all(Val::Px(3.0)), ..default() },
                BorderColor::all(crate::theme::ACCENT_YELLOW),
                Outline::new(Val::Px(1.5), Val::ZERO, Color::BLACK.with_alpha(0.75)),
                GlobalZIndex(crate::theme::layer::POINTER),
                Pickable::IGNORE,
            ));
        }
        return;
    };
    let ui = scale.map_or(1.0, |s| s.0);
    let (rect, round) = match (pointer.on.and_then(|e| jump.seen(e)), pointer.at) {
        (Some(rect), _) => (rect.inflate(4.0 * window.scale_factor()), 8.0),
        (None, Some(at)) => (Rect::from_center_size(at * window.scale_factor(), Vec2::splat(24.0 * ui * window.scale_factor())), 99.0),
        (None, None) => (Rect::EMPTY, 0.0),
    };
    let px = |v: f32| Val::Px(v / (window.scale_factor() * ui));
    let want = Node {
        display: if pointer.shown { Display::Flex } else { Display::None },
        left: px(rect.min.x),
        top: px(rect.min.y),
        width: px(rect.width()),
        height: px(rect.height()),
        border_radius: BorderRadius::all(Val::Px(round)),
        ..mark.clone()
    };
    mark.set_if_neq(want);
}

/// The controller's shortcuts are in the keyboard input once this has run.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PadKeys;

pub struct GamepadKeysPlugin;

impl Plugin for GamepadKeysPlugin {
    fn build(&self, app: &mut App) {
        // Ahead of what reads keys in this schedule. A key is fresh for one
        // frame: whatever ran first missed it, so B closed nothing and A
        // pressed no button in a prompt, some launches and not others.
        app.init_resource::<PadPointer>()
            .add_systems(
                First,
                play_with_pad.after(bevy::time::TimeSystems).after(MessageUpdateSystems).before(PickingSystems::Input),
            )
            .add_systems(
                PreUpdate,
                press_pad_keys
                    .after(InputSystems)
                    .before(crate::systems::esc::compute_esc_focus)
                    .before(crate::systems::modal_keys::modal_keyboard_nav)
                    .in_set(PadKeys),
            )
            .add_systems(Update, draw_pointer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::gamepad::{GamepadAxis, GamepadConnection, GamepadConnectionEvent, RawGamepadEvent};
    use bevy::input::gamepad::{RawGamepadAxisChangedEvent, RawGamepadButtonChangedEvent};

    /// The whole of it, with a window and a controller plugged in.
    fn app(state: AppState) -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins((bevy::time::TimePlugin, bevy::input::InputPlugin, bevy::state::app::StatesPlugin));
        app.add_message::<CursorMoved>().add_message::<WindowEvent>();
        app.insert_state(state).init_resource::<Keybinds>();
        crate::systems::esc::tests::add_surfaces(&mut app);
        let world = app.world_mut();
        world.init_resource::<crate::systems::chat::ChatInputState>();
        world.init_resource::<crate::systems::debug_console::DebugConsoleState>();
        world.init_resource::<crate::systems::report::ReportState>();
        world.init_resource::<crate::systems::game_over::AutoRematchState>();
        world.init_resource::<PadPointer>();
        world.spawn((Window::default(), PrimaryWindow));
        app.add_systems(First, play_with_pad.after(MessageUpdateSystems));
        app.add_systems(PreUpdate, press_pad_keys.after(InputSystems).in_set(PadKeys));
        app.finish();
        let pad = app.world_mut().spawn_empty().id();
        let connection = GamepadConnection::Connected { name: "Test".into(), vendor_id: Some(0x054c), product_id: None };
        app.world_mut().write_message(GamepadConnectionEvent { gamepad: pad, connection });
        app.update();
        app.update();
        (app, pad)
    }

    fn button(app: &mut App, gamepad: Entity, button: GamepadButton, down: bool) {
        let value = if down { 1.0 } else { 0.0 };
        app.world_mut().write_message(RawGamepadEvent::from(RawGamepadButtonChangedEvent { gamepad, button, value }));
        // Heard in this frame, done in the next.
        app.update();
        app.update();
    }

    fn stick(app: &mut App, gamepad: Entity, value: f32) {
        let axis = GamepadAxis::LeftStickX;
        app.world_mut().write_message(RawGamepadEvent::from(RawGamepadAxisChangedEvent { gamepad, axis, value }));
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(4));
        app.update();
    }

    fn keys(app: &App) -> &ButtonInput<KeyCode> {
        app.world().resource()
    }

    fn clicks(app: &App) -> &ButtonInput<MouseButton> {
        app.world().resource()
    }

    /// On the table the D-pad is the arrows, A is Enter, B is Esc, and the
    /// rest are their shortcuts, on the keys they are on now. The hints name
    /// the buttons until a key is pressed.
    #[test]
    fn on_the_table_it_is_the_keyboard() {
        let (mut app, pad) = app(AppState::InGame);
        app.world_mut().resource_mut::<Keybinds>().set(Action::Pass, KeyCode::KeyJ);
        assert_eq!(app.world().resource::<Keybinds>().label(Action::Pass), "J");
        for (press, key) in [
            (GamepadButton::DPadLeft, KeyCode::ArrowLeft),
            (GamepadButton::South, KeyCode::Enter),
            (GamepadButton::East, KeyCode::Escape),
            (GamepadButton::West, KeyCode::KeyJ),
            (GamepadButton::RightTrigger, KeyCode::KeyA),
            (GamepadButton::LeftTrigger2, KeyCode::AltLeft),
        ] {
            button(&mut app, pad, press, true);
            assert!(keys(&app).just_pressed(key), "{press:?}");
            button(&mut app, pad, press, false);
            assert!(!keys(&app).pressed(key), "{press:?} let go");
        }
        let binds = app.world().resource::<Keybinds>();
        assert_eq!((binds.label(Action::Pass).as_str(), binds.esc()), ("Square", "Circle"));
        assert_eq!(binds.tag(Action::NextTurn), "", "it has no button");

        let window = app.world_mut().query_filtered::<Entity, With<Window>>().single(app.world()).unwrap();
        let typed = Does::Type(KeyCode::KeyQ, Key::Character("q".into()));
        let Does::Type(key_code, logical_key) = typed else { unreachable!() };
        let state = ButtonState::Pressed;
        app.world_mut().write_message(KeyboardInput { key_code, logical_key, state, text: None, repeat: false, window });
        app.update();
        assert_eq!(app.world().resource::<Keybinds>().label(Action::Pass), "J");
    }

    /// The stick brings the pointer, and A clicks with it; the D-pad sends it
    /// away again, and A is Enter.
    #[test]
    fn the_stick_points_and_clicks() {
        let (mut app, pad) = app(AppState::InGame);
        stick(&mut app, pad, 1.0);
        let at = |app: &mut App| app.world_mut().query::<&Window>().single(app.world()).unwrap().cursor_position();
        let first = at(&mut app).unwrap();
        stick(&mut app, pad, 1.0);
        assert!(at(&mut app).unwrap().x > first.x);
        stick(&mut app, pad, 0.0);
        button(&mut app, pad, GamepadButton::South, true);
        assert!(clicks(&app).pressed(MouseButton::Left) && !keys(&app).pressed(KeyCode::Enter));
        button(&mut app, pad, GamepadButton::South, false);
        assert!(!clicks(&app).pressed(MouseButton::Left));

        button(&mut app, pad, GamepadButton::DPadUp, true);
        assert_eq!(at(&mut app), None, "nothing is hovered now");
        button(&mut app, pad, GamepadButton::South, true);
        assert!(!clicks(&app).pressed(MouseButton::Left) && keys(&app).pressed(KeyCode::Enter));
    }

    /// The system's mouse that is brought to where the pointer is hasn't been
    /// moved by anyone; one that turns up elsewhere has.
    #[test]
    fn a_mouse_brought_along_is_not_a_hand_on_it() {
        let (mut app, pad) = app(AppState::InGame);
        let window = app.world_mut().query_filtered::<Entity, With<Window>>().single(app.world()).unwrap();
        let mouse = |app: &mut App, position: Vec2| {
            app.world_mut().write_message(CursorMoved { window, position, delta: None });
            app.update();
            app.world().resource::<Keybinds>().pad().is_some()
        };
        mouse(&mut app, Vec2::new(5.0, 5.0));
        stick(&mut app, pad, 1.0);
        let earlier = app.world().resource::<PadPointer>().at.unwrap();
        stick(&mut app, pad, 1.0);
        stick(&mut app, pad, 0.0);
        assert!(mouse(&mut app, earlier), "an echo");
        assert!(!mouse(&mut app, earlier + 40.0), "a hand");
    }

    /// In a menu the arrows are not pressed: the pointer goes from button to
    /// button there.
    #[test]
    fn in_a_menu_the_d_pad_is_no_key() {
        let (mut app, pad) = app(AppState::Menu);
        button(&mut app, pad, GamepadButton::DPadDown, true);
        assert!(!keys(&app).any_pressed([KeyCode::ArrowDown]));
    }

    /// The next button is the one in line, before a nearer one off to the
    /// side; none is found behind.
    #[test]
    fn a_jump_keeps_its_line() {
        let mut world = World::new();
        let mut at = |x: f32, y: f32, w: f32| (world.spawn_empty().id(), Rect::from_center_size(Vec2::new(x, y), Vec2::new(w, 30.0)));
        // Two columns, the right one half a row lower, and a wide one below.
        let (a, b, c, d, wide) =
            (at(100.0, 100.0, 80.0), at(100.0, 150.0, 80.0), at(200.0, 115.0, 80.0), at(200.0, 165.0, 80.0), at(300.0, 260.0, 500.0));
        let all = [a, b, c, d, wide];
        let go = |from: (Entity, Rect), to: Vec2| {
            let costs = all.iter().filter_map(|(e, rect)| Some((*e, way_to(from.1, to, rect)?)));
            costs.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(e, _)| e)
        };
        assert_eq!(go(a, Vec2::Y), Some(b.0));
        assert_eq!(go(a, Vec2::X), Some(c.0));
        assert_eq!(go(b, Vec2::Y), Some(wide.0));
        assert_eq!(go(d, Vec2::NEG_Y), Some(c.0));
        assert_eq!(go(d, Vec2::NEG_X), Some(b.0));
        assert_eq!(go(a, Vec2::NEG_Y), None);
        assert_eq!(go(a, Vec2::NEG_X), None);
    }
}
