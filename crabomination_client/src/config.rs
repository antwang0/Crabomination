#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::path::{Path, PathBuf};

use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};

/// Parse a config document, falling back to defaults if it does not parse.
///
/// Split out of the loaders so the fallback is unit-testable without
/// touching the real config location. `label` only names the source in the
/// log line (a path natively, the storage key in the browser).
fn parse_or_default(text: &str, label: &str) -> Config {
    toml::from_str(text).unwrap_or_else(|e| {
        eprintln!(
            "config: {label} is invalid ({e}); using defaults. A copy is kept \
             beside it, ending in .bad."
        );
        Config::default()
    })
}

/// Returns the platform config file path:
/// - Windows:  %APPDATA%\crabomination\config.toml
/// - Linux:    ~/.config/crabomination/config.toml
/// - macOS:    ~/Library/Application Support/crabomination/config.toml
#[cfg(not(any(target_arch = "wasm32", test)))]
pub fn config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("crabomination")
        .join("config.toml")
}

/// A test must never write the player's own config.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub fn config_path() -> PathBuf {
    std::env::temp_dir().join(format!("crab-client-test-{}", std::process::id())).join("config.toml")
}

/// Browser build: the whole TOML document lives under one localStorage key
/// (see `storage`); same format as the native file so a config is
/// copy-pasteable between the two.
#[cfg(target_arch = "wasm32")]
const CONFIG_STORAGE_KEY: &str = "config.toml";

/// Load config from localStorage, falling back to defaults. Unlike native
/// (which panics on a corrupt file the user hand-edited), a corrupt stored
/// value is discarded — there's no editor in the browser to fix it with.
#[cfg(target_arch = "wasm32")]
pub fn load() -> Config {
    match crate::storage::load(CONFIG_STORAGE_KEY) {
        Some(text) => {
            if toml::from_str::<Config>(&text).is_err() {
                crate::storage::save(&format!("{CONFIG_STORAGE_KEY}.bad"), &text);
            }
            parse_or_default(&text, CONFIG_STORAGE_KEY)
        }
        None => Config::default(),
    }
}

/// Load config from the default location, writing defaults if the file is absent.
///
/// An unreadable or unparseable file falls back to defaults rather than
/// panicking: this file is meant to be hand-editable, and the game is the
/// only way most users would fix it — a mistyped key that refuses to launch
/// leaves them with no route back in. The next settings write replaces it,
/// and one comes almost at once, so a copy is kept as `config.toml.bad` for
/// the edit to be recovered from.
#[cfg(not(target_arch = "wasm32"))]
pub fn load() -> Config {
    let path = config_path();
    if path.exists() {
        let Ok(text) = fs::read_to_string(&path).inspect_err(|e| {
            eprintln!("config: cannot read {} ({e}); using defaults", path.display());
        }) else {
            crate::storage::keep_bad(&path);
            return Config::default();
        };
        if toml::from_str::<Config>(&text).is_err() {
            crate::storage::keep_bad(&path);
        }
        parse_or_default(&text, &path.display().to_string())
    } else {
        let config = Config::default();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .unwrap_or_else(|e| eprintln!("Could not create config dir: {e}"));
        }
        let text = toml::to_string_pretty(&config).expect("config serialization failed");
        fs::write(&path, &text)
            .unwrap_or_else(|e| eprintln!("Could not write default config to {}: {e}", path.display()));
        config
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct Config {
    pub paths: PathsConfig,
    pub graphics: GraphicsConfig,
    pub gameplay: GameplayConfig,
    pub look: LookConfig,
    /// Remapped keyboard shortcuts: action name → key name, only the ones
    /// moved off their default (`crate::keybinds::Keybinds::overrides`).
    pub keybinds: std::collections::BTreeMap<String, String>,
}

/// The cards on your side of the table (`crate::looks`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LookConfig {
    #[serde(flatten)]
    pub mine: crabomination::look::Look,
    /// Show the playmats and card backs others picked.
    pub others: bool,
}

impl Default for LookConfig {
    fn default() -> Self {
        LookConfig { mine: Default::default(), others: true }
    }
}

/// The live, whole config kept as a resource so settings systems can
/// mutate one section and rewrite the file without losing the others.
/// Inserted before the menu/game plugins so `FromWorld`/seeding sees it.
#[derive(Resource)]
pub struct ConfigStore(pub Config);

/// Rewrite the config file with `config`. Failures are logged, never
/// fatal — losing a settings write shouldn't crash a running game.
#[cfg(target_arch = "wasm32")]
pub fn save(config: &Config) {
    match toml::to_string_pretty(config) {
        Ok(text) => {
            if !crate::storage::save(CONFIG_STORAGE_KEY, &text) {
                eprintln!("config: localStorage write failed");
            }
        }
        Err(e) => eprintln!("config: serialize failed: {e}"),
    }
}

/// Rewrite the config file with `config`. Failures are logged, never
/// fatal — losing a settings write shouldn't crash a running game.
#[cfg(not(target_arch = "wasm32"))]
pub fn save(config: &Config) {
    let path = config_path();
    match toml::to_string_pretty(config) {
        Ok(text) => {
            if let Err(e) = crate::storage::write_whole(&path, &text) {
                eprintln!("config: write {} failed: {e}", path.display());
            }
        }
        Err(e) => eprintln!("config: serialize failed: {e}"),
    }
}

/// Gameplay-feel options.
#[derive(Debug, Clone, Resource, Serialize, Deserialize)]
#[serde(default)]
pub struct GameplayConfig {
    /// Sort your hand client-side (lands first, then by mana value, then
    /// name) instead of keeping draw order. Default: true.
    pub sort_hand: bool,
    /// Display name shown to other players. Empty = seed from the OS
    /// username. Persisted when edited in the menu.
    pub player_name: String,
    /// What another player at this computer was called (`crate::shared_screen`).
    pub second_name: String,
    /// The server last typed into the menu's join field, or invited to. Empty =
    /// default.
    pub join_addr: String,
    /// Have the router let players from the internet into a hosted game.
    /// Default: false.
    pub host_online: bool,
    /// Last-used decklist path for the menu's "Open File". Empty = default.
    pub deck_path: String,
    /// Play best of three against a bot, not single games. Default: false.
    pub best_of_three: bool,
    /// The set last drafted or opened packs of, by its code (`crate::sets`).
    /// Empty = default.
    pub set: String,
    /// Animation playback speed multiplier (the in-game `[` / `]` keys and
    /// slider persist here). Default: 1.0.
    pub animation_speed: f32,
    /// Phase-chart stop overrides for the viewer's own turns
    /// (step name → "always" / "skip"). Mirrors
    /// `systems::phase_bar::StopConfig.my`.
    pub stops_my: std::collections::HashMap<crabomination::game::TurnStep, crate::systems::phase_bar::StopMode>,
    /// Stop overrides for opponents' turns (`StopConfig.opp`).
    pub stops_opp: std::collections::HashMap<crabomination::game::TurnStep, crate::systems::phase_bar::StopMode>,
    /// What Undo may take back: off (and another player's request declined
    /// for you), your last action, or any recent one from a list. Default:
    /// recent.
    pub takebacks: crate::systems::takeback::TakebackMode,
    /// How strong a local game's bots play (the menu's Bots row).
    /// Default: hard.
    pub bot_strength: crate::menu::BotStrength,
    /// Accessibility: no decorative motion — impact bursts, the hit flash,
    /// card jolts, mana motes, pulsing rings and flowing arrow light. Moves
    /// that carry game state (a card to its zone) and damage numerals stay.
    /// Default: false.
    pub reduced_motion: bool,
    /// Accessibility: the color blind friendly set of colors, and dashed
    /// frames where color alone told two apart (`crate::colors`). Default:
    /// false.
    pub color_blind: bool,
    /// Accessibility: brighter small print, solid panels, edges on buttons,
    /// wider card frames, a darker table (`crate::colors`). Default: false.
    pub high_contrast: bool,
    /// Sound-cue volume, 0 (off) to 1 (`systems::sound`). Default: 0.6.
    pub sound_volume: f32,
    /// Show the value net's read of your win chance in a duel
    /// (`ClientView::win_estimate`). Default: true.
    pub win_meter: bool,
    /// Cards look like their full art printing, if they have one
    /// (`crabomination_art::show_full_art`). Default: true.
    pub full_art: bool,
    /// Cards are in this language, as far as they are printed in it: one of
    /// `crabomination_art::languages::LANGUAGES`. Default: English.
    pub card_language: String,
    /// Say what the others did when your turn starts (`systems::recap`).
    /// Default: true.
    pub turn_recap: bool,
    /// With three players or more, the view leans to the board of whoever's
    /// turn it is (`systems::camera_zoom`). Default: true.
    pub follow_turn: bool,
    /// The bots may offer you deals (`systems::deals`). Default: true.
    pub bot_deals: bool,
    /// The bots say what they think of the game (`crabomination::characters`). Default: true.
    pub bot_talk: bool,
    /// Whole cards on the table, not their art under a large name
    /// (`card::table_face`). Default: false.
    pub whole_cards: bool,
    /// The first-game welcome (`systems::intro`) has been dismissed.
    pub seen_intro: bool,
    /// The guided first game (`lesson`) was offered, and turned down.
    pub lesson_declined: bool,
    /// A downloaded game asks GitHub for the latest version when it starts
    /// (`crate::updates`). Default: true.
    pub look_for_updates: bool,
    /// The new version that was offered and turned down; the next one is
    /// offered again.
    pub skipped_version: String,
}

impl Default for GameplayConfig {
    fn default() -> Self {
        Self {
            sort_hand: true,
            player_name: String::new(),
            second_name: String::new(),
            join_addr: String::new(),
            deck_path: String::new(),
            best_of_three: false,
            set: String::new(),
            host_online: false,
            animation_speed: 1.0,
            stops_my: Default::default(),
            stops_opp: Default::default(),
            takebacks: Default::default(),
            bot_strength: Default::default(),
            reduced_motion: false,
            color_blind: false,
            high_contrast: false,
            sound_volume: 0.6,
            win_meter: true,
            full_art: true,
            card_language: crabomination_art::languages::ENGLISH.into(),
            turn_recap: true,
            follow_turn: true,
            bot_deals: true,
            bot_talk: true,
            whole_cards: false,
            seen_intro: false,
            lesson_declined: false,
            look_for_updates: true,
            skipped_version: String::new(),
        }
    }
}

/// Apply `f` to the **live** config and write the whole document back.
///
/// Every persistence path must go through the [`ConfigStore`] resource.
/// The previous `update()` helper re-read the file, edited that copy and
/// wrote it out, leaving `ConfigStore` — built once at startup and never
/// re-synced — stale. Because `persist_stops` / `persist_animation_speed`
/// / the settings menu all rewrite the *whole* document from the store,
/// the next one to fire silently reverted whatever `update()` had written:
/// typing a player name in the menu and then nudging animation speed
/// in-game restored the old name.
pub fn update_store(store: &mut ConfigStore, f: impl FnOnce(&mut Config)) {
    f(&mut store.0);
    save(&store.0);
}


#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PathsConfig {
    /// Directory used as Bevy's asset root and card image cache.
    ///
    /// An absolute path is used verbatim. A relative path (the default
    /// `"assets"`) is resolved by [`PathsConfig::resolved_asset_dir`] to a
    /// fixed location that does not depend on the current working directory.
    pub asset_dir: String,
}

impl Default for PathsConfig {
    fn default() -> Self {
        Self { asset_dir: "assets".to_string() }
    }
}

impl PathsConfig {
    /// Resolve [`asset_dir`](Self::asset_dir) to an absolute path.
    ///
    /// An absolute configured path is returned as-is. A relative path is
    /// anchored so the binary finds its assets regardless of where it is
    /// launched from:
    /// - **a download** anchors to the player's data folder: its own may be
    ///   one it can't write card art to (`crate::install::data_dir`);
    /// - **debug builds** anchor to the crate source dir
    ///   (`CARGO_MANIFEST_DIR`), so `cargo run` / `cargo dev` locate
    ///   `crabomination_client/assets` from any working directory;
    /// - **release builds** anchor to the executable's own directory.
    pub fn resolved_asset_dir(&self) -> PathBuf {
        let configured = Path::new(&self.asset_dir);
        if configured.is_absolute() {
            return configured.to_path_buf();
        }
        asset_base_dir().join(configured)
    }
}

/// Base directory that a relative `asset_dir` is resolved against.
#[cfg(all(feature = "download", not(target_arch = "wasm32")))]
fn asset_base_dir() -> PathBuf {
    crate::install::data_dir()
}

#[cfg(all(debug_assertions, not(all(feature = "download", not(target_arch = "wasm32")))))]
fn asset_base_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[cfg(all(not(debug_assertions), not(all(feature = "download", not(target_arch = "wasm32")))))]
fn asset_base_dir() -> PathBuf {
    // Fall back to "." (current dir) only if the exe path is somehow
    // unavailable — practically never on supported platforms.
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Window mode for the primary window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowModeCfg {
    #[default]
    Windowed,
    Borderless,
}

#[derive(Debug, Clone, Resource, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphicsConfig {
    /// Windowed or borderless-fullscreen. Default: windowed.
    pub window_mode: WindowModeCfg,
    /// Windowed-mode resolution (the restore size when un-maximized).
    pub window_width: u32,
    pub window_height: u32,
    /// Maximize the window on launch (legacy default). Picking an explicit
    /// resolution in the settings menu turns this off.
    pub maximize_on_launch: bool,
    /// Render quality preset (shadows, AA, mesh detail — the shadow-map
    /// size and SMAA preset follow from it). Default: medium.
    pub render_quality: crate::render_quality::RenderQuality,
    /// Ambient light brightness. Default: 600.
    pub ambient_brightness: f32,
    /// Key directional light illuminance (lux). Default: 3500.
    pub key_light_illuminance: f32,
    /// Fill directional light illuminance (lux). Default: 1500.
    pub fill_light_illuminance: f32,
    /// Size of the 2-D UI — every panel, button and label — in percent;
    /// 0 = Auto, which grows past 100 % on a window taller than 1080
    /// logical px (`theme::ui_scale_for`). Default: Auto.
    pub ui_size: u16,
}

impl Default for GraphicsConfig {
    fn default() -> Self {
        Self {
            window_mode: WindowModeCfg::default(),
            window_width: 1600,
            window_height: 1000,
            maximize_on_launch: true,
            render_quality: crate::render_quality::RenderQuality::default(),
            ambient_brightness: 600.0,
            key_light_illuminance: 3500.0,
            fill_light_illuminance: 1500.0,
            ui_size: 0,
        }
    }
}



// ── Persistence systems ───────────────────────────────────────────────────────

use bevy::prelude::{DetectChanges, Res, ResMut};

/// Mirror phase-chart stop changes into the config file. Skips the
/// startup frame (`is_added`) and no-op writes.
pub fn persist_stops(
    stops: Res<crate::systems::phase_bar::StopConfig>,
    mut store: ResMut<ConfigStore>,
) {
    if !stops.is_changed() || stops.is_added() {
        return;
    }
    if store.0.gameplay.stops_my == stops.my && store.0.gameplay.stops_opp == stops.opp {
        return;
    }
    store.0.gameplay.stops_my = stops.my.clone();
    store.0.gameplay.stops_opp = stops.opp.clone();
    save(&store.0);
}

/// Mirror animation-speed changes (the `[` / `]` keys and the settings
/// slider) into the config file.
pub fn persist_animation_speed(
    speed: Res<crate::systems::animate::AnimationSpeed>,
    mut store: ResMut<ConfigStore>,
) {
    if !speed.is_changed() || speed.is_added() {
        return;
    }
    if (store.0.gameplay.animation_speed - speed.0).abs() < f32::EPSILON {
        return;
    }
    store.0.gameplay.animation_speed = speed.0;
    save(&store.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hand-edited config with a typo used to `panic!` out of `load()`,
    /// so the game refused to launch and the only UI that could have
    /// fixed the file was the one that wouldn't start.
    #[test]
    fn invalid_config_falls_back_to_defaults_instead_of_panicking() {
        let cfg = parse_or_default("this is not valid toml {{{", "test");
        let default = Config::default();
        assert_eq!(cfg.gameplay.sort_hand, default.gameplay.sort_hand);
        assert_eq!(cfg.graphics.window_width, default.graphics.window_width);
    }

    /// A key with the wrong *type* is the likeliest hand-edit slip
    /// (quoting a number), and takes the same path.
    #[test]
    fn wrong_typed_field_falls_back_to_defaults() {
        let cfg = parse_or_default("[graphics]\nwindow_width = \"1600\"\n", "test");
        assert_eq!(cfg.graphics.window_width, Config::default().graphics.window_width);
    }

    /// The fallback must not swallow a *valid* partial document — every
    /// section is `#[serde(default)]`, so absent keys keep their defaults
    /// while present ones are honoured.
    #[test]
    fn partial_config_keeps_present_values_and_defaults_the_rest() {
        let cfg = parse_or_default("[gameplay]\nplayer_name = \"Alice\"\n", "test");
        assert_eq!(cfg.gameplay.player_name, "Alice");
        assert_eq!(cfg.gameplay.animation_speed, Config::default().gameplay.animation_speed);
    }

    /// Every persistence path rewrites the *whole* document from
    /// `ConfigStore`, which is what made the stale-store bug destructive:
    /// an in-game animation-speed write reverted the menu's player name.
    /// That is only safe if a fully-populated config survives the
    /// serialize/deserialize round trip with no section dropped.
    #[test]
    fn whole_document_round_trips_with_every_section_populated() {
        let mut cfg = Config::default();
        cfg.paths.asset_dir = "/tmp/crab-assets".into();
        cfg.graphics.window_mode = WindowModeCfg::Borderless;
        cfg.graphics.window_width = 2560;
        cfg.graphics.maximize_on_launch = false;
        cfg.gameplay.player_name = "Alice".into();
        cfg.gameplay.join_addr = "10.0.0.2:7777".into();
        cfg.gameplay.deck_path = "decks/mono-red.txt".into();
        cfg.gameplay.animation_speed = 2.0;
        cfg.keybinds.insert("Chat".into(), "Enter".into());

        let back = parse_or_default(
            &toml::to_string_pretty(&cfg).expect("serialize"),
            "test",
        );

        assert_eq!(back.paths.asset_dir, "/tmp/crab-assets");
        assert_eq!(back.graphics.window_mode, WindowModeCfg::Borderless);
        assert_eq!(back.graphics.window_width, 2560);
        assert!(!back.graphics.maximize_on_launch);
        assert_eq!(back.gameplay.player_name, "Alice");
        assert_eq!(back.gameplay.join_addr, "10.0.0.2:7777");
        assert_eq!(back.gameplay.deck_path, "decks/mono-red.txt");
        assert_eq!(back.gameplay.animation_speed, 2.0);
        assert_eq!(back.keybinds.get("Chat").map(String::as_str), Some("Enter"));
    }

    #[test]
    fn gameplay_config_with_stops_roundtrips_through_toml() {
        use crate::systems::phase_bar::StopMode;
        use crabomination::game::TurnStep;
        let mut cfg = Config::default();
        cfg.gameplay.player_name = "Alice".into();
        cfg.gameplay.animation_speed = 1.5;
        cfg.gameplay.stops_my.insert(TurnStep::End, StopMode::Always);
        cfg.gameplay.stops_opp.insert(TurnStep::Upkeep, StopMode::Skip);
        let text = toml::to_string_pretty(&cfg).expect("serialize");
        let back: Config = toml::from_str(&text).expect("deserialize");
        assert_eq!(back.gameplay.player_name, "Alice");
        assert_eq!(back.gameplay.stops_my.get(&TurnStep::End), Some(&StopMode::Always));
        assert_eq!(back.gameplay.stops_opp.get(&TurnStep::Upkeep), Some(&StopMode::Skip));
        assert!((back.gameplay.animation_speed - 1.5).abs() < f32::EPSILON);
    }

    /// A config that doesn't parse is replaced by the next save; a copy stays.
    #[test]
    fn a_broken_config_is_kept_aside() {
        let path = config_path();
        crate::storage::write_whole(&path, "window_width = = 9").unwrap();
        crate::storage::keep_bad(&path);
        save(&Config::default());
        assert!(toml::from_str::<Config>(&fs::read_to_string(&path).unwrap()).is_ok());
        let bad = path.with_extension("toml.bad");
        assert_eq!(fs::read_to_string(&bad).unwrap(), "window_width = = 9");
        fs::remove_file(bad).unwrap();
    }
}
