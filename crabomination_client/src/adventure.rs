//! The adventure ([`AppState::Adventure`]): a small collection of cards, the roads with
//! the people who are met along them (`crabomination::adventure`), and the packs that
//! beating them brings. It is saved as it goes, and there can be several of them.
//!
//! A match is one against a bot like any other, with the opponent's deck, face, life,
//! rules and strength in place of what the menu has. How it went is written down before
//! the end screen comes up, which leads back to the road.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use crabomination::adventure::{self, Foe, Journey, PLACES, ROADS, STARTS, Skill, Twist, is_boss, road_of};
use crabomination::boosters::{self, SetCode};
use crabomination::cube::card_def;
use crabomination::mana::ColorSet;
use serde::{Deserialize, Serialize};

use crate::deck_builder::ToBuild;
use crate::deck_import::import_deck;
use crate::deck_tile::{DeckFace, deck_tile};
use crate::menu::{AppState, BotStrength, DraftedDecks, DraftedSeat, MatchFormat, MatchStart, NetMode, PartOf, PendingNetMode};
use crate::net_plugin::CurrentView;
use crate::systems::modal_keys::StartHere;
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::series::Series;
use crate::ui_kit::{Look, body, button, card as ui_card, column, count, heading, note, row, text, with_node};

/// Where they are kept (`crate::storage`).
const KEY: &str = "adventures";
/// Where the only one was, before there could be more.
const OLD_KEY: &str = "adventure";

/// What its games are played as.
pub(crate) const FORMAT: MatchFormat = MatchFormat::Sealed;

/// All that were begun, and which of them it is.
#[derive(Default, Serialize, Deserialize)]
struct Shelf {
    all: Vec<Journey>,
    now: usize,
}

#[derive(Resource, Default)]
pub(crate) struct Adventure {
    shelf: Shelf,
    /// Another one is to be picked, or begun.
    choosing: bool,
    /// Which place is looked at, and who there.
    place: usize,
    foe: usize,
    /// The next pack is opened as the page is.
    opening: bool,
    /// The pack that was just opened.
    pack: Option<Pack>,
    said: String,
    /// "Start Over" was pressed once.
    warned: bool,
}

struct Pack {
    set: SetCode,
    cards: Vec<Card>,
}

struct Card {
    name: &'static str,
    rare: bool,
    /// The collection had none.
    new: bool,
}

impl Adventure {
    fn read(&mut self) {
        if let Some(shelf) = crate::storage::load_json(KEY) {
            self.shelf = shelf;
        } else if let Some(only) = crate::storage::load_json::<Journey>(OLD_KEY).filter(|_| self.shelf.all.is_empty()) {
            self.shelf.all.push(only);
        }
    }

    fn write(&self) {
        if let Ok(json) = serde_json::to_string(&self.shelf) {
            crate::storage::save(KEY, &json);
        }
    }

    /// The one that goes on. `None` before one was begun.
    pub(crate) fn journey(&self) -> Option<&Journey> {
        self.shelf.all.get(self.shelf.now)
    }

    /// Change it, and write it down.
    pub(crate) fn change(&mut self, change: impl FnOnce(&mut Journey)) {
        let Some(journey) = self.shelf.all.get_mut(self.shelf.now) else { return };
        change(journey);
        self.write();
    }

    /// Go on with the one that a match is of.
    fn turn_to(&mut self, id: u64) {
        self.read();
        if let Some(at) = self.shelf.all.iter().position(|journey| journey.id() == id) {
            self.shelf.now = at;
        }
    }

    fn begin(&mut self, journey: Journey) {
        let mut shelf = std::mem::take(&mut self.shelf);
        shelf.now = shelf.all.len();
        shelf.all.push(journey);
        *self = Adventure { shelf, ..default() };
        self.write();
        self.look_ahead();
    }

    /// Show who is to be played next, and where.
    fn look_ahead(&mut self) {
        if let Some(journey) = self.journey() {
            (self.place, self.foe) = journey.next();
        }
    }

    fn open_pack(&mut self) {
        let mut found = None;
        self.change(|journey| found = journey.open_pack());
        self.pack = found.map(|(set, found)| {
            let rare = |name| boosters::of(set).is_some_and(|set| set.is_rare(name));
            let card = |name, new| Card { name, rare: rare(name), new };
            let mut cards: Vec<Card> = found.iter().map(|one| card(card_def(one.card).name, one.new)).collect();
            // The best of them last.
            cards.sort_by_key(|card| card.rare);
            Pack { set, cards }
        });
    }

    /// The decks for a match with that one, or why there can't be one.
    fn meet(&self, at: (usize, usize)) -> Result<DraftedDecks, String> {
        let journey = self.journey().ok_or("there is no adventure")?;
        let yours = playable(journey)?;
        let foe = adventure::foe(at);
        let seat = DraftedSeat { label: foe.name.into(), deck: journey.deck_of(at), ..default() };
        Ok(DraftedDecks {
            name: journey.name.clone(),
            player_deck: yours.main,
            player_side: yours.side,
            others: vec![seat],
            part_of: PartOf::Adventure(foe.id, journey.id()),
            ..default()
        })
    }
}

fn playable(journey: &Journey) -> Result<crate::menu::ImportedDeck, String> {
    import_deck(&journey.deck, FORMAT).map_err(|why| why.summary.trim_end_matches('.').to_string())
}

pub(crate) fn strength(skill: Skill) -> BotStrength {
    match skill {
        Skill::Easy => BotStrength::Easy,
        Skill::Medium => BotStrength::Medium,
        Skill::Hard => BotStrength::Hard,
    }
}

/// Who that is, by the id a match has of them.
pub(crate) fn foe_of(id: &str) -> Option<&'static Foe> {
    adventure::find(id).map(adventure::foe)
}

// ── While a match of it is played ────────────────────────────────────────────

/// The match on the table is with this one.
#[derive(Resource)]
pub(crate) struct AtFoe {
    at: (usize, usize),
    /// How the adventure was before the match was over: a take-back can undo that.
    before: Option<Journey>,
}

/// The match on the table has just been started, or gone on with.
pub(crate) fn sit_down(world: &mut World) {
    let of = world.get_resource::<MatchStart>().map(MatchStart::part_of);
    let foe = match of {
        Some(PartOf::Adventure(id, journey)) => adventure::find(id).map(|at| (at, journey)),
        _ => None,
    };
    match foe {
        Some((at, journey)) => {
            if let Some(mut adventure) = world.get_resource_mut::<Adventure>() {
                adventure.turn_to(journey);
            }
            world.insert_resource(AtFoe { at, before: None });
        }
        None => _ = world.remove_resource::<AtFoe>(),
    }
}

/// Before the end screen, which tells what it brought. A draw is nobody's.
pub(crate) fn follow_match(
    view: Res<CurrentView>,
    series: Option<Res<Series>>,
    at: Option<ResMut<AtFoe>>,
    mut adventure: ResMut<Adventure>,
) {
    let (Some(mut at), Some(cv)) = (at, view.0.as_ref().filter(|cv| !cv.read_only)) else { return };
    let winner = match &series {
        Some(series) => series.winner(),
        None => cv.game_over.flatten(),
    };
    let won = winner.map(|winner| cv.same_team(winner, cv.your_seat));
    match won {
        Some(won) if at.before.is_none() => {
            at.before = adventure.journey().cloned();
            let with = at.at;
            adventure.change(|journey| journey.played(with, won));
        }
        None if at.before.is_some() => {
            let before = at.before.take();
            adventure.change(|journey| *journey = before.unwrap_or_else(|| journey.clone()));
        }
        _ => {}
    }
}

/// The adventure's match that is on the table, if it is one.
#[derive(SystemParam)]
pub(crate) struct Here<'w> {
    at: Option<Res<'w, AtFoe>>,
    adventure: Option<Res<'w, Adventure>>,
}

/// Back to the road, from the end screen: with a pack in hand, if one was won.
#[derive(Component)]
pub(crate) struct ToTheRoad {
    opening: bool,
}

impl Here<'_> {
    pub(crate) fn is_on(&self) -> bool {
        self.at.is_some()
    }
}

/// What the end screen has for a match of it.
pub(crate) fn go_on(p: &mut ChildSpawnerCommands, f: &UiFonts, here: &Here, winner: Option<bool>) {
    let (Some(at), Some(adventure)) = (&here.at, &here.adventure) else { return };
    let foe = adventure::foe(at.at);
    let said = match winner {
        Some(true) => foe.beaten,
        Some(false) => foe.winning,
        None => "Neither of us? Again, then.",
    };
    p.spawn(Node { align_items: AlignItems::Center, ..column(4.0) }).with_children(|p| {
        p.spawn(text(f, format!("“{said}”"), 16.0, theme::ACCENT_GOLD));
        p.spawn(note(f, foe.name));
    });
    let packs = adventure.journey().map_or(0, |journey| journey.packs.len());
    if winner == Some(true) {
        let was_new = at.before.as_ref().is_some_and(|before| !before.has_beaten(foe));
        let won = at.before.as_ref().map_or(0, |before| before.prize(at.at));
        p.spawn(body(f, format!("You won {}.", count(won, "pack"))));
        let road = road_of(at.at.0);
        if was_new && adventure.journey().is_some_and(|journey| journey.is_over(road)) {
            p.spawn(body(f, format!("That was everybody on {}. What a road!", ROADS[road].name)));
        }
    }
    p.spawn(row(14.0)).with_children(|r| {
        let opening = packs > 0;
        let label = if opening { "Open Your Packs" } else { "Back to the Road" };
        button(r, f, label, Look::Main, (ToTheRoad { opening }, StartHere));
    });
}

fn press_go_on(
    pressed: Query<(&Interaction, &ToTheRoad), Changed<Interaction>>,
    mut adventure: ResMut<Adventure>,
    mut next: ResMut<NextState<AppState>>,
) {
    if let Some((_, to)) = pressed.iter().find(|(i, _)| **i == Interaction::Pressed) {
        adventure.opening = to.opening;
        next.set(AppState::Adventure);
    }
}

// ── The road ─────────────────────────────────────────────────────────────────

/// To this page, from the menu.
#[derive(Component)]
pub(crate) struct AdventureButton;

#[derive(Component)]
struct Page;

#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Act {
    /// Set out with one of the [`STARTS`].
    Begin(usize),
    /// Go on with another one.
    TurnTo(usize),
    /// See them all.
    Others,
    /// Back from there.
    Road,
    Place(usize),
    Foe(usize),
    Play,
    ChangeDeck,
    OpenPack,
    ClosePack,
    GiveUp,
    ToMenu,
}

pub(crate) struct AdventurePlugin;

impl Plugin for AdventurePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Adventure>()
            .add_systems(OnEnter(AppState::Adventure), enter)
            .add_systems(OnExit(AppState::Adventure), leave)
            .add_systems(OnExit(AppState::InGame), |mut commands: Commands| commands.remove_resource::<AtFoe>())
            .add_systems(Update, (press, draw).chain().run_if(in_state(AppState::Adventure)))
            .add_systems(Update, press_go_on.run_if(in_state(AppState::InGame)))
            .add_systems(Update, open.run_if(in_state(AppState::Menu)));
    }
}

fn open(buttons: Query<&Interaction, (Changed<Interaction>, With<AdventureButton>)>, mut next: ResMut<NextState<AppState>>) {
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        next.set(AppState::Adventure);
    }
}

fn enter(mut adventure: ResMut<Adventure>) {
    let (shelf, opening) = (std::mem::take(&mut adventure.shelf), adventure.opening);
    *adventure = Adventure { shelf, ..default() };
    adventure.read();
    adventure.look_ahead();
    if opening {
        adventure.open_pack();
    }
}

fn leave(mut commands: Commands, pages: Query<Entity, With<Page>>) {
    pages.iter().for_each(|page| commands.entity(page).despawn());
}

fn press(
    mut commands: Commands,
    pressed: Query<(&Interaction, &Act), Changed<Interaction>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut adventure: ResMut<Adventure>,
    mut to_build: ResMut<ToBuild>,
    mut pending: ResMut<PendingNetMode>,
    mut next: ResMut<NextState<AppState>>,
) {
    let act = pressed.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, act)| *act);
    let back = match () {
        _ if adventure.pack.is_some() => Act::ClosePack,
        _ if adventure.choosing => Act::Road,
        _ => Act::ToMenu,
    };
    let Some(act) = act.or_else(|| keys.just_pressed(KeyCode::Escape).then_some(back)) else { return };
    adventure.said.clear();
    adventure.warned &= act == Act::GiveUp;
    match act {
        Act::Begin(start) => adventure.begin(Journey::begin(start, rand::random())),
        Act::TurnTo(at) => {
            adventure.shelf.now = at;
            adventure.choosing = false;
            adventure.write();
            adventure.look_ahead();
        }
        Act::Others => adventure.choosing = true,
        Act::Road => adventure.choosing = false,
        Act::Place(place) => {
            let next = |journey: &Journey| PLACES[place].foes.iter().position(|foe| !journey.has_beaten(foe));
            adventure.foe = adventure.journey().and_then(next).unwrap_or(0);
            adventure.place = place;
        }
        Act::Foe(foe) => adventure.foe = foe,
        Act::Play => match adventure.meet((adventure.place, adventure.foe)) {
            Ok(decks) => {
                commands.insert_resource(decks);
                pending.0 = Some((NetMode::LocalBot, FORMAT));
                next.set(AppState::InGame);
            }
            Err(why) => adventure.said = format!("You can't play yet: {why}."),
        },
        Act::ChangeDeck => {
            *to_build = ToBuild::Adventure;
            next.set(AppState::DeckBuilder);
        }
        Act::OpenPack => adventure.open_pack(),
        Act::ClosePack => adventure.pack = None,
        Act::GiveUp if adventure.warned => {
            let at = adventure.shelf.now;
            if at < adventure.shelf.all.len() {
                adventure.shelf.all.remove(at);
            }
            adventure.shelf.now = 0;
            adventure.choosing = !adventure.shelf.all.is_empty();
            adventure.warned = false;
            adventure.write();
            adventure.look_ahead();
        }
        Act::GiveUp => {
            adventure.warned = true;
            adventure.said = "This adventure, with its cards and all you have won, is gone after that. Press Delete once more.".into();
        }
        Act::ToMenu => next.set(AppState::Menu),
    }
}

const TILE: f32 = 206.0;

fn draw(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    assets: Res<AssetServer>,
    adventure: Res<Adventure>,
    pages: Query<Entity, With<Page>>,
) {
    if !adventure.is_changed() && !pages.is_empty() {
        return;
    }
    leave(commands.reborrow(), pages);
    let f = &*fonts;
    let root = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        align_items: AlignItems::Center,
        padding: UiRect::all(Val::Px(18.0)),
        overflow: Overflow::scroll_y(),
        ..column(13.0)
    };
    let root = commands.spawn((root, BackgroundColor(theme::panel_bg()), bevy::ui_widgets::ScrollArea, Page)).id();
    commands.entity(root).with_children(|p| {
        p.spawn(Node { margin: UiRect::top(Val::Auto), ..default() });
        match (adventure.journey(), &adventure.pack) {
            (Some(journey), Some(pack)) => opened(p, f, &assets, journey, pack),
            (Some(journey), None) if !adventure.choosing => road(p, f, &assets, &adventure, journey),
            _ => setting_out(p, f, &adventure.shelf.all),
        }
        p.spawn(Node { margin: UiRect::bottom(Val::Auto), ..default() });
    });
}

fn wrapped(gap: f32) -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Stretch,
        column_gap: Val::Px(gap),
        row_gap: Val::Px(gap),
        flex_shrink: 0.0,
        ..default()
    }
}

/// The card on the tile of a deck to begin with, as [`STARTS`].
pub(crate) const FACES: [&str; 5] = ["Serra Angel", "Icy Manipulator", "Skizzik", "Grow from the Ashes", "Llanowar Elves"];

/// The adventures there are, and which deck to begin another one with.
fn setting_out(p: &mut ChildSpawnerCommands, f: &UiFonts, all: &[Journey]) {
    p.spawn(heading(f, "Adventure", 30.0));
    if all.is_empty() {
        let about = "Set out with a small deck, play the people you meet, and win packs from them. What you open is yours to build with. \
                     There are two roads, and every place on them is open from the start: farther along they have better decks, and play better.";
        p.spawn((body(f, about), TextLayout::justify(Justify::Center), Node { max_width: Val::Px(720.0), ..default() }));
        p.spawn(text(f, "What would you like to begin with?", 18.0, theme::TEXT_PRIMARY));
    } else {
        p.spawn(text(f, "Go on with", 18.0, theme::TEXT_PRIMARY));
        p.spawn(Node { max_width: Val::Px(1120.0), ..wrapped(12.0) }).with_children(|tiles| {
            for (at, journey) in all.iter().enumerate() {
                let (beaten, of) = journey.progress();
                let last = &PLACES[journey.next().0];
                let face = DeckFace { card: Some(last.foes[3].face), colors: None };
                let stands = format!("{beaten} of {of} beaten");
                deck_tile(tiles, f, TILE, &face, &journey.name, &stands, None).insert(Act::TurnTo(at));
            }
        });
        p.spawn(text(f, "Or set out again with", 18.0, theme::TEXT_PRIMARY));
    }
    p.spawn(Node { max_width: Val::Px(1120.0), ..wrapped(12.0) }).with_children(|tiles| {
        for (at, ((name, colors, about), card)) in STARTS.iter().zip(FACES).enumerate() {
            let face = DeckFace { card: Some(card), colors: Some(colors.iter().copied().collect::<ColorSet>()) };
            tiles.spawn(Node { width: Val::Px(TILE), ..column(6.0) }).with_children(|c| {
                deck_tile(c, f, TILE, &face, name, "", None).insert(Act::Begin(at));
                c.spawn(note(f, *about));
            });
        }
    });
    p.spawn(row(12.0)).with_children(|r| {
        if !all.is_empty() {
            button(r, f, "Back to the Road", Look::Plain, Act::Road);
        }
        button(r, f, "Back to Menu", Look::Quiet, Act::ToMenu);
    });
}

/// The cards that somebody has on the table from the start.
fn begins_with(foe: &Foe) -> impl Iterator<Item = &'static str> {
    foe.twists.iter().flat_map(|twist| match twist {
        Twist::Begins(cards) => cards.to_vec(),
        Twist::Both(card) => vec![*card],
        _ => vec![],
    })
}

fn road(p: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, adventure: &Adventure, journey: &Journey) {
    let place = &PLACES[adventure.place];
    let on = road_of(adventure.place);
    // How many are beaten, of how many.
    let how = |places: std::ops::Range<usize>| {
        let of: usize = PLACES[places.clone()].iter().map(|place| place.foes.len()).sum();
        let beaten: usize = places.map(|at| journey.beaten_in(at)).sum();
        if beaten == of { "All beaten ✓".to_string() } else { format!("{beaten} of {of} beaten") }
    };
    let choice = |p: &mut ChildSpawnerCommands, name: &str, places: std::ops::Range<usize>, chosen: bool| {
        p.spawn(Node { align_items: AlignItems::Center, ..column(3.0) }).with_children(|c| {
            let at = places.start;
            button(c, f, name, if chosen { Look::Primary } else { Look::Quiet }, Act::Place(at));
            c.spawn(note(f, how(places)));
        });
    };
    p.spawn(wrapped(10.0)).with_children(|r| {
        for (at, road) in ROADS.iter().enumerate() {
            choice(r, road.name, road.places.clone(), at == on);
        }
    });
    p.spawn(wrapped(6.0)).with_children(|r| {
        for at in ROADS[on].places.clone() {
            choice(r, PLACES[at].name, at..at + 1, at == adventure.place);
        }
    });
    p.spawn(heading(f, place.name, 28.0));
    p.spawn(body(f, format!("{} The cards here are from {}.", place.about, place.set().title())));
    p.spawn(wrapped(12.0)).with_children(|tiles| {
        for (at, foe) in place.foes.iter().enumerate() {
            let face = DeckFace { card: Some(foe.face), colors: Some(foe.colors.iter().copied().collect::<ColorSet>()) };
            let mark = journey.has_beaten(foe).then_some("Beaten");
            let mut tile = deck_tile(tiles, f, TILE, &face, foe.name, &format!("{} life", foe.life), mark);
            tile.insert(Act::Foe(at));
            if at == adventure.foe {
                tile.insert(Outline::new(Val::Px(2.0), Val::ZERO, theme::ACCENT_GOLD));
            }
        }
    });
    let here = (adventure.place, adventure.foe);
    let foe = adventure::foe(here);
    let able = playable(journey);
    let prize = count(journey.prize(here), "pack");
    let mut line = match journey.has_beaten(foe) {
        true => format!("Beating {} again brings another pack.", foe.name),
        false => format!("Beating {} brings {prize}.", foe.name),
    };
    if is_boss(here) {
        line = format!("The best of three games. {line}");
    }
    p.spawn(Node { align_items: AlignItems::Center, min_height: Val::Px(74.0), ..row(16.0) }).with_children(|r| {
        for card in begins_with(foe) {
            ui_card(r, f, assets, card, 74.0);
        }
        r.spawn(Node { align_items: AlignItems::Center, ..column(4.0) }).with_children(|c| {
            c.spawn(text(f, foe.about, 16.0, theme::TEXT_PRIMARY));
            for twist in foe.twists {
                c.spawn(text(f, twist.rule(foe.name), 15.0, theme::ACCENT_GOLD));
            }
            c.spawn(body(f, line));
        });
    });
    if let Err(why) = &able {
        p.spawn(text(f, format!("Your deck can't be played: {why}."), 14.0, theme::ACCENT_ORANGE));
    }
    p.spawn(wrapped(12.0)).with_children(|r| {
        if !journey.packs.is_empty() {
            button(r, f, format!("Open a Pack ({})", journey.packs.len()), Look::Primary, Act::OpenPack);
        }
        if able.is_ok() {
            button(r, f, "Play", Look::Main, Act::Play);
        }
        button(r, f, "Change Your Deck", Look::Plain, Act::ChangeDeck);
        button(r, f, "Other Adventures", Look::Plain, Act::Others);
        button(r, f, "Back to Menu", Look::Quiet, Act::ToMenu);
        button(r, f, "Delete", Look::Quiet, Act::GiveUp);
    });
    let mut stands = format!("{}: {} won, {} lost. You have {}.", journey.name, journey.won, journey.lost, count(journey.collection(), "card"));
    if (0..ROADS.len()).all(|road| journey.is_over(road)) {
        stands = format!("You have beaten them all! {stands}");
    }
    if adventure.said.is_empty() {
        p.spawn(note(f, stands));
    } else {
        p.spawn(text(f, adventure.said.clone(), 14.0, theme::ACCENT_ORANGE));
    }
}

const CARD_W: f32 = 118.0;

/// A pack's cards, laid out.
fn opened(p: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, journey: &Journey, pack: &Pack) {
    p.spawn(heading(f, format!("A pack of {}", pack.set.title()), 26.0));
    let new = pack.cards.iter().filter(|card| card.new).count();
    p.spawn(body(f, if new == 0 { "You had them all before.".into() } else { format!("{new} of them are new to you.") }));
    p.spawn(Node { max_width: Val::Px(8.0 * (CARD_W + 8.0)), ..wrapped(8.0) }).with_children(|grid| {
        for Card { name, rare, new } in &pack.cards {
            let mut card = ui_card(grid, f, assets, name, CARD_W);
            if *rare {
                card.insert(Outline::new(Val::Px(2.0), Val::ZERO, theme::ACCENT_GOLD));
            }
            if *new {
                card.with_child((
                    Node { padding: UiRect::axes(Val::Px(6.0), Val::Px(1.0)), margin: UiRect::all(Val::Px(5.0)), border_radius: BorderRadius::all(Val::Px(3.0)), ..default() },
                    BackgroundColor(Color::BLACK.with_alpha(0.9)),
                    Pickable::IGNORE,
                    children![(text(f, "New", 11.0, theme::ACCENT_GOLD), TextLayout::no_wrap())],
                ));
                with_node(card, |mut node| {
                    node.align_items = AlignItems::FlexEnd;
                    node.justify_content = JustifyContent::Center;
                });
            }
        }
    });
    p.spawn(row(12.0)).with_children(|r| {
        let left = journey.packs.len();
        if left > 0 {
            button(r, f, format!("Open the Next ({left})"), Look::Main, (Act::OpenPack, StartHere));
        }
        button(r, f, "Change Your Deck", if left > 0 { Look::Plain } else { Look::Main }, Act::ChangeDeck);
        button(r, f, "Back to the Road", Look::Plain, Act::ClosePack);
    });
    p.spawn(note(f, "They are in your collection, which is the sideboard of your deck."));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(app: &mut App, act: Act) {
        app.world_mut().spawn((Interaction::Pressed, act));
        app.update();
        let said: Vec<Entity> = app.world_mut().query_filtered::<Entity, (With<Act>, Without<Node>)>().iter(app.world()).collect();
        said.into_iter().for_each(|e| _ = app.world_mut().despawn(e));
    }

    /// One is begun, a match of it is won, its packs are opened, and all of that is
    /// there the next time. To take back the winning blow gives the packs back, too.
    #[test]
    fn a_match_won_brings_packs() {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .insert_state(AppState::Adventure)
            .init_resource::<Adventure>()
            .init_resource::<ToBuild>()
            .init_resource::<PendingNetMode>()
            .init_resource::<CurrentView>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, press);
        // On this thread, whose storage is the test's.
        app.edit_schedule(Update, |s| _ = s.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new()));
        app.world_mut().run_system_cached(enter).unwrap();
        let now = |app: &App| app.world().resource::<Adventure>().journey().cloned();
        assert!(now(&app).is_none());
        at(&mut app, Act::Begin(1));
        // Anybody can be played right away, the last one on the far road, too.
        let journey = now(&app).unwrap();
        for place in 0..PLACES.len() {
            for foe in 0..4 {
                assert!(app.world().resource::<Adventure>().meet((place, foe)).is_ok());
            }
        }
        at(&mut app, Act::Foe(1));
        at(&mut app, Act::Play);
        let decks = app.world().resource::<DraftedDecks>().clone();
        assert_eq!(decks.part_of, PartOf::Adventure("tobias", journey.id()));
        assert_eq!((decks.others[0].label.as_str(), decks.others[0].deck.len()), ("Old Tobias", 40));
        assert!(app.world().resource::<PendingNetMode>().0.is_some());

        let mut dealt = crate::dealing::deal_drafted(decks.clone(), "Ann");
        foe_of("tobias").unwrap().sit_down(&mut dealt.state, 1);
        assert_eq!(dealt.state.players[1].look.portrait, "Academy Journeymage");
        app.insert_resource(MatchStart::new(NetMode::LocalBot, FORMAT, None, Some(decks)));
        sit_down(app.world_mut());
        let see = |app: &mut App, winner| {
            let mut view = crabomination::server::view::project(&dealt.state, 0);
            view.game_over = winner;
            app.insert_resource(CurrentView(Some(view)));
            app.world_mut().run_system_cached(follow_match).unwrap();
            let journey = now(app).unwrap();
            (journey.won, journey.lost, journey.packs.len())
        };
        assert_eq!(see(&mut app, None), (0, 0, 0));
        assert_eq!(see(&mut app, Some(Some(0))), (1, 0, 2));
        assert_eq!(see(&mut app, Some(Some(0))), (1, 0, 2), "once");
        assert_eq!(see(&mut app, None), (0, 0, 0), "taken back");
        assert_eq!(see(&mut app, Some(Some(1))), (0, 1, 0));
        sit_down(app.world_mut());
        assert_eq!(see(&mut app, Some(Some(0))), (1, 1, 2));

        at(&mut app, Act::OpenPack);
        let adventure = app.world().resource::<Adventure>();
        assert_eq!((adventure.pack.as_ref().unwrap().cards.len(), adventure.journey().unwrap().collection()), (15, 50));
        app.insert_resource(Adventure::default());
        app.world_mut().run_system_cached(enter).unwrap();
        let adventure = app.world().resource::<Adventure>();
        let journey = adventure.journey().unwrap();
        assert_eq!((journey.packs.len(), journey.beaten_in(0), adventure.foe), (1, 1, 0));

        // Another one, and back to the first. What a match brings goes to the one it is of.
        let first = journey.id();
        at(&mut app, Act::Others);
        at(&mut app, Act::Begin(3));
        assert_eq!(app.world().resource::<Adventure>().shelf.all.len(), 2);
        assert_ne!(now(&app).unwrap().id(), first);
        sit_down(app.world_mut());
        assert_eq!(see(&mut app, Some(Some(0))), (2, 1, 2));
        assert_eq!(now(&app).unwrap().id(), first);

        at(&mut app, Act::GiveUp);
        at(&mut app, Act::Foe(0));
        at(&mut app, Act::GiveUp);
        assert_eq!(app.world().resource::<Adventure>().shelf.all.len(), 2, "it takes two presses in a row");
        at(&mut app, Act::GiveUp);
        let left = now(&app).unwrap();
        assert!(app.world().resource::<Adventure>().shelf.all.len() == 1 && left.id() != first);

        // The only one there could be before is there still.
        crate::storage::remove(KEY);
        crate::storage::save(OLD_KEY, &serde_json::to_string(&left).unwrap());
        app.insert_resource(Adventure::default());
        app.world_mut().run_system_cached(enter).unwrap();
        assert_eq!(now(&app), Some(left));
    }

    /// A match with the last one of a place goes to who wins two games.
    #[test]
    fn a_boss_is_beaten_in_the_best_of_three() {
        let mut app = App::new();
        app.init_resource::<Adventure>().init_resource::<CurrentView>();
        app.world_mut().resource_mut::<Adventure>().begin(Journey::begin(0, 5));
        let decks = app.world().resource::<Adventure>().meet((0, 3)).unwrap();
        let dealt = crate::dealing::deal_drafted(decks.clone(), "Ann");
        app.insert_resource(MatchStart::new(NetMode::LocalBot, FORMAT, None, Some(decks)));
        app.insert_resource(Series::new(FORMAT, &dealt.state, &dealt.sides));
        for (winner, brings) in [(0, 0), (1, 0), (0, 4)] {
            sit_down(app.world_mut());
            let mut view = crabomination::server::view::project(&dealt.state, 0);
            view.game_over = Some(Some(winner));
            app.insert_resource(CurrentView(Some(view)));
            app.world_mut().run_system_cached(crate::series::follow_game).unwrap();
            app.world_mut().run_system_cached(follow_match).unwrap();
            assert_eq!(app.world().resource::<Adventure>().journey().unwrap().packs.len(), brings);
            if brings == 0 {
                app.world_mut().resource_mut::<Series>().next_game();
            }
        }
    }
}
