//! Census: activated abilities with an `AddMana` anywhere in their tree that `is_mana_ability`
//! says are none, and costs written as effects (`RMV`: a body that starts by removing its own
//! counters; `XISH`: an X cost the payer can't size). Built and run as `payer_census.rs`.
//! `structural_audit::every_ability_that_could_add_mana_is_a_mana_ability` holds the first half.
use crabomination::effect::Effect;
use crabomination::game::actions::*;
fn main() {
    let mut seen = std::collections::HashSet::new();
    for f in crabomination::catalog::all_known_factories() {
        let d = f();
        if !seen.insert(d.name) { continue; }
        let mut faces = vec![&d];
        if let Some(b) = d.back_face.as_deref() { faces.push(b); }
        for d in faces {
        for (i, a) in d.activated_abilities.iter().enumerate() {
            let mana = a.effect.any_nested(&|e| matches!(e, Effect::AddMana { .. }));
            let xish = a.remove_counter_among_x.is_some() || a.energy_x_cost || a.x_life_cost || a.discard_cost_x || a.exile_other_x;
            if xish && is_mana_ability_public(&a.effect) { println!("XISH {} [{i}]", d.name); }
            if let Effect::Seq(v) = &a.effect && let Some(Effect::RemoveCounter { what: crabomination::effect::Selector::This, kind, .. }) = v.first() { println!("RMV {} [{i}] {kind:?}", d.name); }
            let dbg = format!("{:?}", a.effect);
            if (mana || dbg.contains("Mana {") || dbg.contains("AddMana")) && !is_mana_ability_public(&a.effect) {
                println!("{}\t[{i}]\tnested={mana}\ttarget={}\tlib={}\t{}", d.name, a.effect.requires_target(), effect_moves_library_card(&a.effect), dbg.chars().take(420).collect::<String>());
            }
        }
        }
    }
}
