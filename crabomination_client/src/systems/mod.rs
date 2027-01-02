pub mod animate;
pub mod arrows;
pub mod attention;
pub mod camera_zoom;
pub mod eliminated;
pub mod top_banners;
pub mod touch;
pub mod table_cloth;
pub mod table_tint;
pub mod chat;
pub mod commander_ui;
pub mod coin_mesh;
pub mod combat_badge;
pub mod counter_coins;
pub mod counter_tooltip;
pub mod deals;
pub mod debug_console;
pub mod decision_ui;
pub mod drag_act;
pub mod esc;
pub mod focus;
pub mod draft;
pub mod report;
pub mod game_over;
pub mod match_history;
pub mod match_stats;
pub mod modal_keys;
pub mod game_ui;
pub mod gamepad;
pub mod gizmos;
pub mod glow;
pub mod graveyard_casts;
pub mod compare;
pub mod hint_button;
pub mod hover_tip;
pub mod frame_pacing;
pub mod fresh_match;
pub mod perf_hud;
pub mod shadows;
#[cfg(feature = "audio")]
pub mod sound;
pub mod impact;
pub mod inspector;
pub mod intro;
pub mod input_guard;
pub mod kb_cursor;
pub mod keymap_panel;
pub mod keyword_label;
pub mod legal_target_filter;
pub mod log_links;
pub mod loops;
pub mod lobby_ui;
pub mod numbers;
pub mod overlay_fit;
pub mod phase_bar;
pub mod pointing;
pub mod pt_label;
pub mod agenda_badge;
pub mod hand_chips;
pub mod lock_badge;
pub mod reactions;
pub mod regen_badge;
pub mod token_badge;
pub mod puzzles;
pub mod quality;
pub mod scroll;
pub mod settings_menu;
pub mod stand_in;
pub mod takeback;
pub mod thinking;
pub mod ui;
pub mod ui_card_hover;
pub mod recap;
pub mod rulings;
pub mod watching;
pub mod why;
pub mod why_not;
pub mod win_swings;

/// The sound cues (`sound`) where the client is built with audio; nothing
/// without it, so the call site needs no `cfg`.
pub struct AudioCuesPlugin;

impl bevy::prelude::Plugin for AudioCuesPlugin {
    fn build(&self, _app: &mut bevy::prelude::App) {
        #[cfg(feature = "audio")]
        _app.add_plugins(sound::SoundPlugin);
    }
}
