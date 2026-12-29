//! One answer to "does a text surface own the keyboard right now?".
//!
//! Four surfaces capture typing mid-match: the chat bar (`T`), the debug
//! console's card field (`` ` ``), a report's message (`X`),
//! and the game-over screen's auto-rematch count.
//! `report::write_report`'s docstring states the rule for all of them
//! — "the caller's input handlers should bail out early in that
//! same frame to avoid double-binding (typing `x` mid-message must not
//! re-open the prompt, etc.)".
//!
//! That rule was applied by hand at six call sites and missed at four, so
//! typing a chat line fired gameplay shortcuts: `k` in "keep my black
//! bird" submitted Keep on a mulligan prompt, `b` picked Black in a
//! ChooseColor prompt, `i` toggled the life graph and `[` halved animation
//! speed. The three hand-rolled unions also disagreed about whether the
//! report counted.
//!
//! Use [`text_input_active`] as a run condition for a keyboard-only
//! system, or [`TextInputGuard`] inside a system that mixes pointer and
//! keyboard input — there, gating the whole system would break clicking a
//! modal button while chat happens to be open.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::systems::chat::ChatInputState;
use crate::systems::debug_console::DebugConsoleState;
use crate::systems::report::ReportState;
use crate::systems::game_over::AutoRematchState;
use crate::ui_kit::FieldFocus;

/// Bundled read-only access to every keyboard-capturing text surface.
///
/// Held by systems that must still service pointer input while typing is
/// in progress; call [`TextInputGuard::typing`] around the keyboard reads
/// only.
#[derive(SystemParam)]
pub struct TextInputGuard<'w> {
    chat: Res<'w, ChatInputState>,
    console: Res<'w, DebugConsoleState>,
    report: Res<'w, ReportState>,
    auto_rematch: Res<'w, AutoRematchState>,
    fields: Option<Res<'w, FieldFocus>>,
    keymap: Option<Res<'w, crate::systems::keymap_panel::KeymapPanel>>,
    goodbye: Option<Res<'w, crate::handover::Goodbye>>,
}

impl TextInputGuard<'_> {
    /// ⚠ A system holding `ResMut` of any of the four resources above
    /// cannot also take this param — `ResMut<T>` + `Res<T>` in one system
    /// is Bevy error B0002, which compiles and then panics at schedule
    /// init. `handle_report_key` owns `ResMut<ReportState>`
    /// and so checks `state.active` alongside the other two by hand.
    /// True while any text surface is capturing keystrokes.
    pub fn typing(&self) -> bool {
        self.chat.open
            || self.console.card_input_focused
            || self.report.active
            || self.auto_rematch.focused
            || self.fields.as_ref().is_some_and(|f| f.has_keys())
            // A key pressed for a shortcut is not that shortcut yet.
            || self.keymap.as_ref().is_some_and(|k| k.open)
            // A question over everything else.
            || self.goodbye.as_ref().is_some_and(|g| g.is_open())
    }
}

/// Run condition: true while a text surface is capturing keystrokes.
///
/// Gate a keyboard-only system with `.run_if(not(text_input_active))`.
pub fn text_input_active(
    chat: Res<ChatInputState>,
    console: Res<DebugConsoleState>,
    report: Res<ReportState>,
    auto_rematch: Res<AutoRematchState>,
    fields: Option<Res<FieldFocus>>,
    keymap: Option<Res<crate::systems::keymap_panel::KeymapPanel>>,
    goodbye: Option<Res<crate::handover::Goodbye>>,
) -> bool {
    chat.open
        || console.card_input_focused
        || report.active
        || auto_rematch.focused
        || fields.is_some_and(|f| f.has_keys())
        || keymap.is_some_and(|k| k.open)
        || goodbye.is_some_and(|g| g.is_open())
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;

    /// `TextInputGuard` reads four resources, so a system that also holds
    /// `ResMut` of any of them is an illegal access pair (Bevy B0002).
    /// That conflict **compiles cleanly** and only panics when the schedule
    /// initialises the system — i.e. at launch, on a machine with a GPU,
    /// which CI and the routine container do not have. `handle_report_key`
    /// hit exactly this while the guard was being rolled out: it owns
    /// `ResMut<ReportState>`.
    ///
    /// `System::initialize` is where the access set is built and the
    /// conflict is raised, and it needs no resources to be present — so
    /// initialising every guard-holding system here reproduces the launch
    /// check headlessly.
    fn assert_access_is_legal<M, S: IntoSystem<(), (), M>>(system: S) {
        let mut world = World::new();
        IntoSystem::into_system(system).initialize(&mut world);
    }

    #[test]
    fn every_text_input_guard_holder_has_a_legal_access_set() {
        use crate::systems::{camera_zoom, decision_ui, game_ui, kb_cursor, quality, ui};

        assert_access_is_legal(decision_ui::handle_mulligan_buttons);
        assert_access_is_legal(decision_ui::handle_color_keys);
        assert_access_is_legal(decision_ui::handle_card_pick_hand_click);
        assert_access_is_legal(crate::systems::modal_keys::modal_keyboard_nav);
        assert_access_is_legal(crate::systems::takeback::request_undo);
        assert_access_is_legal(game_ui::handle_auto_pass_toggle);
        assert_access_is_legal(game_ui::handle_report_key);
        assert_access_is_legal(game_ui::handle_planar_die_keypress);
        assert_access_is_legal(game_ui::handle_reveal_conspiracy_keypress);
        assert_access_is_legal(camera_zoom::camera_focus_hotkeys);
        assert_access_is_legal(kb_cursor::handle_keyboard_cursor_input);
        assert_access_is_legal(quality::close_settings_on_esc);
        assert_access_is_legal(quality::open_settings_on_esc);
        assert_access_is_legal(ui::graveyard_browser);
        assert_access_is_legal(ui::exile_browser);
    }

    /// The Escape arbiter has the same exposure, and more of it:
    /// `compute_esc_focus` reads nineteen resources, and every consumer
    /// holds `ResMut` of the state it dismisses. A single overlap — a
    /// consumer taking `EscSurfaceStates` instead of `Res<EscFocus>`, say
    /// — is a launch panic this container cannot otherwise reach.
    #[test]
    fn every_esc_arbiter_system_has_a_legal_access_set() {
        use crate::systems::{camera_zoom, decision_ui, esc, game_ui, kb_cursor, quality, ui};

        assert_access_is_legal(esc::compute_esc_focus);
        assert_access_is_legal(quality::close_settings_on_esc);
        assert_access_is_legal(quality::open_settings_on_esc);
        assert_access_is_legal(game_ui::cancel_pickers_on_escape);
        assert_access_is_legal(decision_ui::handle_mode_pick_buttons);
        assert_access_is_legal(decision_ui::handle_decision_cancel);
        assert_access_is_legal(ui::toggle_shortcut_help);
        assert_access_is_legal(ui::graveyard_browser);
        assert_access_is_legal(ui::exile_browser);
        assert_access_is_legal(kb_cursor::handle_keyboard_cursor_input);
        assert_access_is_legal(camera_zoom::camera_focus_hotkeys);
        // The 800-line input system carries `Res<EscFocus>` inside its
        // bundled `GameInputResources` alongside twenty `ResMut`s.
        assert_access_is_legal(game_ui::handle_game_input);
        assert_access_is_legal(game_ui::press_turn_buttons);
        assert_access_is_legal(game_ui::close_stale_pickers);
    }

    /// The run condition is evaluated as part of the gated system's access
    /// set, so a condition/system clash is the same class of launch panic.
    #[test]
    fn run_condition_gated_systems_have_legal_access_sets() {
        use crate::systems::{animate, game_ui, ui};
        use bevy::ecs::schedule::common_conditions::not;

        let mut world = World::new();
        let mut schedule = Schedule::default();
        schedule.add_systems((
            animate::adjust_animation_speed.run_if(not(super::text_input_active)),
            game_ui::toggle_life_graph.run_if(not(super::text_input_active)),
            ui::toggle_shortcut_help.run_if(not(super::text_input_active)),
        ));
        schedule.initialize(&mut world).expect("schedule initialises");
    }
}
