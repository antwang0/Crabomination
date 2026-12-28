//! `doubled`: a creature with a keyword printed twice, printed and given, and given twice, does the same (CR 702.x: "each
//! instance ..").

use super::*;
use crabomination::card::{CumulativeUpkeepCost, Keyword as K, WardCost};
use crabomination::effect::Duration;
use crabomination::mana::{cost, generic};

fn stacking() -> Vec<K> {
    vec![
        K::Flanking, K::Bushido(1), K::Melee, K::Rampage(1), K::Frenzy(1), K::Absorb(1), K::Toxic(1), K::Poisonous(1),
        K::Annihilator(1), K::Firebending(1), K::Prowess, K::Ward(WardCost::Life(2)), K::Echo(cost(&[generic(1)])),
        K::CumulativeUpkeep(CumulativeUpkeepCost::Life(1)), K::Fading(2), K::Vanishing(2), K::Modular(1), K::Dredge(1),
        K::Persist, K::Undying, K::LivingMetal, K::Riot, K::Decayed, K::Lifelink, K::Soulbond,
    ]
}

/// Every row of `ev`, a keyword to a line; "once" where a second instance adds nothing.
pub fn doubled(def: &CardDefinition, ev: &str) -> Option<Vec<String>> {
    if def.name != "Grizzly Bears" { return None; }
    let run = |kw: &K, printed: usize, given: usize| {
        let mut own = def.clone();
        own.keywords.extend(vec![kw.clone(); printed]);
        let mut b = with(&own, ev);
        for _ in 0..given {
            let grant = Effect::GrantKeyword { what: Selector::ExactObjects(vec![b.src]), keyword: kw.clone(), duration: Duration::Permanent };
            b.g.resolve_effect(&grant, &EffectContext::for_spell(b.me, None, 0, 0)).ok()?;
        }
        if ev == "shot" { after(&mut b, ev)?; } else { fire(&mut b, ev)?; }
        for _ in 0..if matches!(ev, "blocked" | "blocks" | "attack") { 6 } else { 0 } {
            drain(&mut b.g).then_some(())?;
            pass(&mut b.g)?;
        }
        drain(&mut b.g).then_some(())?;
        let mut out = digest(&b.g, &b.seat, &[b.src]);
        // The board tells the keywords apart, not the portrait: a copy printed twice reads as one.
        out.push(portrait(&b.g, b.src).split(" [").next().unwrap_or_default().into());
        Some(out)
    };
    let mut out = vec![];
    for kw in stacking() {
        let Some(two) = run(&kw, 2, 0) else { continue };
        for (printed, given) in [(1, 1), (0, 2)] {
            match run(&kw, printed, given) {
                Some(other) => out.extend(diff(two.clone(), other).map(|d| format!("{kw:?} {printed}+{given}: {}", d.join(", ")))),
                None => out.push(format!("{kw:?} {printed}+{given}: nothing")),
            }
        }
        if run(&kw, 1, 0) == Some(two.clone()) && run(&kw, 0, 0) != Some(two) { out.push(format!("{kw:?}: once")); }
    }
    (!out.is_empty()).then_some(out)
}
