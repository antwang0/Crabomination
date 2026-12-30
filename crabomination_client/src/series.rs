//! Best of three (`crabomination::series`), as the client shows it, and the
//! matches it plays against a bot: cards are traded between the deck and its
//! sideboard in `deck_builder`, opened on the match's deck. A match online is
//! kept by its table (`lobby_ui`).

use bevy::prelude::*;
use crabomination::game::GameState;
use crabomination::net::ClientView;
use crabomination::series::{Cards, SavedSeries, Standing};
use serde::{Deserialize, Serialize};

use crate::deck_builder::ToBuild;
use crate::menu::{AppState, MatchFormat, NetMode, PendingNetMode};
use crate::net_plugin::{CurrentView, ServerLink};
use crate::systems::modal_keys::StartHere;
use crate::theme::UiFonts;
use crate::ui_button::Interaction;
use crate::ui_kit::{Look, Pick, body, button, pick, row, set_text, show};

/// How a match stands, to the player in seat `you`: "You lead 1–0". To anyone
/// else, by the players' names: "Ann leads 1–0".
pub(crate) fn score(standing: &Standing, you: usize, names: &[&str]) -> String {
    let [a, b] = standing.wins;
    let over = standing.winner().is_some();
    if a == b {
        return format!("It's {a}–{b}");
    }
    let (ahead, most, least) = if a > b { (0, a, b) } else { (1, b, a) };
    match (you, over) {
        (0 | 1, false) if you == ahead => format!("You lead {most}–{least}"),
        (0 | 1, false) => format!("You trail {least}–{most}"),
        (0 | 1, true) if you == ahead => format!("You win the match {most}–{least}"),
        (0 | 1, true) => format!("You lose the match {least}–{most}"),
        (_, over) => {
            let name = names.get(ahead).copied().unwrap_or("Someone");
            format!("{name} {} {most}–{least}", if over { "wins the match" } else { "leads" })
        }
    }
}

/// The game to come, in the same words: "Game 2 · You lead 1–0".
pub(crate) fn game_line(standing: &Standing, you: usize, names: &[&str]) -> String {
    match standing.played {
        0 => "Game 1 · Best of three".into(),
        played => format!("Game {} · {}", played + 1, score(standing, you, names)),
    }
}

/// How the match that this game is one of stood before it, if it is one.
pub(crate) fn before_this_game(against_bot: Option<&Series>, link: &ServerLink) -> Option<Standing> {
    against_bot.map(|series| series.table.standing).or(link.series)
}

/// The match being played against a bot. The player has seat 0.
#[derive(Resource)]
pub(crate) struct Series {
    pub(crate) format: MatchFormat,
    /// As it stood before this game.
    table: crabomination::series::Series,
    /// This game's winner, once it is over. `Some(None)` is a draw.
    result: Option<Option<usize>>,
    /// What the bot saw of the player's deck in it.
    shown: Cards,
    /// What the player does with the choice, when it is theirs.
    goes_first: bool,
    /// What History has its games under (`match_history::MatchRecord::series`):
    /// when it began.
    pub(crate) in_history: u32,
}

impl Series {
    /// The match that `first`, not begun yet, is the first game of.
    /// `sides`: each seat's sideboard, as far as they have any.
    pub(crate) fn new(format: MatchFormat, first: &GameState, sides: &[Cards]) -> Series {
        let side = |seat: usize| sides.get(seat).cloned().unwrap_or_default();
        let table = crabomination::series::Series::new(first, [side(0), side(1)], format.is_constructed());
        let in_history = crate::systems::match_history::now_secs() as u32;
        Series { format, table, result: None, shown: Cards::new(), goes_first: true, in_history }
    }

    /// How it stood before this game.
    pub(crate) fn before(&self) -> Standing {
        self.table.standing
    }

    /// To go on with it another day (`crate::unfinished`).
    pub(crate) fn save(&self) -> SavedMatch {
        let shown = self.shown.iter().map(|card| card.name.to_string()).collect();
        SavedMatch {
            format: self.format.key(),
            table: self.table.save(),
            sideboard: !self.yours().side.is_empty(),
            over: self.result.map(|winner| (winner, shown)),
            in_history: self.in_history,
        }
    }

    /// `None` if this version of the game can't read it.
    pub(crate) fn restore(saved: &SavedMatch) -> Option<Series> {
        let (result, shown) = match &saved.over {
            Some((winner, shown)) => (Some(*winner), known(shown)),
            None => (None, Cards::new()),
        };
        Some(Series {
            format: MatchFormat::from_cli(&saved.format)?,
            table: crabomination::series::Series::restore(&saved.table)?,
            result,
            shown,
            goes_first: true,
            in_history: saved.in_history,
        })
    }

    fn now(&self) -> Standing {
        self.result.map_or(self.table.standing, |winner| self.table.standing.after(winner))
    }

    /// Who has won the match, once it is over.
    pub(crate) fn winner(&self) -> Option<usize> {
        self.now().winner()
    }

    /// "Game 2 · You lead 1–0", of the game to come.
    pub(crate) fn coming(&self) -> String {
        game_line(&self.now(), 0, &[])
    }

    /// The player's deck and its sideboard.
    pub(crate) fn yours(&self) -> &crabomination::series::Deck {
        &self.table.decks[0]
    }

    /// Play the rest of the match with this.
    pub(crate) fn play_with(&mut self, deck: crabomination::series::Deck) {
        self.table.decks[0] = deck;
    }

    /// Go on to the next game, and deal it. The bot sees to its deck.
    pub(crate) fn next_game(&mut self) -> GameState {
        self.table.standing = self.now();
        self.table.decks[1] = crabomination::sideboard::trade(&self.table.decks[1], &std::mem::take(&mut self.shown));
        self.result = None;
        let chooses = self.table.standing.chooses;
        let first = if chooses == 0 && !self.goes_first { 1 } else { chooses };
        self.goes_first = true;
        self.table.deal(first)
    }
}

/// A [`Series`] as it is written down.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct SavedMatch {
    format: String,
    table: SavedSeries,
    sideboard: bool,
    /// Its last game is over, won by this seat, and the bot saw these cards.
    over: Option<(Option<usize>, Vec<String>)>,
    in_history: u32,
}

impl SavedMatch {
    /// The game is over. `None` if the match is too.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn after(mut self, winner: Option<usize>, shown: Vec<String>) -> Option<SavedMatch> {
        self.over = Some((winner, shown));
        self.table.standing().after(winner).winner().is_none().then_some(self)
    }

    /// "Game 2 · You lead 1–0", if that game is yet to be dealt.
    pub(crate) fn coming(&self) -> Option<String> {
        self.over.as_ref().map(|(winner, _)| game_line(&self.table.standing().after(*winner), 0, &[]))
    }

    /// Which game is being played.
    pub(crate) fn game(&self) -> u8 {
        self.table.standing().played + 1
    }

    /// Whether the player has cards to trade.
    pub(crate) fn has_sideboard(&self) -> bool {
        self.sideboard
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

/// What the game-over screen has for a match against a bot that goes on: who
/// goes first, if that is the player's to say, and the way to the next game.
pub(crate) fn go_on(p: &mut ChildSpawnerCommands, f: &UiFonts, series: &Series) {
    if series.now().chooses == 0 {
        p.spawn(row(8.0)).with_children(|r| {
            r.spawn(body(f, "Next game, you"));
            pick(r, f, "Go First", None, GoFirst(true));
            pick(r, f, "Go Second", None, GoFirst(false));
        });
    }
    p.spawn(row(14.0)).with_children(|r| {
        button(r, f, "Next Game", Look::Main, (NextGameButton, StartHere));
        if !series.yours().side.is_empty() {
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
        series.shown = shown_by(cv, 0);
    }
}

/// The cards of `seat`'s deck that lie open: what `sideboard::shown_by` finds,
/// as a player sees it.
fn shown_by(cv: &ClientView, seat: usize) -> Cards {
    let board = cv.battlefield.iter().filter(|c| c.owner == seat && !c.is_token).map(|c| &c.name);
    let graveyard = cv.players.iter().filter(|p| p.seat == seat).flat_map(|p| &p.graveyard).map(|c| &c.name);
    let exile = cv.exile.iter().filter(|c| c.owner == seat && !c.face_down).map(|c| &c.name);
    known(board.chain(graveyard).chain(exile))
}

/// The cards that go by these names.
fn known<'a>(names: impl IntoIterator<Item = &'a String>) -> Cards {
    names.into_iter().filter_map(|name| crabomination::catalog::lookup_arc_by_name(name)).collect()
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

fn say_score(
    series: Option<Res<Series>>,
    link: Res<ServerLink>,
    view: Res<CurrentView>,
    mut lines: Query<(&mut Text, &mut Node), Added<MatchLine>>,
) {
    let you = view.0.as_ref().map_or(0, |cv| cv.your_seat);
    let standing = before_this_game(series.as_deref(), &link);
    for (mut text, mut node) in &mut lines {
        show(&mut node, standing.is_some());
        if let Some(standing) = &standing {
            set_text(&mut text, game_line(standing, you, &[]));
        }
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

    #[test]
    fn a_match_goes_on_from_how_it_stands() {
        let mut first = crabomination::demo::build_demo_state_seeded(3);
        first.set_starting_player(1);
        let side = vec![crabomination::cube::card_arc(crabomination::catalog::shock)];
        let mut m = Series::new(MatchFormat::default(), &first, &[side]);
        assert_eq!(m.coming(), "Game 1 · Best of three");
        // The bot wins the first, so who goes first is yours to say.
        m.result = Some(Some(1));
        assert_eq!((m.coming().as_str(), m.now().chooses), ("Game 2 · You trail 0–1", 0));
        m.goes_first = false;
        assert_eq!(m.next_game().starting_player, 1, "you'd rather draw");
        // A draw leaves you the choice, and the pick isn't kept.
        m.result = Some(None);
        assert_eq!(m.next_game().starting_player, 0);
        m.result = Some(Some(0));
        assert_eq!(m.coming(), "Game 4 · It's 1–1");
        assert_eq!(m.next_game().starting_player, 1, "a bot goes first");
        // Taken back, the end of a game doesn't count.
        m.result = Some(Some(1));
        assert_eq!(m.now().winner(), Some(1));
        m.result = None;
        assert_eq!(m.now().winner(), None);
    }

    #[test]
    fn the_score_is_told_from_where_you_sit() {
        let after = |winners: &[usize]| {
            winners.iter().fold(Standing::new(0), |standing, winner| standing.after(Some(*winner)))
        };
        let names = ["Ann", "Bob"];
        for (winners, ann, bob, watcher) in [
            (&[][..], "It's 0–0", "It's 0–0", "It's 0–0"),
            (&[0], "You lead 1–0", "You trail 0–1", "Ann leads 1–0"),
            (&[0, 1], "It's 1–1", "It's 1–1", "It's 1–1"),
            (&[0, 1, 1], "You lose the match 1–2", "You win the match 2–1", "Bob wins the match 2–1"),
        ] {
            let seen = [0, 1, crabomination::net::SPECTATOR_SEAT].map(|you| score(&after(winners), you, &names));
            assert_eq!(seen, [ann, bob, watcher]);
        }
    }
}
