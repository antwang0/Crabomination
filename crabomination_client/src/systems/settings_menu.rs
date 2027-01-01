//! The settings: what can be set ([`SettingRow`]), the rows that set it, and
//! the main menu's Settings panel, which shows them. The menu of a game
//! (`systems::quality`) shows the same rows, so nothing is out of reach
//! during one. All of it is kept in `config.toml` (`config::ConfigStore`).

use bevy::prelude::*;
use crate::ui_button::{Button, Interaction};
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};

use crate::config::{ConfigStore, WindowModeCfg};
use crate::render_quality::{ChangeQuality, RenderQuality};
use crate::systems::animate::AnimationSpeed;
use crate::systems::hover_tip::HoverTip;
use crate::systems::watching::PlayersOnly;
use crate::theme::{self, HoverTint, UiFonts};

/// Whether the menu settings panel is open.
#[derive(Resource, Default)]
pub struct MenuSettingsOpen(pub bool);

/// The "Settings" button on the main menu.
#[derive(Component)]
pub struct OpenSettingsButton;

/// Root of the settings panel overlay.
#[derive(Component)]
pub struct SettingsPanelRoot;

/// One cycling setting row. Clicking advances the setting; what it is set to
/// re-renders from live state every frame.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum SettingRow {
    WindowMode,
    Resolution,
    Maximize,
    Quality,
    UiSize,
    AnimSpeed,
    /// Whether cards look like their full art printing
    /// (`crabomination_art::show_full_art`). A browser shows the pictures it
    /// is sent.
    FullArt,
    /// The language cards are in (`crabomination_art::languages`).
    Language,
    /// Whole cards on the table, or ones made to be read from afar
    /// (`card::table_face`).
    WholeCards,
    SortHand,
    Takebacks,
    ReducedMotion,
    /// The color blind friendly set of colors (`crate::colors`).
    ColorBlind,
    HighContrast,
    /// Sound-cue volume (`systems::sound`).
    Sound,
    /// The win-chance chip (`ClientView::win_estimate`).
    WinMeter,
    /// What the others did, as your turn starts (`systems::recap`).
    TurnRecap,
    /// The view leans to whoever's turn it is, in a pod
    /// (`systems::camera_zoom::lean_to_the_turn`).
    FollowTurn,
    /// The bots offer deals (`systems::deals`).
    BotDeals,
    BotTalk,
    /// A downloaded game asks for the latest version when it starts
    /// (`crate::updates`).
    Updates,
    /// Opens Settings → Keyboard shortcuts (`keymap_panel`).
    Keys,
}

#[derive(Component)]
pub struct SettingsCloseButton;

/// Windowed-mode resolution presets the Resolution row cycles through.
const RESOLUTIONS: [(u32, u32); 5] =
    [(1280, 800), (1600, 1000), (1920, 1080), (2560, 1440), (3840, 2160)];

const SPEEDS: [f32; 6] = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0];

impl SettingRow {
    /// All of them, under their headings, in the two columns they are shown
    /// in.
    const COLUMNS: [&[(&str, &[SettingRow])]; 2] = [
        &[
            ("Screen", &[Self::WindowMode, Self::Resolution, Self::Maximize, Self::Quality, Self::UiSize]),
            ("Sound and motion", &[Self::Sound, Self::AnimSpeed, Self::ReducedMotion]),
        ],
        &[
            ("Cards", &[Self::FullArt, Self::Language, Self::WholeCards, Self::SortHand]),
            ("Colors", &[Self::ColorBlind, Self::HighContrast]),
            ("Play", &[Self::Takebacks, Self::TurnRecap, Self::FollowTurn, Self::BotDeals, Self::BotTalk, Self::WinMeter, Self::Keys]),
            ("Downloads", &[Self::Updates]),
        ],
    ];

    fn is_offered(self) -> bool {
        match self {
            Self::Updates => crate::install::DOWNLOADED,
            Self::FullArt => cfg!(not(target_arch = "wasm32")),
            _ => true,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::WindowMode => "Window",
            Self::Resolution => "Resolution",
            Self::Maximize => "Maximize on launch",
            Self::Quality => "Render quality",
            Self::UiSize => "Text and button size",
            Self::AnimSpeed => "Animation speed",
            Self::FullArt => "Card pictures",
            Self::Language => "Language of the cards",
            Self::WholeCards => "Cards on the table",
            Self::SortHand => "Sort hand",
            Self::Takebacks => "Take-backs",
            Self::ReducedMotion => "Reduced motion",
            Self::ColorBlind => "Color blind friendly",
            Self::HighContrast => "High contrast",
            Self::Sound => "Sound",
            Self::WinMeter => "Win-chance meter (duels)",
            Self::TurnRecap => "Recap when your turn starts",
            Self::FollowTurn => "View follows the turn",
            Self::BotDeals => "Deals from bots",
            Self::BotTalk => "Bots talk",
            Self::Updates => "Look for new versions",
            Self::Keys => "Keyboard shortcuts",
        }
    }

    /// What it does, where the name doesn't say.
    fn tip(self) -> Option<&'static str> {
        Some(match self {
            Self::FullArt => "Full art shows the borderless and full art versions of the cards that have one. The other kind is downloaded as it is needed.",
            Self::Language => "Cards are shown as they are printed in this language. A card that never was, or that nobody has scanned, is shown in English. So is everything around the cards.",
            Self::WholeCards => "Large names shows a card's art under a name you can read from afar. Whole cards shows it as it is printed.",
            Self::Takebacks => "Undo your last action, in games against bots.",
            Self::WinMeter => "Shows how likely you are to win, as the computer sees it.",
            Self::TurnRecap => "What the others did since your last turn. Its key shows it at any time.",
            Self::FollowTurn => "With three players or more, the view moves closer to the board of whoever's turn it is, and back when it is up to you.",
            Self::BotDeals => "With three players or more, a bot in trouble asks for peace, or for help against whoever is far ahead. You can always offer them deals yourself.",
            Self::BotTalk => "Every bot is somebody, with a way to play and an opinion of the game.",
            Self::ReducedMotion => "Fewer shakes, flashes and moving cards.",
            _ => return None,
        })
    }
}

/// What a row is set to, on its right.
#[derive(Component)]
pub struct SettingValue;

/// The rows, in two columns. Those about playing are left out for someone
/// who only watches a game.
pub(crate) fn spawn_setting_rows(p: &mut ChildSpawnerCommands, ui_fonts: &UiFonts, in_game: bool) {
    let column = Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), width: Val::Px(320.0), ..default() };
    p.spawn(Node { column_gap: Val::Px(20.0), ..default() }).with_children(|columns| {
        for sections in SettingRow::COLUMNS {
            columns.spawn(column.clone()).with_children(|c| {
                for (heading, rows) in sections {
                    let rows: Vec<SettingRow> = rows.iter().copied().filter(|row| row.is_offered()).collect();
                    if rows.is_empty() {
                        continue;
                    }
                    c.spawn((
                        Text::new(*heading),
                        ui_fonts.tf(12.0),
                        TextColor(theme::text_secondary()),
                        Node { margin: UiRect::top(Val::Px(6.0)), ..default() },
                    ));
                    for row in rows {
                        spawn_setting_row(c, ui_fonts, row, in_game);
                    }
                }
            });
        }
    });
}

fn spawn_setting_row(p: &mut ChildSpawnerCommands, ui_fonts: &UiFonts, row: SettingRow, in_game: bool) {
    let mut button = p.spawn((
        Button,
        Node {
            padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
            column_gap: Val::Px(10.0),
            justify_content: JustifyContent::SpaceBetween,
            border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
            ..default()
        },
        BackgroundColor(theme::BUTTON_NEUTRAL_BG),
        HoverTint::new(theme::BUTTON_NEUTRAL_BG),
        row,
    ));
    if let Some(tip) = row.tip() {
        button.insert(HoverTip::new(tip));
    }
    if in_game && matches!(row, SettingRow::Takebacks | SettingRow::WinMeter | SettingRow::TurnRecap) {
        button.insert(PlayersOnly);
    }
    button.with_children(|b| {
        b.spawn((Text::new(row.name()), ui_fonts.tf(13.0), TextColor(theme::TEXT_PRIMARY), TextLayout::no_wrap(), Pickable::IGNORE));
        b.spawn((Text::default(), ui_fonts.tf(13.0), TextColor(theme::ACCENT_GOLD), TextLayout::no_wrap(), Pickable::IGNORE, SettingValue));
    });
}

/// Toggle the panel from the menu button (Esc also closes).
pub fn handle_settings_open(
    mut open: ResMut<MenuSettingsOpen>,
    keymap: Res<crate::systems::keymap_panel::KeymapPanel>,
    keyboard: Res<ButtonInput<KeyCode>>,
    buttons: Query<&Interaction, (Changed<Interaction>, With<OpenSettingsButton>)>,
    closes: Query<&Interaction, (Changed<Interaction>, With<SettingsCloseButton>)>,
) {
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        open.0 = !open.0;
    }
    // Esc is the shortcut panel's while it is up (it cancels a capture or
    // closes that panel first).
    if open.0
        && !keymap.open
        && (keyboard.just_pressed(KeyCode::Escape)
            || closes.iter().any(|i| *i == Interaction::Pressed))
    {
        open.0 = false;
    }
}

/// Spawn / despawn the panel to match `MenuSettingsOpen`.
pub fn sync_settings_panel(
    mut commands: Commands,
    open: Res<MenuSettingsOpen>,
    ui_fonts: Res<UiFonts>,
    existing: Query<Entity, With<SettingsPanelRoot>>,
) {
    match (open.0, existing.iter().next()) {
        (true, None) => spawn_panel(&mut commands, &ui_fonts),
        (false, Some(e)) => commands.entity(e).despawn(),
        _ => {}
    }
}

fn spawn_panel(commands: &mut Commands, ui_fonts: &UiFonts) {
    let tf = |size: f32| ui_fonts.tf(size);
    let root = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(theme::OVERLAY_BG_HEAVY),
            SettingsPanelRoot,
            GlobalZIndex(crate::theme::layer::TOP_PROMPT),
        ))
        .id();
    let panel = commands
        .spawn((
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
        .id();
    commands.entity(root).add_child(panel);
    commands.entity(panel).with_children(|p| {
        p.spawn((
            Text::new("Settings"),
            ui_fonts.title(22.0),
            TextColor(theme::ACCENT_GOLD),
            Node { align_self: AlignSelf::Center, ..default() },
        ));
        spawn_setting_rows(p, ui_fonts, false);
        p.spawn((
            Text::new("Changes apply at once and are kept"),
            tf(12.0),
            TextColor(theme::text_muted()),
            Node { align_self: AlignSelf::Center, ..default() },
        ));
        p.spawn((
            Button,
            Node {
                padding: UiRect::axes(Val::Px(18.0), Val::Px(8.0)),
                align_self: AlignSelf::Center,
                border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                ..default()
            },
            BackgroundColor(theme::BUTTON_PRIMARY_BG),
            HoverTint::new(theme::BUTTON_PRIMARY_BG),
            SettingsCloseButton,
        ))
        .with_children(|b| {
            b.spawn((
                crate::keybinds::esc_text("Done (Esc)"),
                tf(14.0),
                TextColor(theme::TEXT_PRIMARY),
                Pickable::IGNORE,
            ));
        });
    });
}

/// Re-render what every row is set to from live state.
pub fn update_setting_values(
    store: Res<ConfigStore>,
    quality: Res<RenderQuality>,
    speed: Res<AnimationSpeed>,
    ui_scale: Res<UiScale>,
    rows: Query<(&SettingRow, &Children)>,
    mut values: Query<&mut Text, With<SettingValue>>,
) {
    let g = &store.0.graphics;
    let play = &store.0.gameplay;
    for (row, children) in &rows {
        let value = match row {
            SettingRow::WindowMode => match g.window_mode {
                WindowModeCfg::Windowed => "Windowed".into(),
                WindowModeCfg::Borderless => "Full screen".into(),
            },
            SettingRow::Resolution => format!("{} × {}", g.window_width, g.window_height),
            SettingRow::Maximize => on_off(g.maximize_on_launch).into(),
            SettingRow::Quality => quality.label().to_string(),
            SettingRow::UiSize => ui_size_label(g.ui_size, ui_scale.0),
            SettingRow::AnimSpeed => format!("{:.1}×", speed.0),
            SettingRow::FullArt => if play.full_art { "Full art" } else { "Usual frames" }.into(),
            SettingRow::Language => crabomination_art::languages::language(&play.card_language).1.into(),
            SettingRow::WholeCards => if play.whole_cards { "Whole cards" } else { "Large names" }.into(),
            SettingRow::SortHand => on_off(play.sort_hand).into(),
            SettingRow::Takebacks => play.takebacks.label().to_string(),
            SettingRow::ReducedMotion => on_off(play.reduced_motion).into(),
            SettingRow::ColorBlind => on_off(play.color_blind).into(),
            SettingRow::HighContrast => on_off(play.high_contrast).into(),
            SettingRow::Sound => match play.sound_volume {
                v if v <= 0.0 => "Off".into(),
                v => format!("{:.0} %", v * 100.0),
            },
            SettingRow::WinMeter => on_off(play.win_meter).into(),
            SettingRow::TurnRecap => on_off(play.turn_recap).into(),
            SettingRow::FollowTurn => on_off(play.follow_turn).into(),
            SettingRow::BotDeals => on_off(play.bot_deals).into(),
            SettingRow::BotTalk => on_off(play.bot_talk).into(),
            SettingRow::Updates => on_off(play.look_for_updates).into(),
            SettingRow::Keys => "Change…".into(),
        };
        for child in children {
            if let Ok(mut text) = values.get_mut(*child)
                && text.0 != value
            {
                text.0 = value.clone();
            }
        }
    }
}

pub(crate) fn on_off(on: bool) -> &'static str {
    if on { "On" } else { "Off" }
}

/// The UI size: the chosen size, and the size it comes to in this window
/// (`scale`, the live `UiScale`) when that differs — always for Auto, and
/// for a size the window is too small for (`theme::ui_scale_for`).
pub(crate) fn ui_size_label(percent: u16, scale: f32) -> String {
    let now = (scale * 100.0).round() as u16;
    match percent {
        0 => format!("Auto ({now} %)"),
        p if p == now => format!("{p} %"),
        p => format!("{p} % (here {now} %)"),
    }
}

/// Advance the clicked setting, apply it live, and persist.
#[allow(clippy::too_many_arguments)]
pub fn handle_setting_rows(
    mut store: ResMut<ConfigStore>,
    mut quality_msgs: MessageWriter<ChangeQuality>,
    quality: Res<RenderQuality>,
    mut speed: ResMut<AnimationSpeed>,
    mut gameplay: ResMut<crate::config::GameplayConfig>,
    mut keymap: ResMut<crate::systems::keymap_panel::KeymapPanel>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    clicked: Query<(&Interaction, &SettingRow), Changed<Interaction>>,
) {
    let mut dirty = false;
    for (interaction, row) in &clicked {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match row {
            SettingRow::WindowMode => {
                let g = &mut store.0.graphics;
                g.window_mode = match g.window_mode {
                    WindowModeCfg::Windowed => WindowModeCfg::Borderless,
                    WindowModeCfg::Borderless => WindowModeCfg::Windowed,
                };
                if let Ok(mut window) = windows.single_mut() {
                    window.mode = match g.window_mode {
                        WindowModeCfg::Windowed => WindowMode::Windowed,
                        WindowModeCfg::Borderless => WindowMode::BorderlessFullscreen(
                            MonitorSelection::Current,
                        ),
                    };
                }
                dirty = true;
            }
            SettingRow::Resolution => {
                let g = &mut store.0.graphics;
                let current = (g.window_width, g.window_height);
                let idx = RESOLUTIONS.iter().position(|&r| r == current).unwrap_or(0);
                let (w, h) = RESOLUTIONS[(idx + 1) % RESOLUTIONS.len()];
                g.window_width = w;
                g.window_height = h;
                // Picking an explicit size implies "don't maximize over it".
                g.maximize_on_launch = false;
                if let Ok(mut window) = windows.single_mut() {
                    window.set_maximized(false);
                    window.resolution = bevy::window::WindowResolution::new(w, h);
                }
                dirty = true;
            }
            SettingRow::Maximize => {
                let g = &mut store.0.graphics;
                g.maximize_on_launch = !g.maximize_on_launch;
                if let Ok(mut window) = windows.single_mut()
                    && g.maximize_on_launch
                {
                    window.set_maximized(true);
                }
                dirty = true;
            }
            SettingRow::Quality => {
                let all = RenderQuality::ALL;
                let idx = all.iter().position(|q| *q == *quality).unwrap_or(0);
                let next = all[(idx + 1) % all.len()];
                quality_msgs.write(ChangeQuality(next));
                store.0.graphics.render_quality = next;
                dirty = true;
            }
            SettingRow::UiSize => {
                // `update_ui_scale_from_window` applies it next frame.
                store.0.graphics.ui_size = theme::next_ui_size(store.0.graphics.ui_size);
                dirty = true;
            }
            SettingRow::AnimSpeed => {
                // The [ and ] keys set others.
                speed.0 = SPEEDS.into_iter().find(|s| *s > speed.0 + 0.01).unwrap_or(SPEEDS[0]);
                // `persist_animation_speed` mirrors this into the config.
            }
            SettingRow::FullArt => {
                gameplay.full_art = !gameplay.full_art;
                store.0.gameplay.full_art = gameplay.full_art;
                #[cfg(not(target_arch = "wasm32"))]
                crabomination_art::show_full_art(gameplay.full_art);
                dirty = true;
            }
            SettingRow::Language => {
                // `scryfall::follow_the_language` has the pictures follow.
                gameplay.card_language = crabomination_art::languages::next(&gameplay.card_language).into();
                store.0.gameplay.card_language = gameplay.card_language.clone();
                dirty = true;
            }
            SettingRow::WholeCards => {
                gameplay.whole_cards = !gameplay.whole_cards;
                store.0.gameplay.whole_cards = gameplay.whole_cards;
                dirty = true;
            }
            SettingRow::SortHand => {
                gameplay.sort_hand = !gameplay.sort_hand;
                store.0.gameplay.sort_hand = gameplay.sort_hand;
                dirty = true;
            }
            SettingRow::Takebacks => {
                store.0.gameplay.takebacks = store.0.gameplay.takebacks.next();
                dirty = true;
            }
            SettingRow::ReducedMotion => {
                gameplay.reduced_motion = !gameplay.reduced_motion;
                store.0.gameplay.reduced_motion = gameplay.reduced_motion;
                dirty = true;
            }
            SettingRow::ColorBlind => {
                gameplay.color_blind = !gameplay.color_blind;
                store.0.gameplay.color_blind = gameplay.color_blind;
                dirty = true;
            }
            SettingRow::HighContrast => {
                gameplay.high_contrast = !gameplay.high_contrast;
                store.0.gameplay.high_contrast = gameplay.high_contrast;
                dirty = true;
            }
            SettingRow::Sound => {
                const VOLUMES: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];
                let now = gameplay.sound_volume;
                let next = VOLUMES.iter().copied().find(|v| *v > now + 0.01).unwrap_or(0.0);
                gameplay.sound_volume = next;
                store.0.gameplay.sound_volume = next;
                dirty = true;
            }
            SettingRow::WinMeter => {
                gameplay.win_meter = !gameplay.win_meter;
                store.0.gameplay.win_meter = gameplay.win_meter;
                dirty = true;
            }
            SettingRow::TurnRecap => {
                gameplay.turn_recap = !gameplay.turn_recap;
                store.0.gameplay.turn_recap = gameplay.turn_recap;
                dirty = true;
            }
            SettingRow::BotDeals => {
                gameplay.bot_deals = !gameplay.bot_deals;
                store.0.gameplay.bot_deals = gameplay.bot_deals;
            }
            SettingRow::BotTalk => {
                gameplay.bot_talk = !gameplay.bot_talk;
                store.0.gameplay.bot_talk = gameplay.bot_talk;
            }
            SettingRow::FollowTurn => {
                gameplay.follow_turn = !gameplay.follow_turn;
                store.0.gameplay.follow_turn = gameplay.follow_turn;
                dirty = true;
            }
            SettingRow::Updates => {
                store.0.gameplay.look_for_updates = !store.0.gameplay.look_for_updates;
                dirty = true;
            }
            SettingRow::Keys => keymap.open = true,
        }
    }
    if dirty {
        crate::config::save(&store.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every setting has a row, once, and its value is told apart from its
    /// name.
    #[test]
    fn every_setting_is_in_a_column() {
        let shown: Vec<SettingRow> = SettingRow::COLUMNS.iter().flat_map(|c| c.iter()).flat_map(|(_, rows)| rows.iter().copied()).collect();
        for (i, row) in shown.iter().enumerate() {
            assert!(!shown[..i].contains(row), "{row:?} twice");
            // One more than the last when a setting is added.
            assert!((*row as usize) < shown.len(), "{row:?}: a setting has no row");
        }
        assert_eq!(shown.len(), SettingRow::Keys as usize + 1);
    }
}
