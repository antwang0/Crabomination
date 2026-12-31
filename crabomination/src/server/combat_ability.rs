//! Pods: an activated ability that changes a combat whose blocks are in, priced by playing that combat out. Damage
//! prevented (Battlefield Medic), a blocker shot (Arbalest Elite), first strike, +0/+1, a power-toughness switch: a
//! probe of the seated cards found some two hundred of them that no seat ever used, for the score of the main phase sees
//! no combat in progress. The duels' `RF_ABILITY` picker is the same idea for pumps alone.
//!
//! Commander games only, so two-player play is unchanged.

use crate::card::{CardId, Keyword as K};
use crate::effect::{ActivatedAbility, Effect};
use crate::game::GameState;
use crate::game::types::{GameAction, Target, TurnStep};

use super::bot::{
    EvalWeights, combat_creatures, dry_run, eval_material, mana_upper_bound, own_turn_spell_reserve, run_combat_window,
    sim_start_state, ward_gate_ok,
};
use super::view::ability_effect_label;

/// The combats played out for one decision, at most.
const PROBES: usize = 10;

/// Can `e` still change a combat after blocks?
fn matters(e: &Effect) -> bool {
    let keeps = |k: &K| {
        matches!(k, K::FirstStrike | K::DoubleStrike | K::Deathtouch | K::Trample | K::Lifelink | K::Indestructible)
    };
    e.any_nested(&|x| match x {
        Effect::GrantKeyword { keyword, .. } => keeps(keyword),
        Effect::GrantKeywords { keywords, .. } => keywords.iter().any(keeps),
        Effect::PumpPT { .. }
        | Effect::SwitchPT { .. }
        | Effect::SwitchPowerToughness { .. }
        | Effect::SetBasePT { .. }
        | Effect::DealDamage { .. }
        | Effect::Destroy { .. }
        | Effect::Regenerate { .. }
        | Effect::RemoveFromCombat { .. }
        | Effect::GrantProtectionFromChosenColor { .. } => true,
        x => {
            let label = ability_effect_label(x);
            label.starts_with("Prevent") || label.starts_with("Redirect")
        }
    })
}

/// An instant for a combat whose blocks are in: a pump (whole-team and counted ones too, which `pick_combat_trick` can't
/// size), a new base power and toughness (Turn to Frog, Square Up), a switch, or a sacrificed attacker (Celestial Flare).
/// None of the last three was ever cast.
fn is_combat_spell(e: &Effect) -> bool {
    use crate::card::SelectionRequirement as R;
    fn in_combat(f: &R) -> bool {
        match f {
            R::IsAttacking | R::IsBlocking => true,
            R::And(a, b) | R::Or(a, b) => in_combat(a) || in_combat(b),
            _ => false,
        }
    }
    e.any_nested(&|x| match x {
        Effect::PumpPT { .. } | Effect::SwitchPT { .. } | Effect::SwitchPowerToughness { .. } | Effect::SetBasePT { .. } => true,
        Effect::Sacrifice { filter, .. } => in_combat(filter),
        _ => false,
    })
}

/// Paid with mana, a tap, energy or a counter it can run out of; or with its source, when that is in the combat and may
/// be lost anyway (Bottle Gnomes, blocking).
fn cheap(ab: &ActivatedAbility, fights: bool) -> bool {
    let limited = ab.tap_cost || ab.once_per_turn || ab.exhaust || ab.energy_cost > 0 || ab.remove_counter_cost.is_some() || ab.sac_cost;
    (limited || ab.mana_cost.cmc() > 0)
        && !ab.mana_cost.has_x()
        && !ab.sorcery_speed
        && (!ab.sac_cost || fights)
        && ab.sac_other_filter.is_none()
        && ab.sac_any_number_filter.is_none()
        && ab.discard_cost.is_none()
        && !ab.exile_self_cost
        && !ab.return_self_cost
        && ab.return_permanent_cost.is_none()
        && ab.life_cost == 0
        && !(ab.from_hand || ab.from_graveyard || ab.from_exile)
        && !crate::game::actions::is_mana_ability(&ab.effect)
}

pub(super) fn pick_combat_ability(state: &GameState, seat: usize, w: &EvalWeights) -> Option<GameAction> {
    if w.rating_fixes & super::bot::RF_NO_IDLE != 0 {
        return None;
    }
    if state.players[seat].commanders.is_empty()
        || state.step != TurnStep::DeclareBlockers
        || !state.stack.is_empty()
        || !state.blockers_declared()
    {
        return None;
    }
    let (ours, theirs) = combat_creatures(state, seat);
    if ours.is_empty() && theirs.is_empty() {
        return None;
    }
    let mut budget: Option<u32> = None;
    let mut candidates: Vec<GameAction> = Vec::new();
    let mut seen: Vec<(&str, usize)> = Vec::new();
    // A Vanguard avatar's too (CR 902.5a), from where it stands.
    let board = state.battlefield.iter().filter(|c| c.controller == seat && !c.face_down).map(|c| (c, false));
    for (c, commands) in board.chain(state.players[seat].command.iter().map(|c| (c, true))) {
        for (ability_index, ab) in c.definition.activated_abilities.iter().enumerate() {
            if ab.from_command_zone != commands || ab.tap_cost && c.tapped || !cheap(ab, ours.contains(&c.id)) || !(ab.sac_cost || matters(&ab.effect)) {
                continue;
            }
            // Mana the second main phase wants is left alone: all of it, for an {X} spell.
            let cost = ab.mana_cost.cmc();
            let spare = *budget.get_or_insert_with(|| {
                if state.on_active_team(seat) && state.players[seat].hand.iter().any(|c| c.definition.cost.has_x()) {
                    return 0;
                }
                mana_upper_bound(state, seat).saturating_sub(own_turn_spell_reserve(state, seat, None))
            });
            if cost > spare {
                continue;
            }
            let activation = |target: Option<Target>| GameAction::ActivateAbility {
                card_id: c.id,
                ability_index,
                target,
                additional_targets: Vec::new(),
                x_value: None,
                mode: None,
            };
            if ab.effect.requires_target() {
                // Two of one name do the same thing to a target of their own.
                if seen.contains(&(c.definition.name, ability_index)) {
                    continue;
                }
                seen.push((c.definition.name, ability_index));
                let aims: Vec<CardId> = theirs.iter().chain(&ours).copied().collect();
                candidates.extend(aims.into_iter().map(|t| activation(Some(Target::Permanent(t)))));
            } else if ab.sac_cost || !ours.is_empty() || ability_effect_label(&ab.effect).starts_with("Prevent") {
                candidates.push(activation(None));
            }
        }
    }
    // Out of the hand: reinforce (CR 702.77), bloodrush and the like. The card discarded is in the score.
    for c in state.players[seat].hand.iter() {
        if c.definition.keywords.iter().any(|k| matches!(k, K::Reinforce(..))) {
            candidates.extend(ours.iter().map(|&t| GameAction::Reinforce { card_id: c.id, target: Target::Permanent(t) }));
        }
        for (ability_index, ab) in c.definition.activated_abilities.iter().enumerate() {
            if ab.from_hand && ab.discard_self_cost && !ab.sorcery_speed && !ab.mana_cost.has_x() && matters(&ab.effect) {
                let activation = |target| GameAction::ActivateAbility {
                    card_id: c.id, ability_index, target, additional_targets: Vec::new(), x_value: None, mode: None,
                };
                if ab.effect.requires_target() {
                    candidates.extend(ours.iter().chain(&theirs).map(|&t| activation(Some(Target::Permanent(t)))));
                } else {
                    candidates.push(activation(None));
                }
            }
        }
    }
    let mut spells: Vec<&str> = Vec::new();
    for c in state.players[seat].hand.iter().filter(|c| c.definition.is_instant()) {
        let effect = &c.definition.effect;
        if spells.contains(&c.definition.name) || matches!(effect, Effect::ChooseMode(_)) || !is_combat_spell(effect) {
            continue;
        }
        spells.push(c.definition.name);
        let x_value = super::bot::x_relevant(&c.definition)
            .then(|| super::bot::max_affordable_x(state, seat, c, w));
        let cast = |target: Option<Target>| {
            let additional_targets = match &target {
                Some(t) => state.auto_extra_targets_for(effect, c.id, seat, Some(t.clone())),
                None => Vec::new(),
            };
            GameAction::CastSpell { card_id: c.id, target, additional_targets, mode: None, x_value }
        };
        if !effect.requires_target() {
            candidates.push(cast(None));
            continue;
        }
        let fighters = theirs.iter().chain(&ours).map(|&id| Target::Permanent(id));
        let mut foes: Vec<usize> = theirs.iter().filter_map(|&id| state.battlefield_find(id)).map(|p| p.controller).collect();
        foes.sort_unstable();
        foes.dedup();
        candidates.extend(fighters.chain(foes.into_iter().map(Target::Player)).map(|t| cast(Some(t))));
    }
    if candidates.is_empty() {
        return None;
    }
    candidates.retain(|a| state.would_accept(a.clone()) && ward_gate_ok(state, seat, a));
    candidates.truncate(PROBES);
    // Scored with the turn's effects worn off: a +1/+1 until end of turn isn't one to keep.
    let settle = |g: &mut GameState| -> Option<i32> {
        run_combat_window(g, seat, w)?;
        g.expire_end_of_turn_effects();
        Some(eval_material(g, seat, w))
    };
    let pass = settle(&mut sim_start_state(state, seat, w, 0))?;
    // What gives its source up can't be used for a trifle twice: any gain will do.
    let gives_up = |a: &GameAction| {
        let GameAction::ActivateAbility { card_id, ability_index, .. } = a else { return false };
        state.battlefield_find(*card_id).is_some_and(|c| c.definition.activated_abilities[*ability_index].sac_cost)
    };
    let bar = |a: &GameAction| if gives_up(a) { pass } else { pass.saturating_add(w.unit) };
    candidates
        .into_iter()
        .filter_map(|a| {
            let mut g = sim_start_state(state, seat, w, 0);
            dry_run(&mut g, a.clone()).ok()?;
            Some((settle(&mut g)?, a))
        })
        .filter(|(v, a)| *v > bar(a))
        .max_by_key(|(v, _)| *v)
        .map(|(_, a)| a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CardDefinition;
    use crate::catalog;
    use crate::game::types::{Attack, AttackTarget};
    use crate::mana::Color;
    use crate::server::bot::{Bot, HeuristicBot};

    /// Seat 0 holds `helper` and blocks (or attacks) with `mine` against seat 1's `theirs`; what it does once blocks are in.
    fn fight(helper: CardDefinition, mine: CardDefinition, theirs: CardDefinition, attacks: bool) -> bool {
        let mut g = crate::game::multi_player_game(3);
        for s in 0..3 {
            g.seat_commanders(s, vec![catalog::kozilek_the_great_distortion()]);
        }
        let id = g.add_card_to_battlefield(0, helper);
        let (a, b) = (g.add_card_to_battlefield(0, mine), g.add_card_to_battlefield(1, theirs));
        for x in [id, a, b] {
            g.clear_sickness(x);
        }
        let (attacker, blocker, active) = if attacks { (a, b, 0) } else { (b, a, 1) };
        g.active_player_idx = active;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = active;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(1 - active) }])).unwrap();
        while g.step != TurnStep::DeclareBlockers {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        g.perform_action(GameAction::DeclareBlockers(vec![(blocker, attacker)])).unwrap();
        g.priority.player_with_priority = 0;
        for c in Color::ALL {
            g.players[0].mana_pool.add(c, 1);
        }
        let mut bot = HeuristicBot::new();
        let acts = |bot: &mut HeuristicBot, g: &GameState| {
            matches!(bot.next_action(g, 0), Some(GameAction::ActivateAbility { card_id, .. }) if card_id == id)
        };
        // The first answer may be the declaration its own bookkeeping still owes.
        acts(&mut bot, &g) || acts(&mut bot, &g)
    }

    /// Each helper turns a trade into ours, or a loss into a trade; against a Craw Wurm none can.
    #[test]
    fn a_trade_is_turned_by_an_ability() {
        for helper in [
            catalog::aven_redeemer,
            catalog::arbalest_elite,
            catalog::crossbow_infantry,
            catalog::advance_scout,
            catalog::anointer_of_champions,
        ] {
            let name = helper().name;
            let attacks = name == "Anointer of Champions";
            // One damage only finishes what a Bear began.
            let mine = if name == "Crossbow Infantry" { catalog::grizzly_bears() } else { catalog::hill_giant() };
            assert!(fight(helper(), mine, catalog::hill_giant(), attacks), "{name}");
        }
        // Gnomes that block a Wurm are lost; three life isn't.
        let mut g = crate::game::multi_player_game(3);
        g.seat_commanders(0, vec![catalog::kozilek_the_great_distortion()]);
        let (gnomes, wurm) = (g.add_card_to_battlefield(0, catalog::bottle_gnomes()), g.add_card_to_battlefield(1, catalog::craw_wurm()));
        g.clear_sickness(wurm);
        g.active_player_idx = 1;
        g.step = TurnStep::DeclareAttackers;
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: wurm, target: AttackTarget::Player(0) }])).unwrap();
        while g.step != TurnStep::DeclareBlockers {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        g.perform_action(GameAction::DeclareBlockers(vec![(gnomes, wurm)])).unwrap();
        g.priority.player_with_priority = 0;
        let act = pick_combat_ability(&g, 0, &EvalWeights::default());
        assert!(matches!(act, Some(GameAction::ActivateAbility { card_id, .. }) if card_id == gnomes), "{act:?}");
        assert!(!fight(catalog::advance_scout(), catalog::hill_giant(), catalog::craw_wurm(), false));
    }
}
