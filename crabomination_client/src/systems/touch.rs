//! Playing with the fingers, on a phone, a tablet or a touch screen. A finger is the
//! mouse, so no screen has to know about it:
//!
//! * A tap points and clicks. On a card in the hand the first one only points, which
//!   lifts it to be read, and the second plays it.
//! * A finger that moves scrolls the list it is on, or drags with the button down:
//!   a card onto the table, an attacker to whom it attacks.
//! * A finger that stays shows the card under it large, for as long as it stays.
//! * Two fingers together are the right button: a card's other ways to be played.
//!
//! What they do goes in as the window's own messages would, at the start of a frame,
//! as a controller's does (`systems::gamepad`). In a browser the page has the keyboard
//! of the phone brought up over a field that is written in ([`keyboard`], `web/touch.js`).

use std::collections::VecDeque;

use bevy::ecs::message::{MessageCursor, MessageUpdateSystems};
use bevy::input::ButtonState;
use bevy::input::mouse::MouseButtonInput;
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::picking::PickingSystems;
use bevy::picking::input::PointerInputSettings;
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, RequestRedraw, WindowEvent};

use super::esc::{EscSurface, EscSurfaceStates};
use super::gamepad::{Does, Jump, Wire, scroll};
use super::hover_tip::HoverTipPopup;
use super::ui::PeekPopup;
use crate::card::{CardHovered, HandCard};
use crate::keybinds::Keybinds;
use crate::theme::{self, UiFonts};
use crate::ui_button::{Button, Interaction};

/// How far a finger may stray, in the window's pixels, and still tap.
const SLOP: f32 = 12.0;
/// How long one stays before it is held, in seconds.
const HOLD: f32 = 0.42;
/// What a list that was thrown keeps of its speed after a second.
const GLIDE: f32 = 0.04;
/// Slower than this, in pixels a second, it stands.
const STANDS: f32 = 30.0;

/// The fingers on the screen, as far as the game has made something of them.
#[derive(Resource, Default)]
pub struct Fingers {
    /// The one that points.
    first: Option<Finger>,
    /// Another came down beside it.
    two: bool,
    /// What is left to do, a frame each: what is under a pointer is known a frame
    /// after it was put there.
    todo: VecDeque<Do>,
    /// The hand card that was tapped once.
    chosen: Option<Entity>,
    /// A list on its way still: how fast.
    glide: f32,
    /// Keys to press and let go this frame.
    keys: Vec<(KeyCode, bool)>,
    /// Where the pointer was put, and what the window had said by then
    /// ([`mouse_as_finger`]).
    pointer: Option<Vec2>,
    wrote: MessageCursor<WindowEvent>,
    real: Option<Vec2>,
    /// The screen has been touched: the hints are about fingers, and small ones have
    /// larger buttons.
    pub in_use: bool,
    /// It was touched, and that isn't dealt with yet.
    touched: bool,
    /// A panel that was too large for the screen, and how much smaller everything is for
    /// it.
    large: Option<(Entity, f32)>,
}

impl Fingers {
    /// How much smaller everything is than it might be, for all of it to fit.
    pub fn fit(&self) -> f32 {
        self.large.map_or(1.0, |(_, fit)| fit)
    }
}

struct Finger {
    id: u64,
    from: Vec2,
    at: Vec2,
    since: f32,
    does: What,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    /// It has just come down.
    Rests,
    Scrolls { speed: f32 },
    Drags,
    Holds,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Do {
    Point(Vec2),
    Press(MouseButton),
    Release(MouseButton),
    /// Off the screen: there is no pointer between two taps.
    Leave,
    /// See what a tap was on, and click it.
    Tap,
    /// A key goes down, or up.
    Key(KeyCode, bool),
}

/// What a finger that has moved so far does: scroll the list that is there, or drag.
fn moved(from: Vec2, to: Vec2, list: impl Fn(bool) -> bool) -> Option<What> {
    let way = to - from;
    if way.length() < SLOP {
        return None;
    }
    let upright = way.y.abs() > way.x.abs();
    Some(if upright && list(way.y < 0.0) { What::Scrolls { speed: 0.0 } } else { What::Drags })
}

/// Bevy system, before anything reads the window's messages: what the fingers did in
/// the last frame, as a mouse.
pub fn play_by_touch(
    time: Res<Time<Real>>,
    mut touches: ResMut<Messages<TouchInput>>,
    mut windows: Query<(Entity, &mut Window), With<PrimaryWindow>>,
    mut fingers: ResMut<Fingers>,
    mut binds: ResMut<Keybinds>,
    mut wire: Wire,
    jump: Jump,
    hand: Query<Entity, (With<HandCard>, With<CardHovered>)>,
    read: Query<(), Or<(With<PeekPopup>, With<HoverTipPopup>)>>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let Ok((window, mut win)) = windows.single_mut() else { return };
    let me = &mut *fingers;
    me.keys.clear();
    // The mouse beside a touch screen, or a controller.
    if me.in_use && wire.clicked() {
        me.in_use = false;
    }
    if binds.fingers() != me.in_use {
        binds.touch(me.in_use);
    }
    let now = time.elapsed_secs();
    let dt = time.delta_secs().clamp(0.001, 0.05);
    let scale = win.scale_factor();
    let mut by = 0.0;
    // Nothing else is to make something of them: they would click twice.
    for touch in touches.drain().collect::<Vec<_>>() {
        me.touched = true;
        let at = touch.position;
        match (touch.phase, &mut me.first) {
            (TouchPhase::Started, None) => {
                me.glide = 0.0;
                me.two = false;
                me.first = Some(Finger { id: touch.id, from: at, at, since: now, does: What::Rests });
                me.todo.push_back(Do::Point(at));
            }
            (TouchPhase::Started, Some(first)) => me.two |= first.does == What::Rests,
            (TouchPhase::Moved, Some(first)) if first.id == touch.id => {
                let step = at - first.at;
                first.at = at;
                if first.does == What::Rests && !me.two {
                    let list = |down| jump.list_of(None, first.from * scale, down).is_some();
                    if let Some(does) = moved(first.from, at, list) {
                        first.does = does;
                        if does == What::Drags {
                            me.todo.push_back(Do::Press(MouseButton::Left));
                        }
                    }
                }
                match &mut first.does {
                    What::Scrolls { speed } => {
                        by += step.y;
                        *speed = 0.7 * *speed + 0.3 * step.y / dt;
                    }
                    What::Drags | What::Holds => {
                        // Only where it is now.
                        if let Some(Do::Point(last)) = me.todo.back_mut() {
                            *last = at;
                        } else {
                            me.todo.push_back(Do::Point(at));
                        }
                    }
                    What::Rests => {}
                }
            }
            (TouchPhase::Ended | TouchPhase::Canceled, Some(first)) if first.id == touch.id => {
                let canceled = touch.phase == TouchPhase::Canceled;
                match first.does {
                    What::Rests if canceled => me.todo.push_back(Do::Leave),
                    What::Rests if me.two => {
                        me.todo.extend([Do::Press(MouseButton::Right), Do::Release(MouseButton::Right)]);
                    }
                    What::Rests => me.todo.push_back(Do::Tap),
                    What::Drags => me.todo.extend([Do::Point(at), Do::Release(MouseButton::Left), Do::Leave]),
                    What::Holds => {
                        me.keys.push((KeyCode::AltLeft, false));
                        // A slow tap on a button that had nothing to show.
                        let pressed = !canceled && read.is_empty() && jump.hit(at * scale).is_some();
                        me.todo.push_back(if pressed { Do::Tap } else { Do::Leave });
                    }
                    What::Scrolls { speed } => me.glide = if canceled { 0.0 } else { speed },
                }
                me.first = None;
            }
            _ => {}
        }
    }
    if let Some(first) = me.first.as_mut().filter(|f| f.does == What::Rests && !me.two && now - f.since > HOLD) {
        first.does = What::Holds;
        me.keys.push((KeyCode::AltLeft, true));
    }
    if me.glide != 0.0 {
        by += me.glide * dt;
        me.glide *= GLIDE.powf(dt);
        if me.glide.abs() < STANDS {
            me.glide = 0.0;
        }
    }
    if by != 0.0 {
        scroll(&mut wire, window, by);
    }

    let pointer = &mut me.pointer;
    let mut put = |at: Option<Vec2>, wire: &mut Wire| {
        *pointer = at;
        // Not seen as a change, which would move the system's pointer.
        win.bypass_change_detection().set_cursor_position(at);
        wire.point(window, at.unwrap_or(Vec2::splat(-1000.0)), None);
    };
    match me.todo.pop_front() {
        Some(Do::Point(at)) => put(Some(at), &mut wire),
        Some(Do::Press(button)) => wire.act(window, &Does::Click(button), true, &mut me.keys),
        Some(Do::Release(button)) => wire.act(window, &Does::Click(button), false, &mut me.keys),
        Some(Do::Leave) => put(None, &mut wire),
        Some(Do::Tap) => {
            let on = win.cursor_position().and_then(|at| jump.hit(at * scale));
            let card = hand.iter().next().filter(|_| on.is_none());
            if card.is_some() && me.chosen != card {
                me.chosen = card;
            } else {
                me.chosen = None;
                me.todo.push_front(Do::Release(MouseButton::Left));
                me.todo.push_front(Do::Press(MouseButton::Left));
                // A button that was pressed isn't pointed at any more, nor a card that was
                // played, whose large picture would be over what it is aimed at. What is
                // on the table can be read until something else is touched.
                if on.is_some() || card.is_some() {
                    me.todo.insert(2, Do::Leave);
                }
            }
        }
        Some(Do::Key(key, down)) => me.keys.push((key, down)),
        None => {}
    }
    wire.mark();
    // Not before the first tap is through: what it was meant for would grow and move
    // from under it.
    if me.touched && me.first.is_none() && me.todo.is_empty() {
        me.touched = false;
        me.in_use = true;
    }
    // The clock runs for a finger that stays, though nothing on the screen moves.
    let waits = me.first.as_ref().is_some_and(|f| f.does == What::Rests);
    if waits || !me.todo.is_empty() || me.glide != 0.0 {
        redraw.write(RequestRedraw);
    }
}

/// The button that does what Esc does with a keyboard, and what it says.
#[derive(Component)]
pub struct CancelButton(&'static str);

/// Bevy system: a button to let go of what is under way on the table: a spell that is
/// aimed, the blocker that was picked, a menu that has no button of its own.
fn offer_cancel(
    mut commands: Commands,
    open: EscSurfaceStates,
    binds: Res<Keybinds>,
    fonts: Res<UiFonts>,
    mut fingers: ResMut<Fingers>,
    buttons: Query<(Entity, Ref<Interaction>, &CancelButton)>,
    mut pressed: Local<Option<EscSurface>>,
) {
    use EscSurface as S;
    let what = open.topmost().filter(|_| binds.fingers());
    // The tap itself may have let go of it already; then Esc would open the menu.
    if let Some(was) = pressed.take()
        && what == Some(was)
    {
        fingers.todo.extend([Do::Key(KeyCode::Escape, true), Do::Key(KeyCode::Escape, false)]);
    }
    // Those have one.
    let what = what.filter(|what| !matches!(what, S::PauseMenu | S::DecisionPrompt | S::CursorSelection));
    let says = if open.skips() { "Skip" } else { "Cancel" };
    let Ok((button, interaction, said)) = buttons.single() else {
        if what.is_some() {
            let bg = theme::BUTTON_DANGER_BG;
            commands
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        // Under the turn's steps.
                        top: Val::Px(78.0),
                        left: Val::Px(10.0),
                        padding: UiRect::axes(Val::Px(18.0), Val::Px(9.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        ..default()
                    },
                    BackgroundColor(bg),
                    GlobalZIndex(theme::layer::BANNER),
                    Button,
                    CancelButton(says),
                    super::game_ui::InGameRoot,
                ))
                .with_child((Text::new(says), fonts.tf(15.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE));
        }
        return;
    };
    if interaction.is_changed() && *interaction == Interaction::Pressed {
        *pressed = what;
    }
    if what.is_none() || said.0 != says {
        commands.entity(button).despawn();
    }
}

/// Bevy system: while something is open that is larger than the screen, and can't be
/// scrolled, all of it is made smaller. On a small one everything is drawn larger than
/// there is room for a panel like the settings (`theme::touch_scale_for`).
fn fit_the_screen(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut fingers: ResMut<Fingers>,
    nodes: Query<(Entity, &ComputedNode, &InheritedVisibility, Option<&ChildOf>)>,
    parents: Query<(&Node, Option<&ChildOf>)>,
) {
    let Ok(window) = windows.single() else { return };
    if !fingers.in_use {
        return;
    }
    if let Some((panel, _)) = fingers.large
        && nodes.get(panel).is_ok_and(|(_, node, seen, _)| seen.get() && !node.is_empty())
    {
        return;
    }
    let room = window.physical_size().as_vec2();
    let scrolls = |above: Option<&ChildOf>| {
        let mut above = above.map(ChildOf::parent);
        while let Some((node, next)) = above.and_then(|parent| parents.get(parent).ok()) {
            if node.overflow.y != OverflowAxis::Visible {
                return true;
            }
            above = next.map(ChildOf::parent);
        }
        false
    };
    let largest = nodes
        .iter()
        .filter(|(_, node, seen, parent)| seen.get() && node.size().y > room.y + 1.0 && !scrolls(*parent))
        .map(|(entity, node, ..)| (entity, (room.y / node.size().y).max(0.4)))
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if fingers.large != largest {
        fingers.large = largest;
    }
}

/// Bevy system: a held finger holds the key of the large view.
fn press_keys(mut fingers: ResMut<Fingers>, mut keys: ResMut<ButtonInput<KeyCode>>) {
    if fingers.keys.is_empty() {
        return;
    }
    for (key, down) in std::mem::take(&mut fingers.keys) {
        if down { keys.press(key) } else { keys.release(key) }
    }
}

/// Bevy system (`--touch`): the mouse, with its button down, is a finger.
fn mouse_as_finger(
    mut windows: Query<(Entity, &mut Window), With<PrimaryWindow>>,
    mut all: ResMut<Messages<WindowEvent>>,
    mut moves: ResMut<Messages<CursorMoved>>,
    mut clicks: ResMut<Messages<MouseButtonInput>>,
    mut touches: ResMut<Messages<TouchInput>>,
    mut fingers: ResMut<Fingers>,
    mut mouse: Local<(Vec2, bool)>,
) {
    let Ok((window, mut win)) = windows.single_mut() else { return };
    let (at, down) = &mut *mouse;
    // Those since the last frame wrote its own.
    let events: Vec<WindowEvent> = fingers.wrote.read(&all).cloned().collect();
    all.clear();
    let mut touch = |phase, position| {
        touches.write(TouchInput { phase, position, window, force: None, id: 0 });
    };
    for event in events {
        match event {
            WindowEvent::CursorMoved(to) => {
                *at = to.position;
                if *down {
                    touch(TouchPhase::Moved, *at);
                }
            }
            WindowEvent::MouseButtonInput(click) => {
                *down = click.state == ButtonState::Pressed;
                touch(if *down { TouchPhase::Started } else { TouchPhase::Ended }, *at);
            }
            other => _ = all.write(other),
        }
    }
    fingers.real = Some(*at);
    moves.clear();
    clicks.clear();
    win.bypass_change_detection().set_cursor_position(fingers.pointer);
}

fn mark_own(all: Res<Messages<WindowEvent>>, mut fingers: ResMut<Fingers>) {
    fingers.wrote = all.get_cursor_current();
}

/// What the window says at the end of a frame is where the system's pointer is moved to.
fn leave_the_mouse(mut windows: Query<&mut Window, With<PrimaryWindow>>, fingers: Res<Fingers>) {
    if let Ok(mut win) = windows.single_mut() {
        win.bypass_change_detection().set_cursor_position(fingers.real);
    }
}

pub struct TouchPlugin;

impl Plugin for TouchPlugin {
    fn build(&self, app: &mut App) {
        let mouse_plays = app.world().get_resource::<crate::layout_harness::HarnessArgs>().is_some_and(|args| args.touch);
        #[cfg(target_arch = "wasm32")]
        let in_use = keyboard::is_a_phone();
        #[cfg(not(target_arch = "wasm32"))]
        let in_use = mouse_plays;
        app.insert_resource(Fingers { in_use, ..default() })
            .insert_resource(PointerInputSettings { is_touch_enabled: false, is_mouse_enabled: true })
            .add_systems(
                First,
                play_by_touch
                    .after(bevy::time::TimeSystems)
                    .after(MessageUpdateSystems)
                    .after(super::gamepad::play_with_pad)
                    .before(PickingSystems::Input),
            )
            .add_systems(
                PreUpdate,
                press_keys
                    .after(bevy::input::InputSystems)
                    .before(crate::systems::esc::compute_esc_focus)
                    .before(crate::systems::modal_keys::modal_keyboard_nav),
            );
        app.add_systems(Update, (fit_the_screen, offer_cancel.run_if(in_state(crate::menu::AppState::InGame))));
        if mouse_plays {
            app.add_systems(
                First,
                (
                    mouse_as_finger.after(MessageUpdateSystems).before(super::gamepad::play_with_pad).before(play_by_touch),
                    mark_own.after(play_by_touch),
                ),
            )
            .add_systems(PostUpdate, leave_the_mouse);
        }
        #[cfg(target_arch = "wasm32")]
        app.add_systems(PostUpdate, keyboard::tell);
    }
}

/// The keyboard of a phone or a tablet, which only the page can bring up, and only while
/// it hears of a finger itself: it is told where there is something to write in.
#[cfg(target_arch = "wasm32")]
mod keyboard {
    use bevy::prelude::*;
    use bevy::ui::{ComputedNode, UiGlobalTransform};
    use wasm_bindgen::{JsCast, JsValue};

    use super::Fingers;
    use crate::systems::input_guard::TextInputGuard;
    use crate::ui_kit::{FieldFocus, TextField};

    /// Whether fingers are what there is to point with, by what the page says.
    pub(super) fn is_a_phone() -> bool {
        js_sys::Reflect::get(&js_sys::global(), &"fingers".into()).is_ok_and(|said| said.is_truthy())
    }

    pub(super) fn tell(
        fingers: Res<Fingers>,
        guard: TextInputGuard,
        focus: Res<FieldFocus>,
        chat: Res<crate::systems::chat::ChatInputState>,
        fields: Query<(Entity, &TextField, &ComputedNode, &UiGlobalTransform, &InheritedVisibility)>,
        mut told: Local<(String, bool)>,
    ) {
        if !fingers.in_use {
            return;
        }
        let place = |(entity, field, node, at, seen): (Entity, &TextField, &ComputedNode, &UiGlobalTransform, &InheritedVisibility)| {
            let (half, to_css) = (node.size() / 2.0, node.inverse_scale_factor());
            let (min, max) = ((at.translation - half) * to_css, (at.translation + half) * to_css);
            let is_it = focus.0 == Some(entity);
            (seen.get() && !node.is_empty()).then(|| (min.x, min.y, max.x, max.y, field.text.clone(), is_it))
        };
        let there: Vec<_> = fields.iter().filter_map(place).collect();
        let there = serde_json::to_string(&there).unwrap_or_default();
        if there != told.0 {
            told.0 = there;
            let _ = js_sys::Reflect::set(&js_sys::global(), &"fields".into(), &told.0.as_str().into());
        }
        let typing = guard.typing();
        if typing != told.1 {
            told.1 = typing;
            let had = focus.0.and_then(|e| fields.get(e).ok()).map(|(_, field, ..)| field.text.clone());
            let had = had.unwrap_or_else(|| if chat.open { chat.buffer.clone() } else { String::new() });
            let hear = js_sys::Reflect::get(&js_sys::global(), &"typing".into()).unwrap_or(JsValue::NULL);
            if let Some(hear) = hear.dyn_ref::<js_sys::Function>() {
                let _ = hear.call2(&JsValue::NULL, &typing.into(), &had.into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::mouse::MouseWheel;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    struct Screen(App);

    #[derive(Resource, Default)]
    struct Heard(Vec<String>);

    fn listen(
        mut moves: MessageReader<CursorMoved>,
        mut clicks: MessageReader<MouseButtonInput>,
        mut wheel: MessageReader<MouseWheel>,
        keys: Res<ButtonInput<KeyCode>>,
        mut heard: ResMut<Heard>,
    ) {
        let heard = &mut heard.0;
        if keys.just_pressed(KeyCode::AltLeft) {
            heard.push("large".into());
        }
        if keys.just_released(KeyCode::AltLeft) {
            heard.push("small".into());
        }
        heard.extend(moves.read().map(|m| format!("at {}", m.position.x)));
        heard.extend(clicks.read().map(|c| {
            let button = if c.button == MouseButton::Left { "left" } else { "right" };
            format!("{button} {}", if c.state == ButtonState::Pressed { "down" } else { "up" })
        }));
        heard.extend(wheel.read().map(|w| format!("scroll {}", w.y.signum())));
    }

    impl Screen {
        fn new() -> Self {
            let mut app = App::new();
            app.add_plugins((bevy::time::TimePlugin, bevy::input::InputPlugin))
                .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)))
                .init_resource::<Heard>()
                .init_resource::<Fingers>()
                .init_resource::<Keybinds>()
                .add_message::<CursorMoved>()
                .add_message::<bevy::window::WindowEvent>()
                .add_message::<RequestRedraw>()
                .add_systems(First, play_by_touch.after(bevy::time::TimeSystems).after(MessageUpdateSystems))
                .add_systems(PreUpdate, press_keys.after(bevy::input::InputSystems))
                .add_systems(Update, listen);
            app.world_mut().spawn((Window::default(), PrimaryWindow));
            app.update();
            Screen(app)
        }

        fn touch(&mut self, phase: TouchPhase, id: u64, x: f32, y: f32) {
            let mut windows = self.0.world_mut().query_filtered::<Entity, With<PrimaryWindow>>();
            let window = windows.single(self.0.world()).unwrap();
            self.0.world_mut().write_message(TouchInput { phase, position: Vec2::new(x, y), window, force: None, id });
            self.0.update();
        }

        /// What was heard since the last time, some frames on.
        fn heard(&mut self) -> Vec<String> {
            (0..5).for_each(|_| self.0.update());
            std::mem::take(&mut self.0.world_mut().resource_mut::<Heard>().0)
        }
    }

    use TouchPhase::{Ended, Moved, Started};

    #[test]
    fn a_tap_is_a_click_and_two_fingers_the_right_button() {
        let mut screen = Screen::new();
        screen.touch(Started, 7, 40.0, 50.0);
        screen.touch(Moved, 7, 44.0, 52.0);
        screen.touch(Ended, 7, 44.0, 52.0);
        assert_eq!(screen.heard(), ["at 40", "left down", "left up"]);
        screen.touch(Started, 7, 40.0, 50.0);
        screen.touch(Started, 8, 90.0, 50.0);
        screen.touch(Ended, 7, 40.0, 50.0);
        screen.touch(Ended, 8, 90.0, 50.0);
        assert_eq!(screen.heard(), ["at 40", "right down", "right up"]);
    }

    #[test]
    fn a_finger_that_moves_drags_and_one_that_stays_shows_the_card() {
        let mut screen = Screen::new();
        screen.touch(Started, 1, 40.0, 50.0);
        screen.touch(Moved, 1, 80.0, 50.0);
        screen.touch(Moved, 1, 120.0, 50.0);
        screen.touch(Ended, 1, 130.0, 50.0);
        assert_eq!(screen.heard(), ["at 40", "left down", "at 120", "at 130", "left up", "at -1000"]);
        screen.touch(Started, 1, 40.0, 50.0);
        assert_eq!(screen.heard(), ["at 40", "large"]);
        screen.touch(Ended, 1, 40.0, 50.0);
        assert_eq!(screen.heard(), ["small", "at -1000"]);
    }

    /// The first tap on a card in the hand is to read it.
    #[test]
    fn a_hand_card_is_played_with_the_second_tap() {
        let mut screen = Screen::new();
        let card = screen.0.world_mut().spawn((HandCard { slot: 0 }, CardHovered)).id();
        let tap = |screen: &mut Screen| {
            screen.touch(Started, 1, 40.0, 50.0);
            screen.touch(Ended, 1, 40.0, 50.0);
            screen.heard()
        };
        assert_eq!(tap(&mut screen), ["at 40"]);
        assert_eq!(tap(&mut screen), ["at 40", "left down", "left up", "at -1000"]);
        // Another card is another one to read.
        assert_eq!(tap(&mut screen), ["at 40"]);
        screen.0.world_mut().despawn(card);
        screen.0.world_mut().spawn((HandCard { slot: 1 }, CardHovered));
        assert_eq!(tap(&mut screen), ["at 40"]);
    }

    #[test]
    fn a_list_scrolls_and_what_is_beside_it_is_dragged() {
        let from = Vec2::new(100.0, 100.0);
        let (up, down) = (Vec2::new(100.0, 60.0), Vec2::new(104.0, 140.0));
        assert_eq!(moved(from, Vec2::new(105.0, 95.0), |_| true), None, "it only trembled");
        assert_eq!(moved(from, up, |down| down), Some(What::Scrolls { speed: 0.0 }));
        assert_eq!(moved(from, down, |down| down), Some(What::Drags), "it is at its top already");
        assert_eq!(moved(from, Vec2::new(150.0, 90.0), |_| true), Some(What::Drags));
    }
}
