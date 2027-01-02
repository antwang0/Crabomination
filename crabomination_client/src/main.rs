#![allow(clippy::too_many_arguments, clippy::type_complexity)]
// No terminal window behind a downloaded game.
#![cfg_attr(all(windows, feature = "download"), windows_subsystem = "windows")]

// The bot seat runs the engine's search (`MctsBot`, 256 iterations), so this
// program allocates like the simulator binaries do and takes their allocator
// with it. A `#[global_allocator]` is a whole-program decision, which is why
// it is stated here rather than pulled in through the engine's own feature.
// See `crabomination_client/Cargo.toml` for the measurement.
#[cfg(all(feature = "mimalloc", not(target_arch = "wasm32")))]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::f32::consts::PI;

use bevy::asset::AssetApp;
use bevy::asset::io::{AssetSource, AssetSourceBuilder, AssetSourceId, ErasedAssetReader};
use bevy::image::{ImageFilterMode, ImageSamplerDescriptor};
use bevy::light::{CascadeShadowConfig, DirectionalLightShadowMap, GlobalAmbientLight};
use bevy::anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening;
use bevy::picking::mesh_picking::MeshPickingPlugin;
use bevy::post_process::bloom::Bloom;
use bevy::camera::Hdr;
use bevy::{anti_alias::smaa::Smaa, prelude::*};

mod adventure;
mod asides;
mod audit;
mod boards;
mod bot_runner;
mod card;
mod champions;
mod colors;
mod config;
mod climb;
mod cubes;
mod daily;
mod dealing;
mod debug_export;
mod deck_builder;
#[cfg(not(target_arch = "wasm32"))]
mod deck_drop;
mod deck_import;
mod deck_link;
mod deck_picker;
mod deck_tile;
mod deck_versions;
mod famous;
mod game;
mod handover;
mod house;
mod install;
mod keybinds;
mod layout_harness;
mod lesson;
mod local_match;
mod look_back;
mod looks;
mod mana_text;
mod menu;
#[cfg(not(target_arch = "wasm32"))]
mod mistakes;
mod net_plugin;
mod online;
mod packs;
mod players;
mod render_quality;
mod replay;
mod runs;
mod saved_decks;
mod scryfall;
mod series;
mod sets;
#[cfg(not(target_arch = "wasm32"))]
mod site;
mod shared_screen;
mod storage;
#[cfg(target_arch = "wasm32")]
mod ws_client;
mod systems;
mod text;
mod theme;
mod ui_button;
mod ui_kit;
mod unfinished;
mod updates;

use menu::{AppState, MenuPlugin, start_net_session_from_menu};
use net_plugin::SinglePlayerPlugin;

use card::{
    init_shared_assets, CardHighlightAssets, CardMeshAssets, HandZoom,
    CARD_HEIGHT, CARD_WIDTH, create_rounded_rect_mesh, CORNER_RADIUS,
};
use render_quality::{ChangeQuality, RenderQuality};
use config::GraphicsConfig;
use game::{
    AltCastState, AttackingState, BlockingState, CardNames, FlippedHandCards, GameLog, GraveyardBrowserState,
    TargetingState,
};
use systems::game_ui::FastForward;
use systems::input_guard::text_input_active;
use systems::animate::{
    adjust_animation_speed, animate_combat_lurch, animate_draw_card,
    animate_mdfc_flip, animate_hand_slide,
    animate_hover_lift, animate_play_card, animate_fly_away, animate_return_to_hand,
    animate_reveal_peek, animate_send_to_graveyard, animate_tap, update_combat_lurch_targets,
    AnimationSpeed,
};
use systems::game_ui::{
    apply_swap_front_material, auto_advance_p0, cancel_pickers_on_escape,
    handle_ability_menu, handle_alt_cast_buttons,
    handle_hand_menu, spawn_hand_menu, HandMenuState,
    handle_auto_pass_toggle, handle_report_key, handle_game_input,
    handle_planar_die_keypress, handle_reveal_conspiracy_keypress, poll_action_buttons,
    poll_player_chip_clicks,
    setup_game_hud,
    spawn_ability_menu, spawn_alt_cast_modal, sync_command_zone, sync_flipped_hand_cards,
    sync_game_visuals,
    handle_audit_buttons, handle_surrender_button, pulse_urgent_pass_button,
    sync_audit_buttons, sync_player_hud_seat,
    sync_hint_chip_visibility, trigger_reveal_animation, update_attack_all_visibility,
    update_attack_button_label,
    animate_phase_banner, trigger_phase_banner, PhaseBannerTracker,
    record_life_history, sync_life_graph, toggle_life_graph, LifeHistory,
    update_combat_preview_panel,
    fit_log_height, position_log_below_opponents,
    draw_log, draw_log_bar, press_log_buttons, update_mana_pips, update_opponent_panel_tint, update_opponent_stats_rows,
    update_hint, update_pass_button, update_phase_chart, update_player_chip_target_outline,
    update_player_stats_chips, update_stack_panel,
    update_turn_text,
    ButtonState, GameLogicSet,
};
use systems::gizmos::{
    draw_active_seat_glow, draw_attachment_tethers, draw_attack_plan_arrows,
    draw_block_arrows, draw_legal_target_rings, draw_stack_arrows, draw_target_arrow,
};
use systems::quality::{
    close_settings_on_esc, handle_ask_again, handle_leave_game_button, open_settings_on_esc, say_what_leaving_does,
    setup_quality_panel, sync_settings_visibility, SettingsOpen,
};
use systems::ui::{
    exile_browser, graveyard_browser, graveyard_card_hover_name, graveyard_recast_click,
    highlight_hovered_cards, hover_card_preview,
    toggle_shortcut_help, update_castable_highlights, update_dying_highlights,
    update_activatable_highlights, peek_popup, pile_tooltip, reveal_popup, RevealPopupState,
};
use systems::decision_ui::{spawn_decision_ui, drag_order_cards, handle_order_moves, handle_damage_assign_buttons, handle_card_pick_tiles, search_card_pick, handle_card_pick_hand_click, update_card_pick_readout, update_card_pick_highlights, handle_decision_choices, handle_color_keys, handle_confirm, handle_decision_cancel, handle_mulligan_buttons, spawn_mode_pick_ui, handle_mode_pick_buttons, handle_optional_always, handle_choose_modes_toggle, handle_amount_buttons, handle_divide_damage_buttons, handle_creature_type_buttons, handle_randomizer_buttons, DecisionUiState};

/// Marks the decorative ground plane so quality changes can update its mesh.
#[derive(Component)]
struct GroundPlane;

/// What something that went wrong does to the game. Something asked of a
/// panel that is gone already is a slip of ours that nobody at the table has
/// to lose a game to: it is written down. Our own builds stop at it.
fn went_wrong(error: BevyError, at: bevy::ecs::error::ErrorContext) {
    use bevy::ecs::error::{ErrorContext, error as write_down, match_severity};
    if !cfg!(debug_assertions) && matches!(at, ErrorContext::Command { .. }) {
        write_down(error, at);
    } else {
        match_severity(error, at);
    }
}

/// Marks the primary 3D camera so quality changes can update its SMAA setting.
#[derive(Component)]
pub struct MainCamera;

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    deep_threads();
    #[cfg(target_arch = "wasm32")]
    {
        crabomination::set_up();
        // The worker of a match (`local_match::browser`), which is this program too.
        if web_sys::window().is_none() {
            return local_match::browser::play();
        }
    }
    if std::env::args().skip(1).any(|a| a == "--version") {
        println!("Crabomination {}", install::VERSION);
        return;
    }
    if std::env::args().skip(1).any(|a| a == "--update") {
        match updates::from_terminal() {
            Ok(done) => println!("{done}"),
            Err(why) => {
                eprintln!("{why}");
                std::process::exit(1);
            }
        }
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    install::set_up();
    let cfg = config::load();

    // CLI: `--load-state <path>` boots straight into inspection mode on
    // the named debug snapshot, skipping the menu. Anything else (no
    // args, unknown flags) falls through to the normal menu flow.
    let load_state_arg: Option<std::path::PathBuf> = std::env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .windows(2)
        .find_map(|w| (w[0] == "--load-state").then(|| std::path::PathBuf::from(&w[1])));

    // CLI: `--play <format>` boots straight into a local-bot match of the
    // given format (e.g. `--play commander` for the 4-player FFA), skipping
    // the menu. Handy for verifying format-specific layouts.
    let play_format_arg: Option<menu::MatchFormat> = std::env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .windows(2)
        .find_map(|w| (w[0] == "--play").then(|| menu::MatchFormat::from_cli(&w[1])))
        .flatten();

    // Resolve once: a relative `asset_dir` is anchored to a fixed location
    // (crate source dir in debug, exe dir in release) so the prefetch cache
    // and Bevy's asset root agree regardless of the working directory.
    // (Browser: asset paths are URLs fetched relative to the page, so the
    // native filesystem anchoring doesn't apply — serve from "assets".)
    let asset_dir = if cfg!(target_arch = "wasm32") {
        std::path::PathBuf::from("assets")
    } else {
        cfg.paths.resolved_asset_dir()
    };
    // A custom/fresh asset dir starts empty — materialize the embedded
    // core assets (fonts, cardback) before anything reads them.
    #[cfg(not(target_arch = "wasm32"))]
    crabomination_art::materialize_core_assets(&asset_dir);
    // Token art fetched by type rather than name is often the wrong token
    // entirely; clear it once so the prefetch below fetches it by name.
    #[cfg(not(target_arch = "wasm32"))]
    crabomination_art::purge_type_matched_token_art(&asset_dir, crabomination_art::TOKEN_NAMES);
    // Token art saved before its printing's colours and P/T were recorded
    // beside it: fetch it again with them (`TokenArtFace`).
    #[cfg(not(target_arch = "wasm32"))]
    crabomination_art::purge_token_art_without_face(&asset_dir, crabomination_art::TOKEN_NAMES);
    // Card art downloads on demand, on background threads: only images a
    // match puts on screen (`scryfall::card_asset_path`) or deals
    // (`scryfall::want_match_art`), never the whole catalog — that is
    // `fill_art`'s job. Missing images render as name placeholders (see
    // `CardPlaceholderReader`) and hot-swap to real art as downloads land
    // (`reload_completed_images`); the menu shows live progress.
    let image_prefetch = scryfall::ImagePrefetch::default();
    let harness = layout_harness::HarnessArgs::parse(&std::env::args().skip(1).collect::<Vec<_>>());
    #[cfg(not(target_arch = "wasm32"))]
    if harness.screenshot.is_some() || harness.fixture_seats.is_some() {
        storage::keep_apart();
    }
    // Every game you play is kept, replayable action by action, under
    // `<config dir>/crabomination/games` (the newest 100, ~0.5 MB each):
    // attach one to a bug report and it replays exactly
    // (`bot_ladder --replay`, `server::game_record`). The client replays them
    // too (`replay`).
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(dir) = storage::games() {
        crabomination::server::game_record::record_games_in(dir, 100);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crabomination_art::show_full_art(cfg.gameplay.full_art);
        crabomination_art::show_language(&cfg.gameplay.card_language);
        let progress = image_prefetch.clone();
        let dir = asset_dir.clone();
        std::thread::spawn(move || {
            // The catalog walk is the lookup table from a requested filename
            // to how Scryfall serves it (`crabomination_art::SpecSet`).
            let mut spec_set = crabomination_art::SpecSet::default();
            let demo = crabomination::demo::build_demo_state();
            for player in &demo.players {
                for card in player.library.iter().chain(&player.hand).chain(&player.graveyard) {
                    spec_set.visit(&card.definition);
                }
            }
            for factory in crabomination::catalog::all_known_factories() {
                spec_set.visit(&factory());
            }
            crabomination_art::serve_requested_images(spec_set.into_specs(), &dir, &progress);
        });
    }
    // Browser: no prefetch — card art loads over HTTP through the asset
    // server (the browser cache is the disk cache). Mark the progress latch
    // done so the menu doesn't show a stuck download bar.
    #[cfg(target_arch = "wasm32")]
    {
        scryfall::printed::speak(&cfg.gameplay.card_language);
        image_prefetch.finished.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    let gfx = cfg.graphics;
    let mut gameplay = cfg.gameplay;
    // Whole-config resource for the persistence systems (settings writes
    // rewrite the file without losing other sections). Cloned before the
    // sections move into their own resources below.
    let mut cfg_store = config::ConfigStore(config::Config {
        paths: cfg.paths.clone(),
        graphics: gfx.clone(),
        gameplay: gameplay.clone(),
        look: cfg.look.clone(),
        keybinds: cfg.keybinds.clone(),
    });
    let keybinds = keybinds::Keybinds::from_overrides(&cfg.keybinds);
    // A local match answers a Hint with the local pilot's own pick.
    crabomination::server::hint::set_hint_bot(menu::hint_bot);
    crabomination::server::options::set_player(menu::weigher);
    let initial_stops = systems::phase_bar::StopConfig {
        my: gameplay.stops_my.clone(),
        opp: gameplay.stops_opp.clone(),
    };
    let initial_anim_speed = AnimationSpeed(gameplay.animation_speed.clamp(0.25, 4.0));
    let cfg_window_mode = gfx.window_mode;
    // `--ui-size N` for this run only; nothing saves it unless a setting
    // is changed.
    if let Some(percent) = harness.ui_size {
        cfg_store.0.graphics.ui_size = percent;
    }
    if harness.looks {
        cfg_store.0.look.mine = layout_harness::sample_look(0);
    }
    // `--color-blind` and `--high-contrast` likewise.
    gameplay.color_blind |= harness.color_blind;
    gameplay.high_contrast |= harness.high_contrast;
    // Before anything is drawn; from here `colors::apply_color_mode` has it.
    colors::ColorMode::of(&gameplay).set();
    // `--window WxH` pins the size (and skips `maximize_window`) so the
    // layout harness can render one aspect ratio after another.
    let (cfg_window_w, cfg_window_h) = harness.window.unwrap_or((gfx.window_width, gfx.window_height));
    let cfg_quality = gfx.render_quality;

    // Custom Default asset source: it wraps the normal file reader and
    // synthesizes a white name-placeholder PNG for any missing card image,
    // so art-less (synthesized / 404) cards need NO files on disk — the
    // prefetch above writes only real downloads. Must be registered before
    // AssetPlugin is added (sources are built at that point).
    let asset_dir_str = asset_dir.to_string_lossy().into_owned();
    let placeholder_font = std::sync::Arc::new(scryfall::load_placeholder_font(&asset_dir));
    let mut default_reader_factory = AssetSource::get_default_reader(asset_dir_str);

    App::new()
        .set_error_handler(went_wrong)
        .register_asset_source(
            AssetSourceId::Default,
            AssetSourceBuilder::new(move || {
                Box::new(scryfall::CardPlaceholderReader::new(
                    default_reader_factory(),
                    placeholder_font.clone(),
                )) as Box<dyn ErasedAssetReader>
            }),
        )
        // DefaultPlugins must come first — its StatesPlugin is what makes
        // `init_state::<AppState>()` work for MenuPlugin.
        .add_plugins((
            DefaultPlugins
                .set(ImagePlugin {
                    default_sampler: ImageSamplerDescriptor {
                        // 16x anisotropic filtering — keeps card text sharp at oblique angles.
                        anisotropy_clamp: 16,
                        mag_filter: ImageFilterMode::Linear,
                        min_filter: ImageFilterMode::Linear,
                        mipmap_filter: ImageFilterMode::Linear,
                        ..ImageSamplerDescriptor::default()
                    },
                })
                .set(AssetPlugin {
                    file_path: asset_dir.to_string_lossy().into_owned(),
                    // There are none, and a browser would ask its host for
                    // each card's.
                    meta_check: bevy::asset::AssetMetaCheck::Never,
                    ..default()
                })
                // Open sized to the display rather than at winit's tiny
                // 1280×720 default: `maximize_window` (a Startup system)
                // maximizes the primary window to fill whatever monitor
                // it's on, so the full HUD — including the bottom hand fan,
                // which clips below ~800px tall — is always visible. The
                // resolution below is only the "restore" size if the user
                // un-maximizes. The HUD anchors fixed-pixel panels to all
                // four corners (turn/log ~280px right, player panel ~260px
                // left, stack ~420px centred) and the hand needs vertical
                // room, so the resize floor is raised to 1024×768 — below
                // that the corner panels overlap and the hand clips.
                .set(WindowPlugin {
                    // `handover::close_window` does, unless others play here.
                    close_when_requested: false,
                    primary_window: Some(Window {
                        title: systems::attention::TITLE.into(),
                        mode: match cfg_window_mode {
                            config::WindowModeCfg::Windowed => bevy::window::WindowMode::Windowed,
                            config::WindowModeCfg::Borderless =>
                                bevy::window::WindowMode::BorderlessFullscreen(
                                    bevy::window::MonitorSelection::Primary,
                                ),
                        },
                        resolution: bevy::window::WindowResolution::new(
                            cfg_window_w, cfg_window_h,
                        ),
                        position: bevy::window::WindowPosition::Centered(
                            bevy::window::MonitorSelection::Primary,
                        ),
                        // Not in the browser: winit applies the minimum as the
                        // canvas's CSS `min-width`/`min-height`, which beats
                        // the page's 100vh — a viewport under 768 px clipped
                        // the bottom of the table and shifted every click.
                        resize_constraints: if cfg!(target_arch = "wasm32") {
                            default()
                        } else {
                            bevy::window::WindowResizeConstraints {
                                min_width: 1024.0,
                                min_height: 768.0,
                                ..default()
                            }
                        },
                        // Browser: the canvas follows the page (and the
                        // window's resizes) instead of the configured size.
                        fit_canvas_to_parent: true,
                        ..default()
                    }),
                    ..default()
                }),
            MeshPickingPlugin,
        ))
        .insert_resource(cfg_store)
        .insert_resource(image_prefetch)
        .add_plugins((
            SinglePlayerPlugin,
            MenuPlugin,
            ui_kit::UiKitPlugin,
            systems::attention::AttentionPlugin,
            theme::UiFontsPlugin,
            colors::ColorsPlugin,
            ui_button::UiButtonPlugin,
            (systems::scroll::ScrollPlugin, systems::rulings::RulingsPlugin),
            systems::draft::DraftPlugin,
            deck_builder::DeckBuilderPlugin,
            (series::SeriesPlugin, runs::RunsPlugin, looks::LooksPlugin),
            (cubes::CubesPlugin, sets::SetsPlugin, packs::PacksPlugin, house::HousePlugin, shared_screen::SharedScreenPlugin, look_back::LookBackPlugin, daily::DailyPlugin),
            (
                (adventure::AdventurePlugin, climb::ClimbPlugin, famous::FamousPlugin),
                boards::BoardsPlugin,
                #[cfg(not(target_arch = "wasm32"))]
                mistakes::MistakesPlugin,
            ),
            systems::lobby_ui::LobbyUiPlugin,
            systems::game_ui::TableAwarenessPlugin,
        ))
        .insert_resource(DirectionalLightShadowMap { size: cfg_quality.shadow_map_size() })
        .insert_resource(gfx)
        .insert_resource(gameplay)
        .insert_resource(cfg_quality)
        .add_message::<ChangeQuality>()
        .insert_resource(GameLog::default())
        .insert_resource(PhaseBannerTracker::default())
        .init_resource::<systems::game_ui::life_ticker::LifeTicker>()
        .insert_resource(LifeHistory::default())
        .insert_resource(FastForward::default())
        .init_resource::<systems::takeback::Takeback>()
        .init_resource::<systems::takeback::RewindHold>()
        .init_resource::<systems::takeback::UndoHistoryOpen>()
        .init_resource::<systems::takeback::RewindSnap>()
        .insert_resource(TargetingState::default())
        .insert_resource(game::LegalTargets::default())
        .insert_resource(game::PendingModalCast::default())
        .insert_resource(BlockingState::default())
        .insert_resource(AttackingState::default())
        .insert_resource(AltCastState::default())
        .insert_resource(game::SplitCastState::default())
        .insert_resource(game::PayTimesState::default())
        .insert_resource(game::SpreeCastState::default())
        .insert_resource(game::HelperTapState::default())
        .insert_resource(FlippedHandCards::default())
        .insert_resource(CardNames::default())
        .insert_resource(GraveyardBrowserState::default())
        .init_resource::<game::ExileBrowserState>()
        .insert_resource(RevealPopupState::default())
        .insert_resource(initial_anim_speed)
        .insert_resource(ButtonState::default())
        .insert_resource(HandZoom::default())
        .insert_resource(systems::kb_cursor::KeyboardCursor::default())
        .insert_resource(SettingsOpen::default())
        .insert_resource(systems::esc::EscFocus::default())
        .insert_resource(audit::AuditTarget::default())
        .insert_resource(audit::AuditPoolFilter::default())
        .insert_resource(audit::ShowVerifiedCards::default())
        .insert_resource(audit::load_audited_cards())
        .insert_resource(DecisionUiState::default())
        .init_resource::<systems::decision_ui::AutoOptionalAnswers>()
        .init_resource::<systems::decision_ui::TriggerOrders>()
        .init_resource::<systems::commander_ui::CommanderDamageFlash>()
        .insert_resource(systems::debug_console::DebugConsoleState::default())
        .init_resource::<game::AbilityMenuState>()
        .init_resource::<HandMenuState>()
        .init_resource::<systems::report::ReportState>()
        .init_resource::<handover::Goodbye>()
        .init_resource::<handover::MovingOn>()
        .add_systems(Update, (handover::close_window, handover::say_goodbye, handover::show_goodbye).chain())
        .init_resource::<systems::game_ui::SurrenderConfirm>()
        .insert_resource(initial_stops)
        .insert_resource(menu::CliBootHint(load_state_arg))
        // CLI: a replay file, as a system hands one over that the player
        // opens with the game.
        .insert_resource(replay::Asked(
            std::env::args().nth(1).map(std::path::PathBuf::from).filter(|file| replay::shared::is_one(file)),
        ))
        .insert_resource(menu::CliBootFormat(play_format_arg))
        .insert_resource(harness.clone())
        .insert_resource(scryfall::CardArtDir(asset_dir.clone()))
        // Draw only when something changes; a harness screenshot run keeps
        // the continuous loop so its timed captures don't move.
        .add_plugins((
            systems::frame_pacing::FramePacingPlugin { continuous: harness.screenshot.is_some() },
            systems::perf_hud::PerfHudPlugin,
            systems::shadows::ShadowsPlugin,
            systems::AudioCuesPlugin,
            systems::gamepad::GamepadKeysPlugin,
            systems::touch::TouchPlugin,
            replay::ReplayPlugin,
            lesson::LessonPlugin,
        ))
        .init_resource::<layout_harness::ScreenshotClock>()
        .add_systems(
            Update,
            (
                layout_harness::open_settings_for_screenshot.run_if(in_state(AppState::InGame)),
                layout_harness::open_shortcut_help_for_screenshot.run_if(in_state(AppState::InGame)),
                layout_harness::collapse_log_for_screenshot.run_if(in_state(AppState::InGame)),
                layout_harness::open_deck_picker_for_screenshot.run_if(in_state(AppState::Menu)),
                layout_harness::open_keymap_for_screenshot.run_if(in_state(AppState::Menu)),
                layout_harness::start_puzzle_for_screenshot.run_if(in_state(AppState::Menu)),
                layout_harness::start_draft_for_screenshot.run_if(in_state(AppState::Menu)),
                layout_harness::draft_picks_for_screenshot
                    .run_if(|args: Res<layout_harness::HarnessArgs>, session: Option<Res<systems::draft::DraftSession>>| {
                        args.draft_picks > 0 && session.is_some()
                    }),
                layout_harness::go_online_for_screenshot
                    .after(layout_harness::open_deck_picker_for_screenshot)
                    .run_if(in_state(AppState::Menu)),
                layout_harness::watch_or_look_back_for_screenshot
                    .after(layout_harness::open_deck_picker_for_screenshot)
                    .run_if(in_state(AppState::Menu)),
                layout_harness::show_for_screenshot.run_if(in_state(AppState::InGame)),
                (layout_harness::import_for_screenshot, layout_harness::open_deck_builder_for_screenshot)
                    .after(layout_harness::open_deck_picker_for_screenshot)
                    .run_if(in_state(AppState::Menu)),
                layout_harness::capture_screenshot,
                layout_harness::spawn_mana_gallery.run_if(in_state(AppState::InGame)),
                layout_harness::hover_card_for_screenshot.run_if(in_state(AppState::InGame)),
                layout_harness::hover_tip_for_screenshot.run_if(in_state(AppState::InGame)),
                #[cfg(not(target_arch = "wasm32"))]
                layout_harness::play_pad_file.run_if(|args: Res<layout_harness::HarnessArgs>| args.pad.is_some()),
                layout_harness::hold_alt_for_screenshot.run_if(in_state(AppState::InGame)),
                layout_harness::take_back_for_screenshot.run_if(in_state(AppState::InGame)),
                layout_harness::zoom_on_card_for_screenshot
                    .after(crate::systems::camera_zoom::camera_zoom)
                    .run_if(in_state(AppState::InGame)),
            ),
        )
        .add_systems(
            PreUpdate,
            (
                layout_harness::inject_damage_for_screenshot,
                layout_harness::inject_recap_for_screenshot.run_if(in_state(AppState::InGame)),
                layout_harness::stage_combat_for_screenshot.run_if(in_state(AppState::InGame)),
                layout_harness::stage_decision_for_screenshot.run_if(in_state(AppState::InGame)),
                layout_harness::swing_life_for_screenshot.run_if(in_state(AppState::InGame)),
                layout_harness::end_game_for_screenshot.run_if(in_state(AppState::InGame)),
                layout_harness::fire_impacts_for_screenshot.run_if(in_state(AppState::InGame)),
            )
                .after(crate::net_plugin::poll_net),
        )
        // The stack panel sits beside the 3-D stack lane.
        // Mana symbols in UI text, in every state (the draft shows costs too).
        // After `Update`, whose systems despawn the nodes it rebuilds (a
        // tooltip closing), and before the UI lays the new rows out.
        .init_resource::<mana_text::PipImages>()
        .add_systems(PostUpdate, mana_text::sync_mana_text.before(bevy::ui::UiSystems::Prepare))
        // A card focus dims fades its overlays with it, after their own
        // systems have painted them (`systems::focus`).
        .add_systems(PostUpdate, systems::focus::fade_card_overlays.before(bevy::ui::UiSystems::Prepare))
        .add_systems(PostUpdate, systems::ui::fade_in_hover_preview.before(bevy::ui::UiSystems::Prepare))
        .add_systems(
            PostUpdate,
            systems::top_banners::place_top_banners
                .after(bevy::ui::UiSystems::PostLayout)
                .run_if(in_state(AppState::InGame)),
        )
        // Combat, targeting and stack arrows, as geometry (`systems::arrows`).
        .init_resource::<systems::arrows::Arrows>()
        .add_systems(PostUpdate, systems::arrows::render_arrows)
        .init_resource::<systems::glow::Glow>()
        .add_systems(PostUpdate, systems::glow::render_glow)
        // A hovered battlefield card's tilt toward the camera is taken off
        // before `Update` and put back after it (`animate::HoverTilt`).
        .add_systems(First, systems::animate::untilt_hovered_cards)
        .add_systems(
            PostUpdate,
            systems::animate::tilt_hovered_cards.before(bevy::transform::TransformSystems::Propagate),
        )
        .add_systems(Startup, layout_harness::ignore_mouse_for_screenshot)
        .add_systems(Startup, setup)
        .add_systems(Startup, maximize_window)
        // Resolution-driven hand zoom + 2-D UI scale — both run every
        // frame but only write when the chosen tier flips, so they're
        // effectively free.
        .add_systems(
            Update,
            (update_hand_zoom_from_window, update_ui_scale_from_window),
        )
        // HUD scaffolding + network connection only spawn once the menu picks
        // a mode and we transition into the in-game state.
        .add_systems(
            OnEnter(AppState::InGame),
            (
                start_net_session_from_menu,
                setup_game_hud,
                setup_quality_panel,
            ),
        )
        // Phase-chart stop toggles (click a step row to cycle stop/skip).
        .add_systems(
            Update,
            systems::phase_bar::handle_phase_chart_clicks
                .run_if(in_state(AppState::InGame)),
        )
        // Main-menu Settings panel.
        .init_resource::<systems::settings_menu::MenuSettingsOpen>()
        .init_resource::<systems::keymap_panel::KeymapPanel>()
        .insert_resource(systems::match_history::MatchHistory::load())
        .init_resource::<systems::match_history::HistoryOpen>()
        .init_resource::<systems::match_history::HistoryPage>()
        .init_resource::<systems::numbers::About>()
        .init_resource::<systems::numbers::Drawn>()
        .add_systems(
            Update,
            (
                systems::match_history::handle_history_open,
                systems::match_history::watch_game,
                systems::match_history::share_game,
                systems::numbers::choose,
                systems::match_history::sync_history_panel,
            )
                .chain()
                .run_if(in_state(AppState::Menu)),
        )
        .add_systems(
            Update,
            (
                (systems::settings_menu::handle_settings_open, systems::settings_menu::sync_settings_panel)
                    .chain()
                    .run_if(in_state(AppState::Menu)),
                systems::settings_menu::handle_setting_rows,
                systems::settings_menu::update_setting_values,
                // After the settings' Esc, which defers to this one.
                systems::keymap_panel::handle_keymap_input.after(close_settings_on_esc),
                systems::keymap_panel::sync_keymap_panel,
            )
                .chain()
                .run_if(|state: Res<State<AppState>>| matches!(state.get(), AppState::InGame | AppState::Menu)),
        )
        // Settings persistence: mirror stop/animation-speed changes into
        // config.toml (each system early-outs on no change).
        .add_systems(
            Update,
            (config::persist_stops, config::persist_animation_speed),
        )
        // Hot-swap freshly downloaded card art over its placeholder.
        .add_systems(Update, (scryfall::reload_completed_images, scryfall::follow_the_language, scryfall::round_card_corners, deck_tile::show_card_art))
        // Audit-mode card picker.
        .add_systems(OnEnter(AppState::Audit), audit::spawn_audit_picker)
        .add_systems(OnExit(AppState::Audit), audit::despawn_audit_picker)
        .add_systems(OnEnter(AppState::Menu), (audit::clear_audit_target, systems::game_over::forget_auto_rematch))
        .add_systems(
            Update,
            audit::handle_audit_picker.run_if(in_state(AppState::Audit)),
        )
        // Audit-mode HUD buttons: sync visibility every frame, handle
        // click → save + return to picker.
        .add_systems(
            Update,
            (
                sync_audit_buttons,
                handle_audit_buttons,
                handle_surrender_button,
                crate::systems::game_ui::hide_actions_when_out,
                crate::systems::watching::sync_watching,
                crate::systems::watching::control_watching,
                crate::systems::watching::keep_showing,
            )
                .run_if(in_state(AppState::InGame)),
        )
        // Button polling runs first so handle_game_input can read latched state.
        // `poll_player_chip_clicks` must run after `poll_action_buttons` so it
        // can fill the chip slot that the action-button poll first cleared.
        .add_systems(
            Update,
            (poll_action_buttons, poll_player_chip_clicks, systems::drag_act::track_drag)
                .chain()
                .before(handle_game_input)
                .run_if(in_state(AppState::InGame)),
        )
        .init_resource::<systems::drag_act::DragAct>()
        // Escape arbitration. `compute_esc_focus` names the one surface
        // that owns this frame's press; it runs in `PreUpdate` so every
        // consumer is order-independent and nothing in the `Update` graph
        // has to move (see `systems::esc` for why a chained set cannot
        // work here — `cancel_pickers_on_escape` is pinned *after*
        // `handle_game_input` and the keyboard cursor *before* it, which
        // closes into a cycle).
        // `.after(InputSystems)` is load-bearing: `keyboard_input_system`
        // also runs in `PreUpdate`, so without it Bevy is free to schedule
        // this first and read *last* frame's `just_pressed` — Esc would
        // act a frame late, or on a press that had already been handled.
        .add_systems(
            PreUpdate,
            (
                systems::esc::compute_esc_focus
                    .after(bevy::input::InputSystems)
                    .after(systems::gamepad::PadKeys),
                systems::reactions::hold_the_keys,
            ),
        )
        // The pause menu sits at both ends of the precedence: it closes
        // ahead of everything, and opens only on a press no open surface
        // wanted. Neither half needs an ordering constraint.
        .add_systems(
            Update,
            (close_settings_on_esc, open_settings_on_esc, sync_settings_visibility)
                .chain()
                .run_if(in_state(AppState::InGame)),
        )
        // Keyboard cursor: Tab/Arrows update `KeyboardCursor.selection`
        // before `handle_game_input` reads it as a fallback for clicks.
        .add_systems(
            Update,
            (
                systems::kb_cursor::drop_kb_selection_on_mouse,
                systems::kb_cursor::handle_keyboard_cursor_input,
                // A click on an opponent's hand fan targets that player.
                systems::kb_cursor::mirror_opponent_hand_hover,
            )
                .chain()
                .before(handle_game_input)
                .run_if(in_state(AppState::InGame)),
        )
        // Take-backs: marks and rewinds apply right after the poll that heard
        // them, so they land before this frame's events reach the log, the
        // stats and the life graph, and a rewind's cleared table is gone
        // before any `Update` system can touch a card in it (ordered among
        // them, an unordered system's command on a card it despawned
        // panicked). The Undo button and `Z` ask for one.
        .add_systems(
            PreUpdate,
            systems::takeback::apply_rewinds
                .after(crate::net_plugin::poll_net)
                .run_if(in_state(AppState::InGame)),
        )
        .add_systems(
            Update,
            (
                systems::takeback::request_undo,
                systems::takeback::update_undo_button,
                systems::takeback::sync_undo_history,
                systems::takeback::handle_undo_history_rows,
                systems::takeback::sync_asked_banner,
                systems::takeback::answer_take_backs,
                systems::stand_in::sync_away_panel,
                systems::stand_in::vote_for_a_bot,
                systems::stand_in::copy_invite,
                asides::show_put_aside_button,
                asides::press_put_aside_button,
                asides::sync_aside_panel,
                asides::answer_aside,
                asides::forget_finished,
                handover::go_along,
                handover::sync_moving_panel,
                handover::answer_moving,
                systems::takeback::snap_rebuilt_table.after(sync_game_visuals),
            )
                .run_if(in_state(AppState::InGame)),
        )
        // Game logic: auto-advance → player input
        .add_systems(
            Update,
            (
                auto_advance_p0.in_set(GameLogicSet),
                handle_game_input.in_set(GameLogicSet).after(auto_advance_p0),
                systems::game_ui::press_turn_buttons.in_set(GameLogicSet).after(handle_game_input),
            )
                // Ordering against `poll_action_buttons` alone was not enough:
                // `.chain()` orders the two pollers against each other, but
                // left `poll_player_chip_clicks` and `handle_game_input`
                // mutually unordered. `poll_action_buttons` *clears* the chip
                // slot and `poll_player_chip_clicks` *fills* it, so on any
                // frame the scheduler ran the input system before the fill,
                // the click was read as `None` and dropped — clicking a
                // player's HUD box to target them did nothing. That box is the
                // only mouse affordance for a player target (the 3-D disc is
                // gone), so this took player targeting with it.
                .after(poll_player_chip_clicks)
                .run_if(in_state(AppState::InGame)),
        )
        // Visual sync (after game logic)
        .add_systems(
            Update,
            (card::sync_seat_piles, sync_game_visuals)
                .chain()
                .after(GameLogicSet)
                .run_if(in_state(AppState::InGame)),
        )
        // Keyboard selection marker — runs after sync so freshly-spawned
        // hand / bf entities exist; mirrors into `CardHovered` so the
        // existing hover highlight + hand-card lift react for free.
        .add_systems(
            Update,
            (
                systems::kb_cursor::apply_keyboard_selection,
                systems::kb_cursor::sync_kb_hover_marker,
            )
                .chain()
                .after(sync_game_visuals)
                .run_if(in_state(AppState::InGame)),
        )
        // MDFC flip sync — runs after visual sync so freshly-spawned hand
        // cards see their flipped state immediately on the next frame.
        .add_systems(
            Update,
            sync_flipped_hand_cards
                .after(sync_game_visuals)
                .run_if(in_state(AppState::InGame)),
        )
        // Settled stack cards follow the lane as the stack deepens or the
        // camera refits; after visual sync, which places a card as it joins.
        .add_systems(
            Update,
            systems::game_ui::settle_stack_lane
                .after(sync_game_visuals)
                .run_if(in_state(AppState::InGame)),
        )
        // Command zone sync — spawns visuals for each card in any
        // player's command zone. Independent of the main game-visual
        // sync (no animation handoff with hand/battlefield).
        .add_systems(
            Update,
            sync_command_zone
                .after(sync_game_visuals)
                .run_if(in_state(AppState::InGame)),
        )
        // Life totals count to their new value, with a numeral beside the
        // seat's HUD row (`life_ticker`). The count starts before the rows
        // are rebuilt, so they're built on its first frame.
        .add_systems(
            Update,
            (
                systems::game_ui::life_ticker::track_life_changes
                    .before(update_player_stats_chips)
                    .before(update_opponent_stats_rows),
                systems::game_ui::life_ticker::tick_life_readouts,
                systems::game_ui::life_ticker::place_life_numerals,
            )
                .run_if(in_state(AppState::InGame)),
        )
        // HUD refresh (after game logic)
        .add_systems(
            Update,
            (
                update_turn_text,
                update_player_stats_chips,
                update_mana_pips,
                update_opponent_stats_rows,
                update_opponent_panel_tint,
                (systems::recap::toggle_recap, systems::recap::sync_recap).chain().after(systems::recap::follow_the_others),
                (
                    crate::systems::game_ui::fit_opponent_panel,
                    (position_log_below_opponents, fit_log_height).chain(),
                    crate::systems::game_ui::toggle_game_log,
                ),
                update_hint,
                update_phase_chart,
                (press_log_buttons, draw_log_bar, draw_log).chain(),
                update_stack_panel,
                update_combat_preview_panel,
                update_pass_button,
                pulse_urgent_pass_button,
                update_attack_all_visibility,
                update_attack_button_label,
                sync_player_hud_seat,
                update_player_chip_target_outline,
                sync_hint_chip_visibility,
            )
                .after(handle_game_input)
                .run_if(in_state(AppState::InGame)),
        )
        // Visual / animation systems
        .add_systems(
            Update,
            (
                highlight_hovered_cards,
                animate_hover_lift,
                peek_popup,
                graveyard_browser,
                exile_browser,
                pile_tooltip,
                reveal_popup,
                animate_draw_card,
                animate_hand_slide,
                animate_play_card,
                animate_fly_away,
                animate_send_to_graveyard,
                animate_tap,
                animate_reveal_peek,
                trigger_reveal_animation,
                // Keyboard-only: `[` `]` `\` are typeable, so a text
                // surface owning the keyboard suppresses them.
                adjust_animation_speed.run_if(not(text_input_active)),
            )
                .run_if(in_state(AppState::InGame)),
        )
        // Separate add_systems call to stay under Bevy's 20-tuple limit.
        .add_systems(
            Update,
            (
                update_castable_highlights,
                update_dying_highlights,
                update_activatable_highlights,
                // `?` is Shift+Slash — typeable, like the two above.
                toggle_shortcut_help.run_if(not(text_input_active)),
                trigger_phase_banner,
                animate_phase_banner,
                record_life_history,
                toggle_life_graph.run_if(not(text_input_active)),
                sync_life_graph,
                hover_card_preview,
            )
                .run_if(in_state(AppState::InGame)),
        )
        // Combat lurch: read attacker/blocker state, lerp Z forward.
        // Must run after animate_hover_lift since that system overwrites
        // transform.translation each frame from `base_translation`.
        .add_systems(
            Update,
            (update_combat_lurch_targets, animate_combat_lurch, systems::animate::animate_jolt)
                .chain()
                .after(animate_hover_lift)
                .run_if(in_state(AppState::InGame)),
        )
        .add_systems(Update, animate_mdfc_flip.run_if(in_state(AppState::InGame)))
        .add_systems(Update, animate_return_to_hand.run_if(in_state(AppState::InGame)))
        .add_systems(Update, systems::animate::animate_vanishing.run_if(in_state(AppState::InGame)))
        // Give every freshly-loaded card-face texture a mip chain so the
        // sampler's 16× anisotropy keeps text legible at the table's oblique
        // angle. Ungated: card images load during draft/menu as well as in a
        // match, and the system self-skips anything already mipmapped. In
        // `Last`: after the frame's asset events, before the render world
        // extracts, so a new image is held back until its chain is built.
        .add_systems(Last, crate::card::mipmap::generate_card_mipmaps)
        // Counter coins (3-D piles on top of permanents).
        .add_systems(
            Update,
            (
                crate::systems::counter_coins::sync_counter_coins,
                crate::systems::counter_coins::animate_coin_drops,
                crate::systems::counter_coins::counter_changes.after(sync_game_visuals),
                crate::systems::counter_coins::animate_counter_changes,
            )
                .run_if(in_state(AppState::InGame)),
        )
        // Impact feedback: deaths, damage sparks, digs, mana, life-loss
        // vignette.
        .add_systems(
            Update,
            (
                crate::systems::impact::watch_resolution,
                crate::systems::impact::animate_resolution,
                crate::systems::impact::spawn_impact_effects,
                crate::systems::impact::spawn_mana_motes,
                crate::systems::impact::animate_impacts,
                crate::systems::impact::animate_hit_vignettes,
                crate::systems::impact::animate_damage_numerals,
                crate::systems::impact::animate_mana_motes,
            )
                // After sync_game_visuals so freshly-cast spells have their
                // StackCard entity (mote destinations) and dying creatures
                // still have their battlefield entity (burst positions).
                .after(sync_game_visuals)
                .run_if(in_state(AppState::InGame)),
        )
        // Screen-space labels: each coin pile's count and kind; a changed
        // count (or P/T) swells for a moment.
        .add_systems(
            Update,
            (crate::systems::counter_coins::sync_counter_labels, crate::theme::animate_overlay_pulses)
                .run_if(in_state(AppState::InGame)),
        )
        // Alt-key tooltip with counter detail + modified P/T.
        .add_systems(
            Update,
            crate::systems::counter_tooltip::update_alt_tooltip
                .run_if(in_state(AppState::InGame)),
        )
        // Floating P/T badge over creatures whose stats differ from base.
        .add_systems(
            Update,
            crate::systems::pt_label::sync_pt_labels
                .run_if(in_state(AppState::InGame)),
        )
        // "×N" count chip over each cascaded token pile.
        .add_systems(
            Update,
            crate::systems::token_badge::sync_token_pile_badges
                .run_if(in_state(AppState::InGame)),
        )
        // CR 702.106 — the name a hidden-agenda conspiracy chose.
        .add_systems(
            Update,
            crate::systems::agenda_badge::sync_agenda_badges
                .run_if(in_state(AppState::InGame)),
        )
        // CR 903 — command-zone cost/tax chips, the castable ring on the
        // viewer's commander, lethal commander-damage warnings, and the HUD
        // commander-damage chip pulse.
        .add_systems(
            Update,
            (
                crate::systems::commander_ui::sync_command_zone_cost_badges,
                crate::systems::commander_ui::update_command_zone_castable_highlights,
                crate::systems::commander_ui::sync_lethal_commander_warnings,
                crate::systems::commander_ui::pulse_commander_damage_chips,
            )
                .run_if(in_state(AppState::InGame)),
        )
        // "FREE" and right-click chips over hand cards.
        .add_systems(
            Update,
            crate::systems::hand_chips::sync_hand_chips
                .run_if(in_state(AppState::InGame)),
        )
        // CR 701.19 — shield chip over permanents that can regenerate.
        .add_systems(
            Update,
            crate::systems::regen_badge::sync_regen_badges
                .run_if(in_state(AppState::InGame)),
        )
        // Interdict / Hand to Hand — chip over permanents whose activated
        // abilities are switched off.
        .add_systems(
            Update,
            crate::systems::lock_badge::sync_lock_badges
                .run_if(in_state(AppState::InGame)),
        )
        // Once all of those are placed: none over another.
        .add_systems(
            Update,
            crate::systems::overlay_fit::fit_overlays
                .after(crate::systems::counter_coins::sync_counter_labels)
                .after(crate::systems::pt_label::sync_pt_labels)
                .after(crate::systems::token_badge::sync_token_pile_badges)
                .after(crate::systems::regen_badge::sync_regen_badges)
                .after(crate::systems::lock_badge::sync_lock_badges)
                .after(crate::systems::keyword_label::sync_keyword_labels)
                .after(crate::systems::combat_badge::sync_combat_chips)
                .run_if(in_state(AppState::InGame)),
        )
        // Clarity batch: pulsing ring on the pending decision's source, and
        // the low-life danger frame.
        .add_systems(
            Update,
            (
                crate::systems::gizmos::draw_decision_source_ring,
                crate::systems::ui::low_life_vignette,
            )
                .run_if(in_state(AppState::InGame)),
        )
        // Floating keyword-flag strip ("Fly DT LL") over creatures.
        .add_systems(
            Update,
            crate::systems::keyword_label::sync_keyword_labels
                .run_if(in_state(AppState::InGame)),
        )
        // Hold-Ctrl camera zoom onto the cursor / highlighted card.
        .add_systems(
            Update,
            (
                crate::systems::camera_zoom::adjust_camera_home_for_seats,
                crate::systems::camera_zoom::camera_focus_hotkeys,
                crate::systems::camera_zoom::lean_to_the_turn,
                crate::systems::camera_zoom::camera_zoom,
                crate::systems::table_tint::sync_seat_tints,
                crate::systems::table_tint::sync_seat_name_plates,
            )
                .chain()
                .run_if(in_state(AppState::InGame)),
        )
        // "You're out" panel for a viewer knocked out of a game that goes on.
        .add_systems(
            Update,
            (
                crate::systems::eliminated::sync_out_panel,
                crate::systems::eliminated::handle_out_panel_buttons,
            )
                .run_if(in_state(AppState::InGame)),
        )
        // Battlefield-anchored overlays must run AFTER animate_combat_lurch,
        // which adds the lunge offset to each attacker/blocker's transform. If
        // they run before it (the default unordered placement), they read the
        // pre-lunge resting position and the overlay (e.g. a block arrow
        // during DeclareBlockers) detaches from the card that has lunged forward.
        .add_systems(
            Update,
            (
                draw_block_arrows,
                crate::systems::combat_badge::sync_combat_chips,
                crate::systems::focus::apply_focus_dim,
                draw_stack_arrows,
                systems::arrows::place_captions.after(draw_stack_arrows),
                draw_attack_plan_arrows,
                draw_legal_target_rings,
                draw_target_arrow,
                crate::systems::gizmos::draw_drag_arrow,
                draw_attachment_tethers,
                draw_active_seat_glow,
                crate::systems::log_links::draw_board_ping,
                crate::systems::pointing::show_pointing,
                crate::systems::gizmos::draw_auto_tap_preview,
            )
                .after(animate_combat_lurch)
                .run_if(in_state(AppState::InGame)),
        )
        .add_systems(
            Update,
            (graveyard_card_hover_name, graveyard_recast_click)
                .after(graveyard_browser)
                .run_if(in_state(AppState::InGame)),
        )
        // One-click casts from the viewer's graveyard, and the pile's
        // castable ring (`ClientView::castable_graveyard`).
        .add_systems(
            Update,
            (
                systems::graveyard_casts::sync_graveyard_cast_strip.after(graveyard_browser),
                systems::graveyard_casts::update_graveyard_castable_glow,
            )
                .run_if(in_state(AppState::InGame)),
        )
        .add_systems(
            Update,
            (
                handle_report_key,
                (handle_planar_die_keypress, systems::game_ui::update_roll_button, systems::game_ui::update_momir_button).chain(),
                handle_reveal_conspiracy_keypress,
                (handle_auto_pass_toggle, systems::game_ui::update_turn_buttons),
                systems::report::write_report,
                systems::report::show_report,
            )
                .chain()
                .run_if(in_state(AppState::InGame)),
        )
        .init_resource::<systems::chat::ChatInputState>()
        .init_resource::<systems::reactions::Bubbles>()
        .init_resource::<systems::reactions::ReactionMenu>()
        .init_resource::<systems::pointing::Pointers>()
        .init_resource::<systems::deals::DealMenu>()
        .add_systems(OnEnter(AppState::Menu), (systems::reactions::hear_everyone_again, systems::pointing::stop_pointing))
        .add_systems(
            Update,
            (
                (systems::pointing::point, systems::pointing::hear_pointing).chain(),
                (
                    systems::deals::tell_bots,
                    systems::deals::use_deal_menu,
                    systems::deals::sync_deal_panel,
                    systems::deals::sync_offers,
                )
                    .chain(),
                systems::stand_in::say_we_are_here,
            )
                .run_if(in_state(AppState::InGame)),
        )
        .add_systems(
            Update,
            (
                systems::chat::drain_chat_inbox,
                // Before the chat's own keys, which it closes for.
                systems::reactions::use_reaction_menu,
                systems::reactions::chat_button,
                systems::chat::handle_chat_input,
                systems::chat::sync_chat_ui,
                systems::reactions::sync_talk_corner,
                systems::reactions::sync_reaction_panel,
                systems::reactions::sync_bubbles,
            )
                .chain()
                .run_if(in_state(AppState::InGame)),
        )
        .add_systems(
            Update,
            (
                systems::debug_console::toggle_debug_console,
                systems::debug_console::handle_debug_console_input,
                systems::debug_console::handle_debug_console_buttons,
                systems::debug_console::handle_debug_console_suggestions,
                systems::debug_console::sync_debug_console_ui,
            )
                .chain()
                .run_if(in_state(AppState::InGame)),
        )
        .init_resource::<systems::game_over::AutoRematchState>()
        .init_resource::<systems::camera_zoom::CameraLean>()
        .init_resource::<systems::game_ui::RowsWidth>()
        .init_resource::<systems::eliminated::OutPanelState>()
        .init_resource::<systems::match_stats::MatchStats>()
        .insert_resource(keybinds)
        .init_resource::<systems::animate::ReducedMotion>()
        .add_systems(PreUpdate, systems::animate::sync_reduced_motion)
        .init_resource::<systems::game_ui::GameLogCollapsed>()
        .init_resource::<systems::game_ui::LogView>()
        .init_resource::<systems::log_links::BoardPing>()
        .init_resource::<systems::log_links::LogFocus>()
        .init_resource::<systems::hint_button::SuggestedMove>()
        .init_resource::<systems::compare::Moves>()
        .init_resource::<systems::win_swings::WinSwings>()
        .init_resource::<systems::modal_keys::ModalFocus>()
        .add_systems(Update, keybinds::update_key_labels)
        .add_systems(
            PreUpdate,
            systems::modal_keys::modal_keyboard_nav
                .after(ui_button::update_interaction)
                .after(systems::gamepad::PadKeys)
                .run_if(in_state(AppState::InGame)),
        )
        .init_resource::<systems::puzzles::PuzzleRun>()
        .init_resource::<systems::puzzles::PuzzlesOpen>()
        .init_resource::<systems::puzzles::PickedPuzzle>()
        .init_resource::<systems::puzzles::ShownKind>()
        .init_resource::<systems::puzzles::Solved>()
        .init_resource::<systems::puzzles::endless::Shelf>()
        .add_systems(
            Update,
            (
                systems::puzzles::handle_puzzles_panel,
                systems::puzzles::endless::handle,
                systems::puzzles::sync_puzzles_panel,
                systems::puzzles::endless::say_making,
            )
                .chain()
                .run_if(in_state(AppState::Menu)),
        )
        .add_systems(
            Update,
            systems::puzzles::endless::stock.run_if(|now: Res<State<AppState>>| matches!(now.get(), AppState::Menu | AppState::InGame)),
        )
        .add_systems(OnExit(AppState::Menu), systems::puzzles::close_puzzles_panel)
        .add_systems(
            Update,
            (systems::puzzles::track_puzzle, systems::puzzles::sync_puzzle_banner, systems::puzzles::press_verdict)
                .chain()
                .run_if(in_state(AppState::InGame)),
        )
        .add_systems(
            Update,
            (systems::intro::show_intro_once, systems::intro::close_intro).run_if(in_state(AppState::InGame)),
        )
        // One-line tips on HUD chips, in the menu's History and in the deck builder
        // (`systems::hover_tip`); none outlives its screen. Holding J hides a decision
        // prompt to show the board; a prompt names the card that asks.
        .add_systems(
            Update,
            (
                systems::hover_tip::show_hover_tips.run_if(|state: Res<State<AppState>>| {
                    matches!(state.get(), AppState::InGame | AppState::Menu | AppState::DeckBuilder)
                }),
                (
                    systems::modal_keys::peek_under_decision_modals,
                    systems::decision_ui::add_decision_source_header.after(spawn_decision_ui),
                )
                    .run_if(in_state(AppState::InGame)),
            ),
        )
        .add_systems(OnExit(AppState::InGame), systems::hover_tip::clear_hover_tips)
        .add_systems(OnExit(AppState::Menu), systems::hover_tip::clear_hover_tips)
        .add_systems(
            Update,
            (
                systems::log_links::ping_from_log_click,
                systems::log_links::focus_log_from_stack_click,
                systems::log_links::scroll_log_to_focus,
                systems::log_links::fade_log_row_flash,
                systems::thinking::sync_thinking_chip,
                systems::compare::ask_for_moves,
                systems::hint_button::request_hint,
                systems::hint_button::sync_hint_banner,
                systems::compare::sync_moves,
                systems::why::ask_why,
                systems::why::sync_why,
            )
                .chain()
                .run_if(in_state(AppState::InGame)),
        )
        .add_systems(
            Update,
            (systems::loops::press, systems::loops::show_button, systems::loops::sync_panel, systems::loops::sync_going)
                .chain()
                .run_if(in_state(AppState::InGame)),
        )
        .init_resource::<systems::game_over::ActiveMatchKind>()
        // Defensive: the game-over systems read this as a required resource
        // every InGame frame. `start_net_session_from_menu` (re)sets it, but
        // init it too so no entry path can leave it missing.
        .init_resource::<systems::game_over::ActiveMatchFormat>()
        .init_resource::<systems::recap::Recap>()
        .init_resource::<systems::camera_zoom::CameraZoom>()
        .init_resource::<systems::camera_zoom::CameraHome>()
        .init_resource::<systems::camera_zoom::CameraFocusSeat>()
        .add_systems(
            Update,
            (
                systems::match_stats::track_match_stats,
                (systems::numbers::follow_hand, systems::match_history::record_finished_match).chain(),
                systems::win_swings::record_win_swings,
                systems::recap::follow_the_others,
                game::clear_attack_plan_on_step_change,
                (series::follow_game, runs::follow_match, adventure::follow_match, climb::follow_match, champions::follow_match, systems::game_over::sync_game_over_modal).chain(),
                systems::game_over::handle_auto_rematch_focus,
                systems::game_over::handle_auto_rematch_keys,
                systems::game_over::handle_auto_rematch_set,
                systems::game_over::refresh_auto_rematch_text,
                systems::game_over::handle_rematch_button,
                (
                    systems::game_over::handle_new_game_button,
                    systems::game_over::handle_play_again_button,
                    systems::game_over::handle_watch_replay_button,
                ),
                systems::game_over::handle_report_button,
                systems::game_over::apply_auto_rematch_on_game_over,
            )
                .chain()
                .run_if(in_state(AppState::InGame)),
        )
        .add_systems(
            OnExit(AppState::InGame),
            (
                systems::game_over::cleanup_in_game_entities,
                unfinished::leave.before(net_plugin::teardown_net_session),
                net_plugin::teardown_net_session,
                systems::fresh_match::forget_match,
            ),
        )
        // Run after sync_game_visuals so SwapFrontMaterial markers
        // queued during the hand→battlefield transition land before
        // the next frame's render.
        .add_systems(
            Update,
            (systems::game_ui::sync_battlefield_faces, apply_swap_front_material)
                .chain()
                .after(sync_game_visuals)
                .run_if(in_state(AppState::InGame)),
        )
        // Decision UI: spawn modal when pending, handle interactions, submit answer.
        .add_systems(
            Update,
            (
                // Every ordered modal (scry, trigger order, damage order):
                // one that changes is back in the same frame.
                ((drag_order_cards, handle_order_moves), spawn_decision_ui).chain(),
                handle_damage_assign_buttons,
                // Every card pick (search, put-on-library, discard, choose
                // cards): grid tiles, 3-D hand clicks, the readout, the rings.
                (search_card_pick.after(ui_kit::TypingSet), handle_card_pick_tiles).chain(),
                handle_card_pick_hand_click,
                update_card_pick_readout,
                update_card_pick_highlights,
                (handle_confirm, handle_decision_cancel).chain(),
                handle_mulligan_buttons,
                // Every one-click answer (colour, mode, ballot, legend, name,
                // Learn, yes/no) is a `DecisionChoice`.
                handle_decision_choices,
                handle_color_keys,
                // Resolution-time choice modals (modes / amounts / divided
                // damage / creature type) — independent handlers grouped to
                // stay inside Bevy's tuple-arity limit.
                (
                    handle_optional_always,
                    handle_choose_modes_toggle,
                    handle_amount_buttons,
                    handle_divide_damage_buttons,
                    handle_creature_type_buttons,
                    handle_randomizer_buttons,
                ),
                spawn_mode_pick_ui,
                handle_mode_pick_buttons,
            )
                .chain()
                .after(handle_game_input)
                .run_if(in_state(AppState::InGame)),
        )
        // Ability menu: handle clicks first, then (re)spawn menu to reflect new state.
        .add_systems(
            Update,
            (handle_ability_menu, spawn_ability_menu)
                .chain()
                .after(handle_game_input)
                .run_if(in_state(AppState::InGame)),
        )
        // Esc closes any open cast-flow picker (see `cancel_pickers_on_escape`).
        // After the per-picker handlers, so a click and an Esc in the same
        // frame resolve as the click.
        .add_systems(
            Update,
            (cancel_pickers_on_escape, systems::game_ui::close_stale_pickers)
                .after(handle_game_input)
                .run_if(in_state(AppState::InGame)),
        )
        // Hand play-option menu: every way a hand card can be played, so
        // no mechanic is shadowed by the right-click quick-play cascade.
        .add_systems(
            Update,
            (handle_hand_menu, spawn_hand_menu)
                .chain()
                .after(handle_game_input)
                .run_if(in_state(AppState::InGame)),
        )
        // Alt-cast (pitch) modal: pick a pitch card after right-clicking
        // a hand card with `has_alternative_cost`.
        .add_systems(
            Update,
            (handle_alt_cast_buttons, spawn_alt_cast_modal)
                .chain()
                .after(handle_game_input)
                .run_if(in_state(AppState::InGame)),
        )
        // Split-card half picker (CR 709 / 702.102): right-click a split
        // hand card to cast its right half or the fused whole.
        .add_systems(
            Update,
            (
                systems::game_ui::handle_split_cast_buttons,
                systems::game_ui::spawn_split_cast_modal,
            )
                .chain()
                .after(handle_game_input)
                .run_if(in_state(AppState::InGame)),
        )
        // Squad / Replicate "pay N times" stepper (CR 702.157 / 702.107).
        .add_systems(
            Update,
            (
                systems::game_ui::handle_pay_times_buttons,
                systems::game_ui::spawn_pay_times_modal,
                systems::game_ui::handle_spree_cast_buttons,
                systems::game_ui::spawn_spree_cast_modal,
                systems::game_ui::handle_helper_tap_buttons,
                systems::game_ui::spawn_helper_tap_modal,
            )
                .chain()
                .after(handle_game_input)
                .run_if(in_state(AppState::InGame)),
        )
        // "Leave Game" in the menu of a game → back to the main menu.
        .add_systems(Update, (say_what_leaving_does, handle_leave_game_button, handle_ask_again).run_if(in_state(AppState::InGame)))
        // The settings' row for it is in both menus.
        .add_systems(Update, apply_render_quality_change)
        .run();
}

/// Mip bias for the 3-D camera's texture sampling; see the camera in
/// [`setup`]. Half a level: sharper card text without the texture shimmer a
/// full level brings in motion.
const CARD_MIP_BIAS: f32 = -0.5;

/// The key light's shadow biases (world units; the normal bias is scaled by
/// the shadow-map texel size). See the key light in [`setup`].
const KEY_LIGHT_DEPTH_BIAS: f32 = 0.005;
const KEY_LIGHT_NORMAL_BIAS: f32 = 0.4;

/// Gives every thread a stack as deep as a match's has. Some systems read whole cards, whose
/// effects go deep, and Bevy lets any thread run them that is waiting for something: the one
/// that draws, too, which has no setting of its own. Two megabytes are usual.
///
/// To be called before there is a second thread. Cargo does the same (`.cargo/config.toml`);
/// for the first thread on Windows, `build.rs` does.
#[cfg(not(target_arch = "wasm32"))]
fn deep_threads() {
    // SAFETY: nothing else runs yet that could read the environment.
    unsafe { std::env::set_var("RUST_MIN_STACK", crabomination::server::ENGINE_STACK_BYTES.to_string()) };
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    asset_server: Res<AssetServer>,
    gfx: Res<GraphicsConfig>,
    quality: Res<RenderQuality>,
    smoothing: render_quality::MsaaSupport,
) {
    // What a match puts on the table comes with its first ClientView
    // (`card::sync_seat_piles`, `sync_game_visuals`).
    init_shared_assets(
        &mut commands,
        &mut meshes,
        &mut materials,
        &asset_server,
        quality.corner_segments(),
    );
    crate::systems::counter_coins::init_counter_coin_assets(&mut commands, &mut materials);

    // Ambient fill light — softens harsh shadows.
    commands.insert_resource(GlobalAmbientLight {
        color: Color::WHITE,
        brightness: gfx.ambient_brightness,
        ..default()
    });

    // Key light (directional, with shadows). Its cascades are refit to the
    // table from the live camera (`systems::shadows`); the biases are small
    // because nothing that lies flat on the table casts, so the felt has
    // nothing to shadow itself with — Bevy's defaults (0.02 depth, 1.8
    // normal) lifted the shadow test above a card resting on the felt.
    commands.spawn((
        Transform::from_rotation(Quat::from_euler(EulerRot::ZYX, 0.0, 1.0, -PI / 4.)),
        DirectionalLight {
            shadow_maps_enabled: true,
            illuminance: gfx.key_light_illuminance,
            shadow_depth_bias: KEY_LIGHT_DEPTH_BIAS,
            shadow_normal_bias: KEY_LIGHT_NORMAL_BIAS,
            ..default()
        },
        CascadeShadowConfig::default(),
        systems::shadows::KeyLight,
    ));

    // Fill light from the opposite side — further reduces shadow darkness.
    commands.spawn((
        Transform::from_rotation(Quat::from_euler(EulerRot::ZYX, 0.0, -2.0, -PI / 6.)),
        DirectionalLight {
            shadow_maps_enabled: false,
            illuminance: gfx.fill_light_illuminance,
            ..default()
        },
    ));

    // Ground plane. Dark slate keeps glare off the card faces and lets the
    // (lit) cards read as the brightest thing on the table. Felt, under a
    // pool of light over a duel's boards (`table_cloth`); a game's seat
    // tints lie over it with the pool fitted to their table.
    let cloth = systems::table_cloth::ClothTexture(images.add(systems::table_cloth::cloth_texture()));
    let ground = Rect::from_center_size(Vec2::ZERO, Vec2::splat(90.0));
    commands.spawn((
        Mesh3d(meshes.add(systems::table_cloth::table_mesh(ground, systems::table_cloth::play_area(card::Table::new(0, 2), &Default::default())))),
        MeshMaterial3d(materials.add(systems::table_cloth::cloth_material(colors::Tone::Felt.color(), &cloth))),
        GroundPlane,
        // It lies flat under everything; see `systems::shadows`.
        bevy::light::NotShadowCaster,
        // Nothing is picked on the bare felt, and its ~8 k triangles were
        // ray-tested against every frame the pointer was over the table.
        Pickable::IGNORE,
    ));
    commands.insert_resource(cloth);

    let cam = commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 32.0, 14.0).looking_at(Vec3::ZERO, Vec3::Y),
        smoothing.msaa(*quality),
        // Card art shows as authored; see `SCENE_TONEMAPPING`.
        SCENE_TONEMAPPING,
        // Sample textures half a mip level sharper. A creature on the table
        // covers ~125 px of a 745 px card image at 1080p, so the GPU sampled
        // around mip 2.6 — mostly the 93-texel-wide level, coarser than the
        // pixels it covers — which is why table cards read softer than the
        // Alt-zoom popup (mip ~1). The table looks down at 66°, so the 16x
        // anisotropic filter barely engages and can't make up for it.
        bevy::render::camera::MipBias(CARD_MIP_BIAS),
        MainCamera,
    )).id();
    // Only attach SMAA when the current quality preset asks for it. Low
    // quality returns `None` here, matching the runtime
    // `apply_render_quality_change` path.
    if let Some(preset) = quality.smaa_preset() {
        commands.entity(cam).insert(Smaa { preset });
    }
    // Bloom needs an HDR camera; the `Hdr` marker switches the camera to an
    // intermediate HDR render target. Both gate on the same Low-disabled
    // preset as SMAA so the cheapest path skips the extra target + mip chain.
    if let Some(bloom) = quality.bloom() {
        commands.entity(cam).insert((Hdr, bloom));
    }
    // Contrast-adaptive sharpening — crisps up the (minified)
    // 3-D card faces. Gated off on Low like SMAA; see `RenderQuality::sharpening`.
    if let Some(cas) = quality.sharpening() {
        commands.entity(cam).insert(cas);
    }
}

/// The main camera's tonemapping: none.
///
/// The card faces are **unlit** — their pixels are the authored sRGB art —
/// and they are most of the screen. Every filmic tonemapper is a curve for
/// HDR scenes that rolls off toward white, and on flat SDR art that is a
/// grey-and-wash: measured on Walking Ballista at the zoom pose against its
/// Scryfall image (Lab, text box / art), the source reads L* 82.5 / chroma
/// 5.2; the old default (`TonyMcMapface` plus a 0.9 post-saturation grade)
/// drew 71.4 / 3.9 — the white text box eleven points grey and a quarter of
/// the art's colour gone. `AgX`, `AcesFitted`, `BlenderFilmic` and
/// `SomewhatBoringDisplayTransform` all drew the text box at 73-74; none
/// drew 86.6 / 4.6, the art as authored (the small lift is the sharpening
/// pass). The lit felt and the chips sit well inside `[0, 1]`, and the
/// glows that are driven past it (the seat frame, bursts) clip toward their
/// hue rather than wash to cream; bloom still reads them from the HDR
/// target on the tiers that have it.
const SCENE_TONEMAPPING: bevy::core_pipeline::tonemapping::Tonemapping =
    bevy::core_pipeline::tonemapping::Tonemapping::None;

#[allow(clippy::too_many_arguments)]
fn apply_render_quality_change(
    mut messages: MessageReader<ChangeQuality>,
    mut quality: ResMut<RenderQuality>,
    card_assets: Option<Res<CardMeshAssets>>,
    highlight_assets: Option<Res<CardHighlightAssets>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut shadow_map: ResMut<DirectionalLightShadowMap>,
    camera_query: Query<Entity, With<MainCamera>>,
    smoothing: render_quality::MsaaSupport,
    mut commands: Commands,
) {
    let Some(msg) = messages.read().last() else { return };
    let new_quality = msg.0;
    if new_quality == *quality {
        return;
    }
    *quality = new_quality;

    let segments = new_quality.corner_segments();

    if let Some(assets) = &card_assets
        && let Some(mut mesh) = meshes.get_mut(&assets.card_mesh) {
            *mesh = create_rounded_rect_mesh(CARD_WIDTH, CARD_HEIGHT, CORNER_RADIUS, segments);
        }

    if let Some(assets) = &highlight_assets {
        assets.reshape(&mut meshes, segments);
    }

    shadow_map.size = new_quality.shadow_map_size();

    if let Ok(cam) = camera_query.single() {
        commands.entity(cam).insert(smoothing.msaa(new_quality));
        match new_quality.smaa_preset() {
            Some(preset) => { commands.entity(cam).insert(Smaa { preset }); }
            None => { commands.entity(cam).remove::<Smaa>(); }
        }
        // Add/remove HDR + bloom together; the `Hdr` marker toggles the
        // camera's intermediate HDR render target that bloom requires.
        match new_quality.bloom() {
            Some(bloom) => { commands.entity(cam).insert((Hdr, bloom)); }
            None => { commands.entity(cam).remove::<(Hdr, Bloom)>(); }
        }
        match new_quality.sharpening() {
            Some(cas) => { commands.entity(cam).insert(cas); }
            None => { commands.entity(cam).remove::<ContrastAdaptiveSharpening>(); }
        }
    }
}

/// Pick a hand-zoom factor from the primary window's logical height
/// (`framing::hand_zoom_for`, which the camera fit also sizes the hand by).
fn pick_hand_zoom(logical_height: f32) -> f32 {
    card::framing::hand_zoom_for(logical_height)
}

/// Maximize the primary window on startup so the client opens sized to the
/// user's actual display instead of winit's fixed ~1280×720 default.
/// `set_maximized` records a request the winit backend applies on the next
/// frame, filling the monitor's work area — adapts to any resolution.
fn maximize_window(
    store: Option<Res<config::ConfigStore>>,
    harness: Res<layout_harness::HarnessArgs>,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
) {
    if harness.window.is_some() {
        return;
    }
    // Skipped when the user picked an explicit resolution in Settings
    // (`maximize_on_launch` flips off there) or chose borderless mode.
    let g = store.as_ref().map(|s| &s.0.graphics);
    let maximize = g.is_none_or(|g| {
        g.maximize_on_launch && g.window_mode == config::WindowModeCfg::Windowed
    });
    if maximize && let Ok(mut window) = windows.single_mut() {
        window.set_maximized(true);
    }
}

/// Update `HandZoom` whenever the primary window's height crosses a
/// tier boundary. Runs every frame; only writes when the chosen tier
/// actually changes, so it doesn't churn change-detection on every
/// hand-card consumer.
fn update_hand_zoom_from_window(
    windows: Query<&Window>,
    mut zoom: ResMut<HandZoom>,
) {
    let Ok(window) = windows.single() else { return };
    let target = pick_hand_zoom(window.height());
    if (zoom.0 - target).abs() > 0.001 {
        zoom.0 = target;
    }
}

/// Drive Bevy's built-in `UiScale` from the Settings "UI size" and the
/// primary window's logical height (`theme::ui_scale_for`). It was pinned at
/// 1.0 because a larger UI grew the corner panels over the table; the
/// camera fit now reserves them at their scaled size
/// (`framing::hud_rects`), and everything placed at a projected or cursor
/// position divides the scale back out (`theme::project_to_ui`).
fn update_ui_scale_from_window(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    store: Option<Res<config::ConfigStore>>,
    fingers: Option<Res<systems::touch::Fingers>>,
    view: Option<Res<net_plugin::CurrentView>>,
    mut scale: ResMut<UiScale>,
) {
    let Ok(window) = windows.single() else { return };
    let percent = store.map_or(0, |s| s.0.graphics.ui_size);
    let target = match fingers.filter(|fingers| fingers.in_use) {
        None => theme::ui_scale_for(window.size(), percent),
        Some(fingers) => {
            let view = view.as_ref().and_then(|view| view.0.as_ref());
            let opponents = view.map_or(0, |cv| cv.players.iter().filter(|p| p.seat != cv.your_seat && !p.eliminated).count());
            theme::touch_scale_for(window.size(), percent, opponents) * fingers.fit()
        }
    };
    // In steps that a row of any widths adds up exactly in. A row as wide as what is in
    // it was a hair too narrow for that otherwise, and its last chip went on a line of
    // its own.
    let pixels = window.scale_factor();
    let target = (target * pixels * 64.0).floor() / 64.0 / pixels;
    if (scale.0 - target).abs() > 0.001 {
        scale.0 = target;
    }
}
