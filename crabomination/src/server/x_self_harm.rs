//! "Earthquake deals X damage to each creature without flying and each
//! player" also deals X to its caster. The X sizer poured the whole pool into
//! X, so a seat at 11 life with twelve mana cast Earthquake for 11 and drew
//! the game (CR 104.4a) where X = 10 killed both opponents and won. Any X
//! spell (or X creature's ETB) whose X damage or life loss reaches its own
//! caster is capped at the caster's life − 1, halved per X doubler.

use crate::card::CardDefinition;
use crate::effect::{Effect, PlayerRef, Selector, Value};
use crate::game::GameState;

/// Does `who` name the caster among the players it covers?
fn covers_caster(who: &Selector) -> bool {
    matches!(who, Selector::Player(PlayerRef::EachPlayer | PlayerRef::You) | Selector::You)
}

/// Is this leaf X damage or X life loss aimed at the caster?
fn leaf_hits_caster(e: &Effect) -> bool {
    match e {
        Effect::DealDamage { to, amount: Value::XFromCost } => covers_caster(to),
        Effect::LoseLife { who, amount: Value::XFromCost } => covers_caster(who),
        _ => false,
    }
}

/// True when `def`'s X damage or life loss reaches its caster: directly
/// (`DealDamage { to: each player }`) or through a per-player loop
/// (`ForEach { each player } { DealDamage { to: TriggerSource } }`).
pub(super) fn x_hits_caster(def: &CardDefinition) -> bool {
    // A creature's own ETB reads its X too (Exocrine: "it deals X damage to
    // each player").
    let etb = def.triggered_abilities.iter().filter(|t| {
        t.event.kind == crate::effect::EventKind::EntersBattlefield
            && t.event.scope == crate::effect::EventScope::SelfSource
    });
    std::iter::once(&def.effect).chain(etb.map(|t| &t.effect)).any(effect_hits_caster)
}

fn effect_hits_caster(effect: &Effect) -> bool {
    effect.any_nested(&|e| match e {
        Effect::ForEach { selector, body } if covers_caster(selector) => body.any_nested(&|inner| {
            matches!(
                inner,
                Effect::DealDamage { to: Selector::TriggerSource, amount: Value::XFromCost }
                    | Effect::LoseLife { who: Selector::TriggerSource, amount: Value::XFromCost }
            )
        }),
        other => leaf_hits_caster(other),
    })
}

/// Copies of `def` `seat`'s board can make as it is cast: each mana source
/// whose rider copies the spell it funds (Pyromancer's Goggles, Primal
/// Wellspring, Sunken Palace) and each "whenever you cast …, copy it" trigger.
/// Over-counts (the rider needs its mana spent, the trigger its filter met),
/// which only lowers the cap.
pub(super) fn copy_sources(state: &GameState, seat: usize, def: &CardDefinition) -> u32 {
    use crate::effect::{EventKind, ManaPayload};
    use crate::mana::SpendRestriction as SR;
    let instant_or_sorcery = def.is_instant() || def.is_sorcery();
    let red = def.cost.color_set().contains(crate::mana::Color::Red);
    let copies_spell = |e: &Effect| {
        matches!(
            e,
            Effect::CopySpell { .. } | Effect::CopySpellMayChooseTargets { .. } | Effect::CopySpellWithRiders { .. }
        )
    };
    let rider = |e: &Effect| match e {
        Effect::AddMana { pool: ManaPayload::Restricted(_, r), .. } => match r {
            SR::RedInstantSorceryCopy => instant_or_sorcery && red,
            SR::InstantSorceryCopy => instant_or_sorcery,
            SR::SpellOrAbilityCopy => true,
            _ => false,
        },
        _ => false,
    };
    let n = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat)
        .map(|c| {
            let mana = c.definition.activated_abilities.iter().filter(|a| a.effect.any_nested(&rider)).count();
            let cast = c
                .definition
                .triggered_abilities
                .iter()
                .filter(|t| t.event.kind == EventKind::SpellCast && t.effect.any_nested(&copies_spell))
                .count();
            mana + cast
        })
        .sum::<usize>();
    n.min(16) as u32
}

/// The factor `seat`'s own sources' damage is multiplied by (Fiery
/// Emancipation, City on Fire; CR 614.2), capped.
pub(super) fn damage_factor(state: &GameState, seat: usize) -> i32 {
    state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat)
        .flat_map(|c| state.live_statics(c).iter())
        .filter_map(|sa| match sa.effect {
            crate::effect::StaticEffect::MultiplyDamageFromYourSources { factor } => Some(factor as i32),
            _ => None,
        })
        .fold(1i32, |a, f| a.saturating_mul(f.max(1)))
        .min(1 << 16)
}

/// The most X `seat` may declare for `def` without killing itself — halved
/// per "double X" cast trigger of its own (Unbound Flourishing doubled an
/// Exocrine's X from 6 to 12 at 5 life, an all-lose pod, seed 4400324), and
/// split across the copies its board makes (a Pyromancer's Goggles copy of
/// Earthquake for 9 at 10 life drew a 3-seat pod, 31955 game 1744).
pub(super) fn self_harm_x_cap(state: &GameState, seat: usize, def: &CardDefinition) -> Option<u32> {
    if !x_hits_caster(def) {
        return None;
    }
    let doublers = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat)
        .flat_map(|c| c.definition.triggered_abilities.iter())
        .filter(|t| t.effect.any_nested(&|e| matches!(e, Effect::DoubleXOfSpell { .. })))
        .count()
        .min(16) as u32;
    let copies = if def.is_permanent() { 0 } else { copy_sources(state, seat, def) };
    Some(((state.effective_life(seat) - 1).max(0) as u32 / (1 + copies)) >> doublers)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CR 104.4a — Exocrine's ETB deals X to each player, its caster
    /// included; under Unbound Flourishing the X doubles, so at 5 life the
    /// cap is 2 (an X of 6 doubled to 12 drew a four-seat pod, seed 4400324).
    #[test]
    fn an_etb_x_and_an_x_doubler_cap_the_caster_alive() {
        let exocrine = crate::catalog::exocrine();
        assert!(x_hits_caster(&exocrine));
        let mut g = crate::game::multi_player_game(3);
        g.players[0].life = 5;
        assert_eq!(self_harm_x_cap(&g, 0, &exocrine), Some(4));
        g.add_card_to_battlefield(0, crate::catalog::unbound_flourishing());
        assert_eq!(self_harm_x_cap(&g, 0, &exocrine), Some(2));
    }

    /// CR 707.10 / 104.4a — a copy of Earthquake deals its X again: at 10
    /// life with Pyromancer's Goggles out the cap is 4 (two hits of 4), not 9
    /// (Goggles' copy of an X = 9 Earthquake drew 31955 game 1744).
    #[test]
    fn a_spell_copier_splits_the_cap() {
        let quake = crate::catalog::earthquake();
        let mut g = crate::game::multi_player_game(3);
        g.players[0].life = 10;
        assert_eq!(self_harm_x_cap(&g, 0, &quake), Some(9));
        g.add_card_to_battlefield(0, crate::catalog::pyromancers_goggles());
        assert_eq!(self_harm_x_cap(&g, 0, &quake), Some(4));
    }

    /// CR 104.4a / 614.2 / 707.10 — a pod seat doesn't cast symmetric burn
    /// that kills it once its damage multiplier and spell copier count:
    /// Flame Rift (4 to each player) under Fiery Emancipation is 12, and with
    /// Pyromancer's Goggles' copy 24 — at 20 life, an eight-seat draw (31965
    /// game 175). Bare, it is cast.
    #[test]
    fn a_multiplied_and_copied_symmetric_burn_that_kills_its_caster_is_held() {
        let mut g = crate::game::multi_player_game(3);
        let rift = g.add_card_to_hand(0, crate::catalog::flame_rift());
        let cast = crate::game::GameAction::CastSpell {
            card_id: rift,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert!(!crate::server::bot::kills_self(&g, 0, &cast), "4 at 40 life");
        g.players[0].life = 20;
        g.add_card_to_battlefield(0, crate::catalog::fiery_emancipation());
        assert!(!crate::server::bot::kills_self(&g, 0, &cast), "12 at 20 life");
        g.add_card_to_battlefield(0, crate::catalog::pyromancers_goggles());
        assert!(crate::server::bot::kills_self(&g, 0, &cast), "twice 12 at 20 life");
    }
}
