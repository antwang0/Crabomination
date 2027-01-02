use bevy::prelude::*;
mod browsers;
pub use browsers::*;

use crate::ui_button::{Button, Interaction};

use crate::card::{
    ActivatableHighlight, BattlefieldCard, Card, CardBorderHighlight, CardFrontTexture,
    CardHighlightAssets, CardHovered, CastableHighlight, DeckPile, DyingHighlight,
    GameCardId, GraveyardPile, HandCard, PileHovered, CARD_THICKNESS,
};
use crate::game::GraveyardBrowserState;
use crate::net_plugin::CurrentView;
use crate::systems::inspector::NowLine;
use crate::systems::rulings;
use crate::colors::{ColorMode, Tone};
use crate::theme::{self, UiFonts};

/// The most cards the reveal popup shows side by side.
const REVEALS_SHOWN: usize = 5;

/// Top cards revealed and not yet dismissed.
#[derive(Resource, Default)]
pub struct RevealPopupState {
    /// Whose top card, and its name, oldest first.
    pub cards: Vec<(usize, String)>,
    /// The players whose deck is still to turn its top card up.
    pub to_turn: Vec<usize>,
}

impl RevealPopupState {
    /// `player`'s top card was revealed: beside those still up, the oldest
    /// making room.
    pub(crate) fn add(&mut self, player: usize, card: &str) {
        if self.cards.len() == REVEALS_SHOWN {
            self.cards.remove(0);
        }
        self.cards.push((player, card.to_string()));
        if !self.to_turn.contains(&player) {
            self.to_turn.push(player);
        }
    }
}
use crate::scryfall;
use crate::systems::game_ui::InGameRoot;

/// Alt-held centered card peek. Stores the front-texture path and the notes
/// currently shown so the popup rebuilds when the hovered card, or what the
/// permanent is now, changes under a held Alt (instead of showing the first
/// card until Alt is released).
#[derive(Component)]
#[require(crate::systems::game_ui::InGameRoot)]
pub struct PeekPopup {
    path: String,
    info: Vec<(String, bool)>,
    now: Vec<NowLine>,
    rulings: rulings::Shown,
}

#[derive(Component)]
#[require(crate::systems::game_ui::InGameRoot)]
pub struct GraveyardBrowser {
    /// The scrolling part.
    panel: Entity,
    /// What it lists, to tell when that has changed.
    shown: String,
}

/// Root marker for the exile-zone browser popup (toggled with V).
#[derive(Component)]
#[require(crate::systems::game_ui::InGameRoot)]
pub struct ExileBrowser {
    panel: Entity,
    shown: String,
}

/// One card tile inside the graveyard browser. Stores the card's
/// display name so the hover-name-tooltip system can render it, and an
/// optional graveyard-recast action for click-to-cast tiles.
#[derive(Component)]
pub struct GraveyardCardItem {
    pub name: String,
    /// `Some` when this is the viewer's own castable graveyard card —
    /// clicking the tile submits the recast (Flashback / Mayhem / Harmonize /
    /// Disturb / Retrace / Escape) with auto-chosen targets.
    pub recast: Option<(crabomination::card::CardId, GraveyardRecast)>,
    /// The recast spell needs a target: a click arms the targeting cursor
    /// (`HandCastVariant::Flashback`) instead of casting with auto-targets.
    pub needs_target: bool,
}

/// Which graveyard-cast action a browser tile submits on click.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GraveyardRecast {
    Flashback,
    Mayhem,
    Harmonize,
    Disturb,
    Retrace,
    /// Escape with this many other graveyard cards to exile (auto-picked).
    Escape(u32),
    /// A live "you may play this" permission on a card in exile or a
    /// graveyard (Suspend Aggression's two exiled cards, Practiced
    /// Scrollsmith's exiled graveyard card). Submits
    /// `CastFromZoneWithoutPaying`, which charges whatever the permission
    /// says — the card's own cost for these two, free for an Omniscience-
    /// style grant.
    MayPlay,
    /// A `from_graveyard` activated ability at this `AbilityView.index`
    /// (unearth, embalm, scavenge, Grim Repriser's return): submits
    /// `ActivateAbility`. Offered only when the card has no cast route.
    Ability(usize),
    /// The same permission on a **land**. CR 118.x — "you may play that
    /// card" covers lands, and a land is *played*, not cast, so this
    /// submits `GameAction::PlayLand` instead. Suspend Aggression exiles
    /// the top card of your library along with its target, and that card
    /// is a land often enough that the browser's cast-only path left it
    /// permanently unclickable under a "May play (you)" badge.
    MayPlayLand,
}

/// Marker for the live name tooltip rendered above the graveyard
/// browser whenever the user hovers a card tile.
#[derive(Component)]
#[require(crate::systems::game_ui::InGameRoot)]
pub struct GraveyardCardNameTooltip;

#[derive(Component)]
#[require(crate::systems::game_ui::InGameRoot)]
pub struct RevealPopup;

#[derive(Component)]
#[require(crate::systems::game_ui::InGameRoot)]
pub struct PileTooltip {
    /// The message currently rendered. Tracked so `pile_tooltip` can
    /// detect when the hovered pile changes and refresh the text instead
    /// of leaving a stale tooltip pinned (e.g. dragging the cursor from
    /// one player's deck to the other's graveyard).
    pub msg: String,
}

pub fn highlight_hovered_cards(
    mut commands: Commands,
    added: Query<Entity, (With<Card>, Added<CardHovered>)>,
    mut removed: RemovedComponents<CardHovered>,
    highlight_assets: Option<Res<CardHighlightAssets>>,
    borders: Query<&CardBorderHighlight>,
) {
    let Some(assets) = highlight_assets else {
        return;
    };

    for card_entity in &added {
        let offset = CARD_THICKNESS / 2.0 + 0.001;
        let back_border = commands
            .spawn((
                Mesh3d(assets.hover_border_mesh.clone()),
                MeshMaterial3d(assets.border_material.clone()),
                Transform::from_xyz(0.0, 0.0, -offset),
                Pickable::IGNORE,
            ))
            .id();
        let front_border = commands
            .spawn((
                Mesh3d(assets.hover_border_mesh.clone()),
                MeshMaterial3d(assets.border_material.clone()),
                Transform::from_xyz(0.0, 0.0, offset),
                Pickable::IGNORE,
            ))
            .id();
        commands
            .entity(card_entity)
            .insert(CardBorderHighlight(back_border, front_border))
            .add_children(&[back_border, front_border]);
    }

    for card_entity in removed.read() {
        if let Ok(border) = borders.get(card_entity) {
            commands.entity(border.0).despawn();
            commands.entity(border.1).despawn();
            commands.entity(card_entity).remove::<CardBorderHighlight>();
        }
    }
}

/// The hand cards with another way to be played now than their plain cast or
/// land drop: a card may come more than once, and may have that one too.
pub(crate) fn playable_otherwise(cv: &crabomination::net::ClientView) -> impl Iterator<Item = crabomination::card::CardId> {
    cv.dashable_hand
        .iter()
        // Back-face-only castable MDFCs read as an alternative path: flip
        // (right-click / F), then cast.
        .chain(cv.back_castable_hand.iter())
        .chain(cv.blitzable_hand.iter())
        .chain(cv.warpable_hand.iter())
        .chain(cv.pitchable_hand.iter())
        .chain(cv.hand_activatable.iter())
        .chain(cv.kickable_hand.iter())
        .chain(cv.kicker_option_sets.iter().map(|(id, _)| id))
        .chain(cv.suspendable_hand.iter())
        .chain(cv.foretellable_hand.iter())
        .chain(cv.plottable_hand.iter())
        .chain(cv.adventurable_hand.iter())
        .chain(cv.omenable_hand.iter())
        .chain(cv.splittable_right_hand.iter())
        .chain(cv.miracle_hand.iter())
        .chain(cv.free_castable_hand.iter())
        .chain(cv.morphable_hand.iter())
        .chain(cv.reinforceable_hand.iter())
        .chain(cv.discard_activatable_hand.iter())
        .chain(cv.squadable_hand.iter())
        .chain(cv.spreeable_hand.iter())
        .chain(cv.replicatable_hand.iter())
        .chain(cv.conspirable_hand.iter())
        .copied()
}

/// Spawn / despawn a "playable now" border around each viewer hand card,
/// in one of two colours: **green** for cards castable for their normal
/// cost (`castable_hand`), **cyan** for cards playable only via an
/// alternative path — Dash, Blitz, pitch/exile, kicker, Suspend, or a live
/// Miracle window
/// (`dashable_hand` / `blitzable_hand` / `pitchable_hand` / `kickable_hand` /
/// `suspendable_hand` / `miracle_hand` / `free_castable_hand`, minus anything
/// already hard-castable). All are computed server-side via the engine's
/// `would_accept` dry-run, so they already reflect timing, mana, taxes,
/// and target availability. Mirrors the hover-border / put-on-library
/// highlight pattern.
///
/// Suppressed while the targeting cursor is active — there the gold
/// valid-target borders own the hand visuals and a second border set would
/// only stack and z-fight. The sets are also naturally empty when the
/// viewer lacks priority (you can't cast then anyway).
#[allow(clippy::type_complexity)]
pub fn update_castable_highlights(
    mut commands: Commands,
    view: Res<CurrentView>,
    targeting: Res<crate::game::TargetingState>,
    highlight_assets: Option<Res<CardHighlightAssets>>,
    hand_cards: Query<(Entity, &GameCardId, Option<&CastableHighlight>), With<HandCard>>,
    // A card played/discarded mid-highlight keeps its entity (HandCard is
    // *removed*, not despawned — see `sync_game_visuals`), so its green
    // border would otherwise linger on the battlefield/graveyard. Strip the
    // highlight from anything that left the hand still wearing it.
    left_hand: Query<(Entity, &CastableHighlight), Without<HandCard>>,
    // Hand entities spawn via deferred commands, landing a frame after the
    // view change that caused them — they must still get their border.
    added_hand: Query<(), Added<HandCard>>,
) {
    let Some(assets) = highlight_assets else { return };

    for (entity, h) in &left_hand {
        commands.entity(h.back).despawn();
        commands.entity(h.front).despawn();
        commands.entity(entity).remove::<CastableHighlight>();
    }

    // The castable sets only change with the view or the targeting mode;
    // skip rebuilding the two HashSets (~20 chained iterators) otherwise.
    // The `left_hand` cleanup above stays unguarded: HandCard removal is a
    // deferred command that can land a frame after the view change.
    if !view.is_changed() && !targeting.is_changed() && added_hand.is_empty() {
        return;
    }

    // `hard` = castable for the normal cost (green). `alt` = playable only
    // via an alternative path — Dash (CR 702.109), an exile-to-pitch
    // ability (Force of Will / Spirit Guides), or kicker (CR 702.32) — that
    // ISN'T already hard-castable (cyan). A card hard-castable *and*
    // kickable stays green: you can just cast it, and kicker is an opt-in
    // rather than an alternative path.
    let (hard, alt): (
        std::collections::HashSet<crabomination::card::CardId>,
        std::collections::HashSet<crabomination::card::CardId>,
    ) = if targeting.active {
        (Default::default(), Default::default())
    } else if let Some(cv) = view.0.as_ref() {
        let hard: std::collections::HashSet<crabomination::card::CardId> =
            cv.castable_hand.iter().copied().collect();
        let alt = playable_otherwise(cv).filter(|id| !hard.contains(id)).collect();
        (hard, alt)
    } else {
        (Default::default(), Default::default())
    };

    for (entity, gid, marker) in &hand_cards {
        // Desired colour: Some(false) = green hard-castable,
        // Some(true) = cyan alt-cost, None = no border.
        let desired = if hard.contains(&gid.0) {
            Some(false)
        } else if alt.contains(&gid.0) {
            Some(true)
        } else {
            None
        };
        match (desired, marker) {
            // Already showing the right colour — nothing to do.
            (Some(is_alt), Some(h)) if h.alt == is_alt => {}
            // No longer playable (or targeting took over) — tear down.
            (None, Some(h)) => {
                commands.entity(h.back).despawn();
                commands.entity(h.front).despawn();
                commands.entity(entity).remove::<CastableHighlight>();
            }
            // New highlight, or the category flipped (re-tint) — (re)spawn.
            (Some(is_alt), prev) => {
                if let Some(h) = prev {
                    commands.entity(h.back).despawn();
                    commands.entity(h.front).despawn();
                }
                let (ring, mat) = if is_alt {
                    (&assets.alt_border_mesh, assets.alt_castable_material.clone())
                } else {
                    (&assets.border_mesh, assets.castable_material.clone())
                };
                // Sits slightly proud of the hover border (0.001), which is
                // wider (`HOVER_BORDER_WIDTH`), so a card that is both
                // playable and hovered shows a green ring inside a gold one.
                let offset = CARD_THICKNESS / 2.0 + 0.0018;
                let back = commands
                    .spawn((
                        Mesh3d(ring.clone()),
                        MeshMaterial3d(mat.clone()),
                        Transform::from_xyz(0.0, 0.0, -offset),
                        Pickable::IGNORE,
                    ))
                    .id();
                let front = commands
                    .spawn((
                        Mesh3d(ring.clone()),
                        MeshMaterial3d(mat),
                        Transform::from_xyz(0.0, 0.0, offset),
                        Pickable::IGNORE,
                    ))
                    .id();
                commands
                    .entity(entity)
                    .insert(CastableHighlight { back, front, alt: is_alt })
                    .add_children(&[back, front]);
            }
            (None, None) => {}
        }
    }
}

/// Spawn / despawn a red "will die in combat" border around each
/// battlefield creature in the view's `combat_preview.dying_creatures`
/// set. The engine computes that set from the *current* attacker/blocker
/// assignment, so the markers update live as the player declares attacks
/// and blocks — letting them read every projected trade at a glance
/// before committing. Mirrors `update_castable_highlights`.
#[allow(clippy::type_complexity)]
pub fn update_dying_highlights(
    mut commands: Commands,
    view: Res<CurrentView>,
    highlight_assets: Option<Res<CardHighlightAssets>>,
    bf_cards: Query<(Entity, &GameCardId, Option<&DyingHighlight>), With<BattlefieldCard>>,
    // A creature that actually dies keeps its entity while it animates to
    // the graveyard (BattlefieldCard is removed, not despawned — see
    // `sync_game_visuals`), so strip the border from anything that left
    // the battlefield still wearing it.
    left_bf: Query<(Entity, &DyingHighlight), Without<BattlefieldCard>>,
) {
    let Some(assets) = highlight_assets else { return };

    for (entity, h) in &left_bf {
        commands.entity(h.back).despawn();
        commands.entity(h.front).despawn();
        commands.entity(entity).remove::<DyingHighlight>();
    }

    let dying: std::collections::HashSet<crabomination::card::CardId> = view
        .0
        .as_ref()
        .and_then(|cv| cv.combat_preview.as_ref())
        .map(|cp| cp.dying_creatures.iter().copied().collect())
        .unwrap_or_default();

    for (entity, gid, marker) in &bf_cards {
        let should = dying.contains(&gid.0);
        match (should, marker) {
            (true, None) => {
                // Offset between the hover gold (0.001) and castable green
                // (0.0018) borders, and between them in width
                // (`DYING_BORDER_WIDTH`), so a doomed, hovered creature shows
                // its rings nested rather than the top one alone.
                let offset = CARD_THICKNESS / 2.0 + 0.0015;
                let back = commands
                    .spawn((
                        Mesh3d(assets.dying_border_mesh.clone()),
                        MeshMaterial3d(assets.dying_material.clone()),
                        Transform::from_xyz(0.0, 0.0, -offset),
                        Pickable::IGNORE,
                    ))
                    .id();
                let front = commands
                    .spawn((
                        Mesh3d(assets.dying_border_mesh.clone()),
                        MeshMaterial3d(assets.dying_material.clone()),
                        Transform::from_xyz(0.0, 0.0, offset),
                        Pickable::IGNORE,
                    ))
                    .id();
                commands
                    .entity(entity)
                    .insert(DyingHighlight { back, front })
                    .add_children(&[back, front]);
            }
            (false, Some(h)) => {
                commands.entity(h.back).despawn();
                commands.entity(h.front).despawn();
                commands.entity(entity).remove::<DyingHighlight>();
            }
            _ => {}
        }
    }
}

/// Spawn / despawn a violet "can activate now" border around each
/// battlefield permanent the viewer controls that has an ability they could
/// activate right now (`activatable_permanents`). The engine computes the
/// set via a `would_accept` dry-run — so it already honors timing, mana, tap
/// state, target availability, and priority (the list is empty off-priority,
/// and excludes pure mana abilities). This is what makes "crack a fetch land
/// on the opponent's end step" visible: the land glows the moment you receive
/// priority. Mirrors `update_dying_highlights`.
///
/// Suppressed while the targeting cursor is active so the gold valid-target
/// borders own the visuals and a second ring set doesn't z-fight.
#[allow(clippy::type_complexity)]
pub fn update_activatable_highlights(
    mut commands: Commands,
    view: Res<CurrentView>,
    targeting: Res<crate::game::TargetingState>,
    highlight_assets: Option<Res<CardHighlightAssets>>,
    bf_cards: Query<(Entity, &GameCardId, Option<&ActivatableHighlight>), With<BattlefieldCard>>,
    // A permanent that leaves the battlefield (sacrificed fetch land, etc.)
    // keeps its entity briefly while it animates away (BattlefieldCard is
    // removed, not despawned — see `sync_game_visuals`), so strip the border
    // from anything that left the battlefield still wearing it.
    left_bf: Query<(Entity, &ActivatableHighlight), Without<BattlefieldCard>>,
) {
    let Some(assets) = highlight_assets else { return };

    for (entity, h) in &left_bf {
        commands.entity(h.back).despawn();
        commands.entity(h.front).despawn();
        commands.entity(entity).remove::<ActivatableHighlight>();
    }

    let activatable: std::collections::HashSet<crabomination::card::CardId> = if targeting.active {
        Default::default()
    } else {
        view.0
            .as_ref()
            // Face-down permanents the viewer can turn face up (CR 708.5) and
            // planeswalkers with a live loyalty ability glow alongside
            // permanents with an activatable ability.
            .map(|cv| {
                cv.activatable_permanents
                    .iter()
                    .chain(cv.turn_up_able.iter())
                    .chain(cv.activatable_loyalty.iter().map(|(id, _)| id))
                    .copied()
                    .collect()
            })
            .unwrap_or_default()
    };

    for (entity, gid, marker) in &bf_cards {
        let should = activatable.contains(&gid.0);
        match (should, marker) {
            (true, None) => {
                // Offset proud of the hover gold (0.001), dying red (0.0015),
                // and castable green (0.0018) borders; the hover and dying
                // rings are wider, so an activatable, hovered permanent shows
                // every ring nested.
                let offset = CARD_THICKNESS / 2.0 + 0.0021;
                let back = commands
                    .spawn((
                        Mesh3d(assets.border_mesh.clone()),
                        MeshMaterial3d(assets.activatable_material.clone()),
                        Transform::from_xyz(0.0, 0.0, -offset),
                        Pickable::IGNORE,
                    ))
                    .id();
                let front = commands
                    .spawn((
                        Mesh3d(assets.border_mesh.clone()),
                        MeshMaterial3d(assets.activatable_material.clone()),
                        Transform::from_xyz(0.0, 0.0, offset),
                        Pickable::IGNORE,
                    ))
                    .id();
                commands
                    .entity(entity)
                    .insert(ActivatableHighlight { back, front })
                    .add_children(&[back, front]);
            }
            (false, Some(h)) => {
                commands.entity(h.back).despawn();
                commands.entity(h.front).despawn();
                commands.entity(entity).remove::<ActivatableHighlight>();
            }
            _ => {}
        }
    }
}

/// Root marker for the keyboard-shortcut help overlay.
#[derive(Component)]
pub struct ShortcutHelpPanel;

/// The overlay's sections, drawn from `crate::keybinds` at the keys the
/// shortcuts are on now (it was a hand-kept list that had drifted from the
/// handlers), split into two columns of about equal height. A replay has keys
/// of its own, and nothing in it to play.
fn help_columns(binds: &crate::keybinds::Keybinds, replay: bool) -> [Vec<(&'static str, Vec<(String, String)>)>; 2] {
    use crate::keybinds::{help_rows, Section};
    let applies = |s: &Section| match s {
        Section::General => true,
        Section::Replay => replay,
        _ => !replay,
    };
    let sections: Vec<_> =
        Section::ALL.into_iter().filter(applies).map(|s| (s.title(), help_rows(binds, s))).collect();
    if binds.fingers() {
        let rows = crate::keybinds::TOUCH_ROWS.iter().map(|(what, does)| (what.to_string(), does.to_string()));
        return [vec![("Fingers", rows.collect())], Vec::new()];
    }
    if let Some(make) = binds.pad() {
        let mut rows = crate::keybinds::pad_rows(make);
        let more = rows.split_off(rows.len().div_ceil(2));
        return [vec![("Pointer and cards", rows)], vec![("Shortcuts", more)]];
    }
    // A section costs its rows plus a header line.
    let total: usize = sections.iter().map(|(_, r)| r.len() + 1).sum();
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut height = 0;
    for section in sections {
        if height * 2 < total {
            height += section.1.len() + 1;
            left.push(section);
        } else {
            right.push(section);
        }
    }
    [left, right]
}

/// Toggle the keyboard-shortcut overlay on F1 or `?` (Shift+/); Esc (or
/// the same keys) closes it. Stateless — the panel entity *is* the open
/// flag, so there's nothing to fall out of sync if `OnExit(InGame)`
/// despawns the overlay while it's up.
pub fn toggle_shortcut_help(
    mut commands: Commands,
    keyboard: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::keybinds::Keybinds>,
    ui_fonts: Res<UiFonts>,
    esc: Res<crate::systems::esc::EscFocus>,
    replay: Option<Res<crate::replay::Replay>>,
    button: Query<&Interaction, (Changed<Interaction>, With<crate::systems::game_ui::HelpButton>)>,
    existing: Query<Entity, With<ShortcutHelpPanel>>,
) {
    let shift = keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
    let open_key = binds.just_pressed(&keyboard, crate::keybinds::Action::ToggleHelp)
        || (shift && keyboard.just_pressed(KeyCode::Slash))
        || button.iter().any(|i| *i == Interaction::Pressed);

    if let Ok(panel) = existing.single() {
        // F1 / `?` close it without consulting `EscFocus`, so the toggle
        // key and the arbitrated dismiss key stay separate.
        if open_key || esc.owns(crate::systems::esc::EscSurface::ShortcutHelp) {
            commands.entity(panel).despawn();
        }
    } else if open_key {
        spawn_shortcut_help(&mut commands, &ui_fonts, &binds, replay.is_some());
    }
}

/// Build the centered shortcut panel: a dimmed scrim over a two-column
/// reference grid. Tagged `InGameRoot` so it's cleaned up on exit even if
/// left open.
pub(crate) fn spawn_shortcut_help(
    commands: &mut Commands,
    ui_fonts: &UiFonts,
    binds: &crate::keybinds::Keybinds,
    replay: bool,
) {
    let tf = |s: f32| ui_fonts.tf(s);
    let columns = help_columns(binds, replay);
    let pad = binds.pad();
    use crate::keybinds::Action;

    commands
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
            ShortcutHelpPanel,
            GlobalZIndex(theme::layer::MODAL),
            crate::systems::game_ui::InGameRoot,
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(22.0)),
                    row_gap: Val::Px(14.0),
                    border_radius: BorderRadius::all(theme::RADIUS_PANEL),
                    // Taller than a small window.
                    max_height: Val::Percent(100.0),
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
                bevy::ui_widgets::ScrollArea,
                BackgroundColor(theme::panel_bg()),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new(if binds.fingers() {
                        "Playing by Touch"
                    } else if pad.is_some() {
                        "Controller"
                    } else {
                        "Keyboard Shortcuts"
                    }),
                    ui_fonts.title(22.0),
                    TextColor(theme::ACCENT_GOLD),
                ));
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(32.0),
                        align_items: AlignItems::FlexStart,
                        ..default()
                    })
                    .with_children(|cols| {
                        for chunk in &columns {
                            cols.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                // At 12 the longer column ran off a window 900 high.
                                row_gap: Val::Px(8.0),
                                min_width: Val::Px(360.0),
                                ..default()
                            })
                            .with_children(|col| {
                                for (header, rows) in chunk {
                                    col.spawn((
                                        Text::new(*header),
                                        tf(14.0),
                                        TextColor(theme::ACCENT_BLUE),
                                    ));
                                    for (key, desc) in rows {
                                        col.spawn(Node {
                                            flex_direction: FlexDirection::Row,
                                            column_gap: Val::Px(10.0),
                                            align_items: AlignItems::Center,
                                            ..default()
                                        })
                                        .with_children(|row| {
                                            row.spawn(Node {
                                                // "Tab · arrows · WASD" is the widest key.
                                                min_width: Val::Px(156.0),
                                                ..default()
                                            })
                                            .with_children(|kc| {
                                                kc.spawn((
                                                    Text::new(key.clone()),
                                                    tf(13.0),
                                                    TextColor(theme::ACCENT_YELLOW),
                                                ));
                                            });
                                            row.spawn((
                                                Text::new(desc.clone()),
                                                tf(13.0),
                                                TextColor(theme::text_body()),
                                            ));
                                        });
                                    }
                                }
                            });
                        }
                    });

                // Card-border colour legend — documents the 3-D highlight
                // vocabulary, and pairs every colour with a label so it
                // reads without relying on hue alone. Swatches are hollow
                // (a coloured border) to mirror the on-card highlight.
                // The frames themselves: `card::mesh`.
                panel.spawn((Text::new("Card borders"), tf(14.0), TextColor(theme::ACCENT_BLUE)));
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(20.0),
                        row_gap: Val::Px(6.0),
                        ..default()
                    })
                    .with_children(|legend| {
                        for (tone, label) in [
                            (Tone::Castable, "Castable now"),
                            (Tone::AltCastable, "Dash / pitch / kicker"),
                            (Tone::Dying, "Will die in combat"),
                            (Tone::Activatable, "Has an ability to use"),
                            (Tone::Hover, "Hover / target"),
                        ] {
                            legend
                                .spawn(Node {
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(7.0),
                                    ..default()
                                })
                                .with_children(|row| {
                                    row.spawn((
                                        Node {
                                            width: Val::Px(16.0),
                                            height: Val::Px(16.0),
                                            border: UiRect::all(Val::Px(2.5)),
                                            ..default()
                                        },
                                        BorderColor::all(tone.color()),
                                        BackgroundColor(Color::NONE),
                                    ));
                                    let dashed = matches!(tone, Tone::AltCastable | Tone::Dying) && ColorMode::now().friendly;
                                    let label = if dashed { format!("{label} (dashed)") } else { label.to_string() };
                                    row.spawn((Text::new(label), tf(13.0), TextColor(theme::text_body())));
                                });
                        }
                    });

                // Player stat-chip colours: six families, one meaning each
                // (`ChipFamily`). Filled swatches, as the chips are.
                panel.spawn((Text::new("Player chips"), tf(14.0), TextColor(theme::ACCENT_BLUE)));
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(20.0),
                        row_gap: Val::Px(6.0),
                        ..default()
                    })
                    .with_children(|legend| {
                        for family in crate::systems::game_ui::ChipFamily::ALL {
                            legend
                                .spawn(Node {
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(7.0),
                                    ..default()
                                })
                                .with_children(|row| {
                                    row.spawn((
                                        Node {
                                            width: Val::Px(16.0),
                                            height: Val::Px(16.0),
                                            border_radius: BorderRadius::all(Val::Px(3.0)),
                                            ..default()
                                        },
                                        BackgroundColor(family.background()),
                                    ));
                                    row.spawn((Text::new(family.label()), tf(13.0), TextColor(theme::text_body())));
                                });
                        }
                    });

                if binds.fingers() {
                    return;
                }
                panel.spawn((
                    Text::new(format!("Press {}, or {} to close", if pad.is_some() { binds.label(Action::ToggleHelp) } else { "F1, ?".into() }, binds.esc())),
                    tf(12.0),
                    TextColor(theme::text_muted()),
                ));
            });
        });
}

/// Standard Magic card aspect ratio (height / width).
const CARD_ASPECT_RATIO: f32 = 88.0 / 63.0;
const POPUP_WIDTH: f32 = 340.0;
const POPUP_HEIGHT: f32 = POPUP_WIDTH * CARD_ASPECT_RATIO;

#[allow(clippy::too_many_arguments)]
pub fn peek_popup(
    mut commands: Commands,
    keyboard: Res<ButtonInput<KeyCode>>,
    hovered_cards: Query<(&CardFrontTexture, Option<&GameCardId>), (With<Card>, With<CardHovered>)>,
    ui_cards: crate::systems::ui_card_hover::UiCardSources,
    card_names: Res<crate::game::CardNames>,
    view: Res<CurrentView>,
    existing_popup: Query<(Entity, &PeekPopup)>,
    asset_server: Res<AssetServer>,
    ui_fonts: Res<UiFonts>,
    mut rulings: ResMut<rulings::Rulings>,
    art: Option<Res<scryfall::CardArtDir>>,
) {
    let alt_held = keyboard.pressed(KeyCode::AltLeft) || keyboard.pressed(KeyCode::AltRight);
    // A card a UI node names (a decision modal's, the stack panel's) first:
    // it sits over the table.
    let hovered = ui_cards.hovered()
        .map(|(card, _)| (card.path.clone(), Some(card.name.clone()), card.id))
        .or_else(|| {
            let (texture, id) = hovered_cards.iter().next()?;
            Some((texture.0.clone(), id.map(|g| card_names.get(g.0)), id.map(|g| g.0)))
        })
        .filter(|_| alt_held);

    let Some((front_path, name, card_id)) = hovered else {
        for (entity, _) in &existing_popup {
            commands.entity(entity).despawn();
        }
        return;
    };
    // Same card already showing, and nothing has happened in the game.
    let showing = existing_popup.single().ok();
    if showing.is_some_and(|(_, popup)| popup.path == front_path) && !view.is_changed() && !rulings.is_changed() {
        return;
    }

    // The catalog knows whether this card has a back face (MDFC/TDFC) and
    // supplies the rules-text lines — both keyed by the card's name.
    let def = name.as_deref().and_then(crabomination::catalog::lookup_by_name);
    // The other face: the front, when it is the back that shows.
    let back_path = def.as_ref().and_then(|d| Some((d, d.back_face.as_ref()?))).map(|(front, back)| {
        if front_path == scryfall::card_back_face_asset_path(back.name) {
            scryfall::card_front_asset_path(front.name)
        } else {
            scryfall::card_back_face_asset_path(back.name)
        }
    });
    let permanent = card_id.zip(view.0.as_ref()).and_then(|(id, cv)| cv.battlefield.iter().find(|p| p.id == id));
    let info = name.as_deref().map(|n| card_info_lines(n, permanent)).unwrap_or_default();
    let mut now = permanent.zip(view.0.as_ref()).map(|(pv, cv)| crate::systems::inspector::now_lines(cv, pv)).unwrap_or_default();
    // Why a card in hand can't be played, over its text.
    now.extend(card_id.zip(view.0.as_ref()).and_then(|(id, cv)| crate::systems::why_not::line(cv, id)));

    // Asking marks nothing: an answer does.
    let asked = name.as_deref().zip(art.as_deref());
    let said = asked.map_or(rulings::Shown::Nothing, |(name, art)| rulings.bypass_change_detection().on(name, art));

    // A different card under a still-held Alt, or the same one with something
    // new to say, rebuilds the popup.
    if let Some((entity, popup)) = showing {
        if popup.path == front_path && popup.info == info && popup.now == now && popup.rulings == said {
            return;
        }
        commands.entity(entity).despawn();
    }

    let texture: Handle<Image> = asset_server.load(&front_path);
    // Full-screen overlay, flex-centered, with dim background.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                column_gap: Val::Px(16.0),
                ..default()
            },
            BackgroundColor(theme::OVERLAY_BG_LIGHT),
            Pickable::IGNORE,
            PeekPopup { path: front_path, info: info.clone(), now: now.clone(), rulings: said.clone() },
            // Above `MODAL`: reading a card has to work from inside a
            // decision prompt (the Alt-peek-in-modals backlog item).
            GlobalZIndex(theme::layer::CARD_PEEK),
        ))
        .with_children(|parent| {
            let sideways = name.as_deref().is_some_and(crate::card::oracle::reads_sideways);
            spawn_card_image(parent, texture, Node::default(), (POPUP_WIDTH, POPUP_HEIGHT, 0.0), sideways, ());
            // Double-faced card: show the other face alongside, so the
            // battlefield/opponent side of a DFC is finally readable.
            if let Some(back_path) = back_path {
                let back_texture: Handle<Image> = asset_server.load(&back_path);
                parent.spawn((
                    ImageNode {
                        image: back_texture,
                        ..default()
                    },
                    Node {
                        width: Val::Px(POPUP_WIDTH),
                        height: Val::Px(POPUP_HEIGHT),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
            // Rules-text panel — the big peek is the one place with room
            // for the full type line / keyword reminders, and cards render
            // art-only, so surface them here too (not just on the small
            // cursor-side preview), with the inspector under them.
            let panel = Node {
                flex_shrink: 0.0,
                max_height: Val::Px(POPUP_HEIGHT),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(4.0),
                overflow: Overflow::clip_y(),
                border_radius: BorderRadius::all(theme::RADIUS_PANEL),
                ..default()
            };
            // What was ruled on it goes under that, as far down as there is room.
            let beside = Node {
                width: Val::Px(if said == rulings::Shown::Nothing { 300.0 } else { 360.0 }),
                max_height: Val::Percent(96.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                ..default()
            };
            parent.spawn((beside, Pickable::IGNORE)).with_children(|parent| {
                spawn_card_notes(parent, &ui_fonts, panel, 13.0, info, now);
                rulings::spawn(parent, &ui_fonts, &said);
            });
        });
}

/// Marker for the automatic hover card-zoom preview (Arena-style). Stores
/// the asset path and info lines currently shown so `hover_card_preview` can
/// tell when the hovered card or its live notes changed (→ rebuild) versus
/// merely moved (→ reposition the existing node).
#[derive(Component)]
pub struct HoverCardPreview {
    path: String,
    /// The notes are beside the art: under it they went off a low window.
    beside: bool,
    /// The info lines under the art. Live ones (commander damage dealt)
    /// change while the same card stays hovered.
    info: Vec<(String, bool)>,
    /// The inspector's lines under them: what the permanent is now
    /// (`inspector::now_lines`).
    now: Vec<NowLine>,
}

/// A card image `w`×`h` UI px as printed (portrait), its box `node` (whose
/// width and height this sets) carrying `extra`. A card that
/// [`reads_sideways`](crate::card::oracle::reads_sideways) — a split card, a
/// Room, a battle — takes the landscape box `h`×`w` and lies in it turned a
/// quarter clockwise, so its text reads left to right. `border` is the box's
/// border width, which the turned image fits inside.
pub(crate) fn spawn_card_image(
    parent: &mut ChildSpawnerCommands,
    texture: Handle<Image>,
    mut node: Node,
    (w, h, border): (f32, f32, f32),
    sideways: bool,
    extra: impl Bundle,
) {
    if !sideways {
        node.width = Val::Px(w);
        node.height = Val::Px(h);
        parent.spawn((node, ImageNode { image: texture, ..default() }, Pickable::IGNORE, extra));
        return;
    }
    node.width = Val::Px(h);
    node.height = Val::Px(w);
    parent.spawn((node, Pickable::IGNORE, extra)).with_children(|card| {
        // Laid out portrait, centred in the landscape box, then turned.
        let (iw, ih) = (w - 2.0 * border, h - 2.0 * border);
        card.spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(iw),
                height: Val::Px(ih),
                left: Val::Px((ih - iw) / 2.0),
                top: Val::Px((iw - ih) / 2.0),
                ..default()
            },
            ImageNode { image: texture, ..default() },
            UiTransform { rotation: Rot2::degrees(90.0), ..UiTransform::IDENTITY },
            Pickable::IGNORE,
        ));
    });
}

pub(crate) const HOVER_PREVIEW_WIDTH: f32 = 230.0;
pub(crate) const HOVER_PREVIEW_HEIGHT: f32 = HOVER_PREVIEW_WIDTH * CARD_ASPECT_RATIO;
/// Gap kept between the preview and both what it previews and the viewport
/// edges.
pub(crate) const HOVER_PREVIEW_MARGIN: f32 = 16.0;

/// Top-left (x, y) in UI px for a `pw × ph` preview beside `target`, the
/// hovered thing's on-screen rect in UI px. It sits on whichever side of the
/// target has more room — clear of all of it wherever that side fits the
/// preview — vertically centred on it, and clamped so the whole preview
/// stays on screen. Beside the cursor instead, it covered the half of the
/// card the cursor wasn't on.
pub(crate) fn preview_beside(target: Rect, win: Vec2, pw: f32, ph: f32, margin: f32) -> (f32, f32) {
    let x_max = (win.x - pw - margin).max(margin);
    let x = if win.x - target.max.x >= target.min.x {
        (target.max.x + margin).clamp(margin, x_max)
    } else {
        (target.min.x - margin - pw).clamp(margin, x_max)
    };
    let y_max = (win.y - ph - margin).max(margin);
    let y = (target.center().y - ph * 0.5).clamp(margin, y_max);
    (x, y)
}

/// The on-screen rect, in UI px, of the card whose transform is `card`:
/// the bounds of its four projected corners. `None` when a corner doesn't
/// project.
pub(crate) fn card_screen_rect(camera: &Camera, eye: &GlobalTransform, ui_scale: &UiScale, card: &GlobalTransform) -> Option<Rect> {
    let (w, h) = (crate::card::CARD_WIDTH / 2.0, crate::card::CARD_HEIGHT / 2.0);
    let mut rect: Option<Rect> = None;
    for corner in [Vec3::new(-w, -h, 0.0), Vec3::new(w, -h, 0.0), Vec3::new(-w, h, 0.0), Vec3::new(w, h, 0.0)] {
        let at = theme::project_to_ui(camera, eye, ui_scale, card.transform_point(corner))?;
        rect = Some(rect.map_or(Rect::from_center_size(at, Vec2::ZERO), |r| r.union_point(at)));
    }
    rect
}

/// Rules-text lines for the hover preview's info panel, by card name.
/// Since cards render art-only (no printed text box), this is where a player
/// learns what a hovered card actually does: its printed Oracle text
/// (`card::oracle`) with a reminder for each keyword ("Menace — can only be
/// blocked by two or more creatures."), or — for a card the Oracle table
/// doesn't hold — its abilities phrased from the catalog. Returns
/// `(text, is_reminder)` pairs; reminder lines render dimmer. Empty when
/// the name isn't in the catalog (fictional placeholders).
fn hover_info_lines(name: &str) -> Vec<(String, bool)> {
    // A double-faced card shown on its back face reads as the back face.
    let Some(def) = crate::systems::inspector::printed_face(name) else {
        return Vec::new();
    };
    match crate::card::oracle::printed(name) {
        Some(faces) => printed_lines(faces, &def),
        None => phrased_lines(&def),
    }
}

/// The info lines for a card the Oracle table holds: each face's type line
/// (dimmed) and rules text as printed — both halves of a split or adventure
/// card, each under its name and cost — then the reminder for every keyword
/// the printed text names without explaining.
fn printed_lines(faces: &[crate::card::oracle::OracleFace], def: &crabomination::card::CardDefinition) -> Vec<(String, bool)> {
    let mut lines: Vec<(String, bool)> = Vec::new();
    for face in faces {
        if faces.len() > 1 {
            lines.push((format!("{} {}", face.name, face.cost).trim_end().to_string(), false));
        }
        let type_line = match face.stats {
            "" => face.type_line.to_string(),
            stats => format!("{}  ·  {stats}", face.type_line),
        };
        lines.push((type_line, true));
        lines.extend(face.paragraphs().map(|p| (p.to_string(), false)));
    }
    for kw in &def.keywords {
        let label = crate::systems::counter_tooltip::keyword_label(kw);
        let explained = faces.iter().flat_map(|f| f.paragraphs()).any(|p| p.contains(&format!("{label} (")));
        if let Some(reminder) = crate::systems::counter_tooltip::keyword_reminder(kw)
            && !explained
        {
            lines.push((format!("{label} — {reminder}"), true));
        }
    }
    lines
}

/// The info lines for a token the catalog can't name (a Goblin, a Soldier):
/// its type line and stats, its keywords, then its abilities as the engine
/// labels them.
fn token_lines(pv: &crabomination::net::PermanentView) -> Vec<(String, bool)> {
    let types: Vec<String> = pv.card_types.iter().map(|t| format!("{t:?}")).collect();
    let mut type_line = format!("Token {}", types.join(" "));
    if !pv.creature_types.is_empty() {
        type_line.push_str(" — ");
        type_line.push_str(&pv.creature_types.join(" "));
    }
    if pv.is_creature() {
        type_line.push_str(&format!("  ·  {}/{}", pv.base_power, pv.base_toughness));
    }
    let mut lines = vec![(type_line, true)];
    for kw in &pv.keywords {
        let label = crate::systems::counter_tooltip::keyword_label(kw);
        lines.push(match crate::systems::counter_tooltip::keyword_reminder(kw) {
            Some(reminder) => (format!("{label} — {reminder}"), false),
            None => (label, false),
        });
    }
    let abilities = pv.static_ability_labels.iter().chain(&pv.triggered_ability_labels).chain(&pv.activated_ability_labels);
    lines.extend(abilities.map(|a| (a.clone(), false)));
    lines
}

/// The info lines for the card `name`, falling back to what the view says of
/// it when it is a token the catalog doesn't hold.
fn card_info_lines(name: &str, permanent: Option<&crabomination::net::PermanentView>) -> Vec<(String, bool)> {
    match (hover_info_lines(name), permanent) {
        (lines, Some(pv)) if lines.is_empty() && pv.is_token => token_lines(pv),
        (lines, _) => lines,
    }
}

/// The info lines for a card the Oracle table doesn't hold (a token, a card
/// newer than the table): the type line, keyword reminders, and each ability
/// phrased from its shape.
fn phrased_lines(def: &crabomination::card::CardDefinition) -> Vec<(String, bool)> {
    let mut lines: Vec<(String, bool)> = Vec::new();
    let types = def
        .card_types
        .iter()
        .map(|t| format!("{t:?}"))
        .collect::<Vec<_>>()
        .join(" ");
    let subtypes = def
        .subtypes
        .creature_types
        .iter()
        .map(|t| t.label())
        .collect::<Vec<_>>()
        .join(" ");
    let mut type_line = if subtypes.is_empty() {
        types
    } else {
        format!("{types} — {subtypes}")
    };
    if def.is_creature() {
        type_line.push_str(&format!("  ·  {}/{}", def.power, def.toughness));
    }
    if !type_line.is_empty() {
        lines.push((type_line, false));
    }
    for kw in &def.keywords {
        let label = crate::systems::counter_tooltip::keyword_label(kw);
        match crate::systems::counter_tooltip::keyword_reminder(kw) {
            Some(reminder) => lines.push((format!("{label} — {reminder}"), true)),
            None => lines.push((label, true)),
        }
    }
    // CR 702.139c — surface the companion's deck-construction restriction.
    if let Some(rule) = &def.companion {
        let text = crate::systems::counter_tooltip::companion_restriction_text(rule);
        lines.push((format!("Companion — {text}"), true));
    }
    // Oracle-ish ability text (roadmap Tier 8): statics carry printed
    // descriptions; triggered/activated/loyalty abilities are phrased from
    // their event + effect shapes. Empty phrasings are skipped.
    for sa in &def.static_abilities {
        if !sa.description.is_empty() {
            lines.push((sa.description.to_string(), true));
        }
    }
    for ta in &def.triggered_abilities {
        let body = ta.effect.effect_short_text();
        if body.is_empty() {
            continue;
        }
        lines.push((format!("{} {body}.", event_phrase(&ta.event)), true));
    }
    for aa in &def.activated_abilities {
        let body = aa.effect.effect_short_text();
        if body.is_empty() {
            continue;
        }
        let mut cost = Vec::new();
        let mana = aa.mana_cost.summary();
        if !mana.is_empty() {
            cost.push(mana);
        }
        if aa.tap_cost {
            cost.push("{T}".into());
        }
        if aa.life_cost > 0 {
            cost.push(format!("Pay {} life", aa.life_cost));
        }
        if aa.x_life_cost {
            cost.push("Pay X life".into());
        }
        if aa.sac_cost {
            cost.push("Sacrifice this".into());
        }
        if aa.exile_self_cost {
            cost.push("Exile this from your graveyard".into());
        }
        if cost.is_empty() {
            cost.push("{0}".into());
        }
        let mut line = format!("{}: {body}.", cost.join(", "));
        // Surface the zone / timing restrictions the cost line alone hides
        // (Unearth, Renew, the SOS graveyard-return cycle, …).
        if aa.from_graveyard && !aa.exile_self_cost {
            line.push_str(" (from your graveyard)");
        }
        if aa.sorcery_speed {
            line.push_str(" (sorcery speed only)");
        }
        lines.push((line, true));
    }
    for la in &def.loyalty_abilities {
        let body = la.effect.effect_short_text();
        if body.is_empty() {
            continue;
        }
        let cost = if la.x_cost {
            "−X".to_string()
        } else {
            format!("{:+}", la.loyalty_cost)
        };
        lines.push((format!("[{cost}]: {body}."), true));
    }
    if !def.is_permanent() {
        let body = def.effect.effect_short_text();
        if !body.is_empty() {
            lines.push((first_upper(&body), true));
        }
    }
    lines
}

/// Phrase a trigger's firing condition ("When this enters," …). Covers the
/// common event kinds; falls back to a generic "Triggered ability:".
fn event_phrase(spec: &crabomination::card::EventSpec) -> String {
    use crabomination::effect::{EventKind as K, EventScope as S};
    let self_src = matches!(spec.scope, S::SelfSource);
    match &spec.kind {
        K::EntersBattlefield if self_src => "When this enters,".into(),
        K::EntersBattlefield => "Whenever a permanent enters,".into(),
        K::CreatureDied if self_src => "When this dies,".into(),
        K::CreatureDied => "Whenever a creature dies,".into(),
        K::Attacks if self_src => "Whenever this attacks,".into(),
        K::Attacks => "Whenever a creature attacks,".into(),
        K::Blocks => "Whenever this blocks,".into(),
        K::DealsCombatDamageToPlayer if self_src => {
            "Whenever this deals combat damage to a player,".into()
        }
        K::DealsCombatDamageToPlayer => {
            "Whenever a creature you control deals combat damage to a player,".into()
        }
        // Niv-Mizzet, Visionary — the source-and-opponent scope reads as
        // "a source you control deals noncombat damage to an opponent".
        K::PlayerDealtNoncombatDamage
            if matches!(spec.scope, S::YourSourceDamagedOpponent) =>
        {
            "Whenever a source you control deals noncombat damage to an opponent,".into()
        }
        K::PlayerDealtNoncombatDamage => {
            "Whenever a player is dealt noncombat damage,".into()
        }
        K::SpellCast if self_src => "When you cast this spell,".into(),
        K::SpellCast => "Whenever a spell is cast,".into(),
        K::CardDrawn => "Whenever a card is drawn,".into(),
        K::LandPlayed => "Whenever a land enters,".into(),
        K::LifeGained if matches!(spec.scope, S::OpponentControl) => {
            "Whenever an opponent gains life,".into()
        }
        K::LifeGained => "Whenever life is gained,".into(),
        K::LifeLost if matches!(spec.scope, S::OpponentControl) => {
            "Whenever an opponent loses life,".into()
        }
        K::LifeLost => "Whenever a player loses life,".into(),
        K::YouAttack => "Whenever you attack,".into(),
        K::AttacksAndIsntBlocked if self_src => "Whenever this attacks and isn't blocked,".into(),
        K::DealsCombatDamageToCreature => "Whenever this deals combat damage to a creature,".into(),
        K::DealtDamage if self_src => "Whenever this is dealt damage,".into(),
        K::CreatureOrArtifactDied => "Whenever a creature or artifact you control dies,".into(),
        K::ScriedOrSurveiled if self_src => "Whenever you scry or surveil,".into(),
        K::Proliferated => "Whenever you proliferate,".into(),
        K::AnyCounterAdded if self_src => "Whenever a counter is put on this,".into(),
        K::StepBegins(step) => format!("At the beginning of {step:?},").to_lowercase().replacen("at", "At", 1),
        K::TurnedFaceUp => "When this is turned face up,".into(),
        K::Transformed => "When this transforms,".into(),
        _ => "Triggered ability:".into(),
    }
}

/// Uppercase the first character (effect phrasings are lowercase fragments).
fn first_upper(s: &str) -> String {
    let mut cs = s.chars();
    match cs.next() {
        Some(c) => c.to_uppercase().collect::<String>() + cs.as_str(),
        None => String::new(),
    }
}

/// How long the pointer rests on a card before its preview opens: sweeping
/// across the table would otherwise flash one up for every card it crossed.
const HOVER_DWELL: f32 = 0.3;
/// A preview that was up less than this long ago still counts as up: the
/// next card's opens at once and without a fade, so reading along a row of
/// cards isn't held up by the dwell.
const HOVER_WARM: f32 = 0.25;
/// How long a preview that opens cold takes to fade in.
const HOVER_FADE_IN: f32 = 0.12;

/// Where the pointer has been resting, for [`HOVER_DWELL`] / [`HOVER_WARM`].
#[derive(Default)]
pub struct HoverDwell {
    /// The card under the pointer (art path, id) and when it got there.
    resting: Option<(String, Option<crabomination::card::CardId>, f32)>,
    /// The last time a preview was on screen.
    last_shown: Option<f32>,
}

impl HoverDwell {
    /// Whether the preview for `card` (the card under the pointer, if any)
    /// shows at `now`: `None` while the pointer is still settling, else
    /// whether a preview opened now should fade in (from nothing) rather
    /// than appear at once (taking over from one that was up).
    fn step(&mut self, card: Option<(&str, Option<crabomination::card::CardId>)>, now: f32) -> Option<bool> {
        let warm = self.last_shown.is_some_and(|t| now - t <= HOVER_WARM);
        let Some((path, id)) = card else {
            self.resting = None;
            return None;
        };
        let since = match &self.resting {
            Some((p, i, since)) if p == path && *i == id => *since,
            _ => {
                self.resting = Some((path.to_string(), id, now));
                now
            }
        };
        if !warm && now - since < HOVER_DWELL {
            return None;
        }
        self.last_shown = Some(now);
        Some(!warm)
    }
}

/// A hover preview opening cold: [`fade_in_hover_preview`] ramps its
/// opacity up over [`HOVER_FADE_IN`].
#[derive(Component)]
pub struct PreviewFadeIn {
    started: f32,
}

/// Bevy system (`PostUpdate`): fade a freshly opened hover preview in.
pub fn fade_in_hover_preview(
    mut commands: Commands,
    time: Res<Time<Real>>,
    previews: Query<(Entity, &PreviewFadeIn)>,
    children: Query<&Children>,
    mut paint: Query<crate::systems::focus::FadePaint>,
) {
    let now = time.elapsed_secs();
    for (root, fade) in &previews {
        let t = ((now - fade.started) / HOVER_FADE_IN).clamp(0.0, 1.0);
        let factor = t * t * (3.0 - 2.0 * t);
        crate::systems::focus::fade_subtree(&mut commands, root, factor, &children, &mut paint);
        if t >= 1.0 {
            commands.entity(root).try_remove::<PreviewFadeIn>();
        }
    }
}

/// Arena-style automatic card-zoom preview: while a card is hovered (and Alt
/// isn't held — Alt drives the centered detailed peek + counter tooltip in
/// `peek_popup` / `update_alt_tooltip`), show an enlarged copy of its face
/// beside it without dimming the board, plus its rules text. The card is a
/// table card or one a UI node names (`ui_card_hover`: the stack panel, the
/// log, a decision modal); the UI one wins, since it sits over the table.
/// It opens once the pointer has rested [`HOVER_DWELL`] and fades in.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn hover_card_preview(
    mut commands: Commands,
    (keyboard, binds, abilities): (Res<ButtonInput<KeyCode>>, Res<crate::keybinds::Keybinds>, Res<crate::game::AbilityMenuState>),
    time: Res<Time<Real>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    hovered_cards: Query<(&CardFrontTexture, Option<&GameCardId>, &GlobalTransform), (With<Card>, With<CardHovered>)>,
    ui_cards: crate::systems::ui_card_hover::UiCardSources,
    camera: Query<(&Camera, &GlobalTransform), With<crate::MainCamera>>,
    card_names: Res<crate::game::CardNames>,
    view: Res<CurrentView>,
    asset_server: Res<AssetServer>,
    ui_fonts: Res<UiFonts>,
    mut existing: Query<(Entity, &mut Node, &HoverCardPreview, &ComputedNode)>,
    ui_scale: Res<UiScale>,
    mut dwell: Local<HoverDwell>,
    mut info_cache: Local<Option<PreviewNotes>>,
) {
    let alt_held = keyboard.pressed(KeyCode::AltLeft) || keyboard.pressed(KeyCode::AltRight);
    let despawn_all = |commands: &mut Commands, existing: &Query<(Entity, &mut Node, &HoverCardPreview, &ComputedNode)>| {
        for (e, ..) in existing.iter() {
            commands.entity(e).despawn();
        }
    };

    let Ok(window) = windows.single() else {
        despawn_all(&mut commands, &existing);
        return;
    };

    // The card under the pointer: art, name, id, and the rect to sit
    // beside — a UI card's node, or a table card's projection (the cursor
    // if it doesn't project). None with Alt held or the pointer outside.
    let hovered = window.cursor_position().filter(|_| !alt_held && !ui_cards.on_large()).and_then(|cursor| {
        if let Some((card, rect)) = ui_cards.hovered() {
            return Some((card.path.clone(), Some(card.name.clone()), card.id, rect));
        }
        // What there is to do with it is open beside it, and would be covered.
        if abilities.card_id.is_some() {
            return None;
        }
        let (texture, card_id, at) = hovered_cards.iter().next()?;
        let card_id = card_id.map(|g| g.0);
        let target = camera
            .single()
            .ok()
            .and_then(|(camera, eye)| card_screen_rect(camera, eye, &ui_scale, at))
            .unwrap_or_else(|| Rect::from_center_size(cursor / ui_scale.0, Vec2::ZERO));
        Some((texture.0.clone(), card_id.map(|id| card_names.get(id)), card_id, target))
    });
    let now = time.elapsed_secs();
    let Some(fade) = dwell.step(hovered.as_ref().map(|(path, _, id, _)| (path.as_str(), *id)), now) else {
        despawn_all(&mut commands, &existing);
        return;
    };
    let Some((path, name, card_id, target)) = hovered else { return };
    let fade_from = fade.then_some(now);

    // The notes change only with the hovered card or the game view: built
    // once per either, not every frame the pointer rests — each build looks
    // the card up in the catalog (a full `CardDefinition`) twice.
    if let Some(notes) = info_cache.as_ref()
        && notes.path == path
        && notes.name == name
        && notes.card_id == card_id
        && !view.is_changed()
        && !card_names.is_changed()
    {
        let (info, now) = (notes.info.clone(), notes.now.clone());
        let sideways = notes.name.as_deref().is_some_and(crate::card::oracle::reads_sideways);
        place_hover_preview(&mut commands, &mut existing, &asset_server, &ui_fonts, &ui_scale, window, target, path, sideways, info, now, fade_from);
        return;
    }
    let permanent = card_id.zip(view.0.as_ref()).and_then(|(id, cv)| cv.battlefield.iter().find(|p| p.id == id));
    let mut info = name.as_deref().map(|n| card_info_lines(n, permanent)).unwrap_or_default();
    // Double-faced cards: the other face is on the Alt peek — say so here,
    // since this small preview only shows the front.
    if name
        .as_deref()
        .and_then(crabomination::catalog::lookup_by_name)
        .is_some_and(|d| d.back_face.is_some())
    {
        info.push((format!("Double-faced — hold {} to see both faces.", binds.large_view()), true));
    }
    // CR 903.10a — a hovered commander (battlefield or command zone) lists
    // the commander damage it has dealt each other player.
    if let (Some(id), Some(name), Some(cv)) = (card_id, name.as_deref(), view.0.as_ref()) {
        info.extend(crate::systems::commander_ui::commander_hover_lines(cv, id, name));
    }
    // What a permanent is now, and what the viewer can do with it.
    let mut now = permanent.zip(view.0.as_ref()).map(|(pv, cv)| crate::systems::inspector::now_lines(cv, pv)).unwrap_or_default();
    // Why a card in hand can't be played, over its text.
    now.extend(card_id.zip(view.0.as_ref()).and_then(|(id, cv)| crate::systems::why_not::line(cv, id)));
    let sideways = name.as_deref().is_some_and(crate::card::oracle::reads_sideways);
    *info_cache = Some(PreviewNotes { path: path.clone(), name, card_id, info: info.clone(), now: now.clone() });
    place_hover_preview(&mut commands, &mut existing, &asset_server, &ui_fonts, &ui_scale, window, target, path, sideways, info, now, fade_from);
}

/// The notes last built for the hover preview, and the card they were built
/// for.
pub struct PreviewNotes {
    path: String,
    name: Option<String>,
    card_id: Option<crabomination::card::CardId>,
    info: Vec<(String, bool)>,
    now: Vec<NowLine>,
}

/// Put the hover preview for the card art at `path` with its `info` notes
/// and the inspector's `now` lines beside `target` (UI px) — moving the one
/// that is up if it already shows exactly this, rebuilding it otherwise. A
/// preview built fades in from `fade_from` when there is one.
#[allow(clippy::too_many_arguments)]
fn place_hover_preview(
    commands: &mut Commands,
    existing: &mut Query<(Entity, &mut Node, &HoverCardPreview, &ComputedNode)>,
    asset_server: &AssetServer,
    ui_fonts: &UiFonts,
    ui_scale: &UiScale,
    window: &Window,
    target: Rect,
    path: String,
    sideways: bool,
    info: Vec<(String, bool)>,
    now: Vec<NowLine>,
    fade_from: Option<f32>,
) {
    let shown = existing.single_mut().ok();
    let same = shown.as_ref().is_some_and(|(_, _, marker, _)| marker.path == path && marker.info == info && marker.now == now);
    // A split card, Room or battle previews landscape (`spawn_card_image`).
    let (width, art_h) = if sideways {
        (HOVER_PREVIEW_HEIGHT, HOVER_PREVIEW_WIDTH)
    } else {
        (HOVER_PREVIEW_WIDTH, HOVER_PREVIEW_HEIGHT)
    };
    // The column's height, so the anchor keeps all of it on screen: measured
    // once it has been laid out, estimated the frame it is built (a line
    // wraps about every 30 characters at this width).
    let height = match &shown {
        Some((.., computed)) if same && computed.size().y > 0.0 => computed.size().y * computed.inverse_scale_factor(),
        _ if info.is_empty() && now.is_empty() => art_h,
        _ => {
            let per_row = 30.0 * width / HOVER_PREVIEW_WIDTH;
            let rows = |text: &str| (text.chars().count() as f32 / per_row).ceil().max(1.0);
            let texts = info.iter().map(|(text, _)| text).chain(now.iter().map(|l| &l.text));
            art_h + 16.0 + texts.map(|text| rows(text) * 15.0 + 3.0).sum::<f32>()
        }
    };

    // The window in the UI px the preview is laid out in.
    let win = Vec2::new(window.width(), window.height()) / ui_scale.0;
    let beside = match &shown {
        Some((_, _, marker, _)) if same && marker.beside => true,
        _ => height + HOVER_PREVIEW_MARGIN > win.y,
    };
    let same = same && shown.as_ref().is_some_and(|(_, _, marker, _)| marker.beside == beside);
    let (whole, height) = if beside { (width + HOVER_PREVIEW_WIDTH, height.min(win.y)) } else { (width, height) };
    let (x, y) = preview_beside(target, win, whole, height, HOVER_PREVIEW_MARGIN);

    if let Some((entity, mut node, ..)) = shown {
        if node.left != Val::Px(x) || node.top != Val::Px(y) {
            node.left = Val::Px(x);
            node.top = Val::Px(y);
        }
        // Same card, same notes — repositioning above is all we need.
        if same {
            return;
        }
        // Hovered card changed, or a live note did (a commander connected
        // mid-hover) — rebuild below.
        commands.entity(entity).despawn();
    }

    let texture: Handle<Image> = asset_server.load(&path);
    let mut preview = commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(x),
            top: Val::Px(y),
            width: Val::Px(whole),
            flex_direction: if beside { FlexDirection::Row } else { FlexDirection::Column },
            align_items: AlignItems::FlexStart,
            ..default()
        },
        Pickable::IGNORE,
        HoverCardPreview { path: path.clone(), beside, info: info.clone(), now: now.clone() },
        crate::systems::game_ui::InGameRoot,
        // Over a decision modal, whose cards preview too.
        GlobalZIndex(theme::layer::HOVER_PREVIEW),
    ));
    if let Some(started) = fade_from {
        preview.insert(PreviewFadeIn { started });
    }
    preview
        .with_children(|col| {
            let frame = Node {
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                ..default()
            };
            let size = (HOVER_PREVIEW_WIDTH, HOVER_PREVIEW_HEIGHT, 2.0);
            spawn_card_image(col, texture, frame, size, sideways, BorderColor::all(theme::ACCENT_GOLD));
            let panel = Node {
                width: Val::Px(if beside { HOVER_PREVIEW_WIDTH } else { width }),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(3.0),
                border_radius: BorderRadius::all(theme::RADIUS_BUTTON),
                ..default()
            };
            spawn_card_notes(col, ui_fonts, panel, 12.0, info, now);
        });
}

/// The notes panel beside a card preview, laid out as `panel`: the printed
/// `info` lines (reminders dimmed), then the inspector's `now` lines under a
/// rule — the board's state, not the card's text. Why a hand card can't be
/// played comes first of all. A line with a cost in it
/// ("{2}{T}: …") draws its mana as pips, wrapping between words. Nothing
/// when there are no lines.
fn spawn_card_notes(
    parent: &mut ChildSpawnerCommands,
    ui_fonts: &UiFonts,
    panel: Node,
    size: f32,
    info: Vec<(String, bool)>,
    now: Vec<NowLine>,
) {
    if info.is_empty() && now.is_empty() {
        return;
    }
    parent.spawn((panel, BackgroundColor(theme::panel_bg()), Pickable::IGNORE)).with_children(|panel| {
        let mut text_line = |text: String, color: Color| {
            if crate::mana_text::has_pips(&text) {
                panel.spawn((
                    Node { width: Val::Percent(100.0), ..default() },
                    crate::mana_text::ManaText::new(text, size, color).wrapping(),
                    Pickable::IGNORE,
                ));
            } else {
                panel.spawn((Text::new(text), ui_fonts.tf(size), TextColor(color), Pickable::IGNORE));
            }
        };
        let (blocked, now): (Vec<_>, Vec<_>) = now.into_iter().partition(|l| l.tone == crate::systems::inspector::Tone::Blocked);
        for l in blocked {
            text_line(l.text, l.tone.color());
        }
        let printed = !info.is_empty();
        for (text, is_reminder) in info {
            text_line(text, if is_reminder { theme::text_secondary() } else { theme::TEXT_PRIMARY });
        }
        if !now.is_empty() {
            if printed {
                text_line("─── on the battlefield ───".to_string(), theme::ACCENT_GOLD);
            }
            for l in now {
                text_line(l.text, l.tone.color());
            }
        }
    });
}

/// Drives the top-card reveal popup — stays visible until the user clicks anywhere.
pub fn reveal_popup(
    mut commands: Commands,
    mut state: ResMut<RevealPopupState>,
    existing: Query<Entity, With<RevealPopup>>,
    view: Res<CurrentView>,
    asset_server: Res<AssetServer>,
    ui_fonts: Res<UiFonts>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    ui_scale: Res<UiScale>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut shown: Local<Vec<(usize, String)>>,
) {
    if !state.cards.is_empty() {
        // Dismiss on any mouse click.
        if mouse.just_pressed(MouseButton::Left) {
            state.cards.clear();
            for e in &existing { commands.entity(e).despawn(); }
            return;
        }

        if existing.is_empty() || *shown != state.cards {
            for e in &existing { commands.entity(e).despawn(); }
            shown.clone_from(&state.cards);
            // Under the players' rows, a card is as tall as leaves it whole.
            let window = windows.single().map_or(720.0, |w| w.height() / ui_scale.0);
            let most = if state.cards.len() > 1 { 0.4 } else { 0.6 };
            let size = ((window - 330.0) / POPUP_HEIGHT).clamp(0.3, most);
            let across = Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                ..default()
            };
            let place = crate::systems::top_banners::TopBanner { rank: crate::systems::top_banners::Rank::Reveal, rest: 130.0 };
            commands
                .spawn((across, Pickable::IGNORE, RevealPopup, place))
                .with_children(|p| {
                    let panel = Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(8.0),
                        padding: UiRect::all(Val::Px(10.0)),
                        border_radius: BorderRadius::all(theme::RADIUS_PANEL),
                        ..default()
                    };
                    p.spawn((panel, BackgroundColor(theme::OVERLAY_BG_HEAVY), Pickable::IGNORE)).with_children(|p| {
                    p.spawn((
                        Text::new("Revealed from the top of a library (click to dismiss)"),
                        ui_fonts.tf(14.0),
                        TextColor(theme::ACCENT_ORANGE),
                        Pickable::IGNORE,
                    ));
                    p.spawn((Node { column_gap: Val::Px(10.0), ..default() }, Pickable::IGNORE)).with_children(|row| {
                        for (player, card) in &state.cards {
                            row.spawn((
                                Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(4.0), ..default() },
                                Pickable::IGNORE,
                            ))
                            .with_children(|c| {
                                let whose = view.0.as_ref().map_or_else(
                                    || format!("P{player}"),
                                    |cv| crate::systems::game_ui::table_awareness::seat_label(&cv.players, cv.your_seat, *player),
                                );
                                c.spawn((
                                    Text::new(format!("{whose}: {card}")),
                                    ui_fonts.tf(13.0),
                                    TextColor(theme::TEXT_PRIMARY),
                                    Pickable::IGNORE,
                                ));
                                c.spawn((
                                    ImageNode { image: asset_server.load(scryfall::card_asset_path(card)), ..default() },
                                    Node {
                                        width: Val::Px(POPUP_WIDTH * size),
                                        height: Val::Px(POPUP_HEIGHT * size),
                                        ..default()
                                    },
                                    Pickable::IGNORE,
                                ));
                            });
                        }
                    });
                    });
                });
        }
    } else {
        for e in &existing { commands.entity(e).despawn(); }
    }
}

// ── Low-life vignette ─────────────────────────────────────────────────────────

/// Marker for the screen-edge danger frame shown when the viewer's life
/// is critically low.
#[derive(Component)]
pub struct LowLifeVignette;

/// Life total at or below which the danger frame shows. Flat threshold —
/// "one burn spell from dead" reads the same in every format.
const LOW_LIFE_THRESHOLD: i32 = 5;

/// Pulse a red frame around the screen edge while the viewer's life is
/// critically low — a peripheral-vision "you are dying" signal that
/// doesn't depend on reading the life total.
pub fn low_life_vignette(
    mut commands: Commands,
    view: Res<CurrentView>,
    time: Res<Time>,
    mut existing: Query<(Entity, &mut BorderColor), With<LowLifeVignette>>,
) {
    let low = view
        .0
        .as_ref()
        .filter(|cv| cv.game_over.is_none())
        .and_then(|cv| cv.players.iter().find(|p| p.seat == cv.your_seat))
        .is_some_and(|p| p.life <= LOW_LIFE_THRESHOLD && p.life < p.starting_life);

    match (low, existing.iter_mut().next()) {
        (true, Some((_, mut border))) => {
            let pulse = 0.25 + 0.20 * (time.elapsed_secs() * std::f32::consts::TAU / 1.6).sin().abs();
            *border = BorderColor::all(Color::srgba(0.85, 0.10, 0.10, pulse));
        }
        (true, None) => {
            commands.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Px(0.0),
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    border: UiRect::all(Val::Px(7.0)),
                    ..default()
                },
                BorderColor::all(Color::srgba(0.85, 0.10, 0.10, 0.3)),
                LowLifeVignette,
                Pickable::IGNORE,
                crate::systems::game_ui::InGameRoot,
                GlobalZIndex(theme::layer::SCREEN_TINT),
            ));
        }
        (false, Some((e, _))) => {
            commands.entity(e).despawn();
        }
        (false, None) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::{
        hover_info_lines, phrased_lines, preview_beside, HOVER_PREVIEW_HEIGHT, HOVER_PREVIEW_MARGIN,
        HOVER_PREVIEW_WIDTH, HoverDwell,
    };

    /// The preview opens once the pointer has rested on a card, fading in;
    /// moving straight on to another card (or back after a moment) swaps it
    /// at once, and after a pause the rest is needed again.
    #[test]
    fn a_preview_waits_for_the_pointer_to_rest_then_keeps_up_with_it() {
        let mut dwell = HoverDwell::default();
        let (a, b) = (Some(("cards/a.jpg", None)), Some(("cards/b.jpg", None)));
        assert_eq!(dwell.step(a, 0.0), None, "just arrived");
        assert_eq!(dwell.step(a, 0.2), None, "still settling");
        assert_eq!(dwell.step(a, 0.31), Some(true), "rested: it opens, fading in");
        assert_eq!(dwell.step(a, 0.5), Some(false), "and stays");
        assert_eq!(dwell.step(b, 0.52), Some(false), "the next card swaps in at once");
        assert_eq!(dwell.step(None, 0.6), None, "off every card: gone");
        assert_eq!(dwell.step(a, 0.7), Some(false), "back straight away: at once");
        assert_eq!(dwell.step(None, 0.8), None);
        assert_eq!(dwell.step(a, 2.0), None, "back after a pause: rest again");
        assert_eq!(dwell.step(a, 2.31), Some(true));
    }
    use bevy::math::Vec2;

    /// A card the Oracle table holds reads as printed: the type line dimmed,
    /// the rules text in full.
    #[test]
    fn hover_lines_print_the_oracle_text() {
        let lines = hover_info_lines("Lightning Bolt");
        let want = [("Instant", true), ("Lightning Bolt deals 3 damage to any target.", false)];
        assert_eq!(lines, want.map(|(t, dim)| (t.to_string(), dim)));
    }

    /// An adventurer shows both halves, each under its name and cost.
    #[test]
    fn hover_lines_show_both_halves_of_an_adventure() {
        let lines = hover_info_lines("Bonecrusher Giant");
        let texts: Vec<&str> = lines.iter().map(|(t, _)| t.as_str()).collect();
        assert!(texts.contains(&"Bonecrusher Giant {2}{R}") && texts.contains(&"Stomp {1}{R}"), "{texts:?}");
    }

    /// A double-faced card shown on its back face reads as the back face,
    /// its keyword reminders included.
    #[test]
    fn hover_lines_follow_the_face_shown() {
        let lines = hover_info_lines("Insectile Aberration");
        assert_eq!(lines[0], ("Creature — Human Insect  ·  3/2".to_string(), true));
        assert!(lines.iter().any(|(t, dim)| *dim && t.starts_with("Flying — ")), "{lines:?}");
    }

    /// An Unearth ability's phrased line (a card newer than the Oracle
    /// table) is annotated as a sorcery-speed graveyard ability.
    #[test]
    fn unearth_ability_line_notes_graveyard_and_sorcery_speed() {
        let lines = phrased_lines(&crabomination::catalog::lookup_by_name("Viscera Dragger").unwrap());
        assert!(
            lines.iter().any(|(t, _)| t.contains("from your graveyard")
                && t.contains("sorcery speed only")),
            "expected a graveyard / sorcery-speed annotated line, got {lines:?}"
        );
    }

    const PW: f32 = HOVER_PREVIEW_WIDTH;
    const PH: f32 = HOVER_PREVIEW_HEIGHT;
    const M: f32 = HOVER_PREVIEW_MARGIN;

    const WIN: Vec2 = Vec2::new(1600.0, 1000.0);

    /// A card-sized rect centred at `(x, y)`.
    fn card_at(x: f32, y: f32) -> bevy::math::Rect {
        bevy::math::Rect::from_center_size(Vec2::new(x, y), Vec2::new(120.0, 168.0))
    }

    #[test]
    fn preview_sits_right_of_a_card_on_the_left_half() {
        let card = card_at(300.0, 500.0);
        let (x, _) = preview_beside(card, WIN, PW, PH, M);
        // Clear of the whole card, not just the point the cursor is on.
        assert!(x >= card.max.x, "expected preview right of the card, got x={x}");
    }

    #[test]
    fn preview_sits_left_of_a_card_on_the_right_half() {
        let card = card_at(1300.0, 500.0);
        let (x, _) = preview_beside(card, WIN, PW, PH, M);
        assert!(x + PW <= card.min.x, "expected preview left of the card, got x={x}");
    }

    #[test]
    fn preview_stays_within_viewport() {
        // Cards at the extremes, and one too wide for either side: the
        // preview must never clip.
        let wide = bevy::math::Rect::from_center_size(Vec2::new(800.0, 500.0), Vec2::new(1500.0, 900.0));
        for card in [card_at(0.0, 0.0), card_at(1600.0, 1000.0), card_at(0.0, 1000.0), card_at(1600.0, 0.0), wide] {
            let (x, y) = preview_beside(card, WIN, PW, PH, M);
            assert!(x >= M && x + PW <= WIN.x - M + f32::EPSILON, "x out of bounds: {x}");
            assert!(y >= M && y + PH <= WIN.y - M + f32::EPSILON, "y out of bounds: {y}");
        }
    }

    #[test]
    fn preview_centers_vertically_on_the_card_when_room() {
        let (_, y) = preview_beside(card_at(300.0, 500.0), WIN, PW, PH, M);
        assert!((y - (500.0 - PH * 0.5)).abs() < 0.5, "expected centered, got y={y}");
    }

    /// A zero-size target — the cursor, when the card doesn't project —
    /// places the preview beside that point.
    #[test]
    fn a_point_target_is_the_cursor_fallback() {
        let at = bevy::math::Rect::from_center_size(Vec2::new(200.0, 500.0), Vec2::ZERO);
        let (x, _) = preview_beside(at, WIN, PW, PH, M);
        assert_eq!(x, 200.0 + M);
    }
}
