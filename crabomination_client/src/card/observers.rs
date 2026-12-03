use bevy::prelude::*;

use super::components::{BattlefieldCard, CardHoverLift, CardHovered, HandCard, OpponentHandPointer, PointerHovered, BF_HOVER_LIFT, HOVER_LIFT_AMOUNT};

/// Pointer onto a mesh of a face-down opponent hand card: mark the card
/// (its parent) as under the pointer.
pub fn on_opponent_hand_over(ev: On<PointerOver>, parents: Query<&ChildOf>, mut commands: Commands) {
    if let Ok(child_of) = parents.get(ev.entity)
        && let Ok(mut ec) = commands.get_entity(child_of.parent())
    {
        ec.try_insert(OpponentHandPointer);
    }
}

pub fn on_opponent_hand_out(ev: On<PointerOut>, parents: Query<&ChildOf>, mut commands: Commands) {
    if let Ok(child_of) = parents.get(ev.entity)
        && let Ok(mut ec) = commands.get_entity(child_of.parent())
    {
        ec.try_remove::<OpponentHandPointer>();
    }
}

pub fn on_card_over(
    ev: On<PointerOver>,
    parents: Query<&ChildOf>,
    mut commands: Commands,
    mut lifts: Query<(&Transform, &mut CardHoverLift, Option<&HandCard>, Option<&BattlefieldCard>)>,
) {
    let hit_entity = ev.entity;
    if let Ok(child_of) = parents.get(hit_entity) {
        let parent = child_of.parent();
        if let Ok(mut ec) = commands.get_entity(parent) {
            ec.insert((CardHovered, PointerHovered));
        }
        if let Ok((transform, mut lift, hand_card, battlefield)) = lifts.get_mut(parent) {
            let target = if hand_card.is_some() {
                HOVER_LIFT_AMOUNT
            } else if battlefield.is_some() {
                BF_HOVER_LIFT
            } else {
                return;
            };
            lift.base_translation = transform.translation - Vec3::Y * lift.current_lift;
            lift.target_lift = target;
        }
    }
}

pub fn on_card_out(
    ev: On<PointerOut>,
    parents: Query<&ChildOf>,
    mut commands: Commands,
    mut lifts: Query<&mut CardHoverLift>,
) {
    let hit_entity = ev.entity;
    if let Ok(child_of) = parents.get(hit_entity) {
        let parent = child_of.parent();
        if let Ok(mut ec) = commands.get_entity(parent) {
            ec.remove::<(CardHovered, PointerHovered)>();
        }
        if let Ok(mut lift) = lifts.get_mut(parent) {
            lift.target_lift = 0.0;
        }
    }
}
