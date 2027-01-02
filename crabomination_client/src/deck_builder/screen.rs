//! The deck builder on screen. It is laid out once; what follows the
//! [`Bench`] is written, or a list of cards laid out again, when that changes.

use bevy::input::mouse::MouseScrollUnit;
use bevy::picking::events::PointerScroll;
use bevy::prelude::*;
use crabomination::bracket::Verdict as BracketVerdict;
use crabomination::decklist::fold_name;
use crabomination::format::{CardPool, CommanderKind};
use crabomination::mana::Color as Mana;
use crabomination::printings;

use super::cards::{self, Card, Cards, Kind, Order, RARITIES, VALUES, rarity_bit};
use super::deck::{self, Deck, Part, Ruling, Stats};
use super::{art, combos, net, versions};
use super::query::{EXAMPLES, Search};
use super::around::{self, Step};
use super::{Act, Bench, Between, Do, Field, HAND, Over, Seek, Supply};
use crate::look_back::{LastDraft, LookBackButton};
use crate::mana_text::{ManaText, mana_text};
use crate::menu::{FormatPick, MatchFormat, MenuFields};
use crate::scryfall::card_front_asset_path;
use crate::systems::lobby_ui::{chat_button, deck_clock, put_aside_button, sentence};
use crate::systems::ui_card_hover::{PreviewAnchor, UiCardHover};
use crate::theme::{self, HoverTint, RADIUS_BUTTON, UiFonts};
use crate::ui_button::Button;
use crate::ui_kit::{
    FieldEntered, FieldFocus, Look, Pick, TextField, button, button_with, column, count, note, panel, pick, row, set_text, show,
    text, text_field, with_node,
};

/// Can play a game of its own.
pub(super) const NATIVE: bool = cfg!(not(target_arch = "wasm32"));

/// The deck, beside the cards.
pub(crate) const SIDE_W: f32 = 372.0;
const GAP: f32 = 8.0;
/// About how wide a card in the grid is: it stretches to fill the row.
const CARD_W: f32 = 150.0;
/// A card's height to its width.
pub(super) const TALL: f32 = 88.0 / 63.0;
/// The curve's tallest bar.
const BAR_H: f32 = 40.0;
/// How much of what is wrong with a deck there is room for.
const PROBLEMS: usize = 3;

#[derive(Component)]
pub(super) struct BuilderRoot;
#[derive(Component)]
pub(super) struct CardGrid;
#[derive(Component)]
pub(super) struct List;
#[derive(Component)]
pub(super) struct Verdict;
#[derive(Component)]
pub(super) struct CurveBar(usize);
#[derive(Component)]
pub(super) struct ColorCounts;

/// A text that follows the bench.
#[derive(Component, Clone, Copy, PartialEq)]
pub(super) enum Says {
    /// The way out, and into a game.
    Back,
    Play,
    /// The match the deck is in.
    Match,
    Status,
    /// What the mouse does, while there is no status in its way.
    Hint,
    /// What the grid shows, and how much of it.
    Found,
    /// In its place while there is nothing in it.
    Nothing,
    Page,
    DeckTab,
    SideTab,
    Average,
    CurveCount(usize),
    /// Who has advice, what they make of the deck, and what they can do for
    /// it.
    Advisor,
    Rating,
    Help,
    /// The deck's Commander bracket.
    Bracket,
    Combos,
    /// How far bots are with testing it.
    #[cfg(not(target_arch = "wasm32"))]
    Test,
    /// The cards that Constructed is played with.
    Cards,
    /// The set whose cards show.
    Set,
    /// A row of the list's.
    Copies(Part, &'static str),
    Section(Part, Option<Kind>),
}

/// The label of a button that can't always do something.
#[derive(Component)]
pub(super) struct Dims(Act);

/// A part of the screen that isn't always there.
#[derive(Component)]
pub(super) enum Sometimes {
    /// While a commander is being chosen.
    Seeking,
    /// While the deck can have a sideboard.
    Side,
    /// While there is help with the deck, and while that is the deck net's.
    Advice,
    Picks,
    /// While the deck has a bracket.
    Bracket,
    /// While it has combos, or nearly.
    Combos,
    /// While the deck has a pool to be built from.
    Pool,
    /// While it could open one.
    NoPool,
    /// While there is a choice of what cards to play with.
    Constructed,
    /// While it is a deck of the player's, to keep as they like.
    Theirs,
    /// While that is saved.
    Saved,
    /// While it can be another kind of deck, too.
    Free,
    /// Between two games of a match.
    Between,
    /// While we know the picks it is of.
    Drafted,
    /// While there are basic lands for the taking.
    Lands,
}

/// How many of a card the deck has, on the card in the grid.
#[derive(Component)]
pub(super) struct Badge(&'static str);
#[derive(Component)]
pub(super) struct BadgeCount(&'static str);

#[derive(Component)]
pub(super) struct OverRoot(Over);

pub(super) fn hover(name: &str) -> UiCardHover {
    UiCardHover { path: card_front_asset_path(name), name: name.to_string(), id: None }
}

// ── Laying it out ────────────────────────────────────────────────────────────

pub(super) fn spawn(mut commands: Commands, fonts: Res<UiFonts>, mut focus: ResMut<FieldFocus>) {
    let f = &*fonts;
    let mut search = None;
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(14.0)),
                ..column(10.0)
            },
            BackgroundColor(theme::overlay_bg()),
            BuilderRoot,
        ))
        .with_children(|p| {
            header(p, f);
            p.spawn(Node {
                flex_grow: 1.0,
                flex_basis: Val::Px(0.0),
                min_height: Val::Px(0.0),
                column_gap: Val::Px(14.0),
                ..default()
            })
            .with_children(|p| {
                p.spawn(Node {
                    flex_grow: 1.0,
                    flex_basis: Val::Px(0.0),
                    min_width: Val::Px(0.0),
                    ..column(8.0)
                })
                .with_children(|p| {
                    search = Some(filters(p, f));
                    grid(p, f);
                    footer(p, f);
                });
                side(p, f);
            });
        });
    // Typing finds a card from the start.
    focus.0 = search;
}

pub(super) fn despawn(
    mut commands: Commands,
    ours: Query<
        Entity,
        Or<(
            With<BuilderRoot>,
            With<OverRoot>,
            With<super::Pasted>,
            With<crate::systems::ui::HoverCardPreview>,
            With<crate::systems::ui::PeekPopup>,
        )>,
    >,
) {
    ours.iter().for_each(|e| commands.entity(e).despawn());
}

pub(super) fn spacer(p: &mut ChildSpawnerCommands) {
    p.spawn(Node { flex_grow: 1.0, ..default() });
}

fn dimming(p: &mut ChildSpawnerCommands, f: &UiFonts, label: &str, look: Look, act: Act) {
    button_with(p, f, label, look, act, Dims(act));
}

fn header(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    p.spawn(Node { flex_shrink: 0.0, ..row(10.0) }).with_children(|h| {
        button_with(h, f, "", Look::Plain, Act::Leave, Says::Back);
        h.spawn((text(f, "", 18.0, theme::ACCENT_GOLD), Says::Match, Sometimes::Between));
        h.spawn(deck_clock(f, false));
        button(h, f, "Look Back", Look::Quiet, (LookBackButton, Sometimes::Drafted));
        let name = TextField { text: String::new(), hint: "Name your deck", max: 40, accepts: |c| !c.is_control() };
        let mut name = text_field(h, f, name, Field::Name);
        name.insert(Sometimes::Theirs);
        with_node(name, |mut n| {
            n.flex_grow = 0.0;
            n.flex_basis = Val::Px(230.0);
        });
        h.spawn((row(4.0), Sometimes::Free)).with_children(|formats| {
            for format in MatchFormat::ALL {
                let label = if format.is_constructed() { format.kind() } else { format.label() };
                pick(formats, f, label, None, FormatPick { format });
            }
        });
        spacer(h);
        dimming(h, f, "Undo", Look::Quiet, Act::Undo);
        dimming(h, f, "Redo", Look::Quiet, Act::Redo);
        button(h, f, "Save", Look::Plain, (Act::Save, Sometimes::Theirs));
        button_with(h, f, "", Look::Primary, Act::Play, Says::Play);
    });
}

/// A small [`Pick`] that stands for an act.
fn toggle(p: &mut ChildSpawnerCommands, f: &UiFonts, label: &str, act: impl Bundle) {
    with_node(pick(p, f, label, None, act), |mut n| n.padding = UiRect::axes(Val::Px(9.0), Val::Px(4.0)));
}

/// The same in a dialog, which is drawn anew when it is pressed.
pub(super) fn option(p: &mut ChildSpawnerCommands, f: &UiFonts, label: &str, on: bool, act: Act) {
    let mut option = pick(p, f, label, None, act);
    option.insert(Pick(on));
    with_node(option, |mut n| n.padding = UiRect::axes(Val::Px(9.0), Val::Px(4.0)));
}

fn mana_button(p: &mut ChildSpawnerCommands, symbol: String, bg: Color, act: impl Bundle) {
    p.spawn((
        Button,
        Node {
            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(RADIUS_BUTTON),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(bg),
        BorderColor::all(Color::NONE),
        HoverTint::new(bg),
        act,
    ))
    .with_child(mana_text(symbol, 15.0, theme::TEXT_PRIMARY));
}

fn symbol(color: Mana) -> String {
    format!("{{{}}}", ["W", "U", "B", "R", "G"][color as usize])
}

/// The search, and what narrows it down. Returns the search field.
fn filters(p: &mut ChildSpawnerCommands, f: &UiFonts) -> Entity {
    let mut search = Entity::PLACEHOLDER;
    p.spawn(Node { flex_shrink: 0.0, ..row(8.0) }).with_children(|r| {
        let field = TextField {
            text: String::new(),
            // Whole in a 1024 px window; "Tips" says what it looks in.
            hint: "Search, or t:goblin pow>2",
            max: 120,
            accepts: |c| !c.is_control(),
        };
        search = text_field(r, f, field, Field::Search).id();
        button(r, f, "Tips", Look::Quiet, Act::Tips);
        dimming(r, f, "Clear", Look::Quiet, Act::ClearFilter);
        r.spawn(row(4.0)).with_children(|r| {
            r.spawn(note(f, "By"));
            for order in Order::ALL {
                match order {
                    Order::Net => toggle(r, f, order.label(), (Act::Order(order), Sometimes::Picks)),
                    _ => toggle(r, f, order.label(), Act::Order(order)),
                }
            }
        });
    });
    let line = || Node { flex_shrink: 0.0, flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(6.0), ..row(4.0) };
    let gap = |r: &mut ChildSpawnerCommands| _ = r.spawn(Node { width: Val::Px(8.0), ..default() });
    p.spawn(line()).with_children(|r| {
        for color in Mana::ALL {
            mana_button(r, symbol(color), theme::FIELD_BG, (Pick(false), Act::Color(color)));
        }
        mana_button(r, "{C}".into(), theme::FIELD_BG, (Pick(false), Act::Colorless));
        gap(r);
        for value in 0..VALUES {
            toggle(r, f, &value_label(value), Act::Value(value));
        }
        gap(r);
        let cards = button_with(r, f, "", Look::Plain, (Act::ChooseCards, Sometimes::Constructed), Says::Cards);
        with_node(cards, |mut n| n.padding = UiRect::axes(Val::Px(9.0), Val::Px(4.0)));
        toggle(r, f, "Legal only", Act::Legal);
        toggle(r, f, "My pool only", (Act::Pool, Sometimes::Pool));
        let open = button(r, f, "Open a Sealed Pool", Look::Plain, (Act::ChoosePool, Sometimes::NoPool));
        with_node(open, |mut n| n.padding = UiRect::axes(Val::Px(9.0), Val::Px(4.0)));
    });
    p.spawn(line()).with_children(|r| {
        for kind in Kind::ALL {
            toggle(r, f, kind.label(), Act::Kind(kind));
        }
        gap(r);
        for rarity in RARITIES {
            toggle(r, f, rarity.label(), Act::Rarity(rarity));
        }
        gap(r);
        let set = button_with(r, f, "", Look::Plain, Act::ChooseSet, Says::Set);
        with_node(set, |mut n| n.padding = UiRect::axes(Val::Px(9.0), Val::Px(4.0)));
    });
    search
}

fn value_label(value: usize) -> String {
    if value + 1 == VALUES { format!("{value}+") } else { value.to_string() }
}

fn grid(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    p.spawn(Node { flex_shrink: 0.0, min_height: Val::Px(30.0), ..row(8.0) }).with_children(|r| {
        r.spawn((text(f, "", 14.0, theme::text_body()), Says::Found));
        with_node(button(r, f, "Cancel", Look::Faint, (Act::Seek(Seek::Cards), Sometimes::Seeking)), |mut n| {
            n.display = Display::None;
        });
        spacer(r);
        dimming(r, f, "Previous", Look::Faint, Act::Turn(-1));
        r.spawn((note(f, ""), Says::Page));
        dimming(r, f, "Next", Look::Faint, Act::Turn(1));
    });
    let all = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    };
    p.spawn(Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::Px(0.0), ..default() }).with_children(
        |p| {
            p.spawn((
                Node { justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..all.clone() },
                Pickable::IGNORE,
                children![(text(f, "", 16.0, theme::text_secondary()), Says::Nothing)],
            ));
            p.spawn((
                Node {
                    flex_wrap: FlexWrap::Wrap,
                    align_content: AlignContent::FlexStart,
                    align_items: AlignItems::FlexStart,
                    column_gap: Val::Px(GAP),
                    row_gap: Val::Px(GAP),
                    overflow: Overflow::clip(),
                    ..all
                },
                CardGrid,
            ))
            .observe(turn_by_wheel);
        },
    );
}

/// How far a trackpad moves for a page, in pixels.
const PAGE_SCROLL: f32 = 120.0;

fn turn_by_wheel(scroll: On<PointerScroll>, mut todo: MessageWriter<Do>, mut so_far: Local<f32>) {
    *so_far += match scroll.unit {
        // A notch of the wheel is a page, however much of a line it is.
        MouseScrollUnit::Line => scroll.y.signum() * if scroll.y == 0.0 { 0.0 } else { PAGE_SCROLL },
        MouseScrollUnit::Pixel => scroll.y,
    };
    let pages = (*so_far / PAGE_SCROLL).trunc();
    if pages != 0.0 {
        *so_far -= pages * PAGE_SCROLL;
        todo.write(Do(Act::Turn(-pages as i32)));
    }
}

fn footer(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    p.spawn(Node { flex_shrink: 0.0, min_height: Val::Px(18.0), ..row(12.0) }).with_children(|r| {
        chat_button(r, f);
        put_aside_button(r, f);
        r.spawn((text(f, "", 14.0, theme::ACCENT_ORANGE), Says::Status));
        spacer(r);
        r.spawn((note(f, ""), Says::Hint));
    });
}

fn side(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    let mut side = panel(p, f, "", |p| {
        p.spawn(Node { flex_shrink: 0.0, ..row(4.0) }).with_children(|tabs| {
            for (side, says) in [(false, Says::DeckTab), (true, Says::SideTab)] {
                let mut tab = tabs.spawn((
                    Pick(false),
                    Node {
                        padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        border_radius: BorderRadius::all(RADIUS_BUTTON),
                        ..default()
                    },
                    BackgroundColor(theme::FIELD_BG),
                    BorderColor::all(Color::NONE),
                    HoverTint::new(theme::FIELD_BG),
                    Act::ShowSide(side),
                    children![(text(f, "", 14.0, theme::TEXT_PRIMARY), says)],
                ));
                if side {
                    tab.insert(Sometimes::Side);
                }
            }
            spacer(tabs);
            let versions = button(tabs, f, "Versions", Look::Faint, (Act::Versions(versions::Step::Show), Sometimes::Saved));
            with_node(versions, |mut n| n.padding = UiRect::axes(Val::Px(9.0), Val::Px(4.0)));
        });
        p.spawn((
            Node {
                flex_grow: 1.0,
                flex_basis: Val::Px(0.0),
                min_height: Val::Px(0.0),
                overflow: Overflow::scroll_y(),
                ..column(0.0)
            },
            bevy::ui_widgets::ScrollArea,
            List,
        ));
        p.spawn((Node { flex_shrink: 0.0, ..row(4.0) }, Sometimes::Lands)).with_children(|r| {
            r.spawn(note(f, "Lands"));
            for color in Mana::ALL {
                let land = deck::basic(color);
                mana_button(r, symbol(color), theme::BUTTON_NEUTRAL_BG, (Act::More(Part::Main, land), hover(land)));
            }
            spacer(r);
            button(r, f, "Suggest", Look::Faint, Act::SuggestLands);
        });
        p.spawn((Node { flex_shrink: 0.0, ..row(8.0) }, Sometimes::Advice)).with_children(|r| {
            r.spawn((note(f, ""), TextLayout::no_wrap(), Says::Advisor));
            r.spawn((text(f, "", 13.0, theme::text_body()), TextLayout::no_wrap(), Says::Rating));
            spacer(r);
            let help = button_with(r, f, "", Look::Plain, Act::Help, (Dims(Act::Help), Says::Help));
            with_node(help, |mut n| n.padding = UiRect::axes(Val::Px(9.0), Val::Px(3.0)));
        });
        p.spawn((Node { flex_shrink: 0.0, ..row(8.0) }, Sometimes::Bracket)).with_children(|r| {
            r.spawn((note(f, "Bracket"), TextLayout::no_wrap()));
            r.spawn((text(f, "", 13.0, theme::text_body()), TextLayout::no_wrap(), Says::Bracket));
            spacer(r);
            let why = button(r, f, "Why, and Win Odds", Look::Plain, Act::Strength);
            with_node(why, |mut n| n.padding = UiRect::axes(Val::Px(9.0), Val::Px(3.0)));
        });
        p.spawn((Node { flex_shrink: 0.0, ..row(8.0) }, Sometimes::Combos)).with_children(|r| {
            r.spawn((note(f, "Combos"), TextLayout::no_wrap()));
            r.spawn((text(f, "", 13.0, theme::text_body()), TextLayout::no_wrap(), Says::Combos));
            spacer(r);
            let show = button(r, f, "Show", Look::Plain, Act::Combos(combos::Step::Show));
            with_node(show, |mut n| n.padding = UiRect::axes(Val::Px(9.0), Val::Px(3.0)));
        });
        curve(p, f);
        // Two lines high, so that what is above it seldom moves.
        p.spawn((Node { flex_shrink: 0.0, min_height: Val::Px(37.0), ..column(3.0) }, Verdict));
        p.spawn(Node { flex_shrink: 0.0, ..row(6.0) }).with_children(|r| {
            // Four of them, close together to fit.
            let near = |b: EntityCommands| with_node(b, |mut n| n.padding = UiRect::axes(Val::Px(10.0), Val::Px(8.0)));
            near(button(r, f, "Sample Hand", Look::Plain, Act::Hand));
            #[cfg(not(target_arch = "wasm32"))]
            near(button_with(r, f, "", Look::Plain, (Act::ShowTest, Sometimes::Theirs), Says::Test));
            near(button(r, f, "Copy", Look::Quiet, Act::Copy));
            near(button(r, f, "Paste", Look::Quiet, (Act::Paste, Sometimes::Free)));
        });
    });
    side.insert(PreviewAnchor);
    with_node(side, |mut n| {
        n.width = Val::Px(SIDE_W);
        n.flex_shrink = 0.0;
        n.padding = UiRect::all(Val::Px(12.0));
        n.row_gap = Val::Px(9.0);
    });
}

/// How many spells there are of each mana value.
fn curve(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    p.spawn(Node { flex_shrink: 0.0, ..column(3.0) }).with_children(|p| {
        p.spawn(row(8.0)).with_children(|r| {
            // Short, for a deck of five colours to fit beside it.
            r.spawn((note(f, "Curve"), TextLayout::no_wrap()));
            r.spawn((mana_text("", 12.0, theme::text_body()), ColorCounts));
            spacer(r);
            r.spawn((note(f, ""), TextLayout::no_wrap(), Says::Average));
        });
        let bars = Node {
            height: Val::Px(BAR_H + 17.0),
            align_items: AlignItems::FlexEnd,
            border: UiRect::bottom(Val::Px(1.0)),
            ..default()
        };
        p.spawn((bars, BorderColor::all(theme::text_muted().with_alpha(0.35)))).with_children(|bars| {
            for value in 0..VALUES {
                bars.spawn(Node {
                    flex_grow: 1.0,
                    flex_basis: Val::Px(0.0),
                    align_items: AlignItems::Center,
                    ..column(2.0)
                })
                .with_children(|bar| {
                    bar.spawn((text(f, "", 12.0, theme::text_body()), Says::CurveCount(value)));
                    bar.spawn((
                        Node {
                            width: Val::Px(22.0),
                            height: Val::Px(0.0),
                            border_radius: BorderRadius::top(Val::Px(4.0)),
                            ..default()
                        },
                        BackgroundColor(BAR),
                        CurveBar(value),
                    ));
                });
            }
        });
        p.spawn(Node::default()).with_children(|labels| {
            for value in 0..VALUES {
                labels
                    .spawn(Node {
                        flex_grow: 1.0,
                        flex_basis: Val::Px(0.0),
                        justify_content: JustifyContent::Center,
                        ..default()
                    })
                    .with_child(text(f, value_label(value), 12.0, theme::text_secondary()));
            }
        });
    });
}

const BAR: Color = Color::srgb(0.36, 0.56, 0.85);

// ── The cards to choose from ─────────────────────────────────────────────────

/// How the grid's cards fill it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Fit {
    across: usize,
    down: usize,
    /// The width of one.
    width: f32,
}

impl Fit {
    /// Whole rows of cards about [`CARD_W`] wide, stretched to fill the width.
    fn of(size: Vec2) -> Option<Fit> {
        if size.x < CARD_W || size.y < 60.0 {
            return None;
        }
        let rows = |down: usize| {
            let height = (size.y - GAP * (down - 1) as f32) / down as f32;
            let across = ((size.x + GAP) / (height / TALL + GAP)).ceil().max(1.0) as usize;
            // Rounded down, or the last of a row may go to the next.
            let width = ((size.x - GAP * (across - 1) as f32) / across as f32).floor().min(height / TALL);
            Fit { across, down, width }
        };
        (1..=8).map(rows).min_by(|a, b| (a.width - CARD_W).abs().total_cmp(&(b.width - CARD_W).abs()))
    }

    fn cards(self) -> usize {
        self.across * self.down
    }
}

pub(super) fn draw_cards(
    mut commands: Commands,
    mut bench: ResMut<Bench>,
    grid: Query<(Entity, &ComputedNode), With<CardGrid>>,
    assets: Res<AssetServer>,
    fonts: Res<UiFonts>,
    mut drawn: Local<Option<(Entity, Fit, Vec<&'static str>)>>,
) {
    let Ok((grid, node)) = grid.single() else { return };
    let Some(fit) = Fit::of(node.size() * node.inverse_scale_factor()) else { return };
    if bench.per_page != fit.cards() {
        // In a window that changes size, stay about where it was.
        bench.page = bench.page * bench.per_page / fit.cards();
        bench.per_page = fit.cards();
    }
    let here = bench.found.iter().skip(bench.page * bench.per_page).take(bench.per_page);
    if let Some((at, was, names)) = &*drawn
        && (*at, *was) == (grid, fit)
        && names.iter().copied().eq(here.clone().map(|c| c.name))
    {
        return;
    }
    let names: Vec<_> = here.map(|c| c.name).collect();
    commands.entity(grid).despawn_related::<Children>().with_children(|p| {
        for name in &names {
            tile(p, &fonts, &assets, name, fit.width);
        }
    });
    *drawn = Some((grid, fit, names));
}

fn tile(p: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, name: &'static str, width: f32) {
    p.spawn((
        Button,
        Node {
            width: Val::Px(width),
            height: Val::Px(width * TALL),
            padding: UiRect::all(Val::Px(3.0)),
            border_radius: BorderRadius::all(Val::Px(width * 0.05 + 2.0)),
            ..default()
        },
        BackgroundColor(Color::NONE),
        HoverTint { idle: Color::NONE, hot: theme::ACCENT_GOLD },
        Act::Add(name),
        hover(name),
    ))
    .with_children(|tile| {
        picture(tile, f, assets, name);
        art::chip(tile, f, name, hover(name));
        tile.spawn((
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(8.0),
                bottom: Val::Px(8.0),
                min_width: Val::Px(26.0),
                padding: UiRect::axes(Val::Px(7.0), Val::Px(3.0)),
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::all(Val::Px(6.0)),
                display: Display::None,
                ..default()
            },
            BackgroundColor(theme::ACCENT_GOLD),
            BoxShadow::new(Color::BLACK.with_alpha(0.7), Val::ZERO, Val::Px(1.0), Val::ZERO, Val::Px(5.0)),
            Pickable::IGNORE,
            Badge(name),
            children![(text(f, "", 16.0, Color::srgb(0.1, 0.08, 0.02)), BadgeCount(name))],
        ));
    });
}

/// A card's picture, filling what it is in: its name, until there is one.
fn picture(p: &mut ChildSpawnerCommands, f: &UiFonts, assets: &AssetServer, name: &str) {
    let whole = Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() };
    p.spawn((
        Node { padding: UiRect::all(Val::Px(6.0)), overflow: Overflow::clip(), ..whole.clone() },
        BackgroundColor(theme::PANEL_BG_RAISED),
        Pickable::IGNORE,
        children![note(f, name)],
    ))
    .with_child((
        ImageNode { image: assets.load(card_front_asset_path(name)), ..default() },
        Node { position_type: PositionType::Absolute, left: Val::ZERO, top: Val::ZERO, ..whole },
        Pickable::IGNORE,
    ));
}

pub(super) fn draw_badges(
    bench: Res<Bench>,
    fields: Res<MenuFields>,
    mut badges: Query<(Ref<Badge>, &mut Node)>,
    mut counts: Query<(&BadgeCount, &mut Text)>,
) {
    if !bench.is_changed() && !fields.is_changed() && !badges.iter().any(|(b, _)| b.is_added()) {
        return;
    }
    // Of a pool the deck has some and not others.
    let pooled = bench.pooled(fields.format);
    let count = |name| {
        let all = bench.deck.copies_in_all(name);
        let has = if pooled { bench.deck.copies(Part::Main, name) } else { all };
        (has, all)
    };
    for (badge, mut node) in &mut badges {
        let (has, all) = count(badge.0);
        show(&mut node, has > 0 || pooled && all > 1);
    }
    for (badge, mut text) in &mut counts {
        let (has, all) = count(badge.0);
        set_text(&mut text, if pooled && all > 1 { format!("{has}/{all}") } else { has.to_string() });
    }
}

// ── What follows the bench ───────────────────────────────────────────────────

pub(super) fn draw_choices(bench: Res<Bench>, mut picks: Query<(&Act, &mut Pick)>) {
    if !bench.is_changed() {
        return;
    }
    let filter = &bench.filter;
    for (act, mut pick) in &mut picks {
        pick.set_if_neq(Pick(match *act {
            Act::Color(color) => filter.colors.contains(color),
            Act::Colorless => filter.colorless,
            Act::Kind(kind) => filter.kinds & kind.bit() != 0,
            Act::Value(value) => filter.values & 1 << value != 0,
            Act::Rarity(rarity) => filter.rarities & rarity_bit(rarity) != 0,
            Act::Order(order) => filter.order == order,
            Act::Legal => bench.legal,
            Act::Pool => bench.pool,
            Act::ShowSide(side) => bench.side == side,
            // A dialog's are what they are for as long as it is drawn.
            _ => continue,
        }));
    }
}

/// What the deck has been given for a name and a search, when that wasn't
/// typed.
pub(super) fn fill_fields(bench: Res<Bench>, mut fields: Query<(&mut TextField, &Field)>) {
    if !bench.is_changed() || bench.opening.is_some() {
        return;
    }
    for (mut field, which) in &mut fields {
        let to = match which {
            Field::Name => &bench.name,
            Field::Search => &bench.filter.text,
        };
        if field.text != *to {
            field.text.clone_from(to);
        }
    }
}

fn thousands(n: usize) -> String {
    if n < 1000 { n.to_string() } else { format!("{},{:03}", n / 1000, n % 1000) }
}

fn say(says: Says, bench: &Bench, format: MatchFormat, stats: &Stats, cards: Option<&Cards>) -> String {
    let opening = bench.opening.is_some();
    let deck = &bench.deck;
    match says {
        Says::Back | Says::Play => {
            let (back, play) = match bench.between {
                None if bench.run == Some(super::Kept::Adventure) => ("Back", "To the Road"),
                None => ("Back", "Play"),
                Some(Between { online: false, .. }) => ("Leave Match", "Next Game"),
                Some(Between { drafted: true, .. }) => ("To the Table", "Ready"),
                Some(Between { online: true, .. }) => ("Cancel", "Done"),
            };
            if says == Says::Back { back } else { play }.into()
        }
        Says::Cards if format.is_commander() => format!("Kind: {}", format.label()),
        Says::Cards => format!("Cards: {}", format.label()),
        Says::Set => {
            let set = bench.filter.set.and_then(printings::set);
            format!("Set: {}", set.map_or("Any", |set| set.name))
        }
        Says::Match => bench.between.as_ref().map(|b| b.line.clone()).unwrap_or_default(),
        Says::Status => bench.said.clone(),
        Says::Hint if !bench.said.is_empty() => String::new(),
        Says::Hint if bench.seek == Seek::Around => "Click a card to build a deck around it · hold Alt to read".into(),
        Says::Hint if NATIVE => "Click to add · right-click to take out · middle-click for its art · hold Alt to read".into(),
        Says::Hint => "Click to add · right-click to take out · hold Alt to read".into(),
        Says::Found if opening => String::new(),
        Says::Found => {
            let n = bench.found.len();
            let found = if n == 1 { "1 card".into() } else { format!("{} cards", thousands(n)) };
            match (bench.seek, deck.pile(Part::Commander).first()) {
                (Seek::Partner, Some((leader, _))) if format.commander() == Some(CommanderKind::Oathbreaker) => {
                    format!("Choose {leader}'s spell: {found}")
                }
                (Seek::Partner, Some((leader, _))) => format!("Choose a partner for {leader}: {found}"),
                (Seek::Cards, _) if bench.pooled(format) => {
                    let what = if bench.supply(format) == Supply::Pool { "pool" } else { "cards" };
                    format!("Your {what}: {}", found.replace("card", "different card"))
                }
                (Seek::Cards, _) => match Search::read(&bench.filter.text).problem {
                    Some(problem) => format!("{found}. {problem}."),
                    None => found,
                },
                (Seek::Around, _) => format!("Choose the card to build a deck around: {found}"),
                _ => format!("Choose your commander: {found}"),
            }
        }
        Says::Nothing if opening => "Reading the cards…".into(),
        Says::Nothing if bench.found.is_empty() => "No card is like that.".into(),
        Says::Nothing => String::new(),
        Says::Page if bench.pages() < 2 => String::new(),
        Says::Page => format!("Page {} of {}", thousands(bench.page + 1), thousands(bench.pages())),
        Says::DeckTab => format!("Deck {}/{}", deck.size(), deck::usual(format).0),
        Says::SideTab if deck.side_size() == 0 => "Sideboard".into(),
        Says::SideTab => format!("Sideboard {}", deck.side_size()),
        Says::Average if stats.spells + stats.lands == 0 => String::new(),
        Says::Average => {
            let lands = count(stats.lands as usize, "land");
            if stats.spells == 0 { lands } else { format!("{lands} · avg {:.1}", stats.average_value()) }
        }
        Says::CurveCount(value) if stats.curve[value] == 0 => String::new(),
        Says::CurveCount(value) => stats.curve[value].to_string(),
        Says::Rating if bench.thinking => "Thinking…".into(),
        Says::Rating => bench.rating.map_or_else(String::new, net::Rating::words),
        Says::Advisor if bench.net().is_some() => "Deck net".into(),
        Says::Advisor if format.is_commander() => "Win odds".into(),
        Says::Advisor => "Better cards, by how bots do with them".into(),
        Says::Bracket => bench.bracket.as_ref().map_or_else(String::new, |b| bracket_title(b.bracket)),
        Says::Combos => combos::summary(&bench.combos),
        #[cfg(not(target_arch = "wasm32"))]
        Says::Test => match bench.testing {
            Some((played, of)) => format!("Test {played}/{of}"),
            None => "Test Deck".into(),
        },
        Says::Help if net::is_whole(deck) => "Improve".into(),
        Says::Help if deck.size() == 0 => "Build".into(),
        Says::Help => "Finish".into(),
        Says::Copies(part, name) => deck.copies(part, name).to_string(),
        Says::Section(part, kind) => {
            let Some(cards) = cards else { return String::new() };
            let n: u32 = in_section(deck, part, kind, cards).map(|(_, n)| n).sum();
            let title = match (part, kind) {
                (_, Some(kind)) => kind.plural(),
                (Part::Commander, _) => return if n > 1 { "Commanders" } else { "Commander" }.into(),
                (Part::Attractions, _) => "Attractions",
                _ => "Other cards",
            };
            format!("{title} {n}")
        }
    }
}

pub(super) fn draw_texts(
    bench: Res<Bench>,
    fields: Res<MenuFields>,
    binds: Res<crate::keybinds::Keybinds>,
    mut texts: Query<(Ref<Says>, &mut Text)>,
    mut dims: Query<(&Dims, &mut TextColor)>,
    mut sometimes: Query<(&Sometimes, &mut Node)>,
    last: Res<LastDraft>,
) {
    let all = bench.is_changed() || fields.is_changed() || binds.is_changed();
    if !all && !texts.iter().any(|(s, _)| s.is_added()) {
        return;
    }
    let cards = cards::ready();
    let stats = cards.map(|cards| bench.deck.stats(cards)).unwrap_or_default();
    for (says, mut text) in &mut texts {
        let words = say(*says, &bench, fields.format, &stats, cards);
        set_text(&mut text, if *says == Says::Hint { binds.on_this(words) } else { words });
    }
    for (label, mut color) in &mut dims {
        let can = match label.0 {
            Act::Undo => !bench.past.is_empty(),
            Act::Redo => !bench.future.is_empty(),
            Act::Turn(by) if by < 0 => bench.page > 0,
            Act::Turn(_) => bench.page + 1 < bench.pages(),
            Act::ClearFilter => !bench.filter.is_empty(),
            Act::Help => !bench.thinking,
            _ => true,
        };
        color.set_if_neq(TextColor(if can { theme::text_body() } else { theme::text_muted().with_alpha(0.4) }));
    }
    let between = bench.between.is_some();
    for (when, mut node) in &mut sometimes {
        let on = match when {
            Sometimes::Seeking => bench.seek != Seek::Cards,
            Sometimes::Side => has_side(&bench.deck, fields.format),
            Sometimes::Advice => bench.advisor.is_some(),
            Sometimes::Picks => bench.net().is_some(),
            Sometimes::Bracket => bench.bracket.is_some(),
            Sometimes::Combos => !bench.combos.is_empty(),
            Sometimes::Pool => !between && bench.run.is_none() && bench.deck.has_pool(fields.format),
            Sometimes::NoPool => {
                !between
                    && bench.run.is_none()
                    && fields.format == MatchFormat::Sealed
                    && !bench.deck.has_pool(fields.format)
            }
            Sometimes::Constructed => {
                !between && bench.run.is_none() && (fields.format.is_constructed() || fields.format.is_commander())
            }
            Sometimes::Theirs => !between,
            Sometimes::Saved => !between && bench.saved.is_some(),
            Sometimes::Free => !between && bench.run.is_none(),
            Sometimes::Between => between,
            Sometimes::Drafted => bench.between.as_ref().is_some_and(|b| b.drafted && last.was_at(&b.code)),
            Sometimes::Lands => bench.supply(fields.format) != Supply::Sideboard,
        };
        show(&mut node, on);
    }
}

/// Commander has no sideboards, but a list may have come with one, and one that
/// is drafted has the rest of its pool.
fn has_side(deck: &Deck, format: MatchFormat) -> bool {
    !format.is_commander() || deck::is_limited(format) || deck.side_size() > 0
}

pub(super) fn draw_stats(
    bench: Res<Bench>,
    mut bars: Query<(&CurveBar, &mut Node)>,
    mut colors: Query<&mut ManaText, With<ColorCounts>>,
) {
    if !bench.is_changed() {
        return;
    }
    let Some(cards) = cards::ready() else { return };
    let stats = bench.deck.stats(cards);
    let most = stats.curve.into_iter().max().unwrap_or(0).max(1);
    for (bar, mut node) in &mut bars {
        let height = Val::Px((BAR_H * stats.curve[bar.0] as f32 / most as f32).round());
        if node.height != height {
            node.height = height;
        }
    }
    let pips = Mana::ALL.into_iter().filter(|c| stats.pips[*c as usize] > 0);
    let pips: Vec<_> = pips.map(|c| format!("{}{}", symbol(c), stats.pips[c as usize])).collect();
    let pips = pips.join(" ");
    for mut text in &mut colors {
        if text.text() != pips {
            text.set(&pips);
        }
    }
}

pub(super) fn draw_verdict(
    mut commands: Commands,
    bench: Res<Bench>,
    fields: Res<MenuFields>,
    fonts: Res<UiFonts>,
    verdict: Query<Entity, With<Verdict>>,
    mut drawn: Local<Option<(Entity, MatchFormat, Ruling)>>,
) {
    let Ok(verdict) = verdict.single() else { return };
    if bench.judged.is_none() || !bench.is_changed() && !fields.is_changed() {
        return;
    }
    let now = (verdict, fields.format, bench.ruling.clone());
    if drawn.as_ref() == Some(&now) {
        return;
    }
    let (_, format, ruling) = drawn.insert(now);
    commands.entity(verdict).despawn_related::<Children>().with_children(|p| {
        if ruling.is_ready() {
            p.spawn(text(&fonts, format!("Ready to play in {}.", format.title()), 13.0, theme::text_good()));
        }
        for problem in ruling.wrong.iter().take(PROBLEMS) {
            p.spawn(text(&fonts, problem.as_str(), 13.0, theme::text_danger()));
        }
        if ruling.wrong.len() > PROBLEMS {
            p.spawn(note(&fonts, format!("And {} more.", ruling.wrong.len() - PROBLEMS)));
        }
        if let Some(missing) = &ruling.missing {
            p.spawn(text(&fonts, missing.as_str(), 13.0, theme::text_body()));
        }
    });
}

// ── The deck ─────────────────────────────────────────────────────────────────

/// The cards of a part that a deck list has together, `None` being those it
/// doesn't tell apart.
fn in_section(
    deck: &Deck,
    part: Part,
    kind: Option<Kind>,
    cards: &Cards,
) -> impl Iterator<Item = (&'static str, u32)> {
    deck.pile(part).iter().copied().filter(move |(name, _)| match part {
        Part::Main | Part::Side => cards.get(name).map(Card::section) == kind,
        Part::Commander | Part::Attractions => kind.is_none(),
    })
}

/// What the list's rows are of. While that stays the same, so do they, and
/// the pointer stays on the one it is on.
#[derive(PartialEq, Default)]
pub(super) struct Rows {
    /// The part, the kind of card, and the cards' names.
    sections: Vec<(Part, Option<Kind>, Vec<&'static str>)>,
    unknown: Vec<(u32, String)>,
    /// A card can go to the other pile.
    swaps: bool,
    /// And whether that is all it can do.
    supply: Supply,
    /// Its commander is still to be chosen.
    leaderless: bool,
    /// Its commander can have a partner, and has none.
    alone: bool,
    /// There is nothing in it, and anything can be.
    empty: bool,
    /// It is to be built around a card, which is being chosen.
    around: bool,
    /// It has a commander to build the rest for.
    for_it: Option<&'static str>,
    kind: Option<CommanderKind>,
}

impl Rows {
    fn of(deck: &Deck, side: bool, format: MatchFormat, supply: Supply, cards: &Cards) -> Rows {
        let parts: &[Part] = if side { &[Part::Side] } else { &[Part::Commander, Part::Main, Part::Attractions] };
        let mut sections = Vec::new();
        for part in parts {
            for kind in Kind::ALL.into_iter().map(Some).chain([None]) {
                let mut names: Vec<_> = in_section(deck, *part, kind, cards).map(|(name, _)| name).collect();
                if names.is_empty() {
                    continue;
                }
                // Cheap to dear, and of a land the basics last.
                names.sort_by_key(|name| cards.get(name).map(|c| (c.basic, c.value, c.name)));
                sections.push((*part, kind, names));
            }
        }
        let pod = format.is_commander() && !side;
        let leaders = deck.pile(Part::Commander);
        Rows {
            sections,
            unknown: deck.unknown.iter().filter(|_| !side).map(|u| (u.count, u.name.clone())).collect(),
            swaps: has_side(deck, format),
            supply,
            leaderless: pod && leaders.is_empty(),
            alone: pod
                && matches!(leaders.as_slice(), [(leader, 1)] if cards.get(leader).is_some_and(|l| cards.has_partner(l, format.commander().unwrap_or_default()))),
            empty: supply == Supply::Any && !side && deck.is_empty(),
            around: false,
            for_it: around::could_be_for(deck).filter(|_| pod && supply == Supply::Any),
            kind: format.commander(),
        }
    }
}

pub(super) fn draw_list(
    mut commands: Commands,
    bench: Res<Bench>,
    fields: Res<MenuFields>,
    fonts: Res<UiFonts>,
    list: Query<Entity, With<List>>,
    mut drawn: Local<Option<(Entity, Rows)>>,
) {
    let Ok(list) = list.single() else { return };
    if !bench.is_changed() && !fields.is_changed() || bench.opening.is_some() {
        return;
    }
    let Some(cards) = cards::ready() else { return };
    let rows = Rows::of(&bench.deck, bench.side, fields.format, bench.supply(fields.format), cards);
    let now = (list, Rows { around: bench.seek == Seek::Around, ..rows });
    if drawn.as_ref() == Some(&now) {
        return;
    }
    let (_, rows) = drawn.insert(now);
    let f = &*fonts;
    commands.entity(list).despawn_related::<Children>().with_children(|p| {
        if !rows.unknown.is_empty() {
            heading(p, f).insert(Text::new("Not found"));
            for (i, unknown) in bench.deck.unknown.iter().enumerate() {
                let meant = unknown.suggestions.iter().find_map(|name| cards.get(name));
                unknown_row(p, f, i, &format!("{} {}", unknown.count, unknown.name), meant);
            }
        }
        if rows.leaderless && !rows.around {
            heading(p, f).insert(Text::new("Commander"));
            let spell = rows.kind == Some(CommanderKind::Oathbreaker);
            offer(p, f, if spell { "Choose a Planeswalker" } else { "Choose a Commander" }, Look::Primary, Act::Seek(Seek::Commander));
            if rows.supply == Supply::Pool {
                offer(p, f, "Have a Bot Build It", Look::Faint, Act::BuildForThem);
            }
        }
        for (part, kind, names) in &rows.sections {
            heading(p, f).insert(Says::Section(*part, *kind));
            for name in names {
                card_row(p, f, *part, name, cards.get(name), rows);
            }
            if *part == Part::Commander && rows.alone {
                let spell = rows.kind == Some(CommanderKind::Oathbreaker);
                offer(p, f, if spell { "Choose Its Spell" } else { "Add a Partner" }, Look::Faint, Act::Seek(Seek::Partner));
            }
            if *part == Part::Commander && rows.supply == Supply::Pool {
                offer(p, f, "Have a Bot Build the Rest", Look::Faint, Act::BuildForThem);
            }
            if let Some(name) = rows.for_it.filter(|_| *part == Part::Commander) {
                offer(p, f, "Build Its Deck", Look::Primary, Act::Around(Step::Card(name)));
            }
        }
        if rows.sections.is_empty() && !rows.leaderless && rows.unknown.is_empty() {
            let empty = match (bench.side, rows.supply == Supply::Pool) {
                _ if rows.around => "Click the card that the deck is to be about.",
                (true, _) => "Cards you click go in the sideboard while this is open.",
                (_, true) => "Click a card to put it in the deck, or have the deck net build one from your pool.",
                _ => "Click a card to put it in the deck.",
            };
            p.spawn((note(f, empty), Node { margin: UiRect::all(Val::Px(8.0)), ..default() }));
        }
        if rows.empty && !rows.around {
            offer(p, f, "Build a Deck Around a Card", Look::Plain, Act::Seek(Seek::Around));
        }
    });
}

fn heading<'a>(p: &'a mut ChildSpawnerCommands, f: &UiFonts) -> EntityCommands<'a> {
    p.spawn((
        text(f, "", 12.0, theme::ACCENT_GOLD),
        Node { margin: UiRect::new(Val::Px(8.0), Val::ZERO, Val::Px(7.0), Val::Px(2.0)), flex_shrink: 0.0, ..default() },
    ))
}

fn offer(p: &mut ChildSpawnerCommands, f: &UiFonts, label: &str, look: Look, act: Act) {
    with_node(button(p, f, label, look, act), |mut n| {
        n.margin = UiRect::axes(Val::Px(8.0), Val::Px(3.0));
        n.align_self = AlignSelf::FlexStart;
    });
}

fn small_button(p: &mut ChildSpawnerCommands, f: &UiFonts, label: &str, extra: impl Bundle) {
    with_node(button(p, f, label, Look::Faint, extra), |mut n| {
        n.padding = UiRect::axes(Val::Px(4.0), Val::Px(1.0));
        n.min_width = Val::Px(19.0);
    });
}

/// A line of the list. Its buttons are for those who don't find the clicks,
/// and preview the card as it does: the pointer is still on the line.
fn card_row(
    p: &mut ChildSpawnerCommands,
    f: &UiFonts,
    part: Part,
    name: &'static str,
    card: Option<&Card>,
    rows: &Rows,
) {
    let pooled = rows.supply.holds(card.is_some_and(|c| c.basic));
    let click = if part == Part::Commander { Act::Seek(Seek::Commander) } else { Act::More(part, name) };
    p.spawn((
        Button,
        Node {
            padding: UiRect::new(Val::Px(8.0), Val::Px(2.0), Val::Px(2.0), Val::Px(2.0)),
            border_radius: BorderRadius::all(RADIUS_BUTTON),
            flex_shrink: 0.0,
            ..row(6.0)
        },
        BackgroundColor(Color::NONE),
        HoverTint { idle: Color::NONE, hot: theme::BUTTON_NEUTRAL_BG },
        click,
        hover(name),
    ))
    .with_children(|r| {
        r.spawn((
            text(f, "", 13.0, theme::text_secondary()),
            Node { width: Val::Px(23.0), flex_shrink: 0.0, ..default() },
            Says::Copies(part, name),
        ));
        r.spawn((
            Node {
                flex_grow: 1.0,
                flex_basis: Val::Px(0.0),
                min_width: Val::Px(0.0),
                overflow: Overflow::clip(),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_child((text(f, name, 12.5, theme::TEXT_PRIMARY), TextLayout::no_wrap()));
        if let Some(cost) = card.map(|c| c.cost.as_str()).filter(|c| !c.is_empty()) {
            r.spawn(mana_text(cost, 12.0, theme::text_body()));
        }
        r.spawn(row(0.0)).with_children(|r| {
            if !pooled {
                small_button(r, f, "−", (Act::Less(part, name), hover(name)));
            }
            if matches!(part, Part::Main | Part::Side) {
                if !pooled {
                    small_button(r, f, "+", (Act::More(part, name), hover(name)));
                }
                // A pool has no use for basic lands.
                if pooled || rows.swaps && rows.supply != Supply::Pool {
                    let to = if part == Part::Side { "Deck" } else { "Side" };
                    small_button(r, f, to, (Act::Swap(part, name), hover(name)));
                }
            }
        });
    });
}

/// A line that names no card: what it said, and what it may have meant.
fn unknown_row(p: &mut ChildSpawnerCommands, f: &UiFonts, i: usize, line: &str, meant: Option<&'static Card>) {
    p.spawn(Node {
        padding: UiRect::new(Val::Px(8.0), Val::Px(2.0), Val::Px(2.0), Val::Px(2.0)),
        flex_shrink: 0.0,
        flex_wrap: FlexWrap::Wrap,
        ..row(6.0)
    })
    .with_children(|r| {
        r.spawn((text(f, line, 13.0, theme::text_danger()), Node { flex_grow: 1.0, ..default() }));
        if let Some(card) = meant {
            small_button(r, f, &format!("Use {}", card.name), (Act::Mend(i, card.name), hover(card.name)));
        }
        small_button(r, f, "Remove", Act::Strike(i));
    });
}

// ── Over it all ──────────────────────────────────────────────────────────────

pub(super) fn draw_over(
    mut commands: Commands,
    bench: Res<Bench>,
    fields: Res<MenuFields>,
    fonts: Res<UiFonts>,
    assets: Res<AssetServer>,
    shown: Query<(Entity, &OverRoot)>,
    listed: Query<&ScrollPosition, With<combos::List>>,
    mut scrolled: Local<Vec2>,
    mut focus: ResMut<FieldFocus>,
) {
    let was = shown.single().ok();
    if was.map(|(_, over)| &over.0) == bench.over.as_ref() {
        return;
    }
    if let Ok(at) = listed.single() {
        *scrolled = at.0;
    }
    if let Some((entity, over)) = was {
        commands.entity(entity).despawn();
        // Along with the field that was typed in.
        if over.0 == Over::Sets {
            focus.0 = None;
        }
    } else {
        *scrolled = Vec2::ZERO;
    }
    let Some(over) = &bench.over else { return };
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                padding: UiRect::all(Val::Px(20.0)),
                ..default()
            },
            BackgroundColor(theme::overlay_bg()),
            GlobalZIndex(theme::layer::MODAL),
            OverRoot(over.clone()),
        ))
        .with_children(|p| match over {
            Over::Hand { library, drawn, first } => sample_hand(p, &fonts, &assets, (library, *drawn), *first),
            Over::Leaving => match &bench.between {
                Some(Between { online: true, .. }) => leaving_changes(p, &fonts),
                Some(_) => leaving_match(p, &fonts),
                None => leaving(p, &fonts, &bench.name),
            },
            Over::Pool => choose_pool(p, &fonts),
            Over::Cards => choose_cards(p, &fonts, fields.format),
            Over::Sets => focus.0 = Some(choose_set(p, &fonts)),
            Over::Tips => tips(p, &fonts),
            Over::Art(name) => art::spawn(p, &fonts, name),
            Over::Around(plan) => around::spawn(p, &fonts, &assets, plan),
            Over::Versions(shown) => versions::spawn(p, &fonts, &bench, fields.format, shown),
            Over::Strength { bracket, wins } => strength(p, &fonts, bracket, *wins),
            Over::Combos(shown) => combos::spawn(p, &fonts, &assets, shown, *scrolled),
            #[cfg(not(target_arch = "wasm32"))]
            Over::Trial => super::trial::spawn(p, &fonts),
        });
}

fn sample_hand(
    p: &mut ChildSpawnerCommands,
    f: &UiFonts,
    assets: &AssetServer,
    (library, drawn): (&[&'static str], usize),
    first: bool,
) {
    let is_land = |name: &&&str| cards::ready().and_then(|c| c.get(name)).is_some_and(|c| c.is(Kind::Land));
    let lands = library.iter().take(drawn).filter(is_land).count();
    let expected = library.iter().filter(is_land).count() as f32 * drawn as f32 / library.len().max(1) as f32;
    let title = if drawn <= HAND { "Opening hand".into() } else { format!("Opening hand and {}", count(drawn - HAND, "draw")) };
    let mut dealt = panel(p, f, &title, |p| {
        let who = if first { "You go first" } else { "Someone else goes first" };
        let lands = count(lands, "land");
        p.spawn(note(f, format!("{who}. {lands}, and this deck has {expected:.1} here on average.")));
        p.spawn((
            Node {
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(GAP),
                row_gap: Val::Px(GAP),
                min_height: Val::Px(0.0),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            bevy::ui_widgets::ScrollArea,
        ))
        .with_children(|hand| {
            for name in library.iter().take(drawn) {
                hand.spawn((
                    Button,
                    Node { width: Val::Px(HAND_W), height: Val::Px(HAND_W * TALL), flex_shrink: 0.0, ..default() },
                    hover(name),
                ))
                .with_children(|card| picture(card, f, assets, name));
            }
        });
        #[cfg(not(target_arch = "wasm32"))]
        super::keep::spawn(p);
        #[cfg(target_arch = "wasm32")]
        p.spawn(Node { flex_shrink: 0.0, ..row(8.0) }).with_children(|r| {
            button(r, f, "New Hand", Look::Primary, Act::Hand);
            button(r, f, "Draw a Card", Look::Plain, Act::DrawCard);
            button(r, f, "Close", Look::Quiet, Act::CloseOver);
        });
    });
    dealt.insert(OPAQUE);
    with_node(dealt, |mut n| {
        n.width = Val::Px(HAND as f32 * (HAND_W + GAP) - GAP + 34.0);
        n.max_width = Val::Percent(100.0);
        n.max_height = Val::Percent(100.0);
    });
}

/// What is over cards: they shine through the usual panel.
pub(super) const OPAQUE: BackgroundColor = BackgroundColor(theme::PANEL_BG_SUNKEN);

/// A card of the sample hand: seven of them fit the smallest window.
const HAND_W: f32 = 128.0;

fn leaving(p: &mut ChildSpawnerCommands, f: &UiFonts, name: &str) {
    let about = if name.trim().is_empty() {
        "This deck isn't saved.".to_string()
    } else {
        format!("\"{}\" has changes that aren't saved.", name.trim())
    };
    panel(p, f, "Save your deck?", |p| {
        p.spawn(text(f, about, 14.0, theme::text_body()));
        p.spawn(Node { margin: UiRect::top(Val::Px(6.0)), ..row(8.0) }).with_children(|r| {
            button(r, f, "Save", Look::Primary, Act::SaveAndLeave);
            button(r, f, "Don't Save", Look::Plain, Act::LeaveAnyway);
            button(r, f, "Keep Editing", Look::Quiet, Act::CloseOver);
        });
    })
    .insert(OPAQUE);
}

fn leaving_match(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    panel(p, f, "Leave the match?", |p| {
        p.spawn(text(f, "It ends here, without a winner.", 14.0, theme::text_body()));
        p.spawn(Node { margin: UiRect::top(Val::Px(6.0)), ..row(8.0) }).with_children(|r| {
            button(r, f, "Leave Match", Look::Plain, Act::LeaveAnyway);
            button(r, f, "Keep Playing", Look::Quiet, Act::CloseOver);
        });
    })
    .insert(OPAQUE);
}

fn leaving_changes(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    panel(p, f, "Save your changes?", |p| {
        p.spawn(text(f, "You go back to your table either way.", 14.0, theme::text_body()));
        p.spawn(Node { margin: UiRect::top(Val::Px(6.0)), ..row(8.0) }).with_children(|r| {
            button(r, f, "Save Changes", Look::Primary, Act::SaveAndLeave);
            button(r, f, "Discard", Look::Plain, Act::LeaveAnyway);
            button(r, f, "Keep Editing", Look::Quiet, Act::CloseOver);
        });
    })
    .insert(OPAQUE);
}

/// "4, High-Power".
fn bracket_title(n: u8) -> String {
    format!("{n}, {}", crabomination::bracket::name(n))
}

/// How many cards of each kind there is room to name: a deck can have a lot of
/// combos.
const NAMED: usize = 10;

fn strength(p: &mut ChildSpawnerCommands, f: &UiFonts, verdict: &BracketVerdict, wins: Option<f32>) {
    use crabomination::bracket::allows;
    let n = verdict.bracket;
    let mut said = panel(p, f, &format!("Bracket {}", bracket_title(n)), |p| {
        let line = |p: &mut ChildSpawnerCommands, line: String| {
            p.spawn(text(f, line, 14.0, theme::text_body()));
        };
        match n {
            2 => line(p, "Nothing in this deck needs a higher one. Bracket 1, Exhibition, has the same rules: \
                          it is for decks that show off a theme rather than win.".into()),
            _ => line(p, format!("Bracket {n}: {}. In this deck:", allows(n))),
        }
        for reason in &verdict.reasons {
            p.spawn(text(f, format!("· {}", sentence(&reason.naming(NAMED))), 14.0, theme::TEXT_PRIMARY));
        }
        p.spawn(note(f, "By Wizards' rules of December 2026. A list can't tell what you mean by it: a deck that \
                         keeps to the rules of a bracket can still be too strong for it."));
        p.spawn((crate::ui_kit::heading(f, "Win odds", 16.0), Node { margin: UiRect::top(Val::Px(6.0)), ..default() }));
        match wins {
            None => line(p, "Once the deck is ready to play.".into()),
            Some(wins) => {
                p.spawn(text(f, format!("{:.0}%", wins * 100.0), 26.0, theme::ACCENT_GOLD));
                line(p, format!("at a table with {} stock decks. An even share is {}%.", net::POD - 1, 100 / net::POD));
                p.spawn(note(f, "An estimate for the decks alone, as if the same bot played each of them, by a \
                                 model that learned from the bots' games. It expects too much of the \
                                 cards that Improve puts in."));
            }
        }
        p.spawn(Node { margin: UiRect::top(Val::Px(6.0)), ..row(8.0) }).with_children(|r| {
            button(r, f, "Close", Look::Primary, Act::CloseOver);
        });
    });
    said.insert(OPAQUE);
    with_node(said, |mut n| n.max_width = Val::Px(520.0));
}

/// Which cards a deck of sixty has, or which kind of Commander it is for.
fn choose_cards(p: &mut ChildSpawnerCommands, f: &UiFonts, now: MatchFormat) {
    let title = if now.is_commander() { "Which kind of Commander?" } else { "Which cards?" };
    let mut choice = panel(p, f, title, |p| {
        let mut of = |label: &str, about: &str, format: MatchFormat| {
            pick(p, f, label, Some(about), Act::PlayWith(format)).insert(Pick(format == now));
        };
        if now.is_commander() {
            CommanderKind::BUILT.into_iter().for_each(|kind| of(kind.label(), kind.about(), MatchFormat::Commander(kind)));
        } else {
            CardPool::ALL.into_iter().for_each(|pool| of(pool.label(), pool.about(), MatchFormat::Constructed(pool)));
        }
        p.spawn(Node { justify_content: JustifyContent::FlexEnd, ..row(8.0) }).with_children(|r| {
            button(r, f, "Cancel", Look::Quiet, Act::CloseOver);
        });
    });
    choice.insert(OPAQUE);
    with_node(choice, |mut n| (n.width, n.row_gap) = (Val::Px(460.0), Val::Px(6.0)));
}

/// What a set is looked for by, and those found.
#[derive(Component)]
pub(super) struct SetSearch;
#[derive(Component)]
pub(super) struct SetList;

/// Returns the field to type in.
fn choose_set(p: &mut ChildSpawnerCommands, f: &UiFonts) -> Entity {
    let mut search = Entity::PLACEHOLDER;
    let mut choice = panel(p, f, "Which set?", |p| {
        let field = TextField { text: String::new(), hint: "A set's name or code", max: 40, accepts: |c| !c.is_control() };
        let mut field = text_field(p, f, field, SetSearch);
        search = field.id();
        with_node(field.reborrow(), |mut n| n.flex_shrink = 0.0);
        p.spawn((
            Node { min_height: Val::Px(0.0), overflow: Overflow::scroll_y(), ..column(3.0) },
            bevy::ui_widgets::ScrollArea,
            SetList,
        ));
        p.spawn(Node { flex_shrink: 0.0, ..row(8.0) }).with_children(|r| {
            button(r, f, "Any Set", Look::Plain, Act::OfSet(None));
            spacer(r);
            button(r, f, "Cancel", Look::Quiet, Act::CloseOver);
        });
    });
    choice.insert(OPAQUE);
    with_node(choice, |mut n| (n.width, n.height) = (Val::Px(460.0), Val::Percent(100.0)));
    search
}

/// The sets that `words` are of, the newest first.
fn sets_like(cards: &Cards, words: &str) -> Vec<(&'static printings::Set, usize)> {
    let words = fold_name(words);
    let mut sets = cards.sets();
    sets.retain(|(set, _)| set.code == words || fold_name(set.name).contains(&words));
    // Its code is it, whatever else has that in its name.
    sets.sort_by_key(|(set, _)| set.code != words);
    sets
}

pub(super) fn draw_sets(
    mut commands: Commands,
    fonts: Res<UiFonts>,
    bench: Res<Bench>,
    search: Query<&TextField, (With<SetSearch>, Changed<TextField>)>,
    list: Query<Entity, With<SetList>>,
) {
    let (Ok(search), Ok(list), Some(cards)) = (search.single(), list.single(), cards::ready()) else { return };
    commands.entity(list).insert(ScrollPosition::default()).despawn_related::<Children>().with_children(|p| {
        for (set, n) in sets_like(cards, &search.text) {
            let about = format!("{} · {} · {}", set.code.to_uppercase(), &set.released[..4], count(n, "card"));
            let mut row = pick(p, &fonts, set.name, Some(&about), Act::OfSet(Some(set.code)));
            row.insert(Pick(bench.filter.set == Some(set.code)));
            with_node(row, |mut n| n.flex_shrink = 0.0);
        }
    });
}

/// Enter takes the first set found.
pub(super) fn enter_set(
    mut entered: MessageReader<FieldEntered>,
    search: Query<&TextField, With<SetSearch>>,
    mut todo: MessageWriter<Do>,
) {
    for FieldEntered(field) in entered.read() {
        let (Ok(search), Some(cards)) = (search.get(*field), cards::ready()) else { continue };
        if let Some((set, _)) = sets_like(cards, &search.text).first() {
            todo.write(Do(Act::OfSet(Some(set.code))));
        }
    }
}

fn tips(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    let mut shown = panel(p, f, "Ways to search", |p| {
        p.spawn(note(f, "Put them together as you like: a card has to be all of it. Click one to try it."));
        p.spawn((
            Node { min_height: Val::Px(0.0), overflow: Overflow::scroll_y(), ..column(3.0) },
            bevy::ui_widgets::ScrollArea,
        ))
        .with_children(|p| {
            for (search, about) in EXAMPLES {
                with_node(pick(p, f, search, Some(about), Act::Try(search)), |mut n| {
                    n.flex_shrink = 0.0;
                    n.padding = UiRect::axes(Val::Px(12.0), Val::Px(5.0));
                });
            }
        });
        p.spawn(Node { flex_shrink: 0.0, justify_content: JustifyContent::FlexEnd, ..row(8.0) }).with_children(|r| {
            button(r, f, "Close", Look::Primary, Act::CloseOver);
        });
    });
    shown.insert(OPAQUE);
    with_node(shown, |mut n| (n.width, n.max_height) = (Val::Px(560.0), Val::Percent(100.0)));
}

fn choose_pool(p: &mut ChildSpawnerCommands, f: &UiFonts) {
    let mut choice = panel(p, f, "Open a sealed pool", |p| {
        let about = "You get six packs to build a 40-card deck from, with as many basic lands as you like. Then you \
                     play seven bots, one after another, that opened packs of the same set. It is saved as you go, \
                     so you can stop and go on whenever you like.";
        p.spawn(text(f, about, 14.0, theme::text_body()));
        p.spawn(Node { margin: UiRect::top(Val::Px(6.0)), ..row(8.0) }).with_children(|r| {
            r.spawn(text(f, "Set", 14.0, theme::text_body()));
            crate::sets::set_button(r, f);
        });
        p.spawn(Node { margin: UiRect::top(Val::Px(6.0)), ..row(8.0) }).with_children(|r| {
            button(r, f, "Open Six Packs", Look::Primary, Act::OpenPool);
            button(r, f, "Cancel", Look::Quiet, Act::CloseOver);
        });
    });
    choice.insert(OPAQUE);
    with_node(choice, |mut n| n.max_width = Val::Px(520.0));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whole cards, about as wide as wanted, that fill the width.
    #[test]
    fn the_grid_fills_whatever_room_there_is() {
        for size in [(870.0, 470.0), (1190.0, 650.0), (1500.0, 850.0), (700.0, 300.0), (560.0, 430.0)] {
            let fit = Fit::of(size.into()).unwrap();
            let (across, down) = (fit.across as f32, fit.down as f32);
            let wide = across * fit.width + (across - 1.0) * GAP;
            assert!(wide <= size.0 && wide > size.0 - across, "{size:?}: {fit:?}");
            assert!(down * fit.width * TALL + (down - 1.0) * GAP <= size.1 + 0.01, "{size:?}: {fit:?}");
            assert!((115.0..=215.0).contains(&fit.width), "{size:?}: {fit:?}");
        }
        assert_eq!(Fit::of(Vec2::ZERO), None, "before it is laid out");
    }

    /// The rows change when a card comes or goes, not when there is one more
    /// of it.
    #[test]
    fn the_list_is_by_kind_and_mana_value() {
        let cards = Cards::named(&["Forest", "Llanowar Elves", "Tarmogoyf", "Lightning Bolt", "Stomping Ground"]);
        let list = "4 Tarmogoyf\n4 Llanowar Elves\n4 Lightning Bolt\n8 Forest\n1 Stomping Ground\n";
        let mut deck = Deck::read(list);
        let rows = |deck: &Deck, side| Rows::of(deck, side, MatchFormat::default(), Supply::Any, &cards);
        let main = rows(&deck, false);
        let names: Vec<_> = main.sections.iter().map(|(_, kind, names)| (kind.unwrap(), names.clone())).collect();
        assert_eq!(names, [
            (Kind::Creature, vec!["Llanowar Elves", "Tarmogoyf"]),
            (Kind::Instant, vec!["Lightning Bolt"]),
            (Kind::Land, vec!["Stomping Ground", "Forest"]),
        ]);
        deck.add(Part::Main, "Forest");
        assert!(rows(&deck, false) == main);
        deck.add(Part::Side, "Forest");
        assert!(rows(&deck, false) == main && rows(&deck, true).sections.len() == 1);
        // In Commander it wants a commander.
        assert!(Rows::of(&deck, false, MatchFormat::COMMANDER, Supply::Any, &cards).leaderless);
    }
}
