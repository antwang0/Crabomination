//! Keyboard play inside modals: while a decision prompt (or a cast picker,
//! an ability or hand menu, the game-over screen) is up, Tab / the arrows
//! move a focus ring across its buttons and Enter or Space presses the
//! focused one. A pick from the viewer's own hand walks on from the buttons
//! to the cards it may take, and there Enter picks the card.
//!
//! The 3-D selection cursor (`kb_cursor`) stands down while a modal is up,
//! so the same keys never drive both. A press is the button's own
//! `Interaction::Pressed` for exactly one frame, set right after
//! `ui_button`'s pointer pass, so every existing click handler answers a
//! key exactly as it answers a click.

use bevy::prelude::*;
use crabomination::card::CardId;

use crate::card::{GameCardId, HandCard};
use crate::net_plugin::CurrentView;
use crate::systems::kb_cursor::{KbSelection, KeyboardCursor};
use crate::ui_button::{Button, Interaction};

/// The focused modal button, and the one a key pressed last frame (to
/// release).
#[derive(Resource, Default)]
pub struct ModalFocus {
    /// The focused stop: a button, or the entity of a card in the 3-D hand.
    pub focused: Option<Entity>,
    pressed: Option<Entity>,
    /// Where `focused` is in the walk.
    at: usize,
    /// The card in hand `focused` is, if it is one.
    card: Option<CardId>,
    /// The modal is being respawned as it was (a card moved in an order, a
    /// scry tile flipped): stay at the same place in the new one.
    keep_place: bool,
}

impl ModalFocus {
    /// The open modal is about to be respawned with its contents rearranged.
    pub fn respawning(&mut self) {
        self.keep_place = true;
    }
}

/// The modal roots keyboard focus walks.
pub type ModalRoots = Or<(
    With<crate::systems::decision_ui::DecisionModal>,
    With<crate::systems::decision_ui::ModalCastModal>,
    With<crate::systems::game_ui::AltCastModal>,
    With<crate::systems::game_ui::PayTimesModal>,
    With<crate::systems::game_ui::SplitCastModal>,
    With<crate::systems::game_ui::SpreeModal>,
    With<crate::systems::game_ui::HelperTapModal>,
    With<crate::systems::game_over::GameOverModalRoot>,
    With<crate::systems::intro::IntroPanel>,
    MenuRoots,
)>;

/// The ones that are a menu beside a card, with the table live behind it:
/// there Space still passes priority, and only Enter presses the row.
pub type MenuRoots = Or<(With<crate::systems::game_ui::AbilityMenu>, With<crate::systems::game_ui::HandMenu>)>;

/// Whether a keyboard-walkable modal is up — `kb_cursor` yields then.
pub fn modal_open(roots: &Query<(), ModalRoots>) -> bool {
    !roots.is_empty()
}

/// The buttons below `root`, depth first in spawn order (reading order). Not
/// `root` itself: a full-screen root carries `Button` only to keep clicks off
/// the table, and focus started on it, unseen.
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
    settings: Res<crate::systems::quality::SettingsOpen>,
    view: Res<CurrentView>,
    roots: Query<Entity, ModalRoots>,
    menus: Query<(), MenuRoots>,
    children: Query<&Children>,
    buttons: Query<(), With<Button>>,
    hand: Query<(Entity, &GameCardId), With<HandCard>>,
    mut interactions: Query<&mut Interaction>,
    mut focus: ResMut<ModalFocus>,
    mut cursor: ResMut<KeyboardCursor>,
) {
    // Release last frame's key press, so a handler sees one press.
    if let Some(e) = focus.pressed.take()
        && let Ok(mut i) = interactions.get_mut(e)
        && *i == Interaction::Pressed
    {
        *i = Interaction::None;
    }
    let mut list = Vec::new();
    for root in &roots {
        buttons_under(root, &children, &buttons, &mut list);
    }
    if list.is_empty() {
        if let Some(old) = focus.focused.take() {
            commands.entity(old).try_remove::<Outline>();
        }
        if let Some(card) = focus.card.take()
            && cursor.selection == Some(KbSelection::Hand(card))
        {
            cursor.selection = None;
        }
        return;
    }
    // Typing, or the pause menu is over the modal: the keys are theirs.
    if text_input.typing() || settings.0 {
        return;
    }
    // The hand cards a pick may take, after its buttons.
    let cards: Vec<(Entity, CardId)> = view
        .0
        .as_ref()
        .map(crate::systems::decision_ui::hand_picks)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|id| hand.iter().find(|(_, g)| g.0 == id).map(|(e, _)| (e, id)))
        .collect();
    list.extend(cards.iter().map(|(e, _)| *e));
    // The mouse took the hand over (`drop_kb_selection_on_mouse`).
    if focus.card.is_some_and(|id| cursor.selection != Some(KbSelection::Hand(id))) {
        (focus.focused, focus.card) = (None, None);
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
        (None, true) if focus.keep_place => list.get(focus.at.min(list.len() - 1)).copied(),
        (Some(d), _) => step(&list, focus.focused.filter(|_| !stale), d),
        (None, true) => step(&list, None, 0),
        (None, false) => focus.focused,
    };
    if stale {
        focus.keep_place = false;
    }
    if next != focus.focused {
        if let Some(old) = focus.focused {
            commands.entity(old).try_remove::<Outline>();
        }
        // A card in hand shows its focus the way the selection cursor does.
        let card = next.and_then(|n| cards.iter().find(|(e, _)| *e == n)).map(|(_, id)| *id);
        if focus.card.is_some() || card.is_some() {
            cursor.selection = card.map(KbSelection::Hand);
        }
        if let Some(new) = next.filter(|_| card.is_none()) {
            commands.entity(new).insert(Outline::new(Val::Px(2.0), Val::Px(1.0), crate::theme::ACCENT_YELLOW));
        }
        (focus.focused, focus.card) = (next, card);
    }
    focus.at = next.and_then(|n| list.iter().position(|e| *e == n)).unwrap_or(0);
    let space_presses = menus.is_empty();
    if (keyboard.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter])
        || (space_presses && keyboard.just_pressed(KeyCode::Space)))
        && let Some(f) = focus.focused
        && let Ok(mut i) = interactions.get_mut(f)
    {
        *i = Interaction::Pressed;
        focus.pressed = Some(f);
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

    /// An app with one modal of two buttons under a click-blocking root, and
    /// `cv` on screen.
    fn modal_app(cv: Option<crabomination::net::ClientView>) -> (App, Entity, [Entity; 2]) {
        let mut app = App::new();
        app.insert_resource(CurrentView(cv))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ModalFocus>()
            .init_resource::<KeyboardCursor>()
            .init_resource::<crate::systems::quality::SettingsOpen>()
            .init_resource::<crate::systems::chat::ChatInputState>()
            .init_resource::<crate::systems::debug_console::DebugConsoleState>()
            .init_resource::<crate::systems::export_prompt::ExportPromptState>()
            .init_resource::<crate::systems::game_over::AutoRematchState>()
            .add_systems(Update, modal_keyboard_nav);
        let (root, buttons) = spawn_modal(&mut app);
        (app, root, buttons)
    }

    fn spawn_modal(app: &mut App) -> (Entity, [Entity; 2]) {
        let world = app.world_mut();
        let buttons = [world.spawn(Button).id(), world.spawn(Button).id()];
        let root = world.spawn((Button, crate::systems::decision_ui::DecisionModal)).add_children(&buttons).id();
        (root, buttons)
    }

    fn tap(app: &mut App, key: KeyCode) {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(key);
        keys.clear();
    }

    /// Focus starts on a button that shows it, not on the root that only
    /// blocks clicks, and a modal rebuilt in place keeps it where it was.
    #[test]
    fn focus_starts_on_a_button_and_survives_a_respawn() {
        let (mut app, root, buttons) = modal_app(None);
        app.update();
        assert_eq!(app.world().resource::<ModalFocus>().focused, Some(buttons[0]));
        tap(&mut app, KeyCode::Tab);
        assert_eq!(app.world().resource::<ModalFocus>().focused, Some(buttons[1]));

        app.world_mut().resource_mut::<ModalFocus>().respawning();
        app.world_mut().entity_mut(root).despawn();
        app.update();
        let (_, rebuilt) = spawn_modal(&mut app);
        app.update();
        assert_eq!(app.world().resource::<ModalFocus>().focused, Some(rebuilt[1]));

        // A new modal starts over.
        let old = app.world_mut().query_filtered::<Entity, ModalRoots>().single(app.world()).unwrap();
        app.world_mut().entity_mut(old).despawn();
        app.update();
        let (_, fresh) = spawn_modal(&mut app);
        app.update();
        assert_eq!(app.world().resource::<ModalFocus>().focused, Some(fresh[0]));
    }

    /// A discard is answerable by keyboard: past the buttons the focus walks
    /// the hand cards it may take, and the mouse takes them back.
    #[test]
    fn a_pick_from_the_hand_walks_the_hand() {
        let mut state = crabomination::game::two_player_game();
        let ids: Vec<CardId> =
            (0..2).map(|_| state.add_card_to_hand(0, crabomination::catalog::grizzly_bears())).collect();
        let mut cv = crabomination::server::view::project(&state, 0);
        cv.pending_decision = Some(crabomination::net::PendingDecisionView {
            acting_player: 0,
            decision: Some(crabomination::net::DecisionWire::Discard {
                player: 0,
                count: 1,
                hand: ids.iter().map(|id| (*id, "Grizzly Bears".into())).collect(),
            }),
            cancellable: false,
            source_name: None,
        });
        let (mut app, ..) = modal_app(Some(cv));
        for id in &ids {
            app.world_mut().spawn((GameCardId(*id), HandCard { slot: 0 }));
        }
        app.update();
        assert_eq!(app.world().resource::<KeyboardCursor>().selection, None, "starts on the buttons");
        tap(&mut app, KeyCode::Tab);
        tap(&mut app, KeyCode::Tab);
        assert_eq!(app.world().resource::<KeyboardCursor>().selection, Some(KbSelection::Hand(ids[0])));
        tap(&mut app, KeyCode::ArrowRight);
        assert_eq!(app.world().resource::<KeyboardCursor>().selection, Some(KbSelection::Hand(ids[1])));
        app.world_mut().resource_mut::<KeyboardCursor>().selection = None;
        app.update();
        assert_eq!(app.world().resource::<ModalFocus>().card, None, "the mouse took over");
    }
}
