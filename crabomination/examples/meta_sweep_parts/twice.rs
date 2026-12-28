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

/// `second`: what a permanent's statics change and a second copy of it doesn't change again. A row is a lead, not a fault: most say
/// "can't", "has flying" or "as though".
pub fn second(def: &CardDefinition) -> Option<Vec<String>> {
    use crabomination::effect::{PlayerRef, Value};
    use crabomination::mana::Color;
    if !def.is_permanent() || def.static_abilities.is_empty() { return None; }
    let mut def = def.clone();
    def.supertypes.clear();
    // The statics alone.
    def.triggered_abilities.clear();
    let doings = [
        "wurm", "bolt", "their wurm", "their bolt", "attack", "attacked", "turn", "their turn", "die", "their die", "gain", "lose", "draw",
        "mill", "counter", "token", "land", "play", "discard", "ping", "still", "their gain", "their draw", "their mill",
    ];
    let run = |copies: usize, doing: &str| {
        let mut b = with(&catalog::memnite(), "die");
        let ids: Vec<CardId> = (0..copies).map(|_| {
            let id = b.g.add_card_to_battlefield(b.me, def.clone());
            b.g.clear_sickness(id);
            id
        }).collect();
        if def.is_aura() || def.subtypes.artifact_subtypes.iter().any(|t| format!("{t:?}") == "Equipment") {
            for id in &ids { b.g.battlefield_find_mut(*id)?.attached_to = Some(b.src); }
        }
        let (me, foe) = (b.me, b.seat[1]);
        for p in [me, foe] { for c in Color::ALL { b.g.players[p].mana_pool.add(c, 8); } }
        let (who, what) = match doing.strip_prefix("their ") { Some(d) => (foe, d), None => (me, doing) };
        let ctx = EffectContext::for_spell(who, None, 0, 0);
        let bear = b.g.battlefield.iter().find(|c| c.controller == who && c.definition.name == "Grizzly Bears")?.id;
        let it = || Selector::ExactObjects(vec![bear]);
        let verb = match what {
            "die" => Some(Effect::Destroy { what: it() }),
            "gain" => Some(Effect::GainLife { who: Selector::You, amount: Value::Const(2) }),
            "lose" => Some(Effect::LoseLife { who: Selector::You, amount: Value::Const(2) }),
            "draw" => Some(Effect::Draw { who: Selector::You, amount: Value::ONE }),
            "mill" => Some(Effect::Mill { who: Selector::You, amount: Value::Const(2) }),
            "counter" => Some(Effect::AddCounter { what: it(), kind: CounterType::PlusOnePlusOne, amount: Value::ONE }),
            "token" => Some(crabomination::effect::shortcut::token_copy_of(PlayerRef::You, Value::ONE, it())),
            "discard" => Some(Effect::Discard { who: Selector::You, amount: Value::ONE, random: false }),
            "ping" => Some(Effect::DealDamage { to: it(), amount: Value::ONE }),
            _ => None,
        };
        b.g.active_player_idx = if what == "attacked" { foe } else { who };
        b.g.priority.player_with_priority = b.g.active_player_idx;
        if let Some(e) = verb {
            let e = b.g.resolve_effect(&e, &ctx).ok()?;
            b.g.dispatch_triggers_for_events(&e);
        } else {
            match what {
                "wurm" | "bolt" => {
                    let d = if what == "wurm" { catalog::craw_wurm() } else { catalog::lightning_bolt() };
                    let target = (what == "bolt").then_some(Target::Player(if who == me { foe } else { me }));
                    let card_id = b.g.add_card_to_hand(who, d);
                    b.g.perform_action(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }).ok()?;
                }
                "attack" | "attacked" => {
                    let (from, at) = if what == "attack" { (me, foe) } else { (foe, me) };
                    let attacker = b.g.battlefield.iter().find(|c| c.controller == from && c.definition.name == "Serra Angel")?.id;
                    b.g.step = TurnStep::DeclareAttackers;
                    b.g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker, target: AttackTarget::Player(at) }])).ok()?;
                    for _ in 0..40 { if b.g.step == TurnStep::PostCombatMain { break; } drain(&mut b.g).then_some(())?; pass(&mut b.g)?; }
                }
                "turn" => { b.g.step = TurnStep::Untap; for _ in 0..12 { if b.g.step == TurnStep::PreCombatMain { break; } pass(&mut b.g)?; } }
                "land" => {
                    let forest = b.g.battlefield.iter().find(|c| c.controller == me && c.definition.name == "Forest")?.id;
                    b.g.perform_action(GameAction::ActivateAbility { card_id: forest, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).ok()?;
                }
                "play" => for _ in 0..4 {
                    let l = b.g.add_card_to_hand(me, catalog::mountain());
                    let _ = b.g.perform_action(GameAction::PlayLand(l));
                },
                _ => {}
            }
        }
        drain(&mut b.g).then_some(())?;
        Some(digest(&b.g, &b.seat, &ids))
    };
    let rows: Vec<String> = doings.iter().filter_map(|d| {
        let (none, one, two) = (run(0, d)?, run(1, d)?, run(2, d)?);
        (none != one && one == two).then(|| format!("{d}: {}", diff(none, one).unwrap_or_default().join(", ")))
    }).collect();
    (!rows.is_empty()).then_some(rows)
}
