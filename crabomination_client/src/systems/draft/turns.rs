//! A draft in which players take turns: Winston's three piles, the grid of nine
//! cards, a pack that lies open, or all there is. The others are bots, which take
//! their time so that one sees what they do, or players at our table online.

use crabomination::turn_draft::{DraftStyle, Hand, LastMove, PASS, SavedTurns, TAKE, TurnDraft, TurnView, line};

use super::pack::{
    GAP, ROOMY, card_width, compute_pick_stats, header, pack_room, pick_ranks, picks_panel, sorted_pack_indices,
    spawn_pack_card_tile,
};
use super::*;
use crate::mana_text::mana_text;
use crate::ui_kit::{all_of, card, column, count, heading, note, row, text};

/// How long a bot looks at a pile or a grid, and where there are more turns to wait for.
const BOT_THINKS: f32 = 1.3;
const BOT_TAKES: f32 = 0.7;
const PILES: [&str; 3] = ["first", "second", "third"];

pub(super) struct Turns {
    /// `None` at a table online, where the server has it.
    draft: Option<TurnDraft>,
    /// As we see it, in the first seat.
    view: TurnView,
    /// How long the bot has been looking.
    looked: f32,
    /// What is shown of the cards that lie open.
    only: Only,
}

/// Cards of a color, by its place in `ManaColor::ALL`, and what has none.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Only {
    #[default]
    All,
    Color(usize),
    Colorless,
    Lands,
}

impl Only {
    fn has(self, card: CardFactory) -> bool {
        let def = crabomination::cube::card_def(card);
        match self {
            Only::All => true,
            Only::Lands => def.is_land(),
            _ if def.is_land() => false,
            Only::Color(at) => def.printed_colors().contains(&ManaColor::ALL[at]),
            Only::Colorless => def.printed_colors().is_empty(),
        }
    }
}

/// Whether single cards of what lies open are taken.
pub(super) fn takes_cards(style: DraftStyle) -> bool {
    matches!(style, DraftStyle::Rochester | DraftStyle::Rotisserie)
}

impl Turns {
    pub(super) fn new(style: DraftStyle, seats: usize, kind: DraftPool, pool: &[CardFactory]) -> Self {
        Self::here(TurnDraft::new(style, seats, kind, pool, &mut rand::rng()))
    }

    fn here(draft: TurnDraft) -> Self {
        Self { view: draft.view(0), draft: Some(draft), looked: 0.0, only: Only::All }
    }

    pub(super) fn seen(view: TurnView) -> Self {
        Self { draft: None, view, looked: 0.0, only: Only::All }
    }

    /// Another view of the same draft.
    pub(super) fn see(&mut self, view: TurnView) {
        self.view = view;
    }

    /// How many draft.
    pub(super) fn seats(&self) -> usize {
        self.view.others.len() + 1
    }

    pub(super) fn is_ours(&self) -> bool {
        self.view.yours
    }

    pub(super) fn style(&self) -> DraftStyle {
        self.view.style
    }

    /// What lies open, and at which place.
    fn open(&self) -> (Vec<usize>, Vec<CardFactory>) {
        let there = self.view.open.iter().enumerate();
        there.filter_map(|(at, name)| Some((at, crabomination::catalog::factory_by_name(name)?))).unzip()
    }

    pub(super) fn save(&self) -> Option<SavedTurns> {
        Some(self.draft.as_ref()?.save())
    }

    pub(super) fn back(saved: &SavedTurns) -> Option<Self> {
        TurnDraft::restore(saved).map(Self::here)
    }

    pub(super) fn has_begun(&self) -> bool {
        self.draft.as_ref().is_some_and(|draft| draft.step() > 1)
    }
}

impl DraftSession {
    /// Whoever's turn it is does that.
    pub(super) fn turn_act(&mut self, choice: usize) {
        let Some(Turns { draft: Some(draft), view, looked, .. }) = &mut self.turns else { return };
        if !draft.act(choice) {
            return;
        }
        self.pending_pick = None;
        for (own, picks) in self.pod.picks.iter_mut().zip(&draft.picks) {
            own.clone_from(picks);
        }
        (*view, *looked) = (draft.view(0), 0.0);
        self.leaving = false;
        if draft.turn().is_none() {
            self.transition_to_deckbuilding();
        }
    }
}

/// What the player can do: its number.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub(super) struct Choice(usize);

pub(super) fn press(
    mut session: Option<ResMut<DraftSession>>,
    outbox: Option<Res<NetOutbox>>,
    buttons: Query<(&Interaction, &Choice), Changed<Interaction>>,
    filters: Query<(&Interaction, &Only), Changed<Interaction>>,
) {
    let pressed = filters.iter().find(|(pressed, _)| **pressed == Interaction::Pressed);
    if let (Some((_, only)), Some(session)) = (pressed, &mut session)
        && let Some(turns) = &mut session.turns
    {
        turns.only = *only;
        return;
    }
    let Some((_, Choice(choice))) = buttons.iter().find(|(pressed, _)| **pressed == Interaction::Pressed) else { return };
    let Some(mut session) = session.filter(|s| s.turns.as_ref().is_some_and(|turns| turns.view.yours)) else { return };
    match (session.table, outbox) {
        (Some(table), Some(outbox)) => {
            session.draft_status = None;
            outbox.submit_msg(ClientMsg::DraftPick { pick: table.pick, card: *choice, also: None });
        }
        (Some(_), None) => {}
        (None, _) => session.turn_act(*choice),
    }
}

/// A bot's turn, a move at a time.
pub(super) fn play_bot(time: Res<Time>, session: Option<ResMut<DraftSession>>) {
    let Some(mut session) = session else { return };
    let choice = {
        // Only its clock: the screen stays as it is.
        let session = session.bypass_change_detection();
        let Some(Turns { draft: Some(draft), looked, .. }) = &mut session.turns else { return };
        if draft.turn().is_none_or(|seat| seat == 0) {
            return;
        }
        *looked += time.delta_secs();
        if *looked < if takes_cards(draft.style) { BOT_TAKES } else { BOT_THINKS } {
            return;
        }
        draft.bot_choice()
    };
    session.turn_act(choice);
}

// ── The screen ───────────────────────────────────────────────────────────────

/// What scrolls of the table: the cards that lie open.
#[derive(Component)]
pub(super) struct TableScroll;

pub(super) fn spawn_screen(
    commands: &mut Commands,
    assets: &AssetServer,
    f: &UiFonts,
    session: &DraftSession,
    window: Vec2,
    scrolled: [Vec2; 2],
    names: &[String],
) {
    let Some(turns) = &session.turns else { return };
    let view = &turns.view;
    let who = |after: usize| match (after, &turns.draft) {
        (0, _) => "You".to_string(),
        (after, Some(_)) if turns.seats() > 2 => format!("Bot {after}"),
        (_, Some(_)) => "The bot".into(),
        (after, None) => names.get(after - 1).cloned().unwrap_or_else(|| "Your opponent".into()),
    };
    let root = spawn_root(commands);
    let roomy = session.table.is_none() || window.x >= ROOMY;
    commands.entity(root).with_children(|root| {
        header(root, f, session, roomy);
        root.spawn(Node { flex_grow: 1.0, min_height: Val::ZERO, width: Val::Percent(100.0), ..default() }).with_children(|body| {
            let table = Node {
                flex_grow: 1.0,
                min_width: Val::ZERO,
                padding: UiRect::all(Val::Px(14.0)),
                overflow: Overflow::scroll_y(),
                align_items: AlignItems::Center,
                ..column(12.0)
            };
            body.spawn((table, bevy::ui_widgets::ScrollArea, ScrollPosition(scrolled[0]), TableScroll)).with_children(|p| {
                told(p, f, view, &who);
                let room = pack_room(window) - Vec2::new(16.0, 100.0);
                match view.style {
                    DraftStyle::Rochester | DraftStyle::Rotisserie => {
                        others(p, f, view, &who);
                        cards(p, assets, f, session, turns, room - Vec2::new(0.0, 70.0));
                    }
                    DraftStyle::Grid => {
                        grid(p, assets, f, view, room);
                        theirs(p, f, view, &who(1));
                    }
                    _ => {
                        piles(p, assets, f, view, room);
                        theirs(p, f, view, &who(1));
                    }
                }
            });
            picks_panel(body, f, session, roomy, scrolled[1]);
        });
    });
}

/// Whose turn it is, and what was done last.
fn told(p: &mut ChildSpawnerCommands, f: &UiFonts, view: &TurnView, who: &dyn Fn(usize) -> String) {
    let them = who(view.turn.max(1));
    let last = match &view.last {
        None => String::new(),
        Some(LastMove::Pile { seat, pile, cards }) => {
            format!("{} took the {} pile: {}.", who(*seat), PILES.get(*pile).unwrap_or(&"last"), count(*cards, "card"))
        }
        Some(LastMove::Unseen { seat }) => format!("{} left all three piles and took the top card of the stack, unseen.", who(*seat)),
        Some(LastMove::Line { seat, cards, .. }) => {
            let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
            format!("{} took {}.", who(*seat), all_of(&cards))
        }
        Some(LastMove::Card { seat, card }) => format!("{} took {card}.", who(*seat)),
    };
    let now = match (view.yours, view.style) {
        (true, DraftStyle::Rochester | DraftStyle::Rotisserie) => "Take a card".to_string(),
        (false, DraftStyle::Rochester | DraftStyle::Rotisserie) => format!("{them} is choosing a card"),
        (true, DraftStyle::Grid) => "Take a row or a column".to_string(),
        (true, _) => format!("Look at the {} pile: take it, or leave it?", PILES.get(view.at).unwrap_or(&"last")),
        (false, DraftStyle::Grid) => format!("{them} is choosing a row or a column"),
        (false, _) => format!("{them} is looking at the {} pile", PILES.get(view.at).unwrap_or(&"last")),
    };
    p.spawn(Node { align_items: AlignItems::Center, flex_shrink: 0.0, min_height: Val::Px(50.0), ..column(4.0) }).with_children(|c| {
        c.spawn(heading(f, now, 20.0));
        c.spawn(text(f, last, 14.0, theme::text_body()));
    });
}

/// How many cards the other one has, and of which colors where all is face up.
fn theirs(p: &mut ChildSpawnerCommands, f: &UiFonts, view: &TurnView, them: &str) {
    let Some(hand) = view.others.first() else { return };
    p.spawn(Node { flex_shrink: 0.0, ..row(8.0) }).with_children(|r| {
        r.spawn(note(f, format!("{them} has {}.", count(hand.count, "card"))));
        colors_of(r, f, hand);
    });
}

fn colors_of(r: &mut ChildSpawnerCommands, _f: &UiFonts, hand: &Hand) {
    let known: Vec<CardFactory> = hand.cards.iter().filter_map(|name| crabomination::catalog::factory_by_name(name)).collect();
    let colors: Vec<String> = ["W", "U", "B", "R", "G"]
        .into_iter()
        .zip(compute_pick_stats(&known).colors)
        .filter(|(_, n)| *n > 0)
        .map(|(color, n)| format!("{{{color}}}{n}"))
        .collect();
    if !colors.is_empty() {
        r.spawn(mana_text(colors.join("  "), 12.0, theme::text_body()));
    }
}

/// Everybody else in the order of the seats, with their colors and their newest card.
fn others(p: &mut ChildSpawnerCommands, f: &UiFonts, view: &TurnView, who: &dyn Fn(usize) -> String) {
    let all = Node { flex_shrink: 0.0, flex_wrap: FlexWrap::Wrap, justify_content: JustifyContent::Center, row_gap: Val::Px(8.0), ..row(8.0) };
    p.spawn(all).with_children(|r| {
        for (hand, after) in view.others.iter().zip(1..) {
            let on = !view.yours && view.turn == after;
            let node = Node {
                width: Val::Px(236.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                ..column(3.0)
            };
            let edge = if on { theme::ACCENT_GOLD } else { theme::PANEL_BG_RAISED };
            r.spawn((node, BackgroundColor(theme::PANEL_BG_RAISED), BorderColor::all(edge))).with_children(|c| {
                c.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..row(8.0) }).with_children(|r| {
                    r.spawn((text(f, who(after), 14.0, theme::TEXT_PRIMARY), TextLayout::no_wrap()));
                    r.spawn((note(f, count(hand.count, "card")), TextLayout::no_wrap()));
                });
                c.spawn(Node { min_height: Val::Px(16.0), ..row(6.0) }).with_children(|r| colors_of(r, f, hand));
                let newest = hand.cards.last();
                let mut line = c.spawn((
                    text(f, newest.map_or("Nothing yet", String::as_str), 12.5, theme::text_body()),
                    TextLayout::no_wrap(),
                    Node { max_width: Val::Percent(100.0), overflow: Overflow::clip(), ..default() },
                ));
                if let Some(newest) = newest {
                    line.insert((Button, UiCardHover::card(newest, None)));
                }
            });
        }
    });
}

/// Which of the cards are shown, and they.
fn cards(p: &mut ChildSpawnerCommands, assets: &AssetServer, f: &UiFonts, session: &DraftSession, turns: &Turns, room: Vec2) {
    let all = turns.view.style == DraftStyle::Rotisserie;
    if all {
        let letters = ["{W}", "{U}", "{B}", "{R}", "{G}"].into_iter().enumerate().map(|(at, c)| (c, Only::Color(at)));
        let filters = std::iter::once(("All", Only::All)).chain(letters).chain([("Colorless", Only::Colorless), ("Lands", Only::Lands)]);
        p.spawn(Node { flex_shrink: 0.0, ..row(4.0) }).with_children(|r| {
            for (label, only) in filters {
                let bg = if only == turns.only { theme::BUTTON_PRIMARY_BG } else { theme::FIELD_BG };
                let node = Node { padding: UiRect::axes(Val::Px(11.0), Val::Px(5.0)), border_radius: BorderRadius::all(theme::RADIUS_BUTTON), ..default() };
                r.spawn((Button, node, BackgroundColor(bg), theme::HoverTint::new(bg), only))
                    .with_child(mana_text(label, 13.0, theme::TEXT_PRIMARY));
            }
        });
    }
    let (places, open) = turns.open();
    let taking = session.table.and_then(|table| table.taking);
    let ranks = match session.pick_help {
        false => Vec::new(),
        true if all => {
            // Asking which is the best of what is left, over and over, takes too long for all of them.
            let mut best: Vec<usize> = (0..open.len()).collect();
            best.sort_by_cached_key(|i| std::cmp::Reverse(crabomination::draft::score_card_for_seat(open[*i], session.user_picks())));
            let mut ranks = vec![0; open.len()];
            best.into_iter().enumerate().for_each(|(rank, i)| ranks[i] = rank);
            ranks
        }
        true => pick_ranks(&open, session.user_picks()),
    };
    let w = if all { 112.0 } else { card_width(room, turns.view.open.len()) };
    let node = Node {
        flex_wrap: FlexWrap::Wrap,
        justify_content: JustifyContent::Center,
        column_gap: Val::Px(GAP),
        row_gap: Val::Px(GAP),
        flex_shrink: 0.0,
        ..default()
    };
    p.spawn((node, Pickable::IGNORE)).with_children(|r| {
        for i in sorted_pack_indices(&open, session.pack_sort).into_iter().filter(|i| turns.only.has(open[*i])) {
            let at = places[i];
            let chip = match ranks.get(i) {
                _ if taking == Some(at) => Some(("Your pick".to_string(), theme::chip_resource())),
                Some(0) => Some(("Bot pick".to_string(), theme::chip_status())),
                Some(rank) if !all || *rank < 5 => Some((format!("#{}", rank + 1), theme::hud_bg())),
                _ => None,
            };
            let selected = session.pending_pick.or(taking) == Some(at);
            spawn_pack_card_tile(r, assets, f, open[i]().name, at, w, selected, chip);
        }
    });
    if !all {
        p.spawn(note(f, match turns.view.left {
            0 => "This is the last pack.".to_string(),
            more => format!("{} to come.", count(more, "more pack")),
        }));
    }
}

fn choice<'a>(p: &'a mut ChildSpawnerCommands, f: &UiFonts, label: &str, gold: bool, choice: usize) -> EntityCommands<'a> {
    let bg = if gold { theme::BUTTON_PRIMARY_BG } else { theme::BUTTON_NEUTRAL_BG };
    let node = Node {
        padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
        flex_shrink: 0.0,
        ..default()
    };
    let mut button = p.spawn((Button, node, BackgroundColor(bg), theme::HoverTint::new(bg), Choice(choice)));
    button.with_child((text(f, label, 14.0, theme::TEXT_PRIMARY), TextLayout::no_wrap()));
    button
}

/// One of the cards, or where one was.
fn place(p: &mut ChildSpawnerCommands, assets: &AssetServer, f: &UiFonts, name: &str, w: f32) {
    if !name.is_empty() {
        card(p, f, assets, name, w);
        return;
    }
    let node = Node {
        width: Val::Px(w),
        height: Val::Px((w * CARD_ASPECT_H_OVER_W).round()),
        border_radius: BorderRadius::all(Val::Percent(5.6)),
        flex_shrink: 0.0,
        ..default()
    };
    p.spawn((node, BackgroundColor(theme::PANEL_BG_SUNKEN), Pickable::IGNORE));
}

/// The three piles as backs with their sizes, and the one that we look at open.
fn piles(p: &mut ChildSpawnerCommands, assets: &AssetServer, f: &UiFonts, view: &TurnView, room: Vec2) {
    const BACK_W: f32 = 74.0;
    p.spawn(Node { align_items: AlignItems::FlexEnd, flex_shrink: 0.0, ..row(26.0) }).with_children(|r| {
        let mut pile = |label: String, cards: usize, on: bool| {
            r.spawn(Node { align_items: AlignItems::Center, ..column(5.0) }).with_children(|c| {
                let node = Node {
                    width: Val::Px(BACK_W + 6.0),
                    height: Val::Px(BACK_W * CARD_ASPECT_H_OVER_W + 6.0),
                    border: UiRect::all(Val::Px(3.0)),
                    border_radius: BorderRadius::all(Val::Px(7.0)),
                    overflow: Overflow::clip(),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                };
                let edge = if on { theme::ACCENT_GOLD } else { Color::NONE };
                c.spawn((node, BackgroundColor(theme::PANEL_BG_SUNKEN), BorderColor::all(edge), Pickable::IGNORE)).with_children(|b| {
                    if cards > 0 {
                        let back = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), ..default() };
                        b.spawn((ImageNode::new(assets.load(crate::card::CARD_BACK_PATH)), back, Pickable::IGNORE));
                    }
                    let chip = Node { padding: UiRect::axes(Val::Px(9.0), Val::Px(3.0)), border_radius: BorderRadius::all(Val::Px(9.0)), ..default() };
                    b.spawn((chip, BackgroundColor(Color::BLACK.with_alpha(0.75)), Pickable::IGNORE))
                        .with_child(text(f, cards.to_string(), 18.0, theme::TEXT_PRIMARY));
                });
                c.spawn(text(f, label, 13.0, if on { theme::ACCENT_GOLD } else { theme::text_body() }));
            });
        };
        for (i, cards) in view.piles.iter().enumerate() {
            pile(format!("Pile {}", i + 1), *cards, i == view.at);
        }
        pile("Stack".into(), view.left, false);
    });
    if !view.yours {
        return;
    }
    p.spawn(Node { flex_shrink: 0.0, ..row(10.0) }).with_children(|r| {
        choice(r, f, &format!("Take {}", count(view.cards.len(), "Card")), true, TAKE);
        let later = view.piles.iter().skip(view.at + 1).any(|cards| *cards > 0);
        if view.left > 0 || later {
            choice(r, f, if later { "Leave It" } else { "Leave It for the Top Card" }, false, PASS);
        }
        if view.left > 0 {
            r.spawn(note(f, "A card from the stack is added to a pile you leave."));
        }
    });
    let left = Vec2::new(room.x, (room.y - 190.0).max(180.0));
    let w = card_width(left, view.cards.len().max(1)).min(230.0);
    let node = Node {
        flex_wrap: FlexWrap::Wrap,
        justify_content: JustifyContent::Center,
        column_gap: Val::Px(GAP),
        row_gap: Val::Px(GAP),
        flex_shrink: 0.0,
        ..default()
    };
    p.spawn(node).with_children(|r| {
        for name in &view.cards {
            card(r, f, assets, name, w);
        }
    });
}

/// The nine cards, with a button at each row and above each column.
fn grid(p: &mut ChildSpawnerCommands, assets: &AssetServer, f: &UiFonts, view: &TurnView, room: Vec2) {
    const SIDE: f32 = 76.0;
    let there = |way: usize| line(way).into_iter().filter(|at| view.open.get(*at).is_some_and(|name| !name.is_empty())).count();
    let w = ((room.y - 100.0) / 3.0 / CARD_ASPECT_H_OVER_W - 4.0).min((room.x - SIDE - 3.0 * GAP) / 3.0).clamp(80.0, 220.0);
    p.spawn(Node { flex_shrink: 0.0, ..column(GAP) }).with_children(|c| {
        let buttons = |ways: &mut ChildSpawnerCommands, way: usize, node: Node| {
            ways.spawn(Node { justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..node }).with_children(|b| {
                if view.yours && there(way) > 0 {
                    choice(b, f, &format!("Take {}", there(way)), there(way) == 3, way);
                }
            });
        };
        c.spawn(row(GAP)).with_children(|r| {
            r.spawn(Node { width: Val::Px(SIDE), ..default() });
            for way in 3..6 {
                buttons(r, way, Node { width: Val::Px(w), min_height: Val::Px(36.0), ..default() });
            }
        });
        for way in 0..3 {
            c.spawn(row(GAP)).with_children(|r| {
                buttons(r, way, Node { width: Val::Px(SIDE), ..default() });
                for at in line(way) {
                    place(r, assets, f, view.open.get(at).map_or("", String::as_str), w);
                }
            });
        }
    });
    p.spawn(note(f, match view.left {
        0 => "This is the last grid.".to_string(),
        more => format!("{} to come. What neither takes is gone.", count(more, "more grid")),
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against bots, all take turns until there is a deck to build; the way there
    /// is kept, and the opponents are the bots that drafted.
    #[test]
    fn a_draft_in_turns_is_played_and_kept() {
        let styles = [(DraftStyle::Winston, 1), (DraftStyle::Grid, 1), (DraftStyle::Rochester, 3), (DraftStyle::Rotisserie, 3)];
        for (style, opponents) in styles {
            let mut session = DraftSession::new(Plan { style, ..Plan::of(MatchFormat::Cube) });
            let mut moves = 0;
            while session.phase == DraftPhase::Drafting {
                if moves == 9 {
                    let saved = session.save();
                    assert!(session.has_begun() && saved.stands().ends_with("so far"), "{}", saved.stands());
                    session = DraftSession::back(MatchFormat::Cube, &saved).unwrap();
                    assert_eq!((session.save(), session.plan.style), (saved, style));
                }
                let choice = session.turns.as_ref().and_then(|turns| turns.draft.as_ref()).unwrap().bot_choice();
                session.turn_act(choice);
                moves += 1;
            }
            assert!(session.user_picks().len() >= 30 && session.main_total() == 40, "{style:?}");
            assert_eq!(session.opponents().len(), opponents);
            assert_eq!(session.plan.title(), format!("Cube {} draft", style.label()));
            let back = DraftSession::back(MatchFormat::Cube, &session.save()).unwrap();
            assert_eq!((back.phase, back.main.len()), (DraftPhase::Deckbuilding, session.main.len()));
        }
    }

    /// The bot takes its time, and doesn't take ours.
    #[test]
    fn the_bot_moves_after_a_look() {
        let mut app = App::new();
        app.insert_resource(DraftSession::new(Plan { style: DraftStyle::Grid, ..Plan::of(MatchFormat::Cube) }))
            .init_resource::<Time>()
            .add_systems(Update, (press, play_bot).chain());
        let turn = |app: &App| app.world().resource::<DraftSession>().turns.as_ref().unwrap().view.yours;
        if !turn(&app) {
            app.world_mut().resource_mut::<DraftSession>().turn_act(0);
        }
        app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_secs(5));
        app.update();
        assert!(turn(&app) && app.world().resource::<DraftSession>().user_picks().is_empty());
        app.world_mut().spawn((Interaction::Pressed, Choice(4)));
        app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_millis(100));
        app.update();
        let has = |app: &App| app.world().resource::<DraftSession>().pod.picks.iter().take(2).map(Vec::len).collect::<Vec<_>>();
        let before = has(&app);
        assert!(!before[0].is_multiple_of(4) && !turn(&app) || before[0] > 0);
        app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_secs(2));
        app.update();
        assert!(has(&app)[1] >= before[1]);
    }
}
