//! A match of our own that broke off: its thread, or in a browser its worker,
//! died of a mistake in the program. The table stands as it was and takes no
//! more moves, so a line says why, and what can be done about it.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::menu::{AppState, PendingNetMode};
use crate::net_plugin::{CurrentView, MatchEnded, ServerLink};
use crate::systems::report::ReportState;
use crate::systems::top_banners::{NARROW, Question, spawn_questions};
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;

#[derive(Component)]
pub(crate) struct BrokenPanel;

#[derive(Component)]
pub(crate) struct BrokenLine;

#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub(crate) enum Does {
    Report,
    Leave,
}

/// Whether the match stopped without having come to its end.
fn broke(link: &ServerLink, view: &CurrentView, ended: &MatchEnded) -> bool {
    let going = |cv: &crabomination::net::ClientView| cv.game_over.is_none() && !cv.read_only;
    !link.remote && link.lost && ended.0.is_none() && view.0.as_ref().is_none_or(going)
}

/// Say so, for as long as we are at its table.
#[allow(clippy::too_many_arguments)]
pub(crate) fn say_it_broke(
    mut commands: Commands,
    link: Res<ServerLink>,
    view: Res<CurrentView>,
    ended: Res<MatchEnded>,
    fonts: Res<UiFonts>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Option<Res<UiScale>>,
    panel: Query<Entity, With<BrokenPanel>>,
    mut narrow_was: Local<bool>,
) {
    let broke = broke(&link, &view, &ended);
    let width = windows.single().map_or(f32::MAX, |w| w.width() / scale.map_or(1.0, |s| s.0));
    let narrow = width < NARROW;
    if panel.is_empty() != broke && *narrow_was == narrow {
        return;
    }
    *narrow_was = narrow;
    panel.iter().for_each(|e| commands.entity(e).despawn());
    let question = Question {
        text: "Something in the game went wrong, and it can't go on.".into(),
        line: BrokenLine,
        buttons: vec![
            ("Report a Problem", theme::BUTTON_PRIMARY_BG, Does::Report),
            ("Leave Game", theme::BUTTON_NEUTRAL_BG, Does::Leave),
        ],
    };
    spawn_questions(&mut commands, &fonts, BrokenPanel, narrow, broke.then_some(question).into_iter().collect());
}

/// Its two buttons.
pub(crate) fn after_it_broke(
    buttons: Query<(&Interaction, &Does), Changed<Interaction>>,
    mut report: ResMut<ReportState>,
    mut pending: ResMut<PendingNetMode>,
    mut next: ResMut<NextState<AppState>>,
) {
    for (_, does) in buttons.iter().filter(|(i, _)| **i == Interaction::Pressed) {
        match does {
            Does::Report => crate::systems::report::open(&mut report),
            Does::Leave => {
                pending.0 = None;
                next.set(AppState::Menu);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net_plugin::{NetInbox, init_poll_resources, poll_net};
    use bevy::ecs::system::RunSystemOnce;
    use crabomination::net::ServerMsg;

    /// A match whose engine died says so; one that ended does not, nor a
    /// server's, which is waited for or left (`net_plugin`).
    #[test]
    fn a_match_that_breaks_off_says_so() {
        let shown = |remote: bool, last: Option<ServerMsg>| {
            let mut world = World::new();
            let (tx, rx) = std::sync::mpsc::channel();
            world.insert_resource(NetInbox(std::sync::Mutex::new(rx)));
            init_poll_resources(&mut world);
            world.insert_resource(UiFonts::default());
            world.resource_mut::<ServerLink>().remote = remote;
            let say = world.register_system(say_it_broke);
            let state = crabomination::game::two_player_game();
            let view = crabomination::server::project(&state, 0);
            tx.send(ServerMsg::View(Box::new(view))).unwrap();
            world.run_system_once(poll_net).unwrap();
            world.run_system(say).unwrap();
            let mut panels = world.query_filtered::<(), With<BrokenPanel>>();
            assert_eq!(panels.iter(&world).count(), 0, "while it goes on");
            last.into_iter().for_each(|msg| tx.send(msg).unwrap());
            drop(tx);
            for _ in 0..3 {
                world.run_system_once(poll_net).unwrap();
                world.run_system(say).unwrap();
            }
            let shown = panels.iter(&world).count();
            let mut buttons = world.query::<&Does>();
            assert_eq!(buttons.iter(&world).count(), 2 * shown);
            shown
        };
        assert_eq!(shown(false, None), 1);
        assert_eq!(shown(false, Some(ServerMsg::MatchOver { winner: Some(1) })), 0);
        assert_eq!(shown(true, None), 0);
    }
}
