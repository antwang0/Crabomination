//! One modal for every decision that puts cards in an order: scry, surveil
//! and rearranging the top of a library (with a second pile where there is
//! one), the push order of simultaneous triggers (CR 603.3b), and the order
//! a source deals its combat damage (CR 510.1c). Each was its own copy of
//! the same row of tiles, with its own ← / → button and handler over its own
//! list. One [`spawn_order_modal`] lays out any of them from [`OrderTile`]s,
//! and one [`OrderMove`] button and handler moves a card in whichever list
//! its decision keeps.
//!
//! A card goes where it is dragged, to another place in its row or to the
//! other pile; a click sends it to the other pile, and ← / → under it move
//! it one place, for the keyboard. A change respawns the modal from the
//! working order.

use bevy::ui::{ComputedNode, UiGlobalTransform, UiScale};
use bevy::window::PrimaryWindow;

use super::*;
use std::collections::HashMap;

/// One of a set of triggers: its source's name, and which ability it is.
type TriggerKind = (String, u64);

/// The orders the viewer has put their simultaneous triggers in this game. A
/// set that comes up again — the same abilities of sources of the same names —
/// starts in its last order, or goes in it unasked once the viewer said so.
/// Emptied for each match (`fresh_match`).
#[derive(Resource, Default)]
pub struct TriggerOrders(HashMap<Vec<TriggerKind>, KeptOrder>);

struct KeptOrder {
    order: Vec<TriggerKind>,
    always: bool,
}

impl TriggerOrders {
    /// What `triggers` are, or `None` when the server doesn't say.
    fn kinds(triggers: &[(CardId, String)], kinds: &[u64]) -> Option<Vec<TriggerKind>> {
        (triggers.len() == kinds.len()).then(|| triggers.iter().zip(kinds).map(|((_, name), kind)| (name.clone(), *kind)).collect())
    }

    /// These triggers in the order they last went in, and whether the viewer
    /// wants it without being asked.
    pub(super) fn recall(&self, triggers: &[(CardId, String)], kinds: &[u64]) -> Option<(Vec<CardId>, bool)> {
        let these = Self::kinds(triggers, kinds)?;
        let mut set = these.clone();
        set.sort_unstable();
        let kept = self.0.get(&set)?;
        let mut left: Vec<Option<&TriggerKind>> = these.iter().map(Some).collect();
        let order = kept.order.iter().map(|kind| {
            let at = left.iter().position(|l| *l == Some(kind))?;
            left[at] = None;
            Some(triggers[at].0)
        });
        Some((order.collect::<Option<_>>()?, kept.always))
    }

    /// The viewer put these triggers in `order`.
    pub(super) fn keep(&mut self, triggers: &[(CardId, String)], kinds: &[u64], order: &[CardId], always: bool) {
        let Some(these) = Self::kinds(triggers, kinds) else { return };
        // Two triggers of one source go in the order they came, as the engine
        // reads the answer.
        let mut left: Vec<Option<&TriggerKind>> = these.iter().map(Some).collect();
        let order: Option<Vec<TriggerKind>> = order
            .iter()
            .map(|id| {
                let at = triggers.iter().zip(&left).position(|((t, _), l)| t == id && l.is_some())?;
                left[at].take().cloned()
            })
            .collect();
        let Some(order) = order.filter(|o| o.len() == these.len()) else { return };
        let mut set = these.clone();
        set.sort_unstable();
        self.0.insert(set, KeptOrder { order, always });
    }

    /// How many sets go in their order unasked.
    pub fn always(&self) -> usize {
        self.0.values().filter(|kept| kept.always).count()
    }

    /// Ask about every set again. The last orders stay, as a start.
    pub fn ask_again(&mut self) {
        self.0.values_mut().for_each(|kept| kept.always = false);
    }
}

/// On a second Confirm: these triggers go in this order for the rest of the
/// game.
#[derive(Component)]
pub struct AlwaysThisOrder;

/// The working order a decision keeps in `DecisionUiState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderList {
    /// `scry`: the cards and which pile each is in.
    Scry,
    /// `trigger_order`: index 0 is pushed first, so the last resolves first.
    Triggers,
    /// `damage_order`: index 0 is dealt damage first.
    DamageOrder,
}

/// ← / →: move `card` `delta` places in `list`.
#[derive(Component)]
pub struct OrderMove {
    pub list: OrderList,
    pub card: CardId,
    pub delta: i32,
}

/// A card in an ordered modal, there to be dragged, in the pile it is in.
#[derive(Component, Clone, Copy)]
pub struct OrderCard {
    list: OrderList,
    card: CardId,
    second: bool,
}

/// A row of them.
#[derive(Component, Clone, Copy)]
pub struct OrderRow {
    second: bool,
}

/// Where a dragged card would land.
#[derive(Component)]
pub struct DropMark;

/// One tile of an ordered modal.
pub struct OrderTile {
    pub id: CardId,
    pub name: String,
    /// Under the art: its place ("1.", "Resolves 1st"). Empty for none.
    pub caption: String,
}

/// A row of tiles, which a card can be dragged along, and to from another.
pub struct OrderPile {
    /// What it is, over it. Empty for the only one.
    pub label: String,
    pub tiles: Vec<OrderTile>,
}

const ROW_BG: Color = theme::PANEL_BG_SUNKEN;

/// How tall a card's picture is, as a part of the window: two rows have to
/// fit on it, and the more cards there are the smaller they get.
fn picture_height(piles: &[OrderPile]) -> Val {
    let cards = piles.iter().map(|p| p.tiles.len()).sum::<usize>();
    Val::Vh(match (piles.len(), cards) {
        (1, ..=5) => 27.0,
        (_, ..=6) => 20.0,
        (_, ..=14) => 16.0,
        _ => 11.0,
    })
}

/// The ordered modal: `prompt`, then the piles, their tiles in order, each
/// with ← / →, then Confirm, and under it "Always use this order" when it can
/// be kept.
pub(super) fn spawn_order_modal(
    commands: &mut Commands,
    asset_server: &AssetServer,
    ui_fonts: &UiFonts,
    prompt: &str,
    list: OrderList,
    piles: &[OrderPile],
    may_keep: bool,
) {
    let root = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(theme::overlay_bg()),
            Button,
            DecisionModal,
            GlobalZIndex(theme::layer::MODAL),
        ))
        .id();
    let panel = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(10.0),
                padding: UiRect::all(Val::Px(16.0)),
                max_width: Val::Percent(92.0),
                border_radius: BorderRadius::all(theme::RADIUS_PANEL),
                ..default()
            },
            BackgroundColor(theme::panel_bg()),
            // A hovered card's preview sits beside the panel, not over the
            // next card in the row.
            crate::systems::ui_card_hover::PreviewAnchor,
        ))
        .id();
    let mark = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                width: Val::Px(4.0),
                border_radius: BorderRadius::all(Val::Px(2.0)),
                ..default()
            },
            BackgroundColor(theme::ACCENT_GOLD),
            GlobalZIndex(theme::layer::MODAL + 1),
            Pickable::IGNORE,
            DropMark,
        ))
        .id();
    commands.entity(root).add_children(&[panel, mark]);

    let height = picture_height(piles);
    let cards = piles.iter().map(|p| p.tiles.len()).sum::<usize>();
    commands.entity(panel).with_children(|panel| {
        panel.spawn((Text::new(prompt), ui_fonts.tf(16.0), TextColor(theme::TEXT_PRIMARY)));
        for (second, pile) in piles.iter().enumerate() {
            let second = second == 1;
            if !pile.label.is_empty() {
                panel.spawn((
                    Text::new(pile.label.clone()),
                    ui_fonts.tf(14.0),
                    TextColor(theme::ACCENT_GOLD),
                    Node { align_self: AlignSelf::FlexStart, ..default() },
                ));
            }
            panel
                .spawn((
                    Node {
                        flex_wrap: FlexWrap::Wrap,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        align_self: AlignSelf::Stretch,
                        column_gap: Val::Px(12.0),
                        row_gap: Val::Px(8.0),
                        padding: UiRect::all(Val::Px(8.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                        // Room for all of them, so the panel keeps its size
                        // as they go from one row to the other.
                        min_width: Val::Vw(if piles.len() > 1 { (10.0 * cards as f32).min(80.0) } else { 0.0 }),
                        ..default()
                    },
                    BackgroundColor(if pile.label.is_empty() { Color::NONE } else { ROW_BG }),
                    OrderRow { second },
                ))
                .with_children(|row| {
                    if pile.tiles.is_empty() {
                        // As tall as a card, so the panel keeps its size.
                        row.spawn(Node { height, align_items: AlignItems::Center, margin: UiRect::vertical(Val::Px(23.0)), ..default() })
                            .with_child((
                                Text::new("Drag a card here, or click it"),
                                ui_fonts.tf(14.0),
                                TextColor(theme::text_muted()),
                            ));
                    }
                    for (i, tile) in pile.tiles.iter().enumerate() {
                        let ends = [("←", -1, i == 0), ("→", 1, i + 1 == pile.tiles.len())];
                        spawn_order_tile(row, asset_server, ui_fonts, height, tile, ends, OrderCard { list, card: tile.id, second });
                    }
                });
        }
        spawn_confirm_button(panel, ui_fonts);
        if may_keep {
            choice::spawn_always_button(panel, ui_fonts, "Always use this order", (DecisionConfirmButton, AlwaysThisOrder));
            panel.spawn((
                Text::new("Always = these triggers go in this order for the rest of the game (undo it in the Esc menu)"),
                ui_fonts.tf(12.0),
                TextColor(theme::text_muted()),
            ));
        }
    });
}

fn spawn_order_tile(
    row: &mut ChildSpawnerCommands,
    asset_server: &AssetServer,
    ui_fonts: &UiFonts,
    height: Val,
    tile: &OrderTile,
    ends: [(&str, i32, bool); 2],
    card: OrderCard,
) {
    let column = Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(4.0), ..default() };
    row.spawn(column.clone()).with_children(|col| {
        col.spawn((
            Button,
            crate::systems::ui_card_hover::UiCardHover::card(&tile.name, Some(tile.id)),
            Node { padding: UiRect::all(Val::Px(5.0)), ..column },
            BackgroundColor(MODAL_TILE_BG),
            card,
        ))
        .with_children(|c| {
            c.spawn((
                ImageNode { image: asset_server.load(scryfall::card_asset_path(&tile.name)), ..default() },
                Node { height, aspect_ratio: Some(1.0 / CARD_ASPECT_RATIO), ..default() },
                Pickable::IGNORE,
            ));
            if !tile.caption.is_empty() {
                c.spawn((Text::new(tile.caption.clone()), ui_fonts.tf(14.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE));
            }
        });
        col.spawn(Node { column_gap: Val::Px(8.0), ..default() }).with_children(|r| {
            for (label, delta, disabled) in ends {
                r.spawn((
                    Button,
                    Node { padding: UiRect::axes(Val::Px(14.0), Val::Px(4.0)), border_radius: BorderRadius::all(theme::RADIUS_BUTTON), ..default() },
                    BackgroundColor(if disabled { REORDER_BG_DISABLED } else { REORDER_BG }),
                    OrderMove { list: card.list, card: tile.id, delta },
                ))
                .with_children(|b| {
                    b.spawn((
                        Text::new(label),
                        ui_fonts.tf(16.0),
                        TextColor(if disabled { theme::text_muted() } else { theme::TEXT_PRIMARY }),
                        Pickable::IGNORE,
                    ));
                });
            }
        });
    });
}

/// Move the item `is` picks `delta` places along those of `order` that are in
/// its pile, clamped to its ends; whether it moved.
fn shift<T>(order: &mut [T], is: impl Fn(&T) -> bool, same_pile: impl Fn(&T, &T) -> bool, delta: i32) -> bool {
    let Some(at) = order.iter().position(is) else { return false };
    let pile: Vec<usize> = (0..order.len()).filter(|i| same_pile(&order[at], &order[*i])).collect();
    let place = pile.iter().position(|i| *i == at).expect("in its own pile") as i32;
    let to = pile[(place + delta).clamp(0, pile.len() as i32 - 1) as usize];
    order.swap(at, to);
    at != to
}

/// Put `item` before the `place`th of those of `order` that are `in_pile`,
/// or after the last of them.
fn put<T>(order: &mut Vec<T>, item: T, in_pile: impl Fn(&T) -> bool, place: usize) {
    let pile: Vec<usize> = (0..order.len()).filter(|i| in_pile(&order[*i])).collect();
    let at = match (pile.get(place), pile.last()) {
        (Some(before), _) => *before,
        (None, Some(last)) => last + 1,
        (None, None) => order.len(),
    };
    order.insert(at, item);
}

/// The place along `tiles`, which read left to right and then down, that a
/// card let go at `at` takes.
fn place_at(at: Vec2, tiles: &[Rect]) -> usize {
    tiles.iter().filter(|t| t.max.y < at.y || (t.min.y <= at.y && t.center().x < at.x)).count()
}

fn plain(order: &mut Vec<CardId>, card: CardId, place: usize) {
    // One of them: a source with two triggers waiting is listed twice.
    if let Some(at) = order.iter().position(|id| *id == card) {
        order.remove(at);
    }
    put(order, card, |_| true, place);
}

/// Respawn the open modal from the working order, keyboard focus in place.
fn respawn(
    commands: &mut Commands,
    state: &mut DecisionUiState,
    modal: &Query<Entity, With<DecisionModal>>,
    focus: &mut crate::systems::modal_keys::ModalFocus,
) {
    focus.respawning();
    for e in modal {
        commands.entity(e).despawn();
    }
    state.redraw = true;
}

/// ← / → on any ordered modal.
pub fn handle_order_moves(
    mut commands: Commands,
    mut state: ResMut<DecisionUiState>,
    mut focus: ResMut<crate::systems::modal_keys::ModalFocus>,
    moves: Query<(&Interaction, &OrderMove), Changed<Interaction>>,
    modal: Query<Entity, With<DecisionModal>>,
) {
    for (interaction, mv) in &moves {
        if *interaction != Interaction::Pressed {
            continue;
        }
        let one_pile = |_: &CardId, _: &CardId| true;
        let moved = match mv.list {
            OrderList::Scry => shift(&mut state.scry, |(id, _)| *id == mv.card, |a, b| a.1 == b.1, mv.delta),
            OrderList::Triggers => shift(&mut state.trigger_order, |id| *id == mv.card, one_pile, mv.delta),
            OrderList::DamageOrder => shift(&mut state.damage_order, |id| *id == mv.card, one_pile, mv.delta),
        };
        if moved {
            respawn(&mut commands, &mut state, &modal, &mut focus);
        }
    }
}

/// A card the pointer went down on, and where it has taken it since (window
/// px).
pub struct HeldCard {
    of: OrderCard,
    from: Vec2,
    at: Vec2,
    dragged: bool,
}

/// How far (window px) a card is moved before it is dragged and not clicked.
const DRAG_START: f32 = 8.0;

/// Drag a card of an ordered modal along its row, or to the other pile; a
/// click, or the keyboard's Enter, sends it to the other pile.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn drag_order_cards(
    mut commands: Commands,
    mut state: ResMut<DecisionUiState>,
    mut focus: ResMut<crate::systems::modal_keys::ModalFocus>,
    windows: Query<&Window, With<PrimaryWindow>>,
    ui_scale: Res<UiScale>,
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    pressed: Query<(&Interaction, &OrderCard), Changed<Interaction>>,
    mut tiles: Query<(Entity, &OrderCard, &ComputedNode, &UiGlobalTransform, &mut UiTransform), Without<DropMark>>,
    rows: Query<(&OrderRow, &ComputedNode, &UiGlobalTransform)>,
    mut mark: Query<&mut Node, With<DropMark>>,
    modal: Query<Entity, With<DecisionModal>>,
    mut held: Local<Option<HeldCard>>,
) {
    let Ok(window) = windows.single() else { return };
    let pointer = touches.iter().next().map(|t| t.position()).or_else(|| window.cursor_position());
    let down = mouse.pressed(MouseButton::Left) || touches.iter().next().is_some();
    let two_piles = rows.iter().any(|(row, ..)| row.second);
    let mut switched = None;
    for (_, card) in pressed.iter().filter(|(i, _)| **i == Interaction::Pressed) {
        match pointer.filter(|_| down) {
            Some(at) => *held = Some(HeldCard { of: *card, from: at, at, dragged: false }),
            // A key, or a tap that is over already.
            None => switched = Some(*card),
        }
    }
    let Some(mut card) = held.take() else {
        if let Some(card) = switched.filter(|_| two_piles) {
            flip(&mut state, card.card);
            respawn(&mut commands, &mut state, &modal, &mut focus);
        }
        return;
    };
    // The modal went, or came back with other cards, under the pointer.
    if !tiles.iter().any(|(_, tile, ..)| tile.card == card.of.card && tile.list == card.of.list) {
        return;
    }
    card.at = pointer.unwrap_or(card.at);
    if !card.dragged && card.at.distance(card.from) >= DRAG_START {
        card.dragged = true;
        for (e, tile, ..) in &tiles {
            if tile.card == card.of.card {
                commands.entity(e).insert(GlobalZIndex(theme::layer::MODAL + 2));
            }
        }
    }

    // Nodes are laid out in physical pixels.
    let scale = window.scale_factor();
    let at = card.at * scale;
    let rect = |node: &ComputedNode, transform: &UiGlobalTransform| Rect::from_center_size(transform.translation, node.size());
    let gap = |r: &Rect| (at - at.clamp(r.min, r.max)).length();
    let row = rows.iter().map(|(row, node, t)| (row.second, rect(node, t))).min_by(|a, b| gap(&a.1).total_cmp(&gap(&b.1)));
    let Some((second, row)) = row else { return };
    // Spawned in order, whichever order the query has them in.
    let mut others: Vec<Rect> = tiles
        .iter()
        .filter(|(_, tile, ..)| tile.second == second && tile.card != card.of.card)
        .map(|(_, _, node, t, _)| rect(node, t))
        .collect();
    others.sort_by(|a, b| {
        let line = |r: &Rect| (r.min.y / r.height().max(1.0)).round();
        line(a).total_cmp(&line(b)).then(a.min.x.total_cmp(&b.min.x))
    });
    let place = place_at(at, &others);

    if !down {
        if card.dragged {
            match card.of.list {
                OrderList::Scry => {
                    state.scry.retain(|(id, _)| *id != card.of.card);
                    put(&mut state.scry, (card.of.card, second), |(_, in_second)| *in_second == second, place);
                }
                OrderList::Triggers => plain(&mut state.trigger_order, card.of.card, place),
                OrderList::DamageOrder => plain(&mut state.damage_order, card.of.card, place),
            }
        } else if two_piles {
            flip(&mut state, card.of.card);
        } else {
            return;
        }
        respawn(&mut commands, &mut state, &modal, &mut focus);
        return;
    }

    if card.dragged {
        for (_, tile, _, _, mut transform) in &mut tiles {
            if tile.card == card.of.card {
                let by = (card.at - card.from) / ui_scale.0;
                transform.translation = Val2::px(by.x, by.y);
            }
        }
        let half_gap = 6.0 * ui_scale.0 * scale;
        let (x, line) = match (others.get(place), others.last()) {
            (Some(next), _) => (next.min.x - half_gap, *next),
            (None, Some(last)) => (last.max.x + half_gap, *last),
            (None, None) => (row.center().x, row),
        };
        for mut node in &mut mark {
            let px = |v: f32| Val::Px((v / scale / ui_scale.0).round());
            node.display = Display::Flex;
            (node.left, node.top, node.height) = (px(x - 2.0), px(line.min.y), px(line.height()));
        }
    }
    *held = Some(card);
}

/// Send `card` to its other pile. It keeps its place among all of them, so
/// that sending it back is as if nothing had happened.
fn flip(state: &mut DecisionUiState, card: CardId) {
    if let Some(entry) = state.scry.iter_mut().find(|(id, _)| *id == card) {
        entry.1 = !entry.1;
    }
}

/// The scry modal's prompt and piles: `Scry` sends cards to the bottom,
/// `Surveil` to the graveyard, `Rearrange` only reorders.
pub(super) fn scry_piles(
    order: &[(CardId, bool)],
    names: &std::collections::HashMap<CardId, String>,
    mode: crabomination::decision::ScryMode,
) -> (String, Vec<OrderPile>) {
    use crabomination::decision::ScryMode;
    let n = order.len();
    let pile = |label: &str, second: bool| OrderPile {
        label: label.into(),
        tiles: order
            .iter()
            .filter(|(_, in_second)| *in_second == second)
            .map(|(id, _)| OrderTile { id: *id, name: names.get(id).cloned().unwrap_or_default(), caption: String::new() })
            .collect(),
    };
    // Both ends of a library read left to right, the way it is drawn from.
    let top = if n > 1 { "Top of the library, the left card drawn first" } else { "Top of the library" };
    let two = |verb: &str, other: &str| (format!("{verb} {n}"), vec![pile(top, false), pile(other, true)]);
    match mode {
        ScryMode::Scry => two("Scry", "Bottom of the library"),
        ScryMode::Surveil => two("Surveil", "Graveyard"),
        ScryMode::Rearrange => {
            (format!("The top {n} cards of the library: drag them into order, the left one is drawn first"), vec![pile("", false)])
        }
        ScryMode::OrderBottom => {
            (format!("{n} cards for the bottom of the library: drag them into order, the right one is the very last"), vec![pile("", false)])
        }
    }
}

/// The pile of a plain ordering, captioned by place.
pub(super) fn numbered_pile(order: &[CardId], name_of: impl Fn(CardId) -> String) -> OrderPile {
    let tiles = order.iter().enumerate().map(|(i, id)| OrderTile { id: *id, name: name_of(*id), caption: format!("{}.", i + 1) });
    OrderPile { label: String::new(), tiles: tiles.collect() }
}

/// The pile of a trigger push order, captioned by when each *resolves*: the
/// last one pushed resolves first (CR 405.5), so with the prompt's
/// "rightmost resolves first" the rightmost tile reads "Resolves 1st".
/// Numbering them by place ("1." … "3." left to right) put "3." on the one
/// that resolves first.
pub(super) fn resolution_pile(order: &[CardId], name_of: impl Fn(CardId) -> String) -> OrderPile {
    let n = order.len();
    let tiles = order.iter().enumerate().map(|(i, id)| OrderTile {
        id: *id,
        name: name_of(*id),
        caption: format!("Resolves {}", ordinal(n - i)),
    });
    OrderPile { label: String::new(), tiles: tiles.collect() }
}

/// "1st", "2nd", "3rd", "4th", … "11th", "12th", "13th", "21st".
fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::decision::ScryMode;

    /// The trigger pushed last (rightmost) resolves first, and its caption
    /// says so.
    #[test]
    fn trigger_tiles_are_captioned_in_resolution_order() {
        let order = [CardId(1), CardId(2), CardId(3)];
        let pile = resolution_pile(&order, |id| format!("T{}", id.0));
        let captions: Vec<&str> = pile.tiles.iter().map(|t| t.caption.as_str()).collect();
        assert_eq!(captions, ["Resolves 3rd", "Resolves 2nd", "Resolves 1st"]);
        assert_eq!(
            [11, 12, 13, 21, 22, 104].map(ordinal),
            ["11th", "12th", "13th", "21st", "22nd", "104th"].map(String::from)
        );
    }

    /// A set of triggers is known again by its sources' names and abilities,
    /// whatever its cards are, and only a set just like it is.
    #[test]
    fn a_trigger_order_is_kept_for_the_same_set() {
        let set = |triggers: &[(u32, &str)]| triggers.iter().map(|(id, name)| (CardId(*id), name.to_string())).collect::<Vec<_>>();
        let (artist, cutthroat) = ("Blood Artist", "Zulaport Cutthroat");
        let mut orders = TriggerOrders::default();
        let first = set(&[(1, artist), (2, cutthroat), (3, artist)]);
        assert_eq!(orders.recall(&first, &[7, 8, 7]), None);
        orders.keep(&first, &[7, 8, 7], &[CardId(2), CardId(1), CardId(3)], false);
        // Other cards of those names, asked about in another order.
        let again = set(&[(11, artist), (13, artist), (12, cutthroat)]);
        let was = Some((vec![CardId(12), CardId(11), CardId(13)], false));
        assert_eq!(orders.recall(&again, &[7, 7, 8]), was);
        assert_eq!(orders.recall(&again, &[7, 9, 8]), None, "another ability");
        assert_eq!(orders.recall(&again[1..], &[7, 8]), None, "fewer of them");
        assert_eq!(orders.recall(&again, &[]), None, "a server that doesn't say which abilities");
        orders.keep(&again, &[], &[CardId(12), CardId(11), CardId(13)], true);
        assert_eq!(orders.always(), 0);

        orders.keep(&again, &[7, 7, 8], &[CardId(11), CardId(12), CardId(13)], true);
        assert_eq!(orders.recall(&first, &[7, 8, 7]), Some((vec![CardId(1), CardId(2), CardId(3)], true)));
        assert_eq!(orders.always(), 1);
        orders.ask_again();
        assert_eq!(orders.recall(&first, &[7, 8, 7]).map(|(_, always)| always), Some(false));
        // Two abilities of one card: told apart, and its order kept.
        let one = set(&[(5, "Titania"), (5, "Titania"), (6, artist)]);
        orders.keep(&one, &[1, 2, 7], &[CardId(6), CardId(5), CardId(5)], false);
        assert_eq!(orders.recall(&one, &[1, 2, 7]).map(|(order, _)| order), Some(vec![CardId(6), CardId(5), CardId(5)]));
    }

    /// A move swaps neighbours of one pile and stops at its ends.
    #[test]
    fn a_move_stops_at_the_ends() {
        let mut order = vec![(1, false), (2, true), (3, false)];
        let mut go = |card, by| (shift(&mut order, |x| x.0 == card, |a, b| a.1 == b.1, by), order.iter().map(|x| x.0).collect::<Vec<_>>());
        assert_eq!(go(1, 1), (true, vec![3, 2, 1]), "over the one in the other pile");
        assert_eq!(go(1, 1), (false, vec![3, 2, 1]), "already last");
        assert_eq!(go(2, -1), (false, vec![3, 2, 1]), "alone in its pile");
        assert_eq!(go(9, -1), (false, vec![3, 2, 1]), "not in the order");
    }

    /// A card let go between two others of a row, or past its end, or on a
    /// second line of it, takes that place; an empty pile takes it too.
    #[test]
    fn a_dragged_card_lands_where_it_is_let_go() {
        let tile = |x: f32, y: f32| Rect::from_corners(Vec2::new(x, y), Vec2::new(x + 100.0, y + 140.0));
        let tiles = [tile(0.0, 0.0), tile(112.0, 0.0), tile(0.0, 150.0)];
        for (at, place) in [((10.0, 60.0), 0), ((90.0, 60.0), 1), ((300.0, 60.0), 2), ((10.0, 200.0), 2), ((90.0, 200.0), 3)] {
            assert_eq!(place_at(Vec2::from(at), &tiles), place, "{at:?}");
        }
        let dropped = |second: bool, place| {
            let mut order = vec![(1, false), (2, true), (3, false)];
            order.retain(|x| x.0 != 3);
            put(&mut order, (3, second), |x| x.1 == second, place);
            order
        };
        assert_eq!(dropped(false, 0), [(3, false), (1, false), (2, true)]);
        assert_eq!(dropped(false, 1), [(1, false), (3, false), (2, true)]);
        assert_eq!(dropped(true, 0), [(1, false), (3, true), (2, true)]);
        assert_eq!(dropped(true, 1), [(1, false), (2, true), (3, true)]);
        let mut none = vec![(1, false)];
        put(&mut none, (3, true), |x| x.1, 0);
        assert_eq!(none, [(1, false), (3, true)]);
    }

    /// A surveilled card's second pile is the graveyard, a scried one's the
    /// bottom; rearranging has no second pile to send it to.
    #[test]
    fn the_second_pile_is_named_by_the_decision() {
        let (a, b) = (CardId(1), CardId(2));
        let names = [(a, "Opt".to_string()), (b, "Ponder".to_string())].into_iter().collect();
        let order = [(a, true), (b, false)];
        let show = |mode| {
            let (prompt, piles) = scry_piles(&order, &names, mode);
            let piles = piles.iter().map(|p| (p.label.clone(), p.tiles.iter().map(|t| t.name.clone()).collect::<Vec<_>>()));
            (prompt, piles.collect::<Vec<_>>())
        };
        let (prompt, surveil) = show(ScryMode::Surveil);
        assert_eq!((prompt.as_str(), surveil[1].clone()), ("Surveil 2", ("Graveyard".into(), vec!["Opt".into()])));
        assert_eq!(surveil[0].1, ["Ponder"]);
        assert!(show(ScryMode::Scry).1[1].0.starts_with("Bottom"));
        let (prompt, rearrange) = show(ScryMode::Rearrange);
        assert!(rearrange.len() == 1 && prompt.contains("top 2"), "{prompt}");
        let (prompt, bottom) = show(ScryMode::OrderBottom);
        assert!(bottom.len() == 1 && prompt.contains("bottom"), "{prompt}");
    }
}
