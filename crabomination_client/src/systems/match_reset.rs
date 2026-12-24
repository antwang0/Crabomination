//! What the client keeps for one match, and when it lets go of it.
//!
//! - [`InProgress`] and [`Pickers`]: what the player is in the middle of (a
//!   target pick, blocks half assigned, an open cast picker). A take-back
//!   clears both, and [`drop_stale_pickers`] closes the pickers once the
//!   window they were opened in is gone.
//! - [`MatchState`]: everything above plus the readouts that follow one game
//!   (stats, life graph, clocks, the hint, open browsers). Cleared when a
//!   match is left ([`reset_match_state`]) and when a rematch deals over it.
//!
//! A new per-match resource belongs here, or the next match starts with it.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use crabomination::game::TurnStep;

use crate::net_plugin::{CurrentView, PendingManaCast};

/// What the player is in the middle of, apart from the open [`Pickers`].
#[derive(SystemParam)]
pub struct InProgress<'w> {
    targeting: ResMut<'w, crate::game::TargetingState>,
    legal_targets: ResMut<'w, crate::game::LegalTargets>,
    pending_cast: ResMut<'w, PendingManaCast>,
    blocking: ResMut<'w, crate::game::BlockingState>,
    attacking: ResMut<'w, crate::game::AttackingState>,
    ff: ResMut<'w, crate::systems::game_ui::FastForward>,
    decisions: ResMut<'w, crate::systems::decision_ui::DecisionUiState>,
    life_ticker: ResMut<'w, crate::systems::game_ui::life_ticker::LifeTicker>,
    banner: ResMut<'w, crate::systems::game_ui::PhaseBannerTracker>,
}

impl InProgress<'_> {
    pub fn reset(&mut self) {
        self.cancel_targeting();
        self.pending_cast.0 = None;
        *self.blocking = Default::default();
        *self.attacking = Default::default();
        // The hold-priority toggle is the player's setting, not the game's.
        let manual_priority = self.ff.manual_priority;
        *self.ff = crate::systems::game_ui::FastForward { manual_priority, ..Default::default() };
        // A modal for a decision the rewind took away goes; one the rewind
        // brought back is put up afresh from the view.
        *self.decisions = Default::default();
        // Re-primed on the next view: no "+3" for life a rewind gave back or
        // a new game dealt, no turn banner for the turn it went back to.
        *self.life_ticker = Default::default();
        *self.banner = Default::default();
    }

    fn cancel_targeting(&mut self) {
        *self.targeting = Default::default();
        *self.legal_targets = Default::default();
    }

    /// Whether a target pick is open that no server prompt is behind (one
    /// that is stays until the prompt is answered).
    fn casting_targets(&self) -> bool {
        self.targeting.active && !self.targeting.pending_decision_target
    }
}

/// The pickers and menus a cast or an activation is chosen in.
#[derive(SystemParam)]
pub struct Pickers<'w> {
    alt_cast: ResMut<'w, crate::game::AltCastState>,
    helper_tap: ResMut<'w, crate::game::HelperTapState>,
    spree_cast: ResMut<'w, crate::game::SpreeCastState>,
    split_cast: ResMut<'w, crate::game::SplitCastState>,
    pay_times: ResMut<'w, crate::game::PayTimesState>,
    ability_menu: ResMut<'w, crate::game::AbilityMenuState>,
    hand_menu: ResMut<'w, crate::systems::game_ui::hand_menu::HandMenuState>,
    modal_cast: ResMut<'w, crate::game::PendingModalCast>,
}

impl Pickers<'_> {
    pub fn close(&mut self) {
        crate::systems::game_ui::close_pickers(
            &mut self.alt_cast,
            &mut self.helper_tap,
            &mut self.spree_cast,
            &mut self.split_cast,
            &mut self.pay_times,
            &mut self.ability_menu,
            &mut self.hand_menu,
        );
        *self.modal_cast = Default::default();
    }

    fn any_open(&self) -> bool {
        self.alt_cast.pending.is_some()
            || self.helper_tap.pending.is_some()
            || self.spree_cast.pending.is_some()
            || self.split_cast.pending.is_some()
            || self.pay_times.pending.is_some()
            || self.ability_menu.card_id.is_some()
            || self.hand_menu.card_id.is_some()
            || self.modal_cast.card_id.is_some()
    }
}

/// The window a picker was opened in: the turn, the step, and whether the
/// viewer may act.
type Window = (u32, TurnStep, bool);

/// Whether what was opened under `then` is stale under `now`. A picker can
/// only be used in the priority window it was opened in; one opened off
/// priority (an ability menu read on the opponent's turn) stays until the
/// game ends.
fn window_gone(then: Window, now: Window, over: bool) -> bool {
    over || (then.2 && then != now)
}

/// Close the cast pickers, the ability and hand menus and an unprompted
/// target pick once their window is gone: the rope acted for the player,
/// they passed, or the game ended. They used to stay up over whatever came
/// next — the game-over screen included — and send a cast from a window
/// long past.
pub fn drop_stale_pickers(
    view: Res<CurrentView>,
    mut pickers: Pickers,
    mut in_progress: InProgress,
    mut last: Local<Option<Window>>,
) {
    if !view.is_changed() {
        return;
    }
    let Some(cv) = &view.0 else {
        *last = None;
        return;
    };
    let over = cv.game_over.is_some();
    let now = (cv.turn, cv.step, cv.priority == cv.your_seat && !over);
    let Some(then) = last.replace(now) else { return };
    if !window_gone(then, now, over) {
        return;
    }
    if pickers.any_open() {
        pickers.close();
    }
    if in_progress.casting_targets() {
        in_progress.cancel_targeting();
    }
}

/// Everything kept for one match.
#[derive(SystemParam)]
pub struct MatchState<'w> {
    in_progress: InProgress<'w>,
    pickers: Pickers<'w>,
    stats: ResMut<'w, crate::systems::match_stats::MatchStats>,
    swings: ResMut<'w, crate::systems::win_swings::WinSwings>,
    life: ResMut<'w, crate::systems::game_ui::LifeHistory>,
    hint: ResMut<'w, crate::systems::hint_button::SuggestedMove>,
    rope: ResMut<'w, crate::net_plugin::RopeClock>,
    chess: ResMut<'w, crate::net_plugin::ChessClock>,
    takeback: ResMut<'w, crate::systems::takeback::Takeback>,
    undo_list: ResMut<'w, crate::systems::takeback::UndoHistoryOpen>,
    graveyard: ResMut<'w, crate::game::GraveyardBrowserState>,
    exile: ResMut<'w, crate::game::ExileBrowserState>,
    reveal: ResMut<'w, crate::systems::ui::RevealPopupState>,
    flipped: ResMut<'w, crate::game::FlippedHandCards>,
    names: ResMut<'w, crate::game::CardNames>,
    cursor: ResMut<'w, crate::systems::kb_cursor::KeyboardCursor>,
    auto_answers: ResMut<'w, crate::systems::decision_ui::AutoOptionalAnswers>,
    out_panel: ResMut<'w, crate::systems::eliminated::OutPanelState>,
    surrender: ResMut<'w, crate::systems::game_ui::SurrenderConfirm>,
    export: ResMut<'w, crate::systems::export_prompt::ExportPromptState>,
    chat: ResMut<'w, crate::systems::chat::ChatInputState>,
}

impl MatchState<'_> {
    pub fn reset(&mut self) {
        self.in_progress.reset();
        self.pickers.close();
        *self.stats = Default::default();
        *self.swings = Default::default();
        self.life.start_over();
        *self.hint = Default::default();
        *self.rope = Default::default();
        *self.chess = Default::default();
        *self.takeback = Default::default();
        self.undo_list.0 = false;
        *self.graveyard = Default::default();
        *self.exile = Default::default();
        *self.reveal = Default::default();
        *self.flipped = Default::default();
        *self.names = Default::default();
        *self.cursor = Default::default();
        // Standing "Always Yes/No" answers are keyed by card id, and ids
        // don't carry across matches.
        *self.auto_answers = Default::default();
        *self.out_panel = Default::default();
        *self.surrender = Default::default();
        *self.export = Default::default();
        *self.chat = Default::default();
    }
}

/// `OnExit(AppState::InGame)`: the next match starts clean.
pub fn reset_match_state(mut state: MatchState) {
    state.reset();
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crabomination::card::CardId;

    /// Every resource [`MatchState`] touches, in a bare world.
    pub(crate) fn match_state_app() -> App {
        let mut app = App::new();
        app.init_resource::<CurrentView>()
            .init_resource::<PendingManaCast>()
            .init_resource::<crate::game::TargetingState>()
            .init_resource::<crate::game::LegalTargets>()
            .init_resource::<crate::game::BlockingState>()
            .init_resource::<crate::game::AttackingState>()
            .init_resource::<crate::systems::game_ui::FastForward>()
            .init_resource::<crate::systems::decision_ui::DecisionUiState>()
            .init_resource::<crate::systems::game_ui::life_ticker::LifeTicker>()
            .init_resource::<crate::systems::game_ui::PhaseBannerTracker>()
            .init_resource::<crate::game::AltCastState>()
            .init_resource::<crate::game::HelperTapState>()
            .init_resource::<crate::game::SpreeCastState>()
            .init_resource::<crate::game::SplitCastState>()
            .init_resource::<crate::game::PayTimesState>()
            .init_resource::<crate::game::AbilityMenuState>()
            .init_resource::<crate::systems::game_ui::hand_menu::HandMenuState>()
            .init_resource::<crate::game::PendingModalCast>()
            .init_resource::<crate::systems::match_stats::MatchStats>()
            .init_resource::<crate::systems::win_swings::WinSwings>()
            .init_resource::<crate::systems::game_ui::LifeHistory>()
            .init_resource::<crate::systems::hint_button::SuggestedMove>()
            .init_resource::<crate::net_plugin::RopeClock>()
            .init_resource::<crate::net_plugin::ChessClock>()
            .init_resource::<crate::systems::takeback::Takeback>()
            .init_resource::<crate::systems::takeback::UndoHistoryOpen>()
            .init_resource::<crate::game::GraveyardBrowserState>()
            .init_resource::<crate::game::ExileBrowserState>()
            .init_resource::<crate::systems::ui::RevealPopupState>()
            .init_resource::<crate::game::FlippedHandCards>()
            .init_resource::<crate::game::CardNames>()
            .init_resource::<crate::systems::kb_cursor::KeyboardCursor>()
            .init_resource::<crate::systems::decision_ui::AutoOptionalAnswers>()
            .init_resource::<crate::systems::eliminated::OutPanelState>()
            .init_resource::<crate::systems::game_ui::SurrenderConfirm>()
            .init_resource::<crate::systems::export_prompt::ExportPromptState>()
            .init_resource::<crate::systems::chat::ChatInputState>();
        app
    }

    #[test]
    fn a_picker_is_stale_once_its_window_is_gone() {
        let main = (3, TurnStep::PreCombatMain, true);
        assert!(!window_gone(main, main, false), "still the same window");
        assert!(window_gone(main, (3, TurnStep::PreCombatMain, false), false), "passed, by the player or the rope");
        assert!(window_gone(main, (3, TurnStep::BeginCombat, true), false));
        let theirs = (4, TurnStep::Draw, false);
        assert!(!window_gone(theirs, (4, TurnStep::PreCombatMain, false), false), "a menu read off priority stays");
        assert!(window_gone(theirs, theirs, true), "until the game is over");
    }

    /// The rope passes for the player with a pay-times picker open: it
    /// closes. A prompt-driven target pick is the server's, and stays.
    #[test]
    fn the_rope_closes_an_open_picker() {
        let mut app = match_state_app();
        app.add_systems(Update, drop_stale_pickers);
        let state = crabomination::demo::build_demo_state_seeded(7);
        let mut cv = crabomination::server::view::project(&state, 0);
        cv.step = TurnStep::PreCombatMain;
        cv.priority = 0;
        let world = app.world_mut();
        world.resource_mut::<CurrentView>().0 = Some(cv.clone());
        app.update();
        let world = app.world_mut();
        world.resource_mut::<crate::game::PayTimesState>().pending =
            Some((CardId(5), crate::game::PayTimesMechanic::Squad));
        world.resource_mut::<crate::game::PendingModalCast>().card_id = Some(CardId(6));
        world.resource_mut::<CurrentView>().set_changed();
        app.update();
        assert!(app.world().resource::<crate::game::PayTimesState>().pending.is_some(), "a refresh isn't a new window");

        cv.priority = 1;
        {
            let mut t = app.world_mut().resource_mut::<crate::game::TargetingState>();
            t.active = true;
            t.pending_decision_target = true;
        }
        app.world_mut().resource_mut::<CurrentView>().0 = Some(cv);
        app.update();
        let world = app.world();
        assert!(world.resource::<crate::game::PayTimesState>().pending.is_none());
        assert!(world.resource::<crate::game::PendingModalCast>().card_id.is_none());
        assert!(world.resource::<crate::game::TargetingState>().active, "the server still waits on it");
    }

    /// Leaving a match drops its stats, life graph, clocks and a hint still
    /// thinking; the hold-priority setting stays.
    #[test]
    fn leaving_a_match_leaves_nothing_behind() {
        let mut app = match_state_app();
        app.add_systems(Update, reset_match_state);
        let world = app.world_mut();
        world.resource_mut::<crate::systems::match_stats::MatchStats>().turns = 9;
        world.resource_mut::<crate::systems::game_ui::LifeHistory>().samples.insert(0, vec![(1, 20), (9, 3)]);
        world.resource_mut::<crate::systems::hint_button::SuggestedMove>().waiting = true;
        world.resource_mut::<crate::net_plugin::ChessClock>().seats = vec![Some(300.0), None];
        world.resource_mut::<crate::systems::game_ui::FastForward>().manual_priority = true;
        world.resource_mut::<crate::systems::game_ui::FastForward>().next_turn = true;
        app.update();
        let world = app.world();
        assert_eq!(world.resource::<crate::systems::match_stats::MatchStats>().turns, 0);
        assert!(world.resource::<crate::systems::game_ui::LifeHistory>().samples.is_empty());
        assert!(!world.resource::<crate::systems::hint_button::SuggestedMove>().waiting, "Hint works in the next match");
        assert!(world.resource::<crate::net_plugin::ChessClock>().seats.is_empty());
        let ff = world.resource::<crate::systems::game_ui::FastForward>();
        assert!(!ff.next_turn && ff.manual_priority);
    }
}
