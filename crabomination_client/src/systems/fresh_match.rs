//! What a match starts with: nothing left over from the one before.
//!
//! The client's memory of a match — its log, life history, stats, armed
//! casts and attack plans, open pickers and browsers — sits in some forty
//! resources, and each used to reset itself where it noticed a new game, or
//! not at all. A rematch opened with "+20" floating off the life totals (the
//! last game's life counting up to this one's), a puzzle's result screen
//! counted the previous match's draws, and a Hint asked for on the way out
//! left the button dead for the session.

use bevy::prelude::*;

use crate::game;
use crate::replay::seen::{Seen, Shelf};
use crate::systems::{self, game_ui};

/// Put `T` back to its default, where the app has one.
fn fresh<T: Resource + Default>(world: &mut World) {
    if world.contains_resource::<T>() {
        world.insert_resource(T::default());
    }
}

/// Reset every per-match resource. `OnExit(AppState::InGame)`, which a rematch
/// passes through too: on a server the next match's first messages land before
/// `OnEnter`, so clearing there would lose them. The connection's own state
/// (the view, the take-backs) goes in `net_plugin::teardown_net_session`.
pub fn forget_match(world: &mut World) {
    // Two hold a setting beside the match's state: keep the setting.
    let hold_priority = world.get_resource::<game_ui::FastForward>().is_some_and(|ff| ff.manual_priority);
    let life_shown = world.get_resource::<game_ui::LifeHistory>().is_some_and(|h| h.shown);
    // What came after History had it.
    if world.contains_resource::<Seen>() {
        world.resource_scope(|world, mut seen: Mut<Seen>| seen.keep_up(&mut world.resource_mut::<Shelf>()));
    }

    for reset in [
        // The record of play.
        fresh::<Seen>,
        fresh::<game::GameLog>,
        fresh::<game::CardNames>,
        fresh::<game_ui::LifeHistory>,
        fresh::<game_ui::life_ticker::LifeTicker>,
        fresh::<game_ui::PhaseBannerTracker>,
        fresh::<systems::match_stats::MatchStats>,
        fresh::<systems::win_swings::WinSwings>,
        fresh::<systems::numbers::Drawn>,
        fresh::<systems::recap::Recap>,
        fresh::<systems::log_links::BoardPing>,
        fresh::<systems::log_links::LogFocus>,
        fresh::<systems::commander_ui::CommanderDamageFlash>,
        fresh::<systems::eliminated::OutPanelState>,
        fresh::<crate::net_plugin::ChessClock>,
        fresh::<crate::net_plugin::RopeClock>,
        // What the player was in the middle of.
        fresh::<game::TargetingState>,
        fresh::<game::LegalTargets>,
        fresh::<game::PendingModalCast>,
        fresh::<game::BlockingState>,
        fresh::<game::AttackingState>,
        fresh::<game::FlippedHandCards>,
        fresh::<game_ui::FastForward>,
        fresh::<systems::kb_cursor::KeyboardCursor>,
        fresh::<systems::camera_zoom::CameraFocusSeat>,
        fresh::<systems::decision_ui::DecisionUiState>,
        // Standing "Always Yes/No" answers: card ids don't carry over.
        fresh::<systems::decision_ui::AutoOptionalAnswers>,
        fresh::<systems::decision_ui::TriggerOrders>,
        fresh::<systems::hint_button::SuggestedMove>,
        fresh::<systems::compare::Moves>,
        fresh::<systems::why::BotMoves>,
        fresh::<systems::why::Why>,
        fresh::<systems::loops::Loops>,
        fresh::<systems::takeback::RewindHold>,
        fresh::<systems::takeback::RewindSnap>,
        // What was open.
        fresh::<game::AltCastState>,
        fresh::<game::HelperTapState>,
        fresh::<game::SpreeCastState>,
        fresh::<game::SplitCastState>,
        fresh::<game::PayTimesState>,
        fresh::<game::AbilityMenuState>,
        fresh::<game_ui::HandMenuState>,
        fresh::<game::GraveyardBrowserState>,
        fresh::<game::ExileBrowserState>,
        fresh::<systems::takeback::UndoHistoryOpen>,
        fresh::<systems::ui::RevealPopupState>,
        fresh::<game_ui::SurrenderConfirm>,
        fresh::<systems::report::ReportState>,
        fresh::<systems::chat::ChatInputState>,
        // Only a puzzle match carries a puzzle.
        fresh::<systems::puzzles::PuzzleRun>,
        // And only the guided game has a coach.
        fresh::<crate::lesson::Lesson>,
    ] {
        reset(world);
    }

    if let Some(mut ff) = world.get_resource_mut::<game_ui::FastForward>() {
        ff.manual_priority = hold_priority;
    }
    if let Some(mut life) = world.get_resource_mut::<game_ui::LifeHistory>() {
        life.shown = life_shown;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::card::CardId;

    #[test]
    fn a_match_starts_with_nothing_of_the_last_one() {
        let mut world = World::new();
        let mut life = game_ui::LifeHistory { shown: true, ..default() };
        life.samples.insert(0, vec![(9, 3)]);
        world.insert_resource(life);
        world.insert_resource(systems::match_stats::MatchStats { turns: 9, ..default() });
        let mut hint = systems::hint_button::SuggestedMove::default();
        hint.waiting = true;
        world.insert_resource(hint);
        world.insert_resource(game::AltCastState { pending: Some(CardId(4)), ..default() });
        world.insert_resource(game_ui::FastForward { manual_priority: true, end_turn: Some(3), ..default() });
        forget_match(&mut world);
        let life = world.resource::<game_ui::LifeHistory>();
        assert!(life.samples.is_empty() && life.shown, "the graph is empty, and still open");
        assert_eq!(world.resource::<systems::match_stats::MatchStats>().turns, 0);
        assert!(!world.resource::<systems::hint_button::SuggestedMove>().waiting, "a hint can be asked for");
        assert!(world.resource::<game::AltCastState>().pending.is_none());
        let ff = world.resource::<game_ui::FastForward>();
        assert!(ff.manual_priority && !ff.armed(), "hold-priority is the player's setting");
    }
}
