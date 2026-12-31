//! A draft for two: Winston's three piles, or the grid of nine cards. The other
//! one is a bot, which takes its time so that one sees what it does, or a player
//! at our table online.

use crabomination::duel_draft::{DraftStyle, DuelDraft, DuelView, LastMove, PASS, SavedDuel, TAKE, line};

use super::pack::{GAP, ROOMY, card_width, compute_pick_stats, header, pack_room, picks_panel};
use super::*;
use crate::mana_text::mana_text;
use crate::ui_kit::{all_of, column, count, heading, note, row, text};

/// How long the bot looks at a pile or a grid.
const BOT_THINKS: f32 = 1.3;
const PILES: [&str; 3] = ["first", "second", "third"];

pub(super) struct Duel {
    /// `None` at a table online, where the server has it.
    draft: Option<DuelDraft>,
    /// As we see it, in the first seat.
    view: DuelView,
    /// How long the bot has been looking.
    looked: f32,
}

impl Duel {
    pub(super) fn new(style: DraftStyle, kind: DraftPool, pool: &[CardFactory]) -> Self {
        Self::here(DuelDraft::new(style, kind, pool, &mut rand::rng()))
    }

    fn here(draft: DuelDraft) -> Self {
        Self { view: draft.view(0), draft: Some(draft), looked: 0.0 }
    }

    pub(super) fn seen(view: DuelView) -> Self {
        Self { draft: None, view, looked: 0.0 }
    }

    pub(super) fn save(&self) -> Option<SavedDuel> {
        Some(self.draft.as_ref()?.save())
    }

    pub(super) fn back(saved: &SavedDuel) -> Option<Self> {
        DuelDraft::restore(saved).map(Self::here)
    }

    pub(super) fn has_begun(&self) -> bool {
        self.draft.as_ref().is_some_and(|draft| draft.step() > 1)
    }
}

impl DraftSession {
    /// Whoever's turn it is does that.
    fn duel_act(&mut self, choice: usize) {
        let Some(Duel { draft: Some(draft), view, looked }) = &mut self.duel else { return };
        if !draft.act(choice) {
            return;
        }
        self.pod.picks[0].clone_from(&draft.picks[0]);
        self.pod.picks[1].clone_from(&draft.picks[1]);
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
    session: Option<ResMut<DraftSession>>,
    outbox: Option<Res<NetOutbox>>,
    buttons: Query<(&Interaction, &Choice), Changed<Interaction>>,
) {
    let Some((_, Choice(choice))) = buttons.iter().find(|(pressed, _)| **pressed == Interaction::Pressed) else { return };
    let Some(mut session) = session.filter(|s| s.duel.as_ref().is_some_and(|duel| duel.view.yours)) else { return };
    match (session.table, outbox) {
        (Some(table), Some(outbox)) => {
            session.draft_status = None;
            outbox.submit_msg(ClientMsg::DraftPick { pick: table.pick, card: *choice });
        }
        (Some(_), None) => {}
        (None, _) => session.duel_act(*choice),
    }
}

/// The bot's turn, a move at a time.
pub(super) fn play_bot(time: Res<Time>, session: Option<ResMut<DraftSession>>) {
    let Some(mut session) = session else { return };
    let choice = {
        // Only its clock: the screen stays as it is.
        let session = session.bypass_change_detection();
        let Some(Duel { draft: Some(draft), looked, .. }) = &mut session.duel else { return };
        if draft.turn() != Some(1) {
            return;
        }
        *looked += time.delta_secs();
        if *looked < BOT_THINKS {
            return;
        }
        draft.bot_choice()
    };
    session.duel_act(choice);
}

// ── The screen ───────────────────────────────────────────────────────────────

pub(super) fn spawn_screen(
    commands: &mut Commands,
    assets: &AssetServer,
    f: &UiFonts,
    session: &DraftSession,
    window: Vec2,
    scrolled: Vec2,
) {
    let Some(Duel { view, draft, .. }) = &session.duel else { return };
    let them = if draft.is_some() { "The bot" } else { "Your opponent" };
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
            body.spawn((table, bevy::ui_widgets::ScrollArea)).with_children(|p| {
                told(p, f, view, them);
                let room = pack_room(window) - Vec2::new(16.0, 100.0);
                match view.style {
                    DraftStyle::Grid => grid(p, assets, f, view, room),
                    _ => piles(p, assets, f, view, room),
                }
                theirs(p, f, view, them);
            });
            picks_panel(body, f, session, roomy, scrolled);
        });
    });
}

/// Whose turn it is, and what was done last.
fn told(p: &mut ChildSpawnerCommands, f: &UiFonts, view: &DuelView, them: &str) {
    let who = |seat: usize| if seat == 0 { "You" } else { them };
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
    };
    let now = match (view.yours, view.style) {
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
fn theirs(p: &mut ChildSpawnerCommands, f: &UiFonts, view: &DuelView, them: &str) {
    p.spawn(Node { flex_shrink: 0.0, ..row(8.0) }).with_children(|r| {
        r.spawn(note(f, format!("{them} has {}.", count(view.their_count, "card"))));
        let known: Vec<CardFactory> = view.theirs.iter().filter_map(|name| crabomination::catalog::factory_by_name(name)).collect();
        let colors: Vec<String> = ["W", "U", "B", "R", "G"]
            .into_iter()
            .zip(compute_pick_stats(&known).colors)
            .filter(|(_, n)| *n > 0)
            .map(|(color, n)| format!("{{{color}}}{n}"))
            .collect();
        if !colors.is_empty() {
            r.spawn(mana_text(colors.join("  "), 12.0, theme::text_body()));
        }
    });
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

fn card(p: &mut ChildSpawnerCommands, assets: &AssetServer, f: &UiFonts, name: &str, w: f32) {
    let node = Node {
        width: Val::Px(w),
        height: Val::Px(w * CARD_ASPECT_H_OVER_W),
        border_radius: BorderRadius::all(Val::Percent(5.6)),
        flex_shrink: 0.0,
        ..default()
    };
    if name.is_empty() {
        p.spawn((node, BackgroundColor(theme::PANEL_BG_SUNKEN), Pickable::IGNORE));
        return;
    }
    p.spawn((Button, node, BackgroundColor(theme::FIELD_BG), UiCardHover::card(name, None))).with_children(|tile| {
        let inner = Node { padding: UiRect::all(Val::Px(6.0)), width: Val::Percent(100.0), ..default() };
        tile.spawn((inner, Pickable::IGNORE)).with_child(text(f, name, 12.0, theme::text_body()));
        let over = Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        };
        let texture: Handle<Image> = assets.load(scryfall::card_asset_path(name));
        tile.spawn((ImageNode { image: texture, ..default() }, over, Pickable::IGNORE));
    });
}

/// The three piles as backs with their sizes, and the one that we look at open.
fn piles(p: &mut ChildSpawnerCommands, assets: &AssetServer, f: &UiFonts, view: &DuelView, room: Vec2) {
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
            card(r, assets, f, name, w);
        }
    });
}

/// The nine cards, with a button at each row and above each column.
fn grid(p: &mut ChildSpawnerCommands, assets: &AssetServer, f: &UiFonts, view: &DuelView, room: Vec2) {
    const SIDE: f32 = 76.0;
    let there = |way: usize| line(way).into_iter().filter(|at| view.grid.get(*at).is_some_and(|name| !name.is_empty())).count();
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
                    card(r, assets, f, view.grid.get(at).map_or("", String::as_str), w);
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

    /// Against a bot, both take turns until there is a deck to build; the way there
    /// is kept, and the one opponent is the bot that drafted.
    #[test]
    fn a_draft_for_two_is_played_and_kept() {
        for style in [DraftStyle::Winston, DraftStyle::Grid] {
            let mut session = DraftSession::new(Plan { style, ..Plan::of(MatchFormat::Cube) });
            let mut moves = 0;
            while session.phase == DraftPhase::Drafting {
                if moves == 9 {
                    let saved = session.save();
                    assert!(session.has_begun() && saved.stands().ends_with("so far"), "{}", saved.stands());
                    session = DraftSession::back(MatchFormat::Cube, &saved).unwrap();
                    assert_eq!((session.save(), session.plan.style), (saved, style));
                }
                let choice = session.duel.as_ref().and_then(|duel| duel.draft.as_ref()).unwrap().bot_choice();
                session.duel_act(choice);
                moves += 1;
            }
            assert!(session.user_picks().len() >= 30 && session.main_total() == 40, "{style:?}");
            assert_eq!(session.opponents().len(), 1);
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
        let turn = |app: &App| app.world().resource::<DraftSession>().duel.as_ref().unwrap().view.yours;
        if !turn(&app) {
            app.world_mut().resource_mut::<DraftSession>().duel_act(0);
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
