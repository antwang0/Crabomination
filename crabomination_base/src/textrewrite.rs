//! CR 612.1 — word rewrites (creature types, colors, basic land types) over a serialized definition.

use crate::card::{CardDefinition, CounterType, CreatureType, LandType};
use crate::mana::Color;

/// `def` with every printed instance of `from` rewritten as `to` — type line,
/// filters and ability bodies alike; `name` is skipped so a card called "Goblin
/// …" keeps its name (CR 612.2). The walk runs over the serialized definition,
/// so the whole `Effect` / `SelectionRequirement` tree is covered without a
/// per-variant visitor. `None` if the round trip fails.
///
/// Lives here, not beside its one engine caller, because the round trip is a
/// `CardDefinition: Deserialize` instantiation — the engine crate's only one
/// and a large share of its LLVM IR (PERF "Serde derives"). Here it is
/// codegen'd on a base edit, not on every engine edit.
pub fn rewrite_creature_type(
    def: &CardDefinition,
    from: CreatureType,
    to: CreatureType,
) -> Option<CardDefinition> {
    let json = serde_json::to_value(def).ok()?;
    let (from_word, to_word) = (format!("{from:?}"), format!("{to:?}"));
    serde_json::from_value(rewrite_json_words(json, &from_word, &to_word)).ok()
}

fn rewrite_json_words(v: serde_json::Value, from: &str, to: &str) -> serde_json::Value {
    use serde_json::Value;
    match v {
        Value::String(s) if s == from => Value::String(to.to_string()),
        Value::Array(a) => {
            Value::Array(a.into_iter().map(|x| rewrite_json_words(x, from, to)).collect())
        }
        Value::Object(o) => Value::Object(
            o.into_iter()
                .map(|(k, x)| {
                    let x = if k == "name" { x } else { rewrite_json_words(x, from, to) };
                    (k, x)
                })
                .collect(),
        ),
        other => other,
    }
}

/// Where a color in a definition is a word ("nonblack", "protection from red",
/// "a 1/1 green"), not a mana symbol or the color of an object (CR 612.2).
const COLOR_WORDS: &[&str] = &[
    "HasColor", "Protection", "HexproofFromColor", "HexproofExceptColors", "ShroudExceptColors",
    "SpellsOfColorCastThisTurn", "DevotionTo", "DevotionToToughness", "ManaValueAtMostDevotion",
    "ManaValueAtMostDevotionTo", "SelfCostReducedByDevotion", "ColorIsMostCommonAmongPermanents",
    "TriggerSourceHasColor", "SacrificedWasColor", "LastDiscardedWasColor", "GrantHexproofFromColorThisTurn",
    "ShieldFromColoredSpellsThisTurn", "BecomeColor", "SetColorOfMatching", "ReduceColorDamageToYouBy",
    "AddDamageFromColorToPlayers", "YourColorSpellDamageDoubled", "PreventThisDamageToColor",
    "PreventDamageFromColorsThisTurn", "CopiesAreColor", "gain_life_from_colors", "gain_life_colors",
    "source_color", "reflect_color", "set_colors", "add_colors", "added_colors", "override_colors",
];

/// `f` over every color word (`land: false`) or basic land type word of `v`.
fn each_word(v: &mut serde_json::Value, land: bool, word: bool, f: &mut dyn FnMut(&mut String)) {
    use serde_json::Value;
    match v {
        Value::String(s) if word => f(s),
        Value::Array(a) => a.iter_mut().for_each(|x| each_word(x, land, word, f)),
        Value::Object(o) => {
            // A token's or an animated permanent's colors go with its size.
            let sized = o.contains_key("power") && !o.contains_key("color_override");
            for (k, x) in o.iter_mut().filter(|(k, _)| *k != "name" && *k != "description") {
                let word = land || word || COLOR_WORDS.contains(&k.as_str()) || (sized && k == "colors");
                each_word(x, land, word, f);
            }
        }
        _ => {}
    }
}

fn words(def: &CardDefinition, land: bool, all: &[String]) -> Vec<usize> {
    let Ok(mut json) = serde_json::to_value(def) else { return Vec::new() };
    let mut out = Vec::new();
    each_word(&mut json, land, land, &mut |s| {
        if let Some(i) = all.iter().position(|w| w == s).filter(|i| !out.contains(i)) {
            out.push(i);
        }
    });
    out
}

/// The color words `def` prints, in the order it does (CR 612.2).
pub fn color_words(def: &CardDefinition) -> Vec<Color> {
    let all = Color::ALL.map(|c| format!("{c:?}"));
    words(def, false, &all).into_iter().map(|i| Color::ALL[i]).collect()
}

/// The basic land types `def` prints, type line and text.
pub fn basic_land_words(def: &CardDefinition) -> Vec<LandType> {
    let all = LandType::BASICS.map(|l| format!("{l:?}"));
    words(def, true, &all).into_iter().map(|i| LandType::BASICS[i]).collect()
}

fn reworded(def: &CardDefinition, land: bool, from: String, to: String) -> Option<CardDefinition> {
    let mut json = serde_json::to_value(def).ok()?;
    each_word(&mut json, land, land, &mut |s| {
        if *s == from {
            s.clone_from(&to);
        }
    });
    serde_json::from_value(json).ok()
}

/// `def` with the color word `from` rewritten as `to`; mana symbols stay.
pub fn rewrite_color_word(def: &CardDefinition, from: Color, to: Color) -> Option<CardDefinition> {
    reworded(def, false, format!("{from:?}"), format!("{to:?}"))
}

/// `def` with the basic land type `from` rewritten as `to`.
pub fn rewrite_basic_land_type(def: &CardDefinition, from: LandType, to: LandType) -> Option<CardDefinition> {
    reworded(def, true, format!("{from:?}"), format!("{to:?}"))
}

/// `def` with counters of kind `from` read as `to` — a frozen card's stand-in put right.
pub fn rename_counter(def: &CardDefinition, from: CounterType, to: CounterType) -> Option<CardDefinition> {
    let json = serde_json::to_value(def).ok()?;
    serde_json::from_value(rewrite_json_words(json, &format!("{from:?}"), &format!("{to:?}"))).ok()
}

/// `def` with "an opponent controls" read as "you don't control", a teammate's included (CR 102.3).
pub fn opponents_as_not_yours(def: &CardDefinition) -> Option<CardDefinition> {
    fn walk(v: &mut serde_json::Value) {
        use serde_json::Value;
        match v {
            Value::String(s) if s == "ControlledByOpponent" => *v = serde_json::json!({ "Not": "ControlledByYou" }),
            Value::Array(a) => a.iter_mut().for_each(walk),
            Value::Object(o) => o.values_mut().for_each(walk),
            _ => {}
        }
    }
    let mut json = serde_json::to_value(def).ok()?;
    walk(&mut json);
    serde_json::from_value(json).ok()
}
