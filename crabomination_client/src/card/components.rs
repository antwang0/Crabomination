use bevy::prelude::*;
use crabomination::card::CardId;

use super::mesh::{Frame, frame_mesh};
use crate::colors::{ColorMode, Tone};

pub const CARD_WIDTH: f32 = 3.0;
pub const CARD_HEIGHT: f32 = CARD_WIDTH * 88.0 / 63.0;
pub const CARD_THICKNESS: f32 = 0.02;

pub const DECK_CARD_Y_STEP: f32 = CARD_THICKNESS * 1.5;
/// Tallest a library pile is drawn: 40 cards' worth. A Commander library is
/// 99 cards, and at a card's thickness each it stood three units tall — a
/// black block that reached from a pod's far edge up into the HUD band and
/// told nothing the HUD's library count doesn't. Past 40 cards the step
/// shrinks instead.
pub const MAX_PILE_HEIGHT: f32 = 40.0 * DECK_CARD_Y_STEP;

/// Height step between the cards of a `size`-card library pile.
pub fn pile_step(size: usize) -> f32 {
    DECK_CARD_Y_STEP.min(MAX_PILE_HEIGHT / size.max(1) as f32)
}

/// Height of a `size`-card library pile's top.
pub fn pile_height(size: usize) -> f32 {
    size as f32 * pile_step(size)
}

pub const HOVER_LIFT_AMOUNT: f32 = 0.6;
pub const HOVER_LIFT_SPEED: f32 = 8.0;
/// A hovered battlefield card rises this far off the table (its shadow
/// slides out from under it) and grows by [`BF_HOVER_GROW`] at the top of
/// the lift. The board didn't answer the cursor at all: only a hand card
/// lifted, and a battlefield card sat still while its preview appeared.
pub const BF_HOVER_LIFT: f32 = 0.35;
pub const BF_HOVER_GROW: f32 = 0.06;

/// Resolution-driven scale factor for the viewer's hand cards. At 4K
/// (≥1440 logical pixels tall) hands render at their original world
/// size; on lower-resolution displays each card is enlarged to keep
/// the on-screen pixel size roughly constant. Only the viewer's own
/// hand is zoomed — opponent hands are already face-down, so their
/// size doesn't affect readability.
///
/// Updated by `update_hand_zoom_from_window` whenever the window
/// changes size.
#[derive(Resource, Clone, Copy, Debug)]
pub struct HandZoom(pub f32);

impl Default for HandZoom {
    fn default() -> Self {
        Self(1.0)
    }
}

/// Marker for any card entity.
#[derive(Component)]
pub struct Card;

/// Marker present on any entity that is currently running an animation.
/// Prevents a second animation from being inserted before the first completes.
#[derive(Component)]
pub struct Animating;

/// Marker: the pointer is currently hovering over this card (or one of its
/// children) — or the keyboard cursor has it selected, which
/// `kb_cursor::sync_kb_hover_marker` mirrors in here.
#[derive(Component)]
pub struct CardHovered;

/// Marker: the *pointer* is over this card, whatever the keyboard cursor
/// says. `CardHovered` can't tell the two apart, so when the mouse takes
/// over from the keyboard this is what keeps the card actually under the
/// pointer hovered.
#[derive(Component)]
pub struct PointerHovered;

/// Links a card to its spawned border highlight entities.
#[derive(Component)]
pub struct CardBorderHighlight(pub Entity, pub Entity);

/// The card back's texture, at the asset root rather than under `cards/`,
/// which is gitignored (downloaded card art).
pub const CARD_BACK_PATH: &str = "cardback.png";

/// Stores the front texture path so the peek popup can load it.
#[derive(Component)]
pub struct CardFrontTexture(pub String);

/// Marker for the front-face child mesh of a card entity. Used by systems
/// that need to swap the front material at runtime — e.g. the MDFC flip
/// (`sync_flipped_hand_cards`) replaces this child's material with the
/// back-face texture when the player flips a hand card.
#[derive(Component)]
pub struct FrontFaceMesh;

/// Deferred marker: on the next frame, walk this entity's children,
/// find the `FrontFaceMesh` child, replace its `MeshMaterial3d` with
/// `new_front`, update the parent's `CardFrontTexture` to `new_path`,
/// then remove this component. Used by the hand→battlefield transition
/// for flipped MDFCs so the played (back) face shows on the bf via the
/// front-child mesh under standard orientation.
#[derive(Component)]
pub struct SwapFrontMaterial {
    pub new_front: Handle<StandardMaterial>,
    pub new_path: String,
}

/// Marker for the back-face child mesh of a card entity. For MDFC hand
/// cards the back-child is painted with the back-face's Scryfall image
/// at spawn time so flipping the card 180° actually reveals the
/// alternate face (instead of the cardback).
#[derive(Component)]
pub struct BackFaceMesh;

/// Marker tracking the persistent flipped state of an MDFC hand card.
/// Inserted when a flip animation starts toward the back face; removed
/// when it animates back to the front. `sync_flipped_hand_cards`
/// reconciles this against `FlippedHandCards.flipped` and attaches an
/// `MdfcFlipAnimation` whenever they disagree.
#[derive(Component)]
pub struct FlippedFace;

/// 180° flip animation for MDFC right-clicks. Rotates the parent around
/// its local Y axis from `start_rotation` to `start_rotation *
/// Quat::from_rotation_y(PI)` over `progress: 0.0..1.0`. Both card
/// faces are painted with proper Scryfall images, so the rotation by
/// itself reveals the alternate face — no mid-animation material swap
/// needed.
#[derive(Component)]
pub struct MdfcFlipAnimation {
    pub progress: f32,
    pub speed: f32,
    pub start_rotation: Quat,
}

/// Marks a card as belonging to the player's hand.
#[derive(Component)]
pub struct HandCard {
    pub slot: usize,
}

/// Smoothly slides a settled hand card from its current position to a new slot position.
#[derive(Component)]
pub struct HandSlideAnimation {
    pub progress: f32,
    pub speed: f32,
    pub start_translation: Vec3,
    pub target_translation: Vec3,
    pub target_rotation: Quat,
}

/// In-progress draw-card animation: moves a card from the deck to a hand slot.
#[derive(Component)]
pub struct DrawCardAnimation {
    pub progress: f32,
    pub speed: f32,
    pub start_translation: Vec3,
    pub start_rotation: Quat,
    pub target_translation: Vec3,
    pub target_rotation: Quat,
}

/// Smooth hover-lift animation for cards.
#[derive(Component)]
pub struct CardHoverLift {
    pub current_lift: f32,
    pub target_lift: f32,
    /// Canonical resting position (no lift applied).
    pub base_translation: Vec3,
}

/// Marker for a card sitting in a player's command zone (Commander
/// commanders, Conspiracies). Rendered as a fixed-position pile
/// near the seat's deck/graveyard, face-up; clicking the viewer's
/// own command zone routes through `GameAction::CastFromCommandZone`.
/// `owner` is the seat the zone belongs to.
#[derive(Component)]
pub struct CommandZoneCard {
    pub owner: usize,
}

/// Marker for an opponent's hand card visual (face-down, count-synced).
/// `owner` is the seat that owns this card; `slot` is its position in the
/// owner's hand fan.
#[derive(Component)]
pub struct OpponentHandCard {
    pub owner: usize,
    pub slot: usize,
}

/// Links a visual card entity to a game-engine CardId.
#[derive(Component, Clone, Copy)]
pub struct GameCardId(pub CardId);

/// Tracks which player owns this visual card entity: whose graveyard or hand
/// it goes to.
#[derive(Component, Clone, Copy)]
pub struct CardOwner(pub usize);

/// Which player controls this battlefield card: whose row it lies in, and who
/// may attack with it, block with it and use it. Its owner's until someone
/// takes it (Threaten, Control Magic).
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub struct CardController(pub usize);

/// Marks a card as on the battlefield, with row information.
#[derive(Component)]
pub struct BattlefieldCard {
    /// True for *back-row* permanents (lands and nonland noncreature
    /// support cards) — the layout's row split, not strictly the Land
    /// card type. See `card::layout::in_back_row`.
    pub is_land: bool,
    /// Token permanents despawn (instead of flying to a graveyard pile)
    /// when they leave the battlefield. The visual layer mirrors the
    /// MTG "tokens cease to exist" rule via state-based actions but
    /// needs to know after the engine has already removed the card
    /// from `cv.battlefield`, hence this flag is mirrored on the
    /// 3-D entity.
    pub is_token: bool,
}

/// Tracks a card's visual tapped state for animation.
#[derive(Component)]
pub struct TapState {
    pub tapped: bool,
}

/// Animates a card tapping/untapping (90° rotation).
#[derive(Component)]
pub struct TapAnimation {
    pub progress: f32,
    pub speed: f32,
    pub start_rotation: Quat,
    pub target_rotation: Quat,
}

/// The shared exile pile (CR 406.2 — exile is one zone for the whole
/// game, so unlike the graveyard there is exactly one of these).
#[derive(Component)]
pub struct ExilePile;

/// Marker for a graveyard pile visual entity.
#[derive(Component)]
pub struct GraveyardPile {
    pub owner: usize,
}

/// Marker added to pile entities (deck/graveyard) while the pointer is over them.
#[derive(Component)]
pub struct PileHovered;

/// Visual entity for one card in a player's face-down deck pile.
/// `owner` identifies the seat; `index` is the card's height in the stack.
#[derive(Component)]
pub struct DeckPile {
    pub owner: usize,
    pub index: usize,
}

/// Per-seat marker tagging a player as a targetable entity. Now a bare,
/// invisible entity — the visible player representation is the 2-D HUD
/// panel. It exists so keyboard targeting has something to stamp
/// `CardHovered` onto: `kb_cursor::apply_keyboard_selection` places the
/// selection here and `handle_game_input`'s `hovered_target_zone` query
/// reads it to submit the Player target. Mouse clicks are submitted from
/// the 2-D panel instead (`poll_player_chip_clicks`) — or from the player's
/// face-down hand fan, which `mirror_opponent_hand_hover` maps onto this
/// marker (the targeting arrow already points there).
#[derive(Component)]
pub struct PlayerTargetZone(pub usize);

/// Marker: the pointer is over this face-down [`OpponentHandCard`] (set by
/// its meshes' observers). `mirror_opponent_hand_hover` turns it into a
/// hover of the owner's [`PlayerTargetZone`], so a click on an opponent's
/// hand fan targets (or attacks) that player.
#[derive(Component)]
pub struct OpponentHandPointer;

/// One-shot combat "strike" offset for a battlefield attacker. Inserted by
/// `update_combat_lurch_targets` the instant the attacker stops attacking
/// (combat resolved) while still on the battlefield; `animate_combat_lurch`
/// advances `progress` 0 → 1 and adds a sine arc of `offset` onto the card's
/// transform — so the creature lunges out toward the defender at the midpoint
/// and returns to rest — then removes the component.
#[derive(Component, Default, Clone, Copy)]
pub struct CombatLurch {
    /// Animation driver, 0 → 1 over the strike's duration.
    pub progress: f32,
    /// Full strike displacement (direction × reach), applied as `sin(progress·π)·offset`.
    pub offset: Vec3,
}

/// Animates a card flying to the graveyard pile; despawns the entity on completion.
#[derive(Component)]
pub struct SendToGraveyardAnimation {
    pub progress: f32,
    pub speed: f32,
    pub start_translation: Vec3,
    pub start_rotation: Quat,
    pub target_translation: Vec3,
    pub target_rotation: Quat,
    /// Which player's graveyard this card is headed to.
    pub owner: usize,
}

/// A permanent that just died: before it leaves the table it darkens and
/// shrinks, as if burning, for [`DEATH_BEAT_SECS`] — its flight to the
/// graveyard (or a token's vanishing) waits on it. Put on the card by the
/// death event (`impact::spawn_impact_effects`); only the animations of a
/// card leaving the table read it.
#[derive(Component, Default)]
pub struct DeathBeat {
    pub age: f32,
}

/// Seconds a [`DeathBeat`] holds a dying card on the table.
pub const DEATH_BEAT_SECS: f32 = 0.45;

/// A token leaving the table: it shrinks away where it lay, after its
/// [`DeathBeat`] if it died. (A token that leaves the battlefield ceases
/// to exist; it has no graveyard to fly to.)
#[derive(Component, Default)]
pub struct Vanishing {
    pub age: f32,
}

/// Animates a permanent flying back to its owner's hand (e.g. after
/// Unsummon, Boomerang). On completion the entity either restores its
/// `HandCard` slot (viewer's hand — keep it visible face-up) or
/// despawns (opponent's hand — the regular `OpponentHandCard` spawn
/// loop will replace it with a face-down placeholder).
#[derive(Component)]
pub struct ReturnToHandAnimation {
    pub progress: f32,
    pub speed: f32,
    pub start_translation: Vec3,
    pub start_rotation: Quat,
    pub target_translation: Vec3,
    pub target_rotation: Quat,
    /// True when bouncing into the viewer's own hand. Drives whether
    /// the entity is converted to a HandCard on completion (true) or
    /// despawned and re-spawned face-down by the opponent-hand sync (false).
    pub to_viewer: bool,
    /// Hand slot to restore on completion (only meaningful when `to_viewer`).
    pub target_slot: usize,
    /// Seat that owns the destination hand. Used by the opponent-hand
    /// reconciliation pass to count an in-flight bounce as one of that
    /// seat's hand visuals — otherwise the reconciler spawns a
    /// duplicate face-down placeholder while the bounce is mid-arc.
    pub target_owner: usize,
    /// Scale to snap to on completion. Battlefield cards are scale 1.0
    /// but the viewer's hand may be enlarged on low-res displays
    /// (resolution-driven hand zoom), so the bounce target needs to
    /// match the rest of the destination hand. Opponent targets stay
    /// at 1.0.
    pub target_scale: f32,
}

/// Animates a card to a pile other than a graveyard — a library, exile, a
/// command zone. On completion the entity despawns: the pile's height
/// already counts the card.
#[derive(Component)]
pub struct FlyAwayAnimation {
    pub progress: f32,
    pub speed: f32,
    pub start_translation: Vec3,
    pub start_rotation: Quat,
    pub target_translation: Vec3,
    pub target_rotation: Quat,
}

/// Animates a card from hand to the battlefield.
#[derive(Component)]
pub struct PlayCardAnimation {
    pub progress: f32,
    pub speed: f32,
    pub start_translation: Vec3,
    pub start_rotation: Quat,
    pub target_translation: Vec3,
    pub target_rotation: Quat,
    /// Captured at animation start so the system can lerp scale back
    /// to 1.0 over the flight; a hand card may be zoomed >1 by the
    /// resolution-driven hand-zoom system.
    pub start_scale: f32,
    /// The scale it lands at: 1 on the table, the lane's on the stack
    /// (`framing::StackLane`).
    pub target_scale: f32,
}

/// Three-phase peek animation for deck cards: flip face-up, hold briefly, flip back.
#[derive(Component)]
pub struct RevealPeekAnimation {
    pub progress: f32,
    pub speed: f32,
    pub start_rotation: Quat,
    pub face_up_rotation: Quat,
    pub start_y: f32,
}

/// Resource holding shared mesh/material handles for card highlighting.
#[derive(Resource)]
pub struct CardHighlightAssets {
    pub border_mesh: Handle<Mesh>,
    /// The wider rings the hover and dying highlights draw with, so they
    /// show round a state ring on the same card (`mesh::HOVER_BORDER_WIDTH`).
    pub hover_border_mesh: Handle<Mesh>,
    pub dying_border_mesh: Handle<Mesh>,
    /// The ring for "castable another way", dashed with color blind
    /// friendly colors (`mesh::frame_mesh`).
    pub alt_border_mesh: Handle<Mesh>,
    pub border_material: Handle<StandardMaterial>,
    /// Green border for a hand card castable *for its normal cost* now.
    /// Distinct from the gold `border_material` (hover / valid-target /
    /// put-on-library) so a castable card reads differently from a
    /// targeting candidate.
    pub castable_material: Handle<StandardMaterial>,
    /// Cyan border for a hand card playable only via an *alternative*
    /// path (Dash, pitch/exile, etc.) — not affordable for its normal
    /// cost. Signals "you can play this, but it costs something other
    /// than just mana" vs. the plain-green hard-castable.
    pub alt_castable_material: Handle<StandardMaterial>,
    /// Red border for battlefield creatures the current combat preview
    /// projects to die. Distinct from gold/green so a doomed creature
    /// reads as a warning, not a candidate.
    pub dying_material: Handle<StandardMaterial>,
    /// Violet border for battlefield permanents the viewer can activate an
    /// ability on right now (`activatable_permanents`). Distinct from the
    /// green hand-castable / gold hover / red dying borders so "this
    /// permanent can do something" reads as its own affordance — e.g. a
    /// fetch land crackable on the opponent's end step.
    pub activatable_material: Handle<StandardMaterial>,
}

impl CardHighlightAssets {
    pub fn new(meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, segments: usize) -> Self {
        let mut ring = |frame| meshes.add(frame_mesh(frame, ColorMode::now(), segments));
        let mut ink = |tone: Tone| {
            materials.add(StandardMaterial { base_color: tone.color(), unlit: true, cull_mode: None, ..default() })
        };
        Self {
            border_mesh: ring(Frame::State),
            hover_border_mesh: ring(Frame::Hover),
            dying_border_mesh: ring(Frame::Dying),
            alt_border_mesh: ring(Frame::Alt),
            border_material: ink(Tone::Hover),
            castable_material: ink(Tone::Castable),
            alt_castable_material: ink(Tone::AltCastable),
            dying_material: ink(Tone::Dying),
            activatable_material: ink(Tone::Activatable),
        }
    }

    fn rings(&self) -> [(&Handle<Mesh>, Frame); 4] {
        [
            (&self.border_mesh, Frame::State),
            (&self.hover_border_mesh, Frame::Hover),
            (&self.dying_border_mesh, Frame::Dying),
            (&self.alt_border_mesh, Frame::Alt),
        ]
    }

    /// Whether `mesh` is one of the rings.
    pub fn is_ring(&self, mesh: &Handle<Mesh>) -> bool {
        self.rings().iter().any(|(ring, _)| *ring == mesh)
    }

    /// Draw the rings anew: the corners' smoothness or the color settings
    /// changed.
    pub fn reshape(&self, meshes: &mut Assets<Mesh>, segments: usize) {
        for (ring, frame) in self.rings() {
            if let Some(mut mesh) = meshes.get_mut(ring) {
                *mesh = frame_mesh(frame, ColorMode::now(), segments);
            }
        }
    }

    /// Take the rings' colors as the color settings are now.
    pub fn recolor(&self, materials: &mut Assets<StandardMaterial>) {
        for (material, tone) in [
            (&self.border_material, Tone::Hover),
            (&self.castable_material, Tone::Castable),
            (&self.alt_castable_material, Tone::AltCastable),
            (&self.dying_material, Tone::Dying),
            (&self.activatable_material, Tone::Activatable),
        ] {
            if let Some(mut m) = materials.get_mut(material) {
                m.base_color = tone.color();
            }
        }
    }
}

/// Links a viewer hand card to its spawned "playable now" border meshes
/// (back, front). Mirrors [`CardBorderHighlight`] but driven by
/// `update_castable_highlights` off the view's castable/alt-cost sets
/// rather than by pointer hover. `alt` records which colour is currently
/// applied (green hard-castable vs. cyan alt-cost) so the system can
/// re-tint a card whose category changes without leaking borders.
#[derive(Component)]
pub struct CastableHighlight {
    pub back: Entity,
    pub front: Entity,
    pub alt: bool,
}

/// Links a battlefield card to its spawned red "will die in combat" border
/// meshes (back, front). Driven by `update_dying_highlights` off the
/// view's `combat_preview.dying_creatures` set.
#[derive(Component)]
pub struct DyingHighlight {
    pub back: Entity,
    pub front: Entity,
}

/// Links a battlefield card to its spawned violet "can activate now" border
/// meshes (back, front). Driven by `update_activatable_highlights` off the
/// view's `activatable_permanents` set (empty off-priority, so the border
/// only shows when the viewer actually holds priority).
#[derive(Component)]
pub struct ActivatableHighlight {
    pub back: Entity,
    pub front: Entity,
}

/// Resource holding shared mesh/material handles for dynamically spawning cards.
#[derive(Resource)]
pub struct CardMeshAssets {
    pub card_mesh: Handle<Mesh>,
    /// The usual back.
    pub back_material: Handle<StandardMaterial>,
    /// Each seat's, which shows what its player picked (`crate::looks`).
    pub seat_backs: Vec<Handle<StandardMaterial>>,
}

impl CardMeshAssets {
    /// The most seats a table has.
    pub const SEATS: usize = 8;

    /// The back of the cards `owner` owns.
    pub fn back_of(&self, owner: usize) -> Handle<StandardMaterial> {
        self.seat_backs.get(owner).unwrap_or(&self.back_material).clone()
    }

    /// Whether that is a card back's material, which many cards share.
    pub fn is_back(&self, material: AssetId<StandardMaterial>) -> bool {
        self.back_material.id() == material || self.seat_backs.iter().any(|back| back.id() == material)
    }
}

/// Marker for a card entity that is currently on the stack (cast but not yet resolved).
#[derive(Component)]
pub struct StackCard;
