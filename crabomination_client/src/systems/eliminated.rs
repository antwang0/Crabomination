//! A player who is out of a game that goes on (CR 104.3): how they placed and
//! how they went, and what the screen offers the viewer when it is them.
//!
//! Their board isn't darkened any more. It has nothing on it (CR 800.4a), and
//! its place goes to the players left (`card::layout::Table`).

use bevy::prelude::*;
use crate::ui_button::{Button, Interaction};

use super::top_banners::{Rank, TopBanner};
use crate::net_plugin::CurrentView;

/// Seconds a seat has to have been out, with the game still going, before
/// the "You're out" panel shows. A local pod's bots finish the rest of the
/// game in about a second once nobody is waiting on you, and the game-over
/// screen says it all then; the panel is for a game that goes on (a network
/// pod with people still playing).
const OUT_PANEL_DELAY: f64 = 2.5;

/// The viewer's out-of-the-game state: when they went out (app seconds),
/// and whether they chose to keep watching.
#[derive(Resource, Default)]
pub struct OutPanelState {
    since: Option<f64>,
    dismissed: bool,
}

#[derive(Component)]
pub struct OutPanel;

#[derive(Component)]
pub struct KeepWatchingButton;

#[derive(Component)]
pub struct LeaveOutGameButton;

/// Between two sides one has won and the other lost, and nobody has a place.
pub fn two_sides(cv: &crabomination::net::ClientView) -> bool {
    let teams: std::collections::HashSet<_> = cv.players.iter().map(|p| p.team).collect();
    teams.len() == 2
}

/// Whether it says something how long a player lasted: not between two sides, nor
/// in Kingdoms, which some win who are out.
pub fn has_places(cv: &crabomination::net::ClientView) -> bool {
    !two_sides(cv) && cv.players.iter().all(|p| p.role.is_none())
}

/// "You finished 3rd of 4" — the viewer's placing, when they have one.
pub fn placing_line(cv: &crabomination::net::ClientView) -> Option<String> {
    let me = cv.players.iter().find(|p| p.seat == cv.your_seat)?;
    let place = me.placement.filter(|_| has_places(cv))?;
    Some(format!("You finished {} of {}", ordinal(place), cv.players.len()))
}

/// 1st, 2nd, 3rd, 4th … 11th, 12th, 13th, 21st.
pub fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// How a seat went out, for a sentence: the view's short loss label read
/// as a phrase ("commander" → "commander damage").
pub fn out_phrase(label: &str) -> &str {
    match label {
        "life" => "life total",
        "commander" => "commander damage",
        "decked" => "drew from an empty library",
        "lose effect" => "a lose-the-game effect",
        "team lost" => "their team lost",
        other => other,
    }
}

/// "Out on turn 9 · commander damage" for a seat that has left the game.
pub fn out_detail(p: &crabomination::net::PlayerView) -> Option<String> {
    let turn = p.out_on_turn?;
    Some(match p.loss_reason.as_deref() {
        Some(r) => format!("out on turn {turn} · {}", out_phrase(r)),
        None => format!("out on turn {turn}"),
    })
}

/// Show the "You're out" panel while the viewer is out of a game that goes
/// on: their placing and how they went out, with Keep watching (dismiss)
/// and Leave game. Gone when the game ends (the game-over screen takes
/// over) or a new one starts.
pub fn sync_out_panel(
    mut commands: Commands,
    view: Res<CurrentView>,
    time: Res<Time>,
    ui_fonts: Res<crate::theme::UiFonts>,
    mut state: ResMut<OutPanelState>,
    existing: Query<Entity, With<OutPanel>>,
) {
    use crate::theme::{self, HoverTint, RADIUS_BUTTON, RADIUS_PANEL};
    let me = view.0.as_ref().filter(|cv| !cv.read_only).and_then(|cv| {
        cv.players.iter().find(|p| p.seat == cv.your_seat).filter(|p| p.eliminated && cv.game_over.is_none())
    });
    let Some(me) = me else {
        *state = OutPanelState::default();
        for e in &existing {
            commands.entity(e).despawn();
        }
        return;
    };
    let now = time.elapsed_secs_f64();
    let since = *state.since.get_or_insert(now);
    if state.dismissed || now - since < OUT_PANEL_DELAY {
        for e in &existing {
            commands.entity(e).despawn();
        }
        return;
    }
    if !existing.is_empty() {
        return;
    }
    let Some(cv) = view.0.as_ref() else { return };
    let title = match placing_line(cv) {
        Some(line) => format!("You're out — {}", line.trim_start_matches("You finished ")),
        None => "You're out".to_string(),
    };
    use crabomination::kingdoms::Role;
    let mut detail = out_detail(me).unwrap_or_default();
    detail += match me.role {
        Some(Role::Knight) => ". You still win if the King does",
        Some(Role::Bandit) => ". You still win if the King goes out",
        _ => "",
    };
    let button = |label: &'static str, bg: Color| {
        (
            Button,
            Node {
                padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                border_radius: BorderRadius::all(RADIUS_BUTTON),
                ..default()
            },
            BackgroundColor(bg),
            HoverTint::new(bg),
            children![(Text::new(label), ui_fonts.tf(14.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE)],
        )
    };
    // One line, so that it takes little of the table that goes on under it.
    commands.spawn((
        Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), justify_content: JustifyContent::Center, ..default() },
        Pickable::IGNORE,
        GlobalZIndex(theme::layer::MODAL),
        OutPanel,
        TopBanner { rank: Rank::Out, rest: 90.0 },
        crate::systems::game_ui::InGameRoot,
        children![(
            Node {
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                column_gap: Val::Px(12.0),
                row_gap: Val::Px(6.0),
                max_width: Val::Percent(100.0),
                padding: UiRect::axes(Val::Px(16.0), Val::Px(8.0)),
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::all(RADIUS_PANEL),
                ..default()
            },
            BackgroundColor(theme::panel_bg()),
            BorderColor::all(theme::ACCENT_ORANGE),
            children![
                (Text::new(title), ui_fonts.title(18.0), TextColor(theme::ACCENT_ORANGE)),
                (Text::new(detail), ui_fonts.tf(13.0), TextColor(theme::text_body())),
                (button("Keep watching", theme::BUTTON_INFO_BG), KeepWatchingButton),
                (button("Leave game", theme::BUTTON_TERTIARY_BG), LeaveOutGameButton),
            ],
        )],
    ));
}

/// The panel's buttons: Keep watching hides it for the rest of the game;
/// Leave game goes back to the menu, as the Esc menu's Leave Game does, or to the
/// draft's page when it is a table of a draft.
pub fn handle_out_panel_buttons(
    keep: Query<&Interaction, (Changed<Interaction>, With<KeepWatchingButton>)>,
    leave: Query<&Interaction, (Changed<Interaction>, With<LeaveOutGameButton>)>,
    mut state: ResMut<OutPanelState>,
    at: Option<Res<crate::runs::AtRun>>,
    mut runs: ResMut<crate::runs::Runs>,
    mut pending: ResMut<crate::menu::PendingNetMode>,
    mut next_state: ResMut<NextState<crate::menu::AppState>>,
) {
    if keep.iter().any(|i| *i == Interaction::Pressed) {
        state.dismissed = true;
    }
    if leave.iter().any(|i| *i == Interaction::Pressed) {
        pending.0 = None;
        next_state.set(crate::runs::way_out(at.as_deref(), &mut runs));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn placings_read_as_ordinals_with_how_the_seat_went_out() {
        use super::{ordinal, out_detail};
        let names: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 101].iter().map(|&n| ordinal(n)).collect();
        assert_eq!(names, ["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "101st"]);
        let mut g = crabomination::game::multi_player_game(4);
        g.turn_number = 9;
        g.commander_damage.insert((2, crabomination::card::CardId(77)), 21);
        g.check_state_based_actions();
        let cv = crabomination::server::view::project(&g, 2);
        let me = &cv.players[2];
        assert_eq!(me.placement, Some(4));
        assert_eq!(out_detail(me).as_deref(), Some("out on turn 9 · commander damage"));
        assert_eq!(super::placing_line(&cv).as_deref(), Some("You finished 4th of 4"));

        // Two more go out together; seat 0 wins. The game-over standings
        // rank the table best first, ties sharing a placing.
        g.turn_number = 12;
        g.players[1].life = 0;
        g.players[3].life = -2;
        g.check_state_based_actions();
        let cv = crabomination::server::view::project(&g, 2);
        let lines: Vec<String> =
            crate::systems::game_over::pod_standings(&cv).into_iter().map(|(l, _)| l).collect();
        assert_eq!(
            lines,
            [
                "1st  P0 — 20 life",
                "2nd  P1 — out on turn 12 · life total",
                "2nd  P3 — out on turn 12 · life total",
                "4th  You — out on turn 9 · commander damage",
            ],
        );
    }
}
