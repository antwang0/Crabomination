//! The bot's sink for a "{cost}: Transform this" activation — the Incubator
//! token's (CR 701.53). No generator built one, so every incubated token
//! stayed an inert artifact and Brimaz, Blight of Oreskos's whole engine was
//! dead in self-play (1 win in 60 four-seat pods). Only a noncreature face
//! that would survive as a creature is flipped, so a counterless Incubator
//! is never turned into a 0/0 that dies at once.

use crate::card::CounterType;
use crate::effect::{Effect, Selector};
use crate::game::GameState;
use crate::game::types::GameAction;

/// Pods: the first "exile this, then return it transformed" activation of a
/// creature whose back face is a Saga (Urabrask // The Great Work) that the
/// engine accepts — its gate (three instants and sorceries this turn) is the
/// moment the Saga pays. Commander games only, so two-player play is
/// unchanged.
pub(super) fn pick_flip_to_saga(state: &GameState, seat: usize) -> Option<GameAction> {
    if state.players[seat].commanders.is_empty() {
        return None;
    }
    for card in state.battlefield.iter().filter(|c| c.controller == seat && c.definition.is_creature()) {
        let Some(back) = card.definition.back_face.as_deref() else { continue };
        if !back.subtypes.enchantment_subtypes.contains(&crate::card::EnchantmentSubtype::Saga) {
            continue;
        }
        for (idx, ab) in card.definition.activated_abilities.iter().enumerate() {
            if !matches!(ab.effect, Effect::ExileSelfReturnTransformed | Effect::ExileSelfReturnTransformedToOwner) {
                continue;
            }
            let action = GameAction::ActivateAbility {
                card_id: card.id,
                ability_index: idx,
                target: None,
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            if state.would_accept(action.clone()) {
                return Some(action);
            }
        }
    }
    None
}

/// Pods: a creature's "{cost}: transform this" (Aang, Swift Savior's Waterbend
/// {8}) or "exile this, then return it transformed" (Nicol Bolas, the Ravager)
/// whose back face is an upgrade — a bigger creature, or a planeswalker. The
/// census never saw either taken: `pick_transform_self` flips noncreatures only.
/// A waterbend cost is paid from mana here (the helpers are optional). Commander
/// games only, so two-player play is unchanged.
pub(super) fn pick_creature_upgrade_transform(state: &GameState, seat: usize) -> Option<GameAction> {
    if state.players[seat].commanders.is_empty() {
        return None;
    }
    for card in state.battlefield.iter().filter(|c| c.controller == seat && c.definition.is_creature()) {
        let Some(back) = card.definition.back_face.as_deref() else { continue };
        let upgrade = back.is_planeswalker()
            || back.is_creature()
                && back.power + back.toughness > card.definition.power + card.definition.toughness;
        if !upgrade {
            continue;
        }
        for (idx, ab) in card.definition.activated_abilities.iter().enumerate() {
            if ab.sac_cost
                || ab.exhaust
                || !(ability_transforms_self(&ab.effect) || matches!(ab.effect, Effect::ExileSelfReturnTransformed | Effect::ExileSelfReturnTransformedToOwner))
            {
                continue;
            }
            let action = GameAction::ActivateAbility {
                card_id: card.id,
                ability_index: idx,
                target: None,
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            if state.would_accept(action.clone()) {
                return Some(action);
            }
        }
    }
    None
}

/// Pods: a noncreature's craft — "with one of each" (CR 702.167a — Throne of
/// the Grim Captain) or "with N [filter]" — into a creature back face, when
/// the board pieces it would exile are worth less than that creature
/// (graveyard cards are free). No sink asked for a noncreature's
/// exile-and-return, so a census never saw one crafted. Commander games
/// only, so two-player play is unchanged.
pub(super) fn pick_craft_into_creature(state: &GameState, seat: usize) -> Option<GameAction> {
    if state.players[seat].commanders.is_empty() {
        return None;
    }
    for card in state.battlefield.iter().filter(|c| c.controller == seat && !state.computed_is_creature(c)) {
        let Some(back) = card.definition.back_face.as_deref() else { continue };
        if !back.is_creature() {
            continue;
        }
        for (idx, ab) in card.definition.activated_abilities.iter().enumerate() {
            if !matches!(ab.effect, Effect::ExileSelfReturnTransformed | Effect::ExileSelfReturnTransformedToOwner) {
                continue;
            }
            // "Craft with one of each" or "craft with N [filter]" (Sunbird
            // Standard, Altar of the Wretched — never crafted in 60 Tetzin
            // pods, seed 9443, before the plain shape was read here).
            let picks = if !ab.craft_exile_each.is_empty() {
                state.craft_each_picks(seat, card.id, &ab.craft_exile_each)
            } else if let Some((filter, n)) = ab.craft_exile_cost.as_ref() {
                state.craft_cost_picks(seat, card.id, filter, *n, ab.craft_or_more)
            } else {
                None
            };
            let Some(picks) = picks else { continue };
            let spent: i64 = picks
                .iter()
                .filter(|(_, in_gy)| !in_gy)
                .filter_map(|(id, _)| state.computed_permanent(*id))
                .map(|cp| i64::from(cp.power.max(0)) + i64::from(cp.toughness.max(0)))
                .sum::<i64>();
            let (bp, bt) = crafted_pt(state, back, &picks);
            if bt <= 0 || spent >= i64::from(bp) + i64::from(bt) {
                continue;
            }
            let action = GameAction::ActivateAbility {
                card_id: card.id,
                ability_index: idx,
                target: None,
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            if state.would_accept(action.clone()) {
                return Some(action);
            }
        }
    }
    None
}

/// The back face's P/T once crafted from `picks`: its printed numbers, or
/// what a craft CDA would read off the exiled cards (CR 702.167c).
fn crafted_pt(state: &GameState, back: &crate::card::CardDefinition, picks: &[(crate::card::CardId, bool)]) -> (i32, i32) {
    use crate::card::DynamicPt;
    let defs = || {
        picks.iter().filter_map(|(id, _)| {
            state.find_card_anywhere(*id).map(|c| c.definition.clone())
        })
    };
    match back.dynamic_pt {
        Some(DynamicPt::ExiledWithSourceColorCount) => {
            let mut set = crate::mana::ColorSet::empty();
            for d in defs() {
                for c in d.printed_color_set().iter() {
                    set.insert(c);
                }
            }
            (set.len() as i32, set.len() as i32)
        }
        Some(DynamicPt::ExiledWithSourceTotalPower) => {
            let p = defs().map(|d| d.power).fold(0i32, i32::saturating_add);
            (p, p)
        }
        Some(DynamicPt::ExiledWithSourceTotalPowerFixedToughness { base_t }) => {
            (defs().map(|d| d.power).fold(0i32, i32::saturating_add), base_t)
        }
        _ => (back.power, back.toughness),
    }
}

/// The ability transforms its own source.
pub(super) fn ability_transforms_self(e: &Effect) -> bool {
    matches!(e, Effect::Transform { what: Selector::This })
}

/// The first "{cost}: transform this" activation `seat` can pay for whose
/// back face is a creature with positive toughness once its counters count.
pub(super) fn pick_transform_self(state: &GameState, seat: usize) -> Option<GameAction> {
    for card in state.battlefield.iter().filter(|c| c.controller == seat) {
        if card.definition.is_creature() {
            if let Some(action) = pick_exile_x_transform(state, seat, card) {
                return Some(action);
            }
            continue;
        }
        let Some(back) = card.definition.back_face.as_deref() else { continue };
        let toughness = back.toughness + card.counter_count(CounterType::PlusOnePlusOne) as i32
            - card.counter_count(CounterType::MinusOneMinusOne) as i32;
        if !back.is_creature() || toughness <= 0 {
            continue;
        }
        for (idx, ab) in card.definition.activated_abilities.iter().enumerate() {
            if ab.sac_cost || ab.exhaust || !ability_transforms_self(&ab.effect) {
                continue;
            }
            let action = GameAction::ActivateAbility {
                card_id: card.id,
                ability_index: idx,
                target: None,
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            if state.would_accept(action.clone()) {
                return Some(action);
            }
        }
    }
    None
}

/// A creature's "{X}…, Exile X creature cards from your graveyard: Transform"
/// (Ludevic, Necrogenius): the largest payable X, since each card is a
/// counter on the back face.
fn pick_exile_x_transform(state: &GameState, seat: usize, card: &crate::card::CardInstance) -> Option<GameAction> {
    let back = card.definition.back_face.as_deref()?;
    if !back.is_creature() {
        return None;
    }
    for (idx, ab) in card.definition.activated_abilities.iter().enumerate() {
        if !ab.exile_other_x || ab.sac_cost || ab.exhaust || !ability_transforms_self(&ab.effect) {
            continue;
        }
        let Some((filter, _)) = ab.exile_other_filter.as_ref() else { continue };
        let fodder = state.players[seat]
            .graveyard
            .iter()
            .filter(|c| state.evaluate_requirement_on_card(filter, c, seat))
            .count() as u32;
        for x in (1..=fodder).rev() {
            let action = GameAction::ActivateAbility {
                card_id: card.id,
                ability_index: idx,
                target: None,
                additional_targets: Vec::new(),
                x_value: Some(x),
                mode: None,
            };
            if state.would_accept(action.clone()) {
                return Some(action);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::types::TurnStep;
    use crate::mana::Color;

    /// Aang, Swift Savior waterbends into Aang and La (a 5/5 over a 2/3) in a
    /// pod with mana for {8}; a two-player seat (no commander) keeps him.
    #[test]
    fn aang_swift_savior_flips_when_eight_mana_is_open() {
        let mut g = crate::game::multi_player_game(3);
        let aang = g.add_card_to_battlefield(0, crate::catalog::aang_swift_savior());
        g.step = TurnStep::PostCombatMain;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.players[0].mana_pool.add_colorless(8);
        assert!(pick_creature_upgrade_transform(&g, 0).is_none(), "no commander: not a pod seat");
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        let a = pick_creature_upgrade_transform(&g, 0).expect("flip");
        assert!(matches!(a, GameAction::ActivateAbility { card_id, .. } if card_id == aang));
    }

    /// Urabrask flips into The Great Work in a pod once three instants and
    /// sorceries were cast this turn, and not before.
    #[test]
    fn urabrask_flips_after_three_spells() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        let ura = g.add_card_to_battlefield(0, crate::catalog::urabrask());
        g.step = TurnStep::PreCombatMain;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.players[0].mana_pool.add(Color::Red, 1);
        assert!(pick_flip_to_saga(&g, 0).is_none(), "no spells yet");
        g.players[0].instants_or_sorceries_cast_this_turn = 3;
        let a = pick_flip_to_saga(&g, 0).expect("flip");
        assert!(matches!(a, GameAction::ActivateAbility { card_id, .. } if card_id == ura));
    }

    /// Throne of the Grim Captain is crafted in a pod once a Dinosaur, a
    /// Merfolk, a Pirate and a Vampire are at hand, graveyard cards first.
    #[test]
    fn throne_of_the_grim_captain_crafts_when_all_four_types_are_at_hand() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        let throne = g.add_card_to_battlefield(0, crate::catalog::throne_of_the_grim_captain());
        g.step = TurnStep::PreCombatMain;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.players[0].mana_pool.add_colorless(4);
        g.add_card_to_graveyard(0, crate::catalog::vampire_nighthawk());
        g.add_card_to_graveyard(0, crate::catalog::dinosaur_hunter());
        g.add_card_to_graveyard(0, crate::catalog::grim_giganotosaurus());
        assert!(pick_craft_into_creature(&g, 0).is_none(), "no Merfolk yet");
        g.add_card_to_graveyard(0, crate::catalog::silvergill_peddler());
        let a = pick_craft_into_creature(&g, 0).expect("craft");
        assert!(matches!(a, GameAction::ActivateAbility { card_id, ability_index: 1, .. } if card_id == throne));
    }

    /// Sunbird Standard crafts with one or more in a pod once its graveyard
    /// holds coloured cards (an Effigy of 0/0 would die, so not before).
    #[test]
    fn sunbird_standard_crafts_once_its_graveyard_has_colour() {
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![crate::catalog::grizzly_bears()]);
        let sunbird = g.add_card_to_battlefield(0, crate::catalog::sunbird_standard());
        g.step = TurnStep::PreCombatMain;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.players[0].mana_pool.add_colorless(5);
        g.add_card_to_graveyard(0, crate::catalog::ornithopter());
        assert!(pick_craft_into_creature(&g, 0).is_none(), "a colourless pile makes a 0/0");
        g.add_card_to_graveyard(0, crate::catalog::lightning_bolt());
        let a = pick_craft_into_creature(&g, 0).expect("craft");
        assert!(matches!(a, GameAction::ActivateAbility { card_id, ability_index: 1, .. } if card_id == sunbird));
    }
}

/// Arena's specialize, from the battlefield or (Karlach) the graveyard: the
/// face whose discard gives up the cheapest card. Gated by an ability no paper
/// card has, so no paper game asks.
pub(super) fn pick_specialize(state: &GameState, seat: usize) -> Option<GameAction> {
    let mine = state.battlefield.iter().filter(|c| c.controller == seat).map(|c| (c, false));
    let buried = state.players[seat].graveyard.iter().map(|c| (c, true));
    let mut best: Option<(u32, GameAction)> = None;
    for (card, in_graveyard) in mine.chain(buried) {
        for (idx, ab) in card.definition.activated_abilities.iter().enumerate() {
            if ab.from_graveyard != in_graveyard || !matches!(ab.effect, Effect::Specialize { quiet: false, .. }) {
                continue;
            }
            let Some((fodder, _)) = &ab.discard_cost else { continue };
            let Some(price) = state.players[seat]
                .hand
                .iter()
                .filter(|c| state.evaluate_requirement_on_card(fodder, c, seat))
                .map(|c| c.definition.cost.cmc())
                .min()
            else {
                continue;
            };
            if best.as_ref().is_some_and(|(p, _)| *p <= price) {
                continue;
            }
            let action = GameAction::ActivateAbility {
                card_id: card.id,
                ability_index: idx,
                target: None,
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            if state.would_accept(action.clone()) {
                best = Some((price, action));
            }
        }
    }
    best.map(|(_, action)| action)
}
