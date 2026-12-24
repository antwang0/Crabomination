//! One modal for every decision that puts cards in an order: scry, surveil
//! and rearranging the top of a library (with a second pile where there is
//! one), the push order of simultaneous triggers (CR 603.3b), and the order
//! a source deals its combat damage (CR 510.1c). Each was its own copy of
//! the same row of tiles, with its own ← / → button and handler over its own
//! list. One [`spawn_order_modal`] lays out any of them from [`OrderTile`]s,
//! and one [`OrderMove`] button and handler moves a card in whichever list
//! its decision keeps.
//!
//! A change — a move, or a scry card sent to its second pile — respawns the
//! modal from the working order, so a tile's caption always comes from the
//! decision: toggling a surveilled card used to relabel it "Bottom" in place
//! rather than "Graveyard".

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

/// One tile of an ordered modal.
pub struct OrderTile {
    pub id: CardId,
    pub name: String,
    /// Under the art: its place ("1.", "Resolves 1st") or its pile ("Top",
    /// "Graveyard").
    pub caption: String,
    /// `Some(in the second pile)` when a click sends the card to the other
    /// pile (scry's bottom, surveil's graveyard).
    pub second_pile: Option<bool>,
}

/// The ordered modal: `prompt`, then the tiles in order, each with ← / →,
/// then Confirm, and under it "Always use this order" when it can be kept.
pub(super) fn spawn_order_modal(
    commands: &mut Commands,
    asset_server: &AssetServer,
    ui_fonts: &UiFonts,
    prompt: &str,
    list: OrderList,
    tiles: &[OrderTile],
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
                row_gap: Val::Px(16.0),
                padding: UiRect::all(Val::Px(20.0)),
                border_radius: BorderRadius::all(theme::RADIUS_PANEL),
                ..default()
            },
            BackgroundColor(theme::panel_bg()),
            // A hovered card's preview sits beside the panel, not over the
            // next card in the row.
            crate::systems::ui_card_hover::PreviewAnchor,
        ))
        .id();
    commands.entity(root).add_child(panel);

    let last = tiles.len().saturating_sub(1);
    commands.entity(panel).with_children(|panel| {
        panel.spawn((Text::new(prompt), ui_fonts.tf(16.0), TextColor(theme::TEXT_PRIMARY)));
        panel.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(12.0), ..default() }).with_children(|row| {
            for (i, tile) in tiles.iter().enumerate() {
                let texture: Handle<Image> = asset_server.load(scryfall::card_asset_path(&tile.name));
                row.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(6.0),
                    ..default()
                })
                .with_children(|col| {
                    let mut card = col.spawn((
                        Button,
                        crate::systems::ui_card_hover::UiCardHover::card(&tile.name, Some(tile.id)),
                        Node {
                            flex_direction: FlexDirection::Column,
                            width: Val::Px(CARD_W),
                            padding: UiRect::all(Val::Px(6.0)),
                            row_gap: Val::Px(4.0),
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(if tile.second_pile == Some(true) { theme::button_selected_bg() } else { MODAL_TILE_BG }),
                    ));
                    if tile.second_pile.is_some() {
                        card.insert(ScryToggleButton { card_id: tile.id });
                    }
                    card.with_children(|c| {
                        c.spawn((
                            ImageNode { image: texture, ..default() },
                            Node { width: Val::Px(CARD_W - 12.0), height: Val::Px(CARD_H - 12.0), ..default() },
                            Pickable::IGNORE,
                        ));
                        c.spawn((Text::new(tile.caption.clone()), ui_fonts.tf(14.0), TextColor(theme::TEXT_PRIMARY), Pickable::IGNORE));
                    });
                    col.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(8.0), ..default() }).with_children(|r| {
                        for (label, delta, disabled) in [("←", -1, i == 0), ("→", 1, i == last)] {
                            r.spawn((
                                Button,
                                Node { padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)), ..default() },
                                BackgroundColor(if disabled { REORDER_BG_DISABLED } else { REORDER_BG }),
                                OrderMove { list, card: tile.id, delta },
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
        });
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

/// Move the item `is` picks `delta` places along `order`, clamped to its
/// ends; whether it moved.
fn shift<T>(order: &mut [T], is: impl Fn(&T) -> bool, delta: i32) -> bool {
    let Some(at) = order.iter().position(is) else { return false };
    let to = (at as i32 + delta).clamp(0, order.len() as i32 - 1) as usize;
    order.swap(at, to);
    at != to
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
    state.spawned_for = None;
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
        let moved = match mv.list {
            OrderList::Scry => shift(&mut state.scry, |(id, _)| *id == mv.card, mv.delta),
            OrderList::Triggers => shift(&mut state.trigger_order, |id| *id == mv.card, mv.delta),
            OrderList::DamageOrder => shift(&mut state.damage_order, |id| *id == mv.card, mv.delta),
        };
        if moved {
            respawn(&mut commands, &mut state, &modal, &mut focus);
        }
    }
}

/// A click on a scry tile sends its card to the other pile.
pub fn handle_scry_toggles(
    mut commands: Commands,
    mut state: ResMut<DecisionUiState>,
    mut focus: ResMut<crate::systems::modal_keys::ModalFocus>,
    toggles: Query<(&Interaction, &ScryToggleButton), Changed<Interaction>>,
    modal: Query<Entity, With<DecisionModal>>,
) {
    for (interaction, toggle) in &toggles {
        if *interaction != Interaction::Pressed {
            continue;
        }
        if let Some(entry) = state.scry.iter_mut().find(|(id, _)| *id == toggle.card_id) {
            entry.1 = !entry.1;
            respawn(&mut commands, &mut state, &modal, &mut focus);
        }
    }
}

/// The scry modal's prompt and tiles: `Scry` sends cards to the bottom,
/// `Surveil` to the graveyard, `Rearrange` only reorders.
pub(super) fn scry_tiles(
    order: &[(CardId, bool)],
    names: &std::collections::HashMap<CardId, String>,
    mode: crabomination::decision::ScryMode,
) -> (String, Vec<OrderTile>) {
    use crabomination::decision::ScryMode;
    let (verb, second): (&str, Option<&str>) = match mode {
        ScryMode::Scry => ("Scry", Some("Bottom")),
        ScryMode::Surveil => ("Surveil", Some("Graveyard")),
        ScryMode::Rearrange => ("Rearrange top", None),
        ScryMode::OrderBottom => ("Order the bottom", None),
    };
    // Both ends of a library read left to right, the way it is drawn from.
    let (pile, end) = match mode {
        ScryMode::OrderBottom => ("Bottom", "right = very bottom"),
        _ => ("Top", "left = top of library"),
    };
    let n = order.len();
    let prompt = match second {
        Some(pile) => format!("{verb} {n}: click card to toggle {pile}  ·  ← → to reorder  ·  {end}"),
        None => format!("{verb} {n}: ← → to reorder  ·  {end}"),
    };
    let tiles = order
        .iter()
        .map(|(id, in_second)| OrderTile {
            id: *id,
            name: names.get(id).cloned().unwrap_or_default(),
            caption: match second {
                Some(second) if *in_second => second.to_string(),
                _ => pile.to_string(),
            },
            second_pile: second.map(|_| *in_second),
        })
        .collect();
    (prompt, tiles)
}

/// Tiles for a plain ordering, captioned by place.
pub(super) fn numbered_tiles(order: &[CardId], name_of: impl Fn(CardId) -> String) -> Vec<OrderTile> {
    order
        .iter()
        .enumerate()
        .map(|(i, id)| OrderTile { id: *id, name: name_of(*id), caption: format!("{}.", i + 1), second_pile: None })
        .collect()
}

/// Tiles for a trigger push order, captioned by when each *resolves*: the
/// last one pushed resolves first (CR 405.5), so with the prompt's
/// "rightmost resolves first" the rightmost tile reads "Resolves 1st".
/// Numbering them by place ("1." … "3." left to right) put "3." on the one
/// that resolves first.
pub(super) fn resolution_tiles(order: &[CardId], name_of: impl Fn(CardId) -> String) -> Vec<OrderTile> {
    let n = order.len();
    order
        .iter()
        .enumerate()
        .map(|(i, id)| OrderTile {
            id: *id,
            name: name_of(*id),
            caption: format!("Resolves {}", ordinal(n - i)),
            second_pile: None,
        })
        .collect()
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
        let tiles = resolution_tiles(&order, |id| format!("T{}", id.0));
        let captions: Vec<&str> = tiles.iter().map(|t| t.caption.as_str()).collect();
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

    /// A move swaps neighbours and stops at the ends.
    #[test]
    fn a_move_stops_at_the_ends() {
        let mut order = vec![1, 2, 3];
        assert!(shift(&mut order, |x| *x == 1, 1));
        assert_eq!(order, [2, 1, 3]);
        assert!(!shift(&mut order, |x| *x == 3, 1), "already last");
        assert!(!shift(&mut order, |x| *x == 9, -1), "not in the order");
        assert_eq!(order, [2, 1, 3]);
    }

    /// A surveilled card sent to its second pile reads "Graveyard", a
    /// scried one "Bottom"; rearranging has no second pile to send it to.
    #[test]
    fn the_second_pile_is_named_by_the_decision() {
        let (a, b) = (CardId(1), CardId(2));
        let names = [(a, "Opt".to_string()), (b, "Ponder".to_string())].into_iter().collect();
        let order = [(a, true), (b, false)];
        let (_, surveil) = scry_tiles(&order, &names, ScryMode::Surveil);
        assert_eq!((surveil[0].caption.as_str(), surveil[1].caption.as_str()), ("Graveyard", "Top"));
        assert_eq!(surveil[0].second_pile, Some(true));
        let (_, scry) = scry_tiles(&order, &names, ScryMode::Scry);
        assert_eq!(scry[0].caption, "Bottom");
        let (prompt, rearrange) = scry_tiles(&order, &names, ScryMode::Rearrange);
        assert!(rearrange.iter().all(|t| t.second_pile.is_none() && t.caption == "Top"));
        assert!(prompt.starts_with("Rearrange top 2"), "{prompt}");
        let (prompt, bottom) = scry_tiles(&order, &names, ScryMode::OrderBottom);
        assert!(bottom.iter().all(|t| t.caption == "Bottom") && prompt.contains("very bottom"), "{prompt}");
    }
}
