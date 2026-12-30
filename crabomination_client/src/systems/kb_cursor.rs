//! Keyboard navigation cursor: lets the user select a card / player
//! zone without touching the mouse.
//!
//! Design:
//! * [`KeyboardCursor`] holds the current selection (a `GameCardId` in
//!   hand or on a battlefield, or an opponent seat for player-target).
//! * [`KeyboardSelected`] is a marker component placed on the entity
//!   matching the cursor. `sync_kb_hover_marker` mirrors it into the
//!   existing `CardHovered` marker every frame so the hover highlight
//!   and hand-card lift animation work without further changes.
//! * `handle_keyboard_cursor_input` consumes Tab / Arrow / Enter / Esc
//!   to update the cursor selection. Gameplay-level shortcut keys
//!   (Enter as "click", F flip MDFC, L alt-cost, M ability menu) are
//!   handled in `game_ui::handle_game_input` next to the existing
//!   mouse paths.
//!
//! The cursor traverses a canonical, view-derived order:
//! `Hand → Your Battlefield → Opponent Battlefield → Opponent Player Zone`.
//! Left / Right cycles within that flat list (wrapping); Tab /
//! Shift+Tab jumps to the next / previous *zone* boundary so the user
//! can move between regions quickly.

use bevy::prelude::*;
use crate::card::Table;
use crabomination::card::CardId;

use crate::card::{BattlefieldCard, GameCardId, HandCard, PlayerTargetZone};
use crate::net_plugin::CurrentView;

/// Current keyboard-cursor selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KbSelection {
    Hand(CardId),
    Battlefield(CardId),
    PlayerZone(usize),
}

#[derive(Resource, Default)]
pub struct KeyboardCursor {
    pub selection: Option<KbSelection>,
}

/// Inserted on the entity that matches `KeyboardCursor::selection`.
/// `sync_kb_hover_marker` mirrors this into `CardHovered` so the
/// existing hover-highlight + hand-lift visuals apply for free.
#[derive(Component)]
pub struct KeyboardSelected;

/// Screen-vertical row groupings. Ordered top-of-screen (index 0) →
/// bottom-of-screen so W/S can map directly to "previous / next row".
///
/// Spatial mapping (camera at +Z=14 looking at origin):
/// * `OppLands` (z=-8.5) — opponent's lands, far end of table
/// * `OppPlayer` (z=-6) — opponent target zone strip
/// * `OppCreatures` (z=-3.5)
/// * `MyCreatures` (z=+3.5)
/// * `MyLands` (z=+8.5)
/// * `MyHand` (z=+12) — closest to camera, bottom of screen
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KbRow {
    OppLands,
    OppPlayer,
    OppCreatures,
    MyCreatures,
    MyLands,
    /// The viewer's own seat. Spells that target a player often want *you*
    /// ("target player draws X" — Together as One), and without this row the
    /// keyboard cursor could reach every seat except your own: the hint says
    /// "Tab, ← → select", and Tab simply never landed on you.
    MyPlayer,
    MyHand,
}

/// Rows-of-selectables for the current view, in the view's order
/// ([`in_sight_order`] puts them as they lie on the screen).
fn build_rows(cv: &crabomination::net::ClientView) -> Vec<(KbRow, Vec<KbSelection>)> {
    let viewer = cv.your_seat;

    let my_hand: Vec<KbSelection> = cv
        .players
        .iter()
        .find(|p| p.seat == viewer)
        .map(|p| {
            p.hand
                .iter()
                .filter_map(|h| match h {
                    crabomination::net::HandCardView::Known(k) => {
                        Some(KbSelection::Hand(k.id))
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();

    let collect_bf = |mine: bool, want_back_row: bool| -> Vec<KbSelection> {
        cv.battlefield
            .iter()
            .filter(|c| {
                (c.controller == viewer) == mine
                    && crate::card::in_back_row(c) == want_back_row
            })
            .map(|c| KbSelection::Battlefield(c.id))
            .collect()
    };

    let my_creatures = collect_bf(true, false);
    let my_lands = collect_bf(true, true);
    let opp_creatures = collect_bf(false, false);
    let opp_lands = collect_bf(false, true);

    let opp_players: Vec<KbSelection> = cv
        .players
        .iter()
        .filter(|p| p.seat != viewer)
        .map(|p| KbSelection::PlayerZone(p.seat))
        .collect();
    // …and the viewer's own seat, on its own row nearest them. It sits
    // between your lands and your hand, mirroring where your HUD panel is
    // relative to the board.
    let my_player: Vec<KbSelection> = cv
        .players
        .iter()
        .filter(|p| p.seat == viewer)
        .map(|p| KbSelection::PlayerZone(p.seat))
        .collect();

    let rows = [
        (KbRow::OppLands, opp_lands),
        (KbRow::OppPlayer, opp_players),
        (KbRow::OppCreatures, opp_creatures),
        (KbRow::MyCreatures, my_creatures),
        (KbRow::MyLands, my_lands),
        (KbRow::MyPlayer, my_player),
        (KbRow::MyHand, my_hand),
    ];
    // Preserve all rows (even empty ones) so the row-index used by W/S
    // matches `ROW_ORDER`. Empty rows are skipped during navigation.
    rows.into_iter().collect()
}

/// Each row from left to right as the cards lie on the screen: the hand is
/// sorted there, piles are put together, and an opponent's side may be turned
/// round. What isn't on it keeps its order, at the end.
fn in_sight_order(rows: &mut [(KbRow, Vec<KbSelection>)], x: &impl Fn(KbSelection) -> Option<f32>) {
    for (_, row) in rows {
        row.sort_by(|a, b| x(*a).unwrap_or(f32::MAX).total_cmp(&x(*b).unwrap_or(f32::MAX)));
    }
}

/// The one of `row` that is nearest to `from` across the screen, or else as
/// far along the row.
fn beside(row: &[KbSelection], from: KbSelection, column: usize, x: &impl Fn(KbSelection) -> Option<f32>) -> KbSelection {
    let near = |here: f32| {
        let far = |s: &KbSelection| Some((x(*s)? - here).abs());
        let there = row.iter().filter_map(|s| Some((*s, far(s)?)));
        there.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(s, _)| s)
    };
    x(from).and_then(near).unwrap_or(row[column.min(row.len() - 1)])
}

/// Locate the current selection within the rows. Returns
/// `(row_idx, col_idx)`.
fn current_position(
    rows: &[(KbRow, Vec<KbSelection>)],
    cur: Option<KbSelection>,
) -> Option<(usize, usize)> {
    let cur = cur?;
    for (r, (_, list)) in rows.iter().enumerate() {
        if let Some(c) = list.iter().position(|s| *s == cur) {
            return Some((r, c));
        }
    }
    None
}

/// First non-empty row searching in `direction` (1 = forward, -1 = back)
/// starting from `from`. Returns the row's index, or `None` if no
/// row in that direction has any selectables.
fn step_row(rows: &[(KbRow, Vec<KbSelection>)], from: usize, direction: i32) -> Option<usize> {
    let n = rows.len() as i32;
    let mut i = from as i32 + direction;
    while i >= 0 && i < n {
        if !rows[i as usize].1.is_empty() {
            return Some(i as usize);
        }
        i += direction;
    }
    None
}

/// First non-empty row anywhere in the layout, used to land the
/// cursor on something sensible on the first key press.
fn first_nonempty_row(rows: &[(KbRow, Vec<KbSelection>)]) -> Option<usize> {
    rows.iter().position(|(_, list)| !list.is_empty())
}

/// Tab / Arrow / Enter / Esc handling. Other gameplay shortcuts (Enter
/// as click, F flip, L alt, M menu) live in `handle_game_input`.
#[allow(clippy::too_many_arguments)]
pub fn handle_keyboard_cursor_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    view: Res<CurrentView>,
    mut cursor: ResMut<KeyboardCursor>,
    binds: Res<crate::keybinds::Keybinds>,
    settings: Res<crate::systems::quality::SettingsOpen>,
    esc: Res<crate::systems::esc::EscFocus>,
    text_input: crate::systems::input_guard::TextInputGuard,
    modals: Query<(), crate::systems::modal_keys::ModalRoots>,
    cards: Query<(&GameCardId, &GlobalTransform), Or<(With<crate::card::HandCard>, With<crate::card::BattlefieldCard>)>>,
    camera: Query<&GlobalTransform, With<crate::MainCamera>>,
) {
    // Yield input to focused text fields / modals so typing doesn't
    // move the gameplay cursor. Settings modal also captures all
    // cursor input — keyboard cursor is meaningless while the
    // pause-style settings panel is open. A decision modal's buttons
    // take the arrows and Tab (`modal_keys`).
    if text_input.typing() || settings.0 || crate::systems::modal_keys::modal_open(&modals) {
        return;
    }
    let Some(cv) = view.0.as_ref() else { return };

    let mut rows = build_rows(cv);
    if rows.iter().all(|(_, l)| l.is_empty()) {
        cursor.selection = None;
        return;
    }

    // If the previous selection is no longer present, drop it.
    if let Some(sel) = cursor.selection
        && !rows.iter().any(|(_, l)| l.contains(&sel))
    {
        cursor.selection = None;
    }

    // Esc clears the cursor (matches existing "Esc = cancel" feel).
    // `EscSurface::CursorSelection` sits near the bottom of the
    // precedence order, so every overlay and picker above it owns the
    // press first — closing the settings menu or a browser no longer also
    // wipes the cursor selection.
    if esc.owns(crate::systems::esc::EscSurface::CursorSelection) {
        cursor.selection = None;
        return;
    }

    // WASD now navigates spatially:
    //   A / ← : left within row
    //   D / → : right within row
    //   W / ↑ : previous (higher-on-screen) row
    //   S / ↓ : next (lower-on-screen) row
    //   Tab   : same as S (Shift+Tab = W)
    //
    // A letter bound to a shortcut is the shortcut's: moved to S, "Pass"
    // passed and moved the cursor. Attack (A, unless moved) only acts while
    // there is an attack to declare, so its letter moves the cursor otherwise.
    let attacking = crate::systems::game_ui::table_awareness::planning_attack(cv);
    let letter = |key: KeyCode| {
        keyboard.just_pressed(key)
            && binds.on_key(key).all(|a| a == crate::keybinds::Action::Attack && !attacking)
    };
    // A replay's own (`replay::controls`) are ← and →.
    let arrow = |key: KeyCode| !cv.read_only && keyboard.just_pressed(key);
    let left = arrow(KeyCode::ArrowLeft) || letter(KeyCode::KeyA);
    let right = arrow(KeyCode::ArrowRight) || letter(KeyCode::KeyD);
    let down_arrow = keyboard.just_pressed(KeyCode::ArrowDown);
    let up_arrow = keyboard.just_pressed(KeyCode::ArrowUp);
    let s_key = letter(KeyCode::KeyS);
    let w_key = letter(KeyCode::KeyW);
    let tab = keyboard.just_pressed(KeyCode::Tab);
    let shift = keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);

    let row_down = down_arrow || s_key || (tab && !shift);
    let row_up = up_arrow || w_key || (tab && shift);

    if !(left || right || row_up || row_down) {
        return;
    }

    let right_of = camera.single().map_or(Vec3::X, |at| *at.right());
    let places: bevy::platform::collections::HashMap<_, f32> =
        cards.iter().map(|(id, at)| (id.0, at.translation().dot(right_of))).collect();
    let x = |s: KbSelection| match s {
        KbSelection::Hand(id) | KbSelection::Battlefield(id) => places.get(&id).copied(),
        KbSelection::PlayerZone(_) => None,
    };
    in_sight_order(&mut rows, &x);

    // If nothing selected yet, first input lands on the first item of
    // a sensible row. `MyHand` is the most common starting point;
    // fall back to the first non-empty row if the hand is empty.
    let position = current_position(&rows, cursor.selection);
    let (row_idx, col_idx) = match position {
        Some(p) => p,
        None => {
            let row = rows
                .iter()
                .position(|(r, l)| *r == KbRow::MyHand && !l.is_empty())
                .or_else(|| first_nonempty_row(&rows));
            match row {
                Some(r) => {
                    cursor.selection = Some(rows[r].1[0]);
                    return;
                }
                None => return,
            }
        }
    };

    if left || right {
        let len = rows[row_idx].1.len();
        if len == 0 {
            return;
        }
        let next = if right {
            (col_idx + 1) % len
        } else {
            (col_idx + len - 1) % len
        };
        cursor.selection = Some(rows[row_idx].1[next]);
        return;
    }

    // Row change: move up or down, to what is above or beneath.
    let dir = if row_up { -1 } else { 1 };
    let Some(new_row) = step_row(&rows, row_idx, dir) else {
        return;
    };
    cursor.selection = Some(beside(&rows[new_row].1, rows[row_idx].1[col_idx], col_idx, &x));
}

/// Place / move the `KeyboardSelected` marker each frame so it always
/// matches `KeyboardCursor::selection`. Cheap: each query is filtered
/// to a handful of entities and the write set is tiny.
/// The mouse takes over: any mouse movement or button press drops the
/// keyboard selection, and takes its mirrored `CardHovered` off at once —
/// ordered before `handle_game_input`, so the sync point between them
/// applies it before this frame's click is read.
///
/// `handle_game_input` acts on whatever card is `CardHovered`, and the
/// selection's mirror kept it there until Esc: Tab to a land, then click
/// the Pass button with the mouse, and the click played the land as well;
/// in declare-attackers, clicking Attack toggled the selected creature in
/// and out of the plan instead. A card the pointer really is over
/// (`PointerHovered`) stays hovered.
pub fn drop_kb_selection_on_mouse(
    mut commands: Commands,
    mut cursor: ResMut<KeyboardCursor>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<bevy::input::mouse::AccumulatedMouseMotion>,
    mut pointer: MessageReader<CursorMoved>,
    selected_q: Query<(Entity, Has<crate::card::PointerHovered>), With<KeyboardSelected>>,
) {
    // A remote desktop or a tablet moves the pointer without the raw motion of a mouse.
    let moved = pointer.read().filter_map(|m| m.delta).fold(motion.delta, |sum, delta| {
        if delta.length_squared() > sum.length_squared() { delta } else { sum }
    });
    if cursor.selection.is_none() && selected_q.is_empty() {
        return;
    }
    if mouse.get_just_pressed().next().is_none() && moved.length_squared() < MOUSE_TAKEOVER_PX * MOUSE_TAKEOVER_PX {
        return;
    }
    cursor.selection = None;
    for (e, under_pointer) in &selected_q {
        let mut ec = commands.entity(e);
        ec.remove::<KeyboardSelected>();
        if !under_pointer {
            ec.remove::<crate::card::CardHovered>();
        }
    }
}

/// Mouse travel in one frame (physical px) that counts as the mouse taking
/// over — above a trackpad's resting jitter.
const MOUSE_TAKEOVER_PX: f32 = 2.0;

pub fn apply_keyboard_selection(
    mut commands: Commands,
    cursor: Res<KeyboardCursor>,
    view: Res<CurrentView>,
    selected_q: Query<Entity, With<KeyboardSelected>>,
    hand_q: Query<(Entity, &GameCardId), With<HandCard>>,
    bf_q: Query<(Entity, &GameCardId), With<BattlefieldCard>>,
    target_q: Query<(Entity, &PlayerTargetZone)>,
) {
    // Look up the target entity first, then only touch markers that
    // actually need to change. Previously we removed `KeyboardSelected`
    // from every selected entity and re-inserted on the target every
    // frame, which fired `RemovedComponents<KeyboardSelected>` for the
    // still-active selection — `sync_kb_hover_marker` then stripped
    // `CardHovered` from the same entity each frame and the highlight
    // flashed.
    let target_entity: Option<Entity> = match cursor.selection {
        _ if view.0.is_none() => None,
        Some(KbSelection::Hand(id)) => hand_q.iter().find(|(_, g)| g.0 == id).map(|(e, _)| e),
        Some(KbSelection::Battlefield(id)) => bf_q.iter().find(|(_, g)| g.0 == id).map(|(e, _)| e),
        Some(KbSelection::PlayerZone(seat)) => target_q.iter().find(|(_, z)| z.0 == seat).map(|(e, _)| e),
        None => None,
    };

    // Drop the marker from entities that shouldn't have it any more.
    for e in &selected_q {
        if Some(e) != target_entity {
            commands.entity(e).remove::<KeyboardSelected>();
        }
    }
    // Insert on the target only when it isn't already marked, so the
    // common "cursor hasn't moved" case is a no-op.
    if let Some(e) = target_entity
        && !selected_q.contains(e)
    {
        commands.entity(e).insert(KeyboardSelected);
    }
}

/// Radius of the ring on a legal opponent (`draw_legal_target_rings`), which
/// is also the clickable area around their hand anchor.
pub(crate) const LEGAL_PLAYER_RING_RADIUS: f32 = crate::card::CARD_WIDTH;
/// Height the ring is drawn at.
pub(crate) const RING_Y: f32 = 0.2;

/// Mirror the pointer over an opponent's face-down hand fan onto that
/// seat's [`PlayerTargetZone`], as `CardHovered` + `PointerHovered`, so
/// every flow that reads a hovered zone (spell / ability / decision
/// targeting, an attacker's defender pick, the target arrow's snap) takes a
/// click on the hand as a click on the player.
///
/// The 2-D HUD panel was the only mouse affordance for a player target, but
/// the aiming arrow snaps to the hand fan (`player_hand_anchor`), so the
/// natural click — where the arrow points — landed on nothing ("it's hard
/// to target an opponent"). Runs before `handle_game_input`; a zone the
/// keyboard cursor holds keeps its `CardHovered`.
///
/// The pulsing ring `draw_legal_target_rings` puts on a legal opponent
/// counts too: it lies on the table in front of their hand, so a click
/// inside it hit bare table and did nothing ("the circle to select an enemy
/// player is not clickable"). A card under the pointer still wins — the
/// input handler tries permanents before player zones — and the pointer over
/// any HUD node counts as off the table.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn mirror_opponent_hand_hover(
    mut commands: Commands,
    view: Res<CurrentView>,
    targeting: Res<crate::game::TargetingState>,
    legal: Res<crate::game::LegalTargets>,
    attacking: Res<crate::game::AttackingState>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    camera_q: Query<(&Camera, &GlobalTransform), With<crate::MainCamera>>,
    hover_map: Option<Res<bevy::picking::hover::HoverMap>>,
    ui_nodes: Query<(), With<ComputedNode>>,
    hands: Query<&crate::card::OpponentHandCard, With<crate::card::OpponentHandPointer>>,
    zones: Query<(
        Entity,
        &PlayerTargetZone,
        Has<crate::card::CardHovered>,
        Has<crate::card::PointerHovered>,
        Has<KeyboardSelected>,
    )>,
) {
    let over_ui = || {
        hover_map
            .iter()
            .flat_map(|m| m.values())
            .flat_map(|hits| hits.keys())
            .any(|e| ui_nodes.contains(*e))
    };
    let in_ring = || -> Option<usize> {
        let cv = view.0.as_ref()?;
        // The seats a click on the table in front of a hand can pick: a
        // legal player target, or — choosing where the last attacker goes —
        // an attackable player (the plan's defender ring sits there too).
        let seats: Vec<usize> = if targeting.active && legal.enumerated {
            legal.players.iter().copied().collect()
        } else if crate::systems::game_ui::table_awareness::planning_attack(cv) && attacking.last_added.is_some() {
            cv.attackable_players.iter().copied().filter(|s| !cv.has_turn(*s)).collect()
        } else {
            return None;
        };
        if seats.is_empty() || over_ui() {
            return None;
        }
        let at = crate::systems::gizmos::cursor_on_plane(RING_Y, &windows, &camera_q)?;
        let n = cv.players.len();
        seats.into_iter().filter(|s| *s != cv.your_seat && *s < n).find(|s| {
            let c = crate::card::layout::player_hand_anchor(*s, Table::of(cv));
            Vec2::new(at.x - c.x, at.z - c.z).length() <= LEGAL_PLAYER_RING_RADIUS
        })
    };
    let over: Option<usize> = hands.iter().next().map(|h| h.owner).or_else(in_ring);
    for (e, zone, hovered, pointer, kb) in &zones {
        if over == Some(zone.0) {
            if !hovered || !pointer {
                commands.entity(e).insert((crate::card::CardHovered, crate::card::PointerHovered));
            }
        } else if pointer {
            let mut ec = commands.entity(e);
            ec.remove::<crate::card::PointerHovered>();
            if !kb {
                ec.remove::<crate::card::CardHovered>();
            }
        }
    }
}

/// Mirror `KeyboardSelected` → `CardHovered` so the existing hover
/// highlight + hand-card lift react to keyboard selection without
/// modification.
///
/// Two ordering subtleties:
/// * Removes are processed *before* inserts. Within a single system,
///   `Commands` apply in queueing order, so doing removes first means
///   a same-frame insert wins and the highlight survives a cursor
///   re-assertion.
/// * A `RemovedComponents<KeyboardSelected>` event is only honoured
///   when the entity is no longer in `selected_q`. Otherwise a
///   "remove + insert in same frame" cycle elsewhere (e.g. mouse-out
///   while keyboard-selected) would strip `CardHovered` even though
///   the keyboard cursor still wants it shown.
pub fn sync_kb_hover_marker(
    mut commands: Commands,
    selected_q: Query<Entity, With<KeyboardSelected>>,
    mut removed: RemovedComponents<KeyboardSelected>,
    has_hovered: Query<(), With<crate::card::CardHovered>>,
    pointer_over: Query<(), With<crate::card::PointerHovered>>,
) {
    for e in removed.read() {
        if !selected_q.contains(e)
            && !pointer_over.contains(e)
            && let Ok(mut ec) = commands.get_entity(e)
        {
            ec.try_remove::<crate::card::CardHovered>();
        }
    }
    for e in &selected_q {
        if has_hovered.get(e).is_err() {
            commands.entity(e).insert(crate::card::CardHovered);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keyboard cursor must be able to reach the viewer's own seat.
    ///
    /// "Target player draws X" (Together as One) is usually aimed at yourself,
    /// but the row table only ever built an *opponent* player row — the seat
    /// list was filtered with `p.seat != viewer` and nothing put the viewer
    /// back. The targeting hint tells the player to select with Tab and the
    /// arrows, and no amount of stepping could land on their own seat
    /// (reported Aug 2026).
    #[test]
    fn the_keyboard_cursor_can_reach_the_viewers_own_seat() {
        let mut g = crabomination::game::two_player_game();
        g.add_card_to_battlefield(0, crabomination::catalog::grizzly_bears());
        g.add_card_to_battlefield(1, crabomination::catalog::grizzly_bears());
        let cv = crabomination::server::view::project(&g, 0);
        let rows = build_rows(&cv);

        let reachable: Vec<usize> = rows
            .iter()
            .flat_map(|(_, list)| list.iter())
            .filter_map(|s| match s {
                KbSelection::PlayerZone(seat) => Some(*seat),
                _ => None,
            })
            .collect();
        assert!(
            reachable.contains(&cv.your_seat),
            "the viewer's own seat is selectable, got {reachable:?}",
        );
        assert!(
            reachable.contains(&1),
            "and opponents still are, got {reachable:?}",
        );

        // Each seat appears exactly once, so stepping doesn't stall on a
        // duplicate entry.
        let mut seen = reachable.clone();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), reachable.len(), "no seat is listed twice");
    }

    /// The arrows go along the cards as they lie, not as the view lists them:
    /// the hand on the table is sorted, and ← went to a card four further on
    /// (2026-12-29). Up and down go to what is above or beneath.
    #[test]
    fn the_arrows_follow_the_table() {
        let hand = |n: u32| KbSelection::Hand(crabomination::card::CardId(n));
        let me = KbSelection::PlayerZone(0);
        // As they lie: 3, 1, 2; the fourth has no card on the table yet.
        let x = |s: KbSelection| match s {
            KbSelection::Hand(id) => [None, Some(1.0), Some(2.0), Some(0.0), None][id.0 as usize],
            _ => None,
        };
        let mut rows = vec![(KbRow::MyHand, vec![hand(4), hand(1), hand(2), hand(3)]), (KbRow::MyPlayer, vec![me])];
        in_sight_order(&mut rows, &x);
        assert_eq!(rows[0].1, [hand(3), hand(1), hand(2), hand(4)]);
        assert_eq!(beside(&rows[0].1, hand(2), 0, &x), hand(2));
        assert_eq!(beside(&rows[0].1, me, 1, &x), hand(1), "where it has no place: as far along");
        assert_eq!(beside(&rows[1].1, hand(2), 2, &x), me);
    }
}
