//! `meta_sweep`'s relations for targets (CR 601.2c).

use super::*;
use crabomination::effect::Effect;

/// Everything a slot could name: each player, permanent, graveyard and exiled card.
fn everything(g: &GameState) -> Vec<(Target, String)> {
    let mut all: Vec<(Target, String)> = (0..g.players.len()).map(|p| (Target::Player(p), format!("p{p}"))).collect();
    let mut add = |c: &crabomination::card::CardInstance, at: &str| all.push((Target::Permanent(c.id), format!("{} p{} {at}", c.definition.name, c.controller)));
    for c in g.battlefield.iter() { add(c, "bf"); }
    for p in &g.players { for c in p.graveyard.iter() { add(c, "gy"); } }
    for c in g.exile.iter() { add(c, "ex"); }
    all
}

/// The targets offered for slot 0 are the targets a cast or activation takes.
pub fn agree(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    let act = match ev { "self" => None, "act0" => Some(0), "act1" => Some(1), "act2" => Some(2), _ => return None };
    if act.is_none() && !(def.is_instant() || def.is_sorcery() || def.is_aura()) { return None; }
    let mut b = with(def, if act.is_none() { "etb" } else { ev });
    let me = b.me;
    b.g.add_card_to_exile(me, catalog::hill_giant());
    for c in crabomination::mana::Color::ALL { b.g.players[me].mana_pool.add(c, 8); }
    let effect = match act {
        Some(i) => b.g.battlefield_find(b.src)?.definition.activated_abilities.get(i)?.effect.clone(),
        None => def.effect.clone(),
    };
    if matches!(effect, Effect::ChooseMode(_) | Effect::ChooseN { .. } | Effect::ChooseModesCast { .. } | Effect::Spree { .. } | Effect::Tiered { .. }) { return None; }
    effect.target_filter_for_slot_in_mode(0, Some(0))?;
    let offered = b.g.enumerate_legal_targets_with_source(&effect, me, Some(b.src));
    // The later slots as the engine would fill them.
    let mut out = vec![];
    let (mut took, mut why) = (0, String::new());
    let mut rows = vec![];
    for (t, name) in everything(&b.g) {
        let rest = b.g.auto_targets_for_effect_all_slots(&effect, me, None).1;
        let mut ok = false;
        // A later slot that holds this very object takes another.
        let swaps = offered.iter().filter(|o| **o != t && !rest.contains(o)).map(|o| {
            rest.iter().map(|r| if *r == t { o.clone() } else { r.clone() }).collect()
        });
        let tries: Vec<Vec<Target>> = if rest.contains(&t) { swaps.chain([vec![]]).collect() } else { vec![rest.clone(), vec![]] };
        for more in tries {
            for x in [None, Some(0)] {
                let mut g = b.g.clone();
                g.decider = Box::new(Yes);
                let action = match act {
                    Some(i) => GameAction::ActivateAbility { card_id: b.src, ability_index: i, target: Some(t.clone()), additional_targets: more.clone(), x_value: x, mode: None },
                    None => GameAction::CastSpell { card_id: b.src, target: Some(t.clone()), additional_targets: more.clone(), mode: None, x_value: x },
                };
                match g.perform_action(action) { Ok(_) => { ok = true; break; } Err(e) => why = format!("{e:?}") }
            }
            if ok { break; }
        }
        took += ok as usize;
        rows.push((offered.contains(&t), ok, name));
    }
    // One nothing is taken for can't be paid here.
    if took == 0 { return None; }
    for (off, ok, name) in rows {
        if off && !ok { out.push(format!("offered, refused: {name}")); }
        if ok && !off { out.push(format!("taken, not offered: {name}")); }
    }
    if !out.is_empty() && !why.is_empty() { out.push(why); }
    (!out.is_empty()).then_some(out)
}
