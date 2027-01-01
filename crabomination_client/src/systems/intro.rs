//! First-game welcome: the six things a new player needs, once.
//!
//! The first time a game starts (not a spectated one), a panel lists how
//! to play a card, read one, pass, attack, get unstuck and find the rest —
//! naming the keys as they are bound now. "Got it" (or Enter, or a pad's A)
//! dismisses it for good (`GameplayConfig::seen_intro`).

use bevy::prelude::*;

use crate::config::ConfigStore;
use crate::keybinds::{Action, Keybinds};
use crate::net_plugin::CurrentView;
use crate::theme::{self, HoverTint, UiFonts};
use crate::ui_button::{Button, Interaction};

#[derive(Component)]
pub struct IntroPanel;

#[derive(Component)]
pub struct IntroCloseButton;

/// The tips, keys filled in from the live bindings.
pub fn tips(binds: &Keybinds) -> Vec<(String, String)> {
    let k = |a: Action| binds.label(a);
    vec![
        (
            "Play a card".into(),
            match binds.pad() {
                Some(pad) => format!(
                    "Go to it with the D-pad, or point with the left stick, and press {}. {} has its other ways to cast.",
                    pad.name(GamepadButton::South),
                    pad.name(GamepadButton::RightTrigger2)
                ),
                None => "Click it, or drag it onto the table. Right-click for its other ways to cast — the hint on the \
                         card says what."
                    .into(),
            },
        ),
        (
            "Read a card".into(),
            format!("Hover it; hold {} for a big view. Your playable cards glow green.", binds.large_view()),
        ),
        (
            "Pass".into(),
            format!("{} passes priority. Click a step under the turn (top left) to choose where the game stops for you.", k(Action::Pass)),
        ),
        (
            "Attack".into(),
            format!(
                "In combat, click your creatures, then the player or planeswalker they attack; {} confirms (with none chosen, everything attacks).",
                k(Action::Attack)
            ),
        ),
        (
            "Stuck?".into(),
            format!("Hint{} asks what the bot would do for you. Undo{} takes back your last action.", binds.tag(Action::Hint), binds.tag(Action::TakeBack)),
        ),
        (
            "Everything else".into(),
            format!("{} lists every shortcut. {} opens the menu, with Settings.", k(Action::ToggleHelp), binds.esc()),
        ),
    ]
}

/// The tips for whoever plays with the fingers (`systems::touch`), who has no keys.
fn touch_tips() -> Vec<(String, String)> {
    [
        ("Play a card", "Tap it to read it, and tap it again to play it, or drag it onto the table. Your playable cards glow green."),
        ("Read a card", "Hold a finger on it for a big view. Two fingers together show its other ways to cast."),
        ("Pass", "Next Turn and End Turn are by your hand. Tap a step under the turn (top left) to choose where the game stops for you."),
        ("Attack", "In combat, tap your creatures, then the player or planeswalker they attack. Or drag them there."),
        ("Stuck?", "Hint asks what the bot would do for you. Undo takes back your last action."),
        ("Everything else", "Menu (top left) has Settings, with larger buttons if these are too small."),
    ]
    .map(|(title, body)| (title.into(), body.into()))
    .into()
}

/// Show the panel on the first view of a first played game.
pub fn show_intro_once(
    mut commands: Commands,
    view: Res<CurrentView>,
    store: Res<ConfigStore>,
    binds: Res<Keybinds>,
    ui_fonts: Res<UiFonts>,
    existing: Query<(), With<IntroPanel>>,
    harness: Res<crate::layout_harness::HarnessArgs>,
    lesson: Res<crate::lesson::Lesson>,
    fingers: Res<crate::systems::touch::Fingers>,
    mut shown: Local<bool>,
) {
    // A harness screenshot is of the board, not of the welcome.
    let forced = harness.intro;
    if *shown
        || (store.0.gameplay.seen_intro && !forced)
        || view.0.is_none()
        // The guided game says all of it as it comes up.
        || lesson.is_on()
        || !existing.is_empty()
        || (harness.screenshot.is_some() && !forced)
    {
        return;
    }
    // It explains how to play, and is shown once: not to someone watching.
    if view.0.as_ref().is_some_and(crate::systems::watching::is_watching) {
        return;
    }
    *shown = true;
    let tf = |s: f32| ui_fonts.tf(s);
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(theme::OVERLAY_BG_HEAVY),
            IntroPanel,
            crate::systems::game_ui::InGameRoot,
            // Over what is up at the same time: the mulligan, and a puzzle's
            // line, which lay on "Got it" and took the click.
            GlobalZIndex(theme::layer::BANNER + 1),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(24.0)),
                    row_gap: Val::Px(10.0),
                    width: Val::Px(620.0),
                    border_radius: BorderRadius::all(theme::RADIUS_PANEL),
                    ..default()
                },
                BackgroundColor(theme::panel_bg()),
            ))
            .with_children(|p| {
                p.spawn((Text::new("Welcome to Crabomination"), ui_fonts.title(22.0), TextColor(theme::ACCENT_GOLD), Node { align_self: AlignSelf::Center, ..default() }));
                for (title, body) in if fingers.in_use { touch_tips() } else { tips(&binds) } {
                    p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), ..default() }).with_children(|t| {
                        t.spawn((Text::new(title), tf(15.0), TextColor(theme::ACCENT_BLUE)));
                        t.spawn((Text::new(body), tf(13.0), TextColor(theme::text_body())));
                    });
                }
                p.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(22.0), Val::Px(9.0)),
                        align_self: AlignSelf::Center,
                        margin: UiRect::top(Val::Px(6.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        ..default()
                    },
                    BackgroundColor(theme::BUTTON_PRIMARY_BG),
                    HoverTint::new(theme::BUTTON_PRIMARY_BG),
                    IntroCloseButton,
                ))
                .with_children(|b| {
                    b.spawn((Text::new("Got it"), tf(15.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE));
                });
            });
        });
}

/// "Got it": close it, and don't show it again.
pub fn close_intro(
    mut commands: Commands,
    button: Query<&Interaction, (Changed<Interaction>, With<IntroCloseButton>)>,
    panel: Query<Entity, With<IntroPanel>>,
    mut store: ResMut<ConfigStore>,
) {
    if !button.iter().any(|i| *i == Interaction::Pressed) {
        return;
    }
    for e in &panel {
        commands.entity(e).despawn();
    }
    store.0.gameplay.seen_intro = true;
    crate::config::save(&store.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tips_name_the_live_keys() {
        let mut binds = Keybinds::default();
        let pass = |b: &Keybinds| tips(b).into_iter().find(|(t, _)| t == "Pass").unwrap().1;
        assert!(pass(&binds).starts_with("Space passes"));
        binds.set(Action::Pass, KeyCode::KeyJ);
        assert!(pass(&binds).starts_with("J passes"));
    }
}
