//! The deck builder: every card there is on the left, to search and narrow
//! down, and the deck on the right, with its curve and whether its format
//! would have it.
//!
//! A click on a card puts one in and a right-click takes one out; in
//! Commander the first is the deck's commander, whose colours the cards are
//! then held to. The deck is a plain decklist, kept with the ones the menu
//! imports ([`crate::saved_decks`]), so everything that plays those plays
//! what is built here, and any of them opens here.
//!
//! What can be done is an [`Act`]: buttons carry one, keys stand for one, and
//! [`act`] does it to the [`Bench`]. `screen` draws the bench.

mod around;
mod art;
mod cards;
mod combos;
mod deck;
#[cfg(not(target_arch = "wasm32"))]
mod keep;
mod net;
mod query;
mod screen;
pub(crate) use screen::SIDE_W;
#[cfg(not(target_arch = "wasm32"))]
mod trial;
mod versions;

use bevy::clipboard::Clipboard;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::platform::time::Instant;
use bevy::prelude::*;
use crabomination::bracket::Verdict;
use crabomination::fra_mode::SealedSet;
use crabomination::mana::{Color as Mana, ColorSet};
use crabomination::opening::HAND;
#[cfg(not(target_arch = "wasm32"))]
use crabomination::opening::Opening;
use crabomination::format::{CardPool, CommanderKind};
use crabomination::printings::Rarity;
use crabomination::net::{ClientMsg, DraftStage, LobbyFormat, LobbyInfo};

use crate::adventure::Adventure;
use crate::deck_import::import_deck;
use crate::deck_link::{Got, Incoming};
use crate::menu::{AppState, ImportedDeck, MatchFormat, MenuFields, MenuStatus, NetMode, PendingNetMode};
use crate::net_plugin::{LobbyState, NetOutbox, ServerLink};
use crate::runs::{Run, Runs};
use crate::saved_decks::SavedDeck;
use crate::series::{Series, game_line};
use crate::systems::lobby_ui::sentence;
use crate::systems::match_history::MatchHistory;
use crate::ui_button::Interaction;
use crate::ui_kit::{FieldEntered, FieldFocus, TextField, TypingSet, count};
use cards::{Card, Cards, Filter, Kind, Order};
use deck::{Deck, Part, Ruling};

pub(crate) struct DeckBuilderPlugin;

impl Plugin for DeckBuilderPlugin {
    fn build(&self, app: &mut App) {
        use crate::systems::ui::{hover_card_preview, peek_popup};
        #[cfg(not(target_arch = "wasm32"))]
        app.add_plugins(crate::deck_drop::DeckDropPlugin)
            .init_resource::<trial::Trial>()
            .init_resource::<keep::Practice>()
            .init_resource::<combos::Asked>()
            .add_systems(OnExit(AppState::DeckBuilder), (trial::end, keep::end))
            .add_systems(
                Update,
                (trial::follow, trial::draw, keep::draw, combos::tell)
                    .chain()
                    .after(screen::draw_over)
                    .run_if(in_state(AppState::DeckBuilder)),
            );
        app.init_resource::<ToBuild>()
            .init_resource::<Bench>()
            .init_resource::<Unfinished>()
            .init_resource::<net::Thoughts>()
            .init_resource::<art::Arts>()
            .add_message::<Do>()
            .add_systems(OnEnter(AppState::DeckBuilder), (enter, screen::spawn))
            .add_systems(OnExit(AppState::DeckBuilder), screen::despawn)
            .add_systems(Update, start_new_deck.run_if(in_state(AppState::Menu)))
            .add_systems(
                Update,
                (
                    keys.before(TypingSet).run_if(crate::sets::not_picking).run_if(crate::look_back::not_looking_back),
                    (
                        (typed, load, press, screen::enter_set, act, hear_server, paste, around::follow, judge, net::think, (share, keep_run), search)
                            .chain(),
                        (
                            screen::fill_fields,
                            screen::draw_cards,
                            screen::draw_badges,
                            screen::draw_choices,
                            screen::draw_texts,
                            screen::draw_list,
                            screen::draw_stats,
                            screen::draw_verdict,
                            screen::draw_over,
                            screen::draw_sets,
                            (art::act, art::look_up, art::draw, art::show_chips).chain(),
                        ),
                    )
                        .chain()
                        .after(TypingSet),
                    (hover_card_preview, peek_popup),
                )
                    .run_if(in_state(AppState::DeckBuilder)),
            );
    }
}

/// What the builder opens on: set this and go to [`AppState::DeckBuilder`].
#[derive(Resource, Default, Clone, Debug)]
pub(crate) enum ToBuild {
    #[default]
    New,
    Saved(SavedDeck),
    /// One of those, to look at its versions.
    Versions(SavedDeck),
    /// A list that isn't saved, such as one that wouldn't import.
    List { name: Option<String>, text: String },
    /// The list of one of the famous decks ([`AppState::Famous`]), which is there to be
    /// opened again any time: nothing is lost by leaving it.
    Famous { name: String, text: String },
    /// The one chosen in the menu, to be asked about opening hands of it.
    Hands,
    /// A new one, around a card still to be chosen ([`around`]).
    Around,
    /// A new one, from a pool of cards still to be opened.
    Pool,
    /// The one of the pool that is gone on with (`crate::runs`).
    Run,
    /// The same, for the first time since its draft.
    Drafted,
    /// The one of the adventure, from its collection.
    Adventure,
    /// The player's in the match being played, between two games of it: at
    /// their table online, or against a bot ([`Series`]). Or what they drafted
    /// at the table, before a game with it.
    Sideboard,
}

/// Where a deck's cards come from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Supply {
    #[default]
    Any,
    /// What it has and its sideboard has, and basic lands: a limited deck.
    Pool,
    /// Those alone: a constructed deck between two games.
    Sideboard,
}

impl Supply {
    /// Whether a card, a basic land or not, goes back and forth.
    fn holds(self, basic: bool) -> bool {
        match self {
            Supply::Any => false,
            Supply::Pool => !basic,
            Supply::Sideboard => true,
        }
    }
}

/// A menu button that starts a deck.
#[derive(Component)]
pub(crate) enum NewDeck {
    Empty,
    /// Around a card.
    Around,
    /// For a sealed game.
    Pool,
}

fn start_new_deck(
    pressed: Query<(&Interaction, &NewDeck), Changed<Interaction>>,
    mut to_build: ResMut<ToBuild>,
    mut next: ResMut<NextState<AppState>>,
) {
    if let Some((_, new)) = pressed.iter().find(|(i, _)| **i == Interaction::Pressed) {
        *to_build = match new {
            NewDeck::Empty => ToBuild::New,
            NewDeck::Around => ToBuild::Around,
            NewDeck::Pool => ToBuild::Pool,
        };
        next.set(AppState::DeckBuilder);
    }
}

/// The deck being built, and what is on the screen beside it.
#[derive(Resource, Default)]
struct Bench {
    /// Still to be opened, while the cards are being read.
    opening: Option<ToBuild>,
    name: String,
    deck: Deck,
    past: Vec<Deck>,
    future: Vec<Deck>,
    /// It began as a famous one: back is to where they are.
    famous: bool,
    /// The name it is saved under.
    saved: Option<String>,
    /// The name and cards as last saved or opened.
    clean: (String, Deck),
    /// Show the sideboard, and put cards in it, rather than the deck.
    side: bool,
    seek: Seek,
    filter: Filter,
    /// A card has been taken since the search was typed: the next letter
    /// starts another.
    taken: bool,
    /// Leave out what the deck can't have.
    legal: bool,
    /// It is between two games of a match, or a draft and one: the deck and
    /// its sideboard are all the cards there are.
    between: Option<Between>,
    /// The pool is this one, whose matches are played with the deck
    /// (`crate::runs`), or the adventure's. It is kept there as it is built.
    run: Option<Kept>,
    /// Keep to the pool of cards the deck is built from, if it has one: they
    /// go from its sideboard to it and back.
    pool: bool,
    /// Who can help with it.
    advisor: Option<net::Advisor>,
    /// The cards that they had it take.
    tried: Vec<&'static str>,
    /// Its help has been asked for, and it is thinking of some.
    help: bool,
    thinking: bool,
    rating: Option<net::Rating>,
    /// What was last looked for, and what there is of it.
    asked: Option<Asked>,
    found: Vec<&'static Card>,
    page: usize,
    /// How many there is room for.
    per_page: usize,
    ruling: Ruling,
    /// In Commander.
    bracket: Option<Verdict>,
    combos: std::sync::Arc<crabomination::combos::Found>,
    /// What those, and the net's advice, are of.
    judged: Option<(Deck, MatchFormat, bool)>,
    /// The deck as our table last had it from us, done or not.
    shared: Deck,
    /// The games played of those the deck is tested in, while it is.
    #[cfg(not(target_arch = "wasm32"))]
    testing: Option<(u32, u32)>,
    /// The last that was to be built around a card, and its deck while it is being built.
    planned: Option<around::Plan>,
    building: Option<around::Work>,
    /// How the last thing done went.
    said: String,
    over: Option<Over>,
}

/// Whose pool of cards it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kept {
    Run(u64),
    Adventure,
}

#[derive(Default)]
struct Between {
    /// The game to come, and how the match stands.
    line: String,
    /// The match is at a table online, where the deck goes back to. One
    /// against a bot goes on from here.
    online: bool,
    /// It is of what was drafted or opened there, and once it is done its
    /// player is ready.
    drafted: bool,
    /// The table's code, and our deck as it has it, to change; or the pool to
    /// build one from.
    code: String,
    had: String,
    /// It is the pool: the table has no deck of ours yet, and there may be none
    /// to give it for a while.
    pool: bool,
}

impl Between {
    fn is_of(&self, code: &str, had: &str) -> bool {
        self.code == code && self.had == had
    }
}

/// A deck for our table as we left it, after the table's code and what it had of
/// it then ([`Between::had`]): for when we are back from a look at the table, or have the
/// connection back. The server has one of what was drafted or opened too, for
/// when the game was closed ([`DraftStage::Built::begun`]).
#[derive(Resource, Default)]
struct Unfinished(Option<(String, String, Deck)>);

/// What a click on a card is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Seek {
    #[default]
    Cards,
    Commander,
    Partner,
    /// The one to build a deck around.
    Around,
}

/// Over the rest of the screen.
#[derive(Clone, PartialEq, Debug)]
enum Over {
    /// The first so many cards of a shuffled deck.
    Hand { library: Vec<&'static str>, drawn: usize, first: bool },
    /// Leaving, with something unsaved.
    Leaving,
    /// Which set to open a pool of.
    Pool,
    /// Which cards to play with.
    Cards,
    /// Which set to show the cards of.
    Sets,
    /// How to search.
    Tips,
    /// Which picture a card has.
    Art(&'static str),
    /// A deck to be built around a card, or just built.
    Around(around::Plan),
    /// The versions of the deck there are.
    Versions(versions::Versions),
    /// What makes the deck's bracket, and how likely it is to win a game with
    /// so many stock decks at the table, once it can be played.
    Strength { bracket: Verdict, wins: Option<f32> },
    /// The combos there are in it, or nearly.
    Combos(combos::Combos),
    /// How the deck does when bots play it ([`trial`]).
    #[cfg(not(target_arch = "wasm32"))]
    Trial,
}

#[derive(PartialEq)]
struct Asked {
    filter: Filter,
    seek: Seek,
    legal: bool,
    format: MatchFormat,
    /// Whose partner, if it is one that is looked for.
    leader: Option<&'static str>,
    identity: Option<ColorSet>,
    /// The pool to keep to.
    pool: Option<Vec<&'static str>>,
    /// What the net has to go by, when they are in its order.
    advised: Option<Deck>,
}

/// How far back Undo goes.
const PAST: usize = 200;

impl Bench {
    fn part(&self) -> Part {
        if self.side { Part::Side } else { Part::Main }
    }

    /// Change the deck, so that it can be undone.
    fn change(&mut self, change: impl FnOnce(&mut Deck)) {
        let before = self.deck.clone();
        change(&mut self.deck);
        if self.deck != before {
            self.past.push(before);
            if self.past.len() > PAST {
                self.past.remove(0);
            }
            self.future.clear();
        }
    }

    /// What there is to say about it in Commander.
    fn strength(&self, cards: &Cards) -> Option<Over> {
        Some(Over::Strength { bracket: self.bracket.clone()?, wins: self.wins(cards) })
    }

    /// Its chance in a Commander game against stock decks, once it can be
    /// played.
    fn wins(&self, cards: &Cards) -> Option<f32> {
        self.ruling.is_ready().then(|| net::wins(&self.deck, cards))
    }

    fn net(&self) -> Option<&net::Net> {
        self.advisor.as_ref()?.net()
    }

    /// Where the deck's cards come from.
    fn supply(&self, format: MatchFormat) -> Supply {
        let limited = deck::is_limited(format);
        match self.between.is_some() || self.run.is_some() || self.pool && self.deck.has_pool(format) {
            false => Supply::Any,
            true if limited => Supply::Pool,
            true => Supply::Sideboard,
        }
    }

    fn pooled(&self, format: MatchFormat) -> bool {
        self.supply(format) != Supply::Any
    }

    /// One less of a card. A pool gets it back.
    fn take_out(&mut self, parts: &[Part], name: &'static str, format: MatchFormat) {
        let pooled = self.supply(format).holds(deck::is_basic(name));
        let parts = match pooled {
            true if parts == [Part::Commander] => parts,
            true => &[Part::Main, Part::Commander],
            false => parts,
        };
        self.change(|deck| {
            if parts.iter().any(|part| deck.remove(*part, name)) && pooled {
                deck.add(Part::Side, name);
            }
        });
    }

    /// One more of a card, if the deck may have it.
    fn add(&mut self, part: Part, card: &Card, format: MatchFormat) {
        let supply = self.supply(format);
        if supply.holds(card.basic) {
            if self.deck.copies(Part::Side, card.name) == 0 {
                let what = if supply == Supply::Pool { "pool" } else { "sideboard" };
                self.said = format!("Your {what} has no more of {}.", card.name);
            }
            return self.change(|deck| {
                if deck.remove(Part::Side, card.name) {
                    deck.add(Part::Main, card.name);
                }
            });
        }
        let copies = self.deck.copies_in_all(card.name);
        if self.legal && !card.may_have(copies + 1, format) {
            let already = if copies == 1 { "has one".into() } else { format!("already has {copies}") };
            self.said = format!("The deck {already} {}, and can't have more.", card.name);
            return;
        }
        self.change(|deck| deck.add(part, card.name));
    }

    /// There is something to lose.
    fn unsaved(&self) -> bool {
        let (name, deck) = &self.clean;
        !self.deck.is_as(deck) || !self.deck.is_empty() && self.name.trim() != name
    }

    fn save(&mut self) -> Result<(), String> {
        if self.deck.is_empty() {
            return Err("There is nothing to save yet.".into());
        }
        let name = crate::saved_decks::save_as(&self.name, &self.deck.list(), self.saved.as_deref())?;
        self.said = format!("Saved as \"{name}\".");
        self.clean = (name.clone(), self.deck.clone());
        self.saved = Some(name.clone());
        self.name = name;
        Ok(())
    }

    /// Six packs of `set`, to build a deck from. What was here is another deck.
    fn open_pool(&mut self, set: SealedSet) -> Result<Run, String> {
        use crabomination::selfplay::{SEALED_PACKS, sealed_pool_of};
        if self.unsaved() {
            self.save()?;
        }
        self.deck = Deck::from_pool(&sealed_pool_of(set, rand::random(), SEALED_PACKS));
        self.name = crate::saved_decks::new_name(&format!("{} Sealed", set.title()));
        (self.saved, self.clean, self.past, self.future) = Default::default();
        self.side = false;
        self.filter = Filter { order: Order::Net, ..default() };
        self.said = format!("You opened {}.", count(self.deck.side_size(), "card"));
        Ok(Run::sealed(set, self.name.clone(), self.deck.list()))
    }

    fn pages(&self) -> usize {
        self.found.len().div_ceil(self.per_page.max(1)).max(1)
    }

    fn draw_hand(&mut self) {
        self.over = Some(Over::Hand { library: self.deck.shuffled(), drawn: HAND, first: rand::random() });
    }
}

/// Something to do. Buttons carry one.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Act {
    /// Put one in the part of the deck that shows, or make it the commander
    /// if that is what is looked for.
    Add(&'static str),
    /// Take one out again.
    TakeBack(&'static str),
    More(Part, &'static str),
    Less(Part, &'static str),
    /// One of them, from the deck to the sideboard or back.
    Swap(Part, &'static str),
    /// Read this unknown line as that card, or strike it.
    Mend(usize, &'static str),
    Strike(usize),
    Seek(Seek),
    ShowSide(bool),
    Color(Mana),
    Colorless,
    Kind(Kind),
    Value(usize),
    Rarity(Rarity),
    /// Choose a set to show the cards of; just that one's, or all.
    ChooseSet,
    OfSet(Option<&'static str>),
    /// Show how to search, and search for one of the examples.
    Tips,
    Try(&'static str),
    /// Choose a card's picture: that of the printing at this place, or the
    /// usual one. [`art::act`] does the rest.
    ChooseArt(&'static str),
    Art(usize),
    UsualArt,
    TurnArt(i32),
    Order(Order),
    Legal,
    Pool,
    ClearFilter,
    Turn(i32),
    SuggestLands,
    /// Have the net finish the deck, or improve on it.
    Help,
    /// Build one from the pool as a bot would, for the commanders there are.
    BuildForThem,
    /// Tell what makes the bracket, and the chance to win.
    Strength,
    /// Tell of the deck's combos.
    Combos(combos::Step),
    /// Have bots play it, show how that goes, and stop them ([`trial`]).
    #[cfg(not(target_arch = "wasm32"))]
    Test,
    #[cfg(not(target_arch = "wasm32"))]
    ShowTest,
    #[cfg(not(target_arch = "wasm32"))]
    StopTest,
    /// Choose a pool to open, and open it.
    ChoosePool,
    /// Of the set that is picked ([`MenuFields::set`]).
    OpenPool,
    /// Choose the cards that Constructed is played with.
    ChooseCards,
    PlayWith(MatchFormat),
    /// Build a deck around a card.
    Around(around::Step),
    /// Look at the versions of the deck, and go back to one.
    Versions(versions::Step),
    Undo,
    Redo,
    Copy,
    Paste,
    Hand,
    DrawCard,
    /// Of the opening hand: whether to keep it.
    #[cfg(not(target_arch = "wasm32"))]
    Keep(bool),
    #[cfg(not(target_arch = "wasm32"))]
    PlayItMore,
    Save,
    Play,
    Leave,
    SaveAndLeave,
    LeaveAnyway,
    CloseOver,
}

#[derive(Message)]
struct Do(Act);

/// The two fields on the screen.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum Field {
    Name,
    Search,
}

fn enter(
    mut bench: ResMut<Bench>,
    mut to_build: ResMut<ToBuild>,
    mut fields: ResMut<MenuFields>,
    series: Option<Res<Series>>,
    lobby: Res<LobbyState>,
    runs: Res<Runs>,
) {
    #[cfg(not(target_arch = "wasm32"))]
    cards::start();
    *bench = Bench { opening: Some(std::mem::take(&mut to_build)), legal: true, pool: true, ..default() };
    if let (Some(ToBuild::Run | ToBuild::Drafted), Some(run)) = (&bench.opening, runs.opened()) {
        fields.format = run.format();
        bench.run = Some(Kept::Run(run.id));
    }
    if matches!(bench.opening, Some(ToBuild::Adventure)) {
        (fields.format, bench.run) = (crate::adventure::FORMAT, Some(Kept::Adventure));
    }
    if matches!(bench.opening, Some(ToBuild::Sideboard)) {
        // The screen has other buttons then, before there are any cards.
        let (format, between) = match (&lobby.joined, series) {
            (Some((info, me)), _) => {
                let line = match (&info.series, &info.draft) {
                    (Some(now), _) => game_line(&now.standing, *me, &[]),
                    (None, Some(DraftStage::Built { .. })) if info.format == LobbyFormat::Sealed => "Your packs".into(),
                    (None, Some(DraftStage::Built { .. })) => "Your draft".into(),
                    // `lobby_ui` is about to say what became of it.
                    (None, _) => String::new(),
                };
                let drafted = matches!(info.draft, Some(DraftStage::Built { .. })) && info.series.is_none();
                let had = match (&info.series, &info.draft) {
                    (Some(now), _) => now.your_deck.clone(),
                    (None, Some(DraftStage::Built { your_deck, .. })) => your_deck.clone(),
                    (None, _) => String::new(),
                };
                let (code, pool) = (info.code.clone(), unbuilt_pool(info).is_some());
                (info.into(), Between { line, online: true, drafted, code, had, pool })
            }
            (None, series) => {
                let (format, line) = series.map_or((fields.format, String::new()), |s| (s.format, s.coming()));
                (format, Between { line, ..Between::default() })
            }
        };
        (fields.format, bench.between) = (format, Some(between));
    }
}

/// Whether a card of that name is one of those `typed` finds, in the deck
/// builder's search (`query`): by its name alone while the cards aren't read.
pub(crate) fn search_cards(typed: &str) -> impl Fn(&str) -> bool {
    let search = query::Search::read(typed);
    let words = crabomination::decklist::fold_name(typed);
    move |name| match cards::ready().and_then(|cards| cards.get(name)) {
        Some(card) => search.finds(card),
        None => {
            let name = crabomination::decklist::fold_name(name);
            words.split_whitespace().all(|word| name.contains(word))
        }
    }
}

/// The names of the first `most` cards `typed` finds, the closest first: none
/// while the cards aren't read.
pub(crate) fn find_cards(typed: &str, most: usize) -> Vec<&'static str> {
    let filter = cards::Filter { text: typed.into(), order: cards::Order::Name, ..Default::default() };
    let found = cards::ready().map(|cards| cards.find(&filter, |_| true)).unwrap_or_default();
    found.into_iter().take(most).map(|card| card.name).collect()
}

/// Have the cards read for [`search_cards`]; whether they are.
pub(crate) fn cards_ready() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    cards::start();
    cards::ready().is_some()
}

/// Read them here and now, which takes a moment: a browser has no threads for it.
pub(crate) fn read_cards() {
    cards::read_now();
}

/// The pool we opened at our table, while the table has no deck of it from us.
pub(crate) fn unbuilt_pool(info: &LobbyInfo) -> Option<&str> {
    match &info.draft {
        Some(DraftStage::Built { your_deck, .. }) if info.series.is_none() => {
            let list = crabomination::decklist::parse_decklist(your_deck);
            (list.main.is_empty() && !list.sideboard.is_empty()).then_some(your_deck)
        }
        _ => None,
    }
}

/// How far we had come with a deck when we were last at our table, if the table
/// doesn't have it yet.
pub(crate) fn begun(lobby: &LobbyState) -> Option<&str> {
    match &lobby.joined.as_ref()?.0 {
        LobbyInfo { series: None, draft: Some(DraftStage::Built { begun, .. }), .. } if !begun.is_empty() => Some(begun),
        _ => None,
    }
}

/// Open the deck once there are cards to open it with.
fn load(
    mut bench: ResMut<Bench>,
    unfinished: Res<Unfinished>,
    mut fields: ResMut<MenuFields>,
    series: Option<Res<Series>>,
    lobby: Res<LobbyState>,
    (runs, adventure): (Res<Runs>, Res<Adventure>),
    mut todo: MessageWriter<Do>,
    mut waited: Local<u32>,
) {
    if bench.opening.is_none() {
        *waited = 0;
        return;
    }
    *waited += 1;
    // In a browser the read holds everything up: not before the screen has
    // been drawn, saying so.
    if cfg!(target_arch = "wasm32") && *waited > 3 {
        cards::read_now();
    }
    if cards::ready().is_none() {
        return;
    }
    if matches!(bench.opening, Some(ToBuild::Sideboard)) {
        let bench = &mut *bench;
        let between = bench.between.as_ref().filter(|b| b.online);
        let (drafted, pool) = between.map_or((false, false), |b| (b.drafted, b.pool));
        bench.deck = match (between, series) {
            (Some(between), _) => Deck::read(&between.had),
            (None, Some(series)) => Deck::of_match(series.yours()),
            (None, None) => Deck::default(),
        };
        bench.shared = bench.deck.clone();
        if pool {
            bench.filter.order = Order::Net;
        }
        // What the lobby says of it is from when the table last changed.
        let ours = unfinished.0.as_ref().filter(|(code, had, _)| between.is_some_and(|b| b.is_of(code, had)));
        let begun = begun(&lobby).filter(|_| drafted);
        if let Some(begun) = begun {
            bench.shared = Deck::read(begun);
        }
        if let Some((.., deck)) = ours {
            bench.deck = deck.clone();
        } else if begun.is_some() {
            bench.deck = bench.shared.clone();
            bench.said = "Here is your deck as you left it.".into();
        } else if pool {
            bench.said = format!("You opened {}.", count(bench.deck.side_size(), "card"));
        }
        if fields.format.is_commander() && bench.deck.pile(Part::Commander).is_empty() {
            bench.seek = Seek::Commander;
        }
        bench.opening = None;
        return;
    }
    if matches!(bench.opening, Some(ToBuild::Run | ToBuild::Drafted)) {
        if let Some(run) = runs.opened() {
            (bench.name, bench.deck) = (run.name.clone(), Deck::read(&run.deck));
            // It is with the saved ones since it was first played.
            let saved = crate::saved_decks::find(&run.name).map(|deck| (deck.name, Deck::read(&deck.text)));
            if let Some((name, deck)) = saved.filter(|(_, deck)| deck.pool(false) == bench.deck.pool(false)) {
                (bench.saved, bench.clean) = (Some(name.clone()), (name, deck));
            }
        }
        if bench.deck.size() == 0 {
            bench.filter.order = Order::Net;
        }
        if fields.format.is_commander() && bench.deck.pile(Part::Commander).is_empty() {
            bench.seek = Seek::Commander;
        }
        bench.said = match bench.opening {
            Some(ToBuild::Drafted) => "This is the deck a bot would build of your picks. Change what you like.",
            _ => "Here is your pool as you left it.",
        }
        .into();
        bench.opening = None;
        return;
    }
    if matches!(bench.opening, Some(ToBuild::Adventure)) {
        if let Some(journey) = adventure.journey() {
            (bench.name, bench.deck) = (journey.name.clone(), Deck::read(&journey.deck));
        }
        bench.said = "The cards you have are beside the deck, and basic lands are free.".into();
        bench.opening = None;
        return;
    }
    if matches!(bench.opening, Some(ToBuild::Versions(_))) {
        todo.write(Do(Act::Versions(versions::Step::Show)));
    }
    let hands = matches!(bench.opening, Some(ToBuild::Hands));
    let opening = if hands { Some(crate::dealing::chosen_deck(&fields)) } else { bench.opening.clone() };
    bench.opening = None;
    // What isn't to be had elsewhere is there to lose from the start.
    let kept = matches!(opening, Some(ToBuild::Saved(_) | ToBuild::Versions(_) | ToBuild::Famous { .. }));
    bench.famous = matches!(opening, Some(ToBuild::Famous { .. }));
    let (name, saved, list) = match opening {
        Some(ToBuild::Saved(deck) | ToBuild::Versions(deck)) => (deck.name.clone(), Some(deck.name), deck.text),
        Some(ToBuild::List { name, text }) => (name.unwrap_or_default(), None, text),
        Some(ToBuild::Famous { name, text }) => (name, None, text),
        Some(ToBuild::Pool) => {
            bench.over = Some(Over::Pool);
            Default::default()
        }
        Some(ToBuild::Around) => {
            bench.seek = Seek::Around;
            Default::default()
        }
        Some(
            ToBuild::New
            | ToBuild::Hands
            | ToBuild::Sideboard
            | ToBuild::Run
            | ToBuild::Drafted
            | ToBuild::Adventure,
        )
        | None => Default::default(),
    };
    let deck = Deck::read(&list);
    bench.clean = if kept { (name.clone(), deck.clone()) } else { Default::default() };
    fields.format = format_for(&deck, &fields);
    if fields.format.is_commander() && deck.is_empty() && bench.seek != Seek::Around {
        bench.seek = Seek::Commander;
    }
    (bench.name, bench.saved, bench.deck) = (name, saved, deck);
    if hands {
        bench.draw_hand();
    }
}

/// The format to build `deck` for: the menu's, unless it plainly is another's.
fn format_for(deck: &Deck, menu: &MenuFields) -> MatchFormat {
    // Nobody builds a deck to have drafted it, and any other would do for one.
    let kind = if menu.kind == CommanderKind::Draft { CommanderKind::Commander } else { menu.kind };
    if !deck.pile(Part::Commander).is_empty() {
        // Of the kind it is a deck for, if that can be told.
        let mut kinds = std::iter::once(kind).chain(CommanderKind::ALL).map(MatchFormat::Commander);
        return kinds.find(|format| deck.ruling(*format).is_ready()).unwrap_or(MatchFormat::Commander(kind));
    }
    let constructed = MatchFormat::Constructed(menu.pool);
    match menu.format {
        MatchFormat::Commander(_) => {
            let pools = std::iter::once(constructed).chain(CardPool::ALL.map(MatchFormat::Constructed));
            pools.into_iter().find(|format| deck.ruling(*format).is_ready()).unwrap_or(MatchFormat::Commander(kind))
        }
        format => format,
    }
}

fn typed(fields: Query<(&TextField, &Field), Changed<TextField>>, mut bench: ResMut<Bench>) {
    for (field, which) in &fields {
        match which {
            Field::Name if bench.name != field.text => bench.name = field.text.clone(),
            Field::Search if bench.filter.text != field.text => bench.filter.text = field.text.clone(),
            _ => {}
        }
    }
}

/// A click does what the button says. A right-click on a card is the way back
/// from a click on it, and the wheel's shows its pictures.
fn press(mouse: Res<ButtonInput<MouseButton>>, buttons: Query<(Ref<Interaction>, &Act)>, mut todo: MessageWriter<Do>) {
    let right = mouse.just_pressed(MouseButton::Right);
    let middle = cfg!(not(target_arch = "wasm32")) && mouse.just_pressed(MouseButton::Middle);
    for (interaction, act) in &buttons {
        if *interaction == Interaction::Pressed && interaction.is_changed() {
            todo.write(Do(*act));
        } else if right && *interaction != Interaction::None {
            match *act {
                Act::Add(name) => _ = todo.write(Do(Act::TakeBack(name))),
                Act::More(part, name) => _ = todo.write(Do(Act::Less(part, name))),
                _ => {}
            }
        } else if middle && *interaction != Interaction::None && let Act::Add(name) | Act::More(_, name) = *act {
            todo.write(Do(Act::ChooseArt(name)));
        }
    }
}

/// Typing goes to the search wherever the pointer is. Before the fields read
/// the keyboard, so that the first letter goes there too.
fn keys(
    mut events: MessageReader<KeyboardInput>,
    held: Res<ButtonInput<KeyCode>>,
    mut fields: Query<(Entity, &Field, &mut TextField)>,
    mut focus: ResMut<FieldFocus>,
    mut bench: ResMut<Bench>,
    mut todo: MessageWriter<Do>,
) {
    // The table's chat has the keyboard.
    if focus.0.is_some_and(|e| !fields.contains(e)) {
        events.clear();
        return;
    }
    let Some((search, _, mut text)) = fields.iter_mut().find(|(_, f, _)| **f == Field::Search) else { return };
    let ctrl = held.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight]);
    let shift = held.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    for key in events.read().filter(|k| k.state.is_pressed()) {
        let typing = focus.0.is_some();
        let act = match &key.logical_key {
            // The field's own way out comes first.
            Key::Escape if typing => continue,
            Key::Escape if matches!(&bench.over, Some(Over::Combos(shown)) if shown.about.is_some()) => {
                Act::Combos(combos::Step::Back)
            }
            Key::Escape if bench.over.is_some() => Act::CloseOver,
            Key::Escape if bench.seek != Seek::Cards => Act::Seek(Seek::Cards),
            Key::Escape => Act::Leave,
            _ if bench.over.is_some() || bench.opening.is_some() => continue,
            Key::PageDown => Act::Turn(1),
            Key::PageUp => Act::Turn(-1),
            Key::ArrowRight if !typing => Act::Turn(1),
            Key::ArrowLeft if !typing => Act::Turn(-1),
            Key::Character(c) if ctrl => match c.to_lowercase().as_str() {
                "z" if shift => Act::Redo,
                "z" => Act::Undo,
                "y" => Act::Redo,
                "s" => Act::Save,
                "v" if !typing => Act::Paste,
                _ => continue,
            },
            Key::Character(_) => {
                let at = *focus.0.get_or_insert(search);
                if at == search && bench.taken {
                    text.text.clear();
                    bench.taken = false;
                }
                continue;
            }
            Key::Backspace | Key::Space if bench.taken => {
                bench.taken = false;
                continue;
            }
            _ => continue,
        };
        todo.write(Do(act));
    }
}

/// What the server has to say while we are here: who has left, or that we
/// can't say so much at once. The table says it too, once we are back.
fn hear_server(lobby: Res<LobbyState>, mut bench: ResMut<Bench>, mut last: Local<Option<String>>) {
    if *last == lobby.last_error || bench.between.as_ref().is_none_or(|b| !b.online) {
        return;
    }
    let was = std::mem::replace(&mut *last, lobby.last_error.clone());
    match &lobby.last_error {
        Some(problem) => bench.said = sentence(problem),
        None if was.is_some_and(|was| bench.said == sentence(&was)) => bench.said.clear(),
        None => {}
    }
}

/// Keep the deck for our table as it is now, and let the server know, at most
/// once a second, if it is one of what we drafted or opened: it is there to come
/// back to, and if there is a time limit it is finished when that is up.
fn share(
    mut bench: ResMut<Bench>,
    mut unfinished: ResMut<Unfinished>,
    lobby: Res<LobbyState>,
    link: Res<ServerLink>,
    outbox: Option<Res<NetOutbox>>,
    next: Res<NextState<AppState>>,
    time: Res<Time<Real>>,
    mut wait: Local<f32>,
) {
    *wait = (*wait - time.delta_secs()).max(0.0);
    let Some(between) = bench.between.as_ref().filter(|b| b.online && bench.opening.is_none()) else { return };
    if !unfinished.0.as_ref().is_some_and(|(code, had, deck)| between.is_of(code, had) && bench.deck.is_as(deck)) {
        unfinished.0 = Some((between.code.clone(), between.had.clone(), bench.deck.clone()));
    }
    if !between.drafted || !link.has_deck_limit() || bench.deck.is_as(&bench.shared) {
        return;
    }
    // The last change before time is up, or before we leave, doesn't wait.
    let hurry = lobby.deck_seconds(Instant::now()) == Some(0) || !matches!(*next, NextState::Unchanged);
    if let Some(outbox) = outbox.filter(|_| hurry || *wait == 0.0) {
        outbox.submit_msg(ClientMsg::DeckSoFar { decklist: bench.deck.list() });
        bench.shared = bench.deck.clone();
        *wait = 1.0;
    }
}

/// Into the game with the deck.
#[derive(bevy::ecs::system::SystemParam)]
struct Leaving<'w, 's> {
    commands: Commands<'w, 's>,
    next: ResMut<'w, NextState<AppState>>,
    pending: ResMut<'w, PendingNetMode>,
    menu: ResMut<'w, MenuStatus>,
    series: Option<ResMut<'w, Series>>,
    lobby: Res<'w, LobbyState>,
    outbox: Option<Res<'w, NetOutbox>>,
    runs: ResMut<'w, Runs>,
    history: Res<'w, MatchHistory>,
    #[cfg(not(target_arch = "wasm32"))]
    trial: ResMut<'w, trial::Trial>,
    #[cfg(not(target_arch = "wasm32"))]
    practice: ResMut<'w, keep::Practice>,
}

impl Leaving<'_, '_> {
    /// Back where the player came from.
    fn home(&mut self) {
        self.next.set(match self.runs.opened() {
            _ if self.lobby.joined.is_some() => AppState::Lobby,
            Some(run) if run.is_on() => AppState::Run,
            _ => AppState::Menu,
        });
    }

    /// The same, from a deck that may be one of the famous.
    fn home_from(&mut self, bench: &Bench) {
        match bench.famous && self.lobby.joined.is_none() {
            true => self.next.set(AppState::Famous),
            false => self.home(),
        }
    }

    /// The same, from the pool that is `kept`.
    fn back(&mut self, kept: Option<Kept>) {
        match kept {
            Some(Kept::Adventure) => self.next.set(AppState::Adventure),
            _ => self.home(),
        }
    }
}

#[derive(Component)]
struct Pasted(Incoming);

fn act(
    mut todo: MessageReader<Do>,
    mut entered: MessageReader<FieldEntered>,
    fields: Query<&Field>,
    mut focus: ResMut<FieldFocus>,
    mut bench: ResMut<Bench>,
    mut menu: ResMut<MenuFields>,
    mut clipboard: ResMut<Clipboard>,
    mut leaving: Leaving,
) {
    let mut acts: Vec<Act> = todo.read().map(|Do(act)| *act).collect();
    // Enter takes the first card found, and stays for another.
    for FieldEntered(field) in entered.read() {
        if fields.get(*field) == Ok(&Field::Search) {
            focus.0 = Some(*field);
            acts.extend(bench.found.first().filter(|_| !bench.filter.text.is_empty()).map(|c| Act::Add(c.name)));
        }
    }
    if acts.is_empty() {
        return;
    }
    let Some(cards) = cards::ready().filter(|_| bench.opening.is_none()) else {
        if acts.contains(&Act::Leave) {
            leaving.back(bench.run);
        }
        return;
    };
    for act in acts {
        bench.said.clear();
        if let Act::PlayWith(format) = act {
            menu.play_with(format);
        }
        do_one(act, &mut bench, cards, &menu, &mut clipboard, &mut leaving);
    }
}

fn do_one(
    act: Act,
    bench: &mut Bench,
    cards: &Cards,
    menu: &MenuFields,
    clipboard: &mut Clipboard,
    leaving: &mut Leaving,
) {
    if let Some(between) = &bench.between {
        match act {
            Act::Play => return play_on(between.online, between.drafted, bench, cards, menu, leaving),
            Act::SaveAndLeave if between.online => return play_on(true, false, bench, cards, menu, leaving),
            // Nothing is lost on the way to the table and back ([`share`]).
            Act::Leave if between.pool => {
                if import_deck(&bench.deck.list(), menu.format).is_ok() {
                    return play_on(true, false, bench, cards, menu, leaving);
                }
                return leaving.home();
            }
            // The table is still there: only what was changed is lost.
            Act::Leave if between.online && bench.deck.is_as(&Deck::read(&between.had)) => return leaving.home(),
            Act::Leave => return bench.over = Some(Over::Leaving),
            // Then there is nothing to come back to, nor to finish.
            Act::LeaveAnyway if between.online => {
                bench.deck = Deck::read(&between.had);
                return leaving.home();
            }
            // There is no other deck to be had, nor another kind of it.
            Act::Save | Act::Paste | Act::ChoosePool | Act::ChooseCards | Act::SaveAndLeave | Act::Around(_) => return,
            _ => {}
        }
    }
    if let Some(kept) = bench.run {
        match act {
            Act::Play => return play_run(kept, bench, menu, leaving),
            // It is kept as it is ([`keep_run`]).
            Act::Leave | Act::LeaveAnyway => return leaving.back(bench.run),
            Act::Paste | Act::ChoosePool | Act::OpenPool | Act::Around(_) => {
                return bench.said = "Only the cards you have can go in this deck.".into();
            }
            _ => {}
        }
    }
    match act {
        Act::Add(name) => {
            let Some(card) = cards.get(name) else { return };
            if bench.seek == Seek::Around {
                around::act(around::Step::Card(name), bench, cards, menu.format);
            } else if bench.seek != Seek::Cards {
                let kind = menu.format.commander().unwrap_or_default();
                let pooled = bench.supply(menu.format) == Supply::Pool;
                bench.change(|deck| deck.lead_with(card, cards, kind, pooled));
                bench.seek = Seek::Cards;
                // It was a commander's name that was searched for.
                bench.filter.text.clear();
            } else {
                let part = bench.part();
                bench.add(part, card, menu.format);
                bench.taken = !bench.filter.text.is_empty();
            }
        }
        Act::TakeBack(name) => {
            let parts = [bench.part(), Part::Main, Part::Side, Part::Commander];
            bench.take_out(&parts, name, menu.format);
        }
        Act::More(part, name) => {
            if let Some(card) = cards.get(name) {
                bench.add(part, card, menu.format);
            }
        }
        Act::Less(part, name) => bench.take_out(&[part], name, menu.format),
        Act::Swap(from, name) => {
            let to = if from == Part::Side { Part::Main } else { Part::Side };
            bench.change(|deck| {
                if deck.remove(from, name) {
                    deck.add(to, name);
                }
            });
        }
        Act::Mend(i, name) => bench.change(|deck| {
            if i < deck.unknown.len() {
                for _ in 0..deck.unknown.remove(i).count {
                    deck.add(Part::Main, name);
                }
            }
        }),
        Act::Strike(i) => bench.change(|deck| {
            if i < deck.unknown.len() {
                deck.unknown.remove(i);
            }
        }),
        Act::Seek(seek) => {
            (bench.seek, bench.over, bench.building) = (seek, None, None);
            if seek != Seek::Cards {
                bench.filter = Filter { order: bench.filter.order, ..default() };
            }
        }
        Act::ShowSide(side) => bench.side = side,
        Act::Color(c) => {
            let colors = &mut bench.filter.colors;
            if colors.contains(c) { colors.remove(c) } else { colors.insert(c) }
        }
        Act::Colorless => bench.filter.colorless ^= true,
        Act::Kind(kind) => bench.filter.kinds ^= kind.bit(),
        Act::Value(v) => bench.filter.values ^= 1 << v,
        Act::Rarity(rarity) => bench.filter.rarities ^= cards::rarity_bit(rarity),
        Act::ChooseSet => bench.over = Some(Over::Sets),
        Act::OfSet(set) => (bench.filter.set, bench.over) = (set, None),
        Act::Tips => bench.over = Some(Over::Tips),
        Act::ChooseArt(name) => bench.over = Some(Over::Art(name)),
        Act::Art(_) | Act::UsualArt | Act::TurnArt(_) => {}
        Act::Try(search) => (bench.filter.text, bench.over) = (search.into(), None),
        Act::Order(order) => bench.filter.order = order,
        Act::Legal => bench.legal ^= true,
        Act::Pool => bench.pool ^= true,
        Act::ClearFilter => bench.filter = Filter { order: bench.filter.order, ..default() },
        Act::Turn(by) => {
            let last = bench.pages() - 1;
            bench.page = bench.page.saturating_add_signed(by as isize).min(last);
        }
        Act::SuggestLands => bench.change(|deck| deck.suggest_lands(cards, menu.format)),
        Act::Help => bench.help = !bench.thinking,
        Act::BuildForThem => {
            let who = bench.deck.makes(Part::Commander, cards);
            let made = crabomination::command_draft::build_for(&bench.deck.all_makes(cards), &who);
            if made.commanders.is_empty() {
                bench.said = "Those two can't lead a deck together.".into();
            } else {
                bench.change(|deck| deck.rebuild_pod(&made));
                let leads: Vec<_> = made.commanders.iter().map(|make| make().name).collect();
                bench.said = format!("A deck for {}, of the best you have for it.", leads.join(" and "));
                bench.seek = Seek::Cards;
            }
        }
        Act::Strength => bench.over = bench.strength(cards),
        Act::Combos(step) => combos::act(step, bench),
        #[cfg(not(target_arch = "wasm32"))]
        Act::ShowTest if bench.testing.is_some() => bench.over = Some(Over::Trial),
        #[cfg(not(target_arch = "wasm32"))]
        Act::Test | Act::ShowTest => {
            let list = bench.deck.list();
            // Another time around only when it is asked for: the window tells of the last.
            let shown = act == Act::ShowTest && leaving.trial.is_of(&list, menu.format);
            match if shown { Ok(()) } else { leaving.trial.run(list, &bench.name, menu) } {
                Ok(()) => bench.over = Some(Over::Trial),
                Err(why) => (bench.said, bench.over) = (format!("Bots can't play it yet: {why}."), None),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        Act::StopTest => leaving.trial.stop(bench),
        Act::ChoosePool => bench.over = Some(Over::Pool),
        Act::OpenPool => {
            bench.over = None;
            match bench.open_pool(crate::sets::sealed(menu.set)) {
                Ok(run) => bench.run = Some(Kept::Run(leaving.runs.begin(run))),
                Err(why) => bench.said = why,
            }
        }
        Act::ChooseCards => bench.over = Some(Over::Cards),
        // `act` has seen to it.
        Act::PlayWith(_) => bench.over = None,
        Act::Around(step) => around::act(step, bench, cards, menu.format),
        Act::Versions(step) => versions::act(step, bench, cards, &leaving.history),
        Act::Undo => {
            if let Some(before) = bench.past.pop() {
                let now = std::mem::replace(&mut bench.deck, before);
                bench.future.push(now);
            }
        }
        Act::Redo => {
            if let Some(after) = bench.future.pop() {
                let now = std::mem::replace(&mut bench.deck, after);
                bench.past.push(now);
            }
        }
        Act::Copy => {
            bench.said = if bench.deck.is_empty() {
                "There is nothing to copy yet.".into()
            } else if clipboard.set_text(bench.deck.list()).is_ok() {
                "Copied, for anything that takes a decklist.".into()
            } else {
                "Can't copy it.".into()
            };
        }
        Act::Paste => _ = leaving.commands.spawn(Pasted(Incoming::Clipboard(clipboard.fetch_text()))),
        Act::Hand if bench.deck.pile(Part::Main).is_empty() => {
            bench.said = "There is nothing to draw yet.".into();
        }
        Act::Hand => {
            bench.draw_hand();
            #[cfg(not(target_arch = "wasm32"))]
            leaving.practice.clear();
        }
        #[cfg(not(target_arch = "wasm32"))]
        Act::Keep(keep) => {
            if let Some(Over::Hand { library, first, .. }) = &bench.over {
                let opening = Opening { hand: library.iter().take(HAND).copied().collect(), first: *first };
                leaving.practice.answer(keep, opening, &bench.deck.list(), menu);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        Act::PlayItMore => leaving.practice.go_on(&bench.deck.list(), menu),
        Act::DrawCard => {
            if let Some(Over::Hand { library, drawn, .. }) = &mut bench.over {
                *drawn = (*drawn + 1).min(library.len());
            }
        }
        Act::Save => {
            if let Err(why) = bench.save() {
                bench.said = why;
            }
        }
        Act::Play if bench.deck.is_empty() => bench.said = "There is nothing to play yet.".into(),
        Act::Play => match import_deck(&bench.deck.list(), menu.format) {
            Err(why) => bench.said = format!("It can't be played yet: {}.", why.summary.trim_end_matches('.')),
            // It would be gone after the game otherwise.
            Ok(deck) => match if bench.unsaved() { bench.save() } else { Ok(()) } {
                Err(why) => bench.said = why,
                Ok(()) => {
                    leaving.menu.0.clear();
                    leaving.commands.insert_resource(ImportedDeck { name: bench.name.clone(), ..deck });
                    leaving.pending.0 = Some((NetMode::LocalBot, menu.format));
                    leaving.next.set(AppState::InGame);
                }
            },
        },
        Act::Leave if bench.unsaved() => bench.over = Some(Over::Leaving),
        Act::SaveAndLeave => match bench.save() {
            Ok(()) => leaving.home_from(bench),
            Err(why) => (bench.said, bench.over) = (why, None),
        },
        Act::Leave | Act::LeaveAnyway => leaving.home_from(bench),
        Act::CloseOver => (bench.over, bench.building) = (None, None),
    }
}

/// On to the pool's opponents, with the deck as it is now.
fn play_run(kept: Kept, bench: &mut Bench, menu: &MenuFields, leaving: &mut Leaving) {
    if let Err(why) = import_deck(&bench.deck.list(), menu.format) {
        bench.said = format!("It can't be played yet: {}.", why.summary.trim_end_matches('.'));
        return;
    }
    let Kept::Run(id) = kept else { return leaving.back(Some(kept)) };
    // The pool is done with after its last match, and the deck may not be.
    if let (true, Err(why)) = (bench.unsaved(), bench.save()) {
        bench.said = why;
        return;
    }
    leaving.runs.change(id, |run| run.play_built(bench.name.clone(), bench.deck.list()));
    leaving.next.set(AppState::Run);
}

/// Keep the pool with the deck that is built of it so far.
fn keep_run(bench: Res<Bench>, mut runs: ResMut<Runs>, mut adventure: ResMut<Adventure>) {
    let Some(kept) = bench.run.filter(|_| bench.is_changed() && bench.opening.is_none()) else { return };
    let list = bench.deck.list();
    let name = Some(bench.name.trim()).filter(|name| !name.is_empty());
    let id = match (kept, adventure.journey()) {
        (Kept::Run(id), _) => id,
        (Kept::Adventure, Some(journey)) => {
            if journey.deck != list || name.is_some_and(|name| journey.name != name) {
                let name = name.unwrap_or(&journey.name).to_string();
                adventure.change(|journey| (journey.name, journey.deck) = (name, list));
            }
            return;
        }
        (Kept::Adventure, None) => return,
    };
    if let Some(run) = runs.get(id)
        && (run.deck != list || name.is_some_and(|name| run.name != name))
    {
        let name = name.unwrap_or(&run.name).to_string();
        runs.change(id, |run| (run.name, run.deck) = (name, list));
    }
}

/// Back to the match, with the deck as it is now, and `ready` to play it.
fn play_on(online: bool, ready: bool, bench: &mut Bench, cards: &Cards, menu: &MenuFields, leaving: &mut Leaving) {
    bench.over = None;
    if let Err(why) = import_deck(&bench.deck.list(), menu.format) {
        bench.said = format!("It can't be played yet: {}.", why.summary.trim_end_matches('.'));
        return;
    }
    if online {
        // The server would say so too, but the changes would be gone by then.
        if bench.supply(menu.format) == Supply::Sideboard && bench.deck.side_size() > deck::SIDEBOARD {
            bench.said = format!("It can't be played yet: a sideboard has up to {} cards.", deck::SIDEBOARD);
        } else {
            if let Some(outbox) = &leaving.outbox {
                outbox.submit_msg(ClientMsg::Sideboard { decklist: bench.deck.list() });
                if ready {
                    outbox.submit_msg(ClientMsg::NextGame { ready: true, go_first: true });
                }
            }
            // Not begun any more: they have it.
            bench.shared = bench.deck.clone();
            leaving.home();
        }
        return;
    }
    let Some(series) = &mut leaving.series else { return };
    let [main, side] = [Part::Main, Part::Side].map(|part| bench.deck.makes(part, cards));
    series.play_with(crabomination::series::Deck::new(&main, &side));
    leaving.pending.0 = Some((NetMode::NextGame, menu.format));
    leaving.next.set(AppState::InGame);
}

/// A pasted list takes the place of the deck, and so does a dropped file's
/// ([`crate::deck_drop`]). A browser hands a pasted one over some frames later.
fn paste(
    mut commands: Commands,
    mut pasting: Query<(Entity, &mut Pasted)>,
    #[cfg(not(target_arch = "wasm32"))] dropped: Query<(Entity, &crate::deck_drop::Dropped)>,
    mut bench: ResMut<Bench>,
    mut fields: ResMut<MenuFields>,
) {
    for (entity, mut read) in &mut pasting {
        let list = match read.0.poll() {
            None => continue,
            Some(Got::Soon(what)) => {
                bench.said = what;
                continue;
            }
            Some(Got::List(list)) => Ok(list),
            Some(Got::Not(why)) => Err(why),
        };
        commands.entity(entity).despawn();
        let list = match list {
            Ok(list) => list,
            Err(why) => {
                bench.said = why;
                continue;
            }
        };
        let deck = Deck::read(&list);
        if deck.is_empty() {
            bench.said = "The clipboard has no decklist.".into();
            continue;
        }
        replace_deck(&mut bench, &mut fields, deck, "Pasted");
    }
    #[cfg(not(target_arch = "wasm32"))]
    for (entity, crate::deck_drop::Dropped(read)) in &dropped {
        // Once there is a deck for it to take the place of.
        if bench.opening.is_some() {
            continue;
        }
        commands.entity(entity).despawn();
        match read {
            Err(why) => bench.said.clone_from(why),
            Ok(_) if bench.between.is_some() || bench.run.is_some() => {
                bench.said = "Only the cards you have here can go in this deck.".into();
            }
            Ok(list) => {
                replace_deck(&mut bench, &mut fields, Deck::read(&list.text), "Opened");
                if bench.name.is_empty() {
                    bench.name.clone_from(&list.name);
                }
            }
        }
    }
}

/// Put `deck` in the place of the one being built, saying how it came.
fn replace_deck(bench: &mut Bench, fields: &mut MenuFields, deck: Deck, how: &str) {
    let had = !bench.deck.is_empty();
    fields.format = format_for(&deck, fields);
    bench.said = format!("{how} {}.", count(deck.size(), "card"));
    if had {
        bench.said.push_str(" Undo brings back what was here.");
    }
    bench.seek = Seek::Cards;
    bench.change(|old| *old = deck);
}

/// Find the cards asked for, when that changes.
fn search(mut bench: ResMut<Bench>, fields: Res<MenuFields>) {
    if !bench.is_changed() && !fields.is_changed() {
        return;
    }
    let Some(cards) = cards::ready().filter(|_| bench.opening.is_none()) else { return };
    let format = fields.format;
    let pod = format.is_commander();
    let around = bench.seek == Seek::Around;
    if bench.seek != Seek::Cards && !pod && !around {
        bench.seek = Seek::Cards;
    } else if pod
        && !around
        && bench.asked.as_ref().is_some_and(|last| last.format != format)
        && bench.deck.pile(Part::Commander).is_empty()
    {
        bench.seek = Seek::Commander;
    }
    let leaders = bench.deck.pile(Part::Commander);
    let asked = Asked {
        filter: bench.filter.clone(),
        seek: bench.seek,
        legal: bench.legal,
        format,
        leader: leaders.first().map(|(name, _)| *name).filter(|_| bench.seek == Seek::Partner),
        identity: bench.deck.identity(cards).filter(|_| pod && bench.legal && bench.seek == Seek::Cards),
        pool: (bench.pooled(format) && !around).then(|| bench.deck.pool(bench.supply(format) == Supply::Sideboard)),
        advised: (bench.filter.order == Order::Net && bench.net().is_some()).then(|| bench.deck.clone()),
    };
    if bench.asked.as_ref() == Some(&asked) {
        return;
    }
    let rules = crate::deck_import::rules(format);
    let kind = format.commander().unwrap_or_default();
    let leader = asked.leader.and_then(|name| cards.get(name));
    let mut found = cards.find(&asked.filter, |card| {
        let fits = match asked.seek {
            Seek::Cards => asked.identity.is_none_or(|identity| card.identity.is_subset_of(identity)),
            Seek::Commander => card.leads_in(kind),
            Seek::Partner => leader.is_some_and(|leader| cards::may_partner(leader, card, kind)),
            Seek::Around => !card.basic,
        };
        let there = asked.pool.as_ref().is_none_or(|pool| pool.binary_search(&card.name).is_ok());
        // What it is to be played in is asked after the card.
        fits && there && (!asked.legal || around || rules.legality(card.name).is_allowed())
    });
    net::rank(&bench, cards, &mut found);
    if asked.seek != Seek::Cards {
        // Of a list that doesn't say who leads it, it is likely one of those.
        found.sort_by_key(|card| bench.deck.copies_in_all(card.name) == 0);
    }
    // Another commander can change what there is without a new question.
    let same = bench.asked.as_ref().is_some_and(|last| last.filter == asked.filter && last.seek == asked.seek);
    bench.page = if same { bench.page } else { 0 };
    bench.found = found;
    bench.page = bench.page.min(bench.pages() - 1);
    bench.asked = Some(asked);
}

/// Hold the deck to its format's rules, and see whether the net can help with
/// it, when either changes.
fn judge(mut bench: ResMut<Bench>, fields: Res<MenuFields>) {
    if !bench.is_changed() && !fields.is_changed() || bench.opening.is_some() {
        return;
    }
    let format = fields.format;
    let Some(cards) = cards::ready() else { return };
    let pooled = bench.pooled(format);
    if bench.judged.as_ref().is_some_and(|(deck, was, from)| *deck == bench.deck && (*was, *from) == (format, pooled)) {
        return;
    }
    bench.ruling = bench.deck.ruling(format);
    // Commander itself has them, its kin don't.
    let commander = format == MatchFormat::COMMANDER && !bench.deck.is_empty();
    bench.bracket = commander.then(|| crabomination::bracket::check(bench.deck.names()));
    bench.advisor = net::Advisor::of(&bench.deck, format, pooled, bench.ruling.is_ready(), cards);
    if bench.net().is_none() && bench.filter.order == Order::Net {
        bench.filter.order = Order::Value;
    }
    bench.combos = combos::find(&bench, format, cards);
    let found = bench.combos.clone();
    if let Some(Over::Combos(shown)) = &mut bench.over {
        shown.found = found;
    }
    bench.judged = Some((bench.deck.clone(), format, pooled));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saved_decks::{self, TestShelf};

    /// The builder without its screen, but for the two fields.
    struct Builder {
        app: App,
        search: Entity,
    }

    impl Builder {
        fn open(format: MatchFormat, deck: ToBuild) -> Builder {
            cards::read_now();
            let mut app = App::new();
            app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default(), bevy::state::app::StatesPlugin))
                .init_asset::<Image>()
                .init_resource::<crate::theme::UiFonts>()
                .insert_state(AppState::DeckBuilder)
                .init_resource::<MenuFields>()
                .insert_resource(deck)
                .init_resource::<Bench>()
                .init_resource::<Unfinished>()
                .init_resource::<Runs>()
                .init_resource::<Adventure>()
                .init_resource::<MatchHistory>()
                .init_resource::<net::Thoughts>()
                .init_resource::<trial::Trial>()
                .init_resource::<keep::Practice>()
                .init_resource::<FieldFocus>()
                .init_resource::<MenuStatus>()
                .init_resource::<PendingNetMode>()
                .init_resource::<LobbyState>()
                .init_resource::<ServerLink>()
                .init_resource::<Time<Real>>()
                .init_resource::<Clipboard>()
                .add_message::<Do>()
                .add_message::<FieldEntered>()
                .add_systems(Startup, enter)
                .add_systems(Update, (typed, load, act, hear_server, paste, around::follow, judge, net::think, share, keep_run, search, screen::fill_fields, screen::draw_over).chain());
            // Each thread has its own place to save things here.
            app.edit_schedule(Update, |s| _ = s.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new()));
            app.world_mut().resource_mut::<MenuFields>().format = format;
            let field = || TextField { text: String::new(), hint: "", max: 60, accepts: |_| true };
            app.world_mut().spawn((field(), Field::Name));
            let search = app.world_mut().spawn((field(), Field::Search)).id();
            app.update();
            Builder { app, search }
        }

        /// Come in again, for the match or the draft that is on now.
        fn sideboard(&mut self) {
            self.app.insert_resource(ToBuild::Sideboard);
            self.app.world_mut().run_system_cached(enter).unwrap();
            self.app.update();
        }

        fn act(&mut self, act: Act) {
            self.app.world_mut().write_message(Do(act));
            self.app.update();
        }

        fn search(&mut self, text: &str) {
            self.app.world_mut().get_mut::<TextField>(self.search).unwrap().text = text.into();
            self.app.update();
        }

        fn enter(&mut self) {
            self.app.world_mut().write_message(FieldEntered(self.search));
            self.app.update();
            self.app.update();
        }

        /// Wait for what the net is thinking of.
        fn help(&mut self) {
            self.act(Act::Help);
            for _ in 0..6000 {
                if !self.bench().thinking {
                    // For the ruling on what it came to.
                    self.app.update();
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
                self.app.update();
            }
            panic!("it is still thinking");
        }

        fn bench(&self) -> &Bench {
            self.app.world().resource()
        }

        fn goes_to(&self, state: AppState) -> bool {
            matches!(self.app.world().resource::<NextState<AppState>>(), NextState::Pending(to) if *to == state)
        }

        fn copies(&self, name: &str) -> u32 {
            self.bench().deck.copies(Part::Main, name)
        }

        /// Something on the screen says that.
        fn says(&mut self, what: &str) -> bool {
            self.app.world_mut().query::<&Text>().iter(self.app.world()).any(|text| text.0.contains(what))
        }
    }

    /// A Commander deck starts with its commander, whose colours and rules
    /// the rest is held to; what isn't saved isn't lost by leaving.
    #[test]
    fn a_commander_deck_from_nothing_to_saved() {
        let _shelf = TestShelf::take();
        let mut b = Builder::open(MatchFormat::COMMANDER, ToBuild::New);
        assert_eq!(b.bench().seek, Seek::Commander);
        assert!(b.bench().found.iter().all(|c| c.leads));
        b.search("krenko mob");
        b.enter();
        assert_eq!(b.bench().deck.pile(Part::Commander), &[("Krenko, Mob Boss", 1)]);
        assert_eq!((b.bench().seek, b.bench().filter.text.as_str()), (Seek::Cards, ""));
        assert!(b.app.world().get::<TextField>(b.search).unwrap().text.is_empty());

        b.search("counterspell");
        assert!(b.bench().found.iter().all(|c| c.name != "Counterspell"), "not in red");
        b.search("lightning bolt");
        b.enter();
        b.enter();
        assert_eq!(b.copies("Lightning Bolt"), 1);
        assert!(b.bench().said.contains("can't have more"), "{}", b.bench().said);
        b.act(Act::Legal);
        b.enter();
        assert_eq!(b.copies("Lightning Bolt"), 2, "unless told to");
        assert_eq!(b.bench().ruling.wrong.len(), 1);
        b.act(Act::Undo);
        assert_eq!((b.copies("Lightning Bolt"), b.bench().ruling.wrong.len()), (1, 0));
        b.act(Act::Redo);
        assert_eq!(b.copies("Lightning Bolt"), 2);
        b.act(Act::TakeBack("Lightning Bolt"));

        // It isn't a deck to play yet, and says so.
        b.act(Act::Play);
        assert!(b.bench().said.starts_with("It can't be played yet") && !b.goes_to(AppState::InGame));

        b.act(Act::Leave);
        assert_eq!(b.bench().over, Some(Over::Leaving));
        assert!(!b.goes_to(AppState::Menu));
        b.act(Act::SaveAndLeave);
        assert!(b.goes_to(AppState::Menu));
        let saved = saved_decks::find("Krenko, Mob Boss").unwrap();
        assert_eq!(saved.text, "Commander\n1 Krenko, Mob Boss\n\nDeck\n1 Lightning Bolt\n");
    }

    /// Wait for the deck that is being built.
    fn built(b: &mut Builder) {
        for _ in 0..6000 {
            if b.bench().building.is_none() {
                // For the ruling on it.
                return b.app.update();
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            b.app.update();
        }
        panic!("it is still building");
    }

    /// A deck around a card: in what it can be played, a new one for each time it is asked
    /// for, and saved over no other.
    #[test]
    fn a_deck_around_a_card() {
        use around::Step;
        let _shelf = TestShelf::take();
        saved_decks::save_as("Burn", "Deck\n4 Shock\n", None).unwrap();
        let mut b = Builder::open(MatchFormat::Constructed(CardPool::Modern), ToBuild::Saved(saved_decks::find("Burn").unwrap()));
        b.act(Act::Seek(Seek::Around));
        // It may be any card: what to play it in comes after.
        b.search("krenko, mob");
        b.enter();
        let plan = |b: &Builder| match &b.bench().over {
            Some(Over::Around(plan)) => plan.clone(),
            over => panic!("{over:?}"),
        };
        assert_eq!(plan(&b).format, MatchFormat::Constructed(CardPool::Modern), "what is being played, if it can be");
        b.act(Act::Around(Step::For(MatchFormat::COMMANDER)));
        b.act(Act::Around(Step::Bracket(2)));
        assert!(b.says("A deck around Krenko, Mob Boss") && b.says("2 Battlecruiser") && b.says("No Game Changers"));
        b.act(Act::Around(Step::Build));
        built(&mut b);
        assert!(b.says("A deck for Commander, led by Krenko, Mob Boss.") && b.says("at a table with 3 stock decks"));
        assert_eq!(b.app.world().resource::<MenuFields>().format, MatchFormat::COMMANDER);
        assert!(b.bench().ruling.is_ready(), "{:?}", b.bench().ruling);
        assert_eq!(b.bench().deck.pile(Part::Commander), &[("Krenko, Mob Boss", 1)]);
        assert_eq!(b.bench().bracket.as_ref().unwrap().bracket, 2);
        let first = b.bench().deck.clone();
        b.act(Act::Around(Step::Another));
        built(&mut b);
        assert!(!b.bench().deck.is_as(&first) && b.bench().ruling.is_ready());

        // Burn is as it was, and this is a deck of its own.
        b.act(Act::CloseOver);
        b.act(Act::Save);
        let saved: Vec<_> = saved_decks::load_all().into_iter().map(|deck| deck.name).collect();
        assert_eq!(saved, ["Burn", "Krenko, Mob Boss"]);
        b.act(Act::Undo);
        assert!(b.bench().deck.is_as(&first));
        b.act(Act::Undo);
        assert_eq!(b.copies("Shock"), 4);

        // Closed while it is being built, it isn't.
        b.act(Act::Around(Step::Card("Shock")));
        b.act(Act::Around(Step::Build));
        b.act(Act::CloseOver);
        b.app.update();
        assert!(b.bench().building.is_none() && b.bench().over.is_none() && b.copies("Shock") == 4);
        // There is none for what it isn't legal in.
        b.act(Act::Around(Step::Card("Black Lotus")));
        assert_eq!(plan(&b).format, MatchFormat::Constructed(CardPool::Vintage));
    }

    /// Every save is a version, with the matches played with it, and there is a way back
    /// to each.
    #[test]
    fn back_to_a_version() {
        use crate::systems::match_history::MatchRecord;
        use versions::Step;
        let _shelf = TestShelf::take();
        saved_decks::save_as("Burn", "Deck\n36 Mountain\n4 Shock\n", None).unwrap();
        let mut b = Builder::open(MatchFormat::Constructed(CardPool::Any), ToBuild::Versions(saved_decks::find("Burn").unwrap()));
        let shown = |b: &Builder| match &b.bench().over {
            Some(Over::Versions(shown)) => shown.clone(),
            over => panic!("{over:?}"),
        };
        assert_eq!(shown(&b).lines(), ["1: today, +40 −0"]);
        b.act(Act::CloseOver);
        b.act(Act::More(Part::Main, "Lava Spike"));
        b.act(Act::Save);
        let played = |won, list: &str| MatchRecord {
            won: Some(won),
            list: Some(crate::deck_versions::print_of(list)),
            ..MatchRecord::default()
        };
        let mut history = b.app.world_mut().resource_mut::<MatchHistory>();
        for (won, list) in [(true, "4 Shock\n36 Mountain\n"), (false, "4 Shock\n36 Mountain\n"), (true, "1 Shock\n")] {
            history.push(played(won, list));
        }
        b.act(Act::Versions(Step::Show));
        assert_eq!(shown(&b).lines(), ["2: today, +1 −0", "1: today, +40 −0, 1 – 1"]);
        assert!(b.says("Versions of Burn") && b.says("1 Lava Spike") && b.says("1 – 1 (50%)"));
        b.act(Act::More(Part::Main, "Rift Bolt"));
        b.act(Act::Versions(Step::Look(1)));
        b.act(Act::Versions(Step::GoBack));
        assert_eq!((b.copies("Lava Spike"), b.copies("Rift Bolt"), b.bench().unsaved()), (0, 0, false));
        assert_eq!(
            b.bench().said,
            "The deck is as it was in version 1 again, saved as version 3. Undo brings back the changes you hadn't saved."
        );
        b.act(Act::Versions(Step::Show));
        let lines = ["3: today, as 1, 1 – 1", "2: today, +1 −0", "1: today, +40 −0, 1 – 1"];
        assert_eq!(shown(&b).lines(), lines);
        let how = crate::deck_versions::Tested { won: 3, of: 5, seats: 2 };
        crate::deck_versions::tested("Burn", "4 Shock\n36 Mountain\n", how);
        b.act(Act::Versions(Step::Show));
        let lines = ["3: today, as 1, 1 – 1, bots 3 of 5", "2: today, +1 −0", "1: today, +40 −0, 1 – 1, bots 3 of 5"];
        assert_eq!(shown(&b).lines(), lines, "a test is of the cards, as a match is");
        b.act(Act::Undo);
        assert_eq!((b.copies("Lava Spike"), b.copies("Rift Bolt")), (1, 1));
    }

    /// Bots test the deck while it is being worked on, and their report is about it as
    /// it was.
    #[test]
    fn bots_test_the_deck() {
        let _shelf = TestShelf::take();
        let list = "Deck\n4 Lightning Bolt\n4 Goblin Guide\n4 Monastery Swiftspear\n4 Lava Spike\n20 Mountain\n";
        let list = ToBuild::List { name: Some("Burn".into()), text: list.into() };
        let mut b = Builder::open(MatchFormat::Constructed(CardPool::Any), list);
        b.act(Act::ShowTest);
        assert_eq!(b.bench().over, None);
        assert!(b.bench().said.starts_with("Bots can't play it yet: "), "{}", b.bench().said);
        for _ in 0..24 {
            b.act(Act::More(Part::Main, "Mountain"));
        }
        b.act(Act::Save);
        b.act(Act::ShowTest);
        assert_eq!(b.bench().over, Some(Over::Trial), "{}", b.bench().said);
        fn trial(b: &Builder) -> &trial::Trial {
            b.app.world().resource()
        }
        let of = trial(&b).progress().unwrap().1;
        let began = Instant::now();
        while trial(&b).report().unwrap().games() == 0 {
            assert!(began.elapsed().as_secs() < 300);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        b.act(Act::Test);
        assert_eq!(trial(&b).progress().unwrap().1, of, "it is at it already");
        b.act(Act::StopTest);
        b.act(Act::CloseOver);
        assert_eq!(trial(&b).progress(), None, "at once, in the middle of a game");
        let report = trial(&b).report().unwrap();
        let tested = crate::deck_versions::of("Burn")[0].tested.unwrap();
        assert_eq!((tested.won, tested.of), (report.wins().won, report.wins().of), "the version knows");
        assert!(report.games() < of && report.even() == 0.5);
        assert_eq!(report.matchups().iter().map(|(_, won)| won.of).sum::<u32>(), report.wins().of);

        // To look at again, and not to be played again for that.
        b.act(Act::ShowTest);
        assert_eq!((trial(&b).progress(), b.bench().over.clone()), (None, Some(Over::Trial)));
        // Another deck gets a report of its own.
        b.act(Act::More(Part::Main, "Mountain"));
        b.act(Act::Test);
        assert!(trial(&b).progress().is_some_and(|(played, _)| played == 0));
        b.act(Act::StopTest);
    }

    /// The combos of a deck are found as it is built: whole ones, and those that a card it
    /// may have would make.
    #[test]
    fn a_deck_has_combos_and_is_near_others() {
        let _shelf = TestShelf::take();
        let list = "Commander\n1 Talrand, Sky Summoner\n\nDeck\n1 Thassa's Oracle\n1 Dramatic Reversal\n60 Island\n";
        saved_decks::save_as("Talrand", list, None).unwrap();
        let mut b = Builder::open(MatchFormat::COMMANDER, ToBuild::Saved(saved_decks::find("Talrand").unwrap()));
        let missing = |b: &Builder| b.bench().combos.missing.iter().map(|m| m.card).collect::<Vec<_>>();
        assert!(b.bench().combos.whole.is_empty());
        assert!(missing(&b).contains(&"Isochron Scepter"), "{:?}", missing(&b));
        assert!(!missing(&b).contains(&"Demonic Consultation"), "it isn't blue");
        b.act(Act::Combos(combos::Step::Show));
        b.act(Act::More(Part::Main, "Isochron Scepter"));
        let Some(Over::Combos(shown)) = &b.bench().over else { panic!("it stays open") };
        let whole = shown.found.whole.iter().find(|c| c.cards.contains(&"Isochron Scepter")).copied();
        let whole = whole.expect("the deck has both of them");
        assert!(whole.cards.contains(&"Dramatic Reversal") && whole.results[0].starts_with("Infinite"), "{whole:?}");
        b.act(Act::Combos(combos::Step::About(whole)));
        b.act(Act::Combos(combos::Step::Back));
        assert!(matches!(&b.bench().over, Some(Over::Combos(shown)) if shown.about.is_none()));
        b.act(Act::CloseOver);

        // With sixty cards any color goes.
        b.app.world_mut().resource_mut::<MenuFields>().format = MatchFormat::Constructed(CardPool::Any);
        b.app.update();
        assert!(missing(&b).contains(&"Demonic Consultation"));
    }

    /// A Commander deck has its bracket all along, and once it can be played a
    /// chance to win too.
    #[test]
    fn a_commander_deck_has_a_bracket_and_odds() {
        let _shelf = TestShelf::take();
        let list = "Commander\n1 Krenko, Mob Boss\n\nDeck\n1 Gamble\n1 Mana Vault\n1 Ruination\n96 Mountain\n";
        saved_decks::save_as("Krenko", list, None).unwrap();
        let mut b = Builder::open(MatchFormat::COMMANDER, ToBuild::Saved(saved_decks::find("Krenko").unwrap()));
        assert_eq!(b.bench().bracket.as_ref().unwrap().bracket, 5);
        b.act(Act::TakeBack("Ruination"));
        b.act(Act::Strength);
        let Some(Over::Strength { bracket, wins }) = b.bench().over.clone() else { panic!() };
        assert_eq!((bracket.bracket, wins), (4, None), "it is a card short");
        let why: Vec<_> = bracket.reasons.iter().map(|r| r.naming(9)).collect();
        assert_eq!(why, ["2 Game Changers, 1 with fast mana: Gamble, Mana Vault"]);
        b.act(Act::CloseOver);
        b.act(Act::More(Part::Main, "Mountain"));
        b.act(Act::Strength);
        let Some(Over::Strength { wins: Some(wins), .. }) = b.bench().over else { panic!() };
        assert!((0.0..0.15).contains(&wins), "one goblin and 97 lands: {wins}");
        b.act(Act::CloseOver);

        // A better card, in the deck's color and bracket; the next one if it
        // isn't wanted.
        assert_eq!(b.bench().rating, Some(net::Rating::Wins((100.0 * wins).round() as u8)));
        let before = b.bench().deck.clone();
        let into = |b: &mut Builder| {
            b.help();
            let (deck, said) = (&b.bench().deck, &b.bench().said);
            let new: Vec<_> = deck.names().filter(|name| before.copies_in_all(name) == 0).collect();
            assert!(said.contains(" is in for ") && said.contains("bots would win"), "{said}");
            assert!(deck.size() == 100 && b.bench().ruling.is_ready() && new.len() == 1, "{new:?}");
            assert!(b.bench().bracket.as_ref().unwrap().bracket <= 4);
            new[0]
        };
        let first = into(&mut b);
        b.act(Act::Undo);
        assert_ne!(into(&mut b), first);

        b.app.world_mut().resource_mut::<MenuFields>().format = MatchFormat::default();
        b.app.update();
        assert_eq!(b.bench().bracket, None);
        assert!(b.bench().advisor.is_none(), "a deck of a hundred can't be played there");
    }

    /// Sixty cards trade up to a playset at once.
    #[test]
    fn a_deck_of_sixty_gets_better_cards() {
        let list = "4 Goblin Guide\n4 Goblin Chieftain\n4 Goblin Matron\n4 Goblin Ringleader\n4 Mogg Fanatic\n\
                    4 Goblin Piledriver\n4 Goblin Warchief\n4 Raging Goblin\n4 Hill Giant\n24 Mountain";
        let modern = MatchFormat::Constructed(CardPool::Any);
        let mut b = Builder::open(modern, ToBuild::List { name: None, text: list.into() });
        assert!(b.bench().ruling.is_ready(), "{:?}", b.bench().ruling);
        assert_eq!(b.bench().rating, None);
        let before = b.bench().deck.clone();
        b.help();
        let (deck, said) = (&b.bench().deck, &b.bench().said);
        assert!(said.contains(" in for ") && said.contains("against the deck as it was"), "{said}");
        let new: Vec<_> = deck.names().filter(|name| before.copies_in_all(name) == 0).collect();
        let [new] = new[..] else { panic!("{new:?}") };
        assert!(deck.size() == 60 && b.bench().ruling.is_ready() && deck.copies_in_all(new) <= 4);
        assert_eq!(deck.copies_in_all("Mountain"), 24);
    }

    /// A saved deck opens as it was, is saved over under its new name, and is
    /// played as it now is.
    #[test]
    fn a_saved_deck_is_changed_and_played() {
        let _shelf = TestShelf::take();
        saved_decks::save_as("Burn", "Deck\n36 Mountain\n4 Shock\n", None).unwrap();
        let deck = ToBuild::Saved(saved_decks::find("Burn").unwrap());
        let mut b = Builder::open(MatchFormat::Sealed, deck);
        assert_eq!((b.bench().name.as_str(), b.bench().deck.size()), ("Burn", 40));
        assert!(!b.bench().unsaved() && b.bench().ruling.is_ready());
        b.act(Act::Swap(Part::Main, "Shock"));
        b.act(Act::More(Part::Main, "Mountain"));
        assert!(b.bench().unsaved());
        b.app.world_mut().resource_mut::<Bench>().name = "Slow Burn".into();
        b.act(Act::Play);
        assert!(b.goes_to(AppState::InGame));
        assert_eq!(b.app.world().resource::<crate::menu::ImportedDeck>().main.len(), 40);
        let decks = saved_decks::load_all();
        assert_eq!(decks.len(), 1, "renamed, not copied");
        assert_eq!(decks[0].text, "Deck\n37 Mountain\n3 Shock\n\nSideboard\n1 Shock\n");
        assert_eq!(decks[0].name, "Slow Burn");
    }

    /// A famous deck can be left as it came. What was changed in it is to be lost.
    #[test]
    fn a_famous_deck_is_only_looked_at() {
        let _shelf = TestShelf::take();
        let deck = || ToBuild::Famous { name: "Ann's Burn".into(), text: "Deck\n40 Mountain\n20 Shock\n".into() };
        let mut b = Builder::open(MatchFormat::Constructed(CardPool::Any), deck());
        b.act(Act::Leave);
        assert!(b.goes_to(AppState::Famous) && b.bench().over.is_none());

        let mut b = Builder::open(MatchFormat::Constructed(CardPool::Any), deck());
        b.act(Act::More(Part::Main, "Mountain"));
        b.act(Act::Leave);
        assert_eq!(b.bench().over, Some(Over::Leaving));
        b.act(Act::SaveAndLeave);
        assert!(b.goes_to(AppState::Famous));
        assert_eq!(saved_decks::load_all()[0].name, "Ann's Burn");
    }

    /// A decklist dropped on the window takes the place of the deck that is
    /// there, which Undo brings back. What isn't one leaves it alone, and
    /// between two games there are only the cards of the match.
    #[test]
    fn a_dropped_list_takes_the_place_of_the_deck() {
        use crate::deck_drop::{Dropped, DroppedList};
        let list = ToBuild::List { name: None, text: "4 Shock\n36 Mountain\n".into() };
        let mut b = Builder::open(MatchFormat::Sealed, list);
        let drop_on = |b: &mut Builder, read| {
            b.app.world_mut().spawn(Dropped(read));
            b.app.update();
            b.app.update();
        };
        drop_on(&mut b, Err("There's no decklist in notes.txt.".into()));
        assert_eq!((b.copies("Shock"), b.bench().said.as_str()), (4, "There's no decklist in notes.txt."));
        let bears = || Ok(DroppedList { name: "Bears".into(), text: "4 Grizzly Bears\n36 Forest\n".into() });
        drop_on(&mut b, bears());
        assert_eq!((b.copies("Shock"), b.copies("Grizzly Bears"), b.bench().name.as_str()), (0, 4, "Bears"));
        assert!(b.bench().said.starts_with("Opened 40 cards."), "{}", b.bench().said);
        b.act(Act::Undo);
        assert_eq!((b.copies("Shock"), b.copies("Grizzly Bears")), (4, 0));

        let parsed = crabomination::decklist::parse_decklist("60 Mountain");
        let (ours, theirs) = (parsed.main.clone(), parsed.main);
        let first = crabomination::draft::build_draft_match_state(ours, theirs, "Ann".into(), "Bot".into());
        b.app.insert_resource(Series::new(MatchFormat::default(), &first, &[Vec::new()]));
        b.sideboard();
        drop_on(&mut b, bears());
        assert_eq!((b.copies("Mountain"), b.copies("Grizzly Bears")), (60, 0));
        assert_eq!(b.bench().said, "Only the cards you have here can go in this deck.");
    }

    /// Picking Commander asks for a commander, those already in the list
    /// first.
    #[test]
    fn a_list_without_its_commander_is_asked_for_one() {
        let list = ToBuild::List { name: None, text: "30 Mountain\n1 Krenko, Mob Boss\n".into() };
        let mut b = Builder::open(MatchFormat::default(), list);
        assert_eq!(b.bench().seek, Seek::Cards);
        b.app.world_mut().resource_mut::<MenuFields>().format = MatchFormat::COMMANDER;
        b.app.update();
        assert_eq!((b.bench().seek, b.bench().found[0].name), (Seek::Commander, "Krenko, Mob Boss"));
        b.act(Act::Add("Krenko, Mob Boss"));
        assert_eq!((b.copies("Krenko, Mob Boss"), b.bench().deck.size()), (0, 31));
    }

    /// A sealed pool is the deck's sideboard: cards go from it to the deck
    /// and back, and there are no others. The net says which is next, and
    /// builds the rest around those that are in.
    #[test]
    fn a_deck_from_a_sealed_pool_with_the_nets_help() {
        let _shelf = TestShelf::take();
        let mut b = Builder::open(MatchFormat::Sealed, ToBuild::Pool);
        assert_eq!(b.bench().over, Some(Over::Pool));
        b.app.world_mut().resource_mut::<MenuFields>().set = SealedSet::Fra.code();
        b.act(Act::OpenPool);
        assert_eq!((b.bench().over.clone(), b.bench().name.as_str()), (None, "Reality Fracture Sealed"));
        let pool = b.bench().deck.clone();
        assert_eq!((pool.size(), pool.side_size()), (0, 84));
        assert_eq!(b.bench().found.len(), pool.pool(false).len(), "the pool, and nothing else");

        // In, out, and no more than there are.
        let first = b.bench().found[0].name;
        let has = pool.copies(Part::Side, first);
        for _ in 0..=has {
            b.act(Act::Add(first));
        }
        assert_eq!((b.copies(first), b.bench().deck.copies(Part::Side, first)), (has, 0));
        assert!(b.bench().said.contains("no more"), "{}", b.bench().said);
        assert_ne!(b.bench().found[0].name, first, "the next one is first now");
        b.act(Act::TakeBack(first));
        assert_eq!((b.copies(first), b.bench().deck.copies(Part::Side, first)), (has - 1, 1));
        b.act(Act::Add(first));

        // What it would play last stays, if that is what one wants.
        let last = b.bench().found.iter().rev().find(|c| !c.is(Kind::Land)).unwrap().name;
        b.act(Act::Add(last));
        b.help();
        let deck = &b.bench().deck;
        assert_eq!((deck.size(), deck.copies_in_all(last)), (40, pool.copies(Part::Side, last)));
        assert!(b.copies(first) == has && b.copies(last) > 0);
        assert!(b.bench().ruling.is_ready(), "{:?}", b.bench().ruling);
        assert_eq!(deck.pool(false), pool.pool(false), "nothing is lost");

        // It goes on rating the deck once it has built its own.
        while b.bench().rating.is_none() {
            std::thread::sleep(std::time::Duration::from_millis(10));
            b.app.update();
        }
        let deck = b.bench().deck.clone();
        b.help();
        assert_eq!(b.bench().deck.size(), 40);
        if b.bench().deck != deck {
            assert!(b.bench().said.contains(" is in for "), "{}", b.bench().said);
        }
        // It is there to go on with.
        b.act(Act::Leave);
        assert!(b.goes_to(AppState::Menu), "without a question");
        let deck = b.bench().deck.clone();
        let runs = b.app.world_mut().remove_resource::<Runs>().unwrap();
        assert!(runs.opened().is_some_and(|run| !run.is_on() && run.name == "Reality Fracture Sealed"));
        let mut b = Builder::open(MatchFormat::COMMANDER, ToBuild::Run);
        b.app.insert_resource(runs);
        b.app.world_mut().insert_resource(ToBuild::Run);
        b.app.world_mut().run_system_cached(enter).unwrap();
        b.app.update();
        assert_eq!(b.app.world().resource::<MenuFields>().format, MatchFormat::Sealed);
        assert!(b.bench().deck.is_as(&deck), "{:?}", b.bench().deck);
        b.act(Act::Paste);
        assert_eq!(b.bench().said, "Only the cards you have can go in this deck.");
        // Play saves it with the others, and is on to the opponents.
        b.act(Act::Play);
        assert!(b.goes_to(AppState::Run), "{}", b.bench().said);
        assert!(b.app.world().resource::<Runs>().opened().unwrap().is_on());
        // Opened from there, it is still a pool.
        let saved = ToBuild::Saved(saved_decks::find("Reality Fracture Sealed").unwrap());
        let again = Builder::open(MatchFormat::Sealed, saved);
        assert!(again.bench().deck.is_as(&deck) && again.bench().pooled(MatchFormat::Sealed));
    }

    /// Between two games there is the deck and its sideboard, and nothing
    /// else; the deck it comes to plays on.
    #[test]
    fn a_deck_is_changed_between_games() {
        cards::read_now();
        let deck = "4 Shock\n56 Mountain\nSideboard\n2 Duress\n1 Swamp";
        let parsed = crabomination::decklist::parse_decklist(deck);
        let first = crabomination::draft::build_draft_match_state(
            parsed.main.clone(),
            parsed.main,
            "Ann".into(),
            "Bot".into(),
        );
        let side = parsed.sideboard.into_iter().map(crabomination::cube::card_arc).collect();
        let mut b = Builder::open(MatchFormat::Cube, ToBuild::New);
        b.app.insert_resource(Series::new(MatchFormat::default(), &first, &[side]));
        b.sideboard();
        assert_eq!((b.bench().deck.size(), b.bench().deck.side_size()), (60, 3));
        assert_eq!(b.app.world().resource::<MenuFields>().format, MatchFormat::default());
        let found: Vec<_> = b.bench().found.iter().map(|card| card.name).collect();
        assert_eq!(found, ["Duress", "Shock", "Mountain", "Swamp"]);

        // Even basic lands have to be there.
        b.act(Act::More(Part::Main, "Swamp"));
        b.act(Act::More(Part::Main, "Swamp"));
        assert_eq!((b.copies("Swamp"), b.bench().said.as_str()), (1, "Your sideboard has no more of Swamp."));
        b.act(Act::Swap(Part::Side, "Duress"));
        b.act(Act::TakeBack("Shock"));
        b.act(Act::Less(Part::Main, "Mountain"));
        b.act(Act::Less(Part::Main, "Mountain"));
        b.act(Act::Less(Part::Main, "Mountain"));
        assert_eq!((b.bench().deck.size(), b.bench().deck.side_size()), (58, 5));
        b.act(Act::Play);
        assert!(b.bench().said.starts_with("It can't be played yet"), "{}", b.bench().said);
        b.act(Act::Add("Mountain"));
        b.act(Act::Add("Mountain"));
        // Leaving asks, and there is nothing to save.
        b.act(Act::Leave);
        assert_eq!(b.bench().over, Some(Over::Leaving));
        b.act(Act::CloseOver);
        b.act(Act::Play);
        let next = &b.app.world().resource::<PendingNetMode>().0;
        assert!(matches!(next, Some((NetMode::NextGame, format)) if *format == MatchFormat::default()));
        let crabomination::series::Deck { main, side, .. } = b.app.world().resource::<Series>().yours();
        assert_eq!((main.len(), side.len()), (60, 3));
        assert_eq!(main.iter().filter(|c| matches!(c.name, "Swamp" | "Duress")).count(), 2);
    }

    /// The same at a table online, which gets the deck and has the player back.
    #[test]
    fn a_deck_is_changed_for_a_match_at_a_table() {
        let table = serde_json::json!({
            "id": 1, "name": "", "format": "Modern", "players": 2, "capacity": 2, "series": {
                "standing": { "wins": [1, 0], "played": 1, "chooses": 1 }, "first": 1, "ready": [false, false],
                "your_deck": "Deck\n56 Mountain\n4 Shock\n\nSideboard\n14 Swamp\n1 Duress",
            },
        });
        let table: crabomination::net::LobbyInfo = serde_json::from_value(table).unwrap();
        let sideboarding = || {
            let mut b = Builder::open(MatchFormat::Cube, ToBuild::New);
            b.app.world_mut().resource_mut::<LobbyState>().joined = Some((table.clone(), 1));
            let (tx, sent) = std::sync::mpsc::channel();
            b.app.insert_resource(NetOutbox::new(tx));
            b.sideboard();
            (b, sent)
        };
        let state = |b: &mut Builder| {
            b.app.update();
            b.app.world().resource::<State<AppState>>().get().clone()
        };
        let (mut b, sent) = sideboarding();
        assert_eq!(b.bench().between.as_ref().map(|b| b.line.as_str()), Some("Game 2 · You trail 0–1"));
        assert_eq!(b.app.world().resource::<MenuFields>().format, MatchFormat::default());
        b.act(Act::Add("Duress"));
        b.act(Act::Swap(Part::Main, "Shock"));
        b.act(Act::Swap(Part::Main, "Shock"));
        b.act(Act::Swap(Part::Main, "Shock"));
        b.act(Act::Play);
        assert!(b.bench().said.contains("It can't be played yet"), "{}", b.bench().said);
        b.act(Act::Add("Swamp"));
        b.act(Act::Add("Swamp"));
        b.act(Act::Leave);
        assert_eq!(b.bench().over, Some(Over::Leaving), "there are changes");
        b.act(Act::Play);
        assert_eq!(state(&mut b), AppState::Lobby);
        let Ok(ClientMsg::Sideboard { decklist }) = sent.try_recv() else { panic!("the table gets the deck") };
        assert_eq!(decklist, "Deck\n56 Mountain\n1 Shock\n1 Duress\n2 Swamp\n\nSideboard\n12 Swamp\n3 Shock\n");

        // Nothing was changed: there is nothing to say, or to ask.
        let (mut b, sent) = sideboarding();
        b.act(Act::Leave);
        assert_eq!(state(&mut b), AppState::Lobby);
        assert!(sent.try_recv().is_err());
    }

    /// So with a deck drafted there, once it is a deck: whoever sends it is
    /// ready to play, and whoever just goes back to the table is not.
    #[test]
    fn a_drafted_deck_is_built_for_the_table() {
        let table = serde_json::json!({
            "id": 1, "name": "", "format": "Cube", "players": 2, "capacity": 2, "draft": {
                "Built": {
                    "ready": [false, false],
                    "your_deck": "Deck\n17 Mountain\n23 Shock\n\nSideboard\n1 Duress\n21 Opt",
                },
            },
        });
        let table: crabomination::net::LobbyInfo = serde_json::from_value(table).unwrap();
        let building = || {
            let mut b = Builder::open(MatchFormat::default(), ToBuild::New);
            b.app.world_mut().resource_mut::<LobbyState>().joined = Some((table.clone(), 1));
            let (tx, sent) = std::sync::mpsc::channel();
            b.app.insert_resource(NetOutbox::new(tx));
            b.sideboard();
            (b, sent)
        };
        let (mut b, sent) = building();
        let between = b.bench().between.as_ref().unwrap();
        assert!(between.drafted && between.line == "Your draft");
        assert_eq!(b.app.world().resource::<MenuFields>().format, MatchFormat::Cube);
        assert_eq!((b.bench().deck.size(), b.bench().deck.side_size()), (40, 22));
        b.act(Act::Less(Part::Main, "Shock"));
        b.act(Act::Play);
        assert!(b.bench().said.contains("It can't be played yet"), "{}", b.bench().said);
        // There are as many basic lands as it takes, and only as many Shocks.
        b.act(Act::Add("Mountain"));
        assert_eq!(b.copies("Mountain"), 18);
        b.act(Act::Play);
        let sent: Vec<_> = sent.try_iter().collect();
        let [ClientMsg::Sideboard { decklist }, ClientMsg::NextGame { ready: true, .. }] = &sent[..] else {
            panic!("{sent:?}")
        };
        assert_eq!(decklist, "Deck\n18 Mountain\n22 Shock\n\nSideboard\n1 Duress\n21 Opt\n1 Shock\n");

        let (mut b, sent) = building();
        b.act(Act::Swap(Part::Main, "Shock"));
        b.act(Act::Leave);
        b.act(Act::SaveAndLeave);
        assert!(b.bench().said.contains("It can't be played yet") && sent.try_recv().is_err());
        b.act(Act::Add("Mountain"));
        b.act(Act::Leave);
        assert_eq!(b.bench().over, Some(Over::Leaving));
        b.act(Act::SaveAndLeave);
        assert!(matches!(&sent.try_iter().collect::<Vec<_>>()[..], [ClientMsg::Sideboard { .. }]));
    }

    /// A pool opened there starts without a deck. What is begun of one is still
    /// there after a look at the table, which gets it once it is a deck.
    #[test]
    fn a_deck_of_opened_packs_is_built_for_the_table() {
        cards::read_now();
        let pool = crabomination::selfplay::sealed_pool_of(SealedSet::Fra, 7, 6);
        let pool = Deck::from_pool(&pool).list();
        let table = |your_deck: &str| {
            let table = serde_json::json!({
                "id": 1, "name": "", "format": "Sealed", "players": 2, "capacity": 2,
                "draft": { "Built": { "ready": [false, false], "your_deck": your_deck } },
            });
            serde_json::from_value::<LobbyInfo>(table).unwrap()
        };
        let mut b = Builder::open(MatchFormat::default(), ToBuild::New);
        b.app.world_mut().resource_mut::<LobbyState>().joined = Some((table(&pool), 1));
        let (tx, sent) = std::sync::mpsc::channel();
        b.app.insert_resource(NetOutbox::new(tx));
        b.sideboard();
        assert_eq!(b.app.world().resource::<MenuFields>().format, MatchFormat::Sealed);
        assert_eq!((b.bench().deck.size(), b.bench().said.as_str()), (0, "You opened 84 cards."));
        assert_eq!(b.bench().between.as_ref().map(|b| b.line.as_str()), Some("Your packs"));
        // The net knows the set, and says what to begin with.
        assert!(b.bench().net().is_some() && b.bench().filter.order == Order::Net);
        let first = b.bench().found[0].name;
        b.act(Act::Add(first));
        // What the server says is there until something is done.
        let said = |b: &mut Builder, what: Option<&str>| {
            b.app.world_mut().resource_mut::<LobbyState>().last_error = what.map(String::from);
            b.app.update();
            b.bench().said.clone()
        };
        assert_eq!(said(&mut b, Some("Bob left: a bot has their seat now")), "Bob left: a bot has their seat now.");
        assert_eq!(said(&mut b, None), "");
        // While the keyboard is at the table's chat, none of its keys are the
        // builder's.
        let chat = b.app.world_mut().spawn_empty().id();
        b.app.init_resource::<ButtonInput<KeyCode>>().add_message::<KeyboardInput>().add_systems(Update, keys);
        let undo = |b: &mut Builder, at: Entity| {
            b.app.world_mut().resource_mut::<FieldFocus>().0 = Some(at);
            b.app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ControlLeft);
            b.app.world_mut().write_message(KeyboardInput {
                key_code: KeyCode::KeyZ,
                logical_key: Key::Character("z".into()),
                state: bevy::input::ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
            b.app.update();
            b.app.update();
            b.copies(first)
        };
        assert_eq!(undo(&mut b, chat), 1);
        let search = b.search;
        assert_eq!(undo(&mut b, search), 0);
        b.act(Act::Redo);
        b.act(Act::Leave);
        assert!(b.goes_to(AppState::Lobby) && b.bench().over.is_none() && sent.try_recv().is_err());

        b.sideboard();
        assert_eq!((b.bench().deck.size(), b.copies(first)), (1, 1));
        b.act(Act::Play);
        assert!(b.bench().said.contains("It can't be played yet") && sent.try_recv().is_err());
        for _ in 0..39 {
            b.act(Act::More(Part::Main, "Swamp"));
        }
        // It is a deck now, and its player may still think about it.
        b.act(Act::Leave);
        let sent: Vec<_> = sent.try_iter().collect();
        let [ClientMsg::Sideboard { decklist }] = &sent[..] else { panic!("{sent:?}") };
        assert!(decklist.contains("39 Swamp") && b.goes_to(AppState::Lobby));

        // The table has it, or has opened others.
        b.app.world_mut().resource_mut::<LobbyState>().joined = Some((table(decklist), 1));
        b.sideboard();
        assert_eq!((b.bench().deck.size(), b.bench().said.as_str()), (40, ""));
        assert!(b.bench().between.as_ref().is_some_and(|b| !b.pool && b.drafted));
        let other = Deck::from_pool(&crabomination::selfplay::sealed_pool_of(SealedSet::Sos, 7, 6)).list();
        b.app.world_mut().resource_mut::<LobbyState>().joined = Some((table(&other), 1));
        b.sideboard();
        assert_eq!(b.bench().deck.size(), 0);
    }

    /// The table hears of a deck as it is built, to finish it if time runs out,
    /// and to give it back to a player who closed the game.
    #[test]
    fn our_table_knows_how_far_a_deck_is() {
        cards::read_now();
        let table = |seconds: Option<u32>, begun: &str| {
            let your_deck = "Deck\n17 Mountain\n23 Shock\n\nSideboard\n2 Duress\n";
            let built = serde_json::json!({
                "ready": [false, false], "your_deck": your_deck, "begun": begun, "seconds": seconds,
            });
            let table = serde_json::json!({
                "id": 1, "name": "", "format": "Cube", "players": 2, "capacity": 2, "draft": { "Built": built },
            });
            serde_json::from_value::<LobbyInfo>(table).unwrap()
        };
        let mut b = Builder::open(MatchFormat::default(), ToBuild::New);
        let (tx, sent) = std::sync::mpsc::channel();
        b.app.insert_resource(NetOutbox::new(tx));
        let sit = |b: &mut Builder, seconds| {
            b.app.world_mut().resource_mut::<LobbyState>().sit(table(seconds, ""), 1);
        };
        let shared = || {
            sent.try_iter().map(|msg| match msg {
                ClientMsg::DeckSoFar { decklist } => decklist,
                other => panic!("{other:?}"),
            })
        };
        let wait = |b: &mut Builder, secs: f32| {
            b.app.world_mut().resource_mut::<Time<Real>>().advance_by(std::time::Duration::from_secs_f32(secs));
            b.app.update();
        };
        sit(&mut b, None);
        b.sideboard();
        b.act(Act::Swap(Part::Main, "Shock"));
        assert_eq!(shared().count(), 0, "one of an older version wouldn't know what to do with it");
        b.app.world_mut().resource_mut::<ServerLink>().version = Some(crabomination::net::Version::OURS);
        b.app.update();
        assert_eq!(shared().collect::<Vec<_>>(), ["Deck\n17 Mountain\n22 Shock\n\nSideboard\n2 Duress\n1 Shock\n"]);
        b.act(Act::Swap(Part::Main, "Shock"));
        b.act(Act::Swap(Part::Main, "Shock"));
        assert_eq!(shared().count(), 0, "not every click");
        wait(&mut b, 1.1);
        assert!(shared().eq(["Deck\n17 Mountain\n20 Shock\n\nSideboard\n2 Duress\n3 Shock\n"]));
        wait(&mut b, 1.1);
        assert_eq!(shared().count(), 0, "it knows");
        // The last one before time is up doesn't wait.
        b.act(Act::Swap(Part::Side, "Duress"));
        wait(&mut b, 0.1);
        b.act(Act::Swap(Part::Side, "Duress"));
        assert_eq!(shared().count(), 1);
        sit(&mut b, Some(0));
        b.app.update();
        assert!(shared().eq(["Deck\n17 Mountain\n20 Shock\n2 Duress\n\nSideboard\n3 Shock\n"]));

        // Leaving it as it was, the table is to do so too.
        sit(&mut b, Some(60));
        b.act(Act::Leave);
        assert_eq!(b.bench().over, Some(Over::Leaving));
        b.act(Act::LeaveAnyway);
        assert!(shared().eq(["Deck\n17 Mountain\n23 Shock\n\nSideboard\n2 Duress\n"]) && b.goes_to(AppState::Lobby));
        b.sideboard();
        assert_eq!((b.copies("Shock"), b.bench().said.as_str()), (23, ""));

        // The connection drops in the middle of it, or the game is closed: then
        // only the server knows.
        b.act(Act::Swap(Part::Main, "Shock"));
        b.sideboard();
        assert_eq!((b.copies("Shock"), b.bench().said.as_str()), (22, ""));
        let other = LobbyInfo { code: "OTHER".into(), ..table(None, "") };
        b.app.world_mut().resource_mut::<LobbyState>().sit(other, 1);
        b.sideboard();
        assert_eq!(b.copies("Shock"), 23, "it isn't the deck of that table");
        let begun = "Deck\n3 Mountain\n5 Shock\n\nSideboard\n18 Shock\n2 Duress\n";
        b.app.world_mut().resource_mut::<LobbyState>().sit(table(None, begun), 1);
        wait(&mut b, 1.1);
        shared().count();
        b.app.insert_resource(Unfinished::default());
        b.sideboard();
        assert_eq!((b.copies("Shock"), b.bench().said.as_str()), (5, "Here is your deck as you left it."));
        wait(&mut b, 1.1);
        assert_eq!(shared().count(), 0, "it told us");
        b.act(Act::Leave);
        assert_eq!(b.bench().over, Some(Over::Leaving), "the table has another");
    }

    /// It has nothing to say of decks it never learned from.
    #[test]
    fn the_net_is_there_for_its_own_sets() {
        for (format, list, there) in [
            (MatchFormat::Sealed, "4 Shock\n4 Grizzly Bears", false),
            (MatchFormat::Sealed, "1 Memory Trap\n10 Island", true),
            (MatchFormat::Sos, "", true),
            (MatchFormat::Cube, "", false),
            (MatchFormat::default(), "1 Memory Trap", false),
        ] {
            let b = Builder::open(format, ToBuild::List { name: None, text: list.into() });
            assert_eq!(b.bench().net().is_some(), there, "{format:?} {list}");
        }
    }
}
