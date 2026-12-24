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

/// The factor `seat`'s own sources' damage to `seat` is multiplied by (CR
/// 614.2), capped: its own Fiery Emancipation / City on Fire, any seat's
/// Furnace of Rath / Dictate of the Twin Gods, and its own "damage to you is
/// doubled" (Goldnight Castigator).
pub(super) fn damage_factor(state: &GameState, seat: usize) -> i32 {
    use crate::effect::StaticEffect as S;
    let own = state
        .battlefield
        .iter()
        .filter(|c| c.controller == seat)
        .flat_map(|c| state.live_statics(c).iter())
        .fold(1i32, |a, sa| match sa.effect {
            S::MultiplyDamageFromYourSources { factor } => a.saturating_mul((factor as i32).max(1)),
            S::DoubleDamageToYou => a.saturating_mul(2),
            _ => a,
        });
    own.saturating_mul(1 << state.damage_doublers().min(16)).min(1 << 16)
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
    // Pods: the damage multipliers too (an opponent's Dictate of the Twin Gods
    // turned an Exocrine for 10 at 20 life into 20 to each player, a two-seat
    // draw: audit seed 3280080).
    let factor = if state.commander_game() { damage_factor(state, seat).max(1) as u32 } else { 1 };
    Some(((state.effective_life(seat) - 1).max(0) as u32 / (1 + copies) / factor) >> doublers)
}

/// CR 104.4a — damage `eff` deals `seat` through a per-permanent each-player
/// burn (Acidic Soil: one for each land they control), read off `seat`'s board
/// now. A seat at 7 life with 10 lands cast it into the last opponent and drew
/// the game (7 seats 32753 game 346).
pub(super) fn per_permanent_self_damage(state: &GameState, seat: usize, eff: &Effect) -> i32 {
    let ctx = crate::game::effects::EffectContext::for_spell(seat, None, 0, 0);
    let total = std::cell::Cell::new(0i32);
    eff.any_nested(&|e| {
        if let Effect::DealDamageToEachPlayerPerPermanent { filter, amount, flat } = e {
            let n = state
                .battlefield
                .iter()
                .filter(|c| c.controller == seat && state.evaluate_requirement_on_card(filter, c, seat))
                .count() as i32;
            let per = state.evaluate_value(amount, &ctx).clamp(0, 1 << 20);
            let dmg = if *flat { if n > 0 { per } else { 0 } } else { per.saturating_mul(n) };
            total.set(total.get().saturating_add(dmg));
        }
        false
    });
    total.get()
}

/// CR 104.4a — life `seat` loses and damage it is dealt by the self-ETB of the
/// permanent spell `a` casts (hand or command zone), its amounts evaluated
/// now: `(loss, damage)`. Themberchaud ("X damage to … each player, where X
/// is the number of Mountains you control") at 9 life with 10 Mountains drew
/// a pod it was level in (4 seats 32730 g826); `kills_self` read only the
/// spell's own effect. `X` costs are [`self_harm_x_cap`]'s.
pub(super) fn etb_self_harm(state: &GameState, seat: usize, a: &crate::game::GameAction) -> (i32, i32) {
    let Some(c) = (match a {
        crate::game::GameAction::CastSpell { card_id, .. } | crate::game::GameAction::CastFromCommandZone { card_id, .. } => {
            state.find_card_anywhere(*card_id).filter(|c| c.owner == seat && c.definition.is_permanent())
        }
        _ => None,
    }) else {
        return copied_etb_harm(state, seat, a);
    };
    etb_harm_of(state, seat, c)
}

/// The same harm for the token copies `a` makes of its targets: each enters
/// and sets off the copied ETB under `seat`. Twinflame on the seat's own
/// Themberchaud at 15 life with a doubler out dealt 20 to every player (7
/// seats 32844 game 430, a draw).
fn copied_etb_harm(state: &GameState, seat: usize, a: &crate::game::GameAction) -> (i32, i32) {
    use crate::game::{GameAction, Target};
    let (effect, target, additional) = match a {
        GameAction::CastSpell { card_id, target, additional_targets, .. }
        | GameAction::CastFlashback { card_id, target, additional_targets, .. } => {
            (state.find_card_anywhere(*card_id).map(|c| &c.definition.effect), target, additional_targets)
        }
        GameAction::ActivateAbility { card_id, ability_index, target, additional_targets, .. } => (
            state
                .battlefield_find(*card_id)
                .and_then(|c| c.definition.activated_abilities.get(*ability_index))
                .map(|ab| &ab.effect),
            target,
            additional_targets,
        ),
        _ => return (0, 0),
    };
    let copies = effect.is_some_and(|e| {
        e.any_nested(&|e| {
            matches!(e, Effect::CreateTokenCopyOf {
                who: PlayerRef::You,
                source: Selector::Target(_) | Selector::TargetFiltered { .. },
                ..
            } | Effect::CreateTokenCopiesHasteSac {
                who: PlayerRef::You,
                source: Selector::Target(_) | Selector::TargetFiltered { .. },
                ..
            })
        })
    });
    if !copies {
        return (0, 0);
    }
    target
        .iter()
        .chain(additional)
        .filter_map(|t| match t {
            Target::Permanent(id) => state.battlefield_find(*id),
            Target::Player(_) => None,
        })
        .map(|c| etb_harm_of(state, seat, c))
        .fold((0, 0), |(l, d), (loss, damage)| (l.saturating_add(loss), d.saturating_add(damage)))
}

/// [`etb_self_harm`]'s reading of card `c` entering under `seat`: the life
/// `seat` loses and the damage it is dealt by `c`'s own ETB, doublers counted.
pub(super) fn etb_harm_of(state: &GameState, seat: usize, c: &crate::card::CardInstance) -> (i32, i32) {
    use crate::effect::{EventKind, EventScope, StaticEffect};
    let ctx = crate::game::effects::EffectContext::for_spell(seat, None, 0, 0);
    let eval = |v: &Value| match v {
        Value::XFromCost => 0,
        v => state.evaluate_value(v, &ctx).clamp(0, 1 << 20),
    };
    let (loss, damage) = (std::cell::Cell::new(0i32), std::cell::Cell::new(0i32));
    let add = |cell: &std::cell::Cell<i32>, v: &Value| cell.set(cell.get().saturating_add(eval(v)));
    let leaf = |e: &Effect, each: bool| match e {
        Effect::DealDamage { to, amount } if covers_caster(to) || (each && matches!(to, Selector::TriggerSource)) => {
            add(&damage, amount)
        }
        Effect::LoseLife { who, amount } if covers_caster(who) || (each && matches!(who, Selector::TriggerSource)) => {
            add(&loss, amount)
        }
        _ => {}
    };
    for t in c.definition.triggered_abilities.iter() {
        if t.event.kind != EventKind::EntersBattlefield || t.event.scope != EventScope::SelfSource {
            continue;
        }
        t.effect.any_nested(&|e| {
            match e {
                Effect::ForEach { selector, body } if covers_caster(selector) => {
                    body.any_nested(&|inner| {
                        leaf(inner, true);
                        false
                    });
                }
                Effect::ForEach { .. } => {}
                other => leaf(other, false),
            }
            false
        });
    }
    // CR 603.2d — Panharmonicon-style doublers of `seat` fire the ETB again.
    let fires = 1 + state
        .battlefield
        .iter()
        .filter(|o| o.controller == seat)
        .flat_map(|o| state.live_statics(o).iter())
        .filter(|sa| {
            matches!(&sa.effect, StaticEffect::DoubleControllerEtbTriggers { entering }
                if matches!(entering, crate::card::SelectionRequirement::Any)
                    || state.evaluate_requirement_on_card(entering, c, seat))
        })
        .count()
        .min(8) as i32;
    (loss.get().saturating_mul(fires), damage.get().saturating_mul(fires))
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

    /// Electroduplicate on the seat's own Themberchaud, cast or flashed back, dealt
    /// 27 to every player (6 seats 33801 game 650, a draw at 12 life).
    #[test]
    fn a_hasty_copy_of_a_self_burning_etb_is_held() {
        let mut g = crate::game::multi_player_game(3);
        for _ in 0..10 {
            g.add_card_to_battlefield(0, crate::catalog::mountain());
        }
        g.players[0].life = 9;
        let dragon = g.add_card_to_battlefield(0, crate::catalog::themberchaud());
        let target = Some(crate::game::Target::Permanent(dragon));
        let hand = g.add_card_to_hand(0, crate::catalog::electroduplicate());
        let buried = g.add_card_to_graveyard(0, crate::catalog::electroduplicate());
        let isamaru = g.add_card_to_exile(0, crate::catalog::isamaru_hound_of_konda());
        g.players[0].commanders.push(isamaru);
        let (mode, x_value) = (None, None);
        for a in [
            crate::game::GameAction::CastSpell { card_id: hand, target: target.clone(), additional_targets: vec![], mode, x_value },
            crate::game::GameAction::CastFlashback { card_id: buried, target: target.clone(), additional_targets: vec![], mode, x_value },
        ] {
            assert_eq!(etb_self_harm(&g, 0, &a), (0, 10));
        }
    }

    /// CR 104.4a / 903.8 — Themberchaud's ETB deals X (your Mountains) to
    /// each player, its caster included: at 9 life with 10 Mountains it is not
    /// cast, from the hand or the command zone (4 seats 32730 g826, a level
    /// two-seat endgame drawn). At 11 life it is.
    #[test]
    fn a_self_etb_that_kills_its_caster_is_held() {
        let mut g = crate::game::multi_player_game(3);
        for _ in 0..10 {
            g.add_card_to_battlefield(0, crate::catalog::mountain());
        }
        let hand = g.add_card_to_hand(0, crate::catalog::themberchaud());
        let id = g.next_id();
        g.players[0].command.push(crate::card::CardInstance::new(id, crate::catalog::themberchaud(), 0));
        g.players[0].commanders.push(id);
        let cast = crate::game::GameAction::CastSpell {
            card_id: hand,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        let zone = crate::game::GameAction::CastFromCommandZone {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
            alternative: false,
            pitch_card: None,
        };
        g.players[0].life = 9;
        assert!(crate::server::bot::kills_self(&g, 0, &cast));
        assert!(crate::server::bot::kills_self(&g, 0, &zone));
        g.players[0].life = 11;
        assert!(!crate::server::bot::kills_self(&g, 0, &cast));
        assert!(!crate::server::bot::kills_self(&g, 0, &zone));
    }

    /// CR 104.4a / 707.2 — Twinflame's copy of Themberchaud sets off its ETB
    /// again, and Panharmonicon doubles it: 20 to every player at 10 Mountains
    /// (7 seats 32844 game 430, drawn by the seat casting it at 15 life). A
    /// vanilla target is harmless.
    #[test]
    fn copying_a_self_harming_etb_that_kills_its_caster_is_held() {
        let mut g = crate::game::multi_player_game(3);
        let cmdr = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.players[0].commanders.push(cmdr);
        for _ in 0..10 {
            g.add_card_to_battlefield(0, crate::catalog::mountain());
        }
        let dragon = g.add_card_to_battlefield(0, crate::catalog::themberchaud());
        g.add_card_to_battlefield(0, crate::catalog::panharmonicon());
        let twinflame = g.add_card_to_hand(0, crate::catalog::twinflame());
        let copy = |id| crate::game::GameAction::CastSpell {
            card_id: twinflame,
            target: Some(crate::game::Target::Permanent(id)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        g.players[0].life = 15;
        assert!(crate::server::bot::kills_self(&g, 0, &copy(dragon)));
        assert!(!crate::server::bot::kills_self(&g, 0, &copy(cmdr)));
        g.players[0].life = 21;
        assert!(!crate::server::bot::kills_self(&g, 0, &copy(dragon)));
    }

    /// CR 614.2 / 104.4a — an opponent's Dictate of the Twin Gods doubles a
    /// pod seat's own Exocrine: at 20 life X stops at 9, not 19 (audit seed
    /// 3280080, a two-seat draw at X 10).
    #[test]
    fn a_global_damage_doubler_halves_the_self_harm_x_cap() {
        let mut g = crate::game::multi_player_game(2);
        let cmdr = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.players[0].commanders.push(cmdr);
        g.players[0].life = 20;
        let exocrine = crate::catalog::exocrine();
        assert_eq!(self_harm_x_cap(&g, 0, &exocrine), Some(19));
        g.add_card_to_battlefield(1, crate::catalog::dictate_of_the_twin_gods());
        assert_eq!(self_harm_x_cap(&g, 0, &exocrine), Some(9));
    }

    /// CR 104.4a — Acidic Soil deals each player one per land they control:
    /// a Commander seat with 10 lands at 7 life doesn't cast it (7 seats 32753
    /// game 346, drawn with the last opponent); at 11 it does.
    #[test]
    fn a_per_land_burn_that_kills_its_caster_is_held() {
        let mut g = crate::game::multi_player_game(3);
        let cmdr = g.add_card_to_battlefield(0, crate::catalog::grizzly_bears());
        g.players[0].commanders.push(cmdr);
        for _ in 0..10 {
            g.add_card_to_battlefield(0, crate::catalog::mountain());
        }
        let soil = g.add_card_to_hand(0, crate::catalog::acidic_soil());
        let cast = crate::game::GameAction::CastSpell {
            card_id: soil,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        g.players[0].life = 7;
        assert!(crate::server::bot::kills_self(&g, 0, &cast));
        g.players[0].life = 11;
        assert!(!crate::server::bot::kills_self(&g, 0, &cast));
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
