//! Floating modal-ish surfaces: the right-click ability context menu
//! and the alt-cast (pitch / evoke) picker. Both share the pattern of
//! "open conditionally on a state resource, despawn when state clears."

use bevy::prelude::*;
use crate::ui_button::{Button, Interaction};
use crabomination::card::CardId;
use crabomination::game::{GameAction, Target};

use crate::card::DeckPile;
use crate::game::{AbilityMenuState, TargetingState};
use crate::net_plugin::{CurrentView, NetOutbox};
use crate::systems::ui::RevealPopupState;
use crate::theme::{self, UiFonts};

/// Anchor the near corner so the panel grows into the larger half of
/// the window, even when keyboard selection and the cursor are far apart.
pub(super) fn menu_axis(anchor: f32, extent: f32, gap: f32) -> (Val, Val) {
    let offset = Val::Px((anchor.min(extent - anchor) + gap).max(8.0));
    if anchor <= extent * 0.5 { (offset, Val::Auto) } else { (Val::Auto, offset) }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct CardMenuPlacement<'w, 's> {
    scale: Res<'w, UiScale>,
    windows: Query<'w, 's, &'static Window, With<bevy::window::PrimaryWindow>>,
    camera: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<crate::MainCamera>>,
    cards: Query<'w, 's, (&'static crate::card::GameCardId, &'static GlobalTransform),
        Or<(With<crate::card::HandCard>, With<crate::card::BattlefieldCard>)>>,
}

impl CardMenuPlacement<'_, '_> {
    /// Snapshot the card at open time so hover animations cannot move a
    /// button out from under the pointer. Fall back to the invocation point.
    pub(super) fn node(&self, id: CardId, cursor: Vec2) -> (Node, crate::systems::ui_card_hover::CardMenu) {
        let projected = self.camera.single().ok().and_then(|(cam, eye)| {
            let (_, card) = self.cards.iter().find(|(g, _)| g.0 == id)?;
            let project = |point| theme::project_to_ui(cam, eye, &self.scale, point);
            let centre = project(card.translation())?;
            let edge = project(card.transform_point(Vec3::X * crate::card::CARD_WIDTH * 0.5))?;
            Some((centre, centre.distance(edge)))
        });
        let (pos, radius) = projected.unwrap_or((cursor / self.scale.0, 0.0));
        let mut node = Node {
            position_type: PositionType::Absolute,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            padding: UiRect::all(Val::Px(8.0)),
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        };
        if let Ok(window) = self.windows.single() {
            let size = window.resolution.size() / self.scale.0;
            (node.left, node.right) = menu_axis(pos.x, size.x, radius + 6.0);
            (node.top, node.bottom) = menu_axis(pos.y, size.y, 0.0);
            node.max_width = Val::Px((size.x * 0.5 - radius - 16.0).max(120.0));
        } else {
            node.left = Val::Px(pos.x);
            node.top = Val::Px(pos.y);
        }
        (node, crate::systems::ui_card_hover::CardMenu)
    }
}

// ── Ability menu (right-click context menu on own battlefield cards) ─────────

/// Root entity of the floating ability context menu.
#[derive(Component)]
#[require(crate::systems::game_ui::InGameRoot)]
pub struct AbilityMenu;

/// One item in the ability menu.
#[derive(Component)]
pub struct AbilityMenuItem {
    pub card_id: CardId,
    pub ability_index: usize,
    /// CR 601.2b — the mode this entry activates, for a modal ability whose
    /// menu is expanded one row per mode. `None` for the non-modal majority.
    pub mode: Option<usize>,
}

/// The "Cast <prepare spell>" entry on a prepared creature's menu
/// (SOS Prepare). Submits `GameAction::CastPrepareSpell`.
#[derive(Component)]
pub struct PrepareCastMenuItem {
    pub creature_id: CardId,
    pub needs_target: bool,
}

/// A permanent action that isn't an activated ability: Crew, Saddle,
/// Reconfigure, or unlocking a Room's door. Each had no client path at
/// all — the tooltip said "Crew 3" and nothing could act on it.
#[derive(Component, Clone, Copy)]
pub struct PermanentActionMenuItem {
    pub card_id: CardId,
    pub action: PermanentAction,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PermanentAction {
    /// CR 702.122 / 702.171 — open the creature picker for the tap cost.
    Crew,
    Saddle,
    /// CR 702.6 — pick what it is moved to.
    Equip,
    /// CR 702.152 — attach to a creature (or unattach, with no target).
    Reconfigure,
    Unattach,
    /// CR 709.5e — pay a locked door's cost at sorcery speed.
    UnlockDoor { right: bool },
}

/// What `pv`'s controller can do with it that is no activated ability, a row each.
fn permanent_actions(cv: &crabomination::net::ClientView, pv: &crabomination::net::PermanentView) -> Vec<(PermanentAction, String)> {
    let mut rows: Vec<(PermanentAction, String)> = Vec::new();
    if pv.controller != cv.your_seat {
        return rows;
    }
    if pv.equippable {
        rows.push((PermanentAction::Equip, pv.equip_label.clone()));
    }
    if pv.crew_value > 0 {
        rows.push((PermanentAction::Crew, format!("Crew {}", pv.crew_value)));
    }
    if pv.saddle_value > 0 && !pv.saddled {
        rows.push((PermanentAction::Saddle, format!("Saddle {}", pv.saddle_value)));
    }
    if pv.reconfigurable {
        rows.push((PermanentAction::Reconfigure, "Reconfigure (attach)".into()));
        if pv.attached_to.is_some() {
            rows.push((PermanentAction::Unattach, "Reconfigure (unattach)".into()));
        }
    }
    // CR 709.5e — `room_unlockable` carries the still-locked door mask.
    if let Some((_, doors)) = cv.room_unlockable.iter().find(|(id, _)| *id == pv.id) {
        for (bit, right, side) in [(0b01u8, false, "left"), (0b10, true, "right")] {
            if doors & bit != 0 {
                rows.push((PermanentAction::UnlockDoor { right }, format!("Unlock the {side} door")));
            }
        }
    }
    rows
}

/// Whether `pv` has anything in the ability menu for the viewer but its mana: what is theirs, and
/// "any player may activate this ability" of another's.
pub(crate) fn has_ability_menu_entry(cv: &crabomination::net::ClientView, pv: &crabomination::net::PermanentView) -> bool {
    if pv.controller != cv.your_seat {
        return pv.abilities.iter().any(|a| !a.is_mana && (a.any_player || a.opponents_only));
    }
    pv.abilities.iter().any(|a| !a.is_mana)
        || !pv.loyalty_abilities.is_empty()
        || pv.turn_up_cost_label.is_some()
        || !permanent_actions(cv, pv).is_empty()
        || (pv.prepare_spell_name.is_some()
            && pv.counters.iter().any(|(k, n)| *k == crabomination::card::CounterType::Prepared && *n > 0))
}

/// The "Turn face up" entry on a face-down permanent's menu (CR 708.7).
/// Submits `GameAction::TurnFaceUp`.
#[derive(Component)]
pub struct TurnFaceUpMenuItem {
    pub card_id: CardId,
}

/// One of a planeswalker's loyalty abilities (CR 606). Submits
/// `GameAction::ActivateLoyaltyAbility` — a separate action with its own
/// index space, so these rows can't reuse [`AbilityMenuItem`].
#[derive(Component)]
pub struct LoyaltyMenuItem {
    pub card_id: CardId,
    pub ability_index: usize,
    pub needs_target: bool,
}

/// A planeswalker's current loyalty — the `Loyalty` counter count.
fn loyalty_total(pv: &crabomination::net::PermanentView) -> i32 {
    pv.counters
        .iter()
        .find_map(|(k, v)| (*k == crabomination::card::CounterType::Loyalty).then_some(*v as i32))
        .unwrap_or(0)
}

/// Spawn or despawn the floating ability context menu based on `AbilityMenuState`.
pub fn spawn_ability_menu(
    mut commands: Commands,
    view: Res<CurrentView>,
    ui_fonts: Res<UiFonts>,
    menu_state: Res<AbilityMenuState>,
    existing: Query<Entity, With<AbilityMenu>>,
    placement: CardMenuPlacement,
) {
    if !menu_state.is_changed() { return; }

    for e in &existing {
        commands.entity(e).despawn();
    }

    let Some(card_id) = menu_state.card_id else { return };
    let Some(cv) = view.0.as_ref() else { return };
    let Some(pv) = cv.battlefield.iter().find(|p| p.id == card_id) else { return };

    // Project (index, label, used_this_turn) so the menu can grey out
    // once-per-turn abilities that have already been activated. Includes
    // mana abilities so multi-colour lands surface all the pip choices
    // when opened via the left-click mana-source picker (see the
    // `mana_abilities.len() > 1` branch in `handle_game_input`).
    // An `opponents_only` ability (CR 602.5 — Detention Vortex's escape) can't
    // be activated by the permanent's controller, so grey it out in their own
    // menu just like a once-per-turn ability that's already been used. An
    // `any_player` ability (CR 113.3d — Damping Engine) is live for every seat.
    let viewer_controls = pv.controller == cv.your_seat;
    // CR 601.2b — a modal ability gets one row per mode, so the click already
    // carries the choice (the engine's resolution-time modal can't run for a
    // mode that takes a target).
    let abilities: Vec<(usize, Option<usize>, String, bool)> = pv.abilities.iter()
        .flat_map(|a| {
            let blocked = !a.any_player
                && ((a.opponents_only && viewer_controls)
                    || (!a.opponents_only && !viewer_controls)
                    || a.once_per_turn_used
                    || a.spent
                    || a.gate_blocked);
            // "Activate only if …" — show the printed condition, and mark it
            // when the board doesn't satisfy it right now.
            let suffix = if a.once_per_turn_used || a.spent {
                " (used)".to_string()
            } else if a.gate_label.is_empty() {
                String::new()
            } else if a.gate_blocked {
                format!("  — only if {}", a.gate_label)
            } else {
                format!("  (only if {})", a.gate_label)
            };
            if a.modes.len() > 1 {
                a.modes
                    .iter()
                    .enumerate()
                    .map(|(m, text)| {
                        (a.index, Some(m), format!("{}: {}{}", a.cost_label, text, suffix), blocked)
                    })
                    .collect::<Vec<_>>()
            } else {
                vec![(
                    a.index,
                    None,
                    format!("{}: {}{}", a.cost_label, a.effect_label, suffix),
                    blocked,
                )]
            }
        })
        .collect();
    let perm_actions = permanent_actions(cv, pv);
    // CR 606 — a planeswalker's loyalty abilities. They are not activated
    // abilities and never appear in `pv.abilities`, so without their own
    // rows here a planeswalker on the battlefield had no way at all to be
    // used. Greyed out when the viewer doesn't control it, when the
    // per-turn activation allowance is spent (CR 606.3), or when the cost
    // would take loyalty below zero (CR 606.4).
    let loyalty: Vec<(usize, String, bool, bool)> = pv
        .loyalty_abilities
        .iter()
        .map(|a| {
            let cost = if a.x_cost {
                "-X".to_string()
            } else {
                format!("{:+}", a.loyalty_cost)
            };
            let out_of_uses = pv.loyalty_uses_remaining == Some(0);
            let unaffordable = !a.x_cost && a.loyalty_cost < 0 && loyalty_total(pv) < -a.loyalty_cost;
            let blocked = !viewer_controls || out_of_uses || unaffordable;
            let suffix = if out_of_uses {
                "  (no activations left)"
            } else if unaffordable {
                "  — not enough loyalty"
            } else {
                ""
            };
            (a.index, format!("{cost}: {}{suffix}", a.effect_label), blocked, a.needs_target)
        })
        .collect();
    // SOS Prepare — a prepared preparation card the viewer controls
    // offers "Cast <spell> <cost>". Greyed (but still clickable — the
    // server reports why) when the engine says the cast isn't legal
    // right now (cost / timing), mirroring the once-per-turn treatment.
    let prepared = pv
        .counters
        .iter()
        .any(|(k, n)| *k == crabomination::card::CounterType::Prepared && *n > 0);
    let prepare_entry: Option<(String, bool, bool)> = match &pv.prepare_spell_name {
        Some(name) if viewer_controls && prepared => Some((
            format!("Cast {} {}", name, pv.prepare_cost_label),
            cv.prepare_castable.contains(&pv.id),
            pv.prepare_needs_target,
        )),
        _ => None,
    };
    // CR 708.7 — a face-down permanent the viewer controls offers
    // "Turn face up {cost}". Greyed when the engine says the cost isn't
    // payable right now; clicks still go through and the server reports why.
    let turn_up_entry: Option<(String, bool)> = pv
        .turn_up_cost_label
        .as_ref()
        .filter(|_| viewer_controls)
        .map(|label| (format!("Turn face up {label}"), cv.turn_up_able.contains(&pv.id)));
    if abilities.is_empty()
        && loyalty.is_empty()
        && perm_actions.is_empty()
        && prepare_entry.is_none()
        && turn_up_entry.is_none()
    {
        return;
    }
    let card_name = pv.name.clone();

    commands
        .spawn((
            placement.node(card_id, menu_state.spawn_pos),
            BackgroundColor(theme::PANEL_BG_SUNKEN),
            AbilityMenu,
            super::InGameRoot,
            GlobalZIndex(theme::layer::MODAL),
        ))
        .with_children(|menu| {
            menu.spawn((
                Text::new(card_name),
                ui_fonts.tf(13.0),
                TextColor(theme::ACCENT_BLUE),
            ));
            for (ability_index, mode, label, used) in abilities {
                let bg = if used {
                    // Darkened background for an ability that can't be
                    // activated right now — already used this turn, or its
                    // "activate only if …" gate isn't met. Clicks still go
                    // through; the engine reports why.
                    theme::PANEL_BG_RAISED
                } else {
                    theme::BUTTON_NEUTRAL_BG
                };
                let fg = if used {
                    theme::text_muted()
                } else {
                    theme::TEXT_PRIMARY
                };
                menu.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(bg),
                    AbilityMenuItem { card_id, ability_index, mode },
                ))
                .with_children(|b| {
                    b.spawn((
                        crate::mana_text::mana_text(label, 13.0, fg),
                        Pickable::IGNORE,
                    ));
                });
            }
            for (action, label) in perm_actions {
                menu.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(theme::BUTTON_NEUTRAL_BG),
                    PermanentActionMenuItem { card_id, action },
                ))
                .with_children(|b| {
                    b.spawn((
                        crate::mana_text::mana_text(label, 13.0, theme::TEXT_PRIMARY),
                        Pickable::IGNORE,
                    ));
                });
            }
            for (ability_index, label, blocked, needs_target) in loyalty {
                let (bg, fg) = if blocked {
                    (theme::PANEL_BG_RAISED, theme::text_muted())
                } else {
                    (theme::BUTTON_NEUTRAL_BG, theme::TEXT_PRIMARY)
                };
                menu.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(bg),
                    LoyaltyMenuItem { card_id, ability_index, needs_target },
                ))
                .with_children(|b| {
                    b.spawn((
                        crate::mana_text::mana_text(label, 13.0, fg),
                        Pickable::IGNORE,
                    ));
                });
            }
            if let Some((label, payable)) = turn_up_entry {
                let (bg, fg) = if payable {
                    (theme::BUTTON_NEUTRAL_BG, theme::TEXT_PRIMARY)
                } else {
                    (theme::PANEL_BG_RAISED, theme::text_muted())
                };
                menu.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(bg),
                    TurnFaceUpMenuItem { card_id },
                ))
                .with_children(|b| {
                    b.spawn((
                        crate::mana_text::mana_text(label, 13.0, fg),
                        Pickable::IGNORE,
                    ));
                });
            }
            if let Some((label, castable, needs_target)) = prepare_entry {
                let (bg, fg) = if castable {
                    (theme::BUTTON_NEUTRAL_BG, theme::TEXT_PRIMARY)
                } else {
                    (theme::PANEL_BG_RAISED, theme::text_muted())
                };
                menu.spawn((
                    Button,
                    Node {
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                        ..default()
                    },
                    BackgroundColor(bg),
                    PrepareCastMenuItem { creature_id: card_id, needs_target },
                ))
                .with_children(|b| {
                    b.spawn((
                        crate::mana_text::mana_text(label, 13.0, fg),
                        Pickable::IGNORE,
                    ));
                });
            }
        });
}

/// Handle clicks on ability menu items.
pub fn handle_ability_menu(
    outbox: Option<Res<NetOutbox>>,
    view: Res<CurrentView>,
    mut targeting: ResMut<TargetingState>,
    mut menu_state: ResMut<AbilityMenuState>,
    query: Query<(&Interaction, &AbilityMenuItem), Changed<Interaction>>,
    prepare_query: Query<(&Interaction, &PrepareCastMenuItem), Changed<Interaction>>,
    turn_up_query: Query<(&Interaction, &TurnFaceUpMenuItem), Changed<Interaction>>,
    loyalty_query: Query<(&Interaction, &LoyaltyMenuItem), Changed<Interaction>>,
    perm_action_query: Query<(&Interaction, &PermanentActionMenuItem), Changed<Interaction>>,
    mut helper_tap: ResMut<crate::game::HelperTapState>,
    mut modal_cast: ResMut<crate::game::PendingModalCast>,
) {
    // Crew / Saddle / Reconfigure / Room doors. Crew and Saddle open the
    // same multi-select the convoke picker uses — the cost is "tap creatures
    // with total power N", which is a pick, not a click.
    for (interaction, item) in &perm_action_query {
        if *interaction != Interaction::Pressed { continue; }
        let Some(cv) = &view.0 else { menu_state.card_id = None; continue };
        match item.action {
            PermanentAction::Crew | PermanentAction::Saddle => {
                let mechanic = if item.action == PermanentAction::Crew {
                    crate::game::HelperMechanic::Crew
                } else {
                    crate::game::HelperMechanic::Saddle
                };
                let candidates: Vec<(CardId, String)> = cv
                    .battlefield
                    .iter()
                    .filter(|c| {
                        c.controller == cv.your_seat
                            && !c.tapped
                            && c.id != item.card_id
                            && c.card_types.contains(&crabomination::card::CardType::Creature)
                    })
                    .map(|c| (c.id, format!("{} ({}/{})", c.name, c.power, c.toughness)))
                    .collect();
                helper_tap.open(item.card_id, mechanic, candidates, None);
            }
            PermanentAction::Equip => {
                targeting.active = true;
                targeting.pending_card_id = None;
                targeting.pending_equip_source = Some(item.card_id);
            }
            PermanentAction::Reconfigure => {
                targeting.active = true;
                targeting.pending_card_id = None;
                targeting.pending_reconfigure_source = Some(item.card_id);
            }
            PermanentAction::Unattach => {
                if let Some(ob) = &outbox {
                    ob.submit(GameAction::Reconfigure {
                        equipment: item.card_id,
                        target: None,
                    });
                }
            }
            PermanentAction::UnlockDoor { right } => {
                if let Some(ob) = &outbox {
                    ob.submit(GameAction::UnlockRoomDoor { card_id: item.card_id, right });
                }
            }
        }
        menu_state.card_id = None;
    }
    // CR 606 — loyalty abilities. Targeted ones arm the same in-scene
    // cursor activated abilities use, flagged so the eventual pick submits
    // `ActivateLoyaltyAbility` (loyalty indices are their own space).
    for (interaction, item) in &loyalty_query {
        if *interaction != Interaction::Pressed { continue; }
        if item.needs_target {
            targeting.active = true;
            targeting.pending_card_id = None;
            targeting.pending_ability_source = Some(item.card_id);
            targeting.pending_ability_index = Some(item.ability_index);
            targeting.pending_ability_mode = None;
            targeting.pending_ability_is_loyalty = true;
        } else if let Some(ob) = &outbox {
            ob.submit(GameAction::ActivateLoyaltyAbility {
                card_id: item.card_id,
                ability_index: item.ability_index,
                target: None,
                x_value: None,
            });
        }
        menu_state.card_id = None;
    }
    // CR 708.7 — unmask a face-down permanent. A special action: no stack and
    // no target, so it submits straight through.
    for (interaction, item) in &turn_up_query {
        if *interaction != Interaction::Pressed { continue; }
        if let Some(ob) = &outbox {
            ob.submit(GameAction::TurnFaceUp { card_id: item.card_id });
        }
        menu_state.card_id = None;
    }
    // SOS Prepare — "Cast <spell>" entry. Targeted spells arm the same
    // in-scene targeting cursor abilities use; the picked target resolves
    // through `CastPrepareSpell` (see `handle_game_input`'s targeting
    // branch). Untargeted spells submit immediately — the engine
    // auto-taps mana or comes back with `ManualTapRequired`.
    for (interaction, item) in &prepare_query {
        if *interaction != Interaction::Pressed { continue; }
        // CR 700.2 — a modal inset spell (Rejoinder: "tap or untap … or
        // neither") picks its mode first. Without this the client sent
        // `mode: None` and the engine silently resolved mode 0, so the
        // untap and decline modes were unreachable.
        let modal: Option<(String, Vec<(String, bool)>)> = view
            .0
            .as_ref()
            .and_then(|cv| cv.battlefield.iter().find(|p| p.id == item.creature_id))
            .filter(|pv| pv.prepare_modes.len() > 1)
            .map(|pv| {
                (
                    pv.prepare_spell_name.clone().unwrap_or_else(|| pv.name.clone()),
                    pv.prepare_modes
                        .iter()
                        .zip(pv.prepare_mode_needs_target.iter().chain(std::iter::repeat(&false)))
                        .map(|(d, nt)| (d.clone(), *nt))
                        .collect(),
                )
            });
        if let Some((name, modes)) = modal {
            modal_cast.card_id = Some(item.creature_id);
            modal_cast.card_name = name;
            modal_cast.modes = modes;
            modal_cast.prepare_source = Some(item.creature_id);
            menu_state.card_id = None;
            continue;
        }
        if item.needs_target {
            targeting.active = true;
            targeting.pending_card_id = None;
            targeting.pending_prepare_source = Some(item.creature_id);
        } else if let Some(ob) = &outbox {
            ob.submit(GameAction::CastPrepareSpell {
                creature_id: item.creature_id,
                target: None,
                additional_targets: vec![],
                mode: None,
                x_value: None,
            });
        }
        menu_state.card_id = None;
    }
    for (interaction, item) in &query {
        if *interaction != Interaction::Pressed { continue; }

        let Some(cv) = &view.0 else { menu_state.card_id = None; continue };
        let Some(pv) = cv.battlefield.iter().find(|p| p.id == item.card_id) else { menu_state.card_id = None; continue };
        let Some(av) = pv.abilities.iter().find(|a| a.index == item.ability_index) else { menu_state.card_id = None; continue };

        if av.needs_target {
            targeting.active = true;
            targeting.pending_card_id = None;
            targeting.pending_ability_source = Some(item.card_id);
            targeting.pending_ability_index = Some(item.ability_index);
            targeting.pending_ability_mode = item.mode;
            targeting.pending_ability_is_loyalty = false;
        } else if let Some(ob) = &outbox {
            ob.submit(GameAction::ActivateAbility {
                card_id: item.card_id,
                ability_index: item.ability_index,
                target: None,
                additional_targets: Vec::new(),
                x_value: None,
                mode: item.mode,
            });
        }

        menu_state.card_id = None;
    }
}

// ── Alt-cast (pitch / evoke) modal ───────────────────────────────────────────

#[derive(Component)]
#[require(crate::systems::game_ui::InGameRoot)]
pub struct AltCastModal;

#[derive(Component)]
pub struct AltCastPitchButton {
    pub spell: CardId,
    /// `Some(card)` for pitch alt costs (exile a hand card); `None` for plain
    /// alternative costs (Surge/Awaken/Emerge/Spectacle/Overload).
    pub pitch: Option<CardId>,
    /// CR 118.9a — cast for the alternative cost a permanent grants the
    /// card (`CastSpellGrantedAlternative`) rather than its printed one.
    pub granted: bool,
}

#[derive(Component)]
pub struct AltCastCancelButton;

/// Spawn or despawn the alt-cast pitch picker based on `AltCastState`.
pub fn spawn_alt_cast_modal(
    mut commands: Commands,
    view: Res<CurrentView>,
    ui_fonts: Res<UiFonts>,
    state: Res<crate::game::AltCastState>,
    existing: Query<Entity, With<AltCastModal>>,
) {
    let want_open = state.pending.is_some();
    let is_open = !existing.is_empty();
    if !state.is_changed() && want_open == is_open {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    let Some(spell_id) = state.pending else { return };
    let Some(cv) = &view.0 else { return };

    // Look up the pending spell's alt-cost shape: pitch (exile a hand card)
    // vs. plain alternative (Surge/Awaken/Emerge/Spectacle/Overload).
    let (needs_pitch, alt_label, choice) = cv
        .players
        .get(cv.your_seat)
        .and_then(|p| {
            // A commander's alt cost opens this modal from the command zone.
            p.hand.iter().chain(&p.command).find_map(|h| match h {
                crabomination::net::HandCardView::Known(k) if k.id == spell_id => Some((
                    k.alt_cost_needs_pitch,
                    k.alt_cost_label.clone(),
                    // Granted costs are cast from hand only.
                    k.alt_cost_choice.clone().filter(|_| !state.from_command_zone),
                )),
                _ => None,
            })
        })
        .unwrap_or((true, String::new(), None));

    // Collect candidate pitch cards: every other Known card in the viewer's
    // hand. The engine validates the filter and returns InvalidPitchCard if
    // wrong color; we render every card so the player sees the full hand.
    let candidates: Vec<(CardId, String)> = cv
        .players
        .get(cv.your_seat)
        .map(|p| {
            p.hand
                .iter()
                .filter_map(|h| match h {
                    crabomination::net::HandCardView::Known(k) if k.id != spell_id => {
                        Some((k.id, k.name.clone()))
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();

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
            bevy::picking::Pickable::IGNORE,
            AltCastModal,
            super::InGameRoot,
            GlobalZIndex(theme::layer::MODAL)
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(20.0)),
                    row_gap: Val::Px(10.0),
                    align_items: AlignItems::Center,
                    min_width: Val::Px(360.0),
                    ..default()
                },
                BackgroundColor(theme::panel_bg()),
            ))
            .with_children(|panel| {
                let header = if choice.is_some() && !needs_pitch {
                    "Cast for which alternative cost?".to_string()
                } else if needs_pitch {
                    "Cast for alternative cost — pick a card to exile:".to_string()
                } else if alt_label.is_empty() {
                    "Cast for alternative cost?".to_string()
                } else {
                    format!("Cast for alternative cost ({alt_label})?")
                };
                panel.spawn((
                    Text::new(header),
                    ui_fonts.tf(15.0),
                    TextColor(theme::TEXT_PRIMARY),
                ));
                if !needs_pitch {
                    // Plain alternative cost (Surge/Awaken/Emerge/Spectacle/
                    // Overload): no hand card to exile — one confirm button,
                    // or one per cost when a permanent grants a second
                    // (CR 118.9a: the caster picks which applies).
                    let buttons: Vec<(String, bool)> = match &choice {
                        Some([printed, granted]) => {
                            vec![(printed.clone(), false), (granted.clone(), true)]
                        }
                        None => vec![("Cast".to_string(), false)],
                    };
                    for (label, granted) in buttons {
                        panel
                            .spawn((
                                Button,
                                Node {
                                    padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                                    ..default()
                                },
                                BackgroundColor(theme::BUTTON_INFO_BG),
                                AltCastPitchButton { spell: spell_id, pitch: None, granted },
                            ))
                            .with_children(|b| {
                                b.spawn((
                                    Text::new(label),
                                    ui_fonts.tf(13.0),
                                    TextColor(theme::TEXT_PRIMARY),
                                    bevy::picking::Pickable::IGNORE,
                                ));
                            });
                    }
                }
                if needs_pitch && candidates.is_empty() {
                    panel.spawn((
                        Text::new("(no other cards in hand to pitch)"),
                        ui_fonts.tf(13.0),
                        TextColor(theme::text_secondary()),
                    ));
                }
                if needs_pitch {
                    for (pid, name) in candidates {
                        panel
                            .spawn((
                                Button,
                                Node {
                                    padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                                    ..default()
                                },
                                BackgroundColor(theme::BUTTON_INFO_BG),
                                AltCastPitchButton { spell: spell_id, pitch: Some(pid), granted: false },
                            ))
                            .with_children(|b| {
                                b.spawn((
                                    Text::new(name),
                                    ui_fonts.tf(13.0),
                                    TextColor(theme::TEXT_PRIMARY),
                                    bevy::picking::Pickable::IGNORE,
                                ));
                            });
                    }
                }
                panel
                    .spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                            margin: UiRect::top(Val::Px(8.0)),
                            ..default()
                        },
                        BackgroundColor(theme::BUTTON_DANGER_BG),
                        AltCastCancelButton,
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new("Cancel"),
                            ui_fonts.tf(13.0),
                            TextColor(theme::TEXT_PRIMARY),
                            bevy::picking::Pickable::IGNORE,
                        ));
                    });
            });
        });
}

/// The alt-cost cast a confirmed modal submits: `CastSpellAlternative` for a
/// hand card, `CastFromCommandZone { alternative: true }` for a commander
/// (CR 903.8 — the tax is still added on top of the alternative cost), and
/// `CastSpellGrantedAlternative` for a hand card's granted cost (CR 118.9a).
/// Pure helper.
pub(crate) fn alt_cast_action(
    spell: CardId,
    pitch: Option<CardId>,
    from_command_zone: bool,
    granted: bool,
) -> GameAction {
    if granted && !from_command_zone {
        GameAction::CastSpellGrantedAlternative {
            card_id: spell,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        }
    } else if from_command_zone {
        GameAction::CastFromCommandZone {
            card_id: spell,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
            alternative: true,
            pitch_card: pitch,
        }
    } else {
        GameAction::CastSpellAlternative {
            card_id: spell,
            pitch_card: pitch,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        }
    }
}

/// Click on a pitch button → submit `CastSpellAlternative`. Click cancel →
/// clear the pending alt-cast.
pub fn handle_alt_cast_buttons(
    mut state: ResMut<crate::game::AltCastState>,
    outbox: Option<Res<NetOutbox>>,
    pitch_q: Query<(&Interaction, &AltCastPitchButton), Changed<Interaction>>,
    cancel_q: Query<&Interaction, (Changed<Interaction>, With<AltCastCancelButton>)>,
) {
    if cancel_q.iter().any(|i| *i == Interaction::Pressed) {
        state.pending = None;
        state.from_command_zone = false;
        return;
    }
    for (interaction, btn) in &pitch_q {
        if *interaction == Interaction::Pressed
            && let Some(outbox) = &outbox
        {
            outbox.submit(alt_cast_action(btn.spell, btn.pitch, state.from_command_zone, btn.granted));
            state.pending = None;
            state.from_command_zone = false;
            return;
        }
    }
}

// ── Squad / Replicate / Multikicker pay-times stepper ───────────────────────

#[derive(Component)]
#[require(crate::systems::game_ui::InGameRoot)]
pub struct PayTimesModal;

#[derive(Component)]
pub struct PayTimesStepButton {
    /// +1 / -1 on the times counter.
    pub delta: i32,
}

#[derive(Component)]
pub struct PayTimesConfirmButton;

#[derive(Component)]
pub struct PayTimesCancelButton;

/// Marker on the "×N" readout text so the handler can update it in place.
#[derive(Component)]
pub struct PayTimesReadout;

/// Spawn or despawn the Squad/Replicate stepper based on `PayTimesState`.
pub fn spawn_pay_times_modal(
    mut commands: Commands,
    view: Res<CurrentView>,
    ui_fonts: Res<UiFonts>,
    state: Res<crate::game::PayTimesState>,
    existing: Query<Entity, With<PayTimesModal>>,
) {
    let want_open = state.pending.is_some();
    let is_open = !existing.is_empty();
    if want_open == is_open {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    let Some((spell_id, mechanic)) = state.pending else { return };
    let Some(cv) = &view.0 else { return };
    let name = cv
        .players
        .get(cv.your_seat)
        .and_then(|p| {
            p.hand.iter().find_map(|h| match h {
                crabomination::net::HandCardView::Known(k) if k.id == spell_id => {
                    Some(k.name.clone())
                }
                _ => None,
            })
        })
        .unwrap_or_default();
    let mechanic = mechanic.label();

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
            bevy::picking::Pickable::IGNORE,
            PayTimesModal,
            super::InGameRoot,
            GlobalZIndex(theme::layer::MODAL)
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(20.0)),
                    row_gap: Val::Px(10.0),
                    align_items: AlignItems::Center,
                    min_width: Val::Px(320.0),
                    ..default()
                },
                BackgroundColor(theme::panel_bg()),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new(format!("Cast {name} paying its {mechanic} cost…")),
                    ui_fonts.tf(15.0),
                    TextColor(theme::TEXT_PRIMARY),
                ));
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(12.0),
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|row| {
                        for (delta, label) in [(-1, "−"), (1, "+")] {
                            if delta < 0 {
                                row.spawn((
                                    Button,
                                    Node {
                                        padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                                        ..default()
                                    },
                                    BackgroundColor(theme::BUTTON_INFO_BG),
                                    PayTimesStepButton { delta },
                                ))
                                .with_children(|b| {
                                    b.spawn((
                                        Text::new(label),
                                        ui_fonts.tf(16.0),
                                        TextColor(theme::TEXT_PRIMARY),
                                        bevy::picking::Pickable::IGNORE,
                                    ));
                                });
                                row.spawn((
                                    Text::new(format!("×{}", state.times.max(1))),
                                    ui_fonts.tf(18.0),
                                    TextColor(theme::TEXT_PRIMARY),
                                    PayTimesReadout,
                                ));
                            } else {
                                row.spawn((
                                    Button,
                                    Node {
                                        padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                                        ..default()
                                    },
                                    BackgroundColor(theme::BUTTON_INFO_BG),
                                    PayTimesStepButton { delta },
                                ))
                                .with_children(|b| {
                                    b.spawn((
                                        Text::new(label),
                                        ui_fonts.tf(16.0),
                                        TextColor(theme::TEXT_PRIMARY),
                                        bevy::picking::Pickable::IGNORE,
                                    ));
                                });
                            }
                        }
                    });
                panel
                    .spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                            ..default()
                        },
                        BackgroundColor(theme::BUTTON_INFO_BG),
                        PayTimesConfirmButton,
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new("Cast"),
                            ui_fonts.tf(13.0),
                            TextColor(theme::TEXT_PRIMARY),
                            bevy::picking::Pickable::IGNORE,
                        ));
                    });
                panel
                    .spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                            ..default()
                        },
                        BackgroundColor(theme::BUTTON_DANGER_BG),
                        PayTimesCancelButton,
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new("Cancel"),
                            ui_fonts.tf(13.0),
                            TextColor(theme::TEXT_PRIMARY),
                            bevy::picking::Pickable::IGNORE,
                        ));
                    });
            });
        });
}

/// Step / confirm / cancel handling for the pay-times stepper. Confirm
/// submits directly for untargeted spells; targeted ones arm the targeting
/// cursor with the pay-times rider so the click-submit routes through
/// the matching pay-N-times `CastSpell*` action.
#[allow(clippy::too_many_arguments)]
pub fn handle_pay_times_buttons(
    mut state: ResMut<crate::game::PayTimesState>,
    mut targeting: ResMut<TargetingState>,
    view: Res<CurrentView>,
    outbox: Option<Res<NetOutbox>>,
    step_q: Query<(&Interaction, &PayTimesStepButton), Changed<Interaction>>,
    confirm_q: Query<&Interaction, (Changed<Interaction>, With<PayTimesConfirmButton>)>,
    cancel_q: Query<&Interaction, (Changed<Interaction>, With<PayTimesCancelButton>)>,
    mut readout: Query<&mut Text, With<PayTimesReadout>>,
) {
    if cancel_q.iter().any(|i| *i == Interaction::Pressed) {
        state.pending = None;
        return;
    }
    for (interaction, btn) in &step_q {
        if *interaction == Interaction::Pressed {
            state.times = state.times.saturating_add_signed(btn.delta).max(1);
            for mut t in &mut readout {
                *t = Text::new(format!("×{}", state.times));
            }
        }
    }
    if confirm_q.iter().any(|i| *i == Interaction::Pressed)
        && let Some((spell_id, mechanic)) = state.pending
    {
        let times = state.times.max(1);
        let needs_target = view.0.as_ref().is_some_and(|cv| {
            cv.players.get(cv.your_seat).is_some_and(|p| {
                p.hand.iter().any(|h| matches!(h,
                    crabomination::net::HandCardView::Known(k)
                    if k.id == spell_id && k.needs_target))
            })
        });
        if needs_target {
            targeting.active = true;
            targeting.pending_card_id = Some(spell_id);
            targeting.back_face_pending = false;
            targeting.pending_pay_times = Some((times, mechanic));
        } else if let Some(outbox) = &outbox {
            outbox.submit(pay_times_cast_action(
                mechanic, spell_id, times, None, None,
            ));
        }
        state.pending = None;
    }
}

/// The `CastSpell*` action for a pay-N-times mechanic.
pub fn pay_times_cast_action(
    mechanic: crate::game::PayTimesMechanic,
    card_id: CardId,
    times: u32,
    target: Option<Target>,
    mode: Option<usize>,
) -> GameAction {
    use crate::game::PayTimesMechanic as M;
    match mechanic {
        M::Replicate => GameAction::CastSpellReplicate {
            card_id, times, target, additional_targets: vec![], mode, x_value: None,
        },
        M::Squad => GameAction::CastSpellSquad {
            card_id, times, target, additional_targets: vec![], mode, x_value: None,
        },
        M::Multikicker => GameAction::CastSpellMultikicked {
            card_id, times, target, additional_targets: vec![], mode, x_value: None,
        },
    }
}

// ── Reveal animation trigger ─────────────────────────────────────────────────

/// Start a RevealPeekAnimation on the top deck card of each player's pile a
/// card was just revealed from.
#[allow(clippy::type_complexity)]
pub fn trigger_reveal_animation(
    mut reveal: ResMut<RevealPopupState>,
    deck_cards: Query<
        (Entity, &DeckPile, &Transform),
        (
            Without<crate::card::RevealPeekAnimation>,
            Without<crate::card::Animating>,
        ),
    >,
    mut commands: Commands,
) {
    if reveal.to_turn.is_empty() {
        return;
    }
    // Top of the pile = highest index for that owner. face_up = 180° around
    // the card's local Y axis so the flip rotates along the long edge.
    let players = std::mem::take(&mut reveal.to_turn);
    let tops = players.into_iter().filter_map(|player| {
        deck_cards.iter().filter(|(_, dp, _)| dp.owner == player).max_by_key(|(_, dp, _)| dp.index)
    });
    for (entity, _, transform) in tops {
        let face_up = transform.rotation * Quat::from_rotation_y(std::f32::consts::PI);
        commands
            .entity(entity)
            .insert(crate::card::Animating)
            .insert(crate::card::RevealPeekAnimation {
                progress: 0.0,
                speed: 0.6,
                start_rotation: transform.rotation,
                face_up_rotation: face_up,
                start_y: transform.translation.y,
            });
    }
}

// ── Split-card half picker (CR 709 / 702.102) ────────────────────────────────

/// Root entity of the split-card half-picker modal.
#[derive(Component)]
#[require(crate::systems::game_ui::InGameRoot)]
pub struct SplitCastModal;

/// A half-pick button: cast the right half or the fused whole.
#[derive(Component)]
pub struct SplitCastButton {
    pub spell: CardId,
    /// Both halves (CR 702.102): the `ClientView::play_ways` row.
    pub fused: bool,
    pub needs_target: bool,
}

#[derive(Component)]
pub struct SplitCastCancelButton;

/// Spawn or despawn the split half-picker based on `SplitCastState`.
pub fn spawn_split_cast_modal(
    mut commands: Commands,
    view: Res<CurrentView>,
    ui_fonts: Res<crate::theme::UiFonts>,
    state: Res<crate::game::SplitCastState>,
    existing: Query<Entity, With<SplitCastModal>>,
) {
    let want_open = state.pending.is_some();
    let is_open = !existing.is_empty();
    if !state.is_changed() && want_open == is_open {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    let Some(spell_id) = state.pending else { return };
    let Some(cv) = &view.0 else { return };
    let Some(known) = cv.players.get(cv.your_seat).and_then(|p| {
        p.hand.iter().find_map(|h| match h {
            crabomination::net::HandCardView::Known(k) if k.id == spell_id => Some(k.clone()),
            _ => None,
        })
    }) else {
        return;
    };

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
            bevy::picking::Pickable::IGNORE,
            SplitCastModal,
            super::InGameRoot,
            GlobalZIndex(theme::layer::MODAL)
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(20.0)),
                    row_gap: Val::Px(10.0),
                    align_items: AlignItems::Center,
                    min_width: Val::Px(320.0),
                    ..default()
                },
                BackgroundColor(theme::panel_bg()),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new(format!("{} — cast which half?", known.name)),
                    ui_fonts.tf(15.0),
                    TextColor(theme::TEXT_PRIMARY),
                ));
                let button = |panel: &mut ChildSpawnerCommands,
                                  label: String,
                                  fused: bool,
                                  needs_target: bool| {
                    panel
                        .spawn((
                            Button,
                            Node {
                                padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                                ..default()
                            },
                            BackgroundColor(theme::BUTTON_INFO_BG),
                            SplitCastButton { spell: spell_id, fused, needs_target },
                        ))
                        .with_children(|b| {
                            b.spawn((
                                crate::mana_text::mana_text(label, 13.0, theme::TEXT_PRIMARY),
                                bevy::picking::Pickable::IGNORE,
                            ));
                        });
                };
                button(
                    panel,
                    format!("Cast right half ({})", known.split_right_cost_label),
                    false,
                    known.split_right_needs_target,
                );
                if let Some(way) = fused_way(cv, spell_id) {
                    button(panel, way.label.clone(), true, way.needs_target);
                }
                panel
                    .spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                            margin: UiRect::top(Val::Px(8.0)),
                            ..default()
                        },
                        BackgroundColor(theme::BUTTON_DANGER_BG),
                        SplitCastCancelButton,
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new("Cancel"),
                            ui_fonts.tf(13.0),
                            TextColor(theme::TEXT_PRIMARY),
                            bevy::picking::Pickable::IGNORE,
                        ));
                    });
            });
        });
}

/// Half-pick button → submit immediately (no target) or arm the targeting
/// cursor with `pending_split` so the eventual pick routes through
/// `CastSplitRight`. Fused is one of the engine's play ways; it asks for the
/// second half's targets itself.
pub fn handle_split_cast_buttons(
    mut state: ResMut<crate::game::SplitCastState>,
    mut targeting: ResMut<TargetingState>,
    mut legal_targets: ResMut<crate::game::LegalTargets>,
    view: Res<CurrentView>,
    outbox: Option<Res<NetOutbox>>,
    pick_q: Query<(&Interaction, &SplitCastButton), Changed<Interaction>>,
    cancel_q: Query<&Interaction, (Changed<Interaction>, With<SplitCastCancelButton>)>,
) {
    if cancel_q.iter().any(|i| *i == Interaction::Pressed) {
        state.pending = None;
        return;
    }
    for (interaction, btn) in &pick_q {
        if *interaction != Interaction::Pressed {
            continue;
        }
        state.pending = None;
        if btn.fused {
            if let (Some(cv), Some(outbox)) = (view.0.as_ref(), &outbox)
                && let Some(way) = fused_way(cv, btn.spell)
            {
                crate::systems::ui::take_way(way, Some(cv), &mut targeting, &mut legal_targets, outbox);
            }
            return;
        }
        if btn.needs_target {
            targeting.active = true;
            targeting.pending_card_id = Some(btn.spell);
            targeting.pending_split = true;
            return;
        }
        let Some(outbox) = &outbox else { return };
        let action = GameAction::CastSplitRight {
            card_id: btn.spell, target: None, additional_targets: vec![],
            mode: None, x_value: None,
        };
        outbox.submit(action);
        return;
    }
}

/// The engine's offer of `spell`, a split card in the viewer's hand, with both halves cast.
fn fused_way(cv: &crabomination::net::ClientView, spell: CardId) -> Option<&crabomination::net::PlayWay> {
    cv.play_ways.iter().find(|w| w.card == spell && matches!(w.action, GameAction::CastSplitFused { .. }))
}

// ── Spree / Tiered mode picker (CR 702.172) ─────────────────────────────────

#[derive(Component)]
#[require(crate::systems::game_ui::InGameRoot)]
pub struct SpreeModal;

#[derive(Component)]
pub struct SpreeModeToggle {
    pub index: usize,
}

/// Marker on a mode row's tick text so toggles update in place.
#[derive(Component)]
pub struct SpreeModeTick {
    pub index: usize,
}

#[derive(Component)]
pub struct SpreeConfirmButton;

#[derive(Component)]
pub struct SpreeCancelButton;

/// Spawn or despawn the Spree/Tiered mode picker based on `SpreeCastState`.
pub fn spawn_spree_cast_modal(
    mut commands: Commands,
    view: Res<CurrentView>,
    ui_fonts: Res<UiFonts>,
    state: Res<crate::game::SpreeCastState>,
    existing: Query<Entity, With<SpreeModal>>,
) {
    let want_open = state.pending.is_some();
    let is_open = !existing.is_empty();
    if want_open == is_open {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    let Some(spell_id) = state.pending else { return };
    let Some(cv) = &view.0 else { return };
    let name = cv
        .players
        .get(cv.your_seat)
        .and_then(|p| {
            p.hand.iter().find_map(|h| match h {
                crabomination::net::HandCardView::Known(k) if k.id == spell_id => {
                    Some(k.name.clone())
                }
                _ => None,
            })
        })
        .unwrap_or_default();
    let instructions = if state.single_mode {
        "Choose exactly one tier:"
    } else {
        "Choose one or more modes:"
    };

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
            bevy::picking::Pickable::IGNORE,
            SpreeModal,
            super::InGameRoot,
            GlobalZIndex(theme::layer::MODAL)
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(20.0)),
                    row_gap: Val::Px(8.0),
                    align_items: AlignItems::Stretch,
                    min_width: Val::Px(380.0),
                    ..default()
                },
                BackgroundColor(theme::panel_bg()),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new(format!("Cast {name} — {instructions}")),
                    ui_fonts.tf(15.0),
                    TextColor(theme::TEXT_PRIMARY),
                ));
                for (i, label) in state.labels.iter().enumerate() {
                    let ticked = state.selected.get(i).copied().unwrap_or(false);
                    panel
                        .spawn((
                            Button,
                            Node {
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                                column_gap: Val::Px(8.0),
                                ..default()
                            },
                            BackgroundColor(theme::BUTTON_INFO_BG),
                            SpreeModeToggle { index: i },
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new(if ticked { "[x]" } else { "[ ]" }),
                                ui_fonts.tf(13.0),
                                TextColor(theme::TEXT_PRIMARY),
                                SpreeModeTick { index: i },
                                bevy::picking::Pickable::IGNORE,
                            ));
                            b.spawn((
                                crate::mana_text::mana_text(label.clone(), 13.0, theme::TEXT_PRIMARY),
                                bevy::picking::Pickable::IGNORE,
                            ));
                        });
                }
                panel
                    .spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        BackgroundColor(theme::BUTTON_INFO_BG),
                        SpreeConfirmButton,
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new("Cast"),
                            ui_fonts.tf(13.0),
                            TextColor(theme::TEXT_PRIMARY),
                            bevy::picking::Pickable::IGNORE,
                        ));
                    });
                panel
                    .spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        BackgroundColor(theme::BUTTON_DANGER_BG),
                        SpreeCancelButton,
                    ))
                    .with_children(|b| {
                        b.spawn((
                            Text::new("Cancel"),
                            ui_fonts.tf(13.0),
                            TextColor(theme::TEXT_PRIMARY),
                            bevy::picking::Pickable::IGNORE,
                        ));
                    });
            });
        });
}

/// Toggle / confirm / cancel handling for the Spree mode picker. Confirm
/// submits directly for untargeted spells; targeted ones arm the targeting
/// cursor with the chosen modes so the click-submit routes through
/// `CastSpellSpree`.
pub fn handle_spree_cast_buttons(
    mut state: ResMut<crate::game::SpreeCastState>,
    mut targeting: ResMut<TargetingState>,
    view: Res<CurrentView>,
    outbox: Option<Res<NetOutbox>>,
    toggle_q: Query<(&Interaction, &SpreeModeToggle), Changed<Interaction>>,
    confirm_q: Query<&Interaction, (Changed<Interaction>, With<SpreeConfirmButton>)>,
    cancel_q: Query<&Interaction, (Changed<Interaction>, With<SpreeCancelButton>)>,
    mut ticks: Query<(&mut Text, &SpreeModeTick)>,
) {
    if cancel_q.iter().any(|i| *i == Interaction::Pressed) {
        state.pending = None;
        return;
    }
    for (interaction, btn) in &toggle_q {
        if *interaction == Interaction::Pressed && btn.index < state.selected.len() {
            if state.single_mode {
                // Tiered — radio: picking one clears the rest.
                let was = state.selected[btn.index];
                for v in state.selected.iter_mut() {
                    *v = false;
                }
                state.selected[btn.index] = !was;
            } else {
                state.selected[btn.index] = !state.selected[btn.index];
            }
            for (mut t, tick) in &mut ticks {
                let on = state.selected.get(tick.index).copied().unwrap_or(false);
                *t = Text::new(if on { "[x]" } else { "[ ]" });
            }
        }
    }
    if confirm_q.iter().any(|i| *i == Interaction::Pressed)
        && let Some(spell_id) = state.pending
    {
        let modes: Vec<u8> = state
            .selected
            .iter()
            .enumerate()
            .filter_map(|(i, on)| on.then_some(i as u8))
            .collect();
        if modes.is_empty() {
            return; // CR 702.172: at least one mode must be chosen.
        }
        let needs_target = view.0.as_ref().is_some_and(|cv| {
            cv.players.get(cv.your_seat).is_some_and(|p| {
                p.hand.iter().any(|h| matches!(h,
                    crabomination::net::HandCardView::Known(k)
                    if k.id == spell_id && k.needs_target))
            })
        });
        if needs_target {
            targeting.active = true;
            targeting.pending_card_id = Some(spell_id);
            targeting.back_face_pending = false;
            targeting.pending_spree_modes = Some(modes);
        } else if let Some(outbox) = &outbox {
            outbox.submit(GameAction::CastSpellSpree {
                card_id: spell_id, spree_modes: modes, target: None,
                additional_targets: vec![], x_value: None,
            });
        }
        state.pending = None;
    }
}

// ── Convoke / Improvise / waterbend helper picker ────────────────────────────

#[derive(Component)]
#[require(crate::systems::game_ui::InGameRoot)]
pub struct HelperTapModal;

#[derive(Component)]
pub struct HelperTapToggle {
    pub index: usize,
}

/// Marker on a candidate row's tick text so toggles update in place.
#[derive(Component)]
pub struct HelperTapTick {
    pub index: usize,
}

#[derive(Component)]
pub struct HelperTapConfirmButton;

#[derive(Component)]
pub struct HelperTapConfirmText;

#[derive(Component)]
pub struct HelperTapCancelButton;

/// Spawn or despawn the helper-tap picker based on `HelperTapState`.
pub fn spawn_helper_tap_modal(
    mut commands: Commands,
    view: Res<CurrentView>,
    ui_fonts: Res<UiFonts>,
    state: Res<crate::game::HelperTapState>,
    existing: Query<Entity, With<HelperTapModal>>,
) {
    let want_open = state.pending.is_some();
    let is_open = !existing.is_empty();
    if want_open == is_open {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    let Some((spell_id, mechanic)) = state.pending else { return };
    let Some(cv) = &view.0 else { return };
    let name = cv
        .players
        .get(cv.your_seat)
        .and_then(|p| {
            p.hand.iter().find_map(|h| match h {
                crabomination::net::HandCardView::Known(k) if k.id == spell_id => {
                    Some(k.name.clone())
                }
                _ => None,
            })
        })
        .unwrap_or_default();
    let header = match (mechanic, state.cap) {
        (crate::game::HelperMechanic::Conspire, _) => {
            format!("Cast {name} with conspire — tap two creatures that share a colour with it, and copy it:")
        }
        (_, Some(n)) => format!("Cast {name} — tap up to {n} to help ({}):", mechanic.label()),
        (_, None) => format!("Cast {name} — tap helpers ({}):", mechanic.label()),
    };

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
            bevy::picking::Pickable::IGNORE,
            HelperTapModal,
            super::InGameRoot,
            GlobalZIndex(theme::layer::MODAL)
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(20.0)),
                    row_gap: Val::Px(8.0),
                    align_items: AlignItems::Stretch,
                    min_width: Val::Px(380.0),
                    ..default()
                },
                BackgroundColor(theme::panel_bg()),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new(header),
                    ui_fonts.tf(15.0),
                    TextColor(theme::TEXT_PRIMARY),
                ));
                for (i, (_, label)) in state.candidates.iter().enumerate() {
                    let ticked = state.selected.get(i).copied().unwrap_or(false);
                    panel
                        .spawn((
                            Button,
                            Node {
                                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                                column_gap: Val::Px(8.0),
                                ..default()
                            },
                            BackgroundColor(theme::BUTTON_INFO_BG),
                            HelperTapToggle { index: i },
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new(if ticked { "[x]" } else { "[ ]" }),
                                ui_fonts.tf(13.0),
                                TextColor(theme::TEXT_PRIMARY),
                                HelperTapTick { index: i },
                                bevy::picking::Pickable::IGNORE,
                            ));
                            b.spawn((
                                crate::mana_text::mana_text(label.clone(), 13.0, theme::TEXT_PRIMARY),
                                bevy::picking::Pickable::IGNORE,
                            ));
                        });
                }
                for (marker, bg, text) in [
                    (0u8, theme::BUTTON_INFO_BG, "Cast"),
                    (1u8, theme::BUTTON_DANGER_BG, "Cancel"),
                ] {
                    let mut btn = panel.spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        BackgroundColor(bg),
                    ));
                    if marker == 0 {
                        btn.insert(HelperTapConfirmButton);
                    } else {
                        btn.insert(HelperTapCancelButton);
                    }
                    btn.with_children(|b| {
                        let mut label = b.spawn((
                            Text::new(if marker == 0 { confirm_label(&state) } else { text.to_string() }),
                            ui_fonts.tf(13.0),
                            TextColor(theme::TEXT_PRIMARY),
                            bevy::picking::Pickable::IGNORE,
                        ));
                        if marker == 0 {
                            label.insert(HelperTapConfirmText);
                        }
                    });
                }
            });
        });
}

/// The Cast button's label: what's still to pick while a cost that takes
/// an exact count is short of it.
fn confirm_label(state: &crate::game::HelperTapState) -> String {
    match state.pending.and_then(|(_, m)| m.exact()) {
        Some(n) if state.ticked() < n => format!("Pick {} more", n - state.ticked()),
        _ => "Cast".into(),
    }
}

/// Toggle / confirm / cancel handling for the helper picker. Confirm submits
/// directly for untargeted spells; targeted ones arm the targeting cursor with
/// the chosen helpers so the click-submit routes through the helper cast action.
pub fn handle_helper_tap_buttons(
    mut state: ResMut<crate::game::HelperTapState>,
    mut targeting: ResMut<TargetingState>,
    view: Res<CurrentView>,
    outbox: Option<Res<NetOutbox>>,
    toggle_q: Query<(&Interaction, &HelperTapToggle), Changed<Interaction>>,
    confirm_q: Query<&Interaction, (Changed<Interaction>, With<HelperTapConfirmButton>)>,
    cancel_q: Query<&Interaction, (Changed<Interaction>, With<HelperTapCancelButton>)>,
    mut ticks: Query<(&mut Text, &HelperTapTick), Without<HelperTapConfirmText>>,
    mut confirm_text: Query<&mut Text, With<HelperTapConfirmText>>,
) {
    if cancel_q.iter().any(|i| *i == Interaction::Pressed) {
        state.pending = None;
        return;
    }
    for (interaction, btn) in &toggle_q {
        if *interaction == Interaction::Pressed && btn.index < state.selected.len() {
            let on = !state.selected[btn.index];
            // Waterbend {N} caps the helper count; refuse the (N+1)th tick.
            let ticked = state.selected.iter().filter(|s| **s).count() as u32;
            if on && state.cap.is_some_and(|cap| ticked >= cap) {
                continue;
            }
            state.selected[btn.index] = on;
            for (mut t, tick) in &mut ticks {
                let on = state.selected.get(tick.index).copied().unwrap_or(false);
                *t = Text::new(if on { "[x]" } else { "[ ]" });
            }
            for mut t in &mut confirm_text {
                *t = Text::new(confirm_label(&state));
            }
        }
    }
    if confirm_q.iter().any(|i| *i == Interaction::Pressed)
        && state.ready()
        && let Some((spell_id, mechanic)) = state.pending
    {
        let helpers: Vec<CardId> = state
            .candidates
            .iter()
            .zip(&state.selected)
            .filter_map(|((id, _), on)| on.then_some(*id))
            .collect();
        // Crew / Saddle act on a battlefield permanent, not a hand card:
        // they never take a target, and must not pick up an unrelated hand
        // card that happens to share the id space.
        let is_cast = !matches!(
            mechanic,
            crate::game::HelperMechanic::Crew | crate::game::HelperMechanic::Saddle
        );
        let needs_target = is_cast && view.0.as_ref().is_some_and(|cv| {
            cv.players.get(cv.your_seat).is_some_and(|p| {
                p.hand.iter().any(|h| matches!(h,
                    crabomination::net::HandCardView::Known(k)
                    if k.id == spell_id && k.needs_target))
            })
        });
        if needs_target {
            targeting.active = true;
            targeting.pending_card_id = Some(spell_id);
            targeting.pending_helpers = Some((helpers, mechanic));
        } else if let Some(outbox) = &outbox {
            outbox.submit(helper_cast_action(mechanic, spell_id, helpers, None, None));
        }
        state.pending = None;
    }
}

/// Build the cast action for a helper-tap mechanic.
pub fn helper_cast_action(
    mechanic: crate::game::HelperMechanic,
    card_id: CardId,
    helpers: Vec<CardId>,
    target: Option<Target>,
    mode: Option<usize>,
) -> GameAction {
    match mechanic {
        crate::game::HelperMechanic::Convoke => GameAction::CastSpellConvoke {
            card_id, target, additional_targets: vec![], mode, x_value: None,
            convoke_creatures: helpers,
        },
        crate::game::HelperMechanic::Waterbend => GameAction::CastSpellWaterbend {
            card_id, target, additional_targets: vec![], mode, x_value: None,
            helpers,
        },
        // Spliced clause targets are auto-aimed server-side when
        // `additional_targets` is short (CR 702.47b).
        crate::game::HelperMechanic::Splice => GameAction::CastSpellSpliced {
            card_id, target, additional_targets: vec![], mode, x_value: None,
            splice_cards: helpers,
        },
        // Crew and Saddle aren't casts: the picker's "spell" is the Vehicle
        // or Mount and its helpers are the creatures being tapped.
        crate::game::HelperMechanic::Crew => {
            GameAction::Crew { vehicle: card_id, crew_creatures: helpers }
        }
        crate::game::HelperMechanic::Saddle => {
            GameAction::Saddle { mount: card_id, creatures: helpers }
        }
        // The picker holds Cast until exactly two are ticked.
        crate::game::HelperMechanic::Conspire => match helpers.as_slice() {
            &[a, b] => GameAction::CastSpellConspire {
                card_id, conspire_creatures: [a, b], target, additional_targets: vec![], mode, x_value: None,
            },
            _ => GameAction::CastSpell { card_id, target, additional_targets: vec![], mode, x_value: None },
        },
    }
}

/// Esc dismisses any open cast-flow picker.
///
/// Each of these has a Cancel button, but a player who has just armed one
/// by mistake reaches for Esc. One system rather than a branch in each
/// handler, so a picker added later only has to be listed here — the
/// second half of that sentence ("and in the settings-toggle guard") is
/// gone: precedence is `EscSurface::Picker`, and the pause menu now
/// stands aside by opening only on an unclaimed press rather than by
/// enumerating these states.
///
/// Note this used to clear all seven states on *every* Esc press, active
/// or not — which is why `compute_esc_focus` decides ownership from
/// whether a picker is actually open. Firing unconditionally here would
/// take presses that targeting, the blocker plan and the keyboard cursor
/// were owed.
pub fn cancel_pickers_on_escape(esc: Res<crate::systems::esc::EscFocus>, mut pickers: Pickers) {
    if esc.owns(crate::systems::esc::EscSurface::Picker) {
        pickers.close();
    }
}

/// Everything a cast or activation can have open: the centred pickers and
/// the two menus at the cursor.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Pickers<'w> {
    pub alt_cast: ResMut<'w, crate::game::AltCastState>,
    pub helper_tap: ResMut<'w, crate::game::HelperTapState>,
    pub spree_cast: ResMut<'w, crate::game::SpreeCastState>,
    pub split_cast: ResMut<'w, crate::game::SplitCastState>,
    pub pay_times: ResMut<'w, crate::game::PayTimesState>,
    pub modal_cast: ResMut<'w, crate::game::PendingModalCast>,
    pub ability_menu: ResMut<'w, crate::game::AbilityMenuState>,
    pub hand_menu: ResMut<'w, super::hand_menu::HandMenuState>,
    reactions: Res<'w, crate::systems::reactions::ReactionMenu>,
    lesson: Option<Res<'w, crate::lesson::Lesson>>,
    puzzle: Option<Res<'w, crate::systems::puzzles::PuzzleRun>>,
}

impl Pickers<'_> {
    /// Whether a picker covers the middle of the table. It has the keys and
    /// the clicks until it is answered: passing priority or casting a second
    /// card behind one left it open over a game that had moved on.
    pub fn covers_table(&self) -> bool {
        self.alt_cast.pending.is_some()
            || self.helper_tap.pending.is_some()
            || self.spree_cast.pending.is_some()
            || self.split_cast.pending.is_some()
            || self.pay_times.pending.is_some()
            || self.modal_cast.card_id.is_some()
    }

    /// Whether a menu is open at the cursor. It has the keys; a click
    /// elsewhere closes it.
    pub fn menu_open(&self) -> bool {
        self.ability_menu.card_id.is_some() || self.hand_menu.card_id.is_some()
    }

    /// Whether the keyboard is a menu's: one of those, or the reactions, which
    /// are about no card and stay open whatever the game does. Or the guided
    /// game's, waiting for its Next.
    pub fn menu_has_keys(&self) -> bool {
        self.menu_open()
            || self.reactions.has_keys()
            || self.lesson.as_ref().is_some_and(|l| l.has_keys())
            || self.puzzle.as_ref().is_some_and(|p| p.is_judged())
    }

    /// Close whatever is open. Compares before it writes: a changed state
    /// rebuilds its menu.
    pub fn close(&mut self) {
        if self.alt_cast.pending.is_some() {
            *self.alt_cast = Default::default();
        }
        if self.helper_tap.pending.is_some() {
            self.helper_tap.pending = None;
        }
        if self.spree_cast.pending.is_some() {
            self.spree_cast.pending = None;
        }
        if self.split_cast.pending.is_some() {
            self.split_cast.pending = None;
        }
        if self.pay_times.pending.is_some() {
            self.pay_times.pending = None;
        }
        if self.modal_cast.card_id.is_some() {
            *self.modal_cast = Default::default();
        }
        self.close_menus();
    }

    pub fn close_menus(&mut self) {
        if self.ability_menu.card_id.is_some() {
            self.ability_menu.card_id = None;
        }
        if self.hand_menu.card_id.is_some() {
            self.hand_menu.card_id = None;
        }
    }

    /// Whether what is open is about a moment that has passed: the game is
    /// over, it isn't the viewer's to act, or the card has left the zone it
    /// was being played from. Everything here opens on the viewer's
    /// priority, for one card.
    fn stale(&self, cv: &crabomination::net::ClientView) -> bool {
        if !self.covers_table() && !self.menu_open() {
            return false;
        }
        let me = cv.your_seat;
        if cv.game_over.is_some()
            || cv.priority != me
            || cv.pending_decision.as_ref().is_some_and(|pd| pd.acting_player == me)
        {
            return true;
        }
        let Some(p) = cv.players.get(me) else { return true };
        let gone_from_hand = |id: CardId| !p.hand.iter().any(|h| h.id() == id);
        let gone_from_table = |id: CardId| !cv.battlefield.iter().any(|c| c.id == id);
        use crate::game::HelperMechanic;
        self.alt_cast.pending.is_some_and(|id| gone_from_hand(id) && !p.command.iter().any(|h| h.id() == id))
            || self.spree_cast.pending.is_some_and(gone_from_hand)
            || self.split_cast.pending.is_some_and(gone_from_hand)
            || self.pay_times.pending.is_some_and(|(id, _)| gone_from_hand(id))
            || self.helper_tap.pending.is_some_and(|(id, how)| match how {
                HelperMechanic::Crew | HelperMechanic::Saddle => gone_from_table(id),
                _ => gone_from_hand(id),
            })
            || self.modal_cast.card_id.is_some_and(|id| match self.modal_cast.prepare_source {
                Some(creature) => gone_from_table(creature),
                None => gone_from_hand(id),
            })
            || self.ability_menu.card_id.is_some_and(gone_from_table)
            || self.hand_menu.card_id.is_some_and(gone_from_hand)
    }
}

/// Close a picker the game has moved on from, and drop a target pick nobody
/// but the player asked for (one behind a server prompt stays until it is
/// answered). They used to wait for an answer or Esc: one left open while the
/// timer passed for you, or as the game ended, stayed up over the result
/// screen and its buttons did nothing. A new step is a new moment even with
/// priority back in the same frame, as when the timer passes on an empty
/// stack.
pub fn close_stale_pickers(
    view: Res<CurrentView>,
    mut pickers: Pickers,
    mut targeting: ResMut<TargetingState>,
    mut legal: ResMut<crate::game::LegalTargets>,
    mut last: Local<Option<(u32, crabomination::game::TurnStep)>>,
) {
    let Some(cv) = &view.0 else {
        *last = None;
        return;
    };
    let now = (cv.turn, cv.step);
    let moved_on = last.replace(now).is_some_and(|then| then != now);
    if pickers.stale(cv) || (moved_on && (pickers.covers_table() || pickers.menu_open())) {
        pickers.close();
    }
    if targeting.active
        && !targeting.pending_decision_target
        && (moved_on || cv.game_over.is_some() || cv.priority != cv.your_seat)
    {
        super::input::cancel_targeting(&mut targeting, &mut legal);
    }
}

#[cfg(test)]
mod stale_picker_tests {
    use super::*;
    use crabomination::game::TurnStep;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<CurrentView>()
            .init_resource::<TargetingState>()
            .init_resource::<crate::game::LegalTargets>()
            .init_resource::<crate::game::AltCastState>()
            .init_resource::<crate::game::HelperTapState>()
            .init_resource::<crate::game::SpreeCastState>()
            .init_resource::<crate::game::SplitCastState>()
            .init_resource::<crate::game::PayTimesState>()
            .init_resource::<crate::game::PendingModalCast>()
            .init_resource::<AbilityMenuState>()
            .init_resource::<super::super::hand_menu::HandMenuState>()
            .init_resource::<crate::systems::reactions::ReactionMenu>()
            .add_systems(Update, close_stale_pickers);
        app
    }

    /// The timer passes for the player with a pay-times picker open: it
    /// closes, whether priority went on or came straight back in the next
    /// step. A target pick of the player's own goes with it; one the server
    /// is waiting on stays.
    #[test]
    fn the_rope_closes_an_open_picker() {
        for (step, priority, prompted) in
            [(TurnStep::PreCombatMain, 1, true), (TurnStep::PreCombatMain, 1, false), (TurnStep::BeginCombat, 0, false)]
        {
            let mut app = app();
            let mut g = crabomination::game::two_player_game();
            g.step = TurnStep::PreCombatMain;
            g.priority.player_with_priority = 0;
            let bear = g.add_card_to_hand(0, crabomination::catalog::grizzly_bears());
            let mut cv = crabomination::server::view::project(&g, 0);
            app.insert_resource(CurrentView(Some(cv.clone())));
            app.update();
            let world = app.world_mut();
            world.resource_mut::<crate::game::PayTimesState>().pending = Some((bear, crate::game::PayTimesMechanic::Squad));
            let mut targeting = world.resource_mut::<TargetingState>();
            targeting.active = true;
            targeting.pending_decision_target = prompted;
            world.resource_mut::<CurrentView>().set_changed();
            app.update();
            assert!(app.world().resource::<crate::game::PayTimesState>().pending.is_some(), "a refresh isn't a new moment");
            assert!(app.world().resource::<TargetingState>().active);

            (cv.step, cv.priority) = (step, priority);
            app.world_mut().resource_mut::<CurrentView>().0 = Some(cv);
            app.update();
            assert!(app.world().resource::<crate::game::PayTimesState>().pending.is_none(), "{step:?}");
            assert_eq!(app.world().resource::<TargetingState>().active, prompted, "{step:?}");
        }
    }
}

#[cfg(test)]
mod alt_cast_tests {
    use super::alt_cast_action;
    use crabomination::card::CardId;
    use crabomination::game::GameAction;

    /// A commander's alt cost goes through `CastFromCommandZone` (the engine
    /// adds the tax and knows the card is in the command zone); a hand card's
    /// stays `CastSpellAlternative`, which the engine rejects off-hand.
    #[test]
    fn command_zone_alt_cast_submits_the_command_zone_action() {
        let spell = CardId(7);
        assert!(matches!(
            alt_cast_action(spell, None, true, false),
            GameAction::CastFromCommandZone { card_id, alternative: true, pitch_card: None, .. }
                if card_id == spell
        ));
        assert!(matches!(
            alt_cast_action(spell, Some(CardId(9)), false, false),
            GameAction::CastSpellAlternative { card_id, pitch_card: Some(CardId(9)), .. }
                if card_id == spell
        ));
    }

    /// CR 118.9a — the granted button of a two-cost hand card submits the
    /// granted cast (Henzie's blitz), not the printed one (dash).
    #[test]
    fn granted_alt_cast_submits_the_granted_action() {
        let spell = CardId(7);
        assert!(matches!(
            alt_cast_action(spell, None, false, true),
            GameAction::CastSpellGrantedAlternative { card_id, .. } if card_id == spell
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabomination::catalog;
    use crabomination::game::TurnStep;

    /// A Vehicle, an Equipment, a Mount and a morph have no activated ability, and a menu all the same.
    #[test]
    fn what_is_no_ability_opens_the_menu_too() {
        let mut state = crabomination::demo::build_demo_state_seeded(7);
        state.step = TurnStep::PreCombatMain;
        state.battlefield.clear();
        let bear = state.add_card_to_battlefield(0, catalog::grizzly_bears());
        let copter = state.add_card_to_battlefield(0, catalog::smugglers_copter());
        let greaves = state.add_card_to_battlefield(0, catalog::lightning_greaves());
        let theirs = state.add_card_to_battlefield(1, catalog::smugglers_copter());
        let hidden = state.add_card_to_battlefield(0, catalog::exalted_angel());
        state.battlefield_find_mut(hidden).unwrap().turn_face_down();
        state.players[0].wants_ui = true;
        let cv = crabomination::server::view::project(&state, 0);
        let pv = |id| cv.battlefield.iter().find(|p| p.id == id).unwrap();
        assert_eq!(permanent_actions(&cv, pv(greaves)), [(PermanentAction::Equip, "Equip {0}".to_string())]);
        assert_eq!(permanent_actions(&cv, pv(copter)), [(PermanentAction::Crew, "Crew 1".to_string())]);
        let has = |id| has_ability_menu_entry(&cv, pv(id));
        assert_eq!([bear, copter, greaves, hidden, theirs].map(has), [false, true, true, true, false]);
        let open = state.add_card_to_battlefield(1, catalog::excavation());
        let cv = crabomination::server::view::project(&state, 0);
        assert!(has_ability_menu_entry(&cv, cv.battlefield.iter().find(|p| p.id == open).unwrap()), "any player may");
        // And they glow when they can be used.
        assert_eq!((cv.equip_ready.clone(), cv.crew_ready.clone()), (vec![greaves], vec![copter]));
    }
}
