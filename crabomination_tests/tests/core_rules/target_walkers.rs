//! Whole-catalog invariant for the parallel target walkers.
//!
//! `Effect` carries three hand-written walks over its ~1000 variants:
//! `requires_target`, `primary_target_filter` and `target_filter_for_slot`.
//! Adding a variant that holds a `Selector::TargetFiltered` without also
//! adding an arm to the slot walker compiles fine and then silently does
//! nothing at resolution — the cast/activate path never surfaces the slot, so
//! the effect resolves against an empty target list. That has bitten
//! `Effect::MoveCounters` (Afiya Grove) and
//! `Effect::AttachAuraFromGraveyardTo` (Hakim, Iridescent Drake).
//!
//! This test closes the class: every `TargetFiltered { slot }` reachable in a
//! catalog card's effect tree must be answerable by `target_filter_for_slot`.
//! It ran as a ratchet (164, then 39) until the sixty-third pass took it to
//! **0**; it is an invariant now — add the arm, do not add a threshold.

use crabomination::card::CardDefinition;
use crabomination::catalog;
use serde_json::Value;

/// A serialized nested ability definition (a granted trigger, a token's
/// ability, a Room half). Its body gets its own slot numbering when *it*
/// resolves, so the enclosing effect never surfaces those slots.
/// CR 603.7 — a `DelayUntilWithCapture` whose capture is not a target
/// (`LastMoved`, `TriggerSource`, …) binds its body's slot 0 to the captured
/// object when it fires; the body declares no cast-time slot.
///
/// `WithTargets` likewise, over a `what` that is not a target (Three Tree
/// Battalion's found card).
fn captures_a_non_target(k: &str, inner: &Value) -> bool {
    let captured = match k {
        "DelayUntilWithCapture" => "capture",
        "WithTargets" => "what",
        _ => return false,
    };
    inner.get(captured).is_some_and(|c| {
        let s = c.to_string();
        !s.contains("\"Target\"") && !s.contains("\"TargetFiltered\"")
    })
}

fn is_nested_ability(map: &serde_json::Map<String, Value>) -> bool {
    map.contains_key("effect")
        && ["event", "mana_cost", "cost", "loyalty_cost"].iter().any(|k| map.contains_key(*k))
}

/// Effect variants whose body is **deliberately** invisible to the cast /
/// trigger-time walk, because it is auto-targeted fresh with its own slot
/// numbering when it resolves. Both are CR 603.7 "when you do" payoffs and
/// both say so in their own docs: `Reflexive` runs its body inline after the
/// gating cost is paid (`run_effect` calls
/// `auto_targets_for_effect_all_slots_sourced` on it), and `ReflexiveTrigger`
/// pushes its body onto the stack with targets picked at push time (CR
/// 603.7d, `auto_targets_for_effect_all_slots`). A slot under either is
/// answered, not lost — counting it inflated the ratchet below from 19 to 39
/// and hid how many real gaps are left.
/// `ChooseModeAtRandom` (Umaro) joins them: its mode is only known as it
/// resolves, and `choose_mode_at_random` auto-targets the chosen mode then.
/// `OpponentChoosesPermanentThen` binds its body's list as it resolves: the
/// opponent's pick, then the spell's own permanent targets (Magus of the
/// Arena's `Target(1)` is its slot 0).
const RESOLUTION_TIME_TARGETING: &[&str] =
    &["Reflexive", "ReflexiveTrigger", "ChooseModeAtRandom", "OpponentChoosesPermanentThen"];

/// Every `slot` mentioned by a `Selector::TargetFiltered` in `v`, not
/// descending into nested ability definitions or resolution-time bodies.
fn declared_slots(v: &Value, owner: &str, out: &mut Vec<(u8, String)>) {
    match v {
        Value::Object(map) => {
            if is_nested_ability(map) {
                return;
            }
            if let Some(Value::Object(tf)) = map.get("TargetFiltered")
                && let Some(slot) = tf.get("slot").and_then(|s| s.as_u64())
            {
                out.push((slot as u8, owner.to_string()));
            }
            for (k, inner) in map {
                if RESOLUTION_TIME_TARGETING.contains(&k.as_str()) || captures_a_non_target(k, inner) {
                    continue;
                }
                // An externally-tagged enum object names its variant; keep the
                // nearest one so a finding points at the walker arm to add.
                let next = if k.chars().next().is_some_and(char::is_uppercase) { k } else { owner };
                declared_slots(inner, next, out);
            }
        }
        Value::Array(items) => {
            for inner in items {
                declared_slots(inner, owner, out);
            }
        }
        _ => {}
    }
}

#[test]
fn every_declared_target_slot_is_answerable() {
    let mut bad: Vec<String> = Vec::new();
    for factory in catalog::all_known_factories() {
        let def: CardDefinition = factory();
        // The spell body plus every ability body: each is walked with its own
        // slot numbering by the cast / activate / trigger paths.
        let mut bodies: Vec<(&'static str, &crabomination::effect::Effect)> =
            vec![("spell", &def.effect)];
        for a in &def.activated_abilities {
            bodies.push(("activated", &a.effect));
        }
        for t in &def.triggered_abilities {
            bodies.push(("triggered", &t.effect));
        }
        for l in &def.loyalty_abilities {
            bodies.push(("loyalty", &l.effect));
        }
        for (kind, body) in bodies {
            let json = serde_json::to_value(body).expect("Effect serializes");
            let mut slots = Vec::new();
            declared_slots(&json, "?", &mut slots);
            slots.sort();
            slots.dedup();
            for (slot, owner) in slots {
                // The cast path consults the walker per mode, and the
                // kicker-aware variant when the spell was kicked; a slot only
                // counts as lost when *no* branch can answer it.
                let modes = (0..8).map(Some).chain(std::iter::once(None));
                let answered = modes.clone().any(|m| {
                    body.target_filter_for_slot_in_mode_kicked(slot, m, false).is_some()
                        || body.target_filter_for_slot_in_mode_kicked(slot, m, true).is_some()
                }) || (slot == 0 && body.primary_target_filter().is_some());
                if !answered {
                    let root = match &json {
                        Value::Object(m) => m.keys().next().cloned().unwrap_or_default(),
                        _ => json.to_string(),
                    };
                    bad.push(format!(
                        "root Effect::{root} / inner Effect::{owner} slot {slot} — e.g. {} ({kind})",
                        def.name
                    ));
                }
            }
        }
    }
    bad.sort();
    bad.dedup();
    // **Closed.** This was a ratchet — 164, then 39 — for as long as it
    // existed; 20 of the last 39 were the walker being asked about
    // `Reflexive` / `ReflexiveTrigger` bodies it is deliberately blind to
    // (see `RESOLUTION_TIME_TARGETING`) and the other 19 were real. It is an
    // invariant now, not a budget: a new `Effect` variant that holds a
    // `TargetFiltered` without an arm in `target_filter_for_slot` fails here.
    // Do not reintroduce a threshold — add the arm.
    assert!(
        bad.is_empty(),
        "{} effect bodies declare a TargetFiltered slot that \
         `Effect::target_filter_for_slot` can't answer — the effect resolves \
         against an empty target list:\n  {}",
        bad.len(),
        bad.join("\n  ")
    );
}

/// CR 115.4 — "any target" is a creature, a planeswalker, a battle or a
/// player, and a land is none of them.
///
/// The catalog writes Lightning Bolt as `DealDamage { to: Selector::Target(0) }`
/// with no filter, which is the right shape; the defect was the *fallback*.
/// Both target walkers use `SelectionRequirement::Any` for a filterless slot,
/// and `Any` matches every permanent — so `enumerate_legal_targets` listed the
/// opponent's Forest for Banefire, and the bot's own casting path could aim a
/// burn spell at a land and fizzle. `IMPLICIT_ANY_TARGET` is the damage
/// family's answer, the same device `IMPLICIT_CREATURE_TARGET` is for pump.
#[test]
fn an_any_target_burn_spell_offers_no_land() {
    use crabomination::game::types::Target;
    use crabomination::game::two_player_game;

    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    let land = g.add_card_to_battlefield(1, catalog::forest());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let legal = g.enumerate_legal_targets(&catalog::banefire().effect, 0);
    assert!(
        legal.contains(&Target::Player(1)) && legal.contains(&Target::Permanent(bear)),
        "a player and a creature are any-targets: {legal:?}"
    );
    assert!(
        !legal.contains(&Target::Permanent(land)),
        "a land is not an any-target: {legal:?}"
    );
}

/// A "target player <does X>" effect offers players, not permanents.
///
/// `primary_target_filter` answers `None` for a bare `PlayerRef::Target(n)`
/// in a player field, both target walkers then fall back to
/// `SelectionRequirement::Any`, and `Any` matches every battlefield permanent
/// — so Disrupting Scepter's "target player discards a card" listed the
/// board, and a permanent picked there resolves to no player at all and the
/// ability silently does nothing. `implicit_player_if_bare_player_field` is
/// the answer, and it is the same device as `IMPLICIT_CREATURE_TARGET` for
/// pump and `IMPLICIT_ANY_TARGET` for damage.
#[test]
fn a_target_player_effect_offers_no_permanent() {
    use crabomination::game::types::Target;
    use crabomination::game::two_player_game;

    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let land = g.add_card_to_battlefield(0, catalog::forest());

    // The activated-ability shape and the edict shape, which the walker used
    // to leave unfiltered for a documented (and, as it turns out, unrelated)
    // reason.
    let scepter = catalog::disrupting_scepter();
    let discard = &scepter.activated_abilities[0].effect;
    for (name, eff) in
        [("Disrupting Scepter", discard), ("Diabolic Edict", &catalog::diabolic_edict().effect)]
    {
        let legal = g.enumerate_legal_targets(eff, 0);
        assert!(
            legal.contains(&Target::Player(1)),
            "{name} targets a player and offered none: {legal:?}"
        );
        assert!(
            !legal.contains(&Target::Permanent(bear))
                && !legal.contains(&Target::Permanent(land)),
            "{name} offered a permanent for a player slot: {legal:?}"
        );
    }
}

/// A spell or activated ability that needs a target says what it targets.
///
/// A slot with no filter enumerates against `SelectionRequirement::Any` and is
/// not re-checked at CR 608.2b either, so the printed noun is enforced
/// *nowhere*: Terminate destroyed any permanent, Banefire offered the
/// opponent's Forest, and Disrupting Scepter's "target player discards" listed
/// the whole board. Four instalments closed the class — an implicit filter for
/// the field (`IMPLICIT_CREATURE_TARGET`, `IMPLICIT_ANY_TARGET`,
/// `implicit_player_if_bare_player_field`) where the field's own type says
/// what the slot is, and a per-card filter for the nouns narrower than that.
/// This keeps it closed.
///
/// **Triggered abilities are out of scope, structurally.** "Whenever this
/// creature deals combat damage to a creature, tap that creature" spells the
/// subject as `Selector::Target(0)`, and `combat.rs` binds the damaged
/// creature at push time — the slot is stamped, never chosen, so the absent
/// filter costs nothing. ~25 bodies are that shape.
///
/// **The counterspell families are out of scope too**: their target is a
/// spell on the stack, which `Target` cannot express, so the enumerator's
/// list is not what aims them.
///
/// It has **no exceptions** otherwise. The last three — Officious
/// Interrogation, Jeska's Will and Tithe, which name their target player only
/// from inside a `Value` or a `Predicate` — are answered by
/// `implicit_player_in_value` / `implicit_player_in_predicate` rather than
/// listed here, because a name in a list goes stale on the next card and a
/// walker does not.
#[test]
fn every_targeting_spell_or_ability_says_what_it_targets() {
    /// Effects whose slot is a spell or ability on the stack.
    const SPELL_TARGETING: [&str; 17] = [
        "CounterSpell",
        "CounterSpellIfNameExiledWithSource",
        "CounterSpellExileSameNamed",
        "CounterSpellDrawIfUnderpaid",
        "CounterSpellToZone",
        "CounterSpellExileNameLock",
        "CounterSpellDiscardSplicedNames",
        "CounterAbility",
        "CounterSpellOrAbility",
        "CounterUnlessPaid",
        "CounterUnless",
        "MakeSpellUncounterable",
        "ChangeSpellTarget",
        "CopySpell",
        "CounterSpellExileMayPlayFree",
        "ChooseNewTargetsForSpell",
        "ChangeTargetsOfSpell",
    ];
    fn holds_spell_target(v: &Value) -> bool {
        match v {
            Value::Object(map) => map
                .iter()
                .any(|(k, i)| SPELL_TARGETING.contains(&k.as_str()) || holds_spell_target(i)),
            Value::Array(items) => items.iter().any(holds_spell_target),
            _ => false,
        }
    }
    let mut bad: Vec<String> = Vec::new();
    let mut covered = 0usize;
    for factory in catalog::all_known_factories() {
        let def: CardDefinition = factory();
        let mut bodies: Vec<(&'static str, &crabomination::effect::Effect)> =
            vec![("spell", &def.effect)];
        for a in &def.activated_abilities {
            bodies.push(("activated", &a.effect));
        }
        for l in &def.loyalty_abilities {
            bodies.push(("loyalty", &l.effect));
        }
        for (kind, body) in bodies {
            if !body.requires_target() {
                continue;
            }
            covered += 1;
            if body.primary_target_filter().is_some() {
                continue;
            }
            let json = serde_json::to_value(body).expect("Effect serializes");
            if holds_spell_target(&json) {
                continue;
            }
            let root = match &json {
                Value::Object(m) => m.keys().next().cloned().unwrap_or_default(),
                _ => "?".to_string(),
            };
            bad.push(format!("Effect::{root} — {} ({kind})", def.name));
        }
    }
    bad.sort();
    bad.dedup();
    assert!(
        bad.is_empty(),
        "{} spell/activated bodies need a target and give slot 0 no filter, so the \
         enumerator offers `Any` — every permanent, and a player too:\n  {}",
        bad.len(),
        bad.join("\n  ")
    );
    assert!(
        covered >= 3_000,
        "the targeting invariant is looking at only {covered} bodies — it has gone \
         vacuous. It was 3,932 when written."
    );
}

/// CR 700.2 / 601.2c — each mode of a modal spell or ability that needs a target
/// says what it targets. `every_targeting_spell_or_ability_says_what_it_targets`
/// reads the whole body, and a modal body's `primary_target_filter` is its
/// *first* filtered mode's, so a later mode with a bare `Target(0)` hid behind
/// it and enumerated against `Any`: Professor's Warning's "target creature gains
/// indestructible" offered a land, Healing Salve's "target player gains 3 life"
/// a permanent, Suncleanser's "target opponent" anything. Per mode of a
/// top-level `ChooseMode` / `ChooseModesCast` / `ChooseN` / `Escalate` body.
#[test]
fn every_targeting_mode_says_what_it_targets() {
    use crabomination::effect::Effect;
    const SPELL_TARGETING: [&str; 4] = ["CounterSpell", "CounterAbility", "CounterUnlessPaid", "CounterSpellToZone"];
    let mut bad: Vec<String> = Vec::new();
    let mut covered = 0usize;
    for factory in catalog::all_known_factories() {
        let def: CardDefinition = factory();
        let mut bodies: Vec<&Effect> = vec![&def.effect];
        bodies.extend(def.activated_abilities.iter().map(|a| &a.effect));
        bodies.extend(def.loyalty_abilities.iter().map(|l| &l.effect));
        // A modal trigger's targets are chosen as it goes on the stack, never
        // stamped by the event, so triggers are in scope here.
        bodies.extend(def.triggered_abilities.iter().map(|t| &t.effect));
        for body in bodies {
            let (Effect::ChooseMode(modes)
            | Effect::ChooseModesCast { modes, .. }
            | Effect::ChooseN { modes, .. }
            | Effect::Escalate { modes, .. }) = body
            else {
                continue;
            };
            for (i, m) in modes.iter().enumerate() {
                if !m.requires_target() {
                    continue;
                }
                covered += 1;
                let json = serde_json::to_value(m).expect("Effect serializes");
                let root = match &json {
                    Value::Object(o) => o.keys().next().cloned().unwrap_or_default(),
                    _ => "?".to_string(),
                };
                if m.primary_target_filter().is_none() && !SPELL_TARGETING.contains(&root.as_str()) {
                    bad.push(format!("{} mode {i}: Effect::{root}", def.name));
                }
            }
        }
    }
    bad.sort();
    bad.dedup();
    assert!(bad.is_empty(), "{} modes need a target and name no filter:\n  {}", bad.len(), bad.join("\n  "));
    assert!(covered >= 300, "only {covered} targeting modes — the invariant has gone vacuous");
}

/// The picker and the CR 608.2b checker aim at one slot, so they must not
/// disagree about it.
///
/// `primary_target_filter` (what the auto-picker aims with) and
/// `target_filter_for_slot(0)` (what CR 608.2b re-checks against at
/// resolution) were independent hand-written walks, and the seventy-fifth
/// pass's census found 65 definitions where both answered and the answers
/// differed. Most were honest — the fight family describes slot 1 with one
/// walker and slot 0 with the other, modal and kicker-branched bodies have a
/// slot 0 that depends on the branch — but two were not: `Feedback Bolt` and
/// `Reins of Power` target a **player** in slot 0, `primary_target_filter`
/// had no arm for that shape, and it fell through to a non-target subject
/// filter and aimed at a permanent the checker would then reject.
///
/// `primary_target_filter` defers to the checker now, so the two agree by
/// construction wherever the checker speaks. This asserts that, which is what
/// keeps the deferral from being "simplified" back out: a `sel_filter` arm
/// added above the deferral would reopen the class.
///
/// **A blanket ratchet is the thing this replaces.** The sixty-fifth pass
/// wrote one, watched it need 587 -> 83 -> 27 exceptions, and deleted it; the
/// invariant that holds with no exceptions is this one.
#[test]
fn primary_target_filter_defers_to_the_608_2b_checker() {
    let mut bad: Vec<String> = Vec::new();
    for factory in catalog::all_known_factories() {
        let def: CardDefinition = factory();
        let mut bodies: Vec<&crabomination::effect::Effect> = vec![&def.effect];
        for a in &def.activated_abilities {
            bodies.push(&a.effect);
        }
        for t in &def.triggered_abilities {
            bodies.push(&t.effect);
        }
        for l in &def.loyalty_abilities {
            bodies.push(&l.effect);
        }
        for body in bodies {
            let (Some(aim), Some(check)) =
                (body.primary_target_filter(), body.target_filter_for_slot(0))
            else {
                continue;
            };
            if aim != check {
                bad.push(format!("{}: aim {aim:?} vs check {check:?}", def.name));
            }
        }
    }
    bad.sort();
    bad.dedup();
    assert!(
        bad.is_empty(),
        "{} definitions aim at slot 0 with a filter CR 608.2b will not \
         re-check against:\n  {}",
        bad.len(),
        bad.join("\n  ")
    );
}

/// The two cards the census named, at the site the deferral actually changed.
///
/// `Feedback Bolt` deals damage equal to your artifact count **to a player**;
/// `primary_target_filter` returned the *artifact count's* filter, so
/// `enumerate_legal_targets` — the client's clickable-target list and the two
/// `bot.rs` fallback pickers — offered your own artifacts for a slot CR 608.2b
/// only accepts a player in. The cast path was never affected (it reads the
/// slot walker directly), which is why nothing failed and the bug sat there.
///
/// `Reins of Power` is the same shape one level in: its slot 0 is
/// `ControlledBy { who: Target(0) }`, and the picker returned the `Creature`
/// filter of the `Untap` clause that happens to be `Seq`'s first element.
#[test]
fn feedback_bolt_and_reins_of_power_offer_players_not_permanents() {
    use crabomination::game::types::Target;
    use crabomination::game::two_player_game;

    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    let mine = g.add_card_to_battlefield(0, catalog::ornithopter());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());

    for (name, def) in
        [("Feedback Bolt", catalog::feedback_bolt()), ("Reins of Power", catalog::reins_of_power())]
    {
        let legal = g.enumerate_legal_targets(&def.effect, 0);
        assert!(
            legal.iter().any(|t| matches!(t, Target::Player(_))),
            "{name} targets a player in slot 0 and offered none: {legal:?}",
        );
        assert!(
            !legal.contains(&Target::Permanent(mine))
                && !legal.contains(&Target::Permanent(theirs)),
            "{name} offered a permanent for a player slot: {legal:?}",
        );
    }
}

/// The auto-picker's off-board fallback is gated the same way the
/// `ChooseCards` modal path is.
///
/// The filter language has no zone predicate, so `legal_targets_for_filter`
/// applies a board-shaped requirement to every graveyard and to exile as well
/// as to the battlefield. The modal path separates the two with
/// `SelectionRequirement::mentions_offboard_zone`; the picker's last-resort
/// walk had no gate at all, so a "destroy target creature" with no legal
/// battlefield creature aimed at a creature *card* in a graveyard or in exile
/// and then fizzled at resolution — in the training path, where no modal is
/// posed and nothing watched it. See ENGINE_BACKLOG, "the target enumerator
/// is zone-blind".
mod offboard_gate {
    use crabomination::card::{CardDefinition, CardType, SelectionRequirement as R};
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::*;

    fn bear(name: &'static str) -> CardDefinition {
        CardDefinition {
            name,
            card_types: vec![CardType::Creature],
            power: 2,
            toughness: 2,
            ..Default::default()
        }
    }

    /// A board-shaped filter never reaches a graveyard or exile, even when
    /// the board offers nothing and those zones do.
    #[test]
    fn board_shaped_filter_resolves_targetless_over_an_offboard_card() {
        let mut g = two_player_game();
        g.add_card_to_graveyard(0, bear("Graveyard Bear"));
        g.add_card_to_exile(1, bear("Exiled Bear"));
        let destroy = Effect::Destroy {
            what: Selector::TargetFiltered { slot: 0, filter: R::Creature },
        };
        assert!(
            g.auto_target_for_effect(&destroy, 0).is_none(),
            "no battlefield creature means no target, not a graveyard cursor"
        );
        // The board is authoritative once it does offer one.
        let live = g.add_card_to_battlefield(0, bear("Live Bear"));
        assert_eq!(
            g.auto_target_for_effect(&destroy, 0),
            Some(Target::Permanent(live)),
            "the battlefield creature is picked"
        );
    }

    /// A filter that names the zone still reaches it.
    #[test]
    fn a_zone_naming_filter_still_reaches_the_graveyard() {
        let mut g = two_player_game();
        let gy = g.add_card_to_graveyard(0, bear("Graveyard Bear"));
        let exile_it = Effect::Exile {
            what: Selector::TargetFiltered {
                slot: 0,
                filter: R::And(std::sync::Arc::new(R::Creature), std::sync::Arc::new(R::InGraveyard)),
            },
        };
        assert_eq!(
            g.auto_target_for_effect(&exile_it, 0),
            Some(Target::Permanent(gy)),
            "`InGraveyard` is the gate the modal path uses, and it opens this one"
        );
    }

    /// The zone class, as shipped cards: a printed "target card **from a
    /// graveyard**" whose filter named no zone was satisfied by a permanent
    /// on the battlefield, and the picker preferred one wherever
    /// `prefers_graveyard_target` did not fire (every `Move` to a library,
    /// and every clause the classifier cannot see). Cremate exiled a
    /// permanent for {B}; Mortuary Mire tucked live creatures.
    ///
    /// Both halves, because the negative one alone passes vacuously: over a
    /// board with no graveyard there is no target at all, and over the same
    /// board with one card in each graveyard the pick is that card.
    #[test]
    fn a_graveyard_clause_never_reaches_the_battlefield() {
        use crabomination::catalog;
        use crabomination::effect::Effect;

        fn artifact(name: &'static str) -> CardDefinition {
            CardDefinition { name, card_types: vec![CardType::Artifact], ..Default::default() }
        }
        let mode = |e: &Effect, i: usize| match e {
            Effect::ChooseMode(v) => v[i].clone(),
            other => other.clone(),
        };
        let cases: Vec<(&str, Effect)> = vec![
            ("Cremate", catalog::cremate().effect.clone()),
            ("Cling to Dust", catalog::cling_to_dust().effect.clone()),
            ("Reclaim", catalog::reclaim().effect.clone()),
            ("Surgical Extraction", catalog::surgical_extraction().effect.clone()),
            ("Break Ties", mode(&catalog::break_ties().effect, 2)),
            ("Mine Excavation", catalog::mine_excavation().effect.clone()),
            ("Disturbing Plot", catalog::disturbing_plot().effect.clone()),
            ("Scour the Desert", catalog::scour_the_desert().effect.clone()),
            ("Ambush Wolf", catalog::ambush_wolf().triggered_abilities[0].effect.clone()),
            (
                "Leonin of the Lost Pride",
                catalog::leonin_of_the_lost_pride().triggered_abilities[0].effect.clone(),
            ),
            ("Landscaper Colos", catalog::landscaper_colos().triggered_abilities[0].effect.clone()),
            ("Mortuary Mire", catalog::mortuary_mire().triggered_abilities[0].effect.clone()),
            ("Shiko", catalog::shiko_paragon_of_the_way().triggered_abilities[0].effect.clone()),
            ("The Eldest Reborn", catalog::the_eldest_reborn().saga_chapters[2].1.clone()),
            ("Ghost Vacuum", catalog::ghost_vacuum().activated_abilities[0].effect.clone()),
            // Ability 1, the sacrifice: ability 0 prints "target **player**
            // exiles a card from their graveyard", so its target is a seat.
            ("Scrabbling Claws", catalog::scrabbling_claws().activated_abilities[1].effect.clone()),
            ("Scavenging Ooze", catalog::scavenging_ooze().activated_abilities[0].effect.clone()),
            (
                "Barkform Harvester",
                catalog::barkform_harvester().activated_abilities[0].effect.clone(),
            ),
            (
                "Cursecloth Wrappings",
                catalog::cursecloth_wrappings().activated_abilities[0].effect.clone(),
            ),
        ];

        // A full board, both seats, and nothing in any graveyard.
        let mut g = two_player_game();
        for seat in 0..2 {
            g.add_card_to_battlefield(seat, bear("Board Bear"));
            g.add_card_to_battlefield(seat, artifact("Board Relic"));
        }
        for (name, eff) in &cases {
            assert_eq!(
                g.auto_target_for_effect(eff, 0),
                None,
                "{name}: a graveyard clause found a target with every graveyard empty",
            );
        }

        // Same board, one creature card and one artifact card per graveyard.
        let mut gy = Vec::new();
        for seat in 0..2 {
            gy.push(g.add_card_to_graveyard(seat, bear("Dead Bear")));
            gy.push(g.add_card_to_graveyard(seat, artifact("Dead Relic")));
        }
        for (name, eff) in &cases {
            let picked = g.auto_target_for_effect(eff, 0);
            let id = match picked {
                Some(Target::Permanent(id)) => id,
                other => panic!("{name}: expected a graveyard card, got {other:?}"),
            };
            assert!(gy.contains(&id), "{name}: picked {id:?}, which is not a graveyard card");
        }
    }

    /// `OnBattlefield` is the on-board half of a **mixed** clause — "target
    /// creatures from the battlefield and/or creature cards from graveyards"
    /// (Angel of Serenity). The union reaches both zones and neither of the
    /// other three: a creature card in hand, in exile or in a library is not
    /// a legal target for either half.
    #[test]
    fn a_mixed_battlefield_or_graveyard_filter_reaches_exactly_those_two_zones() {
        let mut g = two_player_game();
        let live = g.add_card_to_battlefield(1, bear("Live Bear"));
        let gy = g.add_card_to_graveyard(1, bear("Graveyard Bear"));
        let ex = g.add_card_to_exile(1, bear("Exiled Bear"));
        let hand = g.add_card_to_hand(1, bear("Hand Bear"));
        let mixed = R::Creature
            .and(R::OnBattlefield.or(R::InGraveyard));
        let exile_it = Effect::Exile {
            what: Selector::TargetFiltered { slot: 0, filter: mixed },
        };
        let legal = g.enumerate_legal_targets(&exile_it, 0);
        assert!(legal.contains(&Target::Permanent(live)), "battlefield half: {legal:?}");
        assert!(legal.contains(&Target::Permanent(gy)), "graveyard half: {legal:?}");
        assert!(
            !legal.contains(&Target::Permanent(ex)) && !legal.contains(&Target::Permanent(hand)),
            "neither half reaches exile or a hand: {legal:?}"
        );
    }

    /// The other direction: `OnBattlefield` alone rejects the off-board card
    /// a zone-free filter would have accepted.
    #[test]
    fn on_battlefield_alone_rejects_an_offboard_card() {
        let mut g = two_player_game();
        let gy = g.add_card_to_graveyard(0, bear("Graveyard Bear"));
        let bf_only = Effect::Exile {
            what: Selector::TargetFiltered {
                slot: 0,
                filter: R::Creature.and(R::OnBattlefield),
            },
        };
        assert!(
            !g.enumerate_legal_targets(&bf_only, 0).contains(&Target::Permanent(gy)),
            "a graveyard card is not on the battlefield"
        );
        assert!(
            g.auto_target_for_effect(&bf_only, 0).is_none(),
            "and the picker agrees there is no target"
        );
    }

    /// Reanimation keeps the walk without naming a zone: the classifier
    /// (`prefers_graveyard_target`) is the other half of the gate.
    #[test]
    fn reanimation_still_reaches_the_graveyard_without_a_zone_predicate() {
        let mut g = two_player_game();
        let gy = g.add_card_to_graveyard(1, bear("Their Bear"));
        let raise = Effect::Move {
            what: Selector::TargetFiltered { slot: 0, filter: R::Creature },
            to: crabomination::effect::ZoneDest::Hand(crabomination::effect::PlayerRef::You),
        };
        assert_eq!(
            g.auto_target_for_effect(&raise, 0),
            Some(Target::Permanent(gy)),
            "a Move-to-your-hand is reanimation-shaped and keeps the walk"
        );
    }

    /// The **enumerator** is scoped the same way the picker is.
    ///
    /// `legal_targets_for_filter` walked every graveyard and exile for any
    /// filter, so `enumerate_legal_targets` — the client's clickable list and
    /// the engine's own `ChooseTarget` sets — offered candidates the resolver
    /// rejects. The picker was gated at the eighty-sixth pass and the
    /// enumerator was not, so the UI path and the training path targeted
    /// different sets for the same effect. See ENGINE_BACKLOG, "the target
    /// enumerator is zone-blind".
    #[test]
    fn the_enumerator_and_the_picker_agree_on_which_zones_an_effect_reaches() {
        let mut g = two_player_game();
        let gy = g.add_card_to_graveyard(0, bear("Graveyard Bear"));
        let ex = g.add_card_to_exile(1, bear("Exiled Bear"));
        let live = g.add_card_to_battlefield(0, bear("Live Bear"));

        let destroy = Effect::Destroy {
            what: Selector::TargetFiltered { slot: 0, filter: R::Creature },
        };
        let legal = g.enumerate_legal_targets(&destroy, 0);
        assert!(
            legal.contains(&Target::Permanent(live)),
            "the battlefield creature is still offered: {legal:?}"
        );
        assert!(
            !legal.contains(&Target::Permanent(gy)) && !legal.contains(&Target::Permanent(ex)),
            "a board-shaped destroy must not offer off-board cards: {legal:?}"
        );

        // The reanimation shape keeps both halves, exactly as the picker does.
        let raise = Effect::Move {
            what: Selector::TargetFiltered { slot: 0, filter: R::Creature },
            to: crabomination::effect::ZoneDest::Hand(crabomination::effect::PlayerRef::You),
        };
        let legal = g.enumerate_legal_targets(&raise, 0);
        assert!(
            legal.contains(&Target::Permanent(gy)),
            "a Move-to-your-hand reaches the graveyard: {legal:?}"
        );
    }

    /// `SelectionRequirement::Any` is the widest board-shaped filter there is,
    /// and it used to match every card in every graveyard and in exile.
    /// Cuombajj Witches ("1 damage to any target, chosen by an opponent") is
    /// the shipped card that poses it.
    #[test]
    fn an_any_filter_offers_the_board_and_the_players_only() {
        let mut g = two_player_game();
        let gy = g.add_card_to_graveyard(0, bear("Graveyard Bear"));
        let ex = g.add_card_to_exile(1, bear("Exiled Bear"));
        let live = g.add_card_to_battlefield(1, bear("Live Bear"));
        let legal = g.legal_targets_for_filter(&R::Any, true, 0, None);
        assert!(
            legal.contains(&Target::Player(0)) && legal.contains(&Target::Player(1)),
            "both players are any-targets: {legal:?}"
        );
        assert!(legal.contains(&Target::Permanent(live)), "so is the board: {legal:?}");
        assert!(
            !legal.contains(&Target::Permanent(gy)) && !legal.contains(&Target::Permanent(ex)),
            "a card in a graveyard or in exile is not an `any target`: {legal:?}"
        );
    }
}

/// The whole-catalog twin of [`every_declared_target_slot_is_answerable`], for
/// the off-board gate rather than the slot walker.
///
/// `Effect::prefers_graveyard_target` and `Effect::may_target_offboard_card`
/// are two more hand-written walks over the same ~2 000 variants, and unlike
/// `requires_target` they end in `_ => false`. So a wrapper neither of them
/// names answers `false` for its whole subtree, and the auto-picker's
/// last-resort graveyard/exile walk is then closed for an effect that really
/// does reanimate — which resolves targetless in the training path, silently,
/// which is the defect the gate was written for seen from the other side.
/// `scripts/audit_target_walkers.py` reports the whole (walker, wrapper)
/// matrix statically; this asserts the half a catalog card can reach.
///
/// **The shape has to be the reanimation one, not "holds a `Move`".** A
/// blanket version of this test reports 29 bodies and every one of them is
/// correct to answer `false`: Feign Death, Malakir Rebirth and Saffi
/// Eriksdotter target a *live* creature and move it after it dies; Crystal
/// Shard and Erratic Portal bounce a battlefield permanent. Opening the gate
/// for those would aim them at a graveyard card that then fizzles — the
/// original defect, re-created. What the gate is for is a `Move` **of the
/// target itself** to *your* hand or battlefield, which only a card already
/// off the board can satisfy.
///
/// Two exclusions, both load-bearing:
///
/// * **The moved thing has to be the target.** Intrude on the Mind moves a
///   `SeparatedPile` to your hand and targets the *player* who splits it.
/// * **`ZoneDest::Exile` is not a tell.** 112 catalog sites move a target to
///   exile and most of them are battlefield removal (Excise's "exile target
///   attacking creature"); `Effect::Exile` is the canonical form for that.
///   `prefers_graveyard_target` reads a Move-to-Exile as reanimation anyway,
///   as a walk-*order* heuristic — which is why Ugin, Eye of the Storms had
///   to become an `Effect::Exile` when the `OptionalTargets` arm below
///   stopped hiding it.
#[test]
fn every_reachable_reanimation_is_visible_to_the_offboard_gate() {
    /// A destination that makes the *target* an off-board card: your hand or
    /// your battlefield. See the exclusions above for why exile is not one.
    fn is_reanimating_dest(dest: &Value) -> bool {
        match dest {
            Value::Object(m) => match (m.get("Hand"), m.get("Battlefield")) {
                (Some(Value::String(who)), _) => who == "You",
                (_, Some(Value::Object(b))) => {
                    b.get("controller").and_then(|c| c.as_str()) == Some("You")
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// Does this selector name a target slot at its own root?
    fn is_target_selector(what: &Value) -> bool {
        matches!(what, Value::Object(m) if m.contains_key("Target")
            || m.contains_key("TargetFiltered"))
    }

    /// Is there such a `Move` under `v`, not descending into a nested ability
    /// definition or a resolution-time body?
    fn holds_reanimation(v: &Value) -> bool {
        match v {
            Value::Object(map) => {
                if is_nested_ability(map) {
                    return false;
                }
                map.iter().any(|(k, inner)| {
                    if RESOLUTION_TIME_TARGETING.contains(&k.as_str()) {
                        return false;
                    }
                    if k == "Move"
                        && inner.get("to").is_some_and(is_reanimating_dest)
                        && inner.get("what").is_some_and(is_target_selector)
                    {
                        return true;
                    }
                    holds_reanimation(inner)
                })
            }
            Value::Array(items) => items.iter().any(holds_reanimation),
            _ => false,
        }
    }

    let mut bad: Vec<String> = Vec::new();
    for factory in catalog::all_known_factories() {
        let def: CardDefinition = factory();
        let mut bodies: Vec<(&'static str, &crabomination::effect::Effect)> =
            vec![("spell", &def.effect)];
        for a in &def.activated_abilities {
            bodies.push(("activated", &a.effect));
        }
        for t in &def.triggered_abilities {
            bodies.push(("triggered", &t.effect));
        }
        for l in &def.loyalty_abilities {
            bodies.push(("loyalty", &l.effect));
        }
        for (kind, body) in bodies {
            if !body.requires_target() || body.may_target_offboard_card() {
                continue;
            }
            // A filter that names the zone opens the walk on its own
            // (`mentions_offboard_zone`), so the gate is not what decides it.
            if body
                .primary_target_filter()
                .is_some_and(|f| f.mentions_offboard_zone())
            {
                continue;
            }
            let json = serde_json::to_value(body).expect("Effect serializes");
            if !holds_reanimation(&json) {
                continue;
            }
            let root = match &json {
                Value::Object(m) => m.keys().next().cloned().unwrap_or_default(),
                _ => json.to_string(),
            };
            bad.push(format!("Effect::{root} — {} ({kind})", def.name));
        }
    }
    bad.sort();
    bad.dedup();
    assert!(
        bad.is_empty(),
        "{} targeting bodies reanimate through a wrapper the off-board gate \
         cannot see, so the auto-picker never reaches the graveyard card they \
         are about:\n  {}",
        bad.len(),
        bad.join("\n  ")
    );
}

/// Every reanimating `Move` says which zone its target is in.
///
/// The filter language has no implicit zone, so a `Move` of its own target to
/// *your* hand or *your* battlefield whose filter names none is satisfied by a
/// permanent on the battlefield, by a card in exile, and by one in an
/// opponent's graveyard. `prefers_graveyard_target` makes the auto-picker walk
/// graveyards first, which hides it on a board that has one — and Zombify with
/// an empty graveyard picked a battlefield creature and put it onto *your*
/// battlefield, i.e. stole it. Seventy-nine bodies carried that defect when
/// this test was written; `SelectionRequirement::from_your_graveyard` /
/// `from_any_graveyard` is how a card says it.
///
/// **The blink shape is the exclusion and it is structural, not a list.** A
/// `Move` to your hand or battlefield of a permanent you already control
/// (Cloudshift, Kor Skyfisher, Soulherder, Thassa) names `ControlledByYou`,
/// `OwnedByYou` or `ExiledWithSource` in its filter — thirty-eight bodies, and
/// every one of them is correct as it stands. Those predicates are the tell,
/// so they satisfy this test.
#[test]
fn every_reanimating_move_says_which_zone_its_target_is_in() {
    fn is_reanimating_dest(dest: &Value) -> bool {
        match dest {
            Value::Object(m) => match (m.get("Hand"), m.get("Battlefield")) {
                (Some(Value::String(who)), _) => who == "You",
                (_, Some(Value::Object(b))) => {
                    b.get("controller").and_then(|c| c.as_str()) == Some("You")
                }
                _ => false,
            },
            _ => false,
        }
    }
    const ZONEY: [&str; 7] = [
        "InYourGraveyard",
        "InOpponentGraveyard",
        "InGraveyard",
        "InExile",
        "ControlledByYou",
        "ExiledWithSource",
        "OwnedByYou",
    ];
    fn walk(
        v: &Value,
        body: &crabomination::effect::Effect,
        card: &str,
        kind: &str,
        out: &mut Vec<String>,
    ) {
        match v {
            Value::Object(map) => {
                if is_nested_ability(map) {
                    return;
                }
                for (k, inner) in map {
                    // A captured delayed body's slot 0 is the object the
                    // capture recorded (Desert Warfare's sacrificed Desert),
                    // not a cast-time target.
                    if RESOLUTION_TIME_TARGETING.contains(&k.as_str()) || k == "DelayUntilWithCapture" {
                        continue;
                    }
                    if k == "Move"
                        && inner.get("to").is_some_and(is_reanimating_dest)
                        && let Some(Value::Object(w)) = inner.get("what")
                    {
                        if let Some(tf) = w.get("TargetFiltered") {
                            let f =
                                tf.get("filter").map(|f| f.to_string()).unwrap_or_default();
                            if !ZONEY.iter().any(|z| f.contains(z)) {
                                out.push(format!(
                                    "{card} ({kind}) filter={}",
                                    &f[..f.len().min(110)]
                                ));
                            }
                        } else if let Some(n) = w.get("Target").and_then(|n| n.as_u64()) {
                            // The `Move` re-references a slot whose filter was
                            // declared at its first mention; ask the slot
                            // walker for it.
                            let f = body
                                .target_filter_for_slot(n as u8)
                                .map(|f| format!("{f:?}"))
                                .unwrap_or_else(|| "<none>".to_string());
                            if !ZONEY.iter().any(|z| f.contains(z)) {
                                out.push(format!(
                                    "{card} ({kind}) slot {n} filter={}",
                                    &f[..f.len().min(110)]
                                ));
                            }
                        }
                    }
                    walk(inner, body, card, kind, out);
                }
            }
            Value::Array(items) => {
                for i in items {
                    walk(i, body, card, kind, out);
                }
            }
            _ => {}
        }
    }
    let mut bad: Vec<String> = Vec::new();
    for factory in catalog::all_known_factories() {
        let def: CardDefinition = factory();
        let mut bodies: Vec<(&'static str, &crabomination::effect::Effect)> =
            vec![("spell", &def.effect)];
        for a in &def.activated_abilities {
            bodies.push(("activated", &a.effect));
        }
        for t in &def.triggered_abilities {
            bodies.push(("triggered", &t.effect));
        }
        for l in &def.loyalty_abilities {
            bodies.push(("loyalty", &l.effect));
        }
        for (kind, body) in bodies {
            let json = serde_json::to_value(body).expect("Effect serializes");
            walk(&json, body, def.name, kind, &mut bad);
        }
    }
    bad.sort();
    bad.dedup();
    // Come Back Wrong destroys a battlefield creature and returns *that* card,
    // so its slot-0 filter is board-shaped on purpose; the `Move` is the
    // second use of a slot the `Destroy` above it already aimed.
    bad.retain(|r| !r.starts_with("Come Back Wrong "));
    // Wail of War's second mode names its zone on its own `ApplyToTargets`; the
    // slot walker, asked of the whole card, answers with the first mode's opponent.
    bad.retain(|r| !r.starts_with("Wail of War "));
    // Reap's cards say `InYourGraveyard` in their own slot group; the walker answers with the first group's opponent.
    bad.retain(|r| !r.starts_with("Reap "));
    assert!(
        bad.is_empty(),
        "{} reanimating bodies name no zone, so their target can be a \
         battlefield permanent, a card in exile, or one in an opponent's \
         graveyard:\n  {}",
        bad.len(),
        bad.join("\n  ")
    );
}

/// The two cards the invariant above named, at the site the arm changed.
///
/// Reap and Rise from the Wreck both read "return … from your graveyard to
/// your hand", and both express it the way the catalog always has — a
/// `Move { to: Hand(You) }`, whose zone is carried by the effect shape rather
/// than by a filter predicate (Raise Dead and Regrowth are the same). Wrapped
/// in `OptionalTargets` for the "up to X" clause, the shape was invisible to
/// `prefers_graveyard_target`, so the picker walked the battlefield first,
/// found a permanent that satisfies a zone-blind filter, and bounced it.
#[test]
fn up_to_x_graveyard_returns_aim_at_the_graveyard() {
    use crabomination::game::two_player_game;
    use crabomination::game::types::Target;

    for (name, def) in
        [("Reap", catalog::reap()), ("Rise from the Wreck", catalog::rise_from_the_wreck())]
    {
        let mut g = two_player_game();
        // A battlefield permanent the zone-blind filter also matches, so the
        // walk *order* is what decides — not the absence of a board target.
        let onboard = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let buried = g.add_card_to_graveyard(0, catalog::grizzly_bears());
        // Reap's slot 0 is "target opponent"; its graveyard slots are 1-4, so
        // read every slot rather than just the primary one.
        let (primary, extra) = g.auto_targets_for_effect_all_slots(&def.effect, 0, None);
        let picked: Vec<Target> = primary.into_iter().chain(extra).collect();
        assert!(
            picked.contains(&Target::Permanent(buried)),
            "{name} returns from your graveyard and aimed at {picked:?} instead \
             (board card {onboard:?})",
        );
        assert!(
            !picked.contains(&Target::Permanent(onboard)),
            "{name} bounced a battlefield permanent: {picked:?}",
        );
    }
}

/// No catalog body that names a target **player** may land on one of
/// `accepts_player_target`'s explicit `=> false` arms.
///
/// `legal_targets_for_filter` offers Player candidates only when
/// `accepts_player_target()` is true (`targeting.rs`, "Skip Player candidates
/// entirely when the effect operates on permanents/stack"), so a body that
/// names a target player and is refused never gets that slot filled.
///
/// **This walker's fallthrough is `_ => true`, not `_ => false`, and that
/// makes it the one exception in the family.** The other three restrict on
/// the fallback (`prefers_graveyard_target` and `may_target_offboard_card`
/// answer `false`, `primary_target_filter` answers `None`), so for them an
/// unnamed wrapper silently closes the gate for its whole subtree — the drift
/// `ENGINE_BACKLOG`'s "the gate's own wrappers" is about. Here the unnamed
/// case is *permitted*: `accepts_player_target`'s own comment calls it a
/// conservative default and points out the legality gate still rejects a
/// mismatch. So this test is not about the 101 unnamed wrappers at all — it
/// cannot be, and a version of it that claimed to be would be vacuous. It is
/// about the ~30 arms that say `false` on purpose (the `CounterSpell` family,
/// `SupportCounters`, `DistributeCounters`, `Fight`): those are the ones that
/// can refuse a player, and a card routing a player target through one is the
/// bug this catches.
///
/// **Narrow on purpose.** Only `Selector::Player(PlayerRef::Target(n))` is
/// checked, because it is the one player-target form that cannot be confused
/// with a permanent one in the serialized tree: both `Selector::Target(n)` and
/// `PlayerRef::Target(n)` are a bare `{"Target": n}`, and `PlayerRef` sits in
/// 65 distinct JSON positions. Reading `{"Player": {"Target": n}}` needs no
/// list of those and cannot go stale as variants are added. It therefore
/// **under**-reports — a `who: PlayerRef::Target` field under an unnamed
/// wrapper is not caught — and never false-reports, which is the direction an
/// invariant has to err in. (The effects that carry a bare `who:
/// PlayerRef::Target` — `Search`, `SearchPickedBy` — are already named.)
///
/// A blanket version of this test does not work, which is why it is this
/// shape: see the note in `ENGINE_BACKLOG.md` about the "holds a `Move`"
/// version reporting 29 bodies that are all right to answer `false`.
///
/// **Population 295 and 0 findings** — no shipped card routes a target player
/// through a refusing arm, so this is an invariant rather than a ratchet from
/// the day it lands. The floor below is what keeps it from going quietly
/// vacuous.
#[test]
fn every_reachable_target_player_is_visible_to_the_player_gate() {
    /// Is there a `Selector::Player(PlayerRef::Target(_))` under `v`, not
    /// descending into a nested ability definition or a resolution-time body?
    fn holds_target_player(v: &Value) -> bool {
        match v {
            Value::Object(map) => {
                if is_nested_ability(map) {
                    return false;
                }
                map.iter().any(|(k, inner)| {
                    if RESOLUTION_TIME_TARGETING.contains(&k.as_str()) {
                        return false;
                    }
                    if k == "Player"
                        && matches!(inner, Value::Object(p) if p.contains_key("Target"))
                    {
                        return true;
                    }
                    holds_target_player(inner)
                })
            }
            Value::Array(items) => items.iter().any(holds_target_player),
            _ => false,
        }
    }

    let mut bad: Vec<String> = Vec::new();
    // The population the invariant is over. A test that reports nothing
    // because it *looks at* nothing is the failure mode an empty ratchet
    // hides, so the floor is asserted with the finding list.
    let mut covered = 0usize;
    for factory in catalog::all_known_factories() {
        let def: CardDefinition = factory();
        let mut bodies: Vec<(&'static str, &crabomination::effect::Effect)> =
            vec![("spell", &def.effect)];
        for a in &def.activated_abilities {
            bodies.push(("activated", &a.effect));
        }
        for t in &def.triggered_abilities {
            bodies.push(("triggered", &t.effect));
        }
        for l in &def.loyalty_abilities {
            bodies.push(("loyalty", &l.effect));
        }
        for (kind, body) in bodies {
            if !body.requires_target() {
                continue;
            }
            let json = serde_json::to_value(body).expect("Effect serializes");
            if !holds_target_player(&json) {
                continue;
            }
            covered += 1;
            if body.accepts_player_target() {
                continue;
            }
            // A later slot of a `SlotGroups` / multi-slot body that is a
            // player slot is the per-slot picker's (Necron Deathmark's
            // "target player mills three" behind its creature slot).
            if (1..8u8).any(|slot| body.target_filter_for_slot(slot).is_some_and(|f| f.is_player_only())) {
                continue;
            }
            let root = match &json {
                Value::Object(m) => m.keys().next().cloned().unwrap_or_default(),
                _ => json.to_string(),
            };
            bad.push(format!("Effect::{root} — {} ({kind})", def.name));
        }
    }
    bad.sort();
    bad.dedup();
    assert!(
        bad.is_empty(),
        "{} targeting bodies name a target PLAYER through a wrapper \
         `accepts_player_target` cannot see, so the auto-picker never offers a \
         player for the slot they are about:\n  {}",
        bad.len(),
        bad.join("\n  ")
    );
    assert!(
        covered >= 250,
        "the player-gate invariant is looking at only {covered} bodies — it \
         has gone vacuous (a serde rename, or the shape moved). It was 295 \
         when written; re-derive the shape before lowering this."
    );
}

/// The third walker, and this one needs no tree walk: **`primary_target_filter`
/// and `target_filter_for_slot(0)` are two answers to the same question and
/// have to agree.**
///
/// `auto_targets_for_effect` picks slot 0 with `primary_target_filter()` and
/// falls back to `SelectionRequirement::Any` when it is `None`
/// (`legal_targets_for_effect`, `targeting.rs`). `target_filter_for_slot(0)`
/// is the other walk over the same tree and is the one
/// `every_declared_target_slot_is_answerable` above holds to zero. So a body
/// where the slot walker finds a filter and the primary walker does not picks
/// slot 0 against `Any` — the auto-picker offers a target the card's own
/// restriction forbids, and the engine rejects it at resolution.
///
/// This is the narrow shape `ENGINE_BACKLOG` asks for on this walker, and it
/// is sharper than a wrapper census: it compares the walker against another
/// walk of the same tree rather than against a guess at what the tree means,
/// so it cannot false-report the way a blanket "holds a `Move`" test does.
///
/// **Tightened from presence to EQUALITY at the eighteenth pass**, because
/// "both answer" is not the invariant the two call sites need. The picker
/// reads `primary.or(slot0)` and `enumerate_legal_targets_xc` reads `primary`
/// alone, so a body where the two walkers return *different* filters is one
/// where the clickable list and the auto-pick aim at different sets — Feedback
/// Bolt's shape, fixed by the deferral rather than case by case. The census
/// says they are equal on **all 7,816** bodies that answer both, which is what
/// makes the picker's `or` and the enumerator's silence the same `req`.
///
/// **Population 7,728 when written, 0 findings** — an invariant on the day it
/// lands rather than a ratchet.
#[test]
fn the_primary_target_filter_agrees_with_the_slot_walker_on_slot_zero() {
    let mut bad: Vec<String> = Vec::new();
    let mut covered = 0usize;
    for factory in catalog::all_known_factories() {
        let def: CardDefinition = factory();
        let mut bodies: Vec<(&'static str, &crabomination::effect::Effect)> =
            vec![("spell", &def.effect)];
        for a in &def.activated_abilities {
            bodies.push(("activated", &a.effect));
        }
        for t in &def.triggered_abilities {
            bodies.push(("triggered", &t.effect));
        }
        for l in &def.loyalty_abilities {
            bodies.push(("loyalty", &l.effect));
        }
        for (kind, body) in bodies {
            let Some(slot0) = body.target_filter_for_slot(0) else {
                // The cast checks the slot walker alone: Chef's Kiss took a creature for its target spell,
                // Flash Foliage any creature at all. (A kicked branch has its filter kicked; a slot past 0
                // is the primary walker's when 0 is bound; a trigger's target is picked off the primary one.)
                let kicked = body.target_filter_for_slot_in_mode_kicked(0, None, true).is_some();
                if kind != "triggered"
                    && !kicked
                    && body.requires_target()
                    && let Some(p) = body.primary_target_filter()
                    && body.target_filter_for_slot(1) != Some(p)
                    && !matches!(def.name, "Lorehold Revival" | "Lorehold Searing Wisdom")
                {
                    bad.push(format!("{} ({kind}) — slot 0 has no filter but the primary walker says {p:?}", def.name));
                }
                continue;
            };
            covered += 1;
            match body.primary_target_filter() {
                None => bad.push(format!("{} ({kind}) — slot 0 is {slot0:?}", def.name)),
                // The same filter, not merely *a* filter. The picker reads
                // `primary.or(slot0)` and the enumerator reads `primary`, so a
                // body where the two differ is one where the clickable list and
                // the auto-pick aim at different sets — the Feedback Bolt shape,
                // which the deferral fixed by construction rather than by case.
                // 7,816 bodies answer both, and they agree on every one.
                Some(p) if p != slot0 => bad.push(format!(
                    "{} ({kind}) — slot 0 is {slot0:?} but the primary walker says {p:?}",
                    def.name,
                )),
                Some(_) => {}
            }
        }
    }
    bad.sort();
    bad.dedup();
    assert!(
        bad.is_empty(),
        "{} bodies whose slot-0 filter and `primary_target_filter` disagree, so the \
         auto-picker aims at one set and the enumerator offers another:\n  {}",
        bad.len(),
        bad.join("\n  ")
    );
    assert!(
        covered >= 7_000,
        "the primary/slot agreement invariant is looking at only {covered} \
         bodies — it has gone vacuous. It was 7,728 when written."
    );
}

/// `Effect::for_each_inner` names every `Effect` wrapper — 132 of 132.
///
/// The number is the population, and it moves: it was 130 when this landed,
/// and `scripts/audit_target_walkers.py` printed "130/130" as a LITERAL until
/// the eighteenth pass, so deleting an arm from the shared recursion left its
/// report unchanged. It counts now, and this test is the gate the count backs.
///
/// The five walkers' whole failure mode is that four of them end in `_ => …`,
/// so a wrapper they do not name answers the fallback for its entire subtree.
/// `for_each_inner` is the shared recursion they are meant to fall through
/// to, which only works if *it* is complete. This reads the enum and holds it
/// there.
///
/// The extraction is the one `scripts/audit_target_walkers.py` uses — a
/// wrapper is an `Effect` variant with an `Effect` somewhere in its fields —
/// so the test and the audit cannot disagree about what a wrapper is. The
/// population is asserted with the finding list: a parse that silently stops
/// finding variants would otherwise pass by looking at nothing.
#[test]
fn the_shared_recursion_names_every_effect_wrapper() {
    let effect_rs = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../crabomination_base/src/effect.rs"
    );
    let query_rs = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../crabomination_base/src/effect/query.rs"
    );
    let enum_src = std::fs::read_to_string(effect_rs).expect("effect.rs");
    let query_src = std::fs::read_to_string(query_rs).expect("query.rs");

    // The `{ … }` of `pub enum Effect`, brace-matched.
    let start = enum_src.find("\npub enum Effect {").expect("enum Effect");
    let open = enum_src[start..].find('{').expect("brace") + start;
    let mut depth = 0usize;
    let mut end = open;
    for (i, ch) in enum_src[open..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = open + i;
                    break;
                }
            }
            _ => {}
        }
    }
    // Strip doc comments and attributes BEFORE splitting: they carry
    // unbalanced brackets of their own, and counting those is what makes a
    // depth-based split find 10 variants instead of 130. Angle brackets are
    // deliberately not counted either — `scripts/audit_target_walkers.py`
    // splits on `{([` / `})]` only, and the two have to agree.
    let stripped: String = enum_src[open + 1..end]
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            !(t.starts_with("///") || t.starts_with("//!") || t.starts_with("//")
                || t.starts_with("#["))
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut variants: Vec<String> = Vec::new();
    let (mut d, mut cur) = (0i32, String::new());
    for ch in stripped.chars() {
        match ch {
            '{' | '(' | '[' => d += 1,
            '}' | ')' | ']' => d -= 1,
            _ => {}
        }
        cur.push(ch);
        if ch == ',' && d == 0 {
            variants.push(std::mem::take(&mut cur));
        }
    }
    if !cur.trim().is_empty() {
        variants.push(cur);
    }

    // The function's own `{ … }`, brace-matched. Taking the rest of the file
    // instead makes the test vacuous: the other four walkers name most of
    // these variants too, so every lookup below would succeed no matter what
    // `for_each_inner` contains. (Found by deleting an arm and watching this
    // test pass.)
    let fn_at = query_src.find("pub fn for_each_inner").expect("for_each_inner");
    let fn_open = query_src[fn_at..].find('{').expect("brace") + fn_at;
    let mut fd = 0usize;
    let mut fn_end = fn_open;
    for (i, ch) in query_src[fn_open..].char_indices() {
        match ch {
            '{' => fd += 1,
            '}' => {
                fd -= 1;
                if fd == 0 {
                    fn_end = fn_open + i;
                    break;
                }
            }
            _ => {}
        }
    }
    let body = &query_src[fn_open..=fn_end];
    assert!(
        body.len() > 2_000,
        "`for_each_inner`'s body brace-matched to {} bytes — the extraction \
         is wrong, not the function",
        body.len()
    );

    let mut wrappers = 0usize;
    let mut missing: Vec<String> = Vec::new();
    for v in &variants {
        let clean = v.as_str();
        if !clean.contains("Effect") {
            continue;
        }
        let Some(name) = clean
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .find(|w| w.chars().next().is_some_and(char::is_uppercase))
        else {
            continue;
        };
        wrappers += 1;
        if !body.contains(&format!("Effect::{name} ")) && !body.contains(&format!("Effect::{name}("))
        {
            missing.push(name.to_string());
        }
    }
    missing.sort();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "{} of {wrappers} `Effect` wrappers are missing from `for_each_inner`, \
         so every walker that falls through to it answers the fallback for \
         their whole subtree:\n  {}",
        missing.len(),
        missing.join("\n  ")
    );
    assert!(
        wrappers >= 120,
        "the wrapper extraction found only {wrappers} variants — it has gone \
         vacuous (the enum moved, or a `///` shape changed). It was 130 when \
         written."
    );
}

/// The **bare** half of `every_declared_target_slot_is_answerable`: a slot
/// declared as `Selector::Target(n)` / `PlayerRef::Target(n)`, with no filter
/// of its own anywhere in the tree.
///
/// The two gates above census `Selector::TargetFiltered` only, so a bare slot
/// was invisible to both — and a bare slot above 0 is unaimable by
/// construction: `auto_extra_distinct_slot_targets` breaks the moment
/// `target_filter_for_slot(slot)` is `None`, and `primary_target_filter`'s
/// fallback only ever answers slot 0. The slot then resolves to nothing:
/// `resolve_selector` gives an empty set, a `Value` over it reads 0, and
/// nothing is logged.
///
/// **Slot 0 is deliberately not gated.** A bare `Selector::Target(0)` is the
/// right shape for "any target" (Lightning Bolt) and 414 shipped cards use
/// it; `IMPLICIT_ANY_TARGET` / `IMPLICIT_CREATURE_TARGET` are the answer
/// there, and `an_any_target_burn_spell_offers_no_land` is its test.
///
/// Five cards failed the first run, three shapes. A bare `Target(1)` where
/// the printed card names a filter: Shifting Borders' second land, Hunter's
/// Edge's victim ("target creature you don't control"), Prismari Tideflame
/// (b171)'s opponent. And two bodies under `Effect::ApplyToTargets`, which
/// rebinds `ctx.targets` to ONE element per iteration — so every slot above 0
/// inside it is dead by construction: Curse of the Werefox's fight had no
/// defender (and its attacker was the opponent's creature), and Urgent
/// Necropsy ran one mode of four. Both are `OptionalTargets` now, which
/// declares declinable slots without rebinding.
#[test]
fn every_bare_target_slot_above_zero_is_aimable() {
    /// Slots reachable as a bare `Target(n)`, skipping the same nested and
    /// resolution-time bodies `declared_slots` skips.
    fn bare_slots(v: &Value, out: &mut Vec<u8>) {
        match v {
            Value::Object(map) => {
                if is_nested_ability(map) {
                    return;
                }
                for (k, inner) in map {
                    if RESOLUTION_TIME_TARGETING.contains(&k.as_str()) {
                        continue;
                    }
                    match (k.as_str(), inner) {
                        ("Target", Value::Number(n)) => {
                            if let Some(n) = n.as_u64() {
                                out.push(n as u8);
                            }
                        }
                        _ => bare_slots(inner, out),
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|x| bare_slots(x, out)),
            _ => {}
        }
    }

    let mut bad: Vec<String> = Vec::new();
    for factory in catalog::all_known_factories() {
        let def: CardDefinition = factory();
        let mut bodies: Vec<(&'static str, &crabomination::effect::Effect)> =
            vec![("spell", &def.effect)];
        for a in &def.activated_abilities {
            bodies.push(("activated", &a.effect));
        }
        for t in &def.triggered_abilities {
            bodies.push(("triggered", &t.effect));
        }
        for l in &def.loyalty_abilities {
            bodies.push(("loyalty", &l.effect));
        }
        for (kind, body) in bodies {
            let json = serde_json::to_value(body).expect("Effect serializes");
            let mut slots = Vec::new();
            bare_slots(&json, &mut slots);
            slots.sort_unstable();
            slots.dedup();
            for slot in slots.into_iter().filter(|s| *s > 0) {
                let mut modes = (0..8).map(Some).chain(std::iter::once(None));
                let answered = modes.any(|m| {
                    body.target_filter_for_slot_in_mode_kicked(slot, m, false).is_some()
                        || body.target_filter_for_slot_in_mode_kicked(slot, m, true).is_some()
                });
                if !answered {
                    bad.push(format!("{} ({kind}) slot {slot}", def.name));
                }
            }
        }
    }
    bad.sort();
    bad.dedup();
    assert!(
        bad.is_empty(),
        "{} effect bodies declare a bare target slot above 0 that no walker can aim, so the \
         slot resolves to nothing — give it a `Selector::TargetFiltered` with the printed \
         filter, or move it out of a wrapper that rebinds the target list:\n  {}",
        bad.len(),
        bad.join("\n  ")
    );
}

/// A "target player's graveyard / library" slot is a **player** slot.
///
/// `requires_target` walked `CardsInZone` / `TopOfLibrary` / `BottomOfLibrary`
/// for a `PlayerRef::Target`; `target_filter_for_slot` did not, so slot 0 came
/// back `None`, `primary_target_filter` fell through to the *card* filter
/// beside it, and Mudhole offered a **land permanent** for "target player"
/// (Drafna's Restoration an artifact) — a pick the `PlayerRef` cannot resolve,
/// so the spell did nothing. `selector_player_ref` is the one list both walks
/// read now.
#[test]
fn a_target_players_zone_is_a_player_slot() {
    use crabomination::card::SelectionRequirement as R;
    for def in [
        catalog::mudhole(),
        catalog::drafnas_restoration(),
    ] {
        assert_eq!(
            def.effect.target_filter_for_slot(0),
            Some(&R::Player),
            "{} targets a player's graveyard",
            def.name,
        );
        assert_eq!(def.effect.primary_target_filter(), Some(&R::Player), "{}", def.name);
    }
}

/// A slot-0 filter only a player can satisfy **is** a player slot, whatever
/// the effect's body does with the player it names.
///
/// `accepts_player_target` classifies by the body — `Effect::Move`,
/// `Effect::Attach`, `Effect::PumpPT` and friends are "permanent-targeting",
/// which is right for Regrowth and wrong for "return all artifacts target
/// player owns". So the enumerator dropped every player candidate and the
/// slot had **no** legal target at all: Mudhole, Hurkyl's Recall, River's
/// Rebuke, Arms of Hadar, Tsabo's Decree, Mogg Infestation, Jace's −1, the
/// seven "enchant player" Curses and twelve more enumerated ZERO targets on a
/// two-player board — uncastable, and nothing logged. Twenty-six bodies.
///
/// Both call sites already hold slot 0's filter (`req`), so they now OR
/// `SelectionRequirement::is_player_only` into the body's classification at no
/// extra walk. This asserts the end-to-end behaviour rather than the walker's
/// internals, because the internals are what was fooled.
#[test]
fn a_player_only_slot_zero_enumerates_a_player() {
    use crabomination::card::SelectionRequirement;
    use crabomination::game::two_player_game;
    use crabomination::game::types::Target;

    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::forest());

    let mut bad: Vec<String> = Vec::new();
    let mut covered = 0usize;
    for factory in catalog::all_known_factories() {
        let def: CardDefinition = factory();
        let mut bodies: Vec<(&'static str, &crabomination::effect::Effect)> =
            vec![("spell", &def.effect)];
        for a in &def.activated_abilities {
            bodies.push(("activated", &a.effect));
        }
        for t in &def.triggered_abilities {
            bodies.push(("triggered", &t.effect));
        }
        for l in &def.loyalty_abilities {
            bodies.push(("loyalty", &l.effect));
        }
        for (kind, body) in bodies {
            // A *bare* player face only: a conjunct condition
            // (`Player.and(CastSorceryThisTurn)` — Backdraft, Fire and
            // Brimstone, Wicked Akuba) is legitimately unsatisfiable on this
            // board, and building one board per condition would test the
            // conditions rather than the slot.
            if !body.target_filter_for_slot(0).is_some_and(|f| {
                matches!(
                    f,
                    SelectionRequirement::Player
                        | SelectionRequirement::OpponentPlayer
                        | SelectionRequirement::YouPlayer
                )
            }) {
                continue;
            }
            covered += 1;
            let legal = g.enumerate_legal_targets(body, 0);
            if !legal.iter().any(|t| matches!(t, Target::Player(_))) {
                bad.push(format!("{} ({kind})", def.name));
            }
        }
    }
    bad.sort();
    bad.dedup();
    assert!(
        bad.is_empty(),
        "{} bodies declare a player-only slot 0 and enumerate no player for it, so the slot has \
         no legal target at all:\n  {}",
        bad.len(),
        bad.join("\n  ")
    );
    // The population, asserted with the finding list: a gate that looks at
    // nothing reports nothing. It was 566 when written.
    assert!(
        covered >= 500,
        "the player-only slot-0 invariant is looking at only {covered} bodies — it has gone \
         vacuous. It was 566 when written; re-derive the shape before lowering this."
    );
}


/// CR 601.2c — a `PlayerRef` that reads a player **out of** a selector carries
/// that selector's target: "each player other than *target creature*'s
/// controller" aims at the creature. Three of the five such refs
/// (`EachPlayerExceptControllerOf`, `CombatDamagerController`,
/// `LastDamagerControllerOf`) were in none of the three walkers, so a target
/// under any of them read as absent and the spell went on the stack unaimed.
/// `player_ref_selector` is the one list all three read now; this pins every
/// variant in it, including the two that were always there.
#[test]
fn a_player_ref_that_reads_a_selector_carries_its_target() {
    use crabomination::card::SelectionRequirement as R;
    use crabomination::effect::{Effect, PlayerRef, Selector};

    let aimed = || std::sync::Arc::new(Selector::TargetFiltered { slot: 0, filter: R::Creature });
    let refs: Vec<(&str, PlayerRef)> = vec![
        ("OwnerOf", PlayerRef::OwnerOf(aimed())),
        ("ControllerOf", PlayerRef::ControllerOf(aimed())),
        ("EachPlayerExceptControllerOf", PlayerRef::EachPlayerExceptControllerOf(aimed())),
        ("CombatDamagerController", PlayerRef::CombatDamagerController(aimed())),
        ("LastDamagerControllerOf", PlayerRef::LastDamagerControllerOf(aimed())),
    ];
    for (name, who) in refs {
        // The census, through a bare `PlayerRef` field whose body targets
        // nothing — so the ref is the only thing that can answer.
        let fanned = Effect::EachPlayerDoes { who: who.clone(), body: Box::new(Effect::Noop) };
        assert!(
            fanned.requires_target(),
            "{name}: requires_target does not see the target under the player ref",
        );
        // Both filter walkers, through a selector-shaped field.
        let exiled = Effect::Exile { what: Selector::Player(who) };
        assert_eq!(
            exiled.target_filter_for_slot(0),
            Some(&R::Creature),
            "{name}: the slot walker leaves the target with no filter, so CR 608.2b \
             re-checks it against nothing",
        );
        assert_eq!(
            exiled.primary_target_filter(),
            Some(&R::Creature),
            "{name}: the aim walker leaves the target unfiltered",
        );
    }
}


/// CR 601.2c — the two walkers that must agree about a cast-time target slot.
///
/// `requires_target` is exhaustive (the compiler makes it name all 132 `Effect`
/// wrappers), so an arm there that recurses into an inner body is the
/// statement "a target in this body is chosen when the spell is cast".
/// `target_filter_for_slot_in_mode_kicked` is what the cast path then asks for
/// that slot's filter, and its fallback is `_ => None` — which
/// `check_target_legality` reads as the restrictive default, not as
/// "unfiltered". **Twenty-two wrappers were in the first walker and not the
/// second**, so a spell that nested a target under one of them declared a slot
/// it could never legally fill. Latent rather than shipped: no catalog card
/// nests one yet, which is why 19,547 tests were green.
/// `scripts/audit_target_walkers.py --check` gates the pairing from now on;
/// this pins the wrappers by hand so a rewrite of the audit cannot lose them.
#[test]
fn every_wrapper_the_census_recurses_into_surfaces_its_slot_filter() {
    use crabomination::card::SelectionRequirement as R;
    use crabomination::effect::{Effect, PlayerRef, Selector};

    let aimed = || Effect::Destroy {
        what: Selector::TargetFiltered { slot: 0, filter: R::Creature },
    };
    let b = |e: Effect| Box::new(e);
    let noop = || Box::new(Effect::Noop);
    let me = || PlayerRef::You;

    let cases: Vec<(&str, Effect)> = vec![
        ("FlipCoinBy", Effect::FlipCoinBy {
            flipper: me(), on_heads: b(aimed()), on_tails: noop(),
        }),
        ("EachPlayerFlipsCoin", Effect::EachPlayerFlipsCoin {
            who: me(), on_heads: b(aimed()), on_tails: noop(),
        }),
        ("FlipCoinsChooseCount", Effect::FlipCoinsChooseCount {
            max: 3, per_win: b(aimed()), per_loss: noop(), all_won: noop(),
            all_won_min: 1, stop_on_loss: false,
        }),
        ("FlipUntilLoss", Effect::FlipUntilLoss { per_win: b(aimed()) }),
        ("EachPlayerChoosesNumberHighestLoses", Effect::EachPlayerChoosesNumberHighestLoses {
            max: 3, on_you_win: b(aimed()),
        }),
        ("MayPayRepeatedly", Effect::MayPayRepeatedly {
            who: me(), description: String::new(),
            mana_cost: crabomination::mana::ManaCost::new(vec![]), body: b(aimed()),
        }),
        ("AtNextEndStep", Effect::AtNextEndStep { body: b(aimed()) }),
        ("AtYourNextUpkeep", Effect::AtYourNextUpkeep { body: b(aimed()) }),
        ("ChooseSector", Effect::ChooseSector { body: b(aimed()) }),
        ("RevealUntilNonlandThen", Effect::RevealUntilNonlandThen { then: b(aimed()), any_order: true }),
        ("ChooseCreatureTypeThen", Effect::ChooseCreatureTypeThen {
            who: me(), then: b(aimed()),
        }),
        ("EachPlayerChoosesCreatureTypeThen",
            Effect::EachPlayerChoosesCreatureTypeThen { then: b(aimed()), per_player: false }),
        ("RevealDrawnCardThenIf", Effect::RevealDrawnCardThenIf {
            filter: R::Creature, then: b(aimed()),
        }),
        ("EachPlayerMayExileAnyNumberFromGraveyard",
            Effect::EachPlayerMayExileAnyNumberFromGraveyard { then: b(aimed()) }),
        ("LookTopMayBottomAllElse", Effect::LookTopMayBottomAllElse {
            who: None, count: crabomination::effect::Value::Const(1),
            then: b(aimed()), else_: noop(),
        }),
        ("EscalatingThisTurn", Effect::EscalatingThisTurn { modes: vec![aimed()] }),
        ("DiscardUnlessPutCardOnTop", Effect::DiscardUnlessPutCardOnTop {
            who: me(), then: b(aimed()),
        }),
        ("MayExileFromGraveyardElse", Effect::MayExileFromGraveyardElse {
            who: me(), otherwise: b(aimed()),
        }),
        ("VillainousChoice", Effect::VillainousChoice {
            who: Selector::Player(me()), option_a: b(aimed()), option_b: noop(),
        }),
    ];

    for (name, effect) in cases {
        assert!(
            effect.requires_target(),
            "{name}: the census does not see the target — this case no longer tests anything",
        );
        assert_eq!(
            effect.target_filter_for_slot(0),
            Some(&R::Creature),
            "{name}: the census declares a cast-time slot 0 the slot walker cannot filter, so \
             `check_target_legality` rejects every target the spell should accept",
        );
    }
}

/// CR 613.5 layer 5 — the *fourth* parallel walk in this family: the printed
/// fast path in front of the requirement walker (`printed_requirement` vs
/// `evaluate_requirement_static_on`). Its creature-type and land-type arms
/// defer to the walker when a layer change is in scope; its colour arm did
/// not, and answered off the printed line unconditionally.
///
/// Darkest Hour makes every creature black. The walker says a Grizzly Bears
/// is black; the fast path said it was green only, so a "destroy target black
/// creature" enumerated no target at all — caught by the `debug_assert_eq!`
/// that ties the two, on a four-seat pod board with a Sram, Senior Edificer
/// something had turned red.
#[test]
fn a_layer_5_colour_change_reaches_the_printed_fast_path() {
    use crabomination::card::SelectionRequirement as R;
    use crabomination::effect::{Effect, shortcut::target_filtered};
    use crabomination::game::{Target, two_player_game};
    use crabomination::mana::Color;

    let black_creature = || Effect::DestroyNoRegen {
        what: target_filtered(R::Creature.and(R::HasColor(Color::Black))),
    };
    let mut g = two_player_game();
    let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    assert_eq!(
        g.auto_target_for_effect(&black_creature(), 0),
        None,
        "a green Bears is not a legal target for a black-only removal",
    );

    g.add_card_to_battlefield(0, catalog::darkest_hour());
    assert_eq!(
        g.auto_target_for_effect(&black_creature(), 0),
        Some(Target::Permanent(bears)),
        "Darkest Hour makes it black, and the enumerator has to see that",
    );
}

/// CR 601.2c — the printed word "**another**" between two target slots. Two
/// separate instances of "target" on one object may otherwise name the same
/// thing, so the restriction has to live in the filter:
/// `SelectionRequirement::OtherThanTargetSlot(n)` reads the slot vector the
/// cast and activation validators stamp into `target_slots_scratch`, the same
/// way `SameControllerAsTargetSlot` does.
mod another_target {
    use crabomination::card::{CardDefinition, CardType, SelectionRequirement as R};
    use crabomination::catalog;
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::*;
    use crabomination::mana::Color;

    fn bear(name: &'static str) -> CardDefinition {
        CardDefinition {
            name,
            card_types: vec![CardType::Creature],
            power: 2,
            toughness: 2,
            ..Default::default()
        }
    }

    /// Cone of Flame: "1 damage to any target, 2 damage to **another** target,
    /// and 3 damage to **a third** target." One creature cannot eat all six.
    #[test]
    fn cr_601_2c_cone_of_flame_rejects_one_object_in_three_slots() {
        let mut g = two_player_game();
        let only = g.add_card_to_battlefield(1, bear("Lonely Bear"));
        let id = g.add_card_to_hand(0, catalog::cone_of_flame());
        g.players[0].mana_pool.add(Color::Red, 2);
        g.players[0].mana_pool.add_colorless(3);
        let r = g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(Target::Permanent(only)),
            additional_targets: vec![Target::Permanent(only), Target::Permanent(only)],
            mode: None,
            x_value: None,
        });
        assert!(r.is_err(), "three slots on one object must be rejected: {r:?}");
        assert!(g.players[0].hand.iter().any(|c| c.id == id), "and the spell goes back to hand");
    }

    /// CR 601.2c, the two-slot shape, which is the commonest one in this
    /// class: "target creature gets +2/+2. **Another** target creature gets
    /// -2/-2." One creature in both slots would be a legal pick that nets to
    /// nothing, and the auto-targeter had no preference against it.
    #[test]
    fn cr_601_2c_a_two_slot_pump_rejects_one_object_in_both() {
        let mut g = two_player_game();
        let only = g.add_card_to_battlefield(1, bear("Lonely Bear"));
        let id = g.add_card_to_hand(0, catalog::consume_strength());
        g.players[0].mana_pool.add(Color::Black, 1);
        g.players[0].mana_pool.add(Color::Green, 1);
        g.players[0].mana_pool.add_colorless(1);
        let r = g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(Target::Permanent(only)),
            additional_targets: vec![Target::Permanent(only)],
            mode: None,
            x_value: None,
        });
        assert!(r.is_err(), "both slots on one creature must be rejected: {r:?}");

        // Two different creatures is the legal cast, so the rejection above
        // is the word "another" and not the spell.
        let other = g.add_card_to_battlefield(1, bear("Second Bear"));
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(Target::Permanent(only)),
            additional_targets: vec![Target::Permanent(other)],
            mode: None,
            x_value: None,
        })
        .expect("two distinct creatures are legal");
    }

    /// And the nested shape: Setessan Tactics grants "{T}: this creature
    /// fights **another** target creature", where "another" is other than the
    /// creature holding the granted ability — its source, not a sibling slot.
    /// Without it the creature was a legal target for its own fight.
    #[test]
    fn cr_601_2c_a_granted_fight_cannot_name_its_own_source() {
        let mut g = two_player_game();
        let fighter = g.add_card_to_battlefield(0, bear("Striver"));
        let prey = g.add_card_to_battlefield(1, bear("Prey"));
        g.clear_sickness(fighter);
        let id = g.add_card_to_hand(0, catalog::setessan_tactics());
        g.players[0].mana_pool.add(Color::Green, 1);
        g.players[0].mana_pool.add_colorless(1);
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(Target::Permanent(fighter)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("strive for one target");
        drain_stack(&mut g);

        // The granted ability is the fighter's only activated one.
        let self_fight = g.perform_action(GameAction::ActivateAbility {
            card_id: fighter,
            ability_index: 0,
            target: Some(Target::Permanent(fighter)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        });
        assert!(self_fight.is_err(), "a creature cannot fight itself: {self_fight:?}");
        g.perform_action(GameAction::ActivateAbility {
            card_id: fighter,
            ability_index: 0,
            target: Some(Target::Permanent(prey)),
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .expect("another creature is the legal target");
    }

    /// The same cast with three different objects is legal, so the rejection
    /// above is the word "another" and not the spell.
    #[test]
    fn cr_601_2c_cone_of_flame_takes_three_different_targets() {
        let mut g = two_player_game();
        let a = g.add_card_to_battlefield(1, bear("Bear A"));
        let b = g.add_card_to_battlefield(1, bear("Bear B"));
        let c = g.add_card_to_battlefield(1, bear("Bear C"));
        let id = g.add_card_to_hand(0, catalog::cone_of_flame());
        g.players[0].mana_pool.add(Color::Red, 2);
        g.players[0].mana_pool.add_colorless(3);
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(Target::Permanent(a)),
            additional_targets: vec![Target::Permanent(b), Target::Permanent(c)],
            mode: None,
            x_value: None,
        })
        .expect("three distinct targets are legal");
        drain_stack(&mut g);
        assert!(g.battlefield_find(b).is_none(), "2 damage kills a 2/2");
        assert!(g.battlefield_find(c).is_none(), "3 damage kills a 2/2");
    }

    /// Fiend Hunter: "When this creature enters, you may exile **another**
    /// target creature." Without the word it was a legal target for itself,
    /// and exiling itself is the leave-the-battlefield trigger that returns
    /// it — an ETB loop on an empty board.
    #[test]
    fn cr_601_2c_fiend_hunter_is_not_its_own_target() {
        let mut g = two_player_game();
        let fh = g.add_card_to_battlefield(0, catalog::fiend_hunter());
        g.fire_self_etb_triggers(fh, 0);
        drain_stack(&mut g);
        assert!(g.battlefield_find(fh).is_some(), "the Hunter stays on the battlefield");
        assert!(g.exile.is_empty(), "and nothing is exiled");
    }

    /// The auto-picker enforces it too, not only the validator: before this it
    /// merely *preferred* an unpicked permanent (`already_picked`), so a board
    /// with one legal object handed the same one to both slots and the cast
    /// that followed was rejected.
    #[test]
    fn cr_601_2c_the_auto_picker_will_not_fill_two_slots_with_one_object() {
        let mut g = two_player_game();
        let eff = Effect::Seq(vec![
            Effect::Tap {
                what: Selector::TargetFiltered { slot: 0, filter: R::Creature },
            },
            Effect::Untap {
                what: Selector::TargetFiltered {
                    slot: 1,
                    filter: R::Creature.and(R::OtherThanTargetSlot(0)),
                },
                up_to: None,
            },
        ]);
        let only = g.add_card_to_battlefield(0, bear("Lonely Bear"));
        let (slot0, extra) = g.auto_targets_for_effect_all_slots(&eff, 0, None);
        assert_eq!(slot0, Some(Target::Permanent(only)));
        assert!(extra.is_empty(), "one object cannot fill the second slot: {extra:?}");

        g.add_card_to_battlefield(0, bear("Second Bear"));
        let (slot0, extra) = g.auto_targets_for_effect_all_slots(&eff, 0, None);
        assert_eq!(extra.len(), 1, "two objects fill both slots");
        assert_ne!(Some(extra[0].clone()), slot0, "and they are different objects");
    }

    /// An **activated** ability's slots are stamped too — the cast path had
    /// `target_slots_scratch` and the activation path did not, so a
    /// two-target activated "another" (Simic Guildmage's counter move) was
    /// validated against an empty vector and accepted one creature twice.
    #[test]
    fn cr_601_2c_an_activated_ability_stamps_its_slots() {
        use crabomination::card::CounterType;
        let mut g = two_player_game();
        let mage = g.add_card_to_battlefield(0, catalog::simic_guildmage());
        g.clear_sickness(mage);
        let from = g.add_card_to_battlefield(0, bear("Counter Bear"));
        g.battlefield_find_mut(from)
            .expect("on the battlefield")
            .add_counters(CounterType::PlusOnePlusOne, 1);
        g.players[0].mana_pool.add(Color::Green, 1);
        g.players[0].mana_pool.add_colorless(1);
        let r = g.perform_action(GameAction::ActivateAbility {
            card_id: mage,
            ability_index: 0,
            target: Some(Target::Permanent(from)),
            additional_targets: vec![Target::Permanent(from)],
            x_value: None,
            mode: None,
        });
        assert!(r.is_err(), "one creature cannot be both slots: {r:?}");
    }
}

/// CR 506.2 / 508.1a — "defending player" is *one* seat, which only a pod can
/// tell apart from "an opponent".
mod defending_player {
    use crabomination::card::{CardDefinition, CardType, SelectionRequirement as R};
    use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};
    use crabomination::game::*;

    fn bear(name: &'static str) -> CardDefinition {
        CardDefinition {
            name,
            card_types: vec![CardType::Creature],
            power: 2,
            toughness: 2,
            ..Default::default()
        }
    }

    /// At four seats, attacking one opponent makes exactly that seat the
    /// defending player: a creature the *other* two opponents control is not
    /// "defending player controls", though it is "an opponent controls".
    #[test]
    fn controlled_by_defending_player_is_one_seat_of_three() {
        let mut g = multi_player_game(4);
        let attacker = g.add_card_to_battlefield(0, bear("Attacker"));
        let theirs = g.add_card_to_battlefield(1, bear("Defender's Bear"));
        let bystander = g.add_card_to_battlefield(2, bear("Bystander's Bear"));
        g.clear_sickness(attacker);
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![Attack {
            attacker,
            target: AttackTarget::Player(1),
        }]))
        .expect("seat 0 attacks seat 1");

        let ask = |id| {
            g.evaluate_requirement_static(
                &R::Creature.and(R::ControlledByDefendingPlayer),
                &Target::Permanent(id),
                0,
                Some(attacker),
            )
        };
        assert!(ask(theirs), "seat 1 is the defending player");
        assert!(!ask(bystander), "seat 2 is an opponent but is NOT defending");
        // The atom it replaces cannot tell them apart, which is the bug.
        let opp = |id| {
            g.evaluate_requirement_static(
                &R::Creature.and(R::ControlledByOpponent),
                &Target::Permanent(id),
                0,
                Some(attacker),
            )
        };
        assert!(opp(theirs) && opp(bystander), "`an opponent controls` takes both");
    }

    /// False outside combat and false for a source that is not attacking —
    /// the clause has no defending player to name.
    #[test]
    fn controlled_by_defending_player_is_false_when_the_source_is_not_attacking() {
        let mut g = multi_player_game(4);
        let idle = g.add_card_to_battlefield(0, bear("Idle"));
        let theirs = g.add_card_to_battlefield(1, bear("Their Bear"));
        assert!(
            !g.evaluate_requirement_static(
                &R::ControlledByDefendingPlayer,
                &Target::Permanent(theirs),
                0,
                Some(idle),
            ),
            "nobody is attacking, so nobody is the defending player",
        );
    }
}

/// An optional ("up to one") slot whose filter says "you control" names the
/// caster's side outright, whatever the effect reads as: the picker would
/// not spend an optional slot on its own permanent under an `Attach`, which
/// it classes as hostile (a Curse / Pacifism), so "attach up to one target
/// Equipment you control" was never filled.
#[test]
fn an_optional_you_control_slot_is_filled_on_your_side() {
    use crabomination::card::{ArtifactSubtype, SelectionRequirement as R};
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::types::Target;
    let mut g = crabomination::game::two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::bonesplitter());
    g.add_card_to_battlefield(1, catalog::bonesplitter());
    let eff = Effect::OptionalTargets {
        min: 0,
        body: Box::new(Effect::Attach {
            what: Selector::TargetFiltered {
                slot: 0,
                filter: R::HasArtifactSubtype(ArtifactSubtype::Equipment).and(R::ControlledByYou),
            },
            to: Selector::This,
        }),
    };
    let (slot0, _) = g.auto_targets_for_effect_all_slots(&eff, 0, None);
    assert_eq!(slot0, Some(Target::Permanent(sword)));
}

/// CR 509.1b / 509.1c — every "can't be blocked [except] by [filter]" a card
/// grants is read by `can_block_attacker_computed`'s block-filter walker,
/// which answers "doesn't match" for a leaf it can't read: The Black Gate's
/// seat-bound filter never restricted a block that way. Each filter leaf in
/// the catalog must be one the walker reads (keep `READ` in step with
/// `blocker_matches_block_filter`).
#[test]
fn every_block_filter_leaf_is_read_by_the_block_walker() {
    const KEYWORDS: &[&str] =
        &["CantBeBlockedBy", "CantBeBlockedExceptBy", "CantBeBlockedExceptByWhilePowerAtMost"];
    const READ: &[&str] = &[
        "And", "Any", "Artifact", "Colorless", "ControlledByMonarch", "ControlledBySeat", "Creature",
        "Enchantment", "FaceDown", "HasArtifactSubtype", "HasCardType", "HasColor", "HasCreatureType", "HasKeyword",
        "HasModular", "HasMutate", "HasNoAbilities", "HasSupertype", "HasToxic", "IsEnchanted", "IsToken", "Land", "Monocolored", "Not",
        "NotToken", "Or", "Permanent", "PowerAtLeast", "PowerAtMost", "ToughnessAtLeast",
        "ToughnessAtMost", "ToughnessGreaterThanPower", "PowerToughnessUnequal",
    ];
    /// The requirement's leaf tags, not descending into a leaf's payload.
    fn leaves(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::String(s) => out.push(s.clone()),
            Value::Object(m) => {
                for (k, inner) in m {
                    out.push(k.clone());
                    if matches!(k.as_str(), "And" | "Or" | "Not") {
                        match inner {
                            Value::Array(items) => items.iter().for_each(|i| leaves(i, out)),
                            other => leaves(other, out),
                        }
                    }
                }
            }
            _ => {}
        }
    }
    fn walk(v: &Value, bad: &mut Vec<String>, seen: &mut usize) {
        match v {
            Value::Object(m) => {
                for (k, inner) in m {
                    if KEYWORDS.contains(&k.as_str()) {
                        *seen += 1;
                        let filter = match inner {
                            Value::Array(a) => a.last().cloned().unwrap_or(Value::Null),
                            other => other.clone(),
                        };
                        let mut ls = Vec::new();
                        leaves(&filter, &mut ls);
                        bad.extend(ls.into_iter().filter(|l| !READ.contains(&l.as_str())));
                    } else {
                        walk(inner, bad, seen);
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|i| walk(i, bad, seen)),
            _ => {}
        }
    }
    let mut bad: Vec<String> = Vec::new();
    let mut seen = 0usize;
    for factory in catalog::all_known_factories() {
        let def: CardDefinition = factory();
        let json = serde_json::to_value(&def).expect("CardDefinition serializes");
        let mut found = Vec::new();
        walk(&json, &mut found, &mut seen);
        bad.extend(found.into_iter().map(|l| format!("{} reads `{l}`", def.name)));
    }
    bad.sort();
    bad.dedup();
    assert!(seen >= 30, "the walk found only {seen} block filters — the serde tags moved");
    assert!(bad.is_empty(), "block filters with a leaf the walker can't read:\n  {}", bad.join("\n  "));
}

/// CR 700.2b / 601.2c — a "choose N" body binds one target slot per picked
/// targeting mode, in pick order; each slot must answer in the slot walker,
/// which is what the trigger push and CR 608.2b read. A picked mode whose arm
/// was missing returned `None` for its slot and the push fell back to mode
/// order (Bumi's earthbend slot took the scry's player).
#[test]
fn every_choose_n_targeting_pick_has_a_slot_filter() {
    use crabomination::effect::Effect;
    let mut bad: Vec<String> = Vec::new();
    let mut covered = 0usize;
    for factory in catalog::all_known_factories() {
        let def: CardDefinition = factory();
        let bodies = std::iter::once(&def.effect)
            .chain(def.activated_abilities.iter().map(|a| &a.effect))
            .chain(def.loyalty_abilities.iter().map(|l| &l.effect))
            .chain(def.triggered_abilities.iter().map(|t| &t.effect));
        for body in bodies {
            let Effect::ChooseN { picks, modes, .. } = body else { continue };
            let targeting = picks.iter().filter(|&&i| modes.get(i as usize).is_some_and(|m| m.requires_target())).count();
            for slot in 0..targeting {
                covered += 1;
                if body.target_filter_for_slot(slot as u8).is_none() {
                    bad.push(format!("{} slot {slot}", def.name));
                }
            }
        }
    }
    bad.sort();
    bad.dedup();
    assert!(bad.is_empty(), "{} ChooseN slots with no filter:\n  {}", bad.len(), bad.join("\n  "));
    assert!(covered >= 20, "only {covered} ChooseN slots — the invariant has gone vacuous");
}


/// CR 608.2b — a body that aims at a *player* in slot 0 (`primary_target_filter`
/// answers `Player`) must have that slot answer in the slot walker, which is
/// what re-checks it on resolution and validates a submitted target. Hymn to
/// Tourach's `Discard { who: Target(0) }` aimed at a player and was never
/// re-checked (a target player gaining hexproof didn't stop it), and ~80
/// sibling bodies with it. The two exceptions name their slot only where it
/// can't be one: Probe's is kicker-only (unkicked it has none), Tithe's sits
/// inside an `If`'s land-count predicate.
#[test]
fn every_player_aimed_slot_zero_is_rechecked() {
    use crabomination::card::SelectionRequirement;
    const NOT_A_CHECKED_SLOT: [&str; 2] = ["Probe", "Tithe"];
    let mut bad: Vec<String> = Vec::new();
    let mut covered = 0usize;
    for factory in catalog::all_known_factories() {
        let def: CardDefinition = factory();
        if NOT_A_CHECKED_SLOT.contains(&def.name) {
            continue;
        }
        let bodies = std::iter::once(&def.effect)
            .chain(def.activated_abilities.iter().map(|a| &a.effect))
            .chain(def.loyalty_abilities.iter().map(|l| &l.effect));
        for body in bodies {
            if !body.requires_target() || body.primary_target_filter() != Some(&SelectionRequirement::Player) {
                continue;
            }
            covered += 1;
            if body.target_filter_for_slot(0).is_none() {
                let json = serde_json::to_value(body).expect("Effect serializes");
                let root = match &json {
                    Value::Object(o) => o.keys().next().cloned().unwrap_or_default(),
                    _ => "?".to_string(),
                };
                bad.push(format!("Effect::{root} — {}", def.name));
            }
        }
    }
    bad.sort();
    bad.dedup();
    assert!(bad.is_empty(), "{} player-aimed bodies CR 608.2b never re-checks:\n  {}", bad.len(), bad.join("\n  "));
    assert!(covered >= 300, "only {covered} player-aimed bodies — the invariant has gone vacuous");
}

/// CR 601.2c / 608.2b — Hymn to Tourach's slot is a player: a permanent is
/// rejected as it's cast, and a target player who gains hexproof in response
/// (Leyline of Sanctity enters) discards nothing.
#[test]
fn cr_601_2c_hymn_targets_only_a_player() {
    use crabomination::game::types::{GameAction, Target};
    use crabomination::game::{drain_stack, two_player_game};
    let mut g = two_player_game();
    g.priority.player_with_priority = 0;
    for _ in 0..3 {
        g.add_card_to_hand(1, catalog::island());
    }
    let hymn = g.add_card_to_hand(0, catalog::hymn_to_tourach());
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 2);
    // CR 601.2c — the slot is a player: a permanent is not a legal target. The
    // slot walker had no filter here, so the cast validator accepted one.
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    assert!(
        g.perform_action(GameAction::CastSpell {
            card_id: hymn,
            target: Some(Target::Permanent(bear)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .is_err(),
        "Hymn can't target a creature"
    );
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: hymn,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast Hymn");
    g.add_card_to_battlefield(1, catalog::leyline_of_sanctity());
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), 3, "the hexproof player discards nothing");
}

/// CR 115.1 / 601.2c — a body that names a cast-time target anywhere (a bare
/// `Target(n)` or a `TargetFiltered`, outside resolution-time bodies) says
/// `requires_target`, or the bot casts it with no target at all: the census
/// walked `Selector` and `Value` by hand and missed `CreaturesBlockedByThisTurn`
/// (Glyph of Doom, Glyph of Reincarnation) and `GreatestManaValueControlledMatching`
/// (Juxtapose). Both walks now read one exhaustive `selector_parts` /
/// `value_parts` list. Modal roots name targets per mode and are skipped;
/// triggers are skipped (an event-bound `Target(0)` is the damaged player).
#[test]
fn every_body_naming_a_cast_time_target_requires_one() {
    use crabomination::card::SelectionRequirement as R;
    /// Bodies whose `Target(0)` is bound when they run, not at cast: an
    /// accepting / voting / oath-chosen player, a replacement or delayed
    /// trigger's own pick, a haunt trigger, an uncast penalty.
    const BOUND_LATER: &[&str] = &[
        "PlayersMayAccept",
        "OathCatchUp",
        "ReplaceYourNextDrawThisTurn",
        "WheneverCardEntersOpponentGraveyardThisTurn",
        "SecretCouncilPermanentVote",
        "HauntCreature",
        "uncast_penalty",
    ];
    const MODAL: &[&str] = &[
        "ChooseMode", "ChooseModesCast", "ChooseN", "Escalate", "Spree", "Tiered",
        "ChooseModesByPoints", "ChooseUnchosenMode", "ChooseUnchosenModeThisTurn",
    ];
    fn names_target(v: &Value) -> bool {
        match v {
            Value::Object(map) => {
                if is_nested_ability(map) {
                    return false;
                }
                map.iter().any(|(k, inner)| {
                    if k == "Target" || k == "TargetFiltered" {
                        return true;
                    }
                    if RESOLUTION_TIME_TARGETING.contains(&k.as_str())
                        || BOUND_LATER.contains(&k.as_str())
                        || captures_a_non_target(k, inner)
                    {
                        return false;
                    }
                    names_target(inner)
                })
            }
            Value::Array(items) => items.iter().any(names_target),
            _ => false,
        }
    }
    let mut bad: Vec<String> = Vec::new();
    for factory in catalog::all_known_factories() {
        let def: CardDefinition = factory();
        let mut bodies: Vec<(&'static str, &crabomination::effect::Effect)> = Vec::new();
        if def.is_instant() || def.is_sorcery() {
            bodies.push(("spell", &def.effect));
        }
        bodies.extend(def.activated_abilities.iter().map(|a| ("activated", &a.effect)));
        bodies.extend(def.loyalty_abilities.iter().map(|l| ("loyalty", &l.effect)));
        for (kind, body) in bodies {
            let json = serde_json::to_value(body).expect("Effect serializes");
            let root = match &json {
                Value::Object(m) => m.keys().next().cloned().unwrap_or_default(),
                _ => continue,
            };
            if MODAL.contains(&root.as_str()) || body.requires_target() || !names_target(&json) {
                continue;
            }
            bad.push(format!("Effect::{root} — {} ({kind})", def.name));
        }
    }
    bad.sort();
    bad.dedup();
    assert!(bad.is_empty(), "{} bodies name a cast-time target the census misses:\n  {}", bad.len(), bad.join("\n  "));
    // The three cards that motivated it aim where their text says.
    let wall = R::Creature.and(R::HasCreatureType(crabomination::card::CreatureType::Wall));
    for name in ["Glyph of Doom", "Glyph of Reincarnation"] {
        let def = catalog::lookup_by_name(name).expect("in the catalog");
        assert!(def.effect.requires_target(), "{name} targets a Wall");
        assert_eq!(def.effect.target_filter_for_slot(0), Some(&wall), "{name}: slot 0 is a Wall creature");
    }
    let jux = catalog::lookup_by_name("Juxtapose").expect("in the catalog");
    assert!(jux.effect.requires_target(), "Juxtapose targets a player");
    assert_eq!(jux.effect.target_filter_for_slot(0), Some(&R::Player));
}
