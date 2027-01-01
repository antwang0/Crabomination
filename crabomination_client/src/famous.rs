//! Famous decks ([`AppState::Famous`]): four of each World Championship from 1997 to 2004
//! (`crabomination::famous_decks`), any two of them against each other. The player has one
//! and a bot the other, or bots have both and the player watches.

use bevy::prelude::*;
use crabomination::cube::{CardFactory, card_def};
use crabomination::famous_decks::{FAMOUS_DECKS, FamousDeck, years};
use crabomination::format::CardPool;

use crate::deck_builder::ToBuild;
use crate::deck_tile::{DeckFace, colors_of, deck_tile};
use crate::menu::{AppState, DraftedDecks, DraftedSeat, MatchFormat, MatchStart, MenuFields, NetMode, PartOf, PendingNetMode};
use crate::systems::modal_keys::StartHere;
use crate::systems::ui::{hover_card_preview, peek_popup};
use crate::theme::{self, UiFonts};
use crate::ui_button::Interaction;
use crate::ui_kit::{Look, Pick, body, button, column, counted_card, heading, note, pick, text, with_node};

/// What its games are played as.
const FORMAT: MatchFormat = MatchFormat::Constructed(CardPool::Any);

/// What is chosen, by the decks' places in [`FAMOUS_DECKS`].
#[derive(Resource)]
struct Choosing {
    yours: usize,
    theirs: usize,
    /// A deck that is clicked is the opponent's.
    for_them: bool,
    year: u16,
    /// The one whose cards are shown.
    shown: usize,
}

impl Default for Choosing {
    fn default() -> Self {
        // The winner of 2000, and another one of that year.
        let yours = FAMOUS_DECKS.iter().position(|deck| deck.year == 2000).unwrap_or(0);
        Choosing { yours, theirs: yours + 1, for_them: false, year: FAMOUS_DECKS[yours].year, shown: yours }
    }
}

impl Choosing {
    fn slot(&mut self, for_them: bool) -> &mut usize {
        if for_them { &mut self.theirs } else { &mut self.yours }
    }

    /// That deck goes where one is to be chosen, and the next one goes to the other side.
    fn choose(&mut self, at: usize) {
        let for_them = self.for_them;
        *self.slot(for_them) = at;
        (self.for_them, self.shown) = (!for_them, at);
    }

    /// The decks for a match of the two, or for one between bots that is `watched`.
    fn decks(&self, watched: bool) -> DraftedDecks {
        let [yours, theirs] = [self.yours, self.theirs].map(|at| &FAMOUS_DECKS[at]);
        let seat = DraftedSeat {
            // The bot is nobody who played it.
            label: theirs.name.into(),
            deck: theirs.main.clone(),
            side: theirs.side.clone(),
            face: art(theirs),
            ..default()
        };
        DraftedDecks {
            name: if watched { yours.name.into() } else { yours.title() },
            face: if watched { art(yours) } else { String::new() },
            player_deck: yours.main.clone(),
            player_side: yours.side.clone(),
            others: vec![seat],
            part_of: PartOf::Famous,
            ..default()
        }
    }
}

fn face(deck: &FamousDeck) -> DeckFace {
    DeckFace::of(&[], &deck.main, Some(colors_of(&[], &deck.main)))
}

/// The card whose picture a bot with that deck has.
fn art(deck: &FamousDeck) -> String {
    face(deck).card.unwrap_or_default().into()
}

/// The match on the table is one of two famous decks.
pub(crate) fn is_on(start: Option<&MatchStart>) -> bool {
    start.is_some_and(|start| start.part_of() == PartOf::Famous)
}

/// To this page, from the menu and from the end of a match.
#[derive(Component)]
pub(crate) struct FamousButton;

#[derive(Component)]
struct Page;

#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Act {
    /// Choose the opponent's deck, or the player's.
    For(bool),
    Year(u16),
    Deck(usize),
    /// Any of them.
    Surprise,
    /// A match of up to three games, or one.
    BestOfThree(bool),
    Play,
    Watch,
    Build,
    ToMenu,
}

pub(crate) struct FamousPlugin;

impl Plugin for FamousPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Choosing>()
            .add_systems(OnExit(AppState::Famous), leave)
            .add_systems(Update, ((press, draw).chain(), (hover_card_preview, peek_popup)).run_if(in_state(AppState::Famous)))
            .add_systems(Update, open);
    }
}

fn open(buttons: Query<&Interaction, (Changed<Interaction>, With<FamousButton>)>, mut next: ResMut<NextState<AppState>>) {
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        next.set(AppState::Famous);
    }
}

fn leave(mut commands: Commands, pages: Query<Entity, With<Page>>) {
    pages.iter().for_each(|page| commands.entity(page).despawn());
}

#[allow(clippy::too_many_arguments)]
fn press(
    mut commands: Commands,
    pressed: Query<(&Interaction, &Act), Changed<Interaction>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut choosing: ResMut<Choosing>,
    mut fields: ResMut<MenuFields>,
    mut to_build: ResMut<ToBuild>,
    mut pending: ResMut<PendingNetMode>,
    mut next: ResMut<NextState<AppState>>,
) {
    let act = pressed.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, act)| *act);
    let Some(act) = act.or_else(|| keys.just_pressed(KeyCode::Escape).then_some(Act::ToMenu)) else { return };
    match act {
        Act::For(them) => {
            choosing.for_them = them;
            let at = *choosing.slot(them);
            (choosing.shown, choosing.year) = (at, FAMOUS_DECKS[at].year);
        }
        Act::Year(year) => choosing.year = year,
        Act::Deck(at) => choosing.choose(at),
        Act::Surprise => {
            use rand::RngExt;
            let at = rand::rng().random_range(0..FAMOUS_DECKS.len());
            choosing.year = FAMOUS_DECKS[at].year;
            choosing.choose(at);
        }
        Act::BestOfThree(three) => fields.best_of_three = three,
        Act::Play | Act::Watch => {
            commands.insert_resource(choosing.decks(act == Act::Watch));
            let mode = if act == Act::Play { NetMode::LocalBot } else { NetMode::SpectateBots };
            pending.0 = Some((mode, FORMAT));
            next.set(AppState::InGame);
        }
        Act::Build => {
            let deck = &FAMOUS_DECKS[choosing.shown];
            let text = crabomination::decklist::as_text(&deck.main, &deck.side);
            *to_build = ToBuild::Famous { name: deck.title(), text };
            // Most of them are legal nowhere else.
            fields.play_with(FORMAT);
            next.set(AppState::DeckBuilder);
        }
        Act::ToMenu => next.set(AppState::Menu),
    }
}

const TILE: f32 = 206.0;
const CARD_W: f32 = 66.0;
/// As wide as the page gets.
const WIDE: f32 = 1180.0;

fn wrapped(gap: f32) -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        column_gap: Val::Px(gap),
        row_gap: Val::Px(gap),
        max_width: Val::Px(WIDE),
        flex_shrink: 0.0,
        ..default()
    }
}

fn tile<'a>(p: &'a mut ChildSpawnerCommands, f: &UiFonts, at: usize, act: Act, outlined: bool) -> bevy::ecs::system::EntityCommands<'a> {
    let deck = &FAMOUS_DECKS[at];
    let mut tile = deck_tile(p, f, TILE, &face(deck), deck.name, deck.player, deck.champion.then_some("World Champion"));
    tile.insert(act);
    if outlined {
        tile.insert(Outline::new(Val::Px(2.0), Val::ZERO, theme::ACCENT_GOLD));
    }
    tile
}

fn draw(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    assets: Res<AssetServer>,
    choosing: Res<Choosing>,
    fields: Res<MenuFields>,
    pages: Query<Entity, With<Page>>,
) {
    if !choosing.is_changed() && !fields.is_changed() && !pages.is_empty() {
        return;
    }
    leave(commands.reborrow(), pages);
    let f = &*fonts;
    let root = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        align_items: AlignItems::Center,
        padding: UiRect::all(Val::Px(14.0)),
        overflow: Overflow::scroll_y(),
        ..column(10.0)
    };
    let root = commands.spawn((root, BackgroundColor(theme::panel_bg()), bevy::ui_widgets::ScrollArea, Page)).id();
    commands.entity(root).with_children(|p| {
        p.spawn(Node { margin: UiRect::top(Val::Auto), ..default() });
        p.spawn(heading(f, "Famous Decks", 28.0));
        p.spawn(body(f, "Four decks of each World Championship from 1997 to 2004, card for card. Pick one for yourself and one to play against."));
        p.spawn(wrapped(26.0)).with_children(|r| {
            for (for_them, title, at) in [(false, "You play", choosing.yours), (true, "Against", choosing.theirs)] {
                let active = choosing.for_them == for_them;
                r.spawn(Node { align_items: AlignItems::Center, ..column(5.0) }).with_children(|c| {
                    let color = if active { theme::ACCENT_GOLD } else { theme::text_secondary() };
                    c.spawn(text(f, title, 15.0, color));
                    tile(c, f, at, Act::For(for_them), active);
                });
                if !for_them {
                    r.spawn(text(f, "vs", 20.0, theme::text_secondary()));
                }
            }
        });
        let whose = if choosing.for_them { "Choose what you play against:" } else { "Choose what you play:" };
        p.spawn(wrapped(6.0)).with_children(|r| {
            r.spawn((body(f, whose), Node { margin: UiRect::right(Val::Px(6.0)), ..default() }));
            for year in years() {
                small(pick(r, f, &year.to_string(), None, Act::Year(year)).insert(Pick(year == choosing.year)).reborrow());
            }
            button(r, f, "Surprise Me", Look::Plain, Act::Surprise);
        });
        let chosen = if choosing.for_them { choosing.theirs } else { choosing.yours };
        p.spawn(wrapped(12.0)).with_children(|tiles| {
            for (at, _) in FAMOUS_DECKS.iter().enumerate().filter(|(_, deck)| deck.year == choosing.year) {
                tile(tiles, f, at, Act::Deck(at), at == chosen);
            }
        });
        let deck = &FAMOUS_DECKS[choosing.shown];
        p.spawn(text(f, format!("{}, {}. {}", deck.title(), deck.year, deck.about), 14.0, theme::TEXT_PRIMARY));
        p.spawn(wrapped(5.0)).with_children(|cards| {
            for (name, n) in counted(&deck.main) {
                counted_card(cards, f, &assets, name, n, CARD_W);
            }
            cards.spawn((note(f, "Sideboard"), Node { margin: UiRect::horizontal(Val::Px(6.0)), ..default() }));
            for (name, n) in counted(&deck.side) {
                counted_card(cards, f, &assets, name, n, CARD_W);
            }
        });
        p.spawn(wrapped(10.0)).with_children(|r| {
            for (label, three) in [("One Game", false), ("Best of Three", true)] {
                small(pick(r, f, label, None, Act::BestOfThree(three)).insert(Pick(three == fields.best_of_three)).reborrow());
            }
            button(r, f, "Play", Look::Main, (Act::Play, StartHere));
            button(r, f, "Watch Bots Play It", Look::Plain, Act::Watch);
            button(r, f, "Open in the Deck Builder", Look::Plain, Act::Build);
            button(r, f, "Back to Menu", Look::Quiet, Act::ToMenu);
        });
        p.spawn(Node { margin: UiRect::bottom(Val::Auto), ..default() });
    });
}

fn small(pick: bevy::ecs::system::EntityCommands) {
    with_node(pick, |mut node| node.padding = UiRect::axes(Val::Px(10.0), Val::Px(5.0)));
}

/// Each card once, with how many there are of it: the lands last.
pub(crate) fn counted(cards: &[CardFactory]) -> Vec<(&'static str, u32)> {
    let mut counts: Vec<(&'static str, u32, bool)> = Vec::new();
    for def in cards.iter().map(|card| card_def(*card)) {
        match counts.iter_mut().find(|(name, ..)| *name == def.name) {
            Some((_, n, _)) => *n += 1,
            None => counts.push((def.name, 1, def.is_land())),
        }
    }
    counts.sort_by_key(|(.., land)| *land);
    counts.into_iter().map(|(name, n, _)| (name, n)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(app: &mut App, act: Act) {
        let button = app.world_mut().spawn((Interaction::Pressed, act)).id();
        app.update();
        app.world_mut().despawn(button);
    }

    /// The first click is the player's deck and the second the opponent's. Both are dealt as
    /// they are, sideboards and all.
    #[test]
    fn two_decks_are_picked_and_played() {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .insert_state(AppState::Famous)
            .init_resource::<Choosing>()
            .init_resource::<MenuFields>()
            .init_resource::<ToBuild>()
            .init_resource::<PendingNetMode>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, press);
        let (first, second) = (4, 9);
        at(&mut app, Act::Deck(first));
        at(&mut app, Act::Year(FAMOUS_DECKS[second].year));
        at(&mut app, Act::Deck(second));
        at(&mut app, Act::BestOfThree(true));
        let now = app.world().resource::<Choosing>();
        assert_eq!((now.yours, now.theirs, now.for_them), (first, second, false));
        at(&mut app, Act::Play);
        assert!(matches!(app.world().resource::<PendingNetMode>().0, Some((NetMode::LocalBot, FORMAT))));
        let decks = app.world().resource::<DraftedDecks>().clone();
        assert_eq!(decks.part_of, PartOf::Famous);
        let mut fields = MenuFields { table_size: 4, best_of_three: true, two_here: true, ..default() };
        fields.sit_down_with(&decks);
        assert_eq!((fields.table_size, fields.best_of_three, fields.two_here), (2, true, false), "a duel, as many games as asked for");
        let dealt = crate::dealing::deal_drafted(decks, "Ann");
        let game = &dealt.state;
        assert_eq!(game.players[1].name, FAMOUS_DECKS[second].name);
        for (seat, deck) in [first, second].into_iter().enumerate() {
            let here = game.players[seat].library.len() + game.players[seat].hand.len();
            assert_eq!(here, FAMOUS_DECKS[deck].main.len());
            assert_eq!(dealt.sides[seat].len(), 15);
        }
        // Another game than this one doesn't lead back here.
        assert!(!is_on(Some(&MatchStart::new(NetMode::LocalBot, FORMAT, None, None))));
    }

    #[test]
    fn a_deck_is_opened_in_the_builder() {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .insert_state(AppState::Famous)
            .init_resource::<Choosing>()
            .init_resource::<MenuFields>()
            .init_resource::<ToBuild>()
            .init_resource::<PendingNetMode>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, press);
        at(&mut app, Act::Build);
        let Some(ToBuild::Famous { name, text }) = app.world_mut().remove_resource::<ToBuild>() else { panic!("no list") };
        assert_eq!(name, "Jon Finkel's Tinker");
        let list = crabomination::decklist::parse_decklist(&text);
        assert_eq!((list.main.len(), list.sideboard.len(), list.unknown.len()), (60, 15, 0));
        assert_eq!(app.world().resource::<MenuFields>().format, FORMAT);
    }
}
