//! INCOMPLETE_CARDS' open rows, closed: each a ruling or a printed clause nothing kept.

use crabomination::catalog;
use crabomination::game::types::TurnStep;

use super::judge_kit::*;

/// Sleep: "during that player's next untap step", whoever has the creature by then.
#[test]
fn sleep_waits_for_that_player() {
    let mut g = pod(3);
    let ids = [ready(&mut g, 2, catalog::grizzly_bears()), ready(&mut g, 2, catalog::grizzly_bears())];
    cast(&mut g, catalog::sleep(), &[crabomination::game::types::Target::Player(2)]);
    assert!(tapped(&g, ids[0]) && tapped(&g, ids[1]));
    // Stolen: seat 1's untap step comes first, and isn't the one Sleep names.
    g.battlefield_find_mut(ids[0]).unwrap().controller = 1;
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!tapped(&g, ids[0]));
    until(&mut g, 2, TurnStep::PreCombatMain);
    assert!(tapped(&g, ids[1]));
}

/// Green Sun's Twilight at X = 5: "onto the battlefield or into your hand".
#[test]
fn green_suns_twilight_may_keep_them_in_hand() {
    assert!(format!("{:?}", catalog::green_suns_twilight().effect).contains("may_keep_in_hand: true"));
}

/// A census (`--ignored --nocapture`): the modes a person is offered that have no words of their own.
#[test]
#[ignore]
fn wordless_modes() {
    use crabomination::effect::Effect;
    use serde_json::Value as J;
    fn walk(j: &J, out: &mut Vec<J>) {
        match j {
            J::Object(m) => m.iter().for_each(|(k, v)| {
                if matches!(k.as_str(), "ChooseMode" | "ChooseN" | "ChooseUpToN" | "Escalate" | "Spree" | "Tiered" | "AsEntersChooseMode" | "ChooseUnchosenMode" | "ChooseModesByPoints") {
                    out.push(v.clone());
                }
                walk(v, out);
            }),
            J::Array(v) => v.iter().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    fn effects(j: &J, out: &mut Vec<Effect>) {
        if let Ok(e) = serde_json::from_value::<Effect>(j.clone()) {
            out.push(e);
        } else if let J::Array(v) = j {
            v.iter().for_each(|v| effects(v, out));
        } else if let J::Object(m) = j {
            m.values().for_each(|v| effects(v, out));
        }
    }
    let mut kinds: std::collections::BTreeMap<String, (usize, String)> = Default::default();
    let (mut modes, mut cards) = (0, 0);
    for f in catalog::all_known_factories() {
        let def = f();
        let Ok(j) = serde_json::to_value(&def) else { continue };
        let mut found = Vec::new();
        walk(&j, &mut found);
        let mut any = false;
        for list in &found {
            let mut all = Vec::new();
            effects(list, &mut all);
            for e in all {
                modes += 1;
                let said = crabomination::server::view::mode_description(&e);
                if e.effect_short_text().trim().is_empty() && !matches!(e, Effect::Noop) {
                    any = true;
                    let kind = format!("{e:?}");
                    let kind = kind.split([' ', '(', '{']).next().unwrap_or_default().to_string();
                    let row = kinds.entry(kind).or_insert((0, format!("{} — {said}", def.name)));
                    row.0 += 1;
                }
            }
        }
        cards += usize::from(any);
    }
    let mut rows: Vec<_> = kinds.into_iter().collect();
    rows.sort_by_key(|(_, (n, _))| std::cmp::Reverse(*n));
    eprintln!("{modes} modes, {cards} cards with a wordless one");
    for (k, (n, card)) in rows {
        eprintln!("{n}\t{k}\t{card}");
    }
}
