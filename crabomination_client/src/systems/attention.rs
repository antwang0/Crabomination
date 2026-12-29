//! Call the player back when the game waits on them and they are in another
//! window: it asks for attention (its taskbar entry flashes, its dock icon
//! bounces) and its title says what happened. A browser has only the title,
//! which is its tab's.

use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::net_plugin::{CurrentView, LobbyState};

pub struct AttentionPlugin;

impl Plugin for AttentionPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, call_player);
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(Update, crate::install::show_icon);
    }
}

/// The window's title when there is nothing to say.
pub const TITLE: &str = "Crabomination";

/// How long the game waits on the player before they are called: most
/// priority is passed for them at once.
const CALL_AFTER: f32 = 1.0;

#[derive(Default)]
struct Waiting {
    /// Seconds the game has waited on them.
    move_for: f32,
    /// How many others are at their lobby table, if they are at one.
    others: Option<usize>,
    /// How many invites they have.
    invites: usize,
    joined: bool,
    /// Someone invited them while they weren't looking.
    invited: bool,
    /// What the title says.
    called: Option<&'static str>,
}

impl Waiting {
    /// What to call the player for now, after `secs` more of `your_move` or
    /// not, with `others` at the table with them and `invites` to
    /// other tables.
    fn next(&mut self, focused: bool, invites: usize, your_move: bool, others: Option<usize>, secs: f32) -> Option<&'static str> {
        // Those who were there first didn't join them.
        let more = self.others.is_some_and(|before| others > Some(before));
        self.joined = !focused && others > Some(0) && (self.joined || more);
        self.others = others;
        self.invited = !focused && (self.invited && invites > 0 || invites > self.invites);
        self.invites = invites;
        self.move_for = if your_move && !focused { self.move_for + secs } else { 0.0 };
        if self.move_for >= CALL_AFTER {
            Some("Your move")
        } else {
            let joined = self.joined.then_some("Someone joined your game");
            joined.or(self.invited.then_some("You're invited to a game"))
        }
    }
}

fn your_move(cv: &crabomination::net::ClientView) -> bool {
    cv.game_over.is_none() && !cv.read_only && crate::systems::thinking::waiting_on(cv).is_none()
}

fn title(why: Option<&str>) -> String {
    why.map_or_else(|| TITLE.into(), |why| format!("{why} · {TITLE}"))
}

fn call_player(
    view: Res<CurrentView>,
    lobby: Res<LobbyState>,
    time: Res<Time<Real>>,
    mut windows: Query<(Entity, &mut Window), With<PrimaryWindow>>,
    mut waiting: Local<Waiting>,
    // `flash` finds the window on the main thread only.
    _: NonSendMarker,
) {
    let Ok((entity, mut window)) = windows.single_mut() else { return };
    let others = lobby.joined.as_ref().map(|(info, _)| info.players.saturating_sub(1));
    let your_move = view.0.as_ref().is_some_and(your_move);
    let why = waiting.next(window.focused, lobby.invited.len(), your_move, others, time.delta_secs());
    if waiting.called == why {
        return;
    }
    waiting.called = why;
    window.title = title(why);
    #[cfg(target_arch = "wasm32")]
    set_tab_title(&title(why));
    flash(entity, why.is_some());
}

/// Ask for attention, or stop.
#[cfg(not(target_arch = "wasm32"))]
fn flash(window: Entity, on: bool) {
    use bevy::winit::WINIT_WINDOWS;
    use winit::window::UserAttentionType;
    WINIT_WINDOWS.with_borrow(|windows| {
        if let Some(window) = windows.get_window(window) {
            window.request_user_attention(on.then_some(UserAttentionType::Informational));
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn flash(_: Entity, _: bool) {}

#[cfg(target_arch = "wasm32")]
fn set_tab_title(to: &str) {
    if let Some(document) = web_sys::window().and_then(|w| w.document()) {
        document.set_title(to);
    }
}

/// `msg` arrived. A tab in the background gets messages but no frames, so
/// [`call_player`] doesn't run there, and nothing is passed for the player
/// either: the table waits until they look.
#[cfg(target_arch = "wasm32")]
pub(crate) fn heard(msg: &crabomination::net::ServerMsg) {
    use crabomination::net::ServerMsg;
    let (ServerMsg::View(view) | ServerMsg::Update { view, .. }) = msg else { return };
    if web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.hidden()) {
        set_tab_title(&title(your_move(view).then_some("Your move")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_calls_only_someone_who_is_elsewhere_and_has_to_act() {
        let mut w = Waiting::default();
        assert_eq!(w.next(true, 0, true, None, 5.0), None, "they are looking at it");
        assert_eq!(w.next(false, 0, true, None, 0.5), None, "it may be passed for them");
        assert_eq!(w.next(false, 0, false, None, 0.5), None);
        assert_eq!(w.next(false, 0, true, None, 0.6), None, "a new wait");
        assert_eq!(w.next(false, 0, true, None, 0.6), Some("Your move"));
        assert_eq!(w.next(true, 0, true, None, 0.1), None, "they are back");
    }

    #[test]
    fn a_host_hears_of_someone_sitting_down() {
        let mut w = Waiting::default();
        assert_eq!(w.next(false, 0, false, None, 0.1), None);
        assert_eq!(w.next(false, 0, false, Some(1), 0.1), None, "they joined, not the other");
        assert_eq!(w.next(false, 0, false, Some(0), 0.1), None);
        assert!(w.next(false, 0, false, Some(1), 0.1).is_some());
        assert!(w.next(false, 0, false, Some(1), 0.1).is_some(), "until they look");
        assert_eq!(w.next(true, 0, false, Some(1), 0.1), None);
        assert_eq!(w.next(false, 0, false, Some(1), 0.1), None, "nobody new");
        assert!(w.next(false, 0, false, Some(2), 0.1).is_some());
        assert_eq!(w.next(false, 0, false, None, 0.1), None, "the table is gone");
    }

    #[test]
    fn an_invite_calls_them_too() {
        let mut w = Waiting::default();
        assert_eq!(w.next(true, 1, false, None, 0.1), None, "they see it");
        assert_eq!(w.next(false, 1, false, None, 0.1), None, "they have seen it");
        assert_eq!(w.next(false, 2, false, None, 0.1), Some("You're invited to a game"));
        assert!(w.next(false, 2, false, None, 0.1).is_some(), "until they look");
        assert_eq!(w.next(false, 0, false, None, 0.1), None, "it was for a table that is gone");
    }

    #[test]
    fn someone_watching_has_no_move() {
        let g = crabomination::demo::build_demo_state_seeded(3);
        let seat = g.priority.player_with_priority;
        let cv = |seat| crabomination::server::view::project(&g, seat);
        assert!(your_move(&cv(seat)) && !your_move(&cv(1 - seat)));
        assert!(!your_move(&crabomination::server::view::project_spectator(&g)));
    }
}
