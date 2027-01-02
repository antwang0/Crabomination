//! Seat-keyed layout helpers. All position/transform functions take a
//! `viewer_seat` so they return anchors relative to the camera: the viewer's
//! own seat sits at the front of the table, opponents at the back.
//!
//! A 2-player table keeps its rows to the land row's width until a creature
//! row crowds, then grows that row out and moves the piles beside it (see
//! the 1v1 section, [`Spread`]). For 3+ player games, opponents share the
//! back of the table and are spread along X.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;
use crabomination::card::CardId;

use super::components::{CARD_HEIGHT, CARD_THICKNESS, CARD_WIDTH, pile_step};

// ── Hand layout constants ────────────────────────────────────────────────────

pub const HAND_CARD_SPACING: f32 = CARD_WIDTH * 0.85;
pub const HAND_FAN_ANGLE: f32 = 0.06;
pub const HAND_FAN_Y_DROP: f32 = 0.3;
/// Hands larger than this clamp their total fan width to the 7-card width
/// and reduce per-card spacing proportionally.
pub const HAND_FAN_SOFT_CAP: usize = 7;

/// Effective per-card hand spacing. Equals `HAND_CARD_SPACING` for hands
/// up to `HAND_FAN_SOFT_CAP`; for larger hands, shrinks proportionally so
/// the total fan width stays at the soft-cap value.
fn hand_spacing(total: usize) -> f32 {
    if total <= HAND_FAN_SOFT_CAP {
        HAND_CARD_SPACING
    } else {
        HAND_CARD_SPACING * (HAND_FAN_SOFT_CAP as f32 - 1.0) / (total as f32 - 1.0)
    }
}

/// Where a card sits along the fan's arc, in full-spacing slots from the
/// middle: its slot offset scaled by how tightly the fan is packed. The
/// droop and tilt follow this rather than the raw offset, so a hand past the
/// soft cap keeps the soft-cap hand's arc — denser, not deeper: by slot, a
/// 15-card hand's end cards sank 2.1 units and turned 24°, below the window.
fn fan_arc(offset: f32, spacing: f32) -> f32 {
    offset * spacing / HAND_CARD_SPACING
}

/// The viewer's hand line. Far enough in front of the back row that the
/// fan's top edge (with its lower half off the bottom of the window, see
/// `framing::HAND_VISIBLE`) clears the land row instead of covering it.
const HAND_CENTER_Z: f32 = 14.0;
/// A far-edge opponent's face-down fan (3+ players), past their land row.
const FAR_HAND_Z: f32 = 14.0;
const HAND_Y: f32 = CARD_HEIGHT / 2.0;
// Tilt so the card face points at the camera (0, 32, 14).
// Camera direction from scene: normalize(0, 32, 14) = (0, 0.916, 0.401).
// Face after rotation_x(θ) is (0, −sinθ, cosθ); solving: θ = −atan2(32, 14) ≈ −1.16.
const HAND_TILT_X: f32 = -1.16;

// ── Battlefield layout constants ─────────────────────────────────────────────

const BF_Y: f32 = 0.02;
/// Per-slot height ramp along a battlefield row.
///
/// A row wider than its column compresses below `CARD_WIDTH` (a 1v1 land
/// row does this from eight groups on, and any row does it once its cards
/// are tapped and rotated 90°). Two overlapping quads at the *same* Y are
/// coplanar, and the depth buffer then flickers between them frame to
/// frame — the "glitching, intersecting" board. Ramping Y by slot makes
/// the overlap a clean shingle instead: strictly ordered in depth, and at
/// one card-thickness per slot the lift is invisible from the camera's
/// grazing angle even across a dozen slots.
const BF_SLOT_Y_STEP: f32 = CARD_THICKNESS;
/// Per-slot battlefield spacing. Sized to the longer axis (CARD_HEIGHT)
/// with extra headroom so adjacent **tapped** creatures don't visually
/// overlap — a tapped card rotates 90° and its long edge (CARD_HEIGHT)
/// becomes its width. With the previous `* 1.1` multiplier the gap
/// between two adjacent tapped cards was under half a unit and read as
/// overlapping at the typical camera angle.
const BF_CARD_SPACING: f32 = CARD_HEIGHT * 1.35;
/// Distance from center to creature row (viewer side; opponent is mirrored).
const BF_CREATURE_Z: f32 = 3.5;
/// Distance from center to land row.
const BF_LAND_Z: f32 = 8.5;

// ── Pile constants ───────────────────────────────────────────────────────────

/// A pod seat's (and a 5-6 player column's) deck depth: level with its land
/// row.
const DECK_Z: f32 = 9.5;
const GRAVEYARD_Z: f32 = 4.0;
const EXILE_Z: f32 = 0.0;

// ── 1v1 table ───────────────────────────────────────────────────────────────
//
// A duel's window is short of height, not width, but the width it has
// beside the creature rows is partly under the HUD's side columns, so a
// wider table costs every card its size. Instead a row keeps the land row's
// width while its groups fit, and a crowded creature row grows out into the
// room beside it rather than wrapping into a second row that hides most of
// the first: the graveyard, command zone and exile beside it move out with
// it ([`Spread`]), and the camera fits the table that makes
// (`framing::fit_pose`) — on a wide window for nothing, on 16:9 by pulling
// back a little.

/// Half-width of a 1v1 row while its groups fit at [`GROW_SPACING`].
const BACK_HALF_1V1: f32 = 12.0;
/// How far a 1v1 land row may stretch before it wraps: the seven groups of a
/// typical board (five land names, a rock, an enchantment) in one line. The
/// land row's ends are the table's corners, which the HUD binds, so it
/// grows no further.
const LAND_REACH_1V1: f32 = 12.2;
/// How far a crowded 1v1 creature row may grow out before it wraps: ten
/// groups in one row.
const FRONT_REACH_1V1: f32 = 18.0;
/// The decks: just past the land rows' outer edge, at the table's corners.
const DECK_X: f32 = LAND_REACH_1V1 + CARD_WIDTH * 0.5;
/// The piles level with the creature rows — graveyards, command zones, the
/// shared exile — while the rows keep the land row's width. A crowded row
/// moves them out ([`Spread::mid_pile_x`]).
const MID_PILE_X: f32 = 13.5;
/// 1v1 command zone: the seat's right-hand pile strip (its graveyard and
/// deck are on its left), just clear of the shared exile pile at the
/// midline. It sat at x −11, inside the board: the row's end card and the
/// graveyard pile both lay over the commander.
const COMMAND_Z_1V1: f32 = EXILE_Z + CARD_HEIGHT + 0.2;
/// How far a second command-zone card sits from the first: half its length
/// shows past it, name bar and art. A whole card's length, beside it, ran
/// under the HUD's side columns from a pod's side seats and the fitted camera
/// pulled back (99 → 94 px viewer cards at 1920x1080; 0.6 of a card cost the
/// same, and in 1v1 a whole card cost 76 → 74 px at 1280x720). Half a card
/// leaves every framing budget where it was.
const COMMAND_STEP: f32 = CARD_HEIGHT * 0.5;
/// Multiplayer command-zone depth: the outermost slot of the pile strip,
/// past the deck (z 9.5) with clearance for the deck card (4.2/2) plus the
/// far-edge commander at 1.3× scale (5.46/2) and margin, beside the hand
/// line — the fan never reaches the strip's X.
const COMMAND_Z_MULTI: f32 = 15.0;

pub const LAND_STACK_OFFSET_X: f32 = 0.18;
pub const LAND_STACK_OFFSET_Z: f32 = 0.35;

/// How many steps a token pile fans out before the rest of it stacks square
/// under its top step. A land stack fans every card, so each land's name
/// shows; a pile of identical tokens has nothing to tell apart and its count
/// on a chip (`token_badge`), and fanned the same way ten Goblins ran three
/// and a half card-lengths out over the neighbouring slots.
pub const TOKEN_PILE_STEPS: usize = 3;

/// The offset of the `index`th of a stack's `size` cards from its slot: each
/// card a step to the right and down over the one before, whose name shows
/// above it, and a card's thickness up, so a stack stands as tall as its
/// cards, up to the tallest a pile is ([`pile_step`]): 370 tokens stood like a
/// tower before the other side of the table. A seat across the table (`far`) has its last card in the slot and
/// the ones under it a step up and left each: its stacks run out to its own
/// edge too, not into its creatures. A token pile (`token`) fans only
/// [`TOKEN_PILE_STEPS`] steps and piles up from there.
pub fn stack_stagger(index: usize, size: usize, token: bool, far: bool) -> Vec3 {
    let steps = |n: usize| if token { n.min(TOKEN_PILE_STEPS) } else { n } as f32;
    let fanned = if far { -steps(size.saturating_sub(index + 1)) } else { steps(index) };
    Vec3::new(fanned * LAND_STACK_OFFSET_X, index as f32 * pile_step(size), fanned * LAND_STACK_OFFSET_Z)
}

/// X spread per opponent slot when there are multiple opponents.
const OPP_X_SPREAD: f32 = 14.0;

// ── The table ────────────────────────────────────────────────────────────────

/// Whose boards the table has room for, and whose chair it is seen from.
///
/// In a game of more than two, a player who is out has nothing left on the
/// table (CR 800.4a), so their place goes to the others: four seats become
/// three, then the two sides of a duel. The order round the table stays, so
/// whoever sat to the left of someone still does. Someone out themselves sees
/// the players left as a watcher does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Table {
    viewer: usize,
    seats: usize,
    /// A bit for each seat whose place went to the others.
    gone: u32,
}

impl Table {
    /// A table with everyone at it.
    pub fn new(viewer: usize, seats: usize) -> Self {
        Table { viewer, seats, gone: 0 }
    }

    pub fn of(cv: &crabomination::net::ClientView) -> Self {
        let mut out: Vec<_> = cv.players.iter().filter(|p| p.eliminated).collect();
        // Whoever went out last keeps their place: the game is over, and its
        // last table is what is looked back at.
        if cv.players.len() - out.len() < 2 {
            let last = out.iter().map(|p| p.placement.unwrap_or(usize::MAX)).min();
            out.retain(|p| Some(p.placement.unwrap_or(usize::MAX)) != last);
        }
        let gone = out.iter().fold(0, |gone, p| gone | 1u32.checked_shl(p.seat as u32).unwrap_or(0));
        Table { viewer: cv.your_seat, seats: cv.players.len(), gone }
    }

    /// Whether `seat` has a board on the table.
    pub fn has(self, seat: usize) -> bool {
        seat < self.seats && self.gone & (1 << seat) == 0
    }

    /// The seats that have one.
    pub fn seated(self) -> impl Iterator<Item = usize> {
        (0..self.seats).filter(move |seat| self.has(*seat))
    }

    /// How many boards are on the table.
    pub fn boards(self) -> usize {
        self.seats - self.gone.count_ones() as usize
    }

    /// Whether nobody at the table sees it as their own: a watcher, or
    /// someone who is out.
    pub fn watched(self) -> bool {
        !self.has(self.viewer)
    }

    /// `(seat, viewer, seats)` for the layout: a table of only the seats that
    /// are left, numbered clockwise from the viewer. A seat without a board
    /// is still where it was, for the blow that put it out to land.
    fn place(self, seat: usize) -> (usize, usize, usize) {
        if self.gone == 0 || !self.has(seat) {
            return (seat, self.viewer, self.seats);
        }
        let place = (0..self.seats)
            .map(|k| (near_seat(self.viewer) + k) % self.seats)
            .filter(|s| self.has(*s))
            .position(|s| s == seat)
            .unwrap_or(0);
        let viewer = if self.watched() { crabomination::net::SPECTATOR_SEAT } else { 0 };
        (place, viewer, self.boards())
    }

    /// Which board of the layout is `seat`'s: 0 for the viewer's own, or the
    /// nearest to someone watching, then on clockwise.
    pub fn in_layout(self, seat: usize) -> usize {
        let (seat, viewer, n) = self.place(seat);
        clockwise_from(viewer, seat, n)
    }

    /// Whether `seat` sits across the table.
    fn is_far(self, seat: usize) -> bool {
        let (seat, viewer, n_seats) = self.place(seat);
        is_far(seat, viewer, n_seats)
    }
}

// ── Seat helpers ─────────────────────────────────────────────────────────────

/// True if `seat` is the viewer (camera-side player).
pub fn is_viewer(seat: usize, viewer: usize) -> bool {
    seat == viewer
}

/// The seat on the camera's edge of the table: the viewer's own, or seat 0
/// for someone watching, whose number (`SPECTATOR_SEAT`) is nobody's. Only
/// where that seat's cards *lie* follows from it: they are still not the
/// watcher's ([`is_viewer`]), so the hand stays face down.
fn near_seat(viewer: usize) -> usize {
    if viewer == crabomination::net::SPECTATOR_SEAT { 0 } else { viewer }
}

/// Sign that flips the Z axis between the near seat (+1) and the others (-1).
fn z_sign(seat: usize, viewer: usize) -> f32 {
    if seat == near_seat(viewer) { 1.0 } else { -1.0 }
}

/// Position of `seat` among the seats across from the near one, and how many
/// those are. Returns `(0, 1)` for the near seat (treat as a single column).
fn opponent_index(seat: usize, viewer: usize, n_seats: usize) -> (usize, usize) {
    if seat == near_seat(viewer) {
        return (0, 1);
    }
    let opps: Vec<usize> = (0..n_seats).filter(|s| *s != near_seat(viewer)).collect();
    let total = opps.len().max(1);
    let idx = opps.iter().position(|&s| s == seat).unwrap_or(0);
    (idx, total)
}

/// X offset spreading multiple opponents across the back row.
fn opp_x_offset(seat: usize, viewer: usize, n_seats: usize) -> f32 {
    if seat == near_seat(viewer) {
        return 0.0;
    }
    let (idx, total) = opponent_index(seat, viewer, n_seats);
    if total <= 1 {
        return 0.0;
    }
    let center = (total as f32 - 1.0) / 2.0;
    (idx as f32 - center) * OPP_X_SPREAD
}

// ── Pod seating (3-4 players) ────────────────────────────────────────────────
//
// A pod sits two to a long edge, the way four people share a rectangular
// table: the viewer front-left, then clockwise the seat across on the left,
// the one across on the right, and the one beside the viewer on the right
// (three players make a triangle: the viewer front-centre, two across).
// Every seat lays out in its own frame exactly as the viewer does on the
// near edge of a 1v1 table — creature and land rows toward the centre,
// graveyard and deck in a strip on its left, command zone and (for
// opponents) the face-down hand in a strip on its right — and the frame
// turns that layout to face the table centre from the seat's edge.
//
// It replaces the viewer alone on the near edge with all three opponents
// across the far one: three far boards a few cards wide, a camera that had
// to frame the whole far edge, and empty table either side of the viewer.
// Seating players around all four edges measured the same card size (the
// HUD's side columns bound both at ~90 px at 1920x1080) but put two boards
// sideways between those columns; two to a side keeps every card upright.

/// Where a pod seat sits: the rotation about Y that turns the viewer's
/// near-edge layout to face the table centre from this seat's edge, how far
/// that edge's centre line sits from the table centre, and where along the
/// edge the seat's column is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeatFrame {
    pub yaw: f32,
    pub offset: f32,
    /// Half-length of the seat's board along its edge.
    pub half: f32,
    /// Table-plane shift of the whole seat along its edge.
    pub shift: Vec3,
}

impl SeatFrame {
    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw)
    }

    /// A seat-local point (the seat's edge toward +Z, the table centre
    /// toward −Z, as for the viewer) on the table.
    pub fn point(&self, local: Vec3) -> Vec3 {
        self.rotation() * (local + Vec3::Z * self.offset) + self.shift
    }

    /// The seat-local point at table point `world` ([`Self::point`]'s inverse).
    #[cfg(test)]
    fn local(&self, world: Vec3) -> Vec3 {
        self.rotation().inverse() * (world - self.shift) - Vec3::Z * self.offset
    }

    /// Seat-local X of the pile strips either side of the board.
    fn strip_x(&self) -> f32 {
        self.half + CARD_WIDTH * 0.5
    }
}

/// Half-length of a pod seat's board: five groups a row before a row wraps.
const POD_HALF: f32 = 10.3;
/// Centre of a pod seat's column: its board plus a pile strip either side.
const POD_COLUMN_X: f32 = POD_HALF + CARD_WIDTH + 0.2;
/// How far each edge of a pod table sits back from the centre line. A pod
/// is bound by width (the HUD's side columns), so it has height to spare,
/// and the gap gives a wrapped creature row a whole card's depth instead of
/// the shingle a 1v1 board settles for.
const POD_EDGE_GAP: f32 = CARD_HEIGHT * 0.75;
/// Step between the cards of an opponent's face-down hand, toward its owner.
const POD_HAND_STEP: f32 = 0.2;

/// How many of `n` seats clockwise from the viewer `seat` is; from the
/// [`near_seat`] for someone watching, whose own number is as high as they go
/// (adding to it crashed a debug build on the first card of a match).
fn clockwise_from(viewer: usize, seat: usize, n: usize) -> usize {
    (seat % n + n - near_seat(viewer) % n) % n
}

/// The frame of `seat` in a 3-4 player pod; `None` for other table sizes.
pub fn pod_frame(seat: usize, viewer: usize, n_seats: usize) -> Option<SeatFrame> {
    if !(3..=4).contains(&n_seats) {
        return None;
    }
    // Clockwise from the viewer: `(yaw, column)`, column −1 left, +1 right.
    let k = clockwise_from(viewer, seat, n_seats);
    let (yaw, column) = match (n_seats, k) {
        (4, 0) => (0.0, -1.0),
        (4, 1) => (PI, -1.0),
        (4, 2) => (PI, 1.0),
        (4, _) => (0.0, 1.0),
        (_, 0) => (0.0, 0.0),
        (_, 1) => (PI, -1.0),
        _ => (PI, 1.0),
    };
    Some(SeatFrame {
        yaw,
        offset: POD_EDGE_GAP,
        half: POD_HALF,
        shift: Vec3::X * column * POD_COLUMN_X,
    })
}

/// Whether `seat` sits across the table.
fn is_far(seat: usize, viewer: usize, n_seats: usize) -> bool {
    match pod_frame(seat, viewer, n_seats) {
        Some(f) => f.yaw != 0.0,
        None => seat_spot(seat, viewer, n_seats).z_sign < 0.0,
    }
}

/// Where the camera parks to look at `seat`'s board from behind its edge
/// (the seat-focus hotkeys): `(look_at, eye)`.
pub fn seat_focus(seat: usize, table: Table) -> (Vec3, Vec3) {
    let (seat, viewer, n_seats) = table.place(seat);
    let (look_at, back) = match pod_frame(seat, viewer, n_seats) {
        Some(f) => (f.point(Vec3::new(0.0, 0.0, 6.0)), f.rotation() * Vec3::new(0.0, 20.0, 14.0)),
        None => {
            let spot = seat_spot(seat, viewer, n_seats);
            (
                Vec3::new(spot.board_center, 0.0, spot.z_sign * 6.0),
                Vec3::new(0.0, 20.0, spot.z_sign * 14.0),
            )
        }
    };
    (look_at, look_at + back)
}

// ── Two-per-side seating (3+ players) ──────────────────────────────────────────
//
// For 3+ players the table is rectangular with players on the two long
// edges: the viewer's edge (front, +Z) and the far edge (back, −Z). Seats
// fill columns left→right along each edge, clockwise from the viewer at
// front-left, so a 4-player pod reads as a clean 2-and-2 (viewer & V+3 in
// front, V+1 & V+2 across). Each seat owns a column whose width shrinks with
// the number of players sharing that edge, so boards and piles never overlap
// a neighbour. 1- and 2-player games bypass all of this (see [`seat_spot`]).

/// Usable half-width (X) of the whole table for 1-/2-player games — the
/// distance the piles sit at today.
const TABLE_HALF_X: f32 = DECK_X;
/// Half-width of a 5-6 player table, split into columns along both edges.
/// (3-4 player pods lay out by seat frame instead, see [`pod_frame`].) The
/// camera has to fit the whole far edge, so this trades far boards' width
/// against card size; 27 measured best when 4-player pods used this layout
/// (`framing` budget): 30 gave 87 px cards at 1920x1080, 24 the same cards
/// on narrower boards.
const MULTI_HALF_X: f32 = 27.0;
/// Gap kept between adjacent columns so neighbouring boards don't touch.
const COL_MARGIN: f32 = 0.6;
/// Outer strip (X) of each multiplayer column reserved for the deck /
/// graveyard / command piles, so they never sit on top of the board.
const PILE_STRIP: f32 = CARD_WIDTH * 1.4;
/// Far-edge pile row (3+ players): a far seat's deck, graveyard, command
/// zone and face-down hand sit in one row *behind* its land row, so the
/// whole column goes to the board. A far column is a third of the table,
/// and a pile strip beside the board took 4.2 of its 9.4-unit half-width:
/// six creatures overlapped in a 3.5-card-wide row. The row's centre line
/// clears a wrapped second land row (`BF_LAND_Z` + `row_wrap_dz(2)` +
/// half a card = 12.0) by the scaled command card's half-height.
const FAR_PILE_Z: f32 = 14.6;
/// Slot pitch along the far pile row.
const FAR_PILE_STEP: f32 = CARD_WIDTH * 1.2;
/// A far seat's command card is drawn larger: "what's their commander?" is
/// the first thing a pod player looks up, from the far end of the table.
const FAR_COMMAND_SCALE: f32 = 1.15;

/// Largest board half-width any single seat gets (keeps a lone back-edge
/// player in a 3-player game from spreading absurdly wide).
const BOARD_HALF_CAP: f32 = 13.0;

/// Resolved table placement for a seat: which long edge and where along it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeatSpot {
    /// +1 for the viewer's (front) edge, −1 for the far (back) edge.
    pub z_sign: f32,
    /// World-X centre of this seat's full column (used to place the outer
    /// pile strip).
    pub col_center: f32,
    /// Usable half-width (X) of the full column.
    pub half_width: f32,
    /// X centre of the *inner* board area (column minus the outer pile strip),
    /// where the battlefield and hand sit.
    pub board_center: f32,
    /// Half-width (X) of the inner board area.
    pub board_half: f32,
}

/// Number of seats placed on the viewer's (front) edge. Pods of 3-4 keep
/// the viewer alone in front — a face-down opponent hand is a poor use of
/// the closest, largest screen area, and the viewer's own board gets the
/// full table width. Larger pods fall back to two-per-side (ceil(n/2))
/// so the far edge doesn't shrink columns below a playable width.
fn front_count(n: usize) -> usize {
    if n <= 4 { 1 } else { n.div_ceil(2) }
}

/// `(is_front, column_index, columns_on_that_edge)` for `seat` under the
/// clockwise 2-per-side rule. `k = (seat − viewer) mod n` is the seat's
/// clockwise distance from the viewer (0 = viewer, front-left).
fn seat_slot(seat: usize, viewer: usize, n_seats: usize) -> (bool, usize, usize) {
    let n = n_seats.max(1);
    let k = clockwise_from(viewer, seat, n);
    let fc = front_count(n);
    let bc = n - fc;
    if k == 0 {
        (true, 0, fc) // viewer — front edge, leftmost column
    } else if k <= bc {
        (false, k - 1, bc) // the seats just after the viewer fill the far edge
    } else {
        // The remaining seats wrap back onto the front edge, to the
        // viewer's right (columns 1..fc).
        (true, k - bc, fc)
    }
}

/// Centre-X and usable half-width for column `col` of `cols` evenly dividing
/// the multiplayer table width.
fn col_geom(col: usize, cols: usize) -> (f32, f32) {
    let cols_f = cols.max(1) as f32;
    let col_w = 2.0 * MULTI_HALF_X / cols_f;
    let center = (col as f32 - (cols_f - 1.0) / 2.0) * col_w;
    let half = (col_w / 2.0 - COL_MARGIN).max(CARD_WIDTH * 0.5);
    (center, half)
}

/// Resolve a seat to its table placement. 1- and 2-player games keep the
/// historical layout exactly (viewer front-centre full width, opponent back-
/// centre); 3+ players use the two-per-side rectangular seating, reserving an
/// outer pile strip so the board area stays clear.
pub fn seat_spot(seat: usize, viewer: usize, n_seats: usize) -> SeatSpot {
    if n_seats <= 2 {
        return SeatSpot {
            z_sign: z_sign(seat, viewer),
            col_center: 0.0,
            half_width: TABLE_HALF_X,
            board_center: 0.0,
            board_half: TABLE_HALF_X,
        };
    }
    let (front, col, cols) = seat_slot(seat, viewer, n_seats);
    let (center, half) = col_geom(col, cols);
    if !front {
        // Far seats keep their piles in a row behind the board.
        return SeatSpot {
            z_sign: -1.0,
            col_center: center,
            half_width: half,
            board_center: center,
            board_half: half.clamp(CARD_WIDTH, BOARD_HALF_CAP),
        };
    }
    // Shift the board inward off the outer pile strip (only when the column is
    // off-centre — a lone centred column keeps its board centred).
    let shift = if center.abs() > 0.1 { center.signum() * PILE_STRIP } else { 0.0 };
    let board_half = (half - PILE_STRIP).clamp(CARD_WIDTH, BOARD_HALF_CAP);
    // A lone column on its edge (the 3-4 player viewer) gets the whole
    // MULTI_HALF_X, but its board is capped at BOARD_HALF_CAP — clamp the
    // pile strip to sit just outside the *board*, not out at the table
    // edge where the piles would leave the camera frame.
    let half_width = half.min(board_half + PILE_STRIP);
    SeatSpot {
        z_sign: if front { 1.0 } else { -1.0 },
        col_center: center,
        half_width,
        board_center: center - shift,
        board_half,
    }
}

/// Outward X sign for a seat's column — points away from the table centre
/// (toward the nearer table edge), so piles tuck to the outside of the
/// column and leave the inner board area clear. Centre columns (col_center
/// ≈ 0) fall back to the legacy viewer-left / opponent-right diagonal.
fn outward_sign(spot: &SeatSpot, seat: usize, viewer: usize) -> f32 {
    if spot.col_center.abs() > 0.1 {
        spot.col_center.signum()
    } else if seat == near_seat(viewer) {
        // Centre column (1-/2-player): keep the legacy viewer-left /
        // opponent-right diagonal.
        -1.0
    } else {
        1.0
    }
}

/// How a card lies on the table: right side up as the camera sees it,
/// whoever's it is. An opponent's used to be turned to their side, as over a
/// real table, and their names and art were upside down on the screen.
fn face_rotation() -> Quat {
    Quat::from_rotation_x(-FRAC_PI_2)
}

/// X of a pile tucked just inside the outer edge of `seat`'s column.
fn pile_x(seat: usize, viewer: usize, spot: &SeatSpot, inset: f32) -> f32 {
    spot.col_center + outward_sign(spot, seat, viewer) * (spot.half_width - inset)
}

/// True when `seat` keeps its piles in the far pile row (3+ players, far
/// edge) rather than a strip beside its board.
fn in_far_pile_row(seat: usize, viewer: usize, n_seats: usize) -> bool {
    n_seats > 2 && seat_spot(seat, viewer, n_seats).z_sign < 0.0
}

/// Centre of slot `i` of a far seat's pile row, counted from the column's
/// outer edge inward: 0 deck, 1 graveyard, 2 command zone, 3 hand.
fn far_pile_slot(seat: usize, viewer: usize, n_seats: usize, i: usize) -> Vec3 {
    let spot = seat_spot(seat, viewer, n_seats);
    let out = outward_sign(&spot, seat, viewer);
    let x = spot.col_center + out * (spot.half_width - CARD_WIDTH * 0.5 - i as f32 * FAR_PILE_STEP);
    Vec3::new(x, 0.0, -FAR_PILE_Z)
}


// ── Pile positions ───────────────────────────────────────────────────────────

/// Bottom-card position of `seat`'s deck pile.
pub fn deck_position(seat: usize, table: Table) -> Vec3 {
    let (seat, viewer, n_seats) = table.place(seat);
    if let Some(f) = pod_frame(seat, viewer, n_seats) {
        return f.point(Vec3::new(-f.strip_x(), 0.0, DECK_Z));
    }
    if n_seats <= 2 {
        let sign = z_sign(seat, viewer);
        return Vec3::new(-sign * DECK_X, 0.0, sign * DECK_Z);
    }
    if in_far_pile_row(seat, viewer, n_seats) {
        return far_pile_slot(seat, viewer, n_seats, 0);
    }
    let spot = seat_spot(seat, viewer, n_seats);
    Vec3::new(pile_x(seat, viewer, &spot, CARD_WIDTH * 0.5), 0.0, spot.z_sign * DECK_Z)
}

/// Bottom-card position of `seat`'s graveyard pile.
pub fn graveyard_position(seat: usize, table: Table, spread: &Spread) -> Vec3 {
    let (seat, viewer, n_seats) = table.place(seat);
    if let Some(f) = pod_frame(seat, viewer, n_seats) {
        return f.point(Vec3::new(-f.strip_x(), 0.0, GRAVEYARD_Z));
    }
    if n_seats <= 2 {
        let sign = z_sign(seat, viewer);
        return Vec3::new(-sign * spread.mid_pile_x(seat), 0.0, sign * GRAVEYARD_Z);
    }
    if in_far_pile_row(seat, viewer, n_seats) {
        return far_pile_slot(seat, viewer, n_seats, 1);
    }
    let spot = seat_spot(seat, viewer, n_seats);
    Vec3::new(pile_x(seat, viewer, &spot, CARD_WIDTH * 0.5), 0.0, spot.z_sign * GRAVEYARD_Z)
}

/// Bottom-card position of the shared exile pile. Exile isn't owned by a
/// seat, so this takes no `seat` — one pile holds every exiled card and
/// clicking it opens the browser.
pub fn exile_position(table: Table, spread: &Spread) -> Vec3 {
    let n_seats = table.boards();
    if n_seats <= 2 {
        // Between the two creature rows, so clear of both.
        return Vec3::new(spread.mid_pile_x(0).max(spread.mid_pile_x(1)), 0.0, EXILE_Z);
    }
    if let Some(f) = pod_frame(0, 0, n_seats) {
        // The viewer's right strip, behind their command zone.
        return f.point(Vec3::new(f.strip_x(), 0.0, DECK_Z));
    }
    // 5-6 players share both edges: just past the table's right edge.
    Vec3::new(MULTI_HALF_X + CARD_WIDTH * 0.6, 0.0, EXILE_Z)
}

/// Where a seat's command zone lies: its first card, the direction the rest
/// follow in, how far along it the last card's centre may go, and whether a
/// later card goes under the one before it. A zone of two cards spans the
/// reach; a fuller one (schemes, conspiracies) shares it.
struct CommandLane {
    first: Transform,
    dir: Vec3,
    reach: f32,
    /// The lane runs toward the cards' tops, so a later card tucks under the
    /// one before and shows its name bar past that card's top edge. Running
    /// toward their bottoms, a later card lies on top instead and leaves the
    /// earlier name bars showing.
    later_under: bool,
}

fn command_lane(seat: usize, viewer: usize, n_seats: usize, spread: &Spread) -> CommandLane {
    if let Some(f) = pod_frame(seat, viewer, n_seats) {
        // The seat's right strip, level with its graveyard across the board,
        // running toward the table centre, where the strip is clear.
        return CommandLane {
            first: Transform::from_translation(f.point(Vec3::new(f.strip_x(), 0.0, GRAVEYARD_Z)))
                .with_rotation(face_rotation()),
            dir: f.rotation() * Vec3::NEG_Z,
            reach: COMMAND_STEP,
            later_under: f.yaw == 0.0,
        };
    }
    if n_seats <= 2 {
        // Level with the seat's graveyard across the board, running out
        // toward the seat's edge (the exile pile is on the other side).
        let sign = z_sign(seat, viewer);
        return CommandLane {
            first: Transform::from_xyz(sign * spread.mid_pile_x(seat), 0.0, sign * COMMAND_Z_1V1)
                .with_rotation(face_rotation()),
            dir: Vec3::Z * sign,
            reach: COMMAND_STEP,
            later_under: sign < 0.0,
        };
    }
    if in_far_pile_row(seat, viewer, n_seats) {
        // The pile row has the land row in front and the seat's hand beside,
        // so a second card goes back toward the seat's edge.
        let p = far_pile_slot(seat, viewer, n_seats, 2);
        return CommandLane {
            first: Transform::from_xyz(p.x, 0.0, p.z)
                .with_rotation(face_rotation())
                .with_scale(Vec3::splat(FAR_COMMAND_SCALE)),
            dir: Vec3::NEG_Z,
            reach: CARD_HEIGHT * FAR_COMMAND_SCALE * 0.4,
            later_under: true,
        };
    }
    // Several seats share this edge (5-6 players): the third slot of the
    // outer pile strip, past the deck toward the player (graveyard z 4.0 →
    // deck z 9.5 → command z 15.0). A second card steps back toward the
    // deck, as far as clears it — a quarter of its length.
    let spot = seat_spot(seat, viewer, n_seats);
    CommandLane {
        first: Transform::from_xyz(pile_x(seat, viewer, &spot, CARD_WIDTH * 0.5), 0.0, spot.z_sign * COMMAND_Z_MULTI)
            .with_rotation(face_rotation()),
        dir: Vec3::Z * -spot.z_sign,
        reach: COMMAND_Z_MULTI - DECK_Z - CARD_HEIGHT - 0.2,
        later_under: true,
    }
}

/// Transform for the `slot`th of the `count` cards in `seat`'s command zone.
/// The cards shingle along a lane from the zone's first slot
/// ([`command_lane`]): of two commanders (a Partner pair, a commander and its
/// Background) the second shows half its length past the first
/// ([`COMMAND_STEP`]), and a fuller zone shares the same reach, every card's
/// name bar showing.
pub fn command_zone_card_transform(
    seat: usize,
    table: Table,
    slot: usize,
    count: usize,
    spread: &Spread,
) -> Transform {
    let (seat, viewer, n_seats) = table.place(seat);
    let lane = command_lane(seat, viewer, n_seats, spread);
    let count = count.max(slot + 1);
    let pitch = if count > 1 { lane.reach / (count - 1) as f32 } else { 0.0 };
    let layer = if lane.later_under { count - 1 - slot } else { slot };
    let mut t = lane.first;
    t.translation += lane.dir * pitch * slot as f32 + Vec3::Y * CARD_THICKNESS * 2.0 * layer as f32;
    t
}

/// The card-local Y of the end of the `slot`th of `count` command-zone cards
/// that shows, for a label past it: its bottom edge, unless the card beside
/// it in the lane lies over that end — then its top.
pub fn command_zone_open_end(seat: usize, table: Table, slot: usize, count: usize) -> f32 {
    let (seat, viewer, n_seats) = table.place(seat);
    // Which way the lane runs doesn't depend on where it starts.
    let lane = command_lane(seat, viewer, n_seats, &Spread::default());
    let bottom_covered = if lane.later_under { slot > 0 } else { slot + 1 < count.max(slot + 1) };
    if bottom_covered { CARD_HEIGHT / 2.0 } else { -CARD_HEIGHT / 2.0 }
}

/// How a card in a pile lies (a deck, a graveyard, exile).
pub fn pile_rotation() -> Quat {
    face_rotation()
}

/// How far (in Z) to pull the hand anchor toward the table center from
/// the hand fan's resting line, so combat lunges and targeting arrows
/// land just in front of the fan rather than buried under the cards.
const HAND_ANCHOR_PULLBACK: f32 = 2.5;
/// 1v1 opponent hand: the first card's centre sits this far past the table's
/// pile line, and each further card steps this far again.
const OPP_HAND_INSET: f32 = CARD_WIDTH * 1.2;
const OPP_HAND_STEP: f32 = CARD_WIDTH * 0.18;

/// World anchor for `seat`'s on-table "presence" — the center of their
/// hand fan, pulled slightly toward the table center. Used as the 3-D
/// anchor that combat-lurch, attack-plan, and stack-spell arrows point
/// at (player *clicks* land on the 2-D HUD panel instead).
///
/// Pointing these at the hand — rather than a separate avatar disc —
/// ties "the player" to the cluster of cards already sitting at their
/// edge of the table: an attacker visibly lunges toward the defending
/// player's hand, and a removal spell's arrow sweeps to the same player
/// the 2-D panel click resolves to.
///
/// Y sits at table level; every current consumer overrides the height
/// (gizmo arrows raise it to ~0.2–0.3; the combat lurch keeps attackers
/// gliding flat at Y=0), so only X/Z are meaningful here.
pub fn player_hand_anchor(seat: usize, table: Table) -> Vec3 {
    let (seat, viewer, n_seats) = table.place(seat);
    if let Some(f) = pod_frame(seat, viewer, n_seats) {
        let z = if is_viewer(seat, viewer) { HAND_CENTER_Z } else { FAR_HAND_Z } - HAND_ANCHOR_PULLBACK;
        return f.point(Vec3::new(0.0, 0.01, z));
    }
    let spot = seat_spot(seat, viewer, n_seats);
    let z = if spot.z_sign > 0.0 {
        HAND_CENTER_Z - HAND_ANCHOR_PULLBACK
    } else {
        -FAR_HAND_Z + HAND_ANCHOR_PULLBACK
    };
    Vec3::new(spot.board_center, 0.01, z)
}

// ── Hand cards ───────────────────────────────────────────────────────────────

/// Hand-card transform for `seat`. Viewer's hand is face-up and fanned at the
/// front of the table; opponent hands are face-down and mirrored at the back.
///
/// `viewer_zoom` is a resolution-driven multiplier that enlarges the
/// viewer's hand on low-resolution displays so each card occupies a
/// roughly constant on-screen size. A zoom of 1.0 reproduces the
/// historical layout. The zoom scales: card mesh size, hand spacing,
/// fan Y drop, and a small pull toward the camera so the larger mesh
/// doesn't clip the table edge. Opponent hands ignore zoom — they're
/// face-down at the back of the table where size is fine.
pub fn hand_card_transform(
    seat: usize,
    table: Table,
    slot: usize,
    total: usize,
    viewer_zoom: f32,
) -> Transform {
    let (seat, viewer, n_seats) = table.place(seat);
    let center = (total as f32 - 1.0) / 2.0;
    let offset = slot as f32 - center;
    // Lower slot = closer to camera so left cards overlap right cards.
    let z_offset = if total > 0 {
        (total - 1).saturating_sub(slot) as f32
    } else {
        0.0
    };

    let spacing = hand_spacing(total);
    let spot = seat_spot(seat, viewer, n_seats);
    if is_viewer(seat, viewer) {
        let z = viewer_zoom;
        // Shift the whole fan to the viewer's board centre (0 in 1-/2-player
        // games, off to the front-left edge in a 3+ player pod).
        // A pod seat's frame places the fan under its own board (the
        // viewer's frame is unrotated, so this only moves it).
        let seat_origin = pod_frame(seat, viewer, n_seats)
            .map_or(Vec3::X * spot.board_center, |f| f.point(Vec3::ZERO));
        let x = offset * spacing * z + seat_origin.x;
        let arc = fan_arc(offset, spacing);
        let y = HAND_Y * z - arc.abs() * HAND_FAN_Y_DROP * z;
        // Pull the hand a fraction closer to the camera as it scales up
        // so the (now larger) cards don't poke up into the battlefield.
        let world_z = HAND_CENTER_Z + (z - 1.0) * 1.5 + z_offset * CARD_THICKNESS * 4.0 + seat_origin.z;
        let rot_z = -arc * HAND_FAN_ANGLE;
        Transform::from_xyz(x, y, world_z)
            .with_rotation(Quat::from_rotation_x(HAND_TILT_X) * Quat::from_rotation_z(rot_z))
            .with_scale(Vec3::splat(z))
    } else if n_seats <= 2 {
        // 1v1: the opponent's hand is a count, not information, so it sits
        // as a tight face-down spread beside their deck, outboard of the
        // pile strip, rather than as a full fan past their land row. The
        // window is short of height, not width: the fan cost the table
        // ~5 units of depth (and ran under the HUD's top band), where the
        // spread costs a few units of width the window has spare.
        // Across from their piles (the viewer-left / opponent-right
        // diagonal), where the viewer's own deck sits on the near edge: the
        // corner beyond the piles is under the HUD's game log. Someone
        // watching sees the near seat's hand this way too, mirrored.
        let x = spot.z_sign * (DECK_X + OPP_HAND_INSET + slot as f32 * OPP_HAND_STEP);
        let z = spot.z_sign * DECK_Z;
        Transform::from_xyz(x, slot as f32 * CARD_THICKNESS * 2.0, z)
            .with_rotation(face_rotation())
    } else if let Some(f) = pod_frame(seat, viewer, n_seats) {
        // An opponent's hand: a face-down stack in the seat's right strip,
        // each card a little further toward its owner so the count reads.
        let at = Vec3::new(f.strip_x(), slot as f32 * CARD_THICKNESS * 2.0, DECK_Z + slot as f32 * POD_HAND_STEP);
        Transform::from_translation(f.point(at)).with_rotation(face_rotation())
    } else if in_far_pile_row(seat, viewer, n_seats) {
        // A far seat's hand: a compact face-down spread in its pile row,
        // stepping inward from the slot after the command zone.
        let base = far_pile_slot(seat, viewer, n_seats, 3);
        let inward = -outward_sign(&spot, seat, viewer);
        Transform::from_xyz(
            base.x + inward * slot as f32 * OPP_HAND_STEP,
            slot as f32 * CARD_THICKNESS * 2.0,
            base.z,
        )
        .with_rotation(face_rotation())
    } else {
        // Opponent fans are informational (face-down backs), so compact
        // them to their own column: in a pod, neighbouring back-edge seats
        // are close enough that the full 7-card fan width bleeds into the
        // next player's hand. 1v1 keeps the historical spacing.
        let mut middle = spot.board_center;
        let mut room = 2.0 * spot.board_half;
        // On the viewer's own edge (five and six seats) it keeps to the half
        // of its board away from them: their hand is as wide as it was.
        let own = seat_spot(viewer, viewer, n_seats);
        if own.z_sign == spot.z_sign {
            room /= 2.0;
            middle += (spot.board_center - own.board_center).signum() * room / 2.0;
        }
        let spacing = if n_seats > 2 && total > 1 { spacing.min(room / (total as f32 - 1.0)) } else { spacing };
        let x = offset * spacing + middle;
        let arc = fan_arc(offset, spacing);
        // Extra lift so cards clear the table at the far camera angle.
        let y = HAND_Y + 3.0 - arc.abs() * HAND_FAN_Y_DROP;
        // Far edge fans away from the camera (−Z), the viewer's edge toward it
        // (+Z); cards stack toward their owner's side of the table either way.
        let base_z = spot.z_sign * FAR_HAND_Z;
        let z = base_z + spot.z_sign * (z_offset * CARD_THICKNESS * 4.0);
        let tilt = if spot.z_sign > 0.0 { HAND_TILT_X } else { -HAND_TILT_X };
        let rot_z = arc * HAND_FAN_ANGLE;
        Transform::from_xyz(x, y, z)
            .with_rotation(Quat::from_rotation_x(tilt) * Quat::from_rotation_z(PI + rot_z))
    }
}

// ── Battlefield cards ────────────────────────────────────────────────────────

/// The width a battlefield row may take: `half` while its groups fit at
/// [`GROW_SPACING`], out to `reach` once they don't (a 1v1 creature row,
/// whose band has width to spare; every other row has `reach == half`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct RowSpan {
    half: f32,
    reach: f32,
}

impl RowSpan {
    fn fixed(half: f32) -> Self {
        RowSpan { half, reach: half }
    }
}

/// The furthest a row's outermost card centre may sit from the board's
/// centre on a board of half-width `half`.
fn max_outer_center(half: f32) -> f32 {
    (half - CARD_WIDTH * 0.5 - 0.3).max(0.0)
}

/// The spacing a row that has outgrown its `half` keeps as it grows out to
/// its `reach`: a finger's width between cards, so each still reads as its
/// own card. It is about where a six-group 1v1 row already sits.
const GROW_SPACING: f32 = CARD_WIDTH * 1.3;

/// Per-group battlefield spacing for a row of `total` groups: as wide as
/// [`BF_CARD_SPACING`] allows inside `span.half`; past that, never tighter
/// than [`GROW_SPACING`] while the row can grow out to `span.reach`; past
/// that, as wide as fits the reach.
fn bf_spacing_col(total: usize, span: RowSpan) -> f32 {
    if total <= 1 {
        return BF_CARD_SPACING;
    }
    let fit = |half: f32| 2.0 * max_outer_center(half) / (total as f32 - 1.0);
    BF_CARD_SPACING.min(fit(span.half).max(GROW_SPACING.min(fit(span.reach))))
}

/// Below this per-group spacing the front row stops compressing and wraps
/// into a second row instead — tighter than this and cards read as a
/// single overlapped smear (a card is `CARD_WIDTH` = 3.0 wide).
const MIN_WRAP_SPACING: f32 = CARD_WIDTH * 1.15;
/// Innermost z a battlefield row centre may take: half a card off the table
/// centre, so the row's near edge stops exactly at z = 0.
///
/// Rows are mirrored per seat (`spot.z_sign`), so anything that crosses the
/// centre line lands in the *opponent's* half — and when both players wrap,
/// the two inner rows occupy the same volume. The old fixed
/// `ROW_WRAP_DZ = CARD_HEIGHT * 1.1` put the second row's centre at
/// z = −1.11 and its near edge at −3.21, more than three units into enemy
/// territory. Reported as boards overlapping "especially when both players
/// have a lot of creatures".
const BF_ROW_MIN_Z: f32 = CARD_HEIGHT * 0.5;

/// Z step between wrapped front rows, chosen so `rows` rows fit between
/// [`BF_CREATURE_Z`] and [`BF_ROW_MIN_Z`] — on the owner's side of the table,
/// and clear of the land row behind them.
///
/// The band is only about half a card deep, so wrapped rows *shingle* rather
/// than clear one another. That is the same trade the per-slot Y ramp already
/// makes for a compressed row (see [`BF_SLOT_Y_STEP`]): a strictly-ordered
/// overlap reads far better than two boards fighting for the same space.
fn row_wrap_dz(rows: usize) -> f32 {
    if rows <= 1 {
        return 0.0;
    }
    (BF_CREATURE_Z - BF_ROW_MIN_Z).max(0.0) / (rows as f32 - 1.0)
}
/// Wrapped rows are capped at two; past that the rows compress again —
/// a third row would cross into the opposite edge's territory.
const MAX_WRAP_ROWS: usize = 2;

/// `(rows, per_row)` for a front row of `total` groups in a column of
/// usable half-width `half`: one row while every group keeps at least
/// [`MIN_WRAP_SPACING`], then balanced rows up to [`MAX_WRAP_ROWS`].
fn front_row_shape(total: usize, half: f32) -> (usize, usize) {
    if total <= 1 {
        return (1, total.max(1));
    }
    let cap = ((2.0 * max_outer_center(half) / MIN_WRAP_SPACING).floor() as usize + 1).max(1);
    if total <= cap {
        (1, total)
    } else {
        let rows = total.div_ceil(cap).min(MAX_WRAP_ROWS);
        (rows, total.div_ceil(rows))
    }
}

/// A duel creature row's width.
const DUEL_CREATURES: RowSpan = RowSpan { half: BACK_HALF_1V1, reach: FRONT_REACH_1V1 };

/// The width the seat's creature (`back_row` false) or land row may take.
fn row_span(spot: &SeatSpot, n_seats: usize, back_row: bool) -> RowSpan {
    match (n_seats <= 2, back_row) {
        (true, false) => DUEL_CREATURES,
        (true, true) => RowSpan { half: BACK_HALF_1V1, reach: LAND_REACH_1V1 },
        (false, _) => RowSpan::fixed(spot.board_half),
    }
}

/// The outermost card centre of a row of `total` groups, from the board's
/// centre (its fullest line, when it wraps).
fn row_outer_center(total: usize, span: RowSpan) -> f32 {
    if total <= 1 {
        return 0.0;
    }
    let (_, per_row) = front_row_shape(total, span.reach);
    (per_row as f32 - 1.0) * 0.5 * bf_spacing_col(per_row, span)
}

/// How many groups each seat's duel creature row holds. It decides how far a
/// crowded row grows ([`row_span`]), and so where the graveyard, command
/// zone and exile beside the rows sit ([`Self::mid_pile_x`]); the camera
/// fits the table that makes. Outside a duel rows never grow, and it is the
/// default — as it is for a duel whose rows keep the land row's width.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Spread {
    creatures: [usize; 2],
}

impl Spread {
    /// The spread of a table's board.
    pub fn of(battlefield: &[crabomination::net::PermanentView], table: Table) -> Self {
        let mut creatures = [0; 2];
        if table.boards() <= 2 {
            for seat in table.seated() {
                if let Some(groups) = creatures.get_mut(table.place(seat).0) {
                    *groups = creature_group_count(battlefield, seat);
                }
            }
        }
        Spread { creatures }.settled()
    }

    /// Both seats' creature rows holding `groups` groups.
    #[cfg(test)]
    pub fn uniform(groups: usize) -> Self {
        Spread { creatures: [groups; 2] }.settled()
    }

    /// Groups in `seat`'s creature row, where a row of fewer than it takes
    /// no more room than one of none (so boards that keep the land row's
    /// width all compare equal).
    pub fn creatures(&self, seat: usize) -> usize {
        self.creatures.get(seat).copied().unwrap_or(0)
    }

    /// Rows within the land row's width all spread alike: count them as
    /// empty, so the camera refits only once a row grows.
    fn settled(mut self) -> Self {
        for groups in &mut self.creatures {
            if row_outer_center(*groups, DUEL_CREATURES) <= max_outer_center(BACK_HALF_1V1) + 1e-4 {
                *groups = 0;
            }
        }
        self
    }

    /// |x| of the piles beside `seat`'s duel creature row: as far past its
    /// outer card as they sit from a row of the land row's width.
    fn mid_pile_x(&self, seat: usize) -> f32 {
        let edge = row_outer_center(self.creatures(seat), DUEL_CREATURES);
        (edge + MID_PILE_X - max_outer_center(BACK_HALF_1V1)).max(MID_PILE_X)
    }
}

/// Battlefield-card transform for `seat`. Back row holds lands and support
/// permanents; the front row holds creatures and *wraps* into a second row
/// toward the table centre instead of compressing into an unreadable smear.
/// Each seat's rows sit on their table edge, centred on their column and
/// clamped to it so neighbouring boards don't overlap.
pub fn bf_card_transform(
    seat: usize,
    table: Table,
    slot: usize,
    total: usize,
    back_row: bool,
    tapped: bool,
) -> Transform {
    let (seat, viewer, n_seats) = table.place(seat);
    let tap = |rot: Quat| if tapped { Quat::from_rotation_y(-FRAC_PI_2) * rot } else { rot };
    if let Some(f) = pod_frame(seat, viewer, n_seats) {
        let (x, z) = row_position(slot, total, back_row, RowSpan::fixed(f.half), f.offset);
        // Left to right for every seat, so where a row is crowded each card
        // lies over the end of the one before, not over its name.
        let x = if is_far(seat, viewer, n_seats) { -x } else { x };
        let at = f.point(Vec3::new(x, BF_Y + slot as f32 * BF_SLOT_Y_STEP, z));
        return Transform::from_translation(at).with_rotation(tap(face_rotation()));
    }
    let spot = seat_spot(seat, viewer, n_seats);
    let span = row_span(&spot, n_seats, back_row);
    let x_base = if n_seats <= 2 {
        opp_x_offset(seat, viewer, n_seats)
    } else {
        spot.board_center
    };
    let (x, row_z) = row_position(slot, total, back_row, span, 0.0);
    let z = spot.z_sign * row_z;
    Transform::from_xyz(x_base + x, BF_Y + slot as f32 * BF_SLOT_Y_STEP, z)
        .with_rotation(tap(face_rotation()))
}

/// Seat-local `(x, z)` of slot `slot` of a row of `total` groups on a board
/// `span` wide: X from the board's centre, Z out from the table centre
/// toward the seat. A row wraps once it can't fit its reach at
/// [`MIN_WRAP_SPACING`]. `inward_room` is how much further than
/// [`BF_ROW_MIN_Z`] a wrapped creature row may reach toward the centre line
/// (a pod's edge gap), up to a whole card's depth per row.
fn row_position(slot: usize, total: usize, back_row: bool, span: RowSpan, inward_room: f32) -> (f32, f32) {
    let (rows, per_row) = front_row_shape(total, span.reach);
    let row = (slot / per_row.max(1)).min(rows - 1);
    let col = slot - row * per_row;
    // The last row takes the remainder; earlier rows are full.
    let row_count = if row + 1 == rows { total - row * per_row } else { per_row };
    let offset = col as f32 - (row_count as f32 - 1.0) / 2.0;
    let x = offset * bf_spacing_col(row_count, span);
    if back_row {
        // The back row used to compress without limit: eight land groups in
        // 1v1 already sat 2.91 apart against a 3.0-wide card, and twenty sat
        // 1.07 apart — an unreadable smear. It wraps on the same
        // `MIN_WRAP_SPACING` rule as the front row, stepping *outward* (away
        // from the table centre) so it never reaches into the creature band.
        (x, BF_LAND_Z + row as f32 * row_wrap_dz(rows))
    } else {
        let dz = if rows <= 1 {
            0.0
        } else {
            ((BF_CREATURE_Z - BF_ROW_MIN_Z + inward_room) / (rows as f32 - 1.0))
                .min(CARD_HEIGHT + 0.3)
        };
        (x, BF_CREATURE_Z - row as f32 * dz)
    }
}

/// True if this permanent lays out in the back row (lands + support).
/// The front row holds the permanents that fight or get fought over —
/// creatures *and planeswalkers* — while mana rocks, enchantments, and
/// other noncreature permanents sit alongside the lands, matching how
/// players physically arrange busy commander boards.
///
/// A planeswalker parked in the land row read as a land: it sat behind
/// the creatures, away from the combat line it is attacked across, and it
/// inflated the land row's group count (which is what compresses that row
/// into an overlapping smear). Planeswalkers are permanents you point
/// attackers and burn at, so they belong on the front line.
pub fn in_back_row(c: &crabomination::net::PermanentView) -> bool {
    c.is_land() || !(c.is_creature() || c.is_planeswalker())
}

/// Returns `(group_slot, index_in_group, total_groups)` for a back-row
/// permanent. Lands come first, grouped by name (identical basics stack);
/// support permanents (nonland noncreature) follow — token piles group by
/// visual identity (same key as the creature row, so the ×N badge anchors
/// correctly), nontokens each get their own group. Seat-agnostic.
pub fn back_row_group_info_from_view(
    battlefield: &[crabomination::net::PermanentView],
    controller: usize,
    card_id: CardId,
) -> Option<(usize, usize, usize)> {
    let backs: Vec<_> = battlefield
        .iter()
        .filter(|c| c.controller == controller && in_back_row(c))
        .collect();
    backs.iter().find(|c| c.id == card_id)?;

    // Land name groups, sorted for a stable order.
    let mut land_names: Vec<&str> =
        backs.iter().filter(|c| c.is_land()).map(|c| c.name.as_str()).collect();
    land_names.sort_unstable();
    land_names.dedup();

    // Support groups in first-appearance order after the lands.
    #[derive(PartialEq)]
    enum Key<'a> {
        Token { name: &'a str, power: i32, toughness: i32, tapped: bool },
        Single(CardId),
    }
    fn support_key<'a>(c: &'a crabomination::net::PermanentView) -> Key<'a> {
        if c.is_token {
            Key::Token { name: c.name.as_str(), power: c.power, toughness: c.toughness, tapped: c.tapped }
        } else {
            Key::Single(c.id)
        }
    }
    let mut support_groups: Vec<(Key<'_>, usize)> = Vec::new();
    let mut found: Option<(usize, usize)> = None;
    for c in backs.iter().filter(|c| !c.is_land()) {
        let k = support_key(c);
        let gi = match support_groups.iter().position(|(gk, _)| *gk == k) {
            Some(i) => {
                support_groups[i].1 += 1;
                i
            }
            None => {
                support_groups.push((k, 1));
                support_groups.len() - 1
            }
        };
        if c.id == card_id {
            found = Some((land_names.len() + gi, support_groups[gi].1 - 1));
        }
    }
    let total_groups = land_names.len() + support_groups.len();
    if let Some((slot, index)) = found {
        return Some((slot, index, total_groups));
    }

    // The card is a land: name-group lookup.
    let target = backs.iter().find(|c| c.id == card_id)?;
    let group_slot = land_names.iter().position(|&n| n == target.name.as_str())?;
    let index_in_group = backs
        .iter()
        .filter(|c| c.is_land() && c.name == target.name)
        .position(|c| c.id == card_id)?;
    Some((group_slot, index_in_group, total_groups))
}

/// Grouping for the front (creature) row: identical tokens (same name,
/// computed P/T, and tapped state) collapse into one cascaded pile; every
/// nontoken permanent is its own group. Returns `(group_slot,
/// index_in_group, total_groups)` for `card_id`, in first-appearance order
/// — the same shape `back_row_group_info_from_view` returns for the back
/// row. Lands and noncreature, nonplaneswalker permanents live in the back
/// row (see [`in_back_row`]).
pub fn creature_group_info_from_view(
    battlefield: &[crabomination::net::PermanentView],
    controller: usize,
    card_id: CardId,
) -> Option<(usize, usize, usize)> {
    let mut groups: Vec<(PileKey<'_>, usize)> = Vec::new();
    let mut found: Option<(usize, usize)> = None;
    for c in battlefield.iter().filter(|c| c.controller == controller && !in_back_row(c)) {
        let k = PileKey::of(c);
        let gi = match groups.iter().position(|(gk, _)| *gk == k) {
            Some(i) => {
                groups[i].1 += 1;
                i
            }
            None => {
                groups.push((k, 1));
                groups.len() - 1
            }
        };
        if c.id == card_id {
            found = Some((gi, groups[gi].1 - 1));
        }
    }
    found.map(|(slot, index)| (slot, index, groups.len()))
}

/// A front-row group: tokens group by visual identity, nontokens by id (so
/// two Grizzly Bears cards still sit apart — only tokens pile up).
#[derive(PartialEq)]
enum PileKey<'a> {
    Token { name: &'a str, power: i32, toughness: i32, tapped: bool },
    Single(CardId),
}

impl<'a> PileKey<'a> {
    fn of(c: &'a crabomination::net::PermanentView) -> Self {
        if c.is_token {
            PileKey::Token { name: c.name.as_str(), power: c.power, toughness: c.toughness, tapped: c.tapped }
        } else {
            PileKey::Single(c.id)
        }
    }
}

/// How many groups `controller`'s creature row holds.
fn creature_group_count(battlefield: &[crabomination::net::PermanentView], controller: usize) -> usize {
    let mut keys: Vec<PileKey<'_>> = Vec::new();
    for c in battlefield.iter().filter(|c| c.controller == controller && !in_back_row(c)) {
        let k = PileKey::of(c);
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    keys.len()
}

/// World transform for a creature-row permanent: identical tokens cascade
/// into one pile (same stagger as the land stacks, so the board reads
/// consistently), nontokens get their own slot exactly as before.
pub fn creature_card_transform(
    battlefield: &[crabomination::net::PermanentView],
    controller: usize,
    table: Table,
    card_id: CardId,
    tapped: bool,
) -> Option<Transform> {
    let (group_slot, index, total_groups) =
        creature_group_info_from_view(battlefield, controller, card_id)?;
    let base =
        bf_card_transform(controller, table, group_slot, total_groups, false, tapped);
    // Only tokens share a front-row group.
    let key = PileKey::of(battlefield.iter().find(|c| c.id == card_id)?);
    let size = battlefield
        .iter()
        .filter(|c| c.controller == controller && !in_back_row(c) && PileKey::of(c) == key)
        .count();
    let stagger = stack_stagger(index, size, true, table.is_far(controller));
    Some(Transform {
        translation: base.translation + stagger,
        rotation: base.rotation,
        scale: base.scale,
    })
}

/// Table-level outline of a seat's board area — `(min, max)` corners at
/// y = 0, spanning the column width and both battlefield rows plus a small
/// margin, and a duel creature row as far as `spread` has grown it. Used by
/// the active-seat glow and the printed mat.
pub fn seat_board_outline(seat: usize, table: Table, spread: &Spread) -> (Vec3, Vec3) {
    let (seat, viewer, n_seats) = table.place(seat);
    if let Some(f) = pod_frame(seat, viewer, n_seats) {
        let half = f.half + 0.8;
        // A wrapped creature row may use the edge gap, up to the centre line.
        let near = BF_ROW_MIN_Z - CARD_HEIGHT * 0.5 - f.offset;
        let far = BF_LAND_Z + CARD_HEIGHT * 0.5 + 0.4;
        let a = f.point(Vec3::new(-half, 0.0, near));
        let b = f.point(Vec3::new(half, 0.0, far));
        return (a.min(b), a.max(b));
    }
    let spot = seat_spot(seat, viewer, n_seats);
    // The land row's width, or a grown duel creature row's.
    let grown = row_outer_center(spread.creatures(seat), DUEL_CREATURES) + CARD_WIDTH * 0.5 + 0.3;
    let half = row_span(&spot, n_seats, true).half.max(grown) + 0.8;
    let x_base = if n_seats <= 2 {
        opp_x_offset(seat, viewer, n_seats)
    } else {
        spot.board_center
    };
    // From the innermost a wrapped front row may reach out to the far side
    // of the land row. `BF_ROW_MIN_Z` is that inner bound by construction, so
    // the outline now stops at the table centre instead of reaching across it.
    let z_near = spot.z_sign * (BF_ROW_MIN_Z - CARD_HEIGHT * 0.5);
    let z_far = spot.z_sign * (BF_LAND_Z + CARD_HEIGHT * 0.5 + 0.4);
    (
        Vec3::new(x_base - half, 0.0, z_near.min(z_far)),
        Vec3::new(x_base + half, 0.0, z_near.max(z_far)),
    )
}

// ── Seat regions (table tint) ────────────────────────────────────────────────

/// How far a seat region runs out from the table centre: past everything the
/// camera frames, to the ground plane's edge (`main::setup`, 90 × 90).
const REGION_REACH: f32 = 45.0;
/// Plain table left between two seats' regions, so the boundary reads.
pub const REGION_SEAM: f32 = 0.4;

/// The part of the table (XZ) that belongs to `seat`: its half in 1v1, its
/// quadrant in a 4-player pod (half the far edge each at 3 players; the near
/// edge is the viewer's), its column in 5-6. Regions run from the table's
/// centre lines out past the frame and stop [`REGION_SEAM`]/2 short of each
/// other. `systems::table_tint` shades each in its seat colour.
pub fn seat_region(seat: usize, table: Table) -> Rect {
    let (seat, viewer, n_seats) = table.place(seat);
    let r = REGION_REACH;
    let s = REGION_SEAM * 0.5;
    // X span for a seat sitting left (−1), centre (0) or right (+1).
    let lateral = |side: f32| -> (f32, f32) {
        if side < 0.0 {
            (-r, -s)
        } else if side > 0.0 {
            (s, r)
        } else {
            (-r, r)
        }
    };
    let (x0, x1, near) = if let Some(f) = pod_frame(seat, viewer, n_seats) {
        let side = if f.shift.x.abs() < 0.1 { 0.0 } else { f.shift.x.signum() };
        let (x0, x1) = lateral(side);
        (x0, x1, f.yaw.abs() < 1.0)
    } else if n_seats <= 2 {
        (-r, r, seat == near_seat(viewer))
    } else {
        // Columns along each edge; the outermost reach the table's side.
        let spot = seat_spot(seat, viewer, n_seats);
        let (_, col, cols) = seat_slot(seat, viewer, n_seats);
        let col_w = 2.0 * MULTI_HALF_X / cols.max(1) as f32;
        let x0 = if col == 0 { -r } else { spot.col_center - col_w * 0.5 + s };
        let x1 = if col + 1 == cols { r } else { spot.col_center + col_w * 0.5 - s };
        (x0, x1, spot.z_sign > 0.0)
    };
    let (z0, z1) = if near { (s, r) } else { (-r, -s) };
    Rect::new(x0, z0, x1, z1)
}

// ── Stack cards ──────────────────────────────────────────────────────────────

/// World transform for a back-row card (lands and support permanents),
/// with stacking offsets for identical lands and token piles, turned if
/// `tapped`.
pub fn back_row_card_transform(
    battlefield: &[crabomination::net::PermanentView],
    controller: usize,
    table: Table,
    card_id: CardId,
    tapped: bool,
) -> Option<Transform> {
    let (group_slot, index, total_groups) =
        back_row_group_info_from_view(battlefield, controller, card_id)?;
    let base = bf_card_transform(controller, table, group_slot, total_groups, true, tapped);
    // A stack fans out toward the back of the row (its controller's edge of
    // the table) so each land's name strip stays visible; a token pile
    // (Treasures, Clues) fans a few steps and piles up.
    let card = battlefield.iter().find(|c| c.id == card_id)?;
    let token = card.is_token && !card.is_land();
    // Lands stack by name, tokens by what they look like, the rest not at all.
    let size = battlefield
        .iter()
        .filter(|c| c.controller == controller && in_back_row(c) && c.is_land() == card.is_land())
        .filter(|c| if card.is_land() { c.name == card.name } else { PileKey::of(c) == PileKey::of(card) })
        .count();
    let stagger = stack_stagger(index, size, token, table.is_far(controller));
    Some(Transform {
        translation: base.translation + stagger,
        rotation: base.rotation,
        scale: base.scale,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A spectator sees the table from the first seat's side, at every size.
    /// Matching no seat, a watched duel had both boards on the far edge.
    /// A player who is out leaves their place to the others: four boards become
    /// three, then the two of a duel, whoever looks on, and in the same order
    /// round the table.
    #[test]
    fn a_player_who_is_out_makes_room() {
        let mut state = crabomination::game::multi_player_game(4);
        let seen = |state: &crabomination::game::GameState, by: usize| {
            Table::of(&crabomination::server::view::project(state, by))
        };
        let near = |table: Table, seat: usize| deck_position(seat, table).z > 0.0;
        assert_eq!(seen(&state, 1), Table::new(1, 4));
        state.players[2].life = 0;
        state.check_state_based_actions();
        for by in [0, 1, 3] {
            let table = seen(&state, by);
            assert_eq!((table.boards(), table.has(2)), (3, false));
            let order: Vec<usize> = (by..by + 4).map(|s| s % 4).filter(|s| *s != 2).collect();
            for (place, seat) in order.into_iter().enumerate() {
                assert_eq!(table.in_layout(seat), place);
                assert_eq!(deck_position(seat, table), deck_position(place, Table::new(0, 3)), "seat {seat} seen by {by}");
            }
        }
        // Whoever is out sees the rest as a watcher does: nobody's hand is theirs.
        let out = seen(&state, 2);
        assert!(out.watched() && !seen(&state, 0).watched());
        assert!(near(out, 3) && !near(out, 0) && !near(out, 1), "the next in turn is on their side now");
        assert_eq!(hand_card_transform(3, out, 0, 7, 1.0), hand_card_transform(0, Table::new(crabomination::net::SPECTATOR_SEAT, 3), 0, 7, 1.0));

        state.players[0].life = 0;
        state.check_state_based_actions();
        let duel = seen(&state, 3);
        assert_eq!(duel.boards(), 2);
        assert_eq!(bf_card_transform(1, duel, 0, 1, false, false), bf_card_transform(1, Table::new(0, 2), 0, 1, false, false));
        // A duel's rows spread with what is on them, whatever the seats' numbers.
        let theirs: Vec<_> = (0..9).map(|i| creature(i, 1)).collect();
        assert_eq!([0, 1].map(|place| Spread::of(&theirs, duel).creatures(place)), [0, 9]);

        // The last to go keeps their board: the end screen is over it.
        state.players[1].life = 0;
        state.check_state_based_actions();
        assert!(state.game_over.is_some());
        assert_eq!(seen(&state, 3), duel);
        // A duel never changes.
        let mut state = crabomination::game::multi_player_game(2);
        state.players[1].life = 0;
        state.check_state_based_actions();
        assert_eq!(seen(&state, 0), Table::new(0, 2));
    }

    #[test]
    fn a_spectator_sits_behind_the_first_seat() {
        let watching = crabomination::net::SPECTATOR_SEAT;
        for n in 2..=6 {
            for seat in 0..n {
                assert_eq!(seat_spot(seat, watching, n), seat_spot(seat, 0, n), "seat {seat} of {n}");
                assert_eq!(pod_frame(seat, watching, n), pod_frame(seat, 0, n), "seat {seat} of {n}");
                let spread = Spread::default();
                assert_eq!(seat_board_outline(seat, Table::new(watching, n), &spread), seat_board_outline(seat, Table::new(0, n), &spread));
            }
        }
        assert!(deck_position(0, Table::new(watching, 2)).z > 0.0 && deck_position(1, Table::new(watching, 2)).z < 0.0);
    }

    #[test]
    fn a_token_pile_fans_a_few_steps_and_piles_up() {
        let near = |index, token| stack_stagger(index, 10, token, false);
        let (land, token) = (near(9, false), near(9, true));
        // Ten lands fan all the way; ten tokens only as far as the fourth...
        assert_eq!(land.z, 9.0 * LAND_STACK_OFFSET_Z);
        assert_eq!(token, Vec3::new(3.0 * LAND_STACK_OFFSET_X, token.y, 3.0 * LAND_STACK_OFFSET_Z));
        assert_eq!(token.x, near(4, true).x);
        // ...and still stand in order, the top card highest.
        assert!(token.y > near(8, true).y && token.y == land.y);
    }

    /// A combo's thousand copies stand no taller than a library.
    #[test]
    fn a_pile_of_very_many_stays_low() {
        let top = |size: usize| stack_stagger(size - 1, size, true, false).y;
        assert!(top(20) > top(10) && top(1_000) <= super::super::components::MAX_PILE_HEIGHT, "{}", top(1_000));
        assert!(stack_stagger(500, 1_000, true, false).y < stack_stagger(501, 1_000, true, false).y);
    }

    /// Across the table a stack runs the other way, out to that seat's edge,
    /// and still shows each card's name over the one on top of it.
    #[test]
    fn a_far_stack_fans_toward_its_own_edge() {
        for token in [false, true] {
            let far = |index| stack_stagger(index, 5, token, true);
            let near = |index| stack_stagger(index, 5, token, false);
            assert_eq!((far(4).x, far(4).z), (0.0, 0.0), "the top card is in the slot");
            assert_eq!((far(0).x, far(0).z), (-near(4).x, -near(4).z));
            for (under, over) in (0..5).zip(1..5) {
                assert!(far(over).y > far(under).y && far(over).z >= far(under).z, "{under} {over} {token}");
            }
        }
        // A real board: two far Islands, the later one lower and on top.
        let island = |id| {
            let mut c = crate::systems::counter_tooltip::tests::make_permanent_view(0, 0);
            (c.id, c.name, c.controller) = (CardId(id), "Island".into(), 1);
            c.card_types = vec![crabomination::card::CardType::Land];
            c
        };
        let board = [island(1), island(2)];
        for n in [2, 4] {
            let at = |id| back_row_card_transform(&board, 1, Table::new(0, n), CardId(id), false).unwrap();
            assert!(at(2).translation.z > at(1).translation.z && at(2).translation.y > at(1).translation.y, "{n}");
            // Right side up, like the viewer's own.
            let own = bf_card_transform(0, Table::new(0, n), 0, 1, true, false);
            assert!((at(1).rotation.dot(own.rotation).abs() - 1.0).abs() < 1e-5, "{n}");
        }
    }

    /// Every seat's row runs left to right, so where cards overlap each lies
    /// over the end of the one before.
    #[test]
    fn every_row_runs_left_to_right() {
        for n in [2, 3, 4, 6] {
            for seat in 0..n {
                let x = |slot| bf_card_transform(seat, Table::new(0, n), slot, 2, true, false).translation.x;
                assert!(x(0) < x(1), "seat {seat} of {n}");
            }
        }
    }

    /// A duel seats the viewer front-centre and the opponent back-centre,
    /// each seat's deck in its corner beside its land row and its graveyard
    /// and command zone beside its creature row — where they always were
    /// while the rows keep the land row's width. A crowded creature row moves
    /// the piles beside it out, clear of its end card, and the other seat's
    /// piles stay put; the shared exile clears both rows.
    #[test]
    fn a_crowded_duel_row_moves_the_piles_beside_it() {
        let none = Spread::default();
        assert_eq!(seat_spot(0, 0, 2).z_sign, 1.0);
        assert_eq!(seat_spot(1, 0, 2).z_sign, -1.0);
        assert_eq!(deck_position(0, Table::new(0, 2)), Vec3::new(-DECK_X, 0.0, DECK_Z));
        assert_eq!(deck_position(1, Table::new(0, 2)), Vec3::new(DECK_X, 0.0, -DECK_Z));
        assert_eq!(graveyard_position(0, Table::new(0, 2), &none), Vec3::new(-MID_PILE_X, 0.0, GRAVEYARD_Z));
        assert_eq!(graveyard_position(1, Table::new(0, 2), &none), Vec3::new(MID_PILE_X, 0.0, -GRAVEYARD_Z));
        assert_eq!(exile_position(Table::new(0, 2), &none), Vec3::new(MID_PILE_X, 0.0, EXILE_Z));
        // Up to six groups nothing moves.
        assert_eq!(Spread::uniform(6), none);
        for groups in 7..=14 {
            let mut battlefield = Vec::new();
            for i in 0..groups {
                battlefield.push(creature(i as u32, 0));
            }
            let spread = Spread::of(&battlefield, Table::new(0, 2));
            let end = (0..groups)
                .map(|s| bf_card_transform(0, Table::new(0, 2), s, groups, false, false).translation.x.abs())
                .fold(0.0, f32::max);
            let viewer_piles = [
                graveyard_position(0, Table::new(0, 2), &spread),
                exile_position(Table::new(0, 2), &spread),
                command_zone_card_transform(0, Table::new(0, 2), 0, 2, &spread).translation,
                command_zone_card_transform(0, Table::new(0, 2), 1, 2, &spread).translation,
            ];
            for pile in viewer_piles {
                assert!(pile.x.abs() - CARD_WIDTH * 0.5 >= end + CARD_WIDTH * 0.5 + 0.3 - 1e-4, "{groups} groups: {pile} on a row ending at {end}");
            }
            assert_eq!(graveyard_position(1, Table::new(0, 2), &spread), graveyard_position(1, Table::new(0, 2), &none), "{groups}: the far seat's graveyard stayed");
            assert_eq!(deck_position(0, Table::new(0, 2)), Vec3::new(-DECK_X, 0.0, DECK_Z), "the decks never move");
        }
    }

    /// A creature permanent `id` of `owner`'s, for a board.
    fn creature(id: u32, owner: usize) -> crabomination::net::PermanentView {
        let g = {
            let mut g = crabomination::game::two_player_game();
            g.add_card_to_battlefield(owner, crabomination::catalog::grizzly_bears());
            g
        };
        let mut p = crabomination::server::view::project(&g, 0).battlefield.remove(0);
        p.id = CardId(id);
        p
    }

    /// A stolen creature (owner 1, controller 0) sits in its controller's
    /// row: seat 0's creature row holds it, seat 1's doesn't (audit
    /// 2026-11-23: rows were laid out by owner).
    #[test]
    fn a_stolen_creature_sits_in_its_controllers_row() {
        let mine = creature(1, 0);
        let mut stolen = creature(2, 1);
        stolen.controller = 0;
        let board = vec![mine, stolen];
        assert_eq!(creature_group_info_from_view(&board, 0, CardId(2)), Some((1, 0, 2)));
        assert_eq!(creature_group_info_from_view(&board, 1, CardId(2)), None);
        assert_eq!(creature_group_count(&board, 1), 0);
    }

    /// A 1v1 creature row lays out as it always has while its groups fit
    /// the land row's width; a crowded one grows out into the creature
    /// band, a readable gap between cards, instead of wrapping at seven —
    /// and wraps only once it can't fit its reach.
    #[test]
    fn a_crowded_duel_creature_row_grows_out_before_it_wraps() {
        let xs = |total: usize| -> Vec<f32> {
            (0..total).map(|s| bf_card_transform(0, Table::new(0, 2), s, total, false, false).translation.x).collect()
        };
        let zs = |total: usize| -> Vec<f32> {
            (0..total).map(|s| bf_card_transform(0, Table::new(0, 2), s, total, false, false).translation.z).collect()
        };
        // Six groups: the land row's width, unchanged.
        let six = xs(6);
        assert!((six[1] - six[0] - 2.0 * max_outer_center(BACK_HALF_1V1) / 5.0).abs() < 1e-4, "{six:?}");
        for total in 7..=10 {
            assert!(zs(total).iter().all(|z| (z - BF_CREATURE_Z).abs() < 1e-4), "{total} groups stay one row");
            let x = xs(total);
            let gap = x[1] - x[0];
            assert!(gap >= MIN_WRAP_SPACING - 1e-4, "{total} groups: {gap:.2} apart");
            assert!(x[total - 1] <= max_outer_center(FRONT_REACH_1V1) + 1e-4, "{total} groups: past the reach");
            assert!(x[total - 1] > max_outer_center(BACK_HALF_1V1), "{total} groups grow out past the land row");
        }
        assert!((xs(7)[1] - xs(7)[0] - GROW_SPACING).abs() < 1e-4, "seven keep the growing gap");
        let mut rows = zs(11);
        rows.sort_by(f32::total_cmp);
        rows.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
        assert_eq!(rows.len(), 2, "eleven wrap");
        // The land row stretches only to hold a typical board's seven
        // groups in one line: its corners hold the piles.
        let lands: Vec<f32> = (0..7).map(|s| bf_card_transform(0, Table::new(0, 2), s, 7, true, false).translation.x).collect();
        assert!(lands[6] <= max_outer_center(LAND_REACH_1V1) + 1e-4, "{lands:?}");
        let rows = |total: usize| {
            let mut z: Vec<f32> = (0..total).map(|s| bf_card_transform(0, Table::new(0, 2), s, total, true, false).translation.z).collect();
            z.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
            z.len()
        };
        assert_eq!((rows(7), rows(8)), (1, 2), "seven land groups stay one row, eight wrap");
    }

    #[test]
    fn four_player_pod_sits_two_to_an_edge() {
        // Clockwise from the viewer at front-left: far-left, far-right,
        // front-right — for every viewer, since seating is viewer-relative.
        for viewer in 0..4 {
            let at = |k: usize| {
                let f = pod_frame((viewer + k) % 4, viewer, 4).unwrap();
                (f.yaw.abs() > 1.0, f.shift.x.signum())
            };
            assert_eq!(at(0), (false, -1.0), "the viewer is front-left");
            assert_eq!(at(1), (true, -1.0), "the next seat is across on the left");
            assert_eq!(at(2), (true, 1.0), "then across on the right");
            assert_eq!(at(3), (false, 1.0), "then beside the viewer on the right");
        }
    }

    /// Watching a match, the "viewer" is a seat nobody has.
    #[test]
    fn a_spectator_sees_every_seat_in_its_own_place() {
        let watching = crabomination::net::SPECTATOR_SEAT;
        for n in 2..=6 {
            let mut places: Vec<_> = (0..n).map(|seat| clockwise_from(watching, seat, n)).collect();
            places.sort_unstable();
            assert_eq!(places, (0..n).collect::<Vec<_>>());
            let _ = (seat_spot(watching, watching, n), player_hand_anchor(watching, Table::new(watching, n)), pod_frame(watching, watching, n));
        }
    }

    /// A stolen creature stayed in its owner's row, among the ones it was now
    /// fighting.
    #[test]
    fn a_stolen_creature_joins_its_controllers_row() {
        let mut board = vec![creature(1, 0), creature(2, 1), creature(3, 1)];
        let row = |board: &[_], seat, id| creature_group_info_from_view(board, seat, CardId(id));
        assert_eq!(row(&board, 1, 2), Some((0, 0, 2)));
        board[1].controller = 0;
        assert_eq!(board[1].owner, 1);
        assert_eq!(row(&board, 0, 2), Some((1, 0, 2)));
        assert_eq!(row(&board, 1, 2), None);
        assert_eq!(row(&board, 1, 3), Some((0, 0, 1)));
    }

    /// Watching a duel, both boards were on the far edge, one on top of the
    /// other. The table is laid out as seat 0 sees it, but for the hand,
    /// which is face down beside its owner's cards like the other one.
    #[test]
    fn a_spectator_sees_the_table_from_the_first_seat() {
        let watching = crabomination::net::SPECTATOR_SEAT;
        let spread = Spread::default();
        for n in 2..=6 {
            for seat in 0..n {
                let at = |viewer| {
                    (
                        bf_card_transform(seat, Table::new(viewer, n), 1, 3, false, false),
                        deck_position(seat, Table::new(viewer, n)),
                        graveyard_position(seat, Table::new(viewer, n), &spread),
                        command_zone_card_transform(seat, Table::new(viewer, n), 0, 1, &spread),
                        seat_region(seat, Table::new(viewer, n)),
                    )
                };
                assert_eq!(at(watching), at(0), "{n} players, seat {seat}");
            }
        }
        let hand = |seat| hand_card_transform(seat, Table::new(watching, 2), 1, 5, 1.3);
        let (near, far) = (hand(0), hand(1));
        assert_eq!(near.scale, Vec3::ONE, "not fanned up to the camera");
        assert_eq!((near.translation.x, near.translation.z), (-far.translation.x, -far.translation.z));
        assert_eq!(near.rotation, pile_rotation());
    }

    #[test]
    fn six_player_falls_back_to_two_per_side() {
        let fronts = (0..6).filter(|&s| seat_spot(s, 0, 6).z_sign > 0.0).count();
        assert_eq!(fronts, 3, "5+ player pods split seats across both edges");
    }

    #[test]
    fn pod_piles_sit_beside_their_board() {
        // Every pod seat's deck and graveyard sit in the strip just past its
        // board's edge — not out at a table edge the camera has to reach.
        for n in [3usize, 4] {
            for s in 0..n {
                let f = pod_frame(s, 0, n).unwrap();
                for pile in [deck_position(s, Table::new(0, n)), graveyard_position(s, Table::new(0, n), &Spread::default())] {
                    let x = f.local(pile).x.abs();
                    assert!(
                        x >= f.half + CARD_WIDTH * 0.5 - 0.01 && x <= f.half + CARD_WIDTH + 0.01,
                        "n={n} seat {s}: a pile at local x={x} isn't beside the board",
                    );
                }
            }
        }
    }
    #[test]
    fn four_player_columns_dont_overlap_and_stay_on_table() {
        // No two seats' boards overlap, and every board stays on the table.
        for n in [3usize, 4, 5, 6] {
            let boards: Vec<Rect> = (0..n).map(|s| board_footprint(s, 0, n)).collect();
            for (i, a) in boards.iter().enumerate() {
                assert!(a.min.x >= -MULTI_HALF_X - 0.01 && a.max.x <= MULTI_HALF_X + 0.01, "n={n} seat {i} off the table");
                for (j, b) in boards.iter().enumerate().skip(i + 1) {
                    assert!(a.intersect(*b).is_empty(), "n={n}: seats {i} and {j} overlap: {a:?} {b:?}");
                }
            }
        }
    }

    /// Where `seat`'s battlefield cards can lie on the table (XZ): its rows'
    /// card edges, from the innermost wrapped creature row out to a wrapped
    /// second land row. A duel's creature band and land band are two rects:
    /// a crowded creature row grows wider than the land row.
    fn board_footprint(seat: usize, viewer: usize, n: usize) -> Rect {
        let [a, b] = board_bands(seat, viewer, n, &Spread::default());
        a.union(b)
    }

    /// `seat`'s creature band and land band: each row as far out as `spread`
    /// has it (a pod's rows never grow).
    fn board_bands(seat: usize, viewer: usize, n: usize, spread: &Spread) -> [Rect; 2] {
        let far = BF_LAND_Z + row_wrap_dz(2) + CARD_HEIGHT * 0.5;
        if let Some(f) = pod_frame(seat, viewer, n) {
            let edge = f.half - 0.3;
            let a = f.point(Vec3::new(-edge, 0.0, -f.offset));
            let b = f.point(Vec3::new(edge, 0.0, far));
            let r = Rect::from_corners(Vec2::new(a.x, a.z), Vec2::new(b.x, b.z));
            return [r, r];
        }
        let sp = seat_spot(seat, viewer, n);
        let band = |back_row: bool, groups: usize, near: f32, far: f32| {
            let half = row_outer_center(groups, row_span(&sp, n, back_row)) + CARD_WIDTH * 0.5;
            let (z0, z1) = if sp.z_sign > 0.0 { (near, far) } else { (-far, -near) };
            Rect::new(sp.board_center - half, z0, sp.board_center + half, z1)
        };
        let creatures = BF_CREATURE_Z + CARD_HEIGHT * 0.5;
        // The fullest rows the spread allows: six creature groups while it
        // has none grown, a land row at its reach.
        let groups = spread.creatures(seat).max(6);
        let lands = (2.0 * max_outer_center(LAND_REACH_1V1) / MIN_WRAP_SPACING) as usize + 1;
        [band(false, groups, 0.0, creatures), band(true, lands, BF_LAND_Z - CARD_HEIGHT * 0.5, far)]
    }

    /// The table-plane footprint of a card lying flat at `t`.
    fn flat_footprint(t: &Transform) -> Rect {
        let (w, d) = if (t.rotation * Vec3::Y).x.abs() > 0.5 { (CARD_HEIGHT, CARD_WIDTH) } else { (CARD_WIDTH, CARD_HEIGHT) };
        Rect::from_center_size(Vec2::new(t.translation.x, t.translation.z), Vec2::new(w, d) * t.scale.x)
    }
    #[test]
    fn viewer_always_on_front_edge() {
        for n in 2..=6 {
            for v in 0..n {
                assert!(seat_spot(v, v, n).z_sign > 0.0, "viewer must sit front (n={n}, v={v})");
            }
        }
    }

    #[test]
    fn three_player_puts_both_opponents_across() {
        // A triangle: the viewer front-centre, the next seat across on the
        // left, the last across on the right.
        let f = |s: usize| pod_frame(s, 0, 3).unwrap();
        assert_eq!((f(0).yaw, f(0).shift.x), (0.0, 0.0));
        assert!(f(1).yaw.abs() > 1.0 && f(1).shift.x < 0.0);
        assert!(f(2).yaw.abs() > 1.0 && f(2).shift.x > 0.0);
    }
    #[test]
    fn piles_stay_on_table_for_four_players() {
        for s in 0..4 {
            let d = deck_position(s, Table::new(0, 4));
            let g = graveyard_position(s, Table::new(0, 4), &Spread::default());
            assert!(d.x.abs() <= MULTI_HALF_X + 0.01, "deck off table: {}", d.x);
            assert!(g.x.abs() <= MULTI_HALF_X + 0.01, "graveyard off table: {}", g.x);
        }
    }

    #[test]
    fn seat_regions_tile_the_table_without_overlap() {
        // Each seat's tint region holds its board and piles, and no two
        // regions touch (a seam of plain table runs between them).
        for n in [2usize, 3, 4, 5, 6] {
            let regions: Vec<Rect> = (0..n).map(|s| seat_region(s, Table::new(0, n))).collect();
            for (i, a) in regions.iter().enumerate() {
                for (j, b) in regions.iter().enumerate().skip(i + 1) {
                    assert!(a.intersect(*b).is_empty(), "n={n}: regions {i} and {j} overlap");
                }
                let xz = |p: Vec3| Vec2::new(p.x, p.z);
                if n > 2 {
                    let board = board_footprint(i, 0, n);
                    assert!(
                        a.contains(board.min + Vec2::splat(REGION_SEAM))
                            && a.contains(board.max - Vec2::splat(REGION_SEAM)),
                        "n={n}: seat {i}'s board isn't in its region",
                    );
                }
                for pile in [deck_position(i, Table::new(0, n)), graveyard_position(i, Table::new(0, n), &Spread::default())] {
                    assert!(a.contains(xz(pile)), "n={n}: seat {i}'s pile {pile} is outside its region");
                }
            }
        }
    }

    #[test]
    fn board_area_clears_the_pile_strip() {
        // Piles never sit on a battlefield: no seat's deck, graveyard,
        // command card or face-down hand overlaps any seat's board, wrapped
        // rows included. Near-edge seats keep a strip beside their board;
        // far seats keep a row behind it, so the check is on footprints,
        // not on X alone.
        let rect = |c: Vec3, w: f32, h: f32| Rect::from_center_size(Vec2::new(c.x, c.z), Vec2::new(w, h));
        // A duel's piles against its rows at every spread they reach.
        let spreads = |n: usize| -> Vec<Spread> {
            if n > 2 { vec![Spread::default()] } else { (0..=14).map(Spread::uniform).collect() }
        };
        for n in [2usize, 3, 4, 5, 6] {
          for spread in spreads(n) {
            let boards: Vec<Rect> = (0..n).flat_map(|s| board_bands(s, 0, n, &spread)).collect();
            for s in 0..n {
                // Both commanders of a pair.
                let command = |slot| flat_footprint(&command_zone_card_transform(s, Table::new(0, n), slot, 2, &spread));
                let mut piles = vec![
                    ("deck", rect(deck_position(s, Table::new(0, n)), CARD_WIDTH, CARD_HEIGHT)),
                    ("graveyard", rect(graveyard_position(s, Table::new(0, n), &spread), CARD_WIDTH, CARD_HEIGHT)),
                    ("command", command(0)),
                    ("second command", command(1)),
                ];
                if s != 0 {
                    for slot in 0..7 {
                        let h = hand_card_transform(s, Table::new(0, n), slot, 7, 1.0);
                        if h.translation.y < 1.0 {
                            // A flat stack or spread; a raised fan is above
                            // the table, not on it. A card lying across the
                            // table (a side seat) swaps its footprint.
                            let (w, d) = if (h.rotation * Vec3::Y).x.abs() > 0.5 {
                                (CARD_HEIGHT, CARD_WIDTH)
                            } else {
                                (CARD_WIDTH, CARD_HEIGHT)
                            };
                            piles.push(("hand", rect(h.translation, w, d)));
                        }
                    }
                }
                piles.push(("exile", rect(exile_position(Table::new(0, n), &spread), CARD_WIDTH, CARD_HEIGHT)));
                for (what, r) in &piles {
                    for (b, board) in boards.iter().enumerate() {
                        assert!(
                            board.intersect(*r).is_empty(),
                            "n={n} {spread:?}: seat {s}'s {what} at {:?} sits on seat {}'s board {board:?}",
                            r.center(),
                            b / 2,
                        );
                    }
                }
            }
          }
        }
    }

    #[test]
    fn small_front_row_keeps_single_row_geometry() {
        // 4 creature groups in 1v1: everyone on the historical creature line,
        // full spacing, no wrap.
        for slot in 0..4 {
            let t = bf_card_transform(0, Table::new(0, 2), slot, 4, false, false);
            assert!((t.translation.z - BF_CREATURE_Z).abs() < 1e-4, "no wrap for small rows");
        }
        let a = bf_card_transform(0, Table::new(0, 2), 0, 4, false, false).translation.x;
        let b = bf_card_transform(0, Table::new(0, 2), 1, 4, false, false).translation.x;
        assert!((b - a - BF_CARD_SPACING).abs() < 1e-4, "full spacing for small rows");
    }

    #[test]
    fn crowded_front_row_wraps_toward_centre() {
        // A pod board with 8 creature groups must wrap into two rows instead
        // of compressing below MIN_WRAP_SPACING, the wrap stepping toward the
        // table centre — a whole card deep, since a pod has the edge gap for
        // it — and every group staying on its own board.
        let (seat, n, total) = (2, 4, 8); // far-right in a 4-player pod
        let f = pod_frame(seat, 0, n).unwrap();
        let local: Vec<Vec3> = (0..total)
            .map(|s| f.local(bf_card_transform(seat, Table::new(0, n), s, total, false, false).translation))
            .collect();
        let mut rows: Vec<f32> = local.iter().map(|p| p.z).collect();
        rows.sort_by(f32::total_cmp);
        rows.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
        assert_eq!(rows.len(), 2, "8 groups form two rows, got local z rows {rows:?}");
        assert!(rows[0] < BF_CREATURE_Z, "the wrap steps toward the centre: {rows:?}");
        assert!(rows[1] - rows[0] >= CARD_HEIGHT, "wrapped rows don't overlap: {rows:?}");
        for (s, p) in local.iter().enumerate() {
            assert!(p.x.abs() + CARD_WIDTH * 0.5 <= f.half + 0.01, "slot {s} leaks off its board");
        }
        // Wrapping must beat single-row compression decisively.
        let single_row = bf_spacing_col(total, RowSpan::fixed(f.half));
        for (a, b) in [(0usize, 1usize), (4, 5)] {
            let gap = (local[b].x - local[a].x).abs();
            assert!(gap >= single_row * 1.8, "wrapped spacing {gap} vs compressed {single_row}");
        }
    }
    #[test]
    fn crowded_rows_shingle_instead_of_z_fighting() {
        // Regression: eight land groups in 1v1 compress below CARD_WIDTH,
        // so adjacent cards overlap. At a shared Y they are coplanar and
        // the depth buffer flickers. Every slot must sit at its own height.
        let span = row_span(&seat_spot(0, 0, 2), 2, true);
        assert!(
            bf_spacing_col(8, span) < CARD_WIDTH,
            "precondition: eight back-row groups really do overlap in 1v1",
        );
        let ys: Vec<f32> =
            (0..8).map(|s| bf_card_transform(0, Table::new(0, 2), s, 8, true, false).translation.y).collect();
        for pair in ys.windows(2) {
            assert!(pair[1] > pair[0], "slots must be strictly ordered in height: {ys:?}");
        }
        // The ramp is a depth tiebreak, not a visible lift: the whole row
        // stays flat against the table.
        assert!(ys[7] - ys[0] < 0.3, "shingle ramp must stay imperceptible, got {ys:?}");
    }

    /// The back row wraps outward rather than compressing without limit.
    ///
    /// It used to stay on one z line whatever the count: eight land groups in
    /// 1v1 already sat 2.91 apart against a 3.0-wide card, and twenty sat 1.07
    /// apart — the "overlapping permanents" report. It now wraps on the same
    /// `MIN_WRAP_SPACING` rule as the front row, and steps *away* from the
    /// table centre so it never reaches into the creature band.
    #[test]
    fn back_row_wraps_outward_instead_of_smearing() {
        // Small rows keep the historical single-line geometry.
        for slot in 0..6 {
            let t = bf_card_transform(0, Table::new(0, 2), slot, 6, true, false);
            assert!((t.translation.z - BF_LAND_Z).abs() < 1e-4, "6 groups stay on one line");
        }

        // A count that used to smear now forms two rows with readable gaps.
        let total = 10;
        let xs: Vec<f32> = (0..total)
            .map(|s| bf_card_transform(0, Table::new(0, 2), s, total, true, false).translation.x)
            .collect();
        let mut rows: Vec<f32> = (0..total)
            .map(|s| bf_card_transform(0, Table::new(0, 2), s, total, true, false).translation.z)
            .collect();
        rows.sort_by(f32::total_cmp);
        rows.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
        assert_eq!(rows.len(), 2, "10 land groups wrap, got rows {rows:?}");
        assert!(
            (xs[1] - xs[0]).abs() >= CARD_WIDTH,
            "and the wrapped rows are wide enough to read: {:.2} vs card width {CARD_WIDTH}",
            (xs[1] - xs[0]).abs(),
        );
        // Outward: every land row is at or beyond the historical land line,
        // so the wrap can never collide with the creatures in front of it.
        for z in &rows {
            assert!(*z >= BF_LAND_Z - 1e-4, "land rows step away from centre, got {rows:?}");
        }
    }

    /// No battlefield row may cross the table centre.
    ///
    /// Rows are mirrored per seat, so a row that crosses z = 0 lands in the
    /// opponent's half — and when both players wrap, the two inner rows fight
    /// for the same volume. The old fixed wrap step put the second creature
    /// row's near edge at z = −3.21, three units deep into enemy territory:
    /// the boards visibly intersected once both sides had seven-plus groups.
    #[test]
    fn wrapped_rows_stay_on_their_own_side_of_the_table() {
        let half_depth = CARD_HEIGHT * 0.5;
        // Pods: however crowded, no seat's rows cross the table's centre
        // line into the opposite edge's half.
        for n in [3usize, 4] {
            for total in 1..=24usize {
                for back_row in [false, true] {
                    for seat in 0..n {
                        let f = pod_frame(seat, 0, n).unwrap();
                        let sign = if f.yaw.abs() > 1.0 { -1.0 } else { 1.0 };
                        for slot in 0..total {
                            let z = bf_card_transform(seat, Table::new(0, n), slot, total, back_row, false).translation.z;
                            assert!(
                                sign * z - half_depth >= -1e-3,
                                "n={n} seat {seat} slot {slot}/{total} crosses the centre line",
                            );
                        }
                    }
                }
            }
        }
        for total in 1..=24usize {
            for back_row in [false, true] {
                for seat in 0..2 {
                    for slot in 0..total {
                        let t = bf_card_transform(seat, Table::new(0, 2), slot, total, back_row, false);
                        let sign = if seat == 0 { 1.0 } else { -1.0 };
                        let near_edge = sign * t.translation.z - half_depth;
                        assert!(
                            near_edge >= -1e-4,
                            "seat {seat} slot {slot}/{total} (back={back_row}) reaches \
                             {near_edge:.3} past the table centre",
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn front_row_shape_balances_rows() {
        // Capacity math: rows never exceed MAX_WRAP_ROWS and always cover total.
        for total in 1..40usize {
            for half in [4.0f32, 6.0, 10.0, 13.0] {
                let (rows, per_row) = front_row_shape(total, half);
                assert!((1..=MAX_WRAP_ROWS).contains(&rows));
                assert!(rows * per_row >= total, "shape must cover all groups");
                assert!(per_row * (rows - 1) < total, "no empty trailing row");
            }
        }
    }

    /// A hand past the soft cap packs the soft-cap hand's fan tighter
    /// instead of drooping and tilting its end cards further: by slot, a
    /// 15-card hand's ends sank 2.1 units and turned 24°, below the window.
    #[test]
    fn a_big_hand_keeps_the_soft_cap_fan() {
        let ends = |total: usize| {
            let (left, right) = (
                hand_card_transform(0, Table::new(0, 2), 0, total, 1.0),
                hand_card_transform(0, Table::new(0, 2), total - 1, total, 1.0),
            );
            (right.translation.x - left.translation.x, left.translation.y, left.rotation.angle_between(Quat::from_rotation_x(HAND_TILT_X)))
        };
        let (width, low, turn) = ends(HAND_FAN_SOFT_CAP);
        for total in HAND_FAN_SOFT_CAP + 1..=20 {
            let (w, y, t) = ends(total);
            assert!((w - width).abs() < 1e-3, "{total} cards: width {w} vs {width}");
            assert!(y >= low - 1e-3, "{total} cards: the end card sinks to {y}, past {low}");
            assert!(t <= turn + 1e-3, "{total} cards: the end card turns {t}, past {turn}");
        }
        // Up to the soft cap nothing moved.
        let t = hand_card_transform(0, Table::new(0, 2), 0, 5, 1.0);
        assert!((t.translation.y - (HAND_Y - 2.0 * HAND_FAN_Y_DROP)).abs() < 1e-4);
    }

    #[test]
    fn opponent_hands_stay_inside_their_columns() {
        // Regression: with the historical 7-card fan width, adjacent
        // back-edge opponents' hands overlapped in a 4-player pod. Every
        // card of a big hand must stay within its seat's column. In 1v1 the
        // hand is a compact spread past the table's pile line, clear of
        // every board row.
        for n in [3usize, 4, 5, 6] {
            for seat in 1..n {
                let spot = seat_spot(seat, 0, n);
                // The one beside the viewer leaves their hand free.
                if spot.z_sign > 0.0 {
                    let zoom = crate::card::framing::hand_zoom_for(900.0);
                    let yours = hand_card_transform(0, Table::new(0, n), 6, 7, zoom).translation.x + zoom * CARD_WIDTH / 2.0;
                    let theirs = hand_card_transform(seat, Table::new(0, n), 0, 7, 1.0).translation.x - CARD_WIDTH / 2.0;
                    assert!(yours <= theirs, "n={n} seat={seat}: a hand to {yours} under one from {theirs}");
                }
                for slot in 0..10 {
                    let x = hand_card_transform(seat, Table::new(0, n), slot, 10, 1.0).translation.x;
                    assert!(
                        (x - spot.board_center).abs() <= spot.board_half + CARD_WIDTH / 2.0 + 0.01,
                        "n={n} seat={seat} slot={slot}: hand card at x={x} leaves its column",
                    );
                }
            }
        }
        // The outer edge of the 1v1 land row, which the hand spreads
        // beside (the creature row that grows past it is nearer the centre).
        let row_edge = DECK_X;
        let mut last: Option<f32> = None;
        for slot in 0..10 {
            let t = hand_card_transform(1, Table::new(0, 2), slot, 10, 1.0).translation;
            assert!(t.x.abs() - CARD_WIDTH * 0.5 >= row_edge, "1v1 slot {slot} at x={} over a row", t.x);
            assert!(t.z < 0.0, "the opponent's hand stays on their half");
            if let Some(prev) = last {
                assert!((t.x - prev).abs() >= OPP_HAND_STEP - 1e-4, "cards step apart so the count reads");
            }
            last = Some(t.x);
        }
    }

    #[test]
    fn command_zone_clears_deck_and_graveyard_piles() {
        // Regression: after the pile-strip half_width clamp, the multiplayer
        // command zone (board outer-front corner at hand depth) landed under
        // the deck pile. Footprints may not intersect for any seat. The
        // command card scales up to 1.3× on the far edge — use its scaled
        // extents. Both cards of a commander pair, against every seat's
        // piles, the exile pile and the face-down hands on the table.
        for n in [2usize, 3, 4, 5, 6] {
            let flat = |p: Vec3| flat_footprint(&Transform::from_translation(p));
            let mut piles: Vec<(String, Rect)> = vec![("exile".into(), flat(exile_position(Table::new(0, n), &Spread::default())))];
            for s in 0..n {
                piles.push((format!("seat {s}'s deck"), flat(deck_position(s, Table::new(0, n)))));
                piles.push((format!("seat {s}'s graveyard"), flat(graveyard_position(s, Table::new(0, n), &Spread::default()))));
                for slot in (0..7).filter(|_| s != 0) {
                    let h = hand_card_transform(s, Table::new(0, n), slot, 7, 1.0);
                    if h.translation.y < 1.0 {
                        piles.push((format!("seat {s}'s hand"), flat_footprint(&h)));
                    }
                }
            }
            for s in 0..n {
                for slot in 0..2 {
                    let cmd = flat_footprint(&command_zone_card_transform(s, Table::new(0, n), slot, 2, &Spread::default()));
                    for (what, pile) in &piles {
                        assert!(
                            cmd.intersect(*pile).is_empty(),
                            "n={n} seat={s}: command card {slot} at {:?} under {what} at {:?}",
                            cmd.center(),
                            pile.center(),
                        );
                    }
                }
            }
        }
    }

    /// Of two commanders, the second shows half its length past the first
    /// in 1v1 and 3-4 player pods — where they sat on one spot, one hid the
    /// other — and at least its name bar at a 5-6 player table. The two
    /// never share a height (the depth buffer would flicker).
    #[test]
    fn a_commander_pair_shows_both_cards() {
        for n in [2usize, 3, 4, 5, 6] {
            for s in 0..n {
                let [a, b] = [0, 1].map(|slot| command_zone_card_transform(s, Table::new(0, n), slot, 2, &Spread::default()));
                let apart = a.translation.xz().distance(b.translation.xz());
                let least = if n <= 4 { COMMAND_STEP - 1e-4 } else { CARD_HEIGHT * 0.25 };
                assert!(apart >= least, "n={n} seat={s}: only {apart:.2} of the second card shows");
                assert!(a.translation.y != b.translation.y, "n={n} seat={s}: the pair is coplanar");
            }
        }
    }

    /// A pair's labels go past the end of each card that shows: the one
    /// on top keeps its bottom edge; the one under shows its top.
    #[test]
    fn a_pair_labels_the_ends_that_show() {
        for n in [2usize, 4] {
            let ends = [0, 1].map(|slot| command_zone_open_end(0, Table::new(0, n), slot, 2));
            let [a, b] = [0, 1].map(|slot| command_zone_card_transform(0, Table::new(0, n), slot, 2, &Spread::default()));
            let (top, under) = if a.translation.y > b.translation.y { (0, 1) } else { (1, 0) };
            assert_eq!((ends[top], ends[under]), (-CARD_HEIGHT / 2.0, CARD_HEIGHT / 2.0), "n={n}");
            assert_eq!(command_zone_open_end(0, Table::new(0, n), 0, 1), -CARD_HEIGHT / 2.0, "n={n}: a lone card's bottom");
        }
    }

    /// A fuller zone shares the pair's reach: the cards step evenly along
    /// it, a name bar apart at four cards, and none goes past it.
    #[test]
    fn a_full_command_zone_shares_the_lane() {
        for n in [2usize, 4] {
            let at: Vec<Vec3> = (0..4).map(|slot| command_zone_card_transform(0, Table::new(0, n), slot, 4, &Spread::default()).translation).collect();
            let pair_span = at[0].xz().distance(command_zone_card_transform(0, Table::new(0, n), 1, 2, &Spread::default()).translation.xz());
            for w in at.windows(2) {
                assert!(w[0].xz().distance(w[1].xz()) >= CARD_HEIGHT * 0.15, "n={n}: {at:?}");
            }
            assert!(at[0].xz().distance(at[3].xz()) <= pair_span + 1e-4, "n={n}: the zone outgrew its lane");
        }
    }
    #[test]
    fn seat_slot_is_viewer_relative() {
        // The same clockwise shape regardless of which seat is the viewer.
        for v in 0..4 {
            let (front, col, cols) = seat_slot(v, v, 4);
            assert!(front && col == 0 && cols == 1, "viewer is always front, alone");
        }
        for v in 0..6 {
            let (front, col, cols) = seat_slot(v, v, 6);
            assert!(front && col == 0 && cols == 3, "6p viewer is front-left of three");
        }
    }
}
