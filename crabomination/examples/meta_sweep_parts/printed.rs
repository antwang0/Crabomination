//! `meta_sweep`'s relations between an effect and the printed line: a board where a
//! static gives every card a characteristic plays as one where it is printed on them
//! (CR 613.1). A reader of the printed line tells the two apart.

use super::*;
use crabomination::card::{
    ActivatedAbility, CardInstance, CardType, CreatureType, EventKind, EventScope, EventSpec, Keyword, LandType, SelectionRequirement as R,
    StaticAbility, StaticEffect, Supertype, TriggeredAbility, Value,
};
use crabomination::mana::{Color, ManaSymbol};

/// The permanent that gives it, and the choice it was given as it entered.
fn carrier(how: &str) -> CardDefinition {
    match how {
        "tinted" => catalog::painters_servant(),
        "typed" => catalog::arcane_adaptation(),
        "arted" => catalog::encroaching_mycosynth(),
        "sworn" => catalog::leyline_of_singularity(),
        "swamped" => catalog::urborg_tomb_of_yawgmoth(),
        _ => {
            let yours = || R::Creature.and(R::ControlledByYou);
            let mut statics: Vec<StaticEffect> = match how {
                "keyed" => KEYWORDS
                    .iter()
                    .map(|k| StaticEffect::GrantKeyword { applies_to: Selector::EachPermanent(yours()), keyword: k.clone() })
                    .collect(),
                "sized" => vec![StaticEffect::SetBasePtForFilter { applies_to: Selector::EachPermanent(R::Creature), power: 5, toughness: 5 }],
                "grown" => vec![StaticEffect::AnthemForFilter { filter: R::Creature, power: 4, toughness: 4, keywords: vec![], opponents: false, all_players: true, only_your_turn: false, scale_by_counters_on_self: None }],
                "hueless" => vec![StaticEffect::GrantColorless { applies_to: Selector::EachPermanent(R::Any) }],
                "grounded" => vec![StaticEffect::LoseKeyword { applies_to: Selector::EachPermanent(R::Creature), keyword: Keyword::Flying }],
                _ => vec![
                    StaticEffect::GrantActivatedAbility { applies_to: Selector::EachPermanent(yours()), ability: an_ability(), condition: None },
                    StaticEffect::GrantTriggeredAbility { filter: yours(), ability: Box::new(a_trigger()) },
                ],
            };
            CardDefinition {
                name: "Carrier",
                card_types: vec![CardType::Enchantment],
                static_abilities: statics.drain(..).map(|effect| StaticAbility { description: "", effect }).collect(),
                ..Default::default()
            }
        }
    }
}

const KEYWORDS: [Keyword; 8] = [
    Keyword::Flying, Keyword::Deathtouch, Keyword::Lifelink, Keyword::Trample, Keyword::Vigilance, Keyword::Haste, Keyword::Indestructible,
    Keyword::Menace,
];

fn an_ability() -> ActivatedAbility {
    ActivatedAbility { tap_cost: true, effect: Effect::GainLife { who: Selector::You, amount: Value::ONE }, ..Default::default() }
}

fn a_trigger() -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
        effect: Effect::GainLife { who: Selector::You, amount: Value::Const(3) },
    }
}

/// [`print_on`] over every zone; `seen` keeps what was done.
fn print_all(g: &mut GameState, how: &str, me: usize, seen: &mut Vec<(CardId, bool)>) {
    let mut on = |c: &mut CardInstance, mine: bool, in_play: bool| {
        // Again once it is in play: some characteristics are only given there.
        if !seen.contains(&(c.id, in_play)) {
            seen.push((c.id, in_play));
            print_on(c, how, mine, in_play);
        }
    };
    g.battlefield.iter_mut().for_each(|c| {
        let mine = c.controller == me;
        on(c, mine, true)
    });
    for p in 0..g.players.len() {
        let pl = &mut g.players[p];
        let ours = p == me;
        pl.hand.iter_mut().for_each(|c| on(c, ours, false));
        pl.library.iter_mut().for_each(|c| on(c, ours, false));
        pl.graveyard.iter_mut().for_each(|c| on(c, ours, false));
        pl.command.iter_mut().for_each(|c| on(c, ours, false));
    }
}

/// `how` as if printed on `c`; `mine`: the carrier's controller owns it.
fn print_on(c: &mut CardInstance, how: &str, mine: bool, in_play: bool) {
    let d = c.definition_make_mut();
    match how {
        "tinted" => {
            let mut hues = d.printed_colors();
            if !hues.contains(&Color::Red) { hues.push(Color::Red); }
            d.color_indicator = hues;
        }
        "typed" if mine && d.is_creature() && !d.subtypes.creature_types.contains(&CreatureType::Goblin) => {
            d.subtypes.creature_types.push(CreatureType::Goblin);
        }
        // An instant that is an artifact would resolve as a permanent.
        "arted" if mine && !d.is_land() && d.is_permanent() && !d.card_types.contains(&CardType::Artifact) => {
            d.card_types.push(CardType::Artifact);
        }
        "sworn" if in_play && !d.is_land() && !d.supertypes.contains(&Supertype::Legendary) => d.supertypes.push(Supertype::Legendary),
        "swamped" if in_play && d.is_land() && !d.subtypes.land_types.contains(&LandType::Swamp) => {
            d.subtypes.land_types.push(LandType::Swamp);
        }
        "keyed" if mine && in_play && d.is_creature() => {
            for k in KEYWORDS { if !d.keywords.contains(&k) { d.keywords.push(k); } }
        }
        // Not what counts its own size.
        "sized" if in_play && d.is_creature() => (d.power, d.toughness) = (5, 5),
        "grown" if in_play && d.is_creature() => (d.power, d.toughness) = (d.power + 4, d.toughness + 4),
        "hueless" if in_play => {
            d.color_indicator.clear();
            for s in &mut d.cost.symbols {
                if !matches!(s, ManaSymbol::Generic(_) | ManaSymbol::X | ManaSymbol::Colorless(_)) { *s = ManaSymbol::Generic(1); }
            }
        }
        "grounded" if in_play && d.is_creature() => d.keywords.retain(|k| *k != Keyword::Flying),
        "abled" if mine && in_play && d.is_creature() => {
            d.activated_abilities.push(an_ability());
            d.triggered_abilities.push(a_trigger());
        }
        _ => {}
    }
}

fn run(def: &CardDefinition, ev: &str, how: &str, printed: bool) -> Option<Vec<String>> {
    let mut b = with(def, if ev == "self" { "etb" } else { ev });
    let me = b.me;
    let mut give = carrier(how);
    if printed {
        give.static_abilities.clear();
        give.triggered_abilities.clear();
    }
    let id = b.g.add_card_to_battlefield(me, give);
    let c = b.g.battlefield_find_mut(id)?;
    (c.chosen_color, c.chosen_creature_type) = (Some(Color::Red), Some(CreatureType::Goblin));
    let mut seen = vec![];
    if printed { print_all(&mut b.g, how, me, &mut seen); }
    if ev == "self" { cast_me(&mut b)?; } else { fire(&mut b, ev)?; }
    // What the event brought along (a token, the creature that enters) too.
    if printed { print_all(&mut b.g, how, me, &mut seen); }
    if !drain(&mut b.g) { return None; }
    if printed { print_all(&mut b.g, how, me, &mut seen); }
    Some(digest(&b.g, &b.seat, &[]))
}

pub fn given(def: &CardDefinition, ev: &str, how: &str) -> Option<Vec<String>> {
    if def.name == carrier(how).name { return None; }
    if matches!(how, "sized" | "grown") && def.dynamic_pt.is_some() { return None; }
    match (run(def, ev, how, false), run(def, ev, how, true)) {
        (Some(a), Some(b)) => diff(a, b),
        (None, None) => None,
        (a, _) => Some(vec![format!("only {}", if a.is_some() { "given" } else { "printed" })]),
    }
}
