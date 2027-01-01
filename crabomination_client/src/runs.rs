//! A draft or a Sealed pool against bots, from its first pack to the last of its
//! seven opponents. It is saved as it goes ([`Run`]), so it can be left at any
//! time and gone on with another day: the menu offers it ([`show_banner`]).
//!
//! The draft's screens and the deck builder write down how far they are. Then
//! [`AppState::Run`] has who is still to be played, and how it went against the
//! others, and a match's end screen the way to the next one ([`go_on`]). The first
//! match against each of them counts, and is a game or a best of three, as the menu
//! has it.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use crabomination::characters::{Character, cast};
use crabomination::command_draft::TABLE;
use crabomination::cube::CardFactory;
use crabomination::decklist::CommanderList;
use crabomination::draft::{DraftNotes, POD_SIZE};
use crabomination::format::CommanderKind;
use crabomination::fra_mode::SealedSet;
use crabomination::mana::ColorSet;
use serde::{Deserialize, Serialize};

use crate::dealing::MOST_SEATS;
use crate::deck_builder::ToBuild;
use crate::deck_import::import_deck;
use crate::deck_tile::{DeckFace, colors_of, deck_tile};
use crate::look_back::{LookBackButton, not_looking_back};
use crate::menu::{
    AppState, DraftedDecks, DraftedSeat, MatchFormat, MatchStart, MenuFields, MenuStatus, NetMode, PartOf, PendingNetMode,
};
use crate::net_plugin::CurrentView;
use crate::series::Series;
use crate::systems::draft::{DraftSession, Plan, SavedDraft, cards, names};
use crate::systems::eliminated::has_places;
use crate::systems::modal_keys::StartHere;
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{Look, all_of, body, button, column, count, heading, note, row, show, text};

/// Where they are kept (`crate::storage`).
const KEY: &str = "runs";
/// How many are.
const KEPT: usize = 3;

// ── What there is of one ─────────────────────────────────────────────────────

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Run {
    /// What it goes by.
    pub(crate) id: u64,
    /// `MatchFormat::key`.
    format: String,
    /// What the deck is called.
    pub(crate) name: String,
    pub(crate) from: Source,
    /// The deck, and the rest of what the player drafted or opened for a sideboard,
    /// as a decklist.
    pub(crate) deck: String,
    /// What the player's cards noted in the draft.
    notes: DraftNotes,
    /// Once the deck is built.
    opponents: Vec<Opponent>,
}

/// Where the cards are from.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) enum Source {
    Draft(Box<SavedDraft>),
    Sealed(SealedSet),
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Opponent {
    /// By its cards' names. One in Sealed opens its packs when it is first met.
    deck: Vec<String>,
    /// Where decks have them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    commanders: Vec<String>,
    notes: DraftNotes,
    /// What it opens them with.
    seed: u64,
    met: bool,
    /// At a table of four, the first of them has it for all three.
    outcome: Option<Outcome>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub(crate) enum Outcome {
    Won,
    Lost,
    Drawn,
}

impl Opponent {
    pub(crate) fn drafted(deck: &[CardFactory], notes: DraftNotes) -> Opponent {
        Opponent { deck: names(deck), notes, ..default() }
    }

    /// One whose deck has a commander.
    pub(crate) fn led(deck: &CommanderList) -> Opponent {
        Opponent { deck: names(&deck.main), commanders: names(&deck.commanders), ..default() }
    }

    fn cards(&self) -> Option<Vec<CardFactory>> {
        cards(&self.deck)
    }

    fn leads(&self) -> Option<Vec<CardFactory>> {
        cards(&self.commanders)
    }
}

/// "WU".
fn letters(colors: ColorSet) -> String {
    colors.iter().map(|c| c.short_name()).collect()
}

impl Run {
    pub(crate) fn drafted(plan: &Plan, draft: SavedDraft) -> Run {
        let name = match plan.format {
            // It is among the saved decks by that once it is played.
            MatchFormat::Commander(_) => crate::saved_decks::new_name(&plan.title()),
            _ => plan.title(),
        };
        Run::new(plan.format, name, Source::Draft(Box::new(draft)), String::new())
    }

    /// `pool`: the deck as it is so far, with the rest of the pool aside.
    pub(crate) fn sealed(set: SealedSet, name: String, pool: String) -> Run {
        Run::new(MatchFormat::Sealed, name, Source::Sealed(set), pool)
    }

    fn new(format: MatchFormat, name: String, from: Source, deck: String) -> Run {
        let (format, notes, opponents) = (format.key(), DraftNotes::default(), Vec::new());
        Run { id: 0, format, name, from, deck, notes, opponents }
    }

    pub(crate) fn format(&self) -> MatchFormat {
        MatchFormat::from_cli(&self.format).unwrap_or_default()
    }

    /// The draft is over and `deck` is what the player has of it; these are the
    /// others' decks, unless they have been built before.
    pub(crate) fn play_drafted(&mut self, deck: String, notes: DraftNotes, others: impl FnOnce() -> Vec<Opponent>) {
        (self.deck, self.notes) = (deck, notes);
        if self.opponents.is_empty() {
            self.opponents = others();
        }
    }

    /// The player has built `deck` of their pool in the deck builder. So do the others, of
    /// their own.
    pub(crate) fn play_built(&mut self, name: String, deck: String) {
        (self.name, self.deck) = (name, deck);
        if self.opponents.is_empty() {
            self.opponents = match &self.from {
                Source::Sealed(_) => (1..POD_SIZE).map(|_| Opponent { seed: rand::random(), ..default() }).collect(),
                Source::Draft(draft) => DraftSession::back(self.format(), draft).map(|all| all.opponents()).unwrap_or_default(),
            };
        }
    }

    /// Whether it is a Commander draft, whose matches are games of four.
    fn has_tables(&self) -> bool {
        self.format() == MatchFormat::Commander(CommanderKind::Draft)
    }

    /// Who is met in each match. It goes by the first of them. At the last of the tables
    /// there are those whom it takes to make it a full one.
    fn matches(&self) -> Vec<Vec<usize>> {
        let all = self.opponents.len();
        let many = if self.has_tables() { all.min(TABLE - 1) } else { 1 };
        (0..all).step_by(many.max(1)).map(|first| (first..first + many).map(|at| at % all).collect()).collect()
    }

    /// The match to meet that one in: one that is still to be played, if there is.
    fn match_with(&self, at: usize) -> Option<usize> {
        let has_them = self.matches().into_iter().filter(|who| who.contains(&at)).map(|who| who[0]);
        has_them.min_by_key(|first| (self.opponents[*first].outcome.is_some(), *first))
    }

    /// How it went against that one. Someone is at two of the tables of a Commander draft.
    fn went(&self, at: usize) -> Option<String> {
        let says = |outcome| match outcome {
            Outcome::Won => "won",
            Outcome::Lost => "lost",
            Outcome::Drawn => "drew",
        };
        let with_them = self.matches().into_iter().filter(|who| who.contains(&at));
        let went: Vec<&str> = with_them.filter_map(|who| self.opponents[who[0]].outcome.map(says)).collect();
        match went[..] {
            [] => None,
            [once] => Some(format!("You {once}")),
            [first, then, ..] if first == then => Some(format!("You {first} twice")),
            [first, then, ..] => Some(format!("You {first}, then {then}")),
        }
    }

    /// A pool that was opened, and nothing taken from it, isn't.
    fn has_begun(&self) -> bool {
        self.is_on() || !self.deck.starts_with("Sideboard")
    }

    /// The deck is built, and there are matches to play with it.
    pub(crate) fn is_on(&self) -> bool {
        !self.opponents.is_empty()
    }

    /// How the match against each of them went, if it has been played.
    pub(crate) fn outcomes(&self) -> impl Iterator<Item = Option<Outcome>> {
        self.matches().into_iter().map(|who| self.opponents[who[0]].outcome)
    }

    #[cfg(test)]
    pub(crate) fn set_outcome(&mut self, at: usize, outcome: Outcome) {
        self.opponents[at].outcome = Some(outcome);
    }

    fn is_daily(&self) -> bool {
        matches!(&self.from, Source::Draft(draft) if draft.daily.is_some())
    }

    fn left(&self) -> usize {
        self.outcomes().filter(Option::is_none).count()
    }

    /// "3 opponents", or "1 table".
    fn some(&self, n: usize) -> String {
        count(n, if self.has_tables() { "table" } else { "opponent" })
    }

    fn is_over(&self) -> bool {
        self.is_on() && self.left() == 0
    }

    /// The next one to play.
    fn next(&self) -> Option<usize> {
        self.matches().into_iter().map(|who| who[0]).find(|first| self.opponents[*first].outcome.is_none())
    }

    fn times(&self, outcome: Outcome) -> usize {
        self.outcomes().filter(|o| *o == Some(outcome)).count()
    }

    /// "2–1", or "2–1–1" with a draw.
    fn record(&self) -> String {
        let [won, lost, drawn] = [Outcome::Won, Outcome::Lost, Outcome::Drawn].map(|outcome| self.times(outcome));
        let draws = if drawn == 0 { String::new() } else { format!("–{drawn}") };
        format!("{won}–{lost}{draws}")
    }

    /// "Cube draft", "Reality Fracture pool".
    fn title(&self) -> String {
        match &self.from {
            Source::Draft(draft) => draft.plan(self.format()).title(),
            Source::Sealed(set) => format!("{} pool", set.title()),
        }
    }

    /// How far it is, in a line.
    fn line(&self) -> String {
        let what = self.title();
        let left = self.left();
        match &self.from {
            _ if self.is_over() => format!("Your {what} is over: you went {}.", self.record()),
            _ if self.is_on() && left == self.matches().len() => {
                let are = if left == 1 { "is" } else { "are" };
                format!("Your {what}: your deck is ready, and {} {are} waiting.", self.some(left))
            }
            _ if self.is_on() => {
                format!("Your {what}: you are {}, with {} left.", self.record(), self.some(left))
            }
            Source::Draft(draft) => format!("Your {what}: {}.", draft.stands()),
            Source::Sealed(_) => format!("Your {what}: there is a deck to build from it."),
        }
    }

    /// Who an opponent is, for all of the run.
    fn who(&self, at: usize) -> &'static Character {
        let cast = cast(self.id);
        cast[at % cast.len()]
    }

    /// "Marn (WU)". In Sealed nobody knows their colors before they have been met.
    fn opponent(&self, at: usize) -> String {
        let name = self.who(at).name;
        match self.opponents.get(at).filter(|o| !o.deck.is_empty()).and_then(|o| Some((o.leads()?, o.cards()?))) {
            Some((leads, deck)) => format!("{name} ({})", letters(colors_of(&leads, &deck))),
            None => name.into(),
        }
    }

    /// Who is met in the match that goes by that one: "Marn (WU)", or "Marn, Ilse and
    /// Bram".
    fn against(&self, first: usize) -> String {
        match self.matches().into_iter().find(|who| who[0] == first).filter(|who| who.len() > 1) {
            Some(who) => all_of(&who.into_iter().map(|at| self.who(at).name).collect::<Vec<_>>()),
            None => self.opponent(first),
        }
    }

    /// Sit down to the match that goes by that one. `Err`: why the deck can't be played.
    fn meet(&mut self, first: usize) -> Result<DraftedDecks, String> {
        let who = self.matches().into_iter().find(|who| who[0] == first).ok_or("there is nobody left to play")?;
        let decks = self.table(&who)?;
        Ok(DraftedDecks { part_of: PartOf::Run(self.id, Some(first)), ..decks })
    }

    /// Sit down with so many of them at once, those still to be played first.
    fn meet_several(&mut self, several: usize) -> Result<DraftedDecks, String> {
        use rand::seq::SliceRandom;
        let mut who: Vec<usize> = (0..self.opponents.len()).collect();
        who.shuffle(&mut rand::rng());
        who.sort_by_key(|at| self.opponents[*at].outcome.is_some());
        who.truncate(several);
        self.table(&who)
    }

    /// The decks for a game against those.
    fn table(&mut self, who: &[usize]) -> Result<DraftedDecks, String> {
        let yours = self.playable()?;
        let others = who.iter().map(|at| self.seat(*at)).collect::<Result<_, _>>()?;
        Ok(DraftedDecks {
            name: self.name.clone(),
            commanders: yours.commanders,
            player_deck: yours.main,
            player_side: yours.side,
            notes: self.notes.clone(),
            others,
            part_of: PartOf::Run(self.id, None),
            ..default()
        })
    }

    /// That opponent at a table.
    fn seat(&mut self, at: usize) -> Result<DraftedSeat, String> {
        let set = match self.from {
            Source::Sealed(set) => Some(set),
            Source::Draft(_) => None,
        };
        let opponent = self.opponents.get_mut(at).ok_or("there is nobody left to play")?;
        if let (true, Some(set)) = (opponent.deck.is_empty(), set) {
            opponent.deck = names(&crabomination::selfplay::random_sealed_opponent_of(set, opponent.seed).0);
        }
        opponent.met = true;
        let cards = opponent.cards().zip(opponent.leads());
        let (deck, commanders) = cards.ok_or("this version of the game doesn't have all of its cards")?;
        let notes = opponent.notes.clone();
        Ok(DraftedSeat { label: self.opponent(at), commanders, deck, notes, ..default() })
    }

    /// The player's deck, or why it can't be played.
    fn playable(&self) -> Result<crate::menu::ImportedDeck, String> {
        import_deck(&self.deck, self.format()).map_err(|why| why.summary.trim_end_matches('.').to_string())
    }
}

// ── Keeping them ─────────────────────────────────────────────────────────────

#[derive(Resource, Default)]
pub(crate) struct Runs {
    /// The latest first. The menu forgets those that are over.
    all: Vec<Run>,
    /// The one that is on the screen, or about to be.
    open: Option<u64>,
    /// The menu asks whether to throw this one away.
    doomed: Option<u64>,
}

impl Runs {
    pub(crate) fn get(&self, id: u64) -> Option<&Run> {
        self.all.iter().find(|run| run.id == id)
    }

    pub(crate) fn all(&self) -> &[Run] {
        &self.all
    }

    pub(crate) fn opened(&self) -> Option<&Run> {
        self.get(self.open?)
    }

    pub(crate) fn open(&mut self, id: Option<u64>) {
        self.open = id;
    }

    /// Keep this one from now on.
    pub(crate) fn begin(&mut self, mut run: Run) -> u64 {
        let id = rand::random();
        run.id = id;
        self.open = Some(id);
        self.write(run);
        id
    }

    pub(crate) fn change(&mut self, id: u64, change: impl FnOnce(&mut Run)) {
        let Some(mut run) = self.get(id).cloned() else { return };
        change(&mut run);
        self.write(run);
    }

    /// The latest there is of `run`. Another window may have written its own since.
    fn write(&mut self, run: Run) {
        self.read();
        self.all.retain(|other| other.id != run.id);
        self.all.insert(0, run);
        while self.all.len() > KEPT {
            // One that nobody has begun with goes before the oldest.
            let gone = self.all.iter().rposition(|run| !run.has_begun()).filter(|at| *at > 0);
            self.all.remove(gone.unwrap_or(KEPT));
        }
        self.save();
    }

    fn forget(&mut self, gone: impl Fn(&Run) -> bool) {
        self.read();
        let had = self.all.len();
        self.all.retain(|run| !gone(run));
        if self.all.len() != had {
            self.save();
        }
    }

    /// Where nothing can be kept, there are those of this visit.
    pub(crate) fn read(&mut self) {
        if let Some(kept) = crate::storage::load_json(KEY) {
            self.all = kept;
        }
    }

    fn save(&self) {
        if let Ok(json) = serde_json::to_string(&self.all) {
            crate::storage::save(KEY, &json);
        }
    }
}

// ── While a match of one is played ───────────────────────────────────────────

/// The match being played is one of a run's.
#[derive(Resource, Clone, Copy, PartialEq, Debug)]
pub(crate) struct AtRun {
    id: u64,
    /// `None`: several of them.
    opponent: Option<usize>,
    /// It isn't a rematch, nor against several.
    counts: bool,
}

/// The match on the table has just been started, or gone on with.
pub(crate) fn sit_down(world: &mut World) {
    let of = world.get_resource::<MatchStart>().map(MatchStart::part_of);
    let at = of.and_then(|of| {
        let PartOf::Run(id, opponent) = of else { return None };
        let run = world.get_resource::<Runs>()?.get(id)?;
        let counts = opponent.is_some_and(|at| run.opponents.get(at).is_some_and(|o| o.outcome.is_none()));
        Some(AtRun { id, opponent, counts })
    });
    match at {
        Some(at) => world.insert_resource(at),
        None => _ = world.remove_resource::<AtRun>(),
    }
}

/// Before the end screen, which tells how the run stands. Who is out of a table that
/// goes on has lost it. A take-back can undo the end of a match.
pub(crate) fn follow_match(
    view: Res<CurrentView>,
    series: Option<Res<Series>>,
    at: Option<Res<AtRun>>,
    mut runs: ResMut<Runs>,
) {
    let (Some(at), Some(cv)) = (at.filter(|at| at.counts), &view.0) else { return };
    let winner = match &series {
        Some(series) => series.winner().map(Some),
        None => cv.game_over,
    };
    let out = cv.players.iter().any(|p| p.seat == cv.your_seat && p.eliminated);
    let outcome = match winner {
        Some(Some(seat)) if cv.same_team(seat, cv.your_seat) => Some(Outcome::Won),
        Some(Some(_)) => Some(Outcome::Lost),
        Some(None) => Some(Outcome::Drawn),
        None => (out && has_places(cv)).then_some(Outcome::Lost),
    };
    let Some(opponent) = at.opponent else { return };
    let is = |run: &Run| run.opponents.get(opponent).is_some_and(|o| o.outcome == outcome);
    if !cv.read_only && runs.get(at.id).is_some_and(|run| !is(run)) {
        runs.change(at.id, |run| run.opponents[opponent].outcome = outcome);
    }
}

/// The run that the match on the table belongs to, if it does.
#[derive(SystemParam)]
pub(crate) struct Here<'w> {
    at: Option<Res<'w, AtRun>>,
    runs: Res<'w, Runs>,
}

impl Here<'_> {
    fn run(&self) -> Option<(&AtRun, &Run)> {
        let at = self.at.as_deref()?;
        Some((at, self.runs.get(at.id)?))
    }

    pub(crate) fn is_a_run(&self) -> bool {
        self.run().is_some()
    }
}

/// Where someone goes who leaves the match on the table: to the run's page, if it is
/// one of a run's.
pub(crate) fn way_out(at: Option<&AtRun>, runs: &mut Runs) -> AppState {
    let Some(at) = at else { return AppState::Menu };
    runs.open(Some(at.id));
    AppState::Run
}

/// To the next opponent right away.
#[derive(Component)]
pub(crate) struct NextOpponent;
/// See how the run stands.
#[derive(Component)]
pub(crate) struct Standings;

/// What the end screen has for a match of a run, once it is over.
pub(crate) fn go_on(p: &mut ChildSpawnerCommands, f: &UiFonts, here: &Here) {
    let Some((at, run)) = here.run() else { return };
    p.spawn(column(4.0)).with_children(|p| {
        p.spawn(body(f, run.line()));
        if !at.counts {
            p.spawn(note(f, match at.opponent {
                Some(_) if run.has_tables() => "A rematch doesn't count: the first game at each of the tables does.",
                Some(_) => "A rematch doesn't count: the first match against each of them does.",
                None => "This one was for fun: the first match against each of them counts.",
            }));
        }
    });
    p.spawn(row(14.0)).with_children(|r| {
        if !run.is_over() {
            let next = if run.has_tables() { "Next Table" } else { "Next Opponent" };
            button(r, f, next, Look::Main, (NextOpponent, StartHere));
            button(r, f, "Opponents and Deck", Look::Plain, Standings);
        } else {
            button(r, f, "How It Went", Look::Main, (Standings, StartHere));
        }
    });
}

fn press_go_on(
    mut commands: Commands,
    next: Query<&Interaction, (Changed<Interaction>, With<NextOpponent>)>,
    standings: Query<&Interaction, (Changed<Interaction>, With<Standings>)>,
    at: Option<Res<AtRun>>,
    mut runs: ResMut<Runs>,
    mut state: ResMut<NextState<AppState>>,
) {
    let Some(at) = at else { return };
    let next = next.iter().any(|i| *i == Interaction::Pressed);
    if next || standings.iter().any(|i| *i == Interaction::Pressed) {
        runs.open(Some(at.id));
        match runs.opened().and_then(Run::next).filter(|_| next) {
            Some(opponent) => commands.queue(move |world: &mut World| play(world, |run| run.meet(opponent))),
            None => state.set(AppState::Run),
        }
    }
}

/// Play a match of the opened run, with the decks that `meet` has for it. If the
/// deck can't be played, the run's page says why.
fn play(world: &mut World, meet: impl FnOnce(&mut Run) -> Result<DraftedDecks, String>) {
    let mut met = None;
    let mut runs = world.resource_mut::<Runs>();
    if let Some(id) = runs.open {
        runs.change(id, |run| met = Some((run.format(), meet(run))));
    }
    if let Some((format, Ok(decks))) = met {
        world.insert_resource(decks);
        world.resource_mut::<PendingNetMode>().0 = Some((NetMode::LocalBot, format));
        world.resource_mut::<NextState<AppState>>().set(AppState::InGame);
    } else {
        world.resource_mut::<NextState<AppState>>().set(AppState::Run);
    }
}

// ── The run's own page ───────────────────────────────────────────────────────

#[derive(Component)]
struct Page;

/// What is chosen on it, and what became of the last press.
#[derive(Resource, Default)]
struct OnPage {
    opponent: Option<usize>,
    said: String,
}

#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Act {
    Choose(usize),
    Play,
    /// Several of them at once.
    FreeForAll(usize),
    ChangeDeck,
    SaveDeck,
    ToMenu,
}

const TILE: f32 = 196.0;

fn enter(mut on: ResMut<OnPage>, runs: Res<Runs>, mut next: ResMut<NextState<AppState>>) {
    let run = runs.opened().filter(|run| run.is_on());
    *on = OnPage { opponent: run.and_then(Run::next), said: String::new() };
    if run.is_none() {
        next.set(AppState::Menu);
    }
}

fn leave(mut commands: Commands, pages: Query<Entity, With<Page>>) {
    for page in &pages {
        commands.entity(page).despawn();
    }
}

fn draw(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    runs: Res<Runs>,
    on: Res<OnPage>,
    fields: Res<MenuFields>,
    pages: Query<Entity, With<Page>>,
) {
    let Some(run) = runs.opened() else { return };
    if !runs.is_changed() && !on.is_changed() && !pages.is_empty() {
        return;
    }
    leave(commands.reborrow(), pages);
    let f = &*fonts;
    let root = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        align_items: AlignItems::Center,
        padding: UiRect::all(Val::Px(20.0)),
        overflow: Overflow::scroll_y(),
        ..column(16.0)
    };
    let page = commands.spawn((root, BackgroundColor(theme::panel_bg()), bevy::ui_widgets::ScrollArea, Page)).id();
    commands.entity(page).with_children(|p| {
        // Auto margins centre it while it fits, and park it at the top in a window
        // too low for it.
        p.spawn(Node { margin: UiRect::top(Val::Auto), ..default() });
        p.spawn(heading(f, format!("Your {}", run.title()), 28.0));
        p.spawn(text(f, standing(run), 18.0, theme::TEXT_PRIMARY));
        let tiles = Node {
            flex_wrap: FlexWrap::Wrap,
            justify_content: JustifyContent::Center,
            column_gap: Val::Px(12.0),
            row_gap: Val::Px(12.0),
            max_width: Val::Px(4.0 * TILE + 60.0),
            flex_shrink: 0.0,
            ..default()
        };
        let chosen = on.opponent.and_then(|first| run.matches().into_iter().find(|who| who[0] == first)).unwrap_or_default();
        p.spawn(tiles).with_children(|tiles| {
            for (at, opponent) in run.opponents.iter().enumerate() {
                opponent_tile(tiles, f, at, (run.who(at), opponent, run.went(at)), chosen.contains(&at));
            }
        });
        let playable = run.playable();
        if let Some(opponent) = on.opponent {
            let again = run.opponents.get(opponent).is_some_and(|o| o.outcome.is_some());
            let rules = match fields.best_of_three {
                _ if run.has_tables() => "A game of four",
                true => "Best of three",
                false => "One game",
            };
            let counts = if again { ". The first match counts, and this one is for fun" } else { "" };
            p.spawn(body(f, format!("{rules} against {}{counts}.", run.against(opponent))));
            if !run.has_tables() {
                let who = run.who(opponent);
                p.spawn(note(f, format!("{} {}", who.about, who.style.about())));
            }
        }
        if let Err(why) = &playable {
            p.spawn(text(f, format!("Your deck can't be played: {why}."), 14.0, theme::ACCENT_ORANGE));
        }
        p.spawn(row(14.0)).with_children(|r| {
            if on.opponent.is_some() && playable.is_ok() {
                button(r, f, "Play Match", Look::Main, Act::Play);
            }
            button(r, f, "Change Deck", Look::Plain, Act::ChangeDeck);
            // The builder has saved one of a pool.
            if matches!(run.from, Source::Draft(_)) && !run.has_tables() {
                button(r, f, "Save Deck", Look::Plain, Act::SaveDeck);
            }
            if matches!(&run.from, Source::Draft(draft) if !draft.looks.is_empty()) {
                button(r, f, "Look Back at the Draft", Look::Plain, LookBackButton);
            }
            if run.is_daily() {
                button(r, f, "Compare With Friends", Look::Plain, crate::daily::DailyButton);
            }
            button(r, f, "Back to Menu", Look::Quiet, Act::ToMenu);
        });
        let most = run.opponents.len().min(MOST_SEATS - 1);
        if most > 1 && playable.is_ok() && !run.has_tables() {
            p.spawn(row(8.0)).with_children(|r| {
                r.spawn(body(f, "Or everyone for themselves, for fun:"));
                for several in 2..=most {
                    button(r, f, format!("{} Players", several + 1), Look::Plain, Act::FreeForAll(several));
                }
            });
        }
        let about = if run.is_over() { "" } else { "It is saved as it is. Go on whenever you like, from the menu." };
        p.spawn(note(f, if on.said.is_empty() { about } else { &on.said }));
        p.spawn(Node { margin: UiRect::bottom(Val::Auto), ..default() });
    });
}

/// How the run stands, on its page.
fn standing(run: &Run) -> String {
    let (left, of) = (run.left(), run.matches().len());
    match () {
        _ if run.is_over() => format!("You played them all, and went {}.", run.record()),
        _ if of == 1 => "Your opponent is waiting.".into(),
        _ if left == of && run.has_tables() => format!("{} of four to play at, one after another.", run.some(of)),
        _ if left == of => format!("{} to play, one after another.", run.some(of)),
        _ => format!("You are {}, with {} left.", run.record(), run.some(left)),
    }
}

fn opponent_tile(
    p: &mut ChildSpawnerCommands,
    f: &UiFonts,
    at: usize,
    (who, opponent, went): (&Character, &Opponent, Option<String>),
    chosen: bool,
) {
    let deck = opponent.leads().zip(opponent.cards()).filter(|(_, deck)| !deck.is_empty());
    let mut face = deck.map(|(leads, deck)| DeckFace::of(&leads, &deck, Some(colors_of(&leads, &deck)))).unwrap_or_default();
    // What is in it is for them to find out.
    face.card = Some(who.face);
    // Who leads it, everybody has seen by then.
    let short = |name: &String| name.split([',', ' ']).next().unwrap_or(name).to_string();
    let leads: Vec<String> = opponent.commanders.iter().filter(|_| opponent.met).map(short).collect();
    let mut tile = deck_tile(p, f, TILE, &face, who.name, &leads.join(" and "), went.as_deref());
    tile.insert(Act::Choose(at));
    if chosen {
        tile.insert(Outline::new(Val::Px(2.0), Val::ZERO, theme::ACCENT_GOLD));
    }
}

fn press(
    mut commands: Commands,
    pressed: Query<(&Interaction, &Act), Changed<Interaction>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut on: ResMut<OnPage>,
    runs: Res<Runs>,
    mut to_build: ResMut<ToBuild>,
    mut next: ResMut<NextState<AppState>>,
) {
    let act = pressed.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, act)| *act);
    let act = act.or_else(|| keys.just_pressed(KeyCode::Escape).then_some(Act::ToMenu));
    let act = act.or_else(|| keys.just_pressed(KeyCode::Enter).then_some(Act::Play));
    let (Some(act), Some(run)) = (act, runs.opened()) else { return };
    match act {
        Act::Choose(at) => on.opponent = run.match_with(at),
        Act::Play => {
            if let Some(opponent) = on.opponent.filter(|_| run.playable().is_ok()) {
                commands.queue(move |world: &mut World| play(world, |run| run.meet(opponent)));
            }
        }
        Act::FreeForAll(several) => {
            commands.queue(move |world: &mut World| play(world, |run| run.meet_several(several)));
        }
        Act::ChangeDeck => next.set(build(run, &mut to_build)),
        Act::SaveDeck => {
            on.said = match crate::saved_decks::save_new(&run.name, &run.deck) {
                Ok(name) => format!("Saved as \"{name}\", with your decks."),
                Err(e) => format!("Can't save it: {e}."),
            };
        }
        Act::ToMenu => next.set(AppState::Menu),
    }
}

/// Where its cards are picked and its deck is built.
fn build(run: &Run, to_build: &mut ToBuild) -> AppState {
    match &run.from {
        // With a deck that the builder has begun with (`crate::systems::draft`).
        Source::Draft(draft) if !(run.has_tables() && draft.is_drafted() && !run.deck.is_empty()) => AppState::Drafting,
        _ => {
            *to_build = ToBuild::Run;
            AppState::DeckBuilder
        }
    }
}

// ── In the menu ──────────────────────────────────────────────────────────────

/// What there is to go on with, empty while there is nothing.
#[derive(Component)]
pub(crate) struct RunsBanner;

#[derive(Component)]
pub(crate) struct GoOn(u64);

/// Throw it away, once that was asked and answered.
#[derive(Component)]
pub(crate) struct Dismiss(u64);

/// No, don't.
#[derive(Component)]
pub(crate) struct Keep;

/// Back in the menu, those that are over are done with.
fn look(mut runs: ResMut<Runs>, fields: Res<MenuFields>) {
    runs.open(None);
    runs.doomed = None;
    runs.read();
    crate::daily::note_ours(&runs, &fields.player_name);
    runs.forget(Run::is_over);
}

pub(crate) fn show_banner(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    runs: Res<Runs>,
    unfinished: Res<crate::unfinished::Unfinished>,
    mut banners: Query<(Entity, &mut Node, Ref<RunsBanner>)>,
) {
    for (banner, mut node, added) in &mut banners {
        if !runs.is_changed() && !unfinished.is_changed() && !added.is_added() {
            continue;
        }
        // One whose match can go on is offered with that.
        let offered = runs.all.iter().filter(|run| unfinished.run() != Some(run.id) && !run.is_over());
        let offered: Vec<&Run> = offered.collect();
        show(&mut node, !offered.is_empty());
        let f = &*fonts;
        commands.entity(banner).despawn_children().with_children(|b| {
            for run in offered {
                let doomed = runs.doomed == Some(run.id);
                let line = if doomed { "Throw it away? It is gone for good after that.".into() } else { run.line() };
                b.spawn(row(10.0)).with_children(|b| {
                    b.spawn((body(f, line), Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }));
                    if doomed {
                        button(b, f, "Throw It Away", Look::Plain, Dismiss(run.id));
                        // Where Dismiss was, for whoever presses that twice.
                        button(b, f, "Keep It", Look::Primary, Keep);
                    } else {
                        button(b, f, "Continue", Look::Primary, GoOn(run.id));
                        button(b, f, "Dismiss", Look::Quiet, Dismiss(run.id));
                    }
                });
            }
        });
    }
}

pub(crate) fn banner_buttons(
    pressed: Query<(&Interaction, AnyOf<(&GoOn, &Dismiss, &Keep)>), Changed<Interaction>>,
    mut runs: ResMut<Runs>,
    mut to_build: ResMut<ToBuild>,
    mut status: ResMut<MenuStatus>,
    mut next: ResMut<NextState<AppState>>,
) {
    let Some((_, pressed)) = pressed.iter().find(|(i, _)| **i == Interaction::Pressed) else { return };
    match pressed {
        (Some(GoOn(id)), ..) => {
            let Some(run) = runs.get(*id) else { return };
            if let Source::Draft(draft) = &run.from
                && DraftSession::back(run.format(), draft).is_none()
            {
                status.0 = "That draft can't go on: this version of the game doesn't have all of its cards.".into();
                return;
            }
            next.set(if run.is_on() { AppState::Run } else { build(run, &mut to_build) });
            runs.open(Some(*id));
        }
        (_, Some(Dismiss(id)), _) if runs.doomed == Some(*id) => runs.forget(|run| run.id == *id),
        (_, Some(Dismiss(id)), _) => runs.doomed = Some(*id),
        _ => runs.doomed = None,
    }
}

pub(crate) struct RunsPlugin;

impl Plugin for RunsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Runs>()
            .init_resource::<OnPage>()
            .add_systems(OnEnter(AppState::Menu), look)
            .add_systems(OnEnter(AppState::Run), enter)
            .add_systems(OnExit(AppState::Run), leave)
            .add_systems(OnExit(AppState::InGame), |mut commands: Commands| commands.remove_resource::<AtRun>())
            .add_systems(Update, (press.run_if(not_looking_back), draw).chain().run_if(in_state(AppState::Run)))
            .add_systems(Update, press_go_on.run_if(in_state(AppState::InGame)))
            .add_systems(Update, (banner_buttons, show_banner).chain().run_if(in_state(AppState::Menu)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A deck of a pool, as the builder has it.
    fn a_pool() -> String {
        "Deck\n24 Shock\n16 Mountain\n\nSideboard\n1 Shock\n".into()
    }

    fn a_run() -> (App, u64) {
        let mut app = App::new();
        app.init_resource::<Runs>().init_resource::<CurrentView>();
        let mut runs = app.world_mut().resource_mut::<Runs>();
        let id = runs.begin(Run::sealed(SealedSet::Fra, "Reality Fracture Sealed".into(), "Sideboard\n1 Shock\n".into()));
        runs.change(id, |run| run.play_built("My Sealed".into(), a_pool()));
        (app, id)
    }

    fn line(app: &App, id: u64) -> String {
        app.world().resource::<Runs>().get(id).unwrap().line()
    }

    /// The match against that opponent is on, and ends as given.
    fn play_it(app: &mut App, id: u64, opponent: usize, winner: Option<usize>) {
        let world = app.world_mut();
        let mut met = None;
        world.resource_mut::<Runs>().change(id, |run| met = run.meet(opponent).ok());
        let decks = met.expect("the deck can be played");
        assert_eq!((decks.player_deck.len(), decks.others[0].deck.len(), decks.player_side.len()), (40, 40, 1));
        world.insert_resource(MatchStart::new(NetMode::LocalBot, MatchFormat::Sealed, None, Some(decks)));
        sit_down(world);
        end_it(app, Some(winner));
    }

    fn end_it(app: &mut App, over: Option<Option<usize>>) {
        let state = crabomination::demo::build_demo_state_seeded(7);
        let mut view = crabomination::server::view::project(&state, 0);
        view.game_over = over;
        app.world_mut().resource_mut::<CurrentView>().0 = Some(view);
        // On this thread, whose storage it is.
        app.world_mut().run_system_cached(follow_match).unwrap();
    }

    /// Seven opponents, whose first matches count: not one that was taken back, nor a
    /// rematch. All of it is on the disk.
    #[test]
    fn all_seven_are_played_once() {
        let (mut app, id) = a_run();
        let what = "Your Reality Fracture pool";
        assert_eq!(line(&app, id), format!("{what}: your deck is ready, and 7 opponents are waiting."));
        let run = app.world().resource::<Runs>().get(id).unwrap();
        assert_eq!(run.opponent(0), run.who(0).name, "nobody knows their colors yet");

        play_it(&mut app, id, 0, Some(1));
        assert_eq!(line(&app, id), format!("{what}: you are 0–1, with 6 opponents left."));
        end_it(&mut app, None);
        assert_eq!(app.world().resource::<Runs>().get(id).unwrap().next(), Some(0), "taken back");
        end_it(&mut app, Some(Some(0)));
        assert_eq!(line(&app, id), format!("{what}: you are 1–0, with 6 opponents left."));

        // A rematch, with the same deck across the table.
        let met = |app: &App| app.world().resource::<Runs>().get(id).unwrap().opponents[0].deck.clone();
        let deck = met(&app);
        // The packs of one are enough to open.
        app.world_mut().resource_mut::<Runs>().change(id, |run| run.opponents[1..].iter_mut().for_each(|o| o.deck = deck.clone()));
        play_it(&mut app, id, 0, Some(1));
        assert!(!app.world().resource::<AtRun>().counts);
        assert_eq!((line(&app, id), met(&app)), (format!("{what}: you are 1–0, with 6 opponents left."), deck));

        for (opponent, winner) in [(3, Some(1)), (1, Some(0)), (2, Some(0)), (4, None), (5, Some(0))] {
            play_it(&mut app, id, opponent, winner);
        }
        let mut runs = Runs::default();
        runs.read();
        let run = runs.get(id).unwrap();
        assert_eq!((run.line(), run.next()), (format!("{what}: you are 4–1–1, with 1 opponent left."), Some(6)));
        assert!(run.opponent(5).starts_with(&format!("{} (", run.who(5).name)), "{}", run.opponent(5));

        play_it(&mut app, id, 6, Some(0));
        assert_eq!(line(&app, id), format!("{what} is over: you went 5–1–1."));
        app.init_resource::<MenuFields>();
        app.world_mut().run_system_cached(look).unwrap();
        assert!(app.world().resource::<Runs>().get(id).is_none(), "the menu is done with it");
    }

    /// The seven others of a Commander draft sit at three tables, two of them at two. There
    /// is one result for each.
    #[test]
    fn a_commander_draft_is_played_at_tables_of_four() {
        let set = crabomination::command_draft::newest();
        let plan = Plan { set, ..Plan::of(MatchFormat::Commander(CommanderKind::Draft)) };
        let mut session = DraftSession::new(plan.clone());
        while session.user_pack().len() > 1 {
            session.advance(crabomination::draft::PickAction::TakeTwo(0, 1));
        }
        let mut app = App::new();
        app.init_resource::<Runs>().init_resource::<CurrentView>();
        let mut runs = app.world_mut().resource_mut::<Runs>();
        let id = runs.begin(Run::drafted(&plan, session.save()));
        runs.change(id, |run| run.play_built("My Pod".into(), session.pod_deck()));
        let run = runs.get(id).unwrap();
        assert_eq!((run.opponents.len(), run.matches()), (7, vec![vec![0, 1, 2], vec![3, 4, 5], vec![6, 0, 1]]));
        assert_eq!((run.match_with(4), run.match_with(6), run.match_with(1)), (Some(3), Some(6), Some(0)));
        let waiting = line(&app, id);
        assert!(waiting.ends_with("your deck is ready, and 3 tables are waiting."), "{waiting}");

        for (first, winner, after) in [(0, 1, "0–1, with 2 tables left."), (6, 0, "1–1, with 1 table left.")] {
            let world = app.world_mut();
            let mut met = None;
            world.resource_mut::<Runs>().change(id, |run| met = run.meet(first).ok());
            let decks = met.expect("the deck can be played");
            let dealt = crate::dealing::deal_drafted(decks.clone(), "Ann");
            let players = &dealt.state.players;
            assert_eq!(players.len(), 4);
            for player in players {
                let cards = player.library.len() + player.hand.len() + player.command.len();
                assert_eq!((player.life, cards, player.command.is_empty()), (40, 60, false), "{}", player.name);
            }
            world.insert_resource(MatchStart::new(NetMode::LocalBot, plan.format, None, Some(decks)));
            sit_down(world);
            end_it(&mut app, Some(Some(winner)));
            assert!(line(&app, id).ends_with(after), "{}", line(&app, id));
        }
        // Out of one that goes on is as good as the end of it, unless it is taken back.
        let world = app.world_mut();
        let mut met = None;
        world.resource_mut::<Runs>().change(id, |run| met = run.meet(3).ok());
        let dealt = crate::dealing::deal_drafted(met.clone().unwrap(), "Ann");
        world.insert_resource(MatchStart::new(NetMode::LocalBot, plan.format, None, met));
        sit_down(world);
        let mut view = crabomination::server::view::project(&dealt.state, 0);
        for (out, after) in [(true, "1–2."), (false, "1–1, with 1 table left.")] {
            view.players[0].eliminated = out;
            app.world_mut().resource_mut::<CurrentView>().0 = Some(view.clone());
            app.world_mut().run_system_cached(follow_match).unwrap();
            assert!(line(&app, id).ends_with(after), "{}", line(&app, id));
        }
        // Who was at the first table, and at the last one too, is met at the one that is left.
        let run = app.world().resource::<Runs>().get(id).unwrap();
        assert_eq!((run.next(), run.match_with(0)), (Some(3), Some(0)));
        let went = [0, 2, 3, 6].map(|at| run.went(at).unwrap_or_default());
        assert_eq!(went, ["You lost, then won", "You lost", "", "You won"]);
        // All of it is on the disk, tables and all.
        let mut back = Runs::default();
        back.read();
        assert_eq!(back.get(id).unwrap().line(), run.line());
    }

    /// Another match in between is nobody's; and a best of three is over with its
    /// second win, not with a game.
    #[test]
    fn only_its_own_matches_count() {
        let (mut app, id) = a_run();
        app.insert_resource(MatchStart::new(NetMode::LocalBot, MatchFormat::Sealed, None, None));
        sit_down(app.world_mut());
        end_it(&mut app, Some(Some(0)));
        assert_eq!(app.world().resource::<Runs>().get(id).unwrap().next(), Some(0));

        let first = crabomination::demo::build_demo_state_seeded(3);
        app.insert_resource(Series::new(MatchFormat::Sealed, &first, &[Vec::new()]));
        play_it(&mut app, id, 0, Some(0));
        assert_eq!(app.world().resource::<Runs>().get(id).unwrap().next(), Some(0), "it is a game's end");
    }

    /// The menu's banner asks before one is thrown away.
    #[test]
    fn one_is_thrown_away_when_it_is_meant() {
        let (mut app, id) = a_run();
        app.init_resource::<ToBuild>().init_resource::<MenuStatus>().init_resource::<NextState<AppState>>();
        fn press(app: &mut App, button: impl Bundle) {
            let button = app.world_mut().spawn((Interaction::Pressed, button)).id();
            app.world_mut().run_system_cached(banner_buttons).unwrap();
            app.world_mut().despawn(button);
        }
        let is_there = |app: &App| app.world().resource::<Runs>().get(id).is_some();
        press(&mut app, Dismiss(id));
        press(&mut app, Keep);
        press(&mut app, Dismiss(id));
        assert!(is_there(&app), "asked, and asked again");
        press(&mut app, Dismiss(id));
        assert!(!is_there(&app));
    }

    /// Only so many are kept: a pool nobody has begun with goes first.
    #[test]
    fn the_last_few_are_kept() {
        let mut runs = Runs::default();
        let pool = || Run::sealed(SealedSet::Fra, "A pool".into(), "Sideboard\n1 Shock\n".into());
        let begun = |runs: &mut Runs| {
            let id = runs.begin(pool());
            runs.change(id, |run| run.deck = a_pool());
            id
        };
        let first = begun(&mut runs);
        let looked_at = runs.begin(pool());
        let second = begun(&mut runs);
        let third = begun(&mut runs);
        assert!(runs.get(looked_at).is_none());
        let last = runs.begin(pool());
        assert!(runs.get(first).is_none() && [second, third, last].iter().all(|id| runs.get(*id).is_some()));
        // What a card of a later version is, this one can't say.
        runs.change(last, |run| run.play_built("Odd".into(), "Deck\n40 Not A Card\n".into()));
        assert!(runs.get(last).unwrap().playable().is_err());
    }
}
