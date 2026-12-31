//! The Daily Draft's page ([`AppState::Daily`]): the day's set, which is the same
//! for everyone, as the packs are (`crabomination::daily`), and how the ones whose
//! codes are here did with them, next to each other. A code is all there is to
//! compare by: ours to copy, and the friends' to paste.
//!
//! The draft is one against bots like any other (`crate::runs`). Once it is over the
//! menu forgets it, and its code stays.

use std::hash::{DefaultHasher, Hash, Hasher};

use bevy::clipboard::{Clipboard, ClipboardRead};
use bevy::prelude::*;
use crabomination::cube::{CardFactory, card_def};
use crabomination::daily::{self, Drafted, Met, OPPONENTS, PICKS, Report};
use crabomination::draft::PACK_SIZE;
use serde::{Deserialize, Serialize};

use crate::deck_tile::colors_of;
use crate::mana_text::mana_text;
use crate::menu::{AppState, MatchFormat, MenuFields, PendingDraft};
use crate::runs::{Outcome, Run, Runs, Source};
use crate::systems::draft::{Plan, SavedDraft};
use crate::systems::match_history::now_secs;
use crate::systems::ui_card_hover::UiCardHover;
use crate::theme::{self, UiFonts};
use crate::ui_button::{Button, Interaction};
use crate::ui_kit::{Look, body, button, column, count, heading, note, panel, row, tag, text};

/// Where the codes are kept (`crate::storage`).
const KEY: &str = "daily";
/// How many are. A code has a hundred letters.
const KEPT: usize = 400;

pub(crate) fn today() -> u32 {
    (now_secs() / (24 * 60 * 60)) as u32
}

/// A code that is kept.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
struct Code {
    day: u32,
    code: String,
    /// For ours: what of our deck and our games it is of.
    #[serde(default)]
    ours: Option<u64>,
}

fn load() -> Vec<Code> {
    crate::storage::load_json(KEY).unwrap_or_default()
}

/// The oldest go first.
fn save(mut codes: Vec<Code>) {
    codes.sort_by_key(|code| std::cmp::Reverse(code.day));
    codes.truncate(KEPT);
    if let Ok(json) = serde_json::to_string(&codes) {
        crate::storage::save(KEY, &json);
    }
}

/// The draft of a day that `run` is, once its deck is built.
fn draft_of(run: &Run) -> Option<(u32, &SavedDraft)> {
    match &run.from {
        Source::Draft(draft) if run.is_on() => Some((draft.daily?, draft)),
        _ => None,
    }
}

/// Write down how our own drafts of a day stand, whoever we are.
pub(crate) fn note_ours(runs: &Runs, name: &str) {
    let mut codes = None;
    for run in runs.all() {
        let Some((day, draft)) = draft_of(run) else { continue };
        let mut print = DefaultHasher::new();
        (&run.deck, run.outcomes().collect::<Vec<_>>(), name).hash(&mut print);
        let print = Some(print.finish());
        let codes: &mut Vec<Code> = codes.get_or_insert_with(load);
        if codes.iter().any(|code| code.day == day && code.ours == print) {
            continue;
        }
        let Some(code) = report(day, draft, run, name).and_then(|report| report.code()) else { continue };
        codes.retain(|code| code.day != day || code.ours.is_none());
        codes.push(Code { day, code, ours: print });
        save(codes.clone());
    }
}

fn report(day: u32, draft: &SavedDraft, run: &Run, name: &str) -> Option<Report> {
    let picks = draft.looks.iter().map(|look| look.took.first().copied()).collect::<Option<Vec<_>>>()?;
    let deck = crabomination::decklist::parse_decklist(&run.deck).main;
    let mut record = [Met::NotYet; OPPONENTS];
    for (met, outcome) in record.iter_mut().zip(run.outcomes()) {
        *met = match outcome {
            None => Met::NotYet,
            Some(Outcome::Won) => Met::Won,
            Some(Outcome::Lost) => Met::Lost,
            Some(Outcome::Drawn) => Met::Drawn,
        };
    }
    Report::of(day, if name.trim().is_empty() { "Player" } else { name }, picks, &deck, record)
}

/// Someone who has drafted the day's packs.
struct Player {
    report: Report,
    drafted: Drafted,
    code: String,
    ours: bool,
}

impl Player {
    fn read(code: &Code) -> Option<Player> {
        let report = Report::read(&code.code).ok()?;
        let drafted = report.draft_again()?;
        Some(Player { report, drafted, code: code.code.clone(), ours: code.ours.is_some() })
    }

    /// "5–2", and how many there are to play.
    fn record(&self) -> String {
        let [won, lost, drawn, left] = [Met::Won, Met::Lost, Met::Drawn, Met::NotYet].map(|met| self.report.times(met));
        let draws = if drawn == 0 { String::new() } else { format!("–{drawn}") };
        let left = if left == 0 { String::new() } else { format!(", {left} to play") };
        format!("{won}–{lost}{draws}{left}")
    }

    /// The first cards they took of each round's packs, which everyone had in
    /// front of them.
    fn first_picks(&self) -> impl Iterator<Item = &'static str> {
        self.drafted.picks.iter().step_by(PACK_SIZE).map(|card| card_def(*card).name)
    }

    /// The cards of their deck, and what lands it has besides.
    fn deck(&self) -> (Vec<&'static str>, String) {
        let deck = self.report.deck(&self.drafted);
        let basic = |card: &CardFactory| card_def(*card).is_basic();
        let mut spells: Vec<CardFactory> = deck.iter().copied().filter(|card| !basic(card)).collect();
        spells.sort_by_key(|card| {
            let def = card_def(*card);
            (def.is_land(), def.cost.cmc(), def.name)
        });
        let mut lands: Vec<(usize, &str)> = Vec::new();
        for name in deck.iter().filter(|card| basic(card)).map(|card| card_def(*card).name) {
            match lands.iter_mut().find(|(_, land)| *land == name) {
                Some((n, _)) => *n += 1,
                None => lands.push((1, name)),
            }
        }
        let lands: Vec<String> = lands.into_iter().map(|(n, name)| format!("{n} {name}")).collect();
        (spells.into_iter().map(|card| card_def(card).name).collect(), lands.join(", "))
    }
}

#[derive(Resource, Default)]
struct Page {
    day: u32,
    players: Vec<Player>,
    /// Whose deck is shown.
    deck: Option<usize>,
    said: String,
}

impl Page {
    /// Show `day`, with ours first and the others by how they did.
    fn turn_to(&mut self, day: u32) {
        *self = Page { day, players: load().iter().filter(|code| code.day == day).filter_map(Player::read).collect(), ..default() };
        self.players.sort_by_key(|one| (!one.ours, std::cmp::Reverse(one.report.times(Met::Won)), one.report.name.to_lowercase()));
    }

    /// Someone gave us `text`: turn to the day of the code in it, and say whose it is.
    fn take_in(&mut self, text: &str) {
        let report = match Report::read(text) {
            Ok(report) => report,
            Err(why) => {
                self.said = format!("Can't read it: {why}.");
                return;
            }
        };
        let Some(code) = report.code() else { return };
        let mut codes = load();
        if codes.iter().any(|one| one.day == report.day && one.ours.is_some() && one.code == code) {
            self.said = "That is your own.".into();
            return;
        }
        // A friend who has played on has another code.
        let theirs = |one: &Code| one.day == report.day && one.ours.is_none() && Report::read(&one.code).is_ok_and(|r| r.name == report.name);
        codes.retain(|one| !theirs(one));
        codes.push(Code { day: report.day, code, ours: None });
        save(codes);
        self.turn_to(report.day);
        self.said = format!("Here is {}'s draft of {}.", report.name, daily::date(report.day));
    }
}

/// To this page, from the menu or a run's.
#[derive(Component)]
pub(crate) struct DailyButton;

#[derive(Component)]
struct Root;

#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Act {
    Start,
    /// Go on with the draft or the matches.
    GoOn(u64),
    Turn(u32),
    Copy,
    Paste,
    Deck(usize),
    Forget(usize),
    ToMenu,
}

pub(crate) struct DailyPlugin;

impl Plugin for DailyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Page>()
            .add_systems(OnEnter(AppState::Daily), enter)
            .add_systems(OnExit(AppState::Daily), leave)
            .add_systems(Update, (press, paste, draw).chain().run_if(in_state(AppState::Daily)))
            .add_systems(Update, open.run_if(|s: Res<State<AppState>>| matches!(s.get(), AppState::Menu | AppState::Run)));
    }
}

fn open(buttons: Query<&Interaction, (Changed<Interaction>, With<DailyButton>)>, mut next: ResMut<NextState<AppState>>) {
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        next.set(AppState::Daily);
    }
}

/// From a run's page, to its day.
fn enter(mut page: ResMut<Page>, mut runs: ResMut<Runs>, fields: Res<MenuFields>) {
    let day = runs.opened().and_then(draft_of).map(|(day, _)| day);
    runs.read();
    note_ours(&runs, &fields.player_name);
    page.turn_to(day.unwrap_or_else(today));
}

fn leave(mut commands: Commands, roots: Query<Entity, With<Root>>) {
    roots.iter().for_each(|root| commands.entity(root).despawn());
}

#[allow(clippy::too_many_arguments)]
fn press(
    pressed: Query<(&Interaction, &Act), Changed<Interaction>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut page: ResMut<Page>,
    mut runs: ResMut<Runs>,
    mut draft: ResMut<PendingDraft>,
    mut clipboard: ResMut<Clipboard>,
    mut next: ResMut<NextState<AppState>>,
    mut commands: Commands,
) {
    let act = pressed.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, act)| *act);
    let Some(act) = act.or_else(|| keys.just_pressed(KeyCode::Escape).then_some(Act::ToMenu)) else { return };
    match act {
        Act::Start => {
            draft.0 = plan(page.day);
            next.set(AppState::Drafting);
        }
        Act::GoOn(id) => {
            next.set(if runs.get(id).is_some_and(Run::is_on) { AppState::Run } else { AppState::Drafting });
            runs.open(Some(id));
        }
        Act::Turn(day) => page.turn_to(day),
        Act::Copy => {
            let Some(ours) = page.players.iter().find(|one| one.ours) else { return };
            let set = daily::set_of(page.day).title();
            let text = format!("Daily Draft of {} ({set}), {}: {}", daily::date(page.day), ours.record(), ours.code);
            page.said = match clipboard.set_text(text) {
                Ok(()) => "Copied. Send it to a friend, who pastes it here.".into(),
                Err(_) => "Can't reach the clipboard.".into(),
            };
        }
        Act::Paste => commands.insert_resource(Pasting(clipboard.fetch_text())),
        Act::Deck(at) => page.deck = Some(at).filter(|_| page.deck != Some(at)),
        Act::Forget(at) => {
            let gone = page.players[at].code.clone();
            save(load().into_iter().filter(|one| one.code != gone).collect());
            let day = page.day;
            page.turn_to(day);
        }
        Act::ToMenu => next.set(AppState::Menu),
    }
}

/// That day's draft.
fn plan(day: u32) -> Plan {
    Plan { set: daily::set_of(day), daily: Some(day), ..Plan::of(MatchFormat::Sealed) }
}

/// A browser hands the clipboard over some frames later.
#[derive(Resource)]
struct Pasting(ClipboardRead);

fn paste(mut commands: Commands, pasting: Option<ResMut<Pasting>>, mut page: ResMut<Page>) {
    let Some(read) = pasting.and_then(|mut read| read.0.poll_result()) else { return };
    commands.remove_resource::<Pasting>();
    match read {
        Ok(text) if !text.trim().is_empty() => page.take_in(&text),
        _ => page.said = "The clipboard has no text. Copy a friend's code first.".into(),
    }
}

/// What to do about the day's draft, and what it says of it.
fn begin(run: Option<&Run>, played: Option<&Player>) -> (String, Option<(&'static str, Act)>) {
    match (run, played) {
        (Some(run), Some(ours)) if run.is_on() => {
            let label = if run.outcomes().any(|one| one.is_none()) { "Go On Playing" } else { "See Your Matches" };
            (format!("You are {}.", ours.record()), Some((label, Act::GoOn(run.id))))
        }
        (Some(run), _) if run.is_on() => ("Your deck is ready.".into(), Some(("Go On Playing", Act::GoOn(run.id)))),
        (Some(run), _) => ("You have begun to draft.".into(), Some(("Go On Drafting", Act::GoOn(run.id)))),
        (None, Some(ours)) => (format!("You went {}.", ours.record()), None),
        (None, None) => {
            (format!("Pick {PICKS} cards, build a deck, and play the {OPPONENTS} bots that drafted with you."), Some(("Start the Draft", Act::Start)))
        }
    }
}

const CARD_W: f32 = 66.0;
const DECK_W: f32 = 96.0;

fn draw(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    assets: Res<AssetServer>,
    page: Res<Page>,
    runs: Res<Runs>,
    roots: Query<Entity, With<Root>>,
) {
    if !page.is_changed() && !runs.is_changed() && !roots.is_empty() {
        return;
    }
    leave(commands.reborrow(), roots);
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
    let root = commands.spawn((root, BackgroundColor(theme::panel_bg()), bevy::ui_widgets::ScrollArea, Root)).id();
    let (day, today) = (page.day, today());
    let run = runs.all().iter().find(|run| matches!(&run.from, Source::Draft(draft) if draft.daily == Some(day)));
    let ours = page.players.iter().find(|one| one.ours);
    commands.entity(root).with_children(|p| {
        p.spawn(Node { margin: UiRect::top(Val::Auto), ..default() });
        p.spawn(heading(f, "Daily Draft", 28.0));
        p.spawn(row(14.0)).with_children(|r| {
            button(r, f, "Day Before", Look::Quiet, Act::Turn(day - 1));
            let when = if day == today { format!("Today, {}", daily::date(day)) } else { daily::date(day) };
            r.spawn(text(f, when, 18.0, theme::TEXT_PRIMARY));
            if day < today {
                button(r, f, "Day After", Look::Quiet, Act::Turn(day + 1));
            }
        });
        let set = daily::set_of(day).title();
        p.spawn(text(f, set, 22.0, theme::ACCENT_GOLD));
        p.spawn(note(f, "Another set each day, and the same packs for everyone who drafts it."));
        let (line, go) = begin(run, ours);
        p.spawn(body(f, line));
        p.spawn(row(12.0)).with_children(|r| {
            if let Some((label, act)) = go {
                button(r, f, label, Look::Main, act);
            }
            if ours.is_some() {
                button(r, f, "Copy Your Code", Look::Primary, Act::Copy);
            }
            button(r, f, "Paste a Friend's Code", Look::Plain, Act::Paste);
            button(r, f, "Back to Menu", Look::Quiet, Act::ToMenu);
        });
        if !page.said.is_empty() {
            p.spawn(text(f, page.said.clone(), 14.0, theme::ACCENT_ORANGE));
        }
        if page.players.is_empty() {
            p.spawn(note(f, "Once your deck is built you get a code. With a friend's, you see here how both of you drafted the same packs."));
        } else {
            panel(p, f, "", |p| {
                for (at, player) in page.players.iter().enumerate() {
                    player_row(p, f, &assets, at, player, page.deck == Some(at));
                }
            });
        }
        p.spawn(Node { margin: UiRect::bottom(Val::Auto), ..default() });
    });
}

fn player_row(p: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, at: usize, player: &Player, open: bool) {
    let deck = player.report.deck(&player.drafted);
    p.spawn(row(18.0)).with_children(|r| {
        r.spawn(Node { width: Val::Px(210.0), ..column(4.0) }).with_children(|c| {
            c.spawn(row(8.0)).with_children(|r| {
                r.spawn(text(f, player.report.name.clone(), 17.0, theme::TEXT_PRIMARY));
                if player.ours {
                    tag(r, f, "You", theme::chip_resource());
                }
            });
            c.spawn(body(f, player.record()));
            let colors: String = colors_of(&[], &deck).iter().map(|c| format!("{{{}}}", c.short_name())).collect();
            c.spawn(mana_text(colors, 15.0, theme::TEXT_PRIMARY));
        });
        for (round, name) in player.first_picks().enumerate() {
            r.spawn(Node { align_items: AlignItems::Center, ..column(3.0) }).with_children(|c| {
                card(c, assets, name, CARD_W);
                c.spawn(note(f, format!("Pack {}", round + 1)));
            });
        }
        r.spawn(column(6.0)).with_children(|c| {
            button(c, f, if open { "Hide the Deck" } else { "Show the Deck" }, Look::Plain, Act::Deck(at));
            if !player.ours {
                button(c, f, "Remove", Look::Quiet, Act::Forget(at));
            }
        });
    });
    if open {
        let (cards, lands) = player.deck();
        p.spawn(note(f, format!("{} and {lands}", count(cards.len(), "card"))));
        let grid = Node {
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(6.0),
            row_gap: Val::Px(6.0),
            max_width: Val::Px(8.0 * (DECK_W + 6.0)),
            ..default()
        };
        p.spawn(grid).with_children(|grid| cards.iter().for_each(|name| card(grid, assets, name, DECK_W)));
    }
}

fn card(p: &mut ChildSpawnerCommands, assets: &AssetServer, name: &str, w: f32) {
    let node = Node {
        width: Val::Px(w),
        height: Val::Px(w * 88.0 / 63.0),
        border_radius: BorderRadius::all(Val::Percent(5.6)),
        flex_shrink: 0.0,
        ..default()
    };
    let image = ImageNode { image: assets.load(crate::scryfall::card_asset_path(name)), ..default() };
    p.spawn((Button, node, image, UiCardHover::card(name, None)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::systems::draft::DraftSession;
    use crabomination::draft::PickAction;

    /// A day's draft gives a code once its deck is built, which changes as its
    /// matches are played and stays when the draft is gone. A friend's comes next to
    /// it, once for each friend.
    #[test]
    fn a_day_is_drafted_and_compared() {
        let day = 20_800;
        let mut session = DraftSession::new(plan(day));
        (0..PICKS).for_each(|_| session.advance(PickAction::Take(0)));
        let mut runs = Runs::default();
        let mut run = Run::drafted(&plan(day), session.save());
        run.play_drafted(session.decklist_text(), default(), || (0..7).map(|_| default()).collect());
        let id = runs.begin(run);
        note_ours(&runs, "Ann");
        let mut page = Page::default();
        page.turn_to(day);
        assert_eq!((page.players.len(), page.players[0].record().as_str()), (1, "0–0, 7 to play"));
        let packs: Vec<&str> = page.players[0].first_picks().collect();
        assert_eq!(packs[0], card_def(daily::pod(day).pack(0)[0]).name);
        assert_eq!(packs.len(), 3);

        runs.change(id, |run| run.set_outcome(0, Outcome::Won));
        note_ours(&runs, "Ann");
        page.turn_to(day);
        assert_eq!((page.players.len(), page.players[0].record().as_str()), (1, "1–0, 6 to play"));
        assert!(matches!(begin(runs.get(id), Some(&page.players[0])).1, Some(("Go On Playing", _))));
        assert!(begin(None, Some(&page.players[0])).1.is_none(), "it is drafted once");

        let mut friend = page.players[0].report.clone();
        page.take_in(&friend.code().unwrap());
        assert_eq!(page.said, "That is your own.");
        friend.name = "Bob".into();
        for won in [2, 5] {
            friend.record = std::array::from_fn(|i| if i < won { Met::Won } else { Met::Lost });
            page.turn_to(day + 3);
            page.take_in(&format!("look: {}", friend.code().unwrap()));
        }
        let shown: Vec<_> = page.players.iter().map(|one| (one.report.name.as_str(), one.record())).collect();
        assert_eq!((page.day, shown), (day, vec![("Ann", "1–0, 6 to play".into()), ("Bob", "5–2".into())]));
        page.take_in("hello");
        assert_eq!(page.said, "Can't read it: there is no code in it.");
    }
}
