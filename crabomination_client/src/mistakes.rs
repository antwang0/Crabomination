//! Your mistakes ([`AppState::Mistakes`]): after a game against a bot, what the player
//! chose in it is gone through again (`crabomination::server::mistakes`), on threads
//! while the page says how far it is, and the choices that cost most become puzzles
//! (`systems::puzzles`): the same board once more, where the first thing that is done is
//! judged against what the computer would have done there.
//!
//! What is listed is in the storage, and the boards are beside the replays, a file each.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use crabomination::game::{GameAction, GameState};
use crabomination::net::ClientView;
use crabomination::server::game_record;
use crabomination::server::mistakes::{self, Mistake, Reader, Verdict};
use serde::{Deserialize, Serialize};

use crate::menu::{AppState, LatestSnapshot, MatchFormat, NetMode, PendingNetMode};
use crate::net_plugin::NetOutbox;
use crate::systems::puzzles::PuzzleRun;
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{Look, body, button, column, heading, note, panel, row, tag, text};

const KEY: &str = "mistakes";
/// How many are kept, and of how many games it is known that they were gone through.
const KEPT: usize = 60;
const GAMES: usize = 200;

/// One of them, as it is listed.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
struct Entry {
    /// Its board's file.
    file: String,
    /// The game's record, by its name.
    game: String,
    against: String,
    turn: u32,
    cost: f32,
    solved: bool,
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct Kept {
    /// The latest game first, and the worst of each first.
    all: Vec<Entry>,
    /// The games that were gone through, the latest first.
    games: Vec<String>,
}

impl Kept {
    fn load() -> Kept {
        crate::storage::load_json(KEY).unwrap_or_default()
    }

    /// Those over the limit go, and their files with them.
    fn save(&mut self) {
        self.games.truncate(GAMES);
        for gone in self.all.split_off(self.all.len().min(KEPT)) {
            remove_file(&gone.file);
        }
        if let Ok(json) = serde_json::to_string(self) {
            crate::storage::save(KEY, &json);
        }
    }

    /// The next one to try after `file`, or the first: round again to those passed over.
    fn next(&self, file: Option<&str>) -> Option<&Entry> {
        let from = file.and_then(|file| self.all.iter().position(|one| one.file == file)).map_or(0, |at| at + 1);
        let (before, after) = self.all.split_at(from.min(self.all.len()));
        after.iter().chain(before).find(|one| !one.solved && Some(one.file.as_str()) != file)
    }
}

fn remove_file(file: &str) {
    if let Some(dir) = crate::storage::mistakes() {
        let _ = std::fs::remove_file(dir.join(file));
    }
}

fn write(dir: &Path, file: &str, mistake: &Mistake) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_vec(mistake).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(file), json).map_err(|e| e.to_string())
}

fn read(file: &str) -> Option<Mistake> {
    let json = std::fs::read(crate::storage::mistakes()?.join(file)).ok()?;
    serde_json::from_slice(&json).inspect_err(|e| eprintln!("mistakes: {file}: {e}")).ok()
}

// ── Going through a game ─────────────────────────────────────────────────────

/// A game being gone through.
struct Job {
    game: String,
    against: String,
    /// How many choices were looked at, and how many there are.
    seen: Arc<[AtomicUsize; 2]>,
    stop: Arc<AtomicBool>,
    done: Mutex<Receiver<Result<Vec<Mistake>, String>>>,
}

/// Those kept, and the game being gone through.
#[derive(Resource, Default)]
pub(crate) struct Mistakes {
    kept: Kept,
    job: Option<Job>,
    said: String,
}

/// So that the game stays smooth, and the computer cool.
fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 6))
}

fn go_through(record: &Path, seen: &[AtomicUsize; 2], stop: &AtomicBool) -> Result<Vec<Mistake>, String> {
    let rec = game_record::load(record)?;
    if rec.start.players.len() != 2 {
        return Err("only a game between two can be gone through".into());
    }
    let seat = *rec.human_seats.first().ok_or("nobody played it here")?;
    let fra = crabomination::fra_mode::is_fra_game(&rec.start);
    let reader = Reader {
        bot: &|state: &GameState| crate::menu::adviser(state),
        player: &move || crate::menu::reader(fra),
        threads: threads(),
    };
    Ok(mistakes::find(&rec, seat, &reader, &|now, of| {
        seen[0].store(now, Ordering::Relaxed);
        seen[1].store(of, Ordering::Relaxed);
        !stop.load(Ordering::Relaxed)
    }))
}

impl Mistakes {
    /// Go through the game whose record is at `record`, unless it was, or another is.
    fn look_over(&mut self, record: PathBuf, against: String) {
        let Some(game) = record.file_name().map(|name| name.to_string_lossy().into_owned()) else { return };
        self.kept = Kept::load();
        if self.job.is_some() || self.kept.games.contains(&game) {
            return;
        }
        self.said.clear();
        let (tx, rx) = channel();
        let (seen, stop) = (Arc::new([const { AtomicUsize::new(0) }; 2]), Arc::new(AtomicBool::new(false)));
        self.job = Some(Job { game, against, seen: seen.clone(), stop: stop.clone(), done: Mutex::new(rx) });
        crate::menu::spawn_match_thread(move || _ = tx.send(go_through(&record, &seen, &stop)));
    }

    /// The game was gone through: write down what was found.
    fn take_in(&mut self, job: Job, found: Result<Vec<Mistake>, String>) {
        self.kept = Kept::load();
        let stopped = job.stop.load(Ordering::Relaxed);
        let found = match found {
            Ok(found) => found,
            Err(why) => {
                eprintln!("mistakes: {why}");
                self.said = "That game can't be gone through: this version of the game plays it differently.".into();
                return;
            }
        };
        self.said = match found.len() {
            0 if stopped => String::new(),
            0 if job.seen[1].load(Ordering::Relaxed) == 0 => {
                format!("You hardly did anything in your game against {}.", job.against)
            }
            0 => format!("No big mistakes in your game against {}. Well played!", job.against),
            1 => format!("There is one choice in your game against {} to try again.", job.against),
            n => format!("There are {n} choices in your game against {} to try again.", job.against),
        };
        let mut new = Vec::new();
        if let Some(dir) = crate::storage::mistakes() {
            for (i, mistake) in found.iter().enumerate() {
                let file = format!("{}-{i}.json", job.game.split('.').next().unwrap_or("game"));
                match write(&dir, &file, mistake) {
                    Ok(()) => new.push(Entry {
                        file,
                        game: job.game.clone(),
                        against: job.against.clone(),
                        turn: mistake.state.turn_number,
                        cost: mistake.cost(),
                        solved: false,
                    }),
                    Err(e) => eprintln!("mistakes: {file}: {e}"),
                }
            }
        }
        if !stopped {
            self.kept.games.insert(0, job.game.clone());
        }
        self.kept.all.retain(|one| one.game != job.game);
        self.kept.all.splice(0..0, new);
        self.kept.save();
    }

    fn solve(&mut self, file: &str) {
        self.kept = Kept::load();
        self.kept.all.iter_mut().filter(|one| one.file == file).for_each(|one| one.solved = true);
        self.kept.save();
    }
}

fn follow_job(mut mistakes: ResMut<Mistakes>) {
    let Some(job) = &mistakes.bypass_change_detection().job else { return };
    let found = match job.done.lock().map_or(Err(TryRecvError::Disconnected), |done| done.try_recv()) {
        Err(TryRecvError::Empty) => return,
        Err(TryRecvError::Disconnected) => Err("it stopped halfway".into()),
        Ok(found) => found,
    };
    if let Some(job) = mistakes.job.take() {
        mistakes.take_in(job, found);
    }
}

/// Go through the game that this record in the games' folder is of.
#[derive(Component)]
pub(crate) struct LookOverButton {
    pub(crate) record: PathBuf,
    pub(crate) against: String,
}

/// The record of the match on the table, if it can be gone through.
pub(crate) fn of_this_match(cv: &ClientView, snapshot: Option<&LatestSnapshot>) -> Option<LookOverButton> {
    if cv.players.len() != 2 {
        return None;
    }
    let against = cv.players.iter().find(|p| p.seat != cv.your_seat)?.name.clone();
    Some(LookOverButton { record: crate::replay::seen::record(snapshot)?, against })
}

fn press_look_over(
    buttons: Query<(&Interaction, &LookOverButton), Changed<Interaction>>,
    mut mistakes: ResMut<Mistakes>,
    mut history: ResMut<crate::systems::match_history::HistoryOpen>,
    mut next: ResMut<NextState<AppState>>,
) {
    if let Some((_, one)) = buttons.iter().find(|(i, _)| **i == Interaction::Pressed) {
        mistakes.look_over(one.record.clone(), one.against.clone());
        history.0 = false;
        next.set(AppState::Mistakes);
    }
}

// ── Trying one again ─────────────────────────────────────────────────────────

/// What was tried, in words, and what it is worth.
type Tried = (String, Verdict);

/// One of them being tried again.
pub(crate) struct Trial {
    file: String,
    pub(crate) mistake: Arc<Mistake>,
    against: String,
    judging: Option<Mutex<Receiver<Option<Tried>>>>,
    tried: Option<Tried>,
    /// They gave up on it.
    pub(crate) told: bool,
    /// The next one to try: its file.
    pub(crate) next: Option<String>,
}

/// The one that `file` has, to be tried from the board it was on.
pub(crate) fn begin(file: &str) -> Option<Trial> {
    let mistake = Arc::new(read(file)?);
    let against = mistake.state.players[1 - mistake.seat].name.clone();
    let next = Kept::load().next(Some(file)).map(|one| one.file.clone());
    Some(Trial { file: file.into(), mistake, against, judging: None, tried: None, told: false, next })
}

fn percent(chance: f32) -> String {
    format!("{} %", (chance * 100.0).round())
}

impl Trial {
    pub(crate) fn title(&self) -> String {
        format!("Turn {} against {}", self.mistake.state.turn_number, self.against)
    }

    pub(crate) fn asks(&self) -> String {
        if self.judging.is_some() {
            return "Let me see how that goes…".into();
        }
        format!("What you did here cost you about {} of your chances. What would have been better?", percent(self.mistake.cost()))
    }

    pub(crate) fn is_judging(&self) -> bool {
        self.judging.is_some()
    }

    /// How far it is, for the banner to follow.
    pub(crate) fn phase(&self) -> u8 {
        u8::from(self.judging.is_some()) + 2 * u8::from(self.told)
    }

    /// The last thing that was done was taken back.
    pub(crate) fn again(&mut self) {
        (self.judging, self.tried, self.told) = (None, None, false);
    }

    /// Whether they found it, and what to say about it.
    pub(crate) fn verdict(&self) -> (bool, String, String) {
        let [had, best] = self.mistake.chances;
        let answer = format!("The computer would {}, which wins about {}.", self.mistake.say(&self.mistake.better), percent(best));
        let game = format!("In the game you chose to {}, which wins about {}.", self.mistake.say(&self.mistake.did), percent(had));
        match &self.tried {
            Some((what, verdict)) if verdict.good => {
                (true, format!("Solved: to {what} wins about {}.", percent(verdict.chance)), game)
            }
            Some((what, verdict)) => {
                let line = format!("Not quite: to {what} wins about {}, and there is something better.", percent(verdict.chance));
                let same = *what == self.mistake.say(&self.mistake.did);
                (false, line, if self.told { answer } else if same { "That is what you did in the game.".into() } else { game })
            }
            None => (false, answer, game),
        }
    }
}

/// The first thing that is done on the board is what is judged. Something that can't be
/// done there is no try.
fn judge(outbox: Option<Res<NetOutbox>>, mut run: ResMut<PuzzleRun>, mut mistakes: ResMut<Mistakes>) {
    let Some(puzzle) = run.bypass_change_detection().active.as_mut().filter(|p| p.result.is_none()) else { return };
    let Some(trial) = puzzle.trial_mut() else { return };
    if let Some(judging) = &trial.judging {
        let tried = match judging.lock().map_or(Err(TryRecvError::Disconnected), |tried| tried.try_recv()) {
            Err(TryRecvError::Empty) => return,
            tried => tried.ok().flatten(),
        };
        (trial.judging, trial.tried) = (None, tried);
        if let Some((_, verdict)) = &trial.tried {
            if verdict.good {
                mistakes.solve(&trial.file);
            }
            puzzle.result = Some(Vec::new());
        }
        run.set_changed();
        return;
    }
    let sent: Vec<GameAction> = outbox.map(|outbox| outbox.heard()).unwrap_or_default();
    let Some(tried) = sent.into_iter().find(|action| trial.mistake.is_a_try(action)) else { return };
    let (tx, rx) = channel();
    let mistake = trial.mistake.clone();
    trial.judging = Some(Mutex::new(rx));
    run.set_changed();
    crate::menu::spawn_match_thread(move || {
        let reader = crate::menu::reader(crabomination::fra_mode::is_fra_game(&mistake.state));
        let verdict = mistake.judge(&reader, &tried);
        let _ = tx.send(verdict.map(|verdict| (mistake.say(&tried), verdict)));
    });
}

// ── The page ─────────────────────────────────────────────────────────────────

/// To this page, from the puzzles.
#[derive(Component)]
pub(crate) struct MistakesButton;

#[derive(Component)]
struct Page;

/// How far the job is, in words and as a bar.
#[derive(Component)]
enum Progress {
    Says,
    Bar,
}

#[derive(Component, Clone, PartialEq, Debug)]
enum Act {
    Try(String),
    /// All of one game.
    Forget(String),
    Stop,
    ToMenu,
}

pub(crate) struct MistakesPlugin;

impl Plugin for MistakesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Mistakes>()
            .add_systems(OnEnter(AppState::Mistakes), |mut mistakes: ResMut<Mistakes>| mistakes.kept = Kept::load())
            .add_systems(OnExit(AppState::Mistakes), leave)
            .add_systems(
                Update,
                (follow_job, (press, draw, draw_progress).chain().run_if(in_state(AppState::Mistakes))).chain(),
            )
            .add_systems(Update, open.run_if(in_state(AppState::Menu)))
            .add_systems(Update, press_look_over.run_if(|s: Res<State<AppState>>| matches!(s.get(), AppState::Menu | AppState::InGame)))
            .add_systems(Update, judge.before(crate::systems::puzzles::track_puzzle).run_if(in_state(AppState::InGame)));
    }
}

fn open(buttons: Query<&Interaction, (Changed<Interaction>, With<MistakesButton>)>, mut next: ResMut<NextState<AppState>>) {
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        next.set(AppState::Mistakes);
    }
}

fn leave(mut commands: Commands, pages: Query<Entity, With<Page>>, mut mistakes: ResMut<Mistakes>) {
    pages.iter().for_each(|page| commands.entity(page).despawn());
    mistakes.said.clear();
}

fn press(
    pressed: Query<(&Interaction, &Act), Changed<Interaction>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut mistakes: ResMut<Mistakes>,
    mut pending: ResMut<PendingNetMode>,
    mut next: ResMut<NextState<AppState>>,
) {
    let act = pressed.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, act)| act.clone());
    let Some(act) = act.or_else(|| keys.just_pressed(KeyCode::Escape).then_some(Act::ToMenu)) else { return };
    match act {
        Act::Try(file) => {
            pending.0 = Some((NetMode::Mistake(file), MatchFormat::default()));
            next.set(AppState::InGame);
        }
        Act::Forget(game) => {
            let (gone, kept) = Kept::load().all.into_iter().partition(|one: &Entry| one.game == game);
            for one in Vec::<Entry>::into_iter(gone) {
                remove_file(&one.file);
            }
            mistakes.kept.all = kept;
            mistakes.kept.save();
        }
        Act::Stop => {
            if let Some(job) = &mistakes.job {
                job.stop.store(true, Ordering::Relaxed);
            }
        }
        // What is gone through goes on.
        Act::ToMenu => next.set(AppState::Menu),
    }
}

const WIDTH: f32 = 640.0;

fn draw(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    mistakes: Res<Mistakes>,
    pages: Query<Entity, With<Page>>,
) {
    if !mistakes.is_changed() && !pages.is_empty() {
        return;
    }
    pages.iter().for_each(|page| commands.entity(page).despawn());
    let f = &*fonts;
    let root = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        align_items: AlignItems::Center,
        padding: UiRect::all(Val::Px(20.0)),
        overflow: Overflow::scroll_y(),
        ..column(14.0)
    };
    let root = commands.spawn((root, BackgroundColor(theme::panel_bg()), bevy::ui_widgets::ScrollArea, Page)).id();
    commands.entity(root).with_children(|p| {
        p.spawn(Node { margin: UiRect::top(Val::Auto), ..default() });
        p.spawn(heading(f, "Your Mistakes", 28.0));
        let about = "After a game against a bot, the computer goes through what you did and plays on from there many times, and from \
                     what it would have done. The choices that cost you most are here to be tried again.";
        p.spawn((body(f, about), TextLayout::justify(Justify::Center), Node { max_width: Val::Px(WIDTH), ..default() }));
        if let Some(job) = &mistakes.job {
            p.spawn(Node { width: Val::Px(WIDTH), ..column(8.0) }).with_children(|c| {
                c.spawn((text(f, going(job), 15.0, theme::TEXT_PRIMARY), Progress::Says));
                let bar = |width| Node { width, height: Val::Px(6.0), border_radius: BorderRadius::all(Val::Px(3.0)), ..default() };
                c.spawn((bar(Val::Percent(100.0)), BackgroundColor(theme::FIELD_BG)))
                    .with_child((bar(Val::ZERO), BackgroundColor(theme::ACCENT_GOLD), Progress::Bar));
                button(c, f, "Stop", Look::Quiet, Act::Stop);
            });
        }
        if !mistakes.said.is_empty() {
            p.spawn(text(f, mistakes.said.clone(), 16.0, theme::ACCENT_GOLD));
        }
        for game in mistakes.kept.all.chunk_by(|a, b| a.game == b.game) {
            panel(p, f, "", |p| {
                p.spawn(Node { width: Val::Px(WIDTH), justify_content: JustifyContent::SpaceBetween, ..row(10.0) }).with_children(|r| {
                    r.spawn(text(f, format!("Against {}", game[0].against), 17.0, theme::TEXT_PRIMARY));
                    button(r, f, "Remove", Look::Faint, Act::Forget(game[0].game.clone()));
                });
                for one in game {
                    p.spawn(row(10.0)).with_children(|r| {
                        let line = format!("Turn {}: this cost you about {} of your chances.", one.turn, percent(one.cost));
                        r.spawn((body(f, line), Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }));
                        if one.solved {
                            tag(r, f, "Solved", theme::accent_green());
                        }
                        let look = if one.solved { Look::Plain } else { Look::Primary };
                        button(r, f, if one.solved { "Try Again" } else { "Try It" }, look, Act::Try(one.file.clone()));
                    });
                }
            });
        }
        if mistakes.kept.all.is_empty() && mistakes.job.is_none() && mistakes.said.is_empty() {
            p.spawn(note(f, "There are none yet. Press Find Your Mistakes at the end of a game, or beside one in your History."));
        }
        button(p, f, "Back to Menu", Look::Quiet, Act::ToMenu);
        p.spawn(Node { margin: UiRect::bottom(Val::Auto), ..default() });
    });
}

fn going(job: &Job) -> String {
    let [now, of] = [0, 1].map(|i| job.seen[i].load(Ordering::Relaxed));
    match of {
        0 => format!("Reading your game against {}…", job.against),
        _ => format!("Going through your game against {}: {now} of {of} choices", job.against),
    }
}

fn draw_progress(mistakes: Res<Mistakes>, mut parts: Query<(&Progress, Option<&mut Text>, &mut Node)>) {
    let Some(job) = &mistakes.job else { return };
    let [now, of] = [0, 1].map(|i| job.seen[i].load(Ordering::Relaxed) as f32);
    for (part, says, mut node) in &mut parts {
        match (part, says) {
            (Progress::Says, Some(mut says)) => crate::ui_kit::set_text(&mut says, going(job)),
            (Progress::Bar, _) => {
                let width = Val::Percent(100.0 * now / of.max(1.0));
                if node.width != width {
                    node.width = width;
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::board::Board;

    fn a_mistake() -> Mistake {
        let board = "You: 2 life\n1 Mountain\nHand\n1 Lightning Bolt\nOpponent: 3 life\n1 Craw Wurm";
        let mut state = Board::read(board).unwrap().deal().unwrap();
        state.players[1].name = "Old Tobias".into();
        let bolt = state.players[0].hand[0].id;
        let better = GameAction::CastSpell {
            card_id: bolt,
            target: Some(crabomination::game::Target::Player(1)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        Mistake { state: Box::new(state), seat: 0, did: GameAction::PassPriority, better, chances: [0.2, 1.0] }
    }

    fn a_job(game: &str) -> Job {
        let (_, done) = channel();
        let seen = Arc::new([12, 40].map(AtomicUsize::new));
        Job { game: game.into(), against: "Old Tobias".into(), seen, stop: Default::default(), done: Mutex::new(done) }
    }

    /// The page has what was found, by game, and how far it is with the next one.
    #[test]
    fn the_page_is_drawn() {
        let mut app = App::new();
        app.edit_schedule(Update, |s| _ = s.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new()));
        let mut mistakes = Mistakes::default();
        mistakes.take_in(a_job("game-1.jsonl"), Ok(vec![a_mistake(), a_mistake()]));
        mistakes.kept.all[0].solved = true;
        mistakes.job = Some(a_job("game-2.jsonl"));
        app.init_resource::<UiFonts>().insert_resource(mistakes).add_systems(Update, (draw, draw_progress).chain());
        app.update();
        app.update();
        let texts: Vec<String> = app.world_mut().query::<&Text>().iter(app.world()).map(|text| text.0.clone()).collect();
        for what in [
            "Against Old Tobias",
            "Turn 1: this cost you about 80 % of your chances.",
            "Solved",
            "Try It",
            "Going through your game against Old Tobias: 12 of 40 choices",
        ] {
            assert!(texts.iter().any(|text| text == what), "{what}: {texts:?}");
        }
    }

    /// What was found is listed, tried, solved and passed over by the next one, and
    /// the oldest make room.
    #[test]
    fn mistakes_are_kept_to_be_tried_again() {
        let mut mistakes = Mistakes::default();
        mistakes.take_in(a_job("game-1.jsonl"), Ok(vec![a_mistake(), a_mistake()]));
        mistakes.take_in(a_job("game-2.jsonl"), Ok(vec![]));
        assert_eq!(mistakes.said, "No big mistakes in your game against Old Tobias. Well played!");
        assert_eq!((mistakes.kept.all.len(), mistakes.kept.games.len()), (2, 2));
        let [first, second] = [0, 1].map(|at: usize| mistakes.kept.all[at].file.clone());
        let mut trial = begin(&first).unwrap();
        assert_eq!(trial.title(), "Turn 1 against Old Tobias");
        assert!(trial.asks().contains("80 %"));
        trial.told = true;
        assert!(trial.verdict().1.contains("cast Lightning Bolt on Old Tobias"));
        trial.tried = Some(("cast Lightning Bolt on Old Tobias".into(), Verdict { chance: 1.0, good: true }));
        assert!(trial.verdict().0);
        assert_eq!(trial.next, Some(second.clone()));
        mistakes.solve(&first);
        assert_eq!(begin(&second).unwrap().next, None);
        assert!(Kept::load().all[0].solved);

        for game in 3..3 + KEPT {
            mistakes.take_in(a_job(&format!("game-{game}.jsonl")), Ok(vec![a_mistake()]));
        }
        assert_eq!(mistakes.kept.all.len(), KEPT);
        assert!(begin(&first).is_none(), "its board is gone too");
        mistakes.look_over("game-3.jsonl".into(), String::new());
        assert!(mistakes.job.is_none(), "it was gone through");
    }

    /// The first thing done on the board is judged, a land tapped for it aside, and
    /// what can't be done isn't a try.
    #[test]
    fn a_try_is_judged() {
        let mut app = App::new();
        app.edit_schedule(Update, |s| _ = s.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new()));
        let mut mistakes = Mistakes::default();
        mistakes.take_in(a_job("game-1.jsonl"), Ok(vec![a_mistake()]));
        let file = mistakes.kept.all[0].file.clone();
        let trial = begin(&file).unwrap();
        let mistake = trial.mistake.clone();
        let run = crate::systems::puzzles::ActivePuzzle::of_mistake(trial);
        let (tx, _rx) = std::sync::mpsc::channel();
        let outbox = NetOutbox::new(tx);
        outbox.listen();
        let mountain = mistake.state.battlefield[0].id;
        outbox.submit(GameAction::ActivateAbility {
            card_id: mountain,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        });
        outbox.submit(GameAction::PlayLand(mountain));
        app.insert_resource(outbox).insert_resource(mistakes).insert_resource(PuzzleRun { active: Some(run) }).add_systems(Update, judge);
        let wait = |app: &mut App| {
            for _ in 0..600 {
                app.update();
                let puzzle = app.world().resource::<PuzzleRun>().active.as_ref().unwrap();
                if puzzle.trial().unwrap().judging.is_none() {
                    return puzzle.result.is_some();
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            panic!("it was never judged");
        };
        app.update();
        assert!(!wait(&mut app), "a land that is on the table can't be played");
        app.world().resource::<NetOutbox>().submit(mistake.better.clone());
        app.update();
        assert!(wait(&mut app));
        assert!(app.world().resource::<PuzzleRun>().active.as_ref().unwrap().trial().unwrap().verdict().0);
        assert!(Kept::load().all[0].solved);
    }
}
