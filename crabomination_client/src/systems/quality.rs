//! The menu of a game (Esc, or "Menu" beside the turn line): every setting
//! (`settings_menu::spawn_setting_rows`), and what is seldom done with the
//! game itself: Report a Problem, Surrender, Leave Game. Hidden by default;
//! [`close_settings_on_esc`] / [`open_settings_on_esc`] sit at opposite ends
//! of the `systems::esc` precedence order. The in-turn Pass/End/Next/Auto-pass
//! buttons live in `game_ui`'s action column.

use bevy::prelude::*;
use crate::ui_button::{Button, Interaction};

use crate::systems::decision_ui::{AutoOptionalAnswers, TriggerOrders};
use crate::systems::hover_tip::HoverTip;
use crate::systems::watching::PlayersOnly;
use crate::theme::{self, HoverTint, UiFonts};

/// Whether the settings modal is open. Toggled by Esc — see
/// `close_settings_on_esc` / `open_settings_on_esc` in this module.
#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct SettingsOpen(pub bool);

/// Root entity of the settings modal, used by `sync_settings_visibility`
/// to flip the panel between `Display::Flex` and `Display::None`.
#[derive(Component)]
pub struct SettingsMenuRoot;

#[derive(Component)]
pub struct SettingsCloseButton;

/// "Leave Game" button in the settings menu — disconnects from the
/// server / ends the local match and returns to the main menu. See
/// [`handle_leave_game_button`].
#[derive(Component)]
pub struct LeaveGameButton;

pub fn setup_quality_panel(
    mut commands: Commands,
    ui_fonts: Res<UiFonts>,
) {
    let tf = |size: f32| ui_fonts.tf(size);

    // Full-screen scrim + centered modal. Display::None by default;
    // `sync_settings_visibility` flips it when `SettingsOpen` toggles.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            BackgroundColor(theme::overlay_bg()),
            // The escape menu is the pause surface — it must always be
            // reachable and on top, so it takes the highest band in
            // `theme::layer`. (This used to be a bare `1000`, chosen
            // because the decision modals carried no z-index at all and
            // would otherwise cover it by spawning later; they now sit at
            // `layer::MODAL` and the ordering is declared rather than
            // outrun.)
            GlobalZIndex(theme::layer::ESCAPE_MENU),
            SettingsMenuRoot,
            crate::systems::game_ui::InGameRoot,
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(24.0)),
                    row_gap: Val::Px(8.0),
                    align_items: AlignItems::Stretch,
                    border_radius: BorderRadius::all(theme::RADIUS_PANEL),
                    ..default()
                },
                BackgroundColor(theme::panel_bg()),
            ))
            .with_children(|p| {
            // Title.
            p.spawn((
                Text::new("Settings"),
                ui_fonts.title(20.0),
                TextColor(theme::ACCENT_GOLD),
                Node { align_self: AlignSelf::Center, ..default() },
            ));
            crate::systems::settings_menu::spawn_setting_rows(p, &ui_fonts, true);

            // ── Match ─────────────────────────────────────────────────
            // Report a Problem (also X) and Surrender (two-click confirm). Their
            // handlers are `game_ui::buttons`' — they find the buttons by
            // component, wherever the buttons sit — and close this menu
            // when they act, since the report and the game-over
            // screen draw beneath it.
            p.spawn((
                Text::new("Match"),
                tf(12.0),
                TextColor(theme::text_secondary()),
            ));
            p.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|row| {
                row.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        ..default()
                    },
                    BackgroundColor(theme::BUTTON_NEUTRAL_BG),
                    HoverTint::new(theme::BUTTON_NEUTRAL_BG),
                    crate::systems::game_ui::ReportButton,
                ))
                .with_children(|b| {
                    b.spawn((
                        crate::keybinds::key_text(crate::keybinds::Action::ExportState, "Report a Problem ({})"),
                        tf(12.0),
                        TextColor(theme::TEXT_PRIMARY),
                        Pickable::IGNORE,
                    ));
                });
                row.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        ..default()
                    },
                    BackgroundColor(theme::BUTTON_DANGER_BG),
                    HoverTint::new(theme::BUTTON_DANGER_BG),
                    crate::systems::game_ui::SurrenderButton,
                    PlayersOnly,
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new("Surrender"),
                        tf(12.0),
                        TextColor(theme::TEXT_PRIMARY),
                        Pickable::IGNORE,
                        crate::systems::game_ui::SurrenderButtonLabel,
                    ));
                });
                // Online, where the server can keep the game.
                row.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        display: Display::None,
                        ..default()
                    },
                    BackgroundColor(theme::BUTTON_NEUTRAL_BG),
                    HoverTint::new(theme::BUTTON_NEUTRAL_BG),
                    HoverTip::new("Go on with this game another day, if everyone at the table agrees. You find it under Online."),
                    crate::asides::PutAsideButton,
                    children![(Text::new("Put Aside"), tf(12.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE)],
                ));
                // While something was answered with "Always".
                row.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        display: Display::None,
                        ..default()
                    },
                    BackgroundColor(theme::BUTTON_NEUTRAL_BG),
                    HoverTint::new(theme::BUTTON_NEUTRAL_BG),
                    AskAgainButton,
                    children![(Text::new(""), tf(12.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE)],
                ));
            });

            // Bottom row: "Leave Game" on the left (disconnect + return
            // to the main menu) and "Close" on the right. Esc also
            // closes; the explicit button is useful when browsing with
            // the mouse only.
            p.spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: Val::Px(12.0),
                margin: UiRect::top(Val::Px(6.0)),
                ..default()
            })
            .with_children(|row| {
                row.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(18.0), Val::Px(8.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        ..default()
                    },
                    BackgroundColor(theme::BUTTON_DANGER_BG),
                    HoverTint::new(theme::BUTTON_DANGER_BG),
                    LeaveGameButton,
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new("Leave Game"),
                        tf(13.0),
                        TextColor(theme::TEXT_PRIMARY),
                        Pickable::IGNORE,
                    ));
                });
                row.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(18.0), Val::Px(8.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        ..default()
                    },
                    BackgroundColor(theme::BUTTON_NEUTRAL_BG),
                    HoverTint::new(theme::BUTTON_NEUTRAL_BG),
                    SettingsCloseButton,
                ))
                .with_children(|b| {
                    b.spawn((
                        crate::keybinds::esc_text("Close (Esc)"),
                        tf(13.0),
                        TextColor(theme::TEXT_PRIMARY),
                        Pickable::IGNORE,
                    ));
                });
            });
        });
    });
}

// ─── Settings open/close plumbing ────────────────────────────────────

/// Close the settings modal on Esc, and on its own close button.
///
/// `EscSurface::PauseMenu` is first in the precedence order — the pause
/// surface is the topmost thing on screen (`theme::layer::ESCAPE_MENU`),
/// so it takes the press before any overlay, picker or board selection.
pub fn close_settings_on_esc(
    esc: Res<crate::systems::esc::EscFocus>,
    close_btn: Query<&Interaction, (Changed<Interaction>, With<SettingsCloseButton>)>,
    keymap: Res<crate::systems::keymap_panel::KeymapPanel>,
    mut settings: ResMut<SettingsOpen>,
) {
    // The keyboard shortcuts are open over it, and take the press.
    if keymap.open {
        return;
    }
    // Close button always closes, and does not touch the Esc press.
    if close_btn.iter().any(|i| *i == Interaction::Pressed) {
        settings.0 = false;
        return;
    }
    if esc.owns(crate::systems::esc::EscSurface::PauseMenu) {
        settings.0 = false;
    }
}

/// Open the settings modal when an Esc press reaches the bottom of the
/// precedence chain unclaimed.
///
/// `EscFocus::unclaimed` — and that condition *is* the logic. This used
/// to run first and defer by hand, listing ten "is something else active"
/// predicates: `targeting`, `blocking.selected_blocker`,
/// `cursor.selection`, `alt_cast`, `pending_mana_cast`, `modal_cast`,
/// `helper_tap`, `spree_cast`, `split_cast`, `pay_times`. Every new picker
/// had to be remembered here, and one was not: the manual-mana payment
/// window was missing, so Esc popped the settings panel over a
/// half-finished cast instead of backing out of it — "Esc doesn't
/// cancel". Asking whether *anything* claimed the press cannot forget a
/// surface, because it no longer needs to know about any of them.
///
/// "Menu" beside the turn line opens it too.
pub fn open_settings_on_esc(
    esc: Res<crate::systems::esc::EscFocus>,
    button: Query<&Interaction, (Changed<Interaction>, With<crate::systems::game_ui::MenuButton>)>,
    mut settings: ResMut<SettingsOpen>,
) {
    if esc.unclaimed() || button.iter().any(|i| *i == Interaction::Pressed) {
        settings.0 = true;
    }
}

/// Show / hide the settings modal whenever `SettingsOpen` flips.
pub fn sync_settings_visibility(
    settings: Res<SettingsOpen>,
    mut q: Query<&mut Node, With<SettingsMenuRoot>>,
) {
    if !settings.is_changed() {
        return;
    }
    let Ok(mut node) = q.single_mut() else { return };
    node.display = if settings.0 { Display::Flex } else { Display::None };
}

/// Say that nothing is lost by leaving a game that is kept.
pub fn say_what_leaving_does(
    mut commands: Commands,
    kept: Option<Res<crate::unfinished::Playing>>,
    view: Res<crate::net_plugin::CurrentView>,
    buttons: Query<(Entity, Has<HoverTip>), With<LeaveGameButton>>,
) {
    let kept = kept.is_some() && view.0.as_ref().is_some_and(|cv| cv.game_over.is_none());
    for (button, says) in &buttons {
        if kept && !says {
            commands.entity(button).insert(HoverTip::new("The game is kept. The main menu offers to go on with it."));
        } else if says && !kept {
            commands.entity(button).remove::<HoverTip>();
        }
    }
}

/// "Leave Game" button — close the settings menu and return to the
/// main menu. The live network session (TCP socket / channel
/// resources) is torn down by
/// [`crate::net_plugin::teardown_net_session`] on `OnExit(InGame)`.
/// Clearing [`PendingNetMode`] mirrors the game-over "New Game" path so
/// the next menu visit starts without a stale queued mode.
pub fn handle_leave_game_button(
    leave_q: Query<&Interaction, (Changed<Interaction>, With<LeaveGameButton>)>,
    mut settings: ResMut<SettingsOpen>,
    mut pending: ResMut<crate::menu::PendingNetMode>,
    mut next_state: ResMut<NextState<crate::menu::AppState>>,
    resume: Res<crate::net_plugin::ResumeInfo>,
    fields: Res<crate::menu::MenuFields>,
    mut lobby_server: ResMut<crate::menu::PendingLobbyServer>,
) {
    if !leave_q.iter().any(|i| *i == Interaction::Pressed) {
        return;
    }
    settings.0 = false;
    pending.0 = None;
    // Whoever watches a match of their own tournament goes back to that.
    let table = resume.hall.as_ref().and_then(|_| crate::systems::game_over::back_to_table(&resume, &fields));
    next_state.set(if table.is_some() { crate::menu::AppState::Lobby } else { crate::menu::AppState::Menu });
    if table.is_some() {
        lobby_server.0 = table;
    }
}

/// The Esc menu's "Ask me again".
#[derive(Component)]
pub struct AskAgainButton;

/// Take back every "Always" of this game on a click: the yes/no prompts and
/// the trigger orders. Shown while there is one, and how many.
pub fn handle_ask_again(
    mut answers: ResMut<AutoOptionalAnswers>,
    mut orders: ResMut<TriggerOrders>,
    mut button: Query<(Ref<Interaction>, &mut Node, &Children), With<AskAgainButton>>,
    mut texts: Query<&mut Text>,
) {
    for (interaction, mut node, children) in &mut button {
        if interaction.is_changed() && *interaction == Interaction::Pressed {
            answers.0.clear();
            orders.ask_again();
        }
        let n = answers.0.len() + orders.always();
        crate::ui_kit::show(&mut node, n > 0);
        for child in children.iter().filter(|_| n > 0) {
            if let Ok(mut text) = texts.get_mut(child) {
                crate::ui_kit::set_text(&mut text, format!("Ask me again ({} set to Always)", crate::ui_kit::count(n, "choice")));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pause menu's button is there only while some question is answered
    /// by itself, counts them, and pressed has them all asked again.
    #[test]
    fn the_ask_again_button_undoes_every_always() {
        let mut app = App::new();
        app.init_resource::<AutoOptionalAnswers>()
            .init_resource::<TriggerOrders>()
            .add_systems(Update, handle_ask_again);
        let button = app
            .world_mut()
            .spawn((Interaction::None, Node::default(), AskAgainButton))
            .with_children(|b| {
                b.spawn(Text::new(""));
            })
            .id();
        app.update();
        let shown = |app: &App| app.world().get::<Node>(button).unwrap().display != Display::None;
        assert!(!shown(&app), "nothing to undo");

        app.world_mut().resource_mut::<AutoOptionalAnswers>().set_commander_redirect(crabomination::card::CardId(7), true);
        app.update();
        assert!(shown(&app));
        let label = app.world_mut().query::<&Text>().single(app.world()).unwrap().0.clone();
        assert_eq!(label, "Ask me again (1 choice set to Always)");

        app.world_mut().entity_mut(button).insert(Interaction::Pressed);
        app.update();
        assert!(app.world().resource::<AutoOptionalAnswers>().0.is_empty());
        assert!(!shown(&app));
    }
}
