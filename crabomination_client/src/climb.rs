//! The climb ([`AppState::Climb`]): a small deck and nine opponents on the way up, with
//! something to choose after every win. The first loss ends it (`crabomination::climb`).
//! It is saved as it goes, and so is how far the player ever got.
//!
//! A match is one against a bot like any other, with the rival's deck, face, life, rules
//! and strength in place of what the menu has, and with the rules of the player's own.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use crabomination::adventure::STARTS;
use crabomination::climb::{Boon, Climb, FLOORS, Offer, PART, Reward, Stands, TAKEN};
use crabomination::cube::{CardFactory, card_def};
use crabomination::game::GameState;
use crabomination::mana::ColorSet;
use serde::{Deserialize, Serialize};

use crate::adventure::FACES;
use crate::deck_tile::{DeckFace, deck_tile};
use crate::menu::{AppState, DraftedDecks, DraftedSeat, MatchFormat, MatchStart, NetMode, PartOf, PendingNetMode};
use crate::net_plugin::CurrentView;
use crate::systems::modal_keys::StartHere;
use crate::systems::ui::{hover_card_preview, peek_popup};
use crate::theme::{self, UiFonts};
use crate::ui_button::{Button, Interaction};
use crate::ui_kit::{Look, body, button, card as ui_card, column, count, counted_card, heading, note, row, text};

/// Where it is kept (`crate::storage`).
const KEY: &str = "climb";

/// What its games are played as.
const FORMAT: MatchFormat = MatchFormat::Sealed;

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
struct Kept {
    /// The last one begun, over or not.
    now: Option<Climb>,
    /// The most floors the player ever had behind them, and how often that was all.
    best: u32,
    tops: u32,
}

/// What is marked of the three that one can choose from.
#[derive(Clone, Default, PartialEq, Debug)]
enum Marked {
    #[default]
    Nothing,
    /// New cards, by their places.
    Cards(Vec<usize>),
    Boon,
    /// Cards that leave the deck, by name.
    Cut(Vec<&'static str>),
}

#[derive(Resource, Default)]
pub(crate) struct Climbing {
    kept: Kept,
    marked: Marked,
    /// "Give Up" was pressed once.
    warned: bool,
}

impl Climbing {
    fn read(&mut self) {
        if let Some(kept) = crate::storage::load_json(KEY) {
            self.kept = kept;
        }
    }

    /// Change it, and write it down.
    fn change(&mut self, change: impl FnOnce(&mut Kept)) {
        change(&mut self.kept);
        if let Ok(json) = serde_json::to_string(&self.kept) {
            crate::storage::save(KEY, &json);
        }
    }

    /// The one that goes on.
    fn on(&self) -> Option<&Climb> {
        self.kept.now.as_ref().filter(|climb| matches!(climb.stands, Stands::ToPlay | Stands::ToChoose))
    }

    /// Mark a new card, or a card of the deck to leave, or the rule; what was marked of the
    /// others isn't any more. Of a card that is marked it takes the mark away, and one more
    /// than there may be takes the place of the first.
    fn mark(&mut self, act: Act, offer: &Offer, deck: &[CardFactory]) {
        fn turn<T: PartialEq>(marked: &mut Vec<T>, one: T, most: usize) {
            match marked.iter().position(|had| *had == one) {
                Some(at) => _ = marked.remove(at),
                None => marked.push(one),
            }
            if marked.len() > most {
                marked.remove(0);
            }
        }
        match act {
            Act::Card(at) => {
                let mut cards = if let Marked::Cards(cards) = &self.marked { cards.clone() } else { Vec::new() };
                turn(&mut cards, at, TAKEN);
                self.marked = Marked::Cards(cards);
            }
            Act::Boon => self.marked = if self.marked == Marked::Boon { Marked::Nothing } else { Marked::Boon },
            Act::Cut(name) => {
                let mut cut = if let Marked::Cut(cut) = &self.marked { cut.clone() } else { Vec::new() };
                // Of a card there are several of, each click takes one more, and then none.
                let of = deck.iter().filter(|card| card_def(**card).name == name).count();
                let marked = cut.iter().filter(|one| **one == name).count();
                if marked == of || cut.len() == offer.cut && marked > 0 {
                    cut.retain(|one| *one != name);
                } else {
                    cut.push(name);
                    if cut.len() > offer.cut {
                        cut.remove(0);
                    }
                }
                self.marked = Marked::Cut(cut);
            }
            _ => {}
        }
        if matches!(&self.marked, Marked::Cards(cards) if cards.is_empty()) || matches!(&self.marked, Marked::Cut(cut) if cut.is_empty()) {
            self.marked = Marked::Nothing;
        }
    }

    fn reward(&self) -> Reward {
        match &self.marked {
            Marked::Nothing => Reward::Nothing,
            Marked::Cards(at) => Reward::Cards(at.clone()),
            Marked::Boon => Reward::Boon,
            Marked::Cut(names) => Reward::Cut(names.iter().map(|name| name.to_string()).collect()),
        }
    }
}

/// The decks for the next match of `climb`.
fn meet(climb: &Climb) -> DraftedDecks {
    let rival = climb.rival();
    let seat = DraftedSeat { label: rival.face.into(), deck: rival.deck, face: rival.face.into(), ..default() };
    DraftedDecks {
        name: climb.name.clone(),
        player_deck: climb.cards(),
        others: vec![seat],
        part_of: PartOf::Climb(climb.id(), climb.floor()),
        ..default()
    }
}

// ── While a match of it is played ────────────────────────────────────────────

/// The match on the table is on this floor.
#[derive(Resource)]
pub(crate) struct AtFloor {
    of: (u64, u32),
    /// How it was before the match was over: a take-back can undo that.
    before: Option<Kept>,
}

/// The match on the table has just been started, or gone on with.
pub(crate) fn sit_down(world: &mut World) {
    match world.get_resource::<MatchStart>().map(MatchStart::part_of) {
        Some(PartOf::Climb(id, floor)) => {
            if let Some(mut climbing) = world.get_resource_mut::<Climbing>() {
                climbing.read();
            }
            world.insert_resource(AtFloor { of: (id, floor), before: None });
        }
        _ => _ = world.remove_resource::<AtFloor>(),
    }
}

/// Before the first hands: who waits there, and what the player has won.
pub(crate) fn set_up(world: &World, game: &mut GameState) {
    let Some(climb) = world.get_resource::<Climbing>().and_then(Climbing::on) else { return };
    climb.rival().sit_down(game, 1);
    climb.sit_down(game, 0);
}

/// Before the end screen, which tells how it goes on. A draw is played again.
pub(crate) fn follow_match(view: Res<CurrentView>, at: Option<ResMut<AtFloor>>, mut climbing: ResMut<Climbing>) {
    let (Some(mut at), Some(cv)) = (at, view.0.as_ref().filter(|cv| !cv.read_only)) else { return };
    let won = cv.game_over.flatten().map(|winner| cv.same_team(winner, cv.your_seat));
    match won {
        Some(won) if at.before.is_none() => {
            let here = climbing.on().is_some_and(|climb| climb.stands == Stands::ToPlay && (climb.id(), climb.floor()) == at.of);
            if !here {
                return;
            }
            at.before = Some(climbing.kept.clone());
            climbing.change(|kept| {
                let Some(climb) = &mut kept.now else { return };
                climb.played(won);
                kept.best = kept.best.max(climb.won);
                kept.tops += u32::from(climb.stands == Stands::Done);
            });
        }
        None if at.before.is_some() => {
            let before = at.before.take().unwrap_or_default();
            climbing.change(|kept| *kept = before);
        }
        _ => {}
    }
}

/// The climb's match that is on the table, if it is one.
#[derive(SystemParam)]
pub(crate) struct Here<'w> {
    at: Option<Res<'w, AtFloor>>,
    climbing: Option<Res<'w, Climbing>>,
}

impl Here<'_> {
    pub(crate) fn is_on(&self) -> bool {
        self.at.is_some()
    }
}

/// What the end screen has for a match of it.
pub(crate) fn go_on(p: &mut ChildSpawnerCommands, f: &UiFonts, here: &Here) {
    let (Some(at), Some(climbing)) = (&here.at, &here.climbing) else { return };
    let climb = climbing.kept.now.as_ref().filter(|climb| at.before.is_some() && climb.id() == at.of.0);
    let (line, label) = match climb {
        Some(climb) if climb.stands == Stands::ToChoose => {
            (format!("Floor {} is behind you, with {} to go.", climb.won, FLOORS - climb.won), "Choose Your Reward")
        }
        Some(climb) if climb.stands == Stands::Done => ("That was the last floor. You are at the top!".into(), "Back to the Climb"),
        Some(climb) => (format!("Your climb ends on floor {}.", climb.floor()), "Back to the Climb"),
        None => (format!("Nobody has won on floor {}. Play it again.", at.of.1), "Back to the Climb"),
    };
    p.spawn(body(f, line));
    p.spawn(row(14.0)).with_children(|r| {
        button(r, f, label, Look::Main, (ClimbButton, StartHere));
    });
}

// ── Its page ─────────────────────────────────────────────────────────────────

/// To this page, from the menu and from the end of a match.
#[derive(Component)]
pub(crate) struct ClimbButton;

#[derive(Component)]
struct Page;

#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Act {
    /// Begin another one with one of the [`STARTS`].
    Begin(usize),
    Play,
    /// Mark one of the new cards, the rule, or a card to leave behind.
    Card(usize),
    Boon,
    Cut(&'static str),
    /// Take what is marked.
    Take,
    GiveUp,
    ToMenu,
}

pub(crate) struct ClimbPlugin;

impl Plugin for ClimbPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Climbing>()
            .add_systems(OnEnter(AppState::Climb), enter)
            .add_systems(OnExit(AppState::Climb), leave)
            .add_systems(OnExit(AppState::InGame), |mut commands: Commands| commands.remove_resource::<AtFloor>())
            .add_systems(Update, ((press, draw).chain(), (hover_card_preview, peek_popup)).run_if(in_state(AppState::Climb)))
            .add_systems(Update, open);
    }
}

fn open(buttons: Query<&Interaction, (Changed<Interaction>, With<ClimbButton>)>, mut next: ResMut<NextState<AppState>>) {
    if buttons.iter().any(|i| *i == Interaction::Pressed) {
        next.set(AppState::Climb);
    }
}

fn enter(mut climbing: ResMut<Climbing>) {
    (climbing.marked, climbing.warned) = Default::default();
    climbing.read();
}

fn leave(mut commands: Commands, pages: Query<Entity, With<Page>>) {
    pages.iter().for_each(|page| commands.entity(page).despawn());
}

fn press(
    mut commands: Commands,
    pressed: Query<(&Interaction, &Act), Changed<Interaction>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut climbing: ResMut<Climbing>,
    mut pending: ResMut<PendingNetMode>,
    mut next: ResMut<NextState<AppState>>,
) {
    let act = pressed.iter().find(|(i, _)| **i == Interaction::Pressed).map(|(_, act)| *act);
    let Some(act) = act.or_else(|| keys.just_pressed(KeyCode::Escape).then_some(Act::ToMenu)) else { return };
    let warned = std::mem::take(&mut climbing.warned);
    match act {
        Act::Begin(start) => climbing.change(|kept| kept.now = Some(Climb::begin(start, rand::random()))),
        Act::Play => {
            if let Some(climb) = climbing.on().filter(|climb| climb.stands == Stands::ToPlay) {
                commands.insert_resource(meet(climb));
                pending.0 = Some((NetMode::LocalBot, FORMAT));
                next.set(AppState::InGame);
            }
        }
        Act::Card(_) | Act::Boon | Act::Cut(_) => {
            if let Some((offer, deck)) = climbing.on().map(|climb| (climb.offer(), climb.cards())) {
                climbing.mark(act, &offer, &deck);
            }
        }
        Act::Take => {
            let reward = climbing.reward();
            climbing.change(|kept| _ = kept.now.as_mut().is_some_and(|climb| climb.take(&reward)));
            climbing.marked = Marked::Nothing;
        }
        Act::GiveUp if warned => climbing.change(|kept| kept.now = None),
        Act::GiveUp => climbing.warned = true,
        Act::ToMenu => next.set(AppState::Menu),
    }
}

const TILE: f32 = 206.0;
const CARD_W: f32 = 74.0;
const NEW_W: f32 = 124.0;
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

fn draw(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    assets: Res<AssetServer>,
    climbing: Res<Climbing>,
    pages: Query<Entity, With<Page>>,
) {
    if !climbing.is_changed() && !pages.is_empty() {
        return;
    }
    leave(commands.reborrow(), pages);
    let f = &*fonts;
    let root = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        align_items: AlignItems::Center,
        padding: UiRect::all(Val::Px(16.0)),
        overflow: Overflow::scroll_y(),
        ..column(12.0)
    };
    let root = commands.spawn((root, BackgroundColor(theme::panel_bg()), bevy::ui_widgets::ScrollArea, Page)).id();
    commands.entity(root).with_children(|p| {
        p.spawn(Node { margin: UiRect::top(Val::Auto), ..default() });
        match climbing.on() {
            Some(climb) if climb.stands == Stands::ToChoose => choosing(p, f, &assets, climb, &climbing),
            Some(climb) => next_floor(p, f, &assets, climb, &climbing),
            None => beginning(p, f, &climbing.kept),
        }
        p.spawn(Node { margin: UiRect::bottom(Val::Auto), ..default() });
    });
}

/// "6 of 9 floors", or how often it was all of them.
fn record(kept: &Kept) -> Option<String> {
    match (kept.best, kept.tops) {
        (0, _) => None,
        (_, 1) => Some("You have been at the top once.".into()),
        (_, tops) if tops > 1 => Some(format!("You have been at the top {tops} times.")),
        (best, _) => Some(format!("The farthest you ever got: {best} of {FLOORS} floors.")),
    }
}

fn beginning(p: &mut ChildSpawnerCommands, f: &UiFonts, kept: &Kept) {
    p.spawn(heading(f, "The Climb", 30.0));
    let about = "A small deck, and nine opponents on the way up, each a little stronger than the one before. After every win you take new cards, \
                 a rule of your own, or leave cards behind. The first loss ends it, and the next climb begins from the bottom.";
    p.spawn((body(f, about), TextLayout::justify(Justify::Center), Node { max_width: Val::Px(760.0), ..default() }));
    if let Some(climb) = &kept.now {
        let line = match climb.stands {
            Stands::Done => format!("{} went all the way to the top, past nine opponents in a row!", climb.name),
            _ => format!("Your last climb, with {}, ended on floor {}.", climb.name, climb.floor()),
        };
        p.spawn(text(f, line, 17.0, theme::ACCENT_GOLD));
    }
    if let Some(record) = record(kept) {
        p.spawn(body(f, record));
    }
    p.spawn(text(f, "What would you like to begin with?", 18.0, theme::TEXT_PRIMARY));
    p.spawn(Node { align_items: AlignItems::Stretch, ..wrapped(12.0) }).with_children(|tiles| {
        for (at, ((name, colors, about), card)) in STARTS.iter().zip(FACES).enumerate() {
            let face = DeckFace { card: Some(card), colors: Some(colors.iter().copied().collect::<ColorSet>()) };
            tiles.spawn(Node { width: Val::Px(TILE), ..column(6.0) }).with_children(|c| {
                deck_tile(c, f, TILE, &face, name, "", None).insert(Act::Begin(at));
                c.spawn(note(f, *about));
            });
        }
    });
    button(p, f, "Back to Menu", Look::Quiet, Act::ToMenu);
}

/// The floors, from the first to the last: those behind, the one that is next, and a boss on
/// every third.
fn floors(p: &mut ChildSpawnerCommands, f: &UiFonts, climb: &Climb) {
    p.spawn(wrapped(8.0)).with_children(|r| {
        for floor in 1..=FLOORS {
            let boss = floor.is_multiple_of(PART);
            let next = floor == climb.won + 1;
            let (bg, ink) = match floor <= climb.won {
                true => (theme::BUTTON_PRIMARY_BG, theme::TEXT_PRIMARY),
                false if next => (theme::ACCENT_GOLD, Color::BLACK),
                false => (theme::FIELD_BG, theme::text_secondary()),
            };
            let node = Node {
                min_width: Val::Px(if boss { 70.0 } else { 38.0 }),
                height: Val::Px(30.0),
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::all(Val::Px(5.0)),
                ..row(0.0)
            };
            let label = if boss { format!("{floor} Boss") } else { floor.to_string() };
            r.spawn((node, BackgroundColor(bg))).with_child(text(f, label, 14.0, ink));
        }
    });
}

/// The rules of the player's own, each with its card if it is one.
fn boons(p: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, climb: &Climb) {
    if climb.boons().next().is_none() {
        return;
    }
    p.spawn(text(f, "Your rules", 16.0, theme::ACCENT_GOLD));
    p.spawn(wrapped(14.0)).with_children(|r| climb.boons().for_each(|boon| of_boon(r, f, assets, boon, 44.0, 230.0)));
}

fn of_boon(p: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, boon: &Boon, card_w: f32, wide: f32) {
    p.spawn(Node { max_width: Val::Px(wide), ..row(8.0) }).with_children(|r| {
        if let Some(card) = boon.card {
            ui_card(r, f, assets, card, card_w);
        }
        r.spawn(Node { flex_shrink: 1.0, ..column(2.0) }).with_children(|c| {
            c.spawn(text(f, boon.name, 14.0, theme::TEXT_PRIMARY));
            c.spawn(note(f, boon.rule));
        });
    });
}

/// Who waits on the next floor, and what the player has to beat them with.
fn next_floor(p: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, climb: &Climb, climbing: &Climbing) {
    let (rival, floor) = (climb.rival(), climb.floor());
    p.spawn(heading(f, format!("The Climb: Floor {floor}"), 28.0));
    floors(p, f, climb);
    let part = ((floor - 1) / PART) as usize;
    p.spawn(Node { align_items: AlignItems::Center, ..row(18.0) }).with_children(|r| {
        let face = DeckFace { card: Some(rival.face), colors: Some(rival.colors) };
        let life = format!("{} life", rival.life);
        deck_tile(r, f, TILE, &face, rival.face, &life, rival.boss.then_some("Boss"));
        r.spawn(Node { max_width: Val::Px(460.0), ..column(5.0) }).with_children(|c| {
            c.spawn(text(f, format!("{} waits for you, with {} life and a deck of cards from {}.", rival.face, rival.life, climb.sets()[part].title()), 15.0, theme::TEXT_PRIMARY));
            for twist in rival.twists {
                c.spawn(text(f, twist.rule(rival.face), 15.0, theme::ACCENT_GOLD));
            }
            c.spawn(body(f, match floor {
                FLOORS => "Beat them, and you are at the top.",
                _ if rival.boss => "Beat them for the better rewards. If you lose, the climb is over.",
                _ => "Win, and you choose a reward. If you lose, the climb is over.",
            }));
        });
    });
    boons(p, f, assets, climb);
    let deck = climb.cards();
    p.spawn(text(f, format!("Your deck: {} ({})", climb.name, count(deck.len(), "card")), 16.0, theme::ACCENT_GOLD));
    p.spawn(wrapped(6.0)).with_children(|cards| {
        for (name, n) in crate::famous::counted(&deck) {
            counted_card(cards, f, assets, name, n, CARD_W);
        }
    });
    p.spawn(wrapped(12.0)).with_children(|r| {
        button(r, f, "Play", Look::Main, (Act::Play, StartHere));
        button(r, f, "Back to Menu", Look::Plain, Act::ToMenu);
        button(r, f, if climbing.warned { "Give Up This Climb" } else { "Give Up" }, Look::Quiet, Act::GiveUp);
    });
    p.spawn(note(f, match climbing.warned {
        true => "Then you begin again at the bottom. Press it once more if you mean it.",
        false => "It is saved as it is. Go on whenever you like.",
    }));
}

/// The three that there are to choose from after a win.
fn choosing(p: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, climb: &Climb, climbing: &Climbing) {
    let (offer, deck) = (climb.offer(), climb.cards());
    let gold = || Outline::new(Val::Px(3.0), Val::Px(1.0), theme::ACCENT_GOLD);
    p.spawn(heading(f, format!("Floor {} Is Behind You", climb.won), 28.0));
    floors(p, f, climb);
    p.spawn(body(f, "Take one of these three with you: new cards, the rule, or a smaller deck."));
    let section = || Node {
        padding: UiRect::all(Val::Px(12.0)),
        border_radius: BorderRadius::all(Val::Px(7.0)),
        align_items: AlignItems::Center,
        flex_shrink: 0.0,
        ..column(8.0)
    };
    let title = |c: &mut ChildSpawnerCommands, title: &str, about: String| {
        c.spawn(text(f, title, 16.0, theme::ACCENT_GOLD));
        c.spawn(note(f, about));
    };
    p.spawn(Node { align_items: AlignItems::Stretch, ..wrapped(14.0) }).with_children(|r| {
        r.spawn((section(), BackgroundColor(theme::PANEL_BG_RAISED))).with_children(|c| {
            title(c, "New cards", format!("Up to {TAKEN} of them. Take {TAKEN}, and a land comes along."));
            c.spawn(row(8.0)).with_children(|r| {
                for (at, card) in offer.cards.iter().enumerate() {
                    let mut card = ui_card(r, f, assets, card_def(*card).name, NEW_W);
                    card.insert(Act::Card(at));
                    if matches!(&climbing.marked, Marked::Cards(cards) if cards.contains(&at)) {
                        card.insert(gold());
                    }
                }
            });
        });
        if let Some(boon) = offer.boon {
            r.spawn((section(), BackgroundColor(theme::PANEL_BG_RAISED))).with_children(|c| {
                title(c, "A rule of your own", "In every match from now on.".into());
                let node = Node {
                    width: Val::Px(270.0),
                    flex_grow: 1.0,
                    padding: UiRect::all(Val::Px(10.0)),
                    border_radius: BorderRadius::all(Val::Px(5.0)),
                    justify_content: JustifyContent::Center,
                    ..row(0.0)
                };
                let mut tile = c.spawn((Button, node, BackgroundColor(theme::FIELD_BG), theme::HoverTint::new(theme::FIELD_BG), Act::Boon));
                tile.with_children(|c| of_boon(c, f, assets, boon, 84.0, 250.0));
                if climbing.marked == Marked::Boon {
                    tile.insert(gold());
                }
            });
        }
    });
    p.spawn((section(), BackgroundColor(theme::PANEL_BG_RAISED))).with_children(|c| {
        title(c, "Leave cards behind", format!("Up to {} of your {}, so that you draw the others more often.", offer.cut, count(deck.len(), "card")));
        c.spawn(Node { max_width: Val::Px(WIDE - 30.0), ..wrapped(6.0) }).with_children(|cards| {
            for (name, n) in crate::famous::counted(&deck) {
                let cut = match &climbing.marked {
                    Marked::Cut(cut) => cut.iter().filter(|one| **one == name).count() as u32,
                    _ => 0,
                };
                let mut card = counted_card(cards, f, assets, name, n - cut, CARD_W);
                card.insert(Act::Cut(name));
                if cut > 0 {
                    card.insert(Outline::new(Val::Px(3.0), Val::Px(1.0), theme::ACCENT_ORANGE));
                }
            }
        });
    });
    boons(p, f, assets, climb);
    // As high as the button is once there is something to take.
    p.spawn(Node { min_height: Val::Px(46.0), ..wrapped(12.0) }).with_children(|r| {
        let label = match &climbing.marked {
            Marked::Nothing => "Take Nothing".into(),
            Marked::Cards(cards) => format!("Take {}", count(cards.len(), "Card")),
            Marked::Boon => "Take the Rule".into(),
            Marked::Cut(cut) => format!("Leave {} Behind", count(cut.len(), "Card")),
        };
        let look = if climbing.marked == Marked::Nothing { Look::Plain } else { Look::Main };
        button(r, f, label, look, Act::Take);
        button(r, f, "Back to Menu", Look::Quiet, Act::ToMenu);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(app: &mut App, act: Act) {
        let button = app.world_mut().spawn((Interaction::Pressed, act)).id();
        app.update();
        app.world_mut().despawn(button);
    }

    fn on_the_page() -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .insert_state(AppState::Climb)
            .init_resource::<Climbing>()
            .init_resource::<PendingNetMode>()
            .init_resource::<CurrentView>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, press);
        // On this thread, whose storage is the test's.
        app.edit_schedule(Update, |s| _ = s.set_executor(bevy::ecs::schedule::SingleThreadedExecutor::new()));
        app
    }

    fn now(app: &App) -> Climb {
        app.world().resource::<Climbing>().kept.now.clone().expect("one was begun")
    }

    /// Sit down to the match that was asked for, and have it end as given.
    fn play(app: &mut App, winners: &[Option<usize>]) {
        at(app, Act::Play);
        let decks = app.world_mut().remove_resource::<DraftedDecks>().expect("it is to be played");
        let mut dealt = crate::dealing::deal_drafted(decks.clone(), "Ann");
        app.insert_resource(MatchStart::new(NetMode::LocalBot, FORMAT, None, Some(decks)));
        sit_down(app.world_mut());
        set_up(app.world(), &mut dealt.state);
        let rival = now(app).rival();
        let them = &dealt.state.players[1];
        assert_eq!((them.life, them.look.portrait.as_str(), them.name.as_str()), (rival.life, rival.face, rival.face));
        for winner in winners {
            let mut view = crabomination::server::view::project(&dealt.state, 0);
            view.game_over = winner.map(Some);
            app.insert_resource(CurrentView(Some(view)));
            app.world_mut().run_system_cached(follow_match).unwrap();
        }
    }

    /// Up a floor with new cards, another with a rule, another with a smaller deck; and the
    /// first loss ends it. All of it is there the next time, and what was taken back isn't.
    #[test]
    fn a_climb_goes_up_until_it_is_lost() {
        let mut app = on_the_page();
        at(&mut app, Act::Begin(3));
        let first = now(&app);
        assert_eq!((first.stands, first.floor(), first.cards().len()), (Stands::ToPlay, 1, 24));
        // Lost, taken back, and won.
        play(&mut app, &[None, Some(1), None, Some(0), Some(0)]);
        assert_eq!((now(&app).stands, now(&app).won), (Stands::ToChoose, 1));

        at(&mut app, Act::Cut("Mountain"));
        at(&mut app, Act::Card(0));
        at(&mut app, Act::Card(2));
        at(&mut app, Act::Card(4));
        assert_eq!(app.world().resource::<Climbing>().marked, Marked::Cards(vec![2, 4]), "no more than two");
        at(&mut app, Act::Take);
        assert_eq!((now(&app).stands, now(&app).floor(), now(&app).cards().len()), (Stands::ToPlay, 2, 27));

        play(&mut app, &[Some(0)]);
        at(&mut app, Act::Boon);
        at(&mut app, Act::Take);
        assert_eq!(now(&app).boons().count(), 1);

        play(&mut app, &[Some(0)]);
        // Three of them after a boss: one more than there may be, and the first is back.
        let climb = now(&app);
        let (has, cut) = (climb.cards().len(), climb.offer().cut);
        let land = crate::famous::counted(&climb.cards()).into_iter().find(|(_, n)| *n as usize > cut).unwrap().0;
        (0..cut).for_each(|_| at(&mut app, Act::Cut(land)));
        at(&mut app, Act::Take);
        assert_eq!(now(&app).cards().len(), has - cut);

        play(&mut app, &[Some(1)]);
        let kept = app.world().resource::<Climbing>().kept.clone();
        assert_eq!((now(&app).stands, now(&app).floor(), kept.best, kept.tops), (Stands::Lost, 4, 3, 0));
        assert!(app.world().resource::<Climbing>().on().is_none());
        assert_eq!(record(&kept).unwrap(), "The farthest you ever got: 3 of 9 floors.");

        app.insert_resource(Climbing::default());
        app.world_mut().run_system_cached(enter).unwrap();
        assert_eq!(app.world().resource::<Climbing>().kept, kept);

        // A match of the one that is over is nobody's.
        at(&mut app, Act::Begin(0));
        assert_ne!(now(&app).id(), first.id());
        app.insert_resource(AtFloor { of: (first.id(), 1), before: None });
        app.world_mut().run_system_cached(follow_match).unwrap();
        assert_eq!((now(&app).stands, now(&app).won), (Stands::ToPlay, 0));
    }

    #[test]
    fn giving_up_takes_two_presses_in_a_row() {
        let mut app = on_the_page();
        at(&mut app, Act::Begin(1));
        at(&mut app, Act::GiveUp);
        at(&mut app, Act::Boon);
        at(&mut app, Act::GiveUp);
        assert!(app.world().resource::<Climbing>().on().is_some());
        at(&mut app, Act::GiveUp);
        assert!(app.world().resource::<Climbing>().on().is_none());
    }

    /// Past the last floor one is at the top, and is told so.
    #[test]
    fn the_last_floor_is_the_top() {
        let mut app = on_the_page();
        at(&mut app, Act::Begin(2));
        app.world_mut().resource_mut::<Climbing>().change(|kept| kept.now.as_mut().unwrap().won = FLOORS - 1);
        play(&mut app, &[Some(0)]);
        let kept = &app.world().resource::<Climbing>().kept;
        assert_eq!((kept.now.as_ref().unwrap().stands, kept.best, kept.tops), (Stands::Done, FLOORS, 1));
        assert_eq!(record(kept).unwrap(), "You have been at the top once.");
    }
}
