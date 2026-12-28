//! `meta_sweep`'s things that don't happen: nothing hears them, nothing replaces them, and nothing changes.

use super::*;
use crabomination::card::TokenDefinition;
use crabomination::effect::{Duration, PlayerRef, Value};

/// One permanent beside others, while `seat` draws no cards, deals no damage, taps what is tapped ..: a row is what heard it.
pub fn nought(def: &CardDefinition) -> Option<Vec<String>> {
    let mut b = with(def, "upkeep");
    let (me, foe) = (b.me, b.seat[1]);
    let g = &mut b.g;
    g.check_state_based_actions();
    if !drain(g) { return None; }
    g.battlefield_find(b.src)?;
    let mut rows = vec![];
    // `NOUGHT=1`: one of each instead, to see that they are heard.
    let zero = || Value::Const(i32::from(std::env::var_os("NOUGHT").is_some()));
    let it = || Selector::Target(0);
    for seat in [me, foe] {
        let of = |g: &GameState, s: usize, n: &str| g.battlefield.iter().find(|c| c.controller == s && c.definition.name == n).map(|c| c.id);
        let (Some(bear), Some(ring), Some(land)) = (of(g, seat, "Grizzly Bears"), of(g, seat, "Sol Ring"), of(g, seat, "Forest")) else { continue };
        let token = std::sync::Arc::new(TokenDefinition { name: "Nothing".into(), ..Default::default() });
        let events: Vec<(&str, Effect, Option<Target>)> = vec![
            ("draws 0", Effect::Draw { who: Selector::You, amount: zero() }, None),
            ("gains 0", Effect::GainLife { who: Selector::You, amount: zero() }, None),
            ("loses 0", Effect::LoseLife { who: Selector::You, amount: zero() }, None),
            ("mills 0", Effect::Mill { who: Selector::You, amount: zero() }, None),
            ("scries 0", Effect::Scry { who: PlayerRef::You, amount: zero() }, None),
            ("surveils 0", Effect::Surveil { who: PlayerRef::You, amount: zero() }, None),
            ("discards 0", Effect::Discard { who: Selector::You, amount: zero(), random: false }, None),
            ("creates 0", Effect::CreateToken { who: PlayerRef::You, count: zero(), definition: token }, None),
            ("0 to a player", Effect::DealDamage { to: it(), amount: zero() }, Some(Target::Player(me))),
            ("0 to a foe", Effect::DealDamage { to: it(), amount: zero() }, Some(Target::Player(foe))),
            ("0 to a creature", Effect::DealDamage { to: it(), amount: zero() }, Some(Target::Permanent(bear))),
            ("0 counters", Effect::AddCounter { what: it(), kind: CounterType::PlusOnePlusOne, amount: zero() }, Some(Target::Permanent(bear))),
            ("takes none off", Effect::RemoveCounter { what: it(), kind: CounterType::PlusOnePlusOne, amount: Value::ONE }, Some(Target::Permanent(bear))),
            ("stays at its life", Effect::SetLifeTotal { who: Selector::You, amount: Value::LifeOf(PlayerRef::You) }, None),
            ("untaps the untapped", Effect::Untap { what: it(), up_to: None }, Some(Target::Permanent(land))),
            ("taps the tapped", Effect::Tap { what: it() }, Some(Target::Permanent(ring))),
            ("keeps control", Effect::GainControl { what: it(), to: None, duration: Duration::Permanent }, Some(Target::Permanent(bear))),
            ("transforms a plain one", Effect::Transform { what: it() }, Some(Target::Permanent(bear))),
            ("regenerates", Effect::Regenerate { what: it() }, Some(Target::Permanent(bear))),
            ("destroys nothing", Effect::Destroy { what: Selector::ExactObjects(vec![]) }, None),
        ];
        if let Some(c) = g.battlefield_find_mut(ring) { c.tapped = true; }
        let happen = |g: &mut GameState, effect: &Effect, target: &Option<Target>, source: CardId| {
            let ctx = EffectContext { source: Some(source), ..EffectContext::for_spell(seat, target.clone(), 0, 0) };
            let Ok(ev) = g.resolve_effect(effect, &ctx) else { return };
            g.dispatch_triggers_for_events(&ev);
            g.check_state_based_actions();
        };
        let before = digest(g, &b.seat, &[]);
        // All of them on one board; one by one only where something came of it.
        let mut all = g.clone();
        for (_, effect, target) in &events {
            for source in [ring, b.src] { happen(&mut all, effect, target, source); }
        }
        if all.stack.is_empty() && diff(before.clone(), digest(&all, &b.seat, &[])).is_none() { continue; }
        for (what, effect, target) in &events {
            for source in [ring, b.src] {
                let mut g = g.clone();
                happen(&mut g, effect, target, source);
                let heard: Vec<String> = g.stack.iter().map(|i| match i {
                    StackItem::Trigger { source, .. } => format!("{:?}", g.battlefield_find(*source).map(|c| c.definition.name)),
                    _ => "a spell".into(),
                }).collect();
                let changed = diff(before.clone(), digest(&g, &b.seat, &[]));
                if !heard.is_empty() || changed.is_some() {
                    rows.push(format!("p{} {what}{}: {} {}", usize::from(seat != me), if source == ring { "" } else { " by it" }, heard.join(","), changed.unwrap_or_default().join(" ")));
                }
            }
        }
    }
    (!rows.is_empty()).then_some(rows)
}
