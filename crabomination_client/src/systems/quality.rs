//! Settings menu — animation-speed slider + render-quality preset
//! toggles. Hidden by default; opened and closed by Esc via
//! [`close_settings_on_esc`] / [`open_settings_on_esc`], which sit at
//! opposite ends of the `systems::esc` precedence order. The in-turn
//! Pass/End/Next/Auto-pass buttons live in `game_ui`'s action column; the
//! occasional ones — Export State, Surrender, Leave Game — are here, which
//! keeps that column (in the table's near-left corner) short.

use bevy::prelude::*;
use crate::ui_button::{Button, Interaction};

use crate::render_quality::{ChangeQuality, RenderQuality};
use crate::systems::decision_ui::{AutoOptionalAnswers, TriggerOrders};
use crate::systems::animate::{AnimationSpeed, ANIM_SPEED_MAX, ANIM_SPEED_MIN};
use crate::systems::watching::PlayersOnly;
use crate::theme::{self, HoverTint, UiFonts};

/// Selected quality tier (green = "active").
const QUALITY_BTN_ACTIVE: Color = Color::srgb(0.15, 0.45, 0.15);

const SPEED_SLIDER_WIDTH: f32 = 220.0;
const SPEED_SLIDER_HEIGHT: f32 = 16.0;
const SPEED_TRACK_BG: Color = Color::srgb(0.10, 0.10, 0.14);
/// Blue fill bar inside the speed-slider track.
const SPEED_TRACK_FILL: Color = Color::srgb(0.30, 0.55, 0.85);

#[derive(Component)]
pub struct QualityButton(pub RenderQuality);

/// Marker on the clickable speed-slider track.
#[derive(Component)]
pub struct SpeedSliderTrack;

/// Marker on the fill bar inside the speed slider (its width tracks
/// the current animation speed on a log scale).
#[derive(Component)]
pub struct SpeedSliderFill;

/// Marker on the "Speed: Nx" text label above the slider.
#[derive(Component)]
pub struct SpeedSliderLabel;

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
    quality: Res<RenderQuality>,
    speed: Res<AnimationSpeed>,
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
                    row_gap: Val::Px(12.0),
                    min_width: Val::Px(320.0),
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
            ));
            // ── Animation speed (top section) ────────────────────────
            p.spawn((
                Text::new(format_speed(speed.0)),
                tf(12.0),
                TextColor(theme::text_secondary()),
                SpeedSliderLabel,
            ));
            // The track itself is a clickable Button so Bevy reports
            // `Interaction::Pressed` when the user mouse-downs on it.
            p.spawn((
                Node {
                    width: Val::Px(SPEED_SLIDER_WIDTH),
                    height: Val::Px(SPEED_SLIDER_HEIGHT),
                    align_items: AlignItems::Stretch,
                        ..default()
                },
                BackgroundColor(SPEED_TRACK_BG),
                Button,
                SpeedSliderTrack,
            ))
            .with_children(|track| {
                let frac = speed_to_fraction(speed.0);
                track.spawn((
                    Node {
                        width: Val::Percent(frac * 100.0),
                        height: Val::Percent(100.0),
                                ..default()
                    },
                    BackgroundColor(SPEED_TRACK_FILL),
                    SpeedSliderFill,
                    Pickable::IGNORE,
                ));
            });

            // ── Render quality (bottom section) ──────────────────────
            p.spawn((
                Text::new("Quality"),
                tf(12.0),
                TextColor(theme::text_secondary()),
            ));
            p.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(4.0),
                ..default()
            })
            .with_children(|p| {
                for q in RenderQuality::ALL {
                    let bg = if q == *quality { QUALITY_BTN_ACTIVE } else { theme::BUTTON_NEUTRAL_BG };
                    p.spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                            border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                            ..default()
                        },
                        BackgroundColor(bg),
                        Button,
                        QualityButton(q),
                    ))
                    .with_children(|p| {
                        p.spawn((Text::new(q.label()), tf(12.0), TextColor(theme::TEXT_PRIMARY)));
                    });
                }
            });

            // ── UI size ───────────────────────────────────────────────
            // The main menu's Settings row, here too so it can change
            // mid-match. Labelled by `handle_ui_size_button`.
            p.spawn((
                Text::new("UI size"),
                tf(12.0),
                TextColor(theme::text_secondary()),
            ));
            p.spawn((
                Button,
                Node {
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                    align_self: AlignSelf::FlexStart,
                    border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                    ..default()
                },
                BackgroundColor(theme::BUTTON_NEUTRAL_BG),
                HoverTint::new(theme::BUTTON_NEUTRAL_BG),
                UiSizeButton,
                children![(Text::new(""), tf(12.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE)],
            ));

            // ── Colors ────────────────────────────────────────────────
            // The main menu's two rows. Labelled by `handle_color_toggles`.
            p.spawn((Text::new("Colors"), tf(12.0), TextColor(theme::text_secondary())));
            p.spawn(Node { column_gap: Val::Px(4.0), ..default() }).with_children(|row| {
                for toggle in [ColorToggle::ColorBlind, ColorToggle::HighContrast] {
                    row.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                            border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                            ..default()
                        },
                        BackgroundColor(theme::BUTTON_NEUTRAL_BG),
                        HoverTint::new(theme::BUTTON_NEUTRAL_BG),
                        toggle,
                        children![(Text::new(""), tf(12.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE)],
                    ));
                }
            });

            // ── Take-backs ────────────────────────────────────────────
            // The main menu's Settings row, here too. Labelled by
            // `handle_takebacks_button`.
            p.spawn((
                Text::new("Take-backs"),
                tf(12.0),
                TextColor(theme::text_secondary()),
                PlayersOnly,
            ));
            p.spawn((
                Button,
                Node {
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                    align_self: AlignSelf::FlexStart,
                    border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                    ..default()
                },
                BackgroundColor(theme::BUTTON_NEUTRAL_BG),
                HoverTint::new(theme::BUTTON_NEUTRAL_BG),
                TakebacksButton,
                PlayersOnly,
                children![(Text::new(""), tf(12.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE)],
            ));

            // ── Standing answers ──────────────────────────────────────
            // What was answered with "Always", while there is any
            // (`handle_ask_again`).
            p.spawn((
                Button,
                Node {
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                    align_self: AlignSelf::FlexStart,
                    border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(theme::BUTTON_NEUTRAL_BG),
                HoverTint::new(theme::BUTTON_NEUTRAL_BG),
                AskAgainButton,
                children![(Text::new(""), tf(12.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE)],
            ));

            // ── Match ─────────────────────────────────────────────────
            // Export State (also X) and Surrender (two-click confirm). Their
            // handlers are `game_ui::buttons`' — they find the buttons by
            // component, wherever the buttons sit — and close this menu
            // when they act, since the export prompt and the game-over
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
                    crate::systems::game_ui::ExportStateButton,
                ))
                .with_children(|b| {
                    b.spawn((
                        crate::keybinds::key_text(crate::keybinds::Action::ExportState, "Export State ({})"),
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
                        Text::new("Close (Esc)"),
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
    mut settings: ResMut<SettingsOpen>,
) {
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
pub fn open_settings_on_esc(
    esc: Res<crate::systems::esc::EscFocus>,
    mut settings: ResMut<SettingsOpen>,
) {
    if esc.unclaimed() {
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

/// Map a speed value in `[ANIM_SPEED_MIN, ANIM_SPEED_MAX]` to a 0..1
/// fraction on a log scale. 1× sits at the midpoint of the range.
fn speed_to_fraction(speed: f32) -> f32 {
    let s = speed.clamp(ANIM_SPEED_MIN, ANIM_SPEED_MAX);
    let log_min = ANIM_SPEED_MIN.log10();
    let log_max = ANIM_SPEED_MAX.log10();
    ((s.log10() - log_min) / (log_max - log_min)).clamp(0.0, 1.0)
}

fn fraction_to_speed(frac: f32) -> f32 {
    let log_min = ANIM_SPEED_MIN.log10();
    let log_max = ANIM_SPEED_MAX.log10();
    10f32.powf(log_min + frac.clamp(0.0, 1.0) * (log_max - log_min))
}

fn format_speed(speed: f32) -> String {
    if (0.95..=1.05).contains(&speed) {
        "Speed: 1.0×".into()
    } else if speed < 1.0 {
        format!("Speed: {:.2}×", speed)
    } else {
        format!("Speed: {:.1}×", speed)
    }
}

/// Drive the speed slider via raw cursor + mouse-button state instead of
/// Bevy's `Interaction::Pressed`, so dragging *off* the track keeps
/// updating the slider (the natural feel for a draggable). Picking up
/// `Interaction` only registered the initial frame the cursor was over
/// the track and stalled the moment you dragged past either edge.
pub fn handle_speed_slider(
    track_q: Query<(&ComputedNode, &bevy::ui::UiGlobalTransform), With<SpeedSliderTrack>>,
    windows: Query<&Window>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut dragging: Local<bool>,
    mut speed: ResMut<AnimationSpeed>,
) {
    let Ok(window) = windows.single() else { return };
    // Physical, like the track's layout.
    let Some(cursor) = window.physical_cursor_position() else { return };
    let Ok((node, xform)) = track_q.single() else { return };

    let center = xform.translation;
    let size = node.size();
    let half = size * 0.5;
    let left = center.x - half.x;
    let right = center.x + half.x;
    let top = center.y - half.y;
    let bottom = center.y + half.y;
    let over = cursor.x >= left && cursor.x <= right && cursor.y >= top && cursor.y <= bottom;

    if !mouse.pressed(MouseButton::Left) {
        *dragging = false;
        return;
    }
    if mouse.just_pressed(MouseButton::Left) && over {
        *dragging = true;
    }
    if !*dragging {
        return;
    }

    let frac = ((cursor.x - left) / (right - left).max(1.0)).clamp(0.0, 1.0);
    let new_speed = fraction_to_speed(frac);
    // Snap to 1.0× within ~3% of centre — small slop avoids fiddly precision.
    let center_frac = speed_to_fraction(1.0);
    speed.0 = if (frac - center_frac).abs() < 0.03 { 1.0 } else { new_speed };
}

/// Refresh the slider's fill width and the "Speed: Nx" label whenever
/// the `AnimationSpeed` resource changes (slider drag, keyboard hotkey,
/// or any other writer).
pub fn update_speed_slider_visuals(
    speed: Res<AnimationSpeed>,
    mut fill_q: Query<&mut Node, With<SpeedSliderFill>>,
    mut label_q: Query<&mut Text, With<SpeedSliderLabel>>,
) {
    if !speed.is_changed() {
        return;
    }
    let frac = speed_to_fraction(speed.0);
    for mut node in &mut fill_q {
        node.width = Val::Percent(frac * 100.0);
    }
    for mut text in &mut label_q {
        text.0 = format_speed(speed.0);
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
) {
    if !leave_q.iter().any(|i| *i == Interaction::Pressed) {
        return;
    }
    settings.0 = false;
    pending.0 = None;
    next_state.set(crate::menu::AppState::Menu);
}

/// The Esc menu's UI size button.
#[derive(Component)]
pub struct UiSizeButton;

/// Cycle the UI size on a click and persist it; keep the button's label
/// current (Auto's percentage moves with the window).
pub fn handle_ui_size_button(
    mut store: ResMut<crate::config::ConfigStore>,
    ui_scale: Res<UiScale>,
    clicks: Query<&Interaction, (Changed<Interaction>, With<UiSizeButton>)>,
    labels: Query<&Children, With<UiSizeButton>>,
    mut texts: Query<&mut Text>,
) {
    if clicks.iter().any(|i| *i == Interaction::Pressed) {
        // `update_ui_scale_from_window` applies it next frame.
        crate::config::update_store(&mut store, |c| {
            c.graphics.ui_size = theme::next_ui_size(c.graphics.ui_size);
        });
    }
    let label = crate::systems::settings_menu::ui_size_label(store.0.graphics.ui_size, ui_scale.0);
    for children in &labels {
        for child in children.iter() {
            if let Ok(mut t) = texts.get_mut(child)
                && t.0 != label
            {
                t.0 = label.clone();
            }
        }
    }
}

/// The Esc menu's color settings.
#[derive(Component, Clone, Copy, PartialEq)]
pub enum ColorToggle {
    ColorBlind,
    HighContrast,
}

/// Turn a color setting over on a click and persist it; keep both buttons'
/// labels current. `colors::apply_color_mode` repaints.
pub fn handle_color_toggles(
    mut store: ResMut<crate::config::ConfigStore>,
    mut gameplay: ResMut<crate::config::GameplayConfig>,
    clicks: Query<(&Interaction, &ColorToggle), Changed<Interaction>>,
    labels: Query<(&ColorToggle, &Children)>,
    mut texts: Query<&mut Text>,
) {
    for (_, toggle) in clicks.iter().filter(|(i, _)| **i == Interaction::Pressed) {
        let on = match toggle {
            ColorToggle::ColorBlind => &mut gameplay.color_blind,
            ColorToggle::HighContrast => &mut gameplay.high_contrast,
        };
        *on = !*on;
        let (color_blind, high_contrast) = (gameplay.color_blind, gameplay.high_contrast);
        crate::config::update_store(&mut store, |c| {
            (c.gameplay.color_blind, c.gameplay.high_contrast) = (color_blind, high_contrast);
        });
    }
    let on_off = crate::systems::settings_menu::on_off;
    for (toggle, children) in &labels {
        let label = match toggle {
            ColorToggle::ColorBlind => format!("Color blind friendly: {}", on_off(gameplay.color_blind)),
            ColorToggle::HighContrast => format!("High contrast: {}", on_off(gameplay.high_contrast)),
        };
        for child in children.iter() {
            if let Ok(mut t) = texts.get_mut(child)
                && t.0 != label
            {
                t.0 = label.clone();
            }
        }
    }
}

/// The Esc menu's Take-backs button.
#[derive(Component)]
pub struct TakebacksButton;

/// Cycle the Take-backs setting on a click and persist it; keep the
/// button's label current.
pub fn handle_takebacks_button(
    mut store: ResMut<crate::config::ConfigStore>,
    clicks: Query<&Interaction, (Changed<Interaction>, With<TakebacksButton>)>,
    labels: Query<&Children, With<TakebacksButton>>,
    mut texts: Query<&mut Text>,
) {
    if clicks.iter().any(|i| *i == Interaction::Pressed) {
        crate::config::update_store(&mut store, |c| c.gameplay.takebacks = c.gameplay.takebacks.next());
    }
    let label = store.0.gameplay.takebacks.label();
    for children in &labels {
        for child in children.iter() {
            if let Ok(mut t) = texts.get_mut(child)
                && t.0 != label
            {
                t.0 = label.to_string();
            }
        }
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

pub fn handle_quality_buttons(
    mut buttons: Query<(&Interaction, &QualityButton, &mut BackgroundColor)>,
    quality: Res<RenderQuality>,
    mut messages: MessageWriter<ChangeQuality>,
    mut store: ResMut<crate::config::ConfigStore>,
) {
    let pressed = buttons
        .iter()
        .find(|(i, _, _)| **i == Interaction::Pressed)
        .map(|(_, btn, _)| btn.0);

    if let Some(q) = pressed {
        if q != *quality {
            messages.write(ChangeQuality(q));
        }
        if store.0.graphics.render_quality != q {
            crate::config::update_store(&mut store, |c| c.graphics.render_quality = q);
        }
    }

    if pressed.is_some() || quality.is_changed() {
        let active = pressed.unwrap_or(*quality);
        for (_, btn, mut bg) in buttons.iter_mut() {
            *bg = if btn.0 == active {
                BackgroundColor(QUALITY_BTN_ACTIVE)
            } else {
                BackgroundColor(theme::BUTTON_NEUTRAL_BG)
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::card::CardId;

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

        app.world_mut().resource_mut::<AutoOptionalAnswers>().set_commander_redirect(CardId(7), true);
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
