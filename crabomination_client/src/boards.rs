//! Setting up a board ([`AppState::Board`]): any cards on both sides, whose turn it is
//! and what there is to do, to be played from there (`NetMode::Board`). It is what a
//! puzzle of one's own is made with, and text is what it is sent as
//! (`crabomination::board`), copied here and pasted by whoever it is for.
//!
//! The cards found are on the left, the table is in the middle, and on the right is what
//! can be changed about the card that was chosen on it, or about the board.

use std::sync::Arc;

use bevy::clipboard::{Clipboard, ClipboardRead};
use bevy::prelude::*;
use crabomination::board::{Board, COUNTERS, Goal, Placed, Zone};
use crabomination::card::CounterType;
use crabomination::cube::card_def;
use crabomination::decklist;

use crate::menu::{AppState, MatchFormat, NetMode, PendingNetMode};
use crate::theme::{self, HoverTint, RADIUS_BUTTON, UiFonts};
use crate::ui_button::{Button, Interaction};
use crate::ui_kit::{
    FieldEntered, Look, Pick, TextField, body, button, card, choice, column, heading, note, pick, row, set_text, switch, text, text_field,
    with_node,
};

/// The one being set up, and those that were kept (`crate::storage`).
const KEY: &str = "board";
const SHELF_KEY: &str = "boards";
const KEPT: usize = 60;

/// A place on the board: whose, which zone, and which card there.
type At = (usize, Zone, usize);

const WHO: [&str; 2] = ["You", "Opponent"];
/// How many of the cards found are shown.
const FOUND: usize = 15;
/// How far back Undo goes.
const PAST: usize = 100;
/// As many cards of a library as are shown.
const TOP: usize = 11;

#[derive(Resource)]
pub(crate) struct Bench {
    board: Board,
    past: Vec<Board>,
    /// Where the cards found go.
    to: (usize, Zone),
    chosen: Option<At>,
    /// The next card pressed is the one that the chosen one is on.
    joining: bool,
    found: Vec<&'static str>,
    /// What was looked for, and whether the cards had been read by then.
    asked: Option<(String, bool)>,
    /// By their text.
    shelf: Vec<Board>,
    said: String,
}

impl Default for Bench {
    fn default() -> Self {
        Bench {
            board: Board::default(),
            past: Vec::new(),
            to: (0, Zone::Battlefield),
            chosen: None,
            joining: false,
            found: Vec::new(),
            asked: None,
            shelf: Vec::new(),
            said: String::new(),
        }
    }
}

impl Bench {
    /// To set up from what somebody else began: a moment of a game, with what isn't
    /// taken over from it.
    pub(crate) fn from(board: Board, left_out: &[String]) -> Bench {
        let said = match left_out {
            [] => "Here is the board from the game.".to_string(),
            some => format!("Here is the board from the game, without {}.", crate::ui_kit::all_of(&some.iter().map(String::as_str).collect::<Vec<_>>())),
        };
        Bench { board, said, ..default() }
    }

    fn read(&mut self) {
        let shelf: Vec<String> = crate::storage::load_json(SHELF_KEY).unwrap_or_default();
        self.shelf = shelf.iter().filter_map(|text| Board::read(text).ok()).collect();
        if self.board.is_empty()
            && let Some(board) = crate::storage::load(KEY).and_then(|text| Board::read(&text).ok())
        {
            self.board = board;
        }
    }

    fn keep(&self) {
        crate::storage::save(KEY, &self.board.text());
    }

    fn keep_shelf(&self) {
        let shelf: Vec<String> = self.shelf.iter().map(Board::text).collect();
        if let Ok(json) = serde_json::to_string(&shelf) {
            crate::storage::save(SHELF_KEY, &json);
        }
    }

    fn change(&mut self, change: impl FnOnce(&mut Board)) {
        let before = self.board.clone();
        change(&mut self.board);
        if self.board != before {
            self.past.push(before);
            if self.past.len() > PAST {
                self.past.remove(0);
            }
            self.keep();
        }
    }

    /// Go over to another board.
    fn turn_to(&mut self, board: Board) {
        self.change(|now| *now = board);
        (self.chosen, self.joining) = (None, false);
    }

    fn card(&self) -> Option<&Placed> {
        let (side, zone, at) = self.chosen?;
        self.board.sides[side].zone(zone).get(at)
    }

    /// Change the card that is chosen.
    fn change_card(&mut self, change: impl FnOnce(&mut Placed)) {
        let Some((side, zone, at)) = self.chosen else { return };
        self.change(|board| {
            if let Some(card) = board.sides[side].zone_mut(zone).get_mut(at) {
                change(card);
            }
        });
    }

    fn add(&mut self, name: &str) {
        let (side, zone) = self.to;
        let fits = decklist::find_card(name).is_some_and(|card| zone != Zone::Battlefield || card_def(card).is_permanent());
        if !fits {
            self.said = format!("{name} can't be on the battlefield. Press another place first.");
            return;
        }
        self.change(|board| board.sides[side].zone_mut(zone).push(Placed::new(name)));
        // What is changed next is most likely that one.
        self.chosen = Some((side, zone, self.board.sides[side].zone(zone).len() - 1));
    }

    /// A card on the table was pressed.
    fn choose(&mut self, at: At) {
        let (side, zone, i) = at;
        if std::mem::take(&mut self.joining) {
            if zone == Zone::Battlefield && self.chosen != Some(at) {
                self.change_card(|card| card.on = Some((side, i)));
            } else {
                self.said = "It can only be on another card on the battlefield.".into();
            }
            return;
        }
        self.chosen = (self.chosen != Some(at)).then_some(at);
        self.to = (side, zone);
    }

    fn save(&mut self) {
        if self.board.title.trim().is_empty() {
            self.said = "Give it a name first.".into();
            return;
        }
        let title = &self.board.title;
        self.shelf.retain(|one| one.title != *title);
        self.shelf.insert(0, self.board.clone());
        self.shelf.truncate(KEPT);
        self.said = format!("Saved as \"{title}\".");
        self.keep_shelf();
    }
}

/// To this page, from the puzzles.
#[derive(Component)]
pub(crate) struct BoardButton;

/// Back to this page, from the end of a game played from a board.
#[derive(Component)]
pub(crate) struct ToTheBoard;

#[derive(Component)]
struct Page;

/// What is drawn anew when something changes, so that the fields can stay.
#[derive(Component, Clone, Copy, PartialEq)]
enum Part {
    Found,
    Table,
    Options,
    Said,
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Field {
    Search,
    Title,
}

#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Act {
    Add(&'static str),
    To(usize, Zone),
    Choose(At),
    Life(usize, i32),
    Poison(usize, i32),
    Tapped,
    New,
    Counter(CounterType, i32),
    More,
    Remove,
    Done,
    Join,
    Loose,
    Goal(Goal),
    Theirs(bool),
    Play,
    Copy,
    Paste,
    Save,
    Open(usize),
    Forget(usize),
    /// Shuffled lands and spells in place of the library that is there.
    AnyLibrary(usize),
    Clear,
    Undo,
    Back,
}

pub(crate) struct BoardsPlugin;

impl Plugin for BoardsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Bench>()
            .add_systems(OnEnter(AppState::Board), enter)
            .add_systems(OnExit(AppState::Board), leave)
            .add_systems(
                Update,
                (press, typed.after(crate::ui_kit::TypingSet), paste, search, draw, draw_said).chain().run_if(in_state(AppState::Board)),
            )
            .add_systems(Update, open);
    }
}

type OpenButton = Or<(With<BoardButton>, With<ToTheBoard>)>;

fn open(buttons: Query<&Interaction, (Changed<Interaction>, OpenButton)>, mut next: ResMut<NextState<AppState>>) {
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        next.set(AppState::Board);
    }
}

const SIDE_W: f32 = 268.0;

fn enter(mut commands: Commands, fonts: Res<UiFonts>, mut bench: ResMut<Bench>) {
    bench.read();
    (bench.asked, bench.joining) = (None, false);
    let f = &*fonts;
    let root = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        padding: UiRect::all(Val::Px(12.0)),
        ..column(8.0)
    };
    commands.spawn((root, BackgroundColor(theme::panel_bg()), Page)).with_children(|p| {
        p.spawn(Node { flex_shrink: 0.0, ..row(10.0) }).with_children(|r| {
            r.spawn(heading(f, "Set Up a Board", 24.0));
            r.spawn((Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, Part::Said)).with_child(text(f, "", 14.0, theme::ACCENT_ORANGE));
            button(r, f, "Undo", Look::Quiet, Act::Undo);
            button(r, f, "Clear", Look::Quiet, Act::Clear);
            button(r, f, "Paste", Look::Plain, Act::Paste);
            button(r, f, "Copy", Look::Plain, Act::Copy);
            button(r, f, "Back", Look::Quiet, Act::Back);
            button(r, f, "Play", Look::Primary, Act::Play);
        });
        let columns = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::ZERO, column_gap: Val::Px(12.0), ..default() };
        let scrolls = |width| Node { width, min_height: Val::ZERO, overflow: Overflow::scroll_y(), ..column(8.0) };
        p.spawn(columns).with_children(|columns| {
            columns.spawn(Node { width: Val::Px(SIDE_W), flex_shrink: 0.0, min_height: Val::ZERO, ..column(8.0) }).with_children(|c| {
                c.spawn(Node { flex_shrink: 0.0, ..default() }).with_children(|r| {
                    let search = TextField { text: String::new(), hint: "Find a card", max: 60, accepts: |_| true };
                    text_field(r, f, search, Field::Search);
                });
                let found = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..scrolls(Val::Percent(100.0)) };
                c.spawn((found, Part::Found, bevy::ui_widgets::ScrollArea));
            });
            let table = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::ZERO, ..scrolls(Val::Auto) };
            columns.spawn((table, Part::Table, bevy::ui_widgets::ScrollArea));
            columns.spawn(Node { width: Val::Px(SIDE_W), flex_shrink: 0.0, min_height: Val::ZERO, ..column(8.0) }).with_children(|c| {
                c.spawn(Node { flex_shrink: 0.0, ..row(6.0) }).with_children(|r| {
                    let title = TextField { text: bench.board.title.clone(), hint: "What it is called", max: 60, accepts: |c| !c.is_control() };
                    text_field(r, f, title, Field::Title);
                    button(r, f, "Save", Look::Plain, Act::Save);
                });
                let options = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..scrolls(Val::Percent(100.0)) };
                c.spawn((options, Part::Options, bevy::ui_widgets::ScrollArea));
            });
        });
    });
}

fn leave(mut commands: Commands, pages: Query<Entity, With<Page>>) {
    pages.iter().for_each(|page| commands.entity(page).despawn());
}

#[allow(clippy::too_many_arguments)]
fn press(
    pressed: Query<(&Interaction, &Act), Changed<Interaction>>,
    mut entered: MessageReader<FieldEntered>,
    mut fields: Query<(&mut TextField, &Field)>,
    keys: Res<ButtonInput<KeyCode>>,
    focus: Res<crate::ui_kit::FieldFocus>,
    mut bench: ResMut<Bench>,
    mut pending: ResMut<PendingNetMode>,
    mut clipboard: ResMut<Clipboard>,
    mut puzzles: ResMut<crate::systems::puzzles::PuzzlesOpen>,
    mut next: ResMut<NextState<AppState>>,
    mut commands: Commands,
) {
    let mut act = pressed.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, act)| *act);
    // Enter in the search takes the first card found.
    if entered.read().any(|entered| fields.get(entered.0).is_ok_and(|(_, field)| *field == Field::Search)) {
        act = act.or(bench.found.first().map(|name| Act::Add(name)));
    }
    if act.is_none() && !focus.has_keys() {
        let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight]);
        act = match () {
            _ if keys.just_pressed(KeyCode::Escape) && bench.joining => Some(Act::Join),
            _ if keys.just_pressed(KeyCode::Escape) => Some(Act::Back),
            _ if keys.just_pressed(KeyCode::Delete) => Some(Act::Remove),
            _ if ctrl && keys.just_pressed(KeyCode::KeyZ) => Some(Act::Undo),
            _ => None,
        };
    }
    let Some(act) = act else { return };
    let bench = &mut *bench;
    bench.said.clear();
    match act {
        Act::Add(name) => bench.add(name),
        Act::To(side, zone) => (bench.to, bench.chosen, bench.joining) = ((side, zone), None, false),
        Act::Done => (bench.chosen, bench.joining) = (None, false),
        Act::Choose(at) => bench.choose(at),
        Act::Life(side, by) => bench.change(|board| board.sides[side].life = (board.sides[side].life + by).max(1)),
        Act::Poison(side, by) => bench.change(|board| board.sides[side].poison = board.sides[side].poison.saturating_add_signed(by).min(9)),
        Act::Tapped => bench.change_card(|card| card.tapped ^= true),
        Act::New => bench.change_card(|card| card.new ^= true),
        Act::Counter(kind, by) => bench.change_card(|card| card.set_count(kind, card.count(kind).saturating_add_signed(by).min(1000))),
        Act::More => {
            if let (Some((side, zone, at)), Some(card)) = (bench.chosen, bench.card().cloned()) {
                bench.change(|board| board.sides[side].zone_mut(zone).push(card));
                bench.chosen = Some((side, zone, at));
            }
        }
        Act::Remove => {
            if let Some((side, zone, at)) = bench.chosen.take() {
                bench.change(|board| _ = board.remove(side, zone, at));
            }
        }
        Act::Join => bench.joining ^= true,
        Act::Loose => bench.change_card(|card| card.on = None),
        Act::Goal(goal) => bench.change(|board| board.goal = goal),
        Act::Theirs(theirs) => bench.change(|board| board.theirs = theirs),
        Act::Play if bench.board.is_empty() => bench.said = "There is nothing on it yet.".into(),
        Act::Play => match bench.board.deal() {
            Err(why) => bench.said = format!("It can't be played: {why}."),
            Ok(_) => {
                bench.keep();
                pending.0 = Some((NetMode::Board(Arc::new(bench.board.clone())), MatchFormat::default()));
                next.set(AppState::InGame);
            }
        },
        Act::Copy if bench.board.is_empty() => bench.said = "There is nothing on it yet.".into(),
        Act::Copy => {
            bench.said = match clipboard.set_text(bench.board.text()) {
                Ok(()) => "Copied. Whoever gets it pastes it here.".into(),
                Err(_) => "Can't reach the clipboard.".into(),
            };
        }
        Act::Paste => commands.insert_resource(Pasting(clipboard.fetch_text())),
        Act::Save => bench.save(),
        Act::Open(at) => {
            let board = bench.shelf[at].clone();
            show_title(&mut fields, &board.title);
            bench.turn_to(board);
        }
        Act::Forget(at) => {
            bench.shelf.remove(at);
            bench.keep_shelf();
        }
        Act::AnyLibrary(side) => {
            (bench.chosen, bench.joining) = (None, false);
            bench.change(|board| board.sides[side].zone_mut(Zone::Library).clear());
        }
        Act::Clear => {
            show_title(&mut fields, "");
            bench.turn_to(Board::default());
        }
        Act::Undo => {
            if let Some(before) = bench.past.pop() {
                show_title(&mut fields, &before.title);
                bench.board = before;
                (bench.chosen, bench.joining) = (None, false);
                bench.keep();
            }
        }
        Act::Back => {
            puzzles.0 = true;
            next.set(AppState::Menu);
        }
    }
}

fn show_title(fields: &mut Query<(&mut TextField, &Field)>, title: &str) {
    for (mut field, _) in fields.iter_mut().filter(|(_, field)| **field == Field::Title) {
        field.text = title.into();
    }
}

fn typed(fields: Query<(&TextField, &Field), Changed<TextField>>, mut bench: ResMut<Bench>) {
    for (field, _) in fields.iter().filter(|(_, field)| **field == Field::Title) {
        if bench.board.title != field.text {
            bench.board.title.clone_from(&field.text);
            bench.keep();
        }
    }
}

/// A browser hands the clipboard over some frames later.
#[derive(Resource)]
struct Pasting(ClipboardRead);

fn paste(
    mut commands: Commands,
    pasting: Option<ResMut<Pasting>>,
    mut fields: Query<(&mut TextField, &Field)>,
    mut bench: ResMut<Bench>,
) {
    let Some(read) = pasting.and_then(|mut read| read.0.poll_result()) else { return };
    commands.remove_resource::<Pasting>();
    let text = read.unwrap_or_default();
    match Board::read(&text) {
        _ if text.trim().is_empty() => bench.said = "The clipboard has no text. Copy a board first.".into(),
        Err(why) => bench.said = format!("That isn't a board: {why}."),
        Ok(board) => {
            show_title(&mut fields, &board.title);
            bench.said = "Here it is.".into();
            bench.turn_to(board);
        }
    }
}

fn search(fields: Query<(&TextField, &Field)>, mut bench: ResMut<Bench>, mut waited: Local<u32>) {
    let ready = crate::deck_builder::cards_ready();
    // In a browser the read holds everything up: not before the page is there.
    *waited = if ready { 0 } else { *waited + 1 };
    if cfg!(target_arch = "wasm32") && *waited > 3 {
        crate::deck_builder::read_cards();
    }
    let typed = fields.iter().find(|(_, field)| **field == Field::Search).map(|(field, _)| field.text.trim().to_string()).unwrap_or_default();
    if bench.asked.as_ref().is_some_and(|(asked, had)| *asked == typed && *had == ready) {
        return;
    }
    // Lands are what every board needs, and what nobody wants to type.
    bench.found = match typed.is_empty() {
        true => vec!["Plains", "Island", "Swamp", "Mountain", "Forest"],
        false => crate::deck_builder::find_cards(&typed, FOUND),
    };
    bench.asked = Some((typed, ready));
}

fn draw_said(bench: Res<Bench>, parts: Query<(&Part, &Children)>, mut texts: Query<&mut Text>) {
    for (_, children) in parts.iter().filter(|(part, _)| **part == Part::Said) {
        for child in children {
            if let Ok(mut line) = texts.get_mut(*child) {
                let says = if bench.joining { "Press the card that it is on." } else { &bench.said };
                set_text(&mut line, says);
            }
        }
    }
}

fn draw(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    assets: Res<AssetServer>,
    bench: Res<Bench>,
    parts: Query<(Entity, Ref<Part>)>,
) {
    for (entity, part) in &parts {
        if *part == Part::Said || !(bench.is_changed() || part.is_added()) {
            continue;
        }
        let f = &*fonts;
        commands.entity(entity).despawn_children().with_children(|p| match *part {
            Part::Found => found(p, f, &assets, &bench),
            Part::Table => [1, 0].into_iter().for_each(|side| side_of(p, f, &assets, &bench, side)),
            Part::Options if bench.card().is_some() => about_card(p, f, &bench),
            Part::Options => about_board(p, f, &bench),
            Part::Said => {}
        });
    }
}

fn place(side: usize, zone: Zone) -> String {
    let whose = if side == 0 { "your" } else { "the opponent's" };
    match zone {
        Zone::Battlefield if side == 0 => "your side of the battlefield".into(),
        Zone::Battlefield => "the opponent's side of the battlefield".into(),
        zone => format!("{whose} {}", zone.label().to_lowercase()),
    }
}

fn found(p: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, bench: &Bench) {
    let (side, zone) = bench.to;
    p.spawn(note(f, format!("A card you press goes to {}.", place(side, zone))));
    let grid = Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(6.0), row_gap: Val::Px(6.0), flex_shrink: 0.0, ..default() };
    p.spawn(grid).with_children(|grid| {
        for name in &bench.found {
            card(grid, f, assets, name, 84.0).insert(Act::Add(name));
        }
    });
    let ready = bench.asked.as_ref().is_some_and(|(_, ready)| *ready);
    if bench.found.is_empty() {
        p.spawn(body(f, if ready { "No card is called that." } else { "Reading the cards…" }));
    }
}

fn side_of(p: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, bench: &Bench, side: usize) {
    let one = &bench.board.sides[side];
    let head = Node { flex_shrink: 0.0, ..row(6.0) };
    p.spawn(head).with_children(|r| {
        r.spawn((text(f, WHO[side], 17.0, theme::TEXT_PRIMARY), Node { width: Val::Px(86.0), ..default() }));
        let small = |mut node: Mut<Node>| node.padding = UiRect::axes(Val::Px(9.0), Val::Px(3.0));
        for (by, label) in [(-5, "−5"), (-1, "−1")] {
            with_node(button(r, f, label, Look::Plain, Act::Life(side, by)), small);
        }
        r.spawn((text(f, format!("{} life", one.life), 15.0, theme::TEXT_PRIMARY), TextLayout::no_wrap()));
        for (by, label) in [(1, "+1"), (5, "+5")] {
            with_node(button(r, f, label, Look::Plain, Act::Life(side, by)), small);
        }
        r.spawn(Node { width: Val::Px(10.0), ..default() });
        if one.poison > 0 {
            with_node(button(r, f, "−1", Look::Plain, Act::Poison(side, -1)), small);
        }
        let poison = if one.poison == 0 { "No poison".into() } else { format!("{} poison", one.poison) };
        r.spawn((note(f, poison), TextLayout::no_wrap()));
        with_node(button(r, f, "+1", Look::Plain, Act::Poison(side, 1)), small);
    });
    zone_box(p, f, assets, bench, side, Zone::Battlefield, 64.0);
    let boxes = Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(8.0), row_gap: Val::Px(8.0), flex_shrink: 0.0, ..default() };
    p.spawn(boxes).with_children(|boxes| {
        for zone in [Zone::Hand, Zone::Graveyard, Zone::Exile, Zone::Library] {
            zone_box(boxes, f, assets, bench, side, zone, 42.0);
        }
    });
    if side == 1 {
        p.spawn((Node { height: Val::Px(1.0), margin: UiRect::vertical(Val::Px(4.0)), flex_shrink: 0.0, ..default() }, BackgroundColor(crate::ui_kit::hairline())));
    }
}

fn zone_box(p: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, bench: &Bench, side: usize, zone: Zone, w: f32) {
    let small = zone != Zone::Battlefield;
    let node = Node {
        padding: UiRect::all(Val::Px(6.0)),
        border: UiRect::all(Val::Px(1.0)),
        border_radius: BorderRadius::all(RADIUS_BUTTON),
        min_height: Val::Px(if small { 92.0 } else { 122.0 }),
        flex_shrink: if small { 1.0 } else { 0.0 },
        flex_grow: 1.0,
        flex_basis: if small { Val::Px(190.0) } else { Val::Auto },
        ..column(4.0)
    };
    let here = bench.to == (side, zone);
    let edge = if here { theme::ACCENT_GOLD } else { crate::ui_kit::hairline() };
    p.spawn((Button, node, BackgroundColor(theme::FIELD_BG), HoverTint::new(theme::FIELD_BG), BorderColor::all(edge), Act::To(side, zone)))
        .with_children(|b| {
            let cards = bench.board.sides[side].zone(zone);
            let label = match (zone, cards.len()) {
                (Zone::Library, 0) => "Library, any cards".into(),
                (Zone::Library, _) => "Library, top card first".into(),
                (zone, 0) => zone.label().to_string(),
                (zone, n) => format!("{} ({n})", zone.label()),
            };
            b.spawn(note(f, label));
            // A library from a game is there whole, and only its top is of interest.
            let many = if zone == Zone::Library && cards.len() > TOP + 1 { TOP } else { cards.len() };
            let line = Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(5.0), row_gap: Val::Px(5.0), ..default() };
            b.spawn((line, Pickable::IGNORE)).with_children(|line| {
                for (at, one) in cards.iter().enumerate().take(many) {
                    let at = (side, zone, at);
                    let mut shown = card(line, f, assets, &one.name, w);
                    shown.insert(Act::Choose(at));
                    if one.tapped {
                        shown.insert(UiTransform::from_rotation(Rot2::degrees(12.0)));
                    }
                    if bench.chosen == Some(at) {
                        shown.insert(Outline::new(Val::Px(2.0), Val::ZERO, theme::ACCENT_GOLD));
                    }
                    let marks = bench.board.marks(side, one);
                    if !marks.is_empty() {
                        let strip = Node { width: Val::Percent(100.0), padding: UiRect::axes(Val::Px(3.0), Val::Px(1.0)), ..default() };
                        shown.with_child((strip, BackgroundColor(Color::BLACK.with_alpha(0.85)), Pickable::IGNORE, children![text(f, marks, 10.0, theme::TEXT_PRIMARY)]));
                        with_node(shown, |mut node| node.align_items = AlignItems::FlexEnd);
                    }
                }
                if many < cards.len() {
                    let more = Node { align_self: AlignSelf::Center, ..column(2.0) };
                    line.spawn((more, Pickable::IGNORE)).with_children(|c| {
                        c.spawn(note(f, format!("and {} more", cards.len() - many)));
                        button(c, f, "Any Cards", Look::Quiet, Act::AnyLibrary(side));
                    });
                }
            });
        });
}

fn about_card(p: &mut ChildSpawnerCommands, f: &UiFonts, bench: &Bench) {
    let (Some((side, zone, _)), Some(card)) = (bench.chosen, bench.card()) else { return };
    p.spawn(text(f, card.name.clone(), 17.0, theme::ACCENT_GOLD));
    p.spawn(note(f, format!("In {}", place(side, zone)).replace("In your side", "On your side").replace("In the opponent's side", "On the opponent's side")));
    if zone == Zone::Battlefield {
        switch(p, f, "Tapped", "", card.tapped, Act::Tapped);
        switch(p, f, "New this turn", "It can't attack yet", card.new, Act::New);
        p.spawn(Node { flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(6.0), flex_shrink: 0.0, ..row(6.0) }).with_children(|r| match card.on {
            Some(host) => {
                r.spawn(body(f, format!("On {}", bench.board.host_name(side, host))));
                button(r, f, "Take It Off", Look::Plain, Act::Loose);
            }
            None => {
                let look = if bench.joining { Look::Primary } else { Look::Plain };
                button(r, f, "Put It on Another Card", look, Act::Join);
            }
        });
        p.spawn(note(f, "Counters. It enters with those it says."));
        for kind in COUNTERS {
            let n = card.count(kind);
            p.spawn(Node { justify_content: JustifyContent::SpaceBetween, flex_shrink: 0.0, ..row(6.0) }).with_children(|r| {
                let color = if n > 0 { theme::ACCENT_GOLD } else { theme::text_secondary() };
                r.spawn(text(f, if n > 0 { format!("{n} {}", kind.label()) } else { kind.label().into() }, 13.0, color));
                r.spawn(row(4.0)).with_children(|r| {
                    let small = |mut node: Mut<Node>| node.padding = UiRect::axes(Val::Px(10.0), Val::Px(2.0));
                    with_node(button(r, f, "−", Look::Plain, Act::Counter(kind, -1)), small);
                    with_node(button(r, f, "+", Look::Plain, Act::Counter(kind, 1)), small);
                });
            });
        }
    }
    p.spawn(Node { flex_shrink: 0.0, ..row(6.0) }).with_children(|r| {
        button(r, f, "Another One", Look::Plain, Act::More);
        button(r, f, "Remove", Look::Plain, Act::Remove);
        button(r, f, "Done", Look::Quiet, Act::Done);
    });
}

fn about_board(p: &mut ChildSpawnerCommands, f: &UiFonts, bench: &Bench) {
    choice(p, f, "Turn", [("Yours".into(), !bench.board.theirs, Act::Theirs(false)), ("Theirs".into(), bench.board.theirs, Act::Theirs(true))]);
    p.spawn(note(f, "It begins in the first main phase."));
    p.spawn(text(f, "What there is to do", 15.0, theme::TEXT_PRIMARY));
    for goal in Goal::ALL {
        let mut one = pick(p, f, goal.label(), None, Act::Goal(goal));
        one.insert(Pick(bench.board.goal == goal));
        with_node(one, |mut node| node.flex_shrink = 0.0);
    }
    p.spawn(note(f, "Press a card on the table to change it. What a library has beyond the cards you put in it is shuffled lands and spells."));
    if bench.shelf.is_empty() {
        return;
    }
    p.spawn(text(f, "Your boards", 15.0, theme::TEXT_PRIMARY));
    for (at, board) in bench.shelf.iter().enumerate() {
        p.spawn(Node { flex_shrink: 0.0, ..row(4.0) }).with_children(|r| {
            let open = Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_width: Val::ZERO, overflow: Overflow::clip(), ..default() };
            r.spawn(open).with_children(|r| {
                button(r, f, board.title.clone(), Look::Quiet, Act::Open(at));
            });
            button(r, f, "Remove", Look::Faint, Act::Forget(at));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A board is put together, played, kept and come back to, and one that somebody
    /// sent takes its place.
    #[test]
    fn a_board_is_set_up() {
        let mut bench = Bench::default();
        bench.add("Mountain");
        bench.add("Shock");
        assert!(bench.said.contains("can't be on the battlefield"));
        bench.to = (0, Zone::Hand);
        bench.add("Shock");
        bench.to = (0, Zone::Battlefield);
        bench.add("Bonesplitter");
        bench.add("Grizzly Bears");
        bench.change_card(|card| card.set_count(CounterType::PlusOnePlusOne, 2));
        bench.choose((0, Zone::Battlefield, 1));
        bench.joining = true;
        bench.choose((0, Zone::Hand, 0));
        assert!(!bench.joining && bench.card().unwrap().on.is_none(), "{}", bench.said);
        bench.joining = true;
        bench.choose((0, Zone::Battlefield, 2));
        assert_eq!(bench.board.marks(0, bench.card().unwrap()), "on Grizzly Bears");
        bench.change(|board| (board.sides[1].life, board.goal) = (6, Goal::WinNow));
        assert!(bench.board.deal().is_ok());

        bench.save();
        assert_eq!(bench.said, "Give it a name first.");
        bench.board.title = "Six to go".into();
        bench.save();
        let kept = bench.board.clone();
        bench.turn_to(Board::default());
        let mut again = Bench::default();
        again.read();
        assert_eq!(again.shelf, std::slice::from_ref(&kept));
        bench.board = bench.past.pop().unwrap();
        assert_eq!(bench.board, kept, "undone");
        bench.save();
        assert_eq!(bench.shelf.len(), 1, "it is saved over the one of its name");
    }

    /// The page is there whatever is on the board, and is pressed.
    #[test]
    fn the_page_is_drawn() {
        let mut app = App::new();
        app.edit_schedule(Update, |s| _ = s.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new()));
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
            .init_asset::<Image>()
            .init_resource::<UiFonts>()
            .init_resource::<Bench>()
            .add_systems(Startup, enter)
            .add_systems(Update, (draw, draw_said).chain());
        app.update();
        let says = |app: &mut App, what: &str| app.world_mut().query::<&Text>().iter(app.world()).any(|text| text.0 == what);
        assert!(says(&mut app, "Reading the cards…") && says(&mut app, "20 life"));
        let text = "Puzzle: Six to go\nGoal: Win this turn\nYou: 3 life, 2 poison\n1 Mountain [tapped]\n1 Grizzly Bears [new, 2 +1/+1]\n\
                    1 Bonesplitter [on Grizzly Bears]\nHand\n1 Shock\nOpponent: 6 life\nGraveyard\n1 Shock";
        let mut bench = app.world_mut().resource_mut::<Bench>();
        bench.turn_to(Board::read(text).unwrap());
        bench.save();
        app.update();
        app.update();
        let cards = app.world_mut().query::<&Act>().iter(app.world()).filter(|act| matches!(act, Act::Choose(_))).count();
        assert_eq!(cards, 5);
        for what in ["6 life", "2 poison", "on Grizzly Bears", "Saved as \"Six to go\"."] {
            assert!(says(&mut app, what), "{what}");
        }
        app.world_mut().resource_mut::<Bench>().choose((0, Zone::Battlefield, 2));
        app.update();
        app.update();
        assert!(says(&mut app, "Take It Off"));
        // A whole library from a game is there by its first cards, until any will do.
        app.world_mut().resource_mut::<Bench>().change(|board| board.sides[1].zone_mut(Zone::Library).extend((0..40).map(|_| Placed::new("Forest"))));
        app.update();
        app.update();
        assert!(says(&mut app, "and 29 more") && says(&mut app, "Any Cards"));
    }
}
