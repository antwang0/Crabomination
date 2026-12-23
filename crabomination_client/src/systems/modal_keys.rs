//! Keyboard play inside modals: while a decision prompt (or a picker, a
//! card's menu, or the game-over screen) is up, Tab / the arrows move a focus
//! ring across its buttons and Enter or Space presses the focused one. Cards
//! to pick out of the viewer's own hand come before the buttons: the focused
//! one is the table cursor's, and Enter picks or unpicks it
//! (`handle_card_pick_hand_click`).
//!
//! The 3-D selection cursor (`kb_cursor`) stands down while a modal is up,
//! so the same keys never drive both. A press is the button's own
//! `Interaction::Pressed` for exactly one frame, set right after
//! `ui_button`'s pointer pass, so every existing click handler answers a
//! key exactly as it answers a click.

use bevy::prelude::*;

use crate::systems::decision_ui::hand_picks;
use crate::systems::kb_cursor::{KbSelection, KeyboardCursor};
use crate::systems::reactions::ReactionPanel;
use crate::ui_button::{Button, Interaction};

/// The focused modal button, and the one a key pressed last frame (to
/// release).
#[derive(Resource, Default)]
pub struct ModalFocus {
    pub focused: Option<Entity>,
    pressed: Option<Entity>,
}

/// The button the ring starts on, where that isn't a modal's first.
#[derive(Component)]
pub struct StartHere;

/// The modal roots keyboard focus walks.
pub type ModalRoots = Or<(
    With<crate::systems::decision_ui::DecisionModal>,
    With<crate::systems::decision_ui::ModalCastModal>,
    With<crate::systems::game_ui::AltCastModal>,
    With<crate::systems::game_ui::PayTimesModal>,
    With<crate::systems::game_ui::SplitCastModal>,
    With<crate::systems::game_ui::SpreeModal>,
    With<crate::systems::game_ui::HelperTapModal>,
    With<crate::systems::game_ui::AbilityMenu>,
    With<crate::systems::game_ui::hand_menu::HandMenu>,
    With<crate::systems::game_over::GameOverModalRoot>,
    With<crate::systems::intro::IntroPanel>,
    With<crate::lesson::panel::WaitsForNext>,
    With<ReactionPanel>,
)>;

/// Whether a keyboard-walkable modal is up — `kb_cursor` yields then.
pub fn modal_open(roots: &Query<(), ModalRoots>) -> bool {
    !roots.is_empty()
}

/// `root`'s buttons, depth first in spawn order (reading order). Not `root`
/// itself: one that is a `Button` is the dim behind the panel, there to take
/// the clicks that miss it, and the ring started on it unseen.
fn buttons_under(root: Entity, children: &Query<&Children>, buttons: &Query<(), With<Button>>, out: &mut Vec<Entity>) {
    if let Ok(kids) = children.get(root) {
        for &kid in kids {
            if buttons.contains(kid) {
                out.push(kid);
            }
            buttons_under(kid, children, buttons, out);
        }
    }
}

/// Step `current` through `list` by `delta` (wrapping); the first one when
/// nothing is focused yet.
fn step(list: &[Entity], current: Option<Entity>, delta: isize) -> Option<Entity> {
    if list.is_empty() {
        return None;
    }
    let at = current.and_then(|c| list.iter().position(|e| *e == c));
    let n = list.len() as isize;
    let next = match at {
        Some(i) => (i as isize + delta).rem_euclid(n),
        None => 0,
    };
    Some(list[next as usize])
}

#[allow(clippy::too_many_arguments)]
pub fn modal_keyboard_nav(
    mut commands: Commands,
    keyboard: Res<ButtonInput<KeyCode>>,
    text_input: crate::systems::input_guard::TextInputGuard,
    roots: Query<Entity, ModalRoots>,
    reactions: Query<Entity, With<ReactionPanel>>,
    children: Query<&Children>,
    buttons: Query<(), With<Button>>,
    start: Query<(), With<StartHere>>,
    mut interactions: Query<&mut Interaction>,
    mut focus: ResMut<ModalFocus>,
    view: Res<crate::net_plugin::CurrentView>,
    hand: Query<(Entity, &crate::card::GameCardId, &crate::card::HandCard)>,
    mut cursor: ResMut<KeyboardCursor>,
) {
    // Release last frame's key press, so a handler sees one press.
    if let Some(e) = focus.pressed.take()
        && let Ok(mut i) = interactions.get_mut(e)
        && *i == Interaction::Pressed
    {
        *i = Interaction::None;
    }
    // The reactions open over whatever else is up, and have the keys alone.
    let on_top = reactions.iter().next();
    let modals = roots.iter().filter(|root| on_top.is_none_or(|top| top == *root));
    let picks = view.0.as_ref().filter(|_| !roots.is_empty() && on_top.is_none()).map(hand_picks).unwrap_or_default();
    // Left to right as they are fanned, which is not the order the server
    // holds them in.
    let mut fan: Vec<_> = hand.iter().filter(|(_, card, _)| picks.contains(&card.0)).collect();
    fan.sort_by_key(|(_, _, at)| at.slot);
    let mut list: Vec<Entity> = fan.into_iter().map(|(e, ..)| e).collect();
    for root in modals {
        buttons_under(root, &children, &buttons, &mut list);
    }
    if list.is_empty() {
        if let Some(old) = focus.focused.take() {
            commands.entity(old).try_remove::<Outline>();
        }
        return;
    }
    if text_input.typing() {
        return;
    }
    let shift = keyboard.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let delta = if keyboard.just_pressed(KeyCode::Tab) {
        Some(if shift { -1 } else { 1 })
    } else if keyboard.any_just_pressed([KeyCode::ArrowDown, KeyCode::ArrowRight]) {
        Some(1)
    } else if keyboard.any_just_pressed([KeyCode::ArrowUp, KeyCode::ArrowLeft]) {
        Some(-1)
    } else {
        None
    };
    let stale = focus.focused.is_none_or(|f| !list.contains(&f));
    let next = match (delta, stale) {
        (Some(d), _) => step(&list, focus.focused.filter(|_| !stale), d),
        (None, true) => list.iter().copied().find(|e| start.contains(*e)).or_else(|| step(&list, None, 0)),
        (None, false) => focus.focused,
    };
    if next != focus.focused {
        if let Some(old) = focus.focused {
            commands.entity(old).try_remove::<Outline>();
        }
        if let Some(new) = next {
            commands.entity(new).insert(Outline::new(Val::Px(2.0), Val::Px(1.0), crate::theme::ACCENT_YELLOW));
        }
        focus.focused = next;
        if let Some((_, card, _)) = next.and_then(|e| hand.get(e).ok()) {
            cursor.selection = Some(KbSelection::Hand(card.0));
        } else if !picks.is_empty() {
            cursor.selection = None;
        }
    }
    if keyboard.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space])
        && let Some(f) = focus.focused
        && let Ok(mut i) = interactions.get_mut(f)
    {
        *i = Interaction::Pressed;
        focus.pressed = Some(f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_steps_and_wraps() {
        let list: Vec<Entity> = (1..=3).map(Entity::from_raw_u32).map(Option::unwrap).collect();
        assert_eq!(step(&list, None, 1), Some(list[0]), "the first press lands on the first button");
        assert_eq!(step(&list, Some(list[0]), 1), Some(list[1]));
        assert_eq!(step(&list, Some(list[2]), 1), Some(list[0]), "wraps forward");
        assert_eq!(step(&list, Some(list[0]), -1), Some(list[2]), "wraps back");
        assert_eq!(step(&[], None, 1), None);
    }

    /// The ring starts on a button the player can see, never on the dim
    /// behind the panel (a `Button` too, to take the clicks that miss it),
    /// and cards to pick from the hand come before the buttons.
    #[test]
    fn the_ring_starts_on_the_panel_or_the_hand() {
        use crate::card::{GameCardId, HandCard};
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::systems::chat::ChatInputState>()
            .init_resource::<crate::systems::debug_console::DebugConsoleState>()
            .init_resource::<crate::systems::export_prompt::ExportPromptState>()
            .init_resource::<crate::systems::game_over::AutoRematchState>()
            .init_resource::<crate::net_plugin::CurrentView>()
            .init_resource::<KeyboardCursor>()
            .init_resource::<ModalFocus>()
            .add_systems(Update, modal_keyboard_nav);
        let root = app.world_mut().spawn((crate::systems::decision_ui::DecisionModal, Button, Interaction::None)).id();
        let ok = app.world_mut().spawn((Button, Interaction::None, ChildOf(root))).id();
        app.update();
        assert_eq!(app.world().resource::<ModalFocus>().focused, Some(ok));
        // Or on the one that says so, in the next one to open.
        app.world_mut().entity_mut(root).despawn();
        let root = app.world_mut().spawn((crate::systems::decision_ui::DecisionModal, Button, Interaction::None)).id();
        let ok = app.world_mut().spawn((Button, Interaction::None, ChildOf(root))).id();
        let main = app.world_mut().spawn((Button, Interaction::None, StartHere, ChildOf(root))).id();
        app.update();
        assert_eq!(app.world().resource::<ModalFocus>().focused, Some(main));
        app.world_mut().entity_mut(main).despawn();
        app.update();
        assert_eq!(app.world().resource::<ModalFocus>().focused, Some(ok));

        let mut g = crabomination::game::two_player_game();
        // Fanned the other way round from the hand's own order.
        let hand: Vec<_> = (0..2).map(|_| g.add_card_to_hand(0, crabomination::catalog::grizzly_bears())).collect();
        let mut cv = crabomination::server::view::project(&g, 0);
        cv.pending_decision = Some(crabomination::net::PendingDecisionView {
            acting_player: 0,
            decision: Some(crabomination::net::DecisionWire::PutOnLibrary {
                player: 0,
                count: 1,
                hand: hand.iter().map(|id| (*id, "A card".into())).collect(),
                bottom: false,
            }),
            cancellable: false,
            source_name: None,
        });
        let fanned = [1, 0].map(|slot| app.world_mut().spawn((HandCard { slot: 1 - slot }, GameCardId(hand[slot]))).id());
        app.world_mut().resource_mut::<crate::net_plugin::CurrentView>().0 = Some(cv);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ArrowLeft);
        app.update();
        assert_eq!(app.world().resource::<ModalFocus>().focused, Some(fanned[1]), "left of the first button is the hand");
        assert_eq!(app.world().resource::<KeyboardCursor>().selection, Some(KbSelection::Hand(hand[0])));
    }
}

/// Hold [`PeekBoard`](crate::keybinds::Action::PeekBoard) (J) to see the
/// table under a decision prompt: every [`DecisionModal`] hides while the
/// key is down and comes back on release. A scry, search or order modal
/// covers both creature rows, and the answer can hang on what is there
/// (2026-11-27 backlog read). Hidden nodes don't take the pointer, so the
/// modal can't be clicked blind; its keyboard focus waits underneath.
///
/// [`DecisionModal`]: crate::systems::decision_ui::DecisionModal
pub fn peek_under_decision_modals(
    keyboard: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::keybinds::Keybinds>,
    text_input: crate::systems::input_guard::TextInputGuard,
    mut modals: Query<&mut Visibility, With<crate::systems::decision_ui::DecisionModal>>,
    mut peeking: Local<bool>,
) {
    let held = !text_input.typing() && keyboard.pressed(binds.key(crate::keybinds::Action::PeekBoard));
    if !held && !*peeking {
        return;
    }
    *peeking = held;
    let want = if held { Visibility::Hidden } else { Visibility::Inherited };
    for mut visibility in &mut modals {
        visibility.set_if_neq(want);
    }
}
