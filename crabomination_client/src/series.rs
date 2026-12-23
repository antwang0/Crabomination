//! Best of three against a bot: games between the same two decks until a side
//! has won two, with cards traded between the deck and its sideboard in
//! between (`deck_builder`, opened on the match's deck).

use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use crabomination::card::CardDefinition;
use crabomination::game::GameState;
use rand::RngExt;

use crate::deck_builder::ToBuild;
use crate::menu::{AppState, MatchFormat, NetMode, PendingNetMode};
use crate::net_plugin::CurrentView;
use crate::systems::modal_keys::StartHere;
use crate::theme::UiFonts;
use crate::ui_button::Interaction;
use crate::ui_kit::{Look, Pick, body, button, pick, row, set_text, show};

pub(crate) type Cards = Vec<Arc<CardDefinition>>;

/// Games it takes.
const TO_WIN: u8 = 2;

/// The match being played. The player has seat 0.
#[derive(Resource)]
pub(crate) struct Series {
    pub(crate) format: MatchFormat,
    /// The two seats before a game, but for what is in their decks.
    seats: Mutex<GameState>,
    decks: [Cards; 2],
    /// What the player can trade cards of theirs for.
    pub(crate) side: Cards,
    /// Before this game: the games each won, and all there were.
    wins: [u8; 2],
    played: u8,
    /// Who had the choice of going first in this one.
    chose: usize,
    /// This game's winner, once it is over. `Some(None)` is a draw.
    result: Option<Option<usize>>,
    /// What the player does with the choice, when it is theirs.
    goes_first: bool,
}

impl Series {
    /// The match that `first`, not begun yet, is the first game of.
    pub(crate) fn new(format: MatchFormat, first: &GameState, side: Cards) -> Series {
        let deck = |seat: usize| first.players[seat].library.iter().map(|c| Arc::clone(&c.definition)).collect();
        Series {
            format,
            seats: Mutex::new(first.clone()),
            decks: [deck(0), deck(1)],
            side,
            wins: [0, 0],
            played: 0,
            chose: first.starting_player,
            result: None,
            goes_first: true,
        }
    }

    fn wins(&self) -> [u8; 2] {
        std::array::from_fn(|seat| self.wins[seat] + u8::from(self.result == Some(Some(seat))))
    }

    /// Who has won the match, if someone has.
    pub(crate) fn winner(&self) -> Option<usize> {
        self.wins().iter().position(|wins| *wins >= TO_WIN)
    }

    /// The game being played, or the one that is over: 1 is the first.
    pub(crate) fn game(&self) -> u8 {
        self.played + 1
    }

    /// Whether the player says who goes first next. CR 103.1: the loser does,
    /// and after a draw whoever did the last time.
    fn is_theirs_to_choose(&self) -> bool {
        self.next_to_choose() == 0
    }

    fn next_to_choose(&self) -> usize {
        self.result.flatten().map_or(self.chose, |winner| 1 - winner)
    }

    /// How the match stands: "You lead 1–0".
    pub(crate) fn score(&self) -> String {
        let [you, them] = self.wins();
        match (self.winner(), you.cmp(&them)) {
            (Some(0), _) => format!("You win the match {you}–{them}"),
            (Some(_), _) => format!("You lose the match {you}–{them}"),
            (None, std::cmp::Ordering::Greater) => format!("You lead {you}–{them}"),
            (None, std::cmp::Ordering::Less) => format!("You trail {you}–{them}"),
            (None, _) => format!("It's {you}–{them}"),
        }
    }

    /// The player's deck and its sideboard.
    pub(crate) fn yours(&self) -> (&Cards, &Cards) {
        (&self.decks[0], &self.side)
    }

    /// Play the rest of the match with these.
    pub(crate) fn play_with(&mut self, main: Cards, side: Cards) {
        self.decks[0] = main;
        self.side = side;
    }

    /// Go on to the next game, and deal it.
    pub(crate) fn next_game(&mut self) -> GameState {
        let choosing = self.next_to_choose();
        self.wins = self.wins();
        self.played += u8::from(self.result.take().is_some());
        self.chose = choosing;
        let first = if choosing == 0 && !self.goes_first { 1 } else { choosing };
        self.goes_first = true;

        let mut state = self.seats.lock().unwrap_or_else(|p| p.into_inner()).clone();
        state.rng.reseed(rand::rng().random());
        for (seat, deck) in self.decks.iter().enumerate() {
            state.players[seat].library.clear();
            for card in deck {
                state.add_card_to_library(seat, card.clone());
            }
            state.players[seat].library.shuffle(&mut rand::rng());
        }
        seat_sideboard(&mut state, self.format, &self.side);
        state.set_starting_player(first);
        state
    }
}

/// Put the player's own sideboard outside the game, for their companion and
/// what they wish for. A constructed deck's is all it has; a limited one's
/// comes on top of the Lessons every deck gets.
pub(crate) fn seat_sideboard(state: &mut GameState, format: MatchFormat, side: &[Arc<CardDefinition>]) {
    if side.is_empty() {
        return;
    }
    if format == MatchFormat::Modern {
        state.players[0].sideboard.clear();
    }
    for card in side {
        state.add_card_to_sideboard(0, (**card).clone());
    }
}

// ── Between games ────────────────────────────────────────────────────────────

/// On to the next game with the deck as it is.
#[derive(Component)]
pub(crate) struct NextGameButton;
/// See to the deck first.
#[derive(Component)]
pub(crate) struct SideboardButton;
/// Go first in the next game, or don't.
#[derive(Component)]
pub(crate) struct GoFirst(bool);

/// What the game-over screen has for a match that goes on: who goes first,
/// if that is the player's to say, and the way to the next game.
pub(crate) fn go_on(p: &mut ChildSpawnerCommands, f: &UiFonts, series: &Series) {
    if series.is_theirs_to_choose() {
        p.spawn(row(8.0)).with_children(|r| {
            r.spawn(body(f, "Next game, you"));
            pick(r, f, "Go First", None, GoFirst(true));
            pick(r, f, "Go Second", None, GoFirst(false));
        });
    }
    p.spawn(row(14.0)).with_children(|r| {
        button(r, f, "Next Game", Look::Main, (NextGameButton, StartHere));
        if !series.side.is_empty() {
            button(r, f, "Sideboard", Look::Plain, SideboardButton);
        }
    });
}

/// Before the game-over screen, which has the score on it: see how the game
/// went. A take-back can undo its end.
pub(crate) fn follow_game(view: Res<CurrentView>, series: Option<ResMut<Series>>) {
    let (Some(mut series), Some(cv)) = (series, &view.0) else { return };
    if series.result != cv.game_over {
        series.result = cv.game_over;
    }
}

fn choose_first(
    pressed: Query<(&Interaction, &GoFirst), Changed<Interaction>>,
    mut picks: Query<(&GoFirst, &mut Pick)>,
    series: Option<ResMut<Series>>,
) {
    let Some(mut series) = series else { return };
    if let Some((_, first)) = pressed.iter().find(|(i, _)| **i == Interaction::Pressed) {
        series.goes_first = first.0;
    }
    for (first, mut pick) in &mut picks {
        pick.set_if_neq(Pick(first.0 == series.goes_first));
    }
}

fn move_on(
    next: Query<&Interaction, (Changed<Interaction>, With<NextGameButton>)>,
    sideboard: Query<&Interaction, (Changed<Interaction>, With<SideboardButton>)>,
    series: Option<Res<Series>>,
    mut pending: ResMut<PendingNetMode>,
    mut to_build: ResMut<ToBuild>,
    mut state: ResMut<NextState<AppState>>,
) {
    let Some(series) = series else { return };
    if next.iter().any(|i| *i == Interaction::Pressed) {
        pending.0 = Some((NetMode::NextGame, series.format));
        state.set(AppState::InGame);
    } else if sideboard.iter().any(|i| *i == Interaction::Pressed) {
        *to_build = ToBuild::Sideboard;
        state.set(AppState::DeckBuilder);
    }
}

/// A line that says how the match stands, while there is one.
#[derive(Component)]
pub(crate) struct MatchLine;

fn say_score(series: Option<Res<Series>>, mut lines: Query<(&mut Text, &mut Node), Added<MatchLine>>) {
    for (mut text, mut node) in &mut lines {
        show(&mut node, series.is_some());
        if let Some(series) = &series {
            set_text(&mut text, series.standing());
        }
    }
}

impl Series {
    /// "Game 2 · You lead 1–0", of a game that isn't over.
    pub(crate) fn standing(&self) -> String {
        match self.game() {
            1 => "Game 1 · Best of three".into(),
            game => format!("Game {game} · {}", self.score()),
        }
    }

    /// The same, of the game to come.
    pub(crate) fn coming(&self) -> String {
        format!("Game {} · {}", self.game() + 1, self.score())
    }
}

fn forget(mut commands: Commands) {
    commands.remove_resource::<Series>();
}

pub(crate) struct SeriesPlugin;

impl Plugin for SeriesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Menu), forget)
            .add_systems(Update, (choose_first, move_on, say_score).run_if(in_state(AppState::InGame)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series() -> Series {
        let mut first = crabomination::demo::build_demo_state_seeded(3);
        first.set_starting_player(1);
        let side = vec![crabomination::cube::card_arc(crabomination::catalog::shock)];
        Series::new(MatchFormat::Modern, &first, side)
    }

    /// CR 103.1: the loser says who goes first in the next game, and after a
    /// draw whoever said it for that one. Two wins are the match.
    #[test]
    fn a_match_goes_to_two_wins_and_the_loser_chooses() {
        let mut m = series();
        assert_eq!(m.standing(), "Game 1 · Best of three");
        // The bot chose the first game. It wins it.
        m.result = Some(Some(1));
        assert_eq!((m.score().as_str(), m.winner()), ("You trail 0–1", None));
        assert!(m.is_theirs_to_choose());
        m.goes_first = false;
        assert_eq!(m.next_game().starting_player, 1, "you'd rather draw");
        assert_eq!(m.standing(), "Game 2 · You trail 0–1");
        // A draw is nobody's, and leaves you the choice.
        m.result = Some(None);
        assert!(m.is_theirs_to_choose());
        assert_eq!(m.next_game().starting_player, 0);
        m.result = Some(Some(0));
        assert_eq!((m.standing().as_str(), m.coming().as_str()), ("Game 3 · It's 1–1", "Game 4 · It's 1–1"));
        assert!(!m.is_theirs_to_choose());
        assert_eq!(m.next_game().starting_player, 1, "a bot goes first");
        // Taken back, the end of a game doesn't count.
        m.result = Some(Some(1));
        assert_eq!(m.winner(), Some(1));
        m.result = None;
        assert_eq!(m.winner(), None);
        m.result = Some(Some(0));
        assert_eq!((m.score().as_str(), m.winner()), ("You win the match 2–1", Some(0)));
    }

    /// Each game is a new deal of the same decks, but for what was traded.
    #[test]
    fn the_decks_stay_and_the_sideboard_goes_in() {
        let mut m = series();
        let names = |state: &GameState, seat: usize| {
            let mut names: Vec<_> = state.players[seat].library.iter().map(|c| c.definition.name).collect();
            let order = names.clone();
            names.sort_unstable();
            (names, order)
        };
        m.result = Some(Some(0));
        let second = m.next_game();
        let (yours, side) = m.yours();
        let (mut yours, mut side) = (yours.clone(), side.clone());
        assert_eq!(yours.len(), 60);
        assert_eq!(second.players[0].sideboard.len(), 1, "yours, and not the stock Lessons");
        std::mem::swap(&mut yours[0], &mut side[0]);
        let out = side[0].name;
        m.play_with(yours, side);
        m.result = Some(None);
        let third = m.next_game();
        assert_eq!(names(&third, 1).0, names(&second, 1).0, "the bot's deck");
        assert_ne!(names(&third, 1).1, names(&second, 1).1, "shuffled");
        assert_eq!(names(&third, 0).0.len(), 60);
        assert!(names(&third, 0).0.contains(&"Shock"));
        assert_eq!(third.players[0].sideboard[0].definition.name, out);
    }
}
