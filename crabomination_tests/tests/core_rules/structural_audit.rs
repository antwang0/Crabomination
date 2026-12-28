//! Whole-catalog structural audit as a test: no shipped card may carry a
//! triggered / activated / loyalty ability whose effect resolves to nothing.
//!
//! Dead abilities are real bugs — the engine puts an empty object on the
//! stack and burns a priority round for an ability real Magic doesn't have.
//! Three shipped cards had one (Magosi and Oran-Rief via a `tapped_etb_land`
//! helper that emitted `etb(Noop)`; Annie Joins Up via a filler
//! `legend_enters(Noop)`), and nothing caught them until someone re-ran
//! `audit_incomplete` by hand. This is that auditor's pass 1, wired into the
//! suite so the class can't come back silently.
//!
//! Dead *modes* are gated too, but against an allowlist
//! ([`crabomination::audit::REVIEWED_DEAD_MODES`]) rather than outright: a
//! `Noop` arm is also the idiom for "you may … (or decline)", so it needs a
//! reviewer's judgement once — and then it needs to stop costing that
//! judgement every run. Before the allowlist the auditor reported exactly one
//! card forever, so the only signal a *new* dead mode gave was a count going
//! from 1 to 2 in a report nobody diffs.

use crabomination::audit::{DeadCapability, dead_capabilities};
use crabomination::catalog::all_known_factories;
use std::collections::HashSet;
use crabomination::game::*;

#[test]
fn no_shipped_card_has_a_dead_ability() {
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut bad: Vec<String> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        for f in dead_capabilities(&def) {
            if matches!(f, DeadCapability::Ability { .. }) {
                bad.push(format!("{}: {f}", def.name));
            }
        }
    }
    bad.sort();
    assert!(
        bad.is_empty(),
        "{} card(s) ship an ability that resolves to nothing — either give it \
         its printed effect or stop emitting the ability:\n  {}",
        bad.len(),
        bad.join("\n  "),
    );
}

/// The mode half, gated against the reviewed list — in both directions.
///
/// Forwards: a card that grows a dead mode fails here by name, so the
/// reviewer decides once instead of the auditor asking forever. Backwards: an
/// entry whose card no longer *has* a dead mode fails too. Without that, a
/// list entry outlives the thing it excused and silently licenses the next
/// dead mode on the same card — an allowlist that cannot go stale is the
/// only kind worth having.
#[test]
fn every_dead_mode_is_one_a_reviewer_signed_off() {
    use crabomination::audit::REVIEWED_DEAD_MODES;

    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut found: Vec<(&'static str, String)> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        for f in dead_capabilities(&def) {
            if matches!(f, DeadCapability::Mode { .. }) {
                found.push((def.name, f.to_string()));
            }
        }
    }
    found.sort();

    let reviewed: HashSet<&str> = REVIEWED_DEAD_MODES.iter().map(|(n, _)| *n).collect();
    let unreviewed: Vec<String> = found
        .iter()
        .filter(|(name, _)| !reviewed.contains(name))
        .map(|(name, f)| format!("{name}: {f}"))
        .collect();
    assert!(
        unreviewed.is_empty(),
        "{} card(s) have a mode that resolves to nothing and nobody has said \
         which kind it is. If the arm is a missing primitive, implement it. If \
         it is the printed \"you may … (or decline)\", add the card to \
         `crabomination::audit::REVIEWED_DEAD_MODES` with the printed text \
         that makes the empty arm correct:\n  {}",
        unreviewed.len(),
        unreviewed.join("\n  "),
    );

    let live: HashSet<&str> = found.iter().map(|(name, _)| *name).collect();
    let stale: Vec<&str> =
        REVIEWED_DEAD_MODES.iter().map(|(n, _)| *n).filter(|n| !live.contains(n)).collect();
    assert!(
        stale.is_empty(),
        "{} entr(ies) in `REVIEWED_DEAD_MODES` name a card with no dead mode \
         any more — the arm was implemented, or the card was renamed or \
         dropped. Remove them, or they will excuse the next dead mode on that \
         card:\n  {}",
        stale.len(),
        stale.join("\n  "),
    );
}

/// The carve-out the audit relies on: an activated ability whose cost moves
/// the source is complete with an empty resolution effect. Circling Vultures
/// ("You may discard this any time you could cast an instant") is the live
/// example — pin it so a future tightening of `ability_is_cost_only` fails
/// here rather than turning the test above into a false alarm.
#[test]
fn cost_only_abilities_are_not_dead() {
    let vultures = crabomination::catalog::circling_vultures();
    assert!(
        vultures.activated_abilities.iter().any(|a| a.discard_self_cost),
        "Circling Vultures still has its discard-self ability",
    );
    assert_eq!(dead_capabilities(&vultures), Vec::new());
}

/// No shipped card "does nothing": no instant or sorcery that resolves to
/// nothing, no non-creature permanent with no text, no planeswalker without
/// loyalty abilities. This was the `audit_stubs` binary, run by hand; it read
/// 0 flagged from 2026-08-14 on (59 before, every one a false positive from a
/// stale carrier list), so the zero is now asserted.
#[test]
fn no_shipped_card_is_a_blank_stub() {
    use crabomination::audit::stub_kind;

    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut bad: Vec<String> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        if let Some(kind) = stub_kind(&def) {
            bad.push(format!("{}: {kind}", def.name));
        }
    }
    bad.sort();
    assert!(
        bad.is_empty(),
        "{} card(s) do nothing — give each its printed text, or, if the text \
         lives in a `CardDefinition` field `def_has_any_ability` doesn't list, \
         add that field there:\n  {}",
        bad.len(),
        bad.join("\n  "),
    );
}

/// One representative per carrier family. Each of these was flagged as a
/// blank permanent before `def_has_any_ability` learned its field, and each
/// is a shipped card with real text — so a regression here means the audit
/// has started lying about the catalog again.
#[test]
fn blank_permanent_check_knows_every_carrier_field() {
    use crabomination::audit::{def_has_any_ability, stub_kind};
    use crabomination::catalog;

    type Factory = fn() -> crabomination::card::CardDefinition;
    let cases: &[(&str, Factory)] = &[
        ("saga_chapters", catalog::history_of_benalia),
        ("room", catalog::bottomless_pool_locker_room),
        ("enter_modes", catalog::barrensteppe_siege),
        ("enters_as_copy", catalog::copy_enchantment),
        ("state_trigger", catalog::veiled_crocodile),
    ];
    for (field, factory) in cases {
        let def = factory();
        assert!(
            def_has_any_ability(&def),
            "{} carries its text in `{field}` and reads as blank",
            def.name
        );
        assert_eq!(stub_kind(&def), None, "{} is flagged as a stub but is fully implemented", def.name);
    }
}

/// The other half of the contract: a genuinely blank permanent is still
/// caught. Built by hand rather than taken from the catalog, so the test
/// keeps meaning if every real stub is fixed.
#[test]
fn a_permanent_with_no_text_at_all_is_still_flagged() {
    let blank = crabomination::card::CardDefinition {
        name: "Test Blank",
        card_types: vec![crabomination::card::CardType::Enchantment],
        ..Default::default()
    };
    assert_eq!(crabomination::audit::stub_kind(&blank), Some("BLANK PERMANENT (no abilities)"));
}

/// The two helpers that used to emit a filler trigger now emit none.
#[test]
fn tapped_etb_lands_without_an_etb_effect_have_no_trigger() {
    for def in [
        crabomination::catalog::magosi_the_waterveil(),
        crabomination::catalog::oran_rief_the_vastwood(),
        crabomination::catalog::annie_joins_up(),
    ] {
        assert!(
            def.triggered_abilities.iter().all(|t| !matches!(
                serde_json::to_value(&t.effect).as_ref(),
                Ok(serde_json::Value::String(s)) if s == "Noop"
            )),
            "{} still carries an empty triggered ability",
            def.name,
        );
    }
    // Annie keeps her real ETB (5 damage) and loses only the filler.
    assert_eq!(crabomination::catalog::annie_joins_up().triggered_abilities.len(), 1);
    assert!(crabomination::catalog::magosi_the_waterveil().triggered_abilities.is_empty());
    assert!(crabomination::catalog::oran_rief_the_vastwood().triggered_abilities.is_empty());
}

/// `grant_bits::ANY_GRANT` is `CardDefinition::can_grant_keyword` at
/// `|_| true`, and `card_can_grant_keyword` returns `false` outright when it
/// is clear. That is sound only because the function is **monotone in its
/// predicate** — every leg is an `any` / `||` / a recursion, with no negation
/// — so this walks the whole catalog against a battery of the keywords real
/// callers ask about and pins the implication.
///
/// The battery is a sample; the argument is the proof. What the test catches
/// is a later edit that puts a negation in one of the legs, which would make
/// the bit stop being an over-approximation of the predicate form and start
/// hiding grants.
#[test]
fn a_clear_any_grant_bit_is_authoritative_for_every_predicate() {
    use crabomination::card::{Keyword, grant_bits};
    use crabomination::mana::Color;

    /// One named predicate of the battery — a `type` because the tuple is
    /// past clippy's complexity floor inline.
    type NamedPred<'a> = (&'a str, Box<dyn Fn(&Keyword) -> bool>);

    let battery: Vec<NamedPred<'_>> = vec![
        ("flying", Box::new(|k: &Keyword| matches!(k, Keyword::Flying))),
        ("haste", Box::new(|k: &Keyword| matches!(k, Keyword::Haste))),
        ("hexproof", Box::new(|k: &Keyword| matches!(k, Keyword::Hexproof))),
        ("menace", Box::new(|k: &Keyword| matches!(k, Keyword::Menace))),
        ("cant_block", Box::new(|k: &Keyword| matches!(k, Keyword::CantBlock))),
        ("trample", Box::new(|k: &Keyword| matches!(k, Keyword::Trample))),
        ("absorb", Box::new(|k: &Keyword| matches!(k, Keyword::Absorb(_)))),
        ("protection", Box::new(|k: &Keyword| matches!(k, Keyword::Protection(_)))),
        ("protection_white", Box::new(|k: &Keyword| matches!(k, Keyword::Protection(Color::White)))),
        ("cumulative_upkeep", Box::new(|k: &Keyword| matches!(k, Keyword::CumulativeUpkeep(_)))),
        ("must_attack", Box::new(|k: &Keyword| matches!(k, Keyword::MustAttack))),
        ("phasing", Box::new(|k: &Keyword| matches!(k, Keyword::Phasing))),
        ("any", Box::new(|_: &Keyword| true)),
    ];

    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut bad: Vec<String> = Vec::new();
    let (mut with_bit, mut total) = (0usize, 0usize);
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        total += 1;
        let set = def.grant_scan_bits() & grant_bits::ANY_GRANT != 0;
        if set {
            with_bit += 1;
            continue;
        }
        for (name, pred) in &battery {
            if def.can_grant_keyword(pred) {
                bad.push(format!("{}: ANY_GRANT clear but grants {name}", def.name));
            }
        }
    }
    assert!(bad.is_empty(), "the gate is not an over-approximation:\n{}", bad.join("\n"));
    // Not vacuous in either direction: the bit is set on a real population and
    // clear on a much larger one, which is the whole reason it is a gate.
    assert!(with_bit > 100, "only {with_bit} of {total} definitions can grant a keyword");
    assert!(total - with_bit > 1_000, "the gate excludes almost nothing");
}

/// CR 605.1a — an activated ability that **could add mana**, doesn't target
/// and isn't a loyalty ability *is* a mana ability, whatever else it does
/// alongside. `is_mana_ability` is that rule verbatim now, so what this
/// audits is the *catalog* side of it: a shipped ability that adds mana and
/// targets.
///
/// **Why the pair is worth a whole-catalog test.** The rule used to be an
/// allowlist of permitted riders, and a rider nobody had thought of turned
/// the whole ability into a stack ability — silently. The mana then lands
/// after the cost it was tapped for is being paid, so
/// `effective_mana_abilities_into` never offers the source and the bot never
/// taps it. 83 abilities across 55 cards were on the wrong side: every
/// painland, City of Brass, Ancient Tomb, the ten Talismans, Wall of Roots,
/// Gemstone Mine, Krark-Clan Ironworks.
///
/// The survivors target (CR 605.1a's first criterion) or move a library card
/// (its fourth, since the 2026-09-25 text). They are listed rather than excused in bulk, in both
/// directions, for [`every_dead_mode_is_one_a_reviewer_signed_off`]'s reason:
/// an entry whose card stops targeting is an entry that would go on
/// licensing the next one.
#[test]
fn every_ability_that_could_add_mana_is_a_mana_ability() {
    use crabomination::effect::Effect;
    use crabomination::game::actions::is_mana_ability_public;
    /// Mana-adding abilities that legitimately are NOT mana abilities,
    /// because they target (CR 605.1a). Deathrite Shaman exiles target land
    /// card from a graveyard; Priest of Forgotten Gods makes target players
    /// lose life; Witch Engine folds its "target opponent gains control"
    /// trigger onto the ability. Radiant Lotus adds the mana to a *target
    /// player's* pool, the textbook mana-adding ability that is not a mana
    /// ability (Spectral Searchlight's "choose a player" is no target).
    const REVIEWED_TARGETING_MANA: &[&str] = &[
        // "Target player adds one mana of any color", beside a targeted exile.
        "Color Pie",
        "Deathrite Shaman",
        // No target, but "Activate only as an instant": its coin waits on the stack.
        "Everythingamajig",
        // "Target player adds that much {C}" (Radiant Lotus's shape).
        "Jetfire, Ingenious Scientist",
        // A die roll's worth for a target player.
        "Mad Science Fair Project",
        "Priest of Forgotten Gods",
        "Radiant Lotus",
        // Alluring Eyes goads a target creature, then adds {R} (CR 605.1a).
        "Red Death, Shipwrecker",
        // The third resolution's mana, behind a targeted trample grant.
        "Soulbright Flamekin",
        "Soulbright Seeker",
        "Witch Engine",
    ];

    /// CR 605.1a's fourth criterion (2026-09-25 text): the ability's cost or
    /// effect moves a card to or from a library — the draw beside the mana
    /// (the Eggs, Chromatic Sphere) or a mill (Millikin, The Warring Triad;
    /// both rulings, 2025-26, say so). Astrolabe and Codie are not here: their
    /// draw / discover is a delayed trigger's effect, not the ability's.
    const REVIEWED_LIBRARY_MANA: &[&str] = &[
        "Chromatic Sphere",
        "Darkwater Egg",
        "Millikin",
        "Mossfire Egg",
        // "When you do, add {U}{U}{U}": a reflexive trigger's mana.
        "Oyaminartok, Polar Werebear",
        "Prismari Painter",
        // Its parley ends in "then each player draws a card".
        "Selvala, Explorer Returned",
        "Shadowblood Egg",
        "Skycloud Egg",
        "Sungrass Egg",
        "The Warring Triad",
    ];

    /// "Unless any player pays {1}": a payment under way can't stop to ask the
    /// table, so it keeps the stack (INCOMPLETE_CARDS).
    const REVIEWED_ASKS_THE_TABLE: &[&str] = &["Rhystic Cave"];

    /// Mana on a coin or a die: kept on the stack, so no payment counts on it.
    const REVIEWED_CHANCE: &[&str] = &["Jack-in-the-Mox", "Mana Screw"];

    // Mana anywhere in the tree, not `effect_could_add_mana`: asked itself, a
    // wrapper it can't see (a `ChooseMode` around two snow taplands' colours,
    // Metalworker's reveal) read as "adds no mana" and passed (2026-12-24).
    let adds = |e: &Effect| e.any_nested(&|e| matches!(e, Effect::AddMana { .. }));
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut bad: Vec<String> = Vec::new();
    let mut hit: HashSet<&'static str> = HashSet::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        for (i, a) in def.activated_abilities.iter().enumerate() {
            if !adds(&a.effect) || is_mana_ability_public(&a.effect) {
                continue;
            }
            if REVIEWED_TARGETING_MANA.contains(&def.name)
                || REVIEWED_LIBRARY_MANA.contains(&def.name)
                || REVIEWED_ASKS_THE_TABLE.contains(&def.name)
                || REVIEWED_CHANCE.contains(&def.name)
            {
                hit.insert(def.name);
                continue;
            }
            bad.push(format!("{} [ability {i}]", def.name));
        }
    }
    bad.sort();
    assert!(
        bad.is_empty(),
        "{} ability/ies could add mana but are not mana abilities. Under CR \
         605.1a the only reasons are a target or a library move, so either \
         the card is a modelling error or it belongs on \
         REVIEWED_TARGETING_MANA / REVIEWED_LIBRARY_MANA:\n  {}",
        bad.len(),
        bad.join("\n  "),
    );
    let stale: Vec<&str> = REVIEWED_TARGETING_MANA
        .iter()
        .chain(REVIEWED_LIBRARY_MANA)
        .chain(REVIEWED_ASKS_THE_TABLE)
        .chain(REVIEWED_CHANCE)
        .copied()
        .filter(|n| !hit.contains(n))
        .collect();
    assert!(
        stale.is_empty(),
        "the reviewed lists name {} card(s) whose mana ability no longer \
         targets or moves a library card — drop the entry rather than let it \
         excuse the next one: {:?}",
        stale.len(),
        stale,
    );
}

/// Every `env::var` on a simulator path is read once through a `OnceLock`.
///
/// PERF `(-169)`: `GameState::adjust_life` asked `env::var_os` **per life
/// adjustment** for a flag nobody sets. `getenv` is a linear scan of the
/// environment block that `strncmp`s every entry, so 4,478 lookups a six-game
/// `fixed` run cost 13.3 M Ir — **1.50 % of the pool**, 1.64 % of `sealed` —
/// and the site's own doc comment had priced it at "one env lookup per life
/// change and nothing else". A count nobody took is how that survived.
///
/// The engine's `game/`, `recommend.rs` and `server/bot.rs` are the simulator;
/// a lookup there must be behind a process-lifetime cache. `server/`'s
/// per-connection reads and the `trig-census` feature's are not, and are not
/// checked here.
#[test]
fn no_bare_env_lookup_on_a_simulator_path() {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).expect("engine source dir") {
            let p = e.expect("dir entry").path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../crabomination/src");
    let mut files = vec![src.join("recommend.rs"), src.join("server/bot.rs")];
    walk(&src.join("game"), &mut files);

    let mut bad: Vec<String> = Vec::new();
    let mut seen = 0usize;
    for f in &files {
        let text = std::fs::read_to_string(f).expect("engine source file");
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            if !line.contains("env::var(") && !line.contains("env::var_os(") {
                continue;
            }
            seen += 1;
            // The cache is a `OnceLock` initialised a few lines above the
            // lookup; eight lines covers every shape the crate uses.
            let ctx = lines[i.saturating_sub(8)..(i + 1).min(lines.len())].join("\n");
            if !ctx.contains("OnceLock") && !ctx.contains("get_or_init") {
                bad.push(format!("{}:{}: {}", f.display(), i + 1, line.trim()));
            }
        }
    }
    assert!(seen >= 5, "the scan found only {seen} env lookups — it has gone vacuous");
    assert!(
        bad.is_empty(),
        "{} env lookup(s) on a simulator path are not behind a process-lifetime \
         cache. `getenv` walks the whole environment block:\n  {}",
        bad.len(),
        bad.join("\n  "),
    );
}

/// The dispatcher serves `EventScope::EnchantedBySource` for a fixed set of
/// events (a death / exile / damage / attack / block / tap / face-up / draw /
/// targeting of the host); any other kind under that scope is a trigger
/// that can never fire. Paroxysm and Numbing Dose shipped an upkeep trigger
/// that way, and Sleeping Potion, Spinal Graft and Fractured Loyalty a
/// targeting one the matcher did not know (2026-09-10). Step triggers are
/// the wider case: `fire_step_triggers` treats every event-based scope as
/// "never", so a step trigger needs `AnyPlayer` / `ActivePlayer` /
/// `YourControl` / `SelfSource` / `OpponentControl` and a filter. The other
/// event-based scopes are read the same way: a targeting scope serves
/// `BecameTarget`, a damage scope a damage kind, `YouTapped` a tap, the
/// attacked scopes an attack (`FromYourGraveyard` steps are walked apart).
#[test]
fn no_trigger_sits_under_a_scope_the_dispatcher_never_matches() {
    use crabomination::card::{EventKind, EventScope};
    let served_by_host = |kind: &EventKind| {
        let name = format!("{kind:?}");
        matches!(
            kind,
            EventKind::CreatureDied
                | EventKind::PermanentDied
                | EventKind::CreatureOrArtifactDied
                | EventKind::PermanentLeavesBattlefield
                | EventKind::CardExiled
                | EventKind::Attacks
                | EventKind::TurnedFaceUp
                | EventKind::Tapped
                | EventKind::CardDrawn
                | EventKind::BecameTarget
                | EventKind::AbilityActivated
                | EventKind::AbilityActivatedWith(_)
        ) || name.contains("Damage")
            || name.contains("Block")
    };
    let event_based = |scope: &EventScope| {
        matches!(
            scope,
            EventScope::EnchantedBySource
                | EventScope::YourPermanentTargetedByOpponent
                | EventScope::YourCreatureTargeted
                | EventScope::YourSourceDamagedOpponent
                | EventScope::YourSourceDamagedAnyPlayer
                | EventScope::OpponentSourceDamagedYou
                | EventScope::YourOtherSourceDamagedOpponent
                | EventScope::YouTapped
                | EventScope::ControllerAttackedByOpponent
                | EventScope::ControllerPlaneswalkerAttackedByOpponent
        )
    };
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut bad: Vec<String> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        for (i, ta) in def.triggered_abilities.iter().enumerate() {
            let step = matches!(ta.event.kind, EventKind::StepBegins(_) | EventKind::TurnBegins);
            let name = format!("{:?}", ta.event.kind);
            // What each event-based scope's matcher arm serves (events.rs).
            let served = match ta.event.scope {
                EventScope::EnchantedBySource => served_by_host(&ta.event.kind),
                EventScope::YourPermanentTargetedByOpponent | EventScope::YourCreatureTargeted => {
                    ta.event.kind == EventKind::BecameTarget
                }
                EventScope::YourSourceDamagedOpponent
                | EventScope::YourSourceDamagedAnyPlayer
                | EventScope::OpponentSourceDamagedYou
                | EventScope::YourOtherSourceDamagedOpponent => name.contains("Damage"),
                EventScope::YouTapped => ta.event.kind == EventKind::Tapped,
                EventScope::ControllerAttackedByOpponent
                | EventScope::ControllerPlaneswalkerAttackedByOpponent => {
                    ta.event.kind == EventKind::Attacks
                }
                _ => true,
            };
            if step && event_based(&ta.event.scope) {
                bad.push(format!("{}: trigger {i} is a step trigger under {:?}", def.name, ta.event.scope));
            } else if !served {
                bad.push(format!("{}: trigger {i} on {:?} under {:?}", def.name, ta.event.kind, ta.event.scope));
            }
        }
    }
    bad.sort();
    assert!(
        bad.is_empty(),
        "{} trigger(s) sit under a scope the dispatcher never matches for their event:\n  {}",
        bad.len(),
        bad.join("\n  "),
    );
}

/// An Aura's own `effect:` is its attach; the cast path runs nothing after
/// it. Six shipped Auras spelled an entry effect as `Seq([Attach, ..])` and
/// their tails (a draw, a fight, an exile, a control change, X sleep
/// counters) never ran in a game — their tests resolved the effect by hand
/// (2026-09-10). The entry half is an ETB trigger (`etb(..)`).
#[test]
fn no_aura_spells_an_entry_effect_after_its_attach() {
    use crabomination::card::EnchantmentSubtype;
    use crabomination::effect::{Effect, Selector};
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut bad: Vec<String> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        if !def.subtypes.enchantment_subtypes.contains(&EnchantmentSubtype::Aura) {
            continue;
        }
        if let Effect::Seq(steps) = &def.effect
            && steps.len() > 1
            && matches!(steps.first(), Some(Effect::Attach { what: Selector::This, .. }))
        {
            bad.push(def.name.to_string());
        }
    }
    bad.sort();
    assert!(
        bad.is_empty(),
        "{} Aura(s) spell an entry effect after their attach, which the cast path never runs — \
         move it to an ETB trigger:\n  {}",
        bad.len(),
        bad.join("\n  "),
    );
}
/// CR 601.2b / 602.2b — "sacrifice a …" printed in a spell's additional cost or
/// an ability's cost line is paid on cast / activation. Forty-six cards spelled
/// it (or a discard / life cost) as the first step of the effect, so a
/// creatureless Fling or Village Rites resolved for free, a countered one
/// cost nothing, and Birthing Pod needed a hand-written activation gate. The
/// costs are `AdditionalCastCost::SacrificePermanent` / `sac_other_filter`,
/// which carry the victim's stats to resolution; a body that OPENS with a
/// self-sacrifice is that shape again. Rupture's sacrifice is its effect, as is
/// the synthesised Witherbloom Wickering's (an instant's opening sentence).
#[test]
fn no_cost_sacrifice_is_spelled_as_the_first_step_of_the_effect() {
    use crabomination::effect::{Effect, PlayerRef, Selector};
    // Tip the Scales: "Sacrifice a creature. When you do, …" is printed as the
    // effect, and the -X/-X reads the sacrificed toughness.
    // Danse Macabre: "Each player sacrifices a nontoken creature" is the
    // effect, the caster's first in APNAP order (CR 101.4).
    const EFFECT_SACRIFICES: &[&str] = &["Rupture", "Witherbloom Wickering", "Tip the Scales", "Danse Macabre", "Transmute Artifact"];
    // Spells whose opening "you sacrifice / discard" is printed as an effect,
    // or (Grab the Prize) whose payoff reads the discard, which a cost-time
    // discard doesn't yet record.
    const SPELL_OPENERS: &[&str] = &[
        // "Discard a card. If you do, seek two cards that don't share a card type with" it.
        "Anguished Recollection",
        // "Discard your hand, then draw eight cards" — the discard is the
        // effect, not a cost.
        "Blood for the Blood God!",
        "Bound // Determined",
        // "Discard your hand, then draw a card for each card you've discarded
        // this turn" — the discard is the effect, and the draw reads it.
        "Change of Fortune",
        "Contract from Below",
        "Dangerous Wager",
        "Cycle of Renewal",
        // "Discard your hand. Search your library …" — the discard is the effect.
        "Behold the Beyond",
        // "Discard your hand, then draw two cards" — the discard is the effect.
        "Dangerous Wager",
        // "Sacrifice X Zombies, then reveal …" — the sacrifice is the effect.
        "Empty the Laboratory",
        "Entish Restoration",
        "Faithless Salvaging",
        "Fast // Furious",
        // "Discard a card, then draw a card. When you discard a nonland card
        // this way, …" — the discard is the effect, and its reflexive payoff
        // reads it.
        "Fiery Encore",
        "Grab the Prize",
        "Path of the Pyromancer",
        "Inkling Tutor (b179)",
        // "Sacrifice X lands. For each land sacrificed this way, draw a
        // card" — the sacrifice is the effect.
        "Nahiri's Lithoforming",
        "Peer Past the Veil",
        "Planar Engineering",
        "Prismari Iteration",
        "Pyretic Charge",
        "Recall",
        "Drastic Revelation",
        "Roiling Regrowth",
        "Romantic Rendezvous",
        "Tolarian Winds",
        "Witherbloom Necrofeast",
    ];
    let opens_with_own_sac = |e: &Effect| {
        let first = match e {
            Effect::Seq(steps) => steps.first(),
            other => Some(other),
        };
        matches!(first, Some(Effect::SacrificeAndRemember { who: PlayerRef::You, .. }))
    };
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut bad: Vec<String> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) || EFFECT_SACRIFICES.contains(&def.name) {
            continue;
        }
        let spell_first = match &def.effect {
            Effect::Seq(steps) => steps.first(),
            _ => None,
        };
        if opens_with_own_sac(&def.effect)
            || def.additional_cast_cost.is_empty()
                && !SPELL_OPENERS.contains(&def.name)
                && matches!(
                    spell_first,
                    Some(Effect::Sacrifice { who: Selector::You, .. })
                        | Some(Effect::Discard { who: Selector::You, .. })
                )
        {
            bad.push(format!("{} (spell)", def.name));
        }
        for (i, ab) in def.activated_abilities.iter().enumerate() {
            let first = match &ab.effect {
                Effect::Seq(steps) => steps.first(),
                other => Some(other),
            };
            if opens_with_own_sac(&ab.effect)
                || matches!(first, Some(Effect::Sacrifice { who: Selector::You, .. }))
            {
                bad.push(format!("{} (ability {i})", def.name));
            }
        }
    }
    bad.sort();
    assert!(
        bad.is_empty(),
        "{} effect(s) open with a self-sacrifice — make it the cost \
         (`AdditionalCastCost::SacrificePermanent` / `sac_other_filter`):\n  {}",
        bad.len(),
        bad.join("\n  "),
    );
}

/// The resolution answer log is ONE channel per resolution, and a nested
/// asking arm does not get a fresh one: `run_effect` recursion keeps the same
/// `resolution_depth`, so an inner arm's `cursor = 0` replays whatever the outer
/// arm logged, and `ask_seat_bool` accepts any answer *kind*. That is the half
/// the resolution-exit net cannot cover (ENGINE_BACKLOG, "the tenth find's
/// production half"), so the gate is structural: no shipped card may nest one
/// log-using effect inside another.
///
/// The seven allowlisted below are a HAZARD, not a live defect — a claim now
/// tested rather than assumed, on the suspending path, for the three shapes
/// that differ (`conspiracy_theorist_nested_asks_pay_once_when_both_suspend`,
/// `forbidden_ritual_nested_asks_each_take_their_own_answer_when_both_suspend`,
/// `giant_albatross_charges_each_creature_once_when_the_asks_suspend`). Two
/// properties hold for all five outer arms, and both are needed: each clears
/// the channel before running its body, and none has any work left after it, so
/// a suspend inside the body re-enters at the INNER arm with only the inner
/// arm's own answers in the log. A new nesting whose outer arm keeps working
/// after its body — or asks again after it, the `MayPayRepeatedly` shape —
/// breaks both, which is what this gate exists to catch.
///
/// The variant list is the 57 `Effect` arms that ask inline plus the 8 that reach
/// an asking helper (65 in all, from 63 `let mut cursor = 0` blocks) — regenerate
/// it with `scripts/audit_answer_log.py --variants`.
#[test]
fn no_shipped_card_nests_two_answer_log_arms() {
    use serde_json::Value;

    const LOG_ARMS: &[&str] = &[
        "AnteTopOfLibrary",
        "AnyPlayerMayAccept",
        "AnyPlayerMayExileFromGraveyard",
        "BidLifeToCounterTargetSpell",
        "ClashWithOpponent",
        "CoinFlipDestroyLoop",
        "CounterOnMatchingOfEachColor",
        "CounterUnless",
        "CounterUnlessPaid",
        "CumulativeUpkeepPayOrSacrifice",
        "DamageTargetPlayerMayRedirect",
        "DestroyEachUnlessPaysLife",
        "DiscardUnlessPutCardOnTop",
        "EachPlayerChoosesNumberHighestLoses",
        "EachPlayerDrawsUpToElseGainsLife",
        "EachPlayerMayExileAnyNumberFromGraveyard",
        "EchoPayOrSacrifice",
        "ExileHandThenReclaimLinked",
        "ExileTokensCreatedBySourceForCounters",
        "Forage",
        "GoblinGame",
        "GuessColorCountInHand",
        "Learn",
        "LifeBidding",
        "LookTopMayBottomAllElse",
        "MayDealPowerThenNoCombatDamage",
        "MayDiscard",
        "MayDiscardMatching",
        "MayDoBy",
        "MayExileSelfReturnNextUpkeepHaste",
        "MayExileSelfThen",
        "MayPay",
        "MayPayBy",
        "MayPayLife",
        "MayPayRepeatedly",
        "MaySacrifice",
        "MaySacrificeSource",
        "MayTap",
        "MoveChosenKeyword",
        "OtherPlayerMayPayToCounter",
        "PlayerMayPayLifeElse",
        "PlayerReturnsPermanentUnlessPaysLife",
        "PlayersMayAccept",
        "Process",
        "PutNameSticker",
        "RemoveCountersToCreateTokens",
        "ReturnEachUnlessPays",
        "ReturnFromGraveyardOpponentChooses",
        "RevealHandDiscardMatchingUnlessPayLife",
        "RevealTopAndDrawIf",
        "RevealTopMayPutOntoBattlefield",
        "RevealTopOpponentChoosesToHand",
        "RevealTopPayOrTake",
        "RevealTopToHandLoseLifeRepeat",
        "SacrificeEachUnlessPays",
        "SacrificeSourceUnlessCost",
        "SacrificeSourceUnlessPay",
        "SacrificeSourceUnlessReturn",
        "SacrificeSourceUnlessSacrifice",
        "SacrificeSourceUnlessSacrificeTotalPower",
        "SearchSplitWithOpponent",
        "SeparateIntoPiles",
        "TemptingOffer",
        "TransmuteArtifact",
        "Tribute",
        "UnlessPlayerPays",
        "Vote",
    ];

    fn walk(v: &Value, outer: Option<&str>, hits: &mut Vec<String>) {
        match v {
            Value::Object(map) => {
                for (k, inner) in map {
                    if LOG_ARMS.contains(&k.as_str()) {
                        if let Some(o) = outer {
                            hits.push(format!("{o} > {k}"));
                        }
                        walk(inner, Some(k), hits);
                    } else if k == "ReflexiveTrigger" {
                        // CR 603.7 — a resolution, and a log, of its own.
                        walk(inner, None, hits);
                    } else {
                        walk(inner, outer, hits);
                    }
                }
            }
            Value::Array(a) => {
                for x in a {
                    walk(x, outer, hits);
                }
            }
            _ => {}
        }
    }

    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut flagged: Vec<String> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        let v = serde_json::to_value(&def).expect("CardDefinition serializes");
        let mut hits = Vec::new();
        walk(&v, None, &mut hits);
        hits.sort();
        hits.dedup();
        for h in hits {
            flagged.push(format!("{}: {h}", def.name));
        }
    }
    // The eleven shipped nestings (Conspiracy Theorist left when its "pay {1}
    // and discard" became one payment; Sail into the West's majority vote
    // clears the log before the winning option, which is its last act —
    // `cmdr_galadriel::sail_into_the_west_embark_resumes_for_ui_seats`). Each is safe for the reason in this test's
    // doc comment — the outer arm clears before its body and has nothing left
    // to do after it — and not one of them is safe by construction, which is
    // why they are listed one by one rather than waved through by shape. This
    // list is the allowlist, not an endorsement: a NEW nesting fails here and
    // has to prove the same two properties before it joins.
    const KNOWN: &[&str] = &[
        "Emberwilde Djinn: MayPayBy > MayPayLife",
        "Giant Albatross: MayPay > DestroyEachUnlessPaysLife",
        // Rottenmouth Viper's shape, the life loss its last `else_`.
        "Hag of Ceaseless Torment: MaySacrifice > MayDiscard",
        // "Unless they pay {B} or {3}": the outer tax clears the log on every
        // path before its `then`, and the inner tax is that `then`'s last act.
        "Lim-Dûl's Hex: UnlessPlayerPays > UnlessPlayerPays",
        // Vision of Love's shape (the whole attack trigger is the offer).
        "Reckless Detective: MaySacrifice > MayDiscard",
        "Rottenmouth Viper: MaySacrifice > MayDiscard",
        "Sail into the West: Vote > MayDoBy",
        // Lim-Dûl's Hex's shape: the damage tax clears the log before its
        // `if_paid`, whose only act is the discard offer.
        "Tibalt, Wicked Tormentor: UnlessPlayerPays > MayDiscard",
        // Rottenmouth Viper's shape: the discard offer is the declined
        // sacrifice's `else_`, its last act.
        "Vision of Love: MaySacrifice > MayDiscard",
        // Lim-Dûl's Hex's shape: "pay {2}?" clears the log before its `then`
        // (the "pay {1}?" ask), which is that `then`'s last act; the outer arm
        // has no `if_paid` work after it.
        "Winter's Chill: UnlessPlayerPays > UnlessPlayerPays",
        "Worms of the Earth: AnyPlayerMayAccept > AnyPlayerMayAccept",
    ];
    flagged.sort();
    let fresh: Vec<&String> = flagged.iter().filter(|f| !KNOWN.contains(&f.as_str())).collect();
    assert!(
        fresh.is_empty(),
        "{} card(s) nest one answer-log arm inside another, so the inner arm \
         replays the outer's answers (they share one channel and `ask_seat_bool` \
         reads any kind):\n  {:#?}",
        fresh.len(),
        fresh,
    );
    // And the allowlist must not rot: a fixed card has to leave it.
    let gone: Vec<&&str> = KNOWN.iter().filter(|k| !flagged.iter().any(|f| f == *k)).collect();
    assert!(gone.is_empty(), "allowlisted nesting(s) no longer exist — drop them: {gone:#?}");
}

/// CR 603.2c — the dispatcher binds a batch ("those cards") only into an
/// `OverTriggerBatch` / `WithTriggerBatch` at the root of a trigger's effect;
/// one nested deeper keeps empty `ids`, so "them" is nobody (Spirit of
/// Resilience's copy pick never offered anything).
#[test]
fn a_trigger_batch_binder_is_the_root_of_its_trigger() {
    use serde_json::Value;
    const BINDERS: &[&str] = &["OverTriggerBatch", "WithTriggerBatch"];
    fn has_binder(v: &Value) -> bool {
        match v {
            Value::Object(m) => m.iter().any(|(k, x)| BINDERS.contains(&k.as_str()) || has_binder(x)),
            Value::Array(a) => a.iter().any(has_binder),
            _ => false,
        }
    }
    fn walk(v: &Value, hits: &mut usize) {
        match v {
            Value::Object(m) => {
                if m.contains_key("event")
                    && let Some(e) = m.get("effect")
                {
                    let rooted = e.as_object().is_some_and(|o| o.keys().any(|k| BINDERS.contains(&k.as_str())));
                    let inner = match e.as_object().and_then(|o| o.iter().find(|(k, _)| BINDERS.contains(&k.as_str()))) {
                        Some((_, body)) => has_binder(body),
                        None => has_binder(e),
                    };
                    if inner || (!rooted && has_binder(e)) {
                        *hits += 1;
                    }
                }
                m.values().for_each(|x| walk(x, hits));
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, hits)),
            _ => {}
        }
    }
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut flagged: Vec<&'static str> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        let mut hits = 0;
        walk(&serde_json::to_value(&def).expect("CardDefinition serializes"), &mut hits);
        if hits > 0 {
            flagged.push(def.name);
        }
    }
    flagged.sort();
    assert!(flagged.is_empty(), "trigger-batch binder below a trigger's root (its batch stays empty): {flagged:#?}");
}

/// Every object in the tree of a definition's JSON, for `hit` to judge.
fn json_objects(v: &serde_json::Value, hit: &mut impl FnMut(&serde_json::Map<String, serde_json::Value>)) {
    match v {
        serde_json::Value::Object(m) => {
            hit(m);
            m.values().for_each(|x| json_objects(x, hit));
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| json_objects(x, hit)),
        _ => {}
    }
}

/// Two shapes that compile, resolve and do nothing. "Choose one of them", and
/// then a body that never names the one chosen (`Selector::SeparatedPile`):
/// Minamo's chaos moved the trigger's source. And "that player" of a beginning
/// of step read as the event's player, which a step has not: it is
/// `PlayerRef::ActivePlayer` (Collapsing Borders).
#[test]
fn a_choice_is_used_and_a_step_has_no_event_player() {
    let mut flagged: HashSet<String> = HashSet::new();
    for factory in all_known_factories() {
        let def = factory();
        json_objects(&serde_json::to_value(&def).expect("CardDefinition serializes"), &mut |m| {
            for kind in ["ChooseOneAmong", "ChooseSomeAmong"] {
                if let Some(choice) = m.get(kind)
                    && !format!("{}{}", choice["chosen"], choice["other"]).contains("SeparatedPile")
                {
                    flagged.insert(format!("{}: {kind}", def.name));
                }
            }
            if let (Some(event), Some(effect)) = (m.get("event"), m.get("effect"))
                && event.to_string().contains("StepBegins")
                && effect.to_string().contains("TriggerEventPlayer")
            {
                flagged.insert(format!("{}: a step's event player", def.name));
            }
        });
    }
    let mut flagged: Vec<String> = flagged.into_iter().collect();
    flagged.sort();
    assert!(flagged.is_empty(), "{flagged:#?}");
}

/// CR 202.1b / 601.3e — a card that prints NO mana cost can't be cast by
/// paying one, and the engine enforces that off `CardDefinition.no_mana_cost`.
/// Seven shipped cards were missing the flag and four of them had no `cost:`
/// either, so the catalog's only free tutor, a free Mox, a free mana rock and
/// a free 7/6 were all castable from hand for nothing; Resurgent Belief went
/// the other way and shipped at an invented `{3}{W}`. `scripts/
/// audit_printed_body.py` is the oracle-backed finder (it reads the printed
/// cost and body of every literal `CardDefinition` factory); this is the
/// regression, listed by name because the suite has no Scryfall.
#[test]
fn every_card_that_prints_no_mana_cost_says_so() {
    use crabomination::catalog as c;
    type Factory = fn() -> crabomination::card::CardDefinition;
    let cards: &[(&str, Factory)] = &[
        ("Ancestral Vision", c::ancestral_vision),
        ("Asmoranomardicadaistinaculdacar", c::asmoranomardicadaistinaculdacar),
        ("Crashing Footfalls", c::crashing_footfalls),
        ("Gaea's Will", c::gaeas_will),
        ("Glimpse of Tomorrow", c::glimpse_of_tomorrow),
        ("Hypergenesis", c::hypergenesis),
        ("Inevitable Betrayal", c::inevitable_betrayal),
        ("Living End", c::living_end),
        ("Lotus Bloom", c::lotus_bloom),
        ("Mox Tantalite", c::mox_tantalite),
        ("Profane Tutor", c::profane_tutor),
        ("Ragnarok, Divine Deliverance", c::ragnarok_divine_deliverance),
        ("Restore Balance", c::restore_balance),
        ("Resurgent Belief", c::resurgent_belief),
        ("Sol Talisman", c::sol_talisman),
        ("Urza, Planeswalker", c::urza_planeswalker),
        ("Wheel of Fate", c::wheel_of_fate),
    ];
    let mut bad: Vec<String> = Vec::new();
    for (name, factory) in cards {
        let def = factory();
        assert_eq!(def.name, *name, "the factory moved off this card");
        if !def.no_mana_cost {
            bad.push(format!("{name}: castable from hand for {:?}", def.cost.summary()));
        }
    }
    assert!(bad.is_empty(), "card(s) printing no mana cost but castable:\n  {bad:#?}");
}

/// The flag is not decoration: the cast path refuses it. Profane Tutor is
/// "search your library for a card, put it into your hand" and shipped
/// castable for free.
#[test]
fn a_card_with_no_mana_cost_cannot_be_cast_from_hand() {
    let mut g = two_player_game();
    let tutor = g.add_card_to_hand(0, crabomination::catalog::profane_tutor());
    g.players[0].mana_pool.add_colorless(6);
    let err = g.perform_action(GameAction::CastSpell {
        card_id: tutor,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    });
    assert!(
        matches!(err, Err(GameError::NoManaCost)),
        "a card with no printed mana cost is not castable from hand: {err:?}",
    );
}

/// Every arm `Effect::with_asked_seat` lists actually pins its seat, and the
/// table here is exactly that list.
///
/// The ask helpers queue `effect.with_asked_seat(seat)` as the continuation of
/// a suspended ask, so an arm that derives its seat from a selector is fixed by
/// *appearing in that one match* — Ghost Quarter's re-run resolved
/// `ControllerOf(Target(0))` against a board whose land its own earlier clause
/// had destroyed, returned at its `let Some(seat)` with the replayed answer
/// still in the channel, and the compensation search never happened
/// (ENGINE_BACKLOG's seventeenth find). Fourteen more arms had the same shape.
///
/// Proved by injection rather than by its own green: each variant is built
/// with a `who` that is *not* a seat, and the pinned copy must read
/// `Seat(3)` — a rewrite that silently did nothing would fail. The arm list is
/// read out of the source so this table cannot fall behind the code, which is
/// the half that matters: a new arm added to the match without a row
/// here fails on the set comparison.
/// `scripts/audit_seat_from_selector.py` asks the other question — which
/// asking arms are still *outside* the list.
#[test]
fn every_listed_arm_pins_the_seat_its_ask_was_routed_to() {
    use crabomination::card::{SelectionRequirement as R, WardCost};
    use crabomination::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
    use crabomination::mana::ManaCost;

    let any = PlayerRef::EachOpponent;
    let body = || Box::new(Effect::Noop);
    let mc = || ManaCost::new(Vec::new());
    let table: Vec<(&str, Effect)> = vec![
        ("MayDoBy", Effect::MayDoBy { who: any.clone(), description: String::new(), body: body() }),
        ("MayPayBy", Effect::MayPayBy { who: any.clone(), description: String::new(), mana_cost: mc(), body: body(), else_: None }),
        ("MayPayRepeatedly", Effect::MayPayRepeatedly { who: any.clone(), description: String::new(), mana_cost: mc(), body: body() }),
        ("PlayerMayPayLifeElse", Effect::PlayerMayPayLifeElse { who: any.clone(), life: Value::ONE, else_: body() }),
        ("Learn", Effect::Learn { who: any.clone() }),
        ("AttackMandateNextTurn", Effect::AttackMandateNextTurn { who: any.clone() }),
        ("UnlessPlayerPays", Effect::UnlessPlayerPays { who: any.clone(), cost: WardCost::Life(1), then: body(), if_paid: None }),
        ("PutFromHandOntoBattlefield", Effect::PutFromHandOntoBattlefield { who: any.clone(), filter: R::Any, count: Value::ONE, tapped: false, haste: false, sacrifice_eot: false, return_eot: false, then: None }),
        ("SearchAnyNumber", Effect::SearchAnyNumber { who: any.clone(), filter: R::Any, to: ZoneDest::Exile }),
        ("RevealHandDiscardMatchingUnlessPayLife", Effect::RevealHandDiscardMatchingUnlessPayLife { who: any.clone(), filter: R::Any, life: 1 }),
        ("UntapChosenPerCardInGraveyard", Effect::UntapChosenPerCardInGraveyard { who: any.clone() }),
        ("MayExileFromGraveyardElse", Effect::MayExileFromGraveyardElse { who: any.clone(), otherwise: body() }),
        ("TradeSecrets", Effect::TradeSecrets { who: any.clone() }),
        ("ExileUntilDuplicateName", Effect::ExileUntilDuplicateName { who: any.clone() }),
        ("Populate", Effect::Populate { who: any.clone() }),
        ("RingTempts", Effect::RingTempts { who: any.clone() }),
        ("SacrificeAndRemember", Effect::SacrificeAndRemember { who: any.clone(), filter: R::Any }),
        ("DiscardUnlessKind", Effect::DiscardUnlessKind { who: any.clone(), count: Value::ONE, instead: R::Any }),
        ("DiscardUnlessPutCardOnTop", Effect::DiscardUnlessPutCardOnTop { who: any.clone(), then: body() }),
        ("ReturnDistinctManaValuesFromGraveyard", Effect::ReturnDistinctManaValuesFromGraveyard { who: any.clone(), max: None }),
        ("PlayerMayCastFromHandFree", Effect::PlayerMayCastFromHandFree { who: any.clone(), if_cast: body(), else_: body() }),
        ("RevealTopTakeOnePerCastType", Effect::RevealTopTakeOnePerCastType { who: any.clone(), count: Value::ONE }),
        ("ExileFromHandWithTimeCountersThenTick", Effect::ExileFromHandWithTimeCountersThenTick { who: any.clone() }),
        ("MayExileFromHandSuspended", Effect::MayExileFromHandSuspended { who: any.clone(), filter: R::Any }),
        ("ChooseOneAmong", Effect::ChooseOneAmong { what: Selector::This, chooser: any.clone(), chosen: body(), other: body() }),
        (
            "ChooseSomeAmong",
            Effect::ChooseSomeAmong {
                what: Selector::This, chooser: any.clone(), count: Value::ONE, up_to: false, chosen: body(), other: body(),
            },
        ),
        ("MustBlockSource", Effect::MustBlockSource { what: Selector::This, chooser: Some(any.clone()) }),
    ];

    for (name, eff) in &table {
        let pinned = serde_json::to_string(&eff.with_asked_seat(3)).expect("serialize");
        assert!(
            pinned.contains(r#""who":{"Seat":3}"#) || pinned.contains(r#""chooser":{"Seat":3}"#),
            "{name} is listed by `with_asked_seat` and did not pin its seat: {pinned}",
        );
    }

    // An arm that asks `ctx.controller` about ANOTHER seat's cards must stay
    // out: pinning `who` there rewrites the victim, not the asker.
    let victim = Effect::Fateseal { who: any.clone(), amount: Value::ONE };
    let untouched = serde_json::to_string(&victim.with_asked_seat(3)).expect("serialize");
    assert!(
        !untouched.contains(r#""who":{"Seat":3}"#),
        "Fateseal asks its own controller — its `who` is the victim and must not be pinned",
    );

    // The table is the arm list, read out of the source.
    let query_rs =
        concat!(env!("CARGO_MANIFEST_DIR"), "/../crabomination_base/src/effect/query.rs");
    let src = std::fs::read_to_string(query_rs).expect("query.rs");
    let start = src.find("pub fn with_asked_seat").expect("with_asked_seat");
    let end = src[start..].find("\n    }").expect("end of fn") + start;
    let mut listed: Vec<&str> = src[start..end]
        .match_indices("Effect::")
        .map(|(i, _)| {
            let rest = &src[start + i + "Effect::".len()..];
            &rest[..rest.find(' ').unwrap_or(0)]
        })
        .collect();
    listed.sort_unstable();
    let mut covered: Vec<&str> = table.iter().map(|(n, _)| *n).collect();
    covered.sort_unstable();
    assert_eq!(
        listed, covered,
        "the table above must be exactly `with_asked_seat`'s arm list — an arm added there \
         without a row here is an unproved rewrite",
    );
}

/// No engine site adds to a P/T bonus field with a bare `+=`.
///
/// A power is bounded by nothing — Exponential Growth is "double target
/// creature's power {X} times" and reaches `i32::MAX` in one resolution — so
/// the *next* `+=` on the field is an overflow: a panic under
/// `overflow-checks` (the sweep binary) and, in release, the biggest creature
/// on the board evaluating as the smallest. `CardInstance::pump` and
/// `pump_permanent` saturate, and eighteen sites went through them; the field
/// has to stay `pub` for the engine crate to reach it, so this is the ratchet
/// that keeps a nineteenth from being written the old way.
///
/// Reads the source because there is nothing in the type system to ask: the
/// same extraction a `rg` would do, pinned so it runs with the suite.
#[test]
fn every_pump_goes_through_the_saturating_helper() {
    fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).expect("readable").flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let src = std::fs::read_to_string(&p).expect("utf-8");
                // Test modules set the fields directly to build a board; the
                // rule is about the engine's own accumulation.
                let live = src.split("#[cfg(test)]").next().unwrap_or(&src);
                for (i, line) in live.lines().enumerate() {
                    let t = line.trim();
                    if t.starts_with("//") {
                        continue;
                    }
                    for f in ["power_bonus", "toughness_bonus"] {
                        if t.contains(&format!("{f} +=")) || t.contains(&format!("{f} -=")) {
                            out.push(format!("{}:{} — {t}", p.display(), i + 1));
                        }
                    }
                }
            }
        }
    }
    let mut bad = Vec::new();
    for crate_src in ["/../crabomination/src", "/../crabomination_base/src"] {
        let root = format!("{}{crate_src}", env!("CARGO_MANIFEST_DIR"));
        walk(std::path::Path::new(&root), &mut bad);
    }
    bad.sort();
    assert!(
        bad.is_empty(),
        "{} site(s) accumulate a P/T bonus with a bare `+=`; use `CardInstance::pump` / \
         `pump_permanent`, which saturate:\n  {}",
        bad.len(),
        bad.join("\n  "),
    );
}

/// No engine site SUMS or DIFFERENCES a saturating rules quantity with plain
/// arithmetic.
///
/// The twin of `every_pump_goes_through_the_saturating_helper` one level down.
/// That one keeps the *write* to a P/T bonus from wrapping; this one keeps the
/// **consumers** from wrapping on top of it. A power saturates at `i32::MAX`
/// (Exponential Growth doubles one `{X}` times), and a life total does too
/// (Beacon of Immortality), so `a.power() + b.power()`, `sum()` over a board's
/// powers, and `mine.life - theirs.life` all overflow: a panic under
/// `overflow-checks` — which is the sweep binary and the actor's own
/// `overflow` profile — and, in `release`, a training label or a block plan
/// computed from a wrapped number.
///
/// Fifteen sites were written that way, all of them reachable from bot
/// self-play: the actor's own `life_diff` and per-side power totals
/// (`selfplay.rs`, which feeds `TrainRow`), the block planner's gang-damage
/// sums, the crew/saddle totals, `TotalPowerControlled` and three other
/// `Value`/`Predicate` sums, and the cost reduction that counts a board's
/// power. `saturating_add` / `saturating_sub` / `fold(0, saturating_add)`
/// everywhere; the difference of two life totals widens to `i64` instead,
/// because both ends saturate and the clamp is applied after.
///
/// A `.sum()` within three lines of a power / toughness read counts too: the
/// 25-seat debug pod overflowed the block planner's incoming-damage sum
/// (`.map(|a| a.power).sum()`), which no single-line pattern could see.
///
/// ⚠ Test modules are skipped by BRACE MATCHING, not by cutting the file at
/// the first `#[cfg(test)]`: `bot.rs` has one at line 5,592 of 24,419, so the
/// cut version of this walk would read a fifth of the file that matters most.
#[test]
fn no_saturating_quantity_is_summed_with_plain_arithmetic() {
    /// Plain arithmetic ON a saturating read.
    const ARITH: [&str; 4] =
        [".power() +", ".toughness() +", ".power() -", ".toughness() -"];
    /// Accumulators that hold a sum of them.
    const TOTALS: [&str; 2] = ["total_power +=", "attacker_power +="];
    /// Byte ranges of every `#[cfg(test)]` item, by brace matching from the
    /// attribute to the close of the item it decorates.
    fn test_spans(src: &str) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut from = 0usize;
        while let Some(rel) = src[from..].find("#[cfg(test)]") {
            let at = from + rel;
            let Some(open) = src[at..].find('{').map(|o| at + o) else { break };
            let (mut depth, mut i) = (0i32, open);
            let b = src.as_bytes();
            while i < b.len() {
                match b[i] {
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            out.push((at, i.min(src.len())));
            from = i.max(at + 1);
        }
        out
    }
    fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).expect("readable").flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let src = std::fs::read_to_string(&p).expect("utf-8");
                let spans = test_spans(&src);
                let mut at = 0usize;
                // The last few live lines: an iterator chain puts `.sum()` a
                // line or three below the `.map(|a| a.power)` it adds up.
                let mut recent: std::collections::VecDeque<&str> = Default::default();
                for (i, line) in src.lines().enumerate() {
                    let start = at;
                    at += line.len() + 1;
                    if spans.iter().any(|(a, b)| start >= *a && start < *b) {
                        continue;
                    }
                    let t = line.trim();
                    if t.starts_with("//") {
                        continue;
                    }
                    recent.push_back(t);
                    if recent.len() > 4 {
                        recent.pop_front();
                    }
                    if t.contains("saturating_") {
                        continue;
                    }
                    if ARITH.iter().chain(TOTALS.iter()).any(|pat| t.contains(pat)) {
                        out.push(format!("{}:{} — {t}", p.display(), i + 1));
                    }
                    // `.sum()` over a chain that reads a power or toughness —
                    // a block planner's incoming damage, a board's total power.
                    if (t.contains(".sum()") || t.contains(".sum::<i32>()"))
                        && recent.iter().any(|l| l.contains("power") || l.contains("toughness"))
                    {
                        out.push(format!("{}:{} — {t}", p.display(), i + 1));
                    }
                }
            }
        }
    }
    let mut bad = Vec::new();
    for crate_src in ["/../crabomination/src", "/../crabomination_base/src"] {
        let root = format!("{}{crate_src}", env!("CARGO_MANIFEST_DIR"));
        walk(std::path::Path::new(&root), &mut bad);
    }
    bad.sort();
    assert!(
        bad.is_empty(),
        "{} site(s) do plain arithmetic on a saturating rules quantity; use \
         `saturating_add` / `saturating_sub` (or widen to `i64`):\n  {}",
        bad.len(),
        bad.join("\n  "),
    );
}

/// CR 308.1 — a Kindred card always carries the creature type it shares.
///
/// "Kindred cards have another card type and one or more creature types": the
/// shared type is the whole reason the card type exists, so an empty
/// `creature_types` on a Kindred card is a defect that reads as a legal card.
/// Kozilek's Command and All Is Dust were `Kindred Instant` / `Kindred Sorcery`
/// with no Eldrazi on them, Crib Swap a `Kindred Instant` with no Shapeshifter;
/// six shipped that way, found by the subtype column of
/// `scripts/audit_printed_body.py`. The consumer is real —
/// `SelectionRequirement::HasCreatureType` over a spell, and a changeling's
/// every-type grant reads the same list.
///
/// That audit needs the oracle cache and skips what it cannot read; this needs
/// neither and cannot skip, which is why the class gets both.
///
/// ⚠ THE SAME RULE DOES NOT HOLD FOR PLANESWALKERS. It looks like it should
/// (CR 205.3k lists the types) and the first cut of this test asserted it —
/// then named six cards, and the oracle said three of them are right: The
/// Wanderer, The Wandering Emperor and The Eternal Wanderer all print
/// "Legendary Planeswalker" with nothing after it, and The Aetherspark prints
/// `— Equipment`. The other two (Dakkon, Ellywick) were real and are fixed.
/// A planeswalker's type is the oracle column's to check, not an invariant's.
#[test]
fn a_kindred_card_always_carries_the_creature_type_it_shares() {
    use crabomination::card::CardType;
    let mut bad: Vec<String> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if def.card_types.contains(&CardType::Kindred)
            && def.subtypes.creature_types.is_empty()
        {
            bad.push(format!("{}: Kindred with no creature type", def.name));
        }
    }
    bad.sort();
    assert!(
        bad.is_empty(),
        "{} Kindred card(s) with no creature type:\n  {}",
        bad.len(),
        bad.join("\n  "),
    );
}

/// CR 702.107 — the prowess KEYWORD and the prowess TRIGGER travel together.
///
/// `shortcut::prowess()`'s own doc states the convention: a factory declares
/// `Keyword::Prowess`, and the helper converts the tag into a functional
/// trigger — "the keyword itself remains in `card.keywords` for display +
/// future 'Prowess matters' payoffs to filter on". Nine shipped cards carried
/// the trigger with no keyword (Abbot of Keral Keep, Monastery Mentor, Drake
/// Hatcher, Meticulous Artisan, Jhessian Thief and four Prismari bodies), so
/// `has_keyword(&Keyword::Prowess)` was false for creatures that print it and
/// no filter could see them.
///
/// The other direction is fine and common — the keyword alone is the normal
/// spelling, and the engine mints the pump for it (see
/// `prowess_survives_an_unrelated_cast_trigger_and_is_not_doubled`, which is
/// the reason carrying BOTH is safe).
#[test]
fn a_card_with_the_prowess_trigger_also_carries_the_prowess_keyword() {
    use crabomination::card::Keyword;
    use crabomination::effect::shortcut::{prowess, prowess_trigger};
    // ⚠ EXACT EQUALITY, NOT THE PUMP'S SHAPE. "A `SpellCast` trigger whose
    // effect is +1/+1 until end of turn" is also Kami of the Hunt (Spirit or
    // Arcane), Lorehold's Lesson triggers and forty-odd other Kamigawa /
    // Strixhaven bodies — same pump, a different FILTER, and none of them
    // prowess. The claim here is narrow: a card built with the canonical
    // helper declares the keyword the helper's doc says it should.
    let canonical = [prowess(), prowess_trigger()];
    let mut bad: Vec<String> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        let has_trigger = def
            .triggered_abilities
            .iter()
            .any(|ta| canonical.contains(ta));
        if has_trigger && !def.keywords.contains(&Keyword::Prowess) {
            bad.push(def.name.to_string());
        }
    }
    bad.sort();
    assert!(
        bad.is_empty(),
        "{} card(s) with the prowess trigger and no `Keyword::Prowess`:\n  {}",
        bad.len(),
        bad.join("\n  "),
    );
}

/// CR 305.6 — a basic land type IS the intrinsic `{T}: Add <color>`, so giving
/// one to a land that does not print it makes the land that type to everything
/// else that reads one. The ten MDFC pathways print "Land" with a plain tap
/// ability and no subtype, and every face carried the matching basic type until
/// 2026-09-12: a fetch searching for a Swamp found Blightstep Pathway, landwalk
/// evaded over it, Domain counted it.
///
/// Both halves are pinned, because the type was there as a (redundant) way to
/// spell the mana: no land type on either face, and each face still taps for
/// exactly the one colour it prints.
#[test]
fn no_pathway_face_carries_a_basic_land_type() {
    use crabomination::effect::{Effect, ManaPayload};
    use crabomination::mana::Color as C;
    /// A pathway factory and the colour each of its two faces taps for.
    type Pathway = (fn() -> crabomination::card::CardDefinition, C, C);
    let pathways: [Pathway; 10] = [
        (crabomination::catalog::blightstep_pathway, C::Black, C::Red),
        (crabomination::catalog::darkbore_pathway, C::Black, C::Green),
        (crabomination::catalog::branchloft_pathway, C::Green, C::White),
        (crabomination::catalog::clearwater_pathway, C::Blue, C::Black),
        (crabomination::catalog::cragcrown_pathway, C::Red, C::Green),
        (crabomination::catalog::hengegate_pathway, C::White, C::Blue),
        (crabomination::catalog::riverglide_pathway, C::Blue, C::Red),
        (crabomination::catalog::barkchannel_pathway, C::Green, C::Blue),
        (crabomination::catalog::brightclimb_pathway, C::White, C::Black),
        (crabomination::catalog::needleverge_pathway, C::Red, C::White),
    ];
    let taps_for = |def: &crabomination::card::CardDefinition, want: C| {
        def.activated_abilities.iter().any(|a| {
            a.tap_cost
                && matches!(&a.effect, Effect::AddMana { pool: ManaPayload::Colors(c), .. }
                    if c.as_slice() == [want])
        })
    };
    for (factory, front_color, back_color) in pathways {
        let front = factory();
        let back = front.back_face.as_deref().expect("pathway has a back face");
        for face in [&front, back] {
            assert!(
                face.subtypes.land_types.is_empty(),
                "{} prints no land subtype but ships {:?}",
                face.name,
                face.subtypes.land_types,
            );
        }
        assert!(taps_for(&front, front_color), "{} lost its mana", front.name);
        assert!(taps_for(back, back_color), "{} lost its mana", back.name);
    }
}

/// CR 104.3c — **every draw is a draw that can deck you**, so no engine call
/// site may throw away the answer.
///
/// ⚠ `draw_one` returns `false` for two unrelated things and only one of them
/// is a deck-out ([`DrawOutcome`]); `draw_one_or_deck` is the caller-facing
/// form that arms the loss for the right one. Nineteen sites called `draw_one`
/// as a bare statement and discarded the result — every one of them a card that
/// says "draw a card" — so CR 104.3c applied to the draw step and to
/// `Effect::Draw` and to nothing else. The opening-hand loop even carried a
/// comment saying "a player short of seven cards will lose to the empty-library
/// SBA, which the normal draw path enforces", which it did not.
///
/// The rule this pins: a bare `self.draw_one(..);` statement is always wrong —
/// if the answer does not matter, the deck-out does. Use `draw_one_or_deck`.
#[test]
fn no_engine_draw_throws_away_the_deck_out() {
    let mut bad: Vec<String> = Vec::new();
    for rel in ["src/game/mod.rs", "src/game/effects/mod.rs", "src/game/stack.rs"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("crabomination")
            .join(rel);
        let src = std::fs::read_to_string(&path).expect("read engine source");
        for (i, line) in src.lines().enumerate() {
            let t = line.trim();
            if t.starts_with("self.draw_one(") && t.ends_with(");") {
                bad.push(format!("{rel}:{}  {t}", i + 1));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} bare `draw_one` statement(s) — the result is the deck-out, use \
         `draw_one_or_deck`:\n  {}",
        bad.len(),
        bad.join("\n  "),
    );
}

/// **A fan-out `PlayerRef` resolved singularly drops every seat but the first,
/// and it does it silently.** `GameState::resolve_player` carries a
/// `debug_assert!` that fires when the ref it is handed actually names more
/// than one seat; this is the gate on the gate.
///
/// ⚠ Seven shipped cards were behind it, and no `who:` census would have found
/// two of them: `Value::HandSizeOf(EachPlayer)` (Ill-Gotten Gains — every
/// player discarded *seat 0's* hand size) and the three graveyard-shuffle arms
/// (Mnemonic Nexus recycled one graveyard). The other five were `who:` fields
/// on `Search` (New Frontiers, Jace's −8, Krenko's Buzzcrusher), `LookAtTop`
/// (Case the Joint) and `UnlessPlayerPays` (Aether Rift). Field of Ruin had
/// been fixed by hand a pass earlier and its comment says exactly why — the
/// rest of the class was never swept.
///
/// The assert is the right instrument because it covers *execution*, not
/// source shape: it reads the seats the ref actually names, so it is silent
/// for `EachOpponent` at two players (exactly one opponent, the modelling the
/// whole catalog relies on) and loud the moment a set of two is collapsed.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "drops seats")]
fn a_fan_out_player_ref_resolved_singularly_is_a_panic() {
    use crabomination::effect::{Effect, PlayerRef, Value};
    use crabomination::game::effects::EffectContext;
    let mut g = two_player_game();
    // `Scry` shares its arm with `LookAtTop` / `Surveil` / `RearrangeTop`, and
    // that arm resolves `who` singularly — `EachPlayer` names both live seats.
    g.add_card_to_library(0, crabomination::catalog::forest());
    g.add_card_to_library(1, crabomination::catalog::forest());
    let _ = g.resolve_effect(
        &Effect::Scry { who: PlayerRef::EachPlayer, amount: Value::ONE },
        &EffectContext::for_spell(0, None, 0, 0),
    );
}

/// The same ref through the same arm with **one** seat in its set is silent —
/// `EachOpponent` at two players is the exact modelling ~100 cards ship, and a
/// gate that failed on it would be a gate nobody could keep.
#[test]
fn a_fan_out_player_ref_naming_one_seat_resolves_singularly() {
    use crabomination::effect::{Effect, PlayerRef, Value};
    use crabomination::game::effects::EffectContext;
    let mut g = two_player_game();
    g.add_card_to_library(1, crabomination::catalog::forest());
    g.resolve_effect(
        &Effect::Scry { who: PlayerRef::EachOpponent, amount: Value::ONE },
        &EffectContext::for_spell(0, None, 0, 0),
    )
    .expect("one opponent is one seat");
}

/// A printed "you may …" is a *resolution choice*, and modelling one as the
/// bare effect is a real bug in two directions: the controller can be forced
/// into something that loses the game (a draw from an empty library, CR
/// 104.3c, at game 400 k of a training run), and the bot loses a decision it
/// should own. Thirty-eight shipped cards carried one — Coastal Piracy,
/// Rhystic Study, Mystic Remora, Jeskai Elder, both Enchantresses, Suture
/// Priest, Avenger of Zendikar, Karmic Justice among them — found by
/// `scripts/audit_dropped_may.py` and by this gate, and fixed together; this
/// is what stops the class coming back, since nothing else in the suite
/// compares a definition against its printed text.
///
/// The oracle is the committed Scryfall cache and the model is the
/// definition's `{:?}` rendering — the same single-oracle device
/// `CardDefinition::wants_converge` uses, and for the same reason: a
/// hand-written walker over 130-odd `Effect` variants is the rot this
/// codebase has been bitten by. Over-permissive on purpose: any optional
/// spelling *anywhere* in the card satisfies it, so this catches a card that
/// models no choice at all, not a card that models one in the wrong place.
///
/// ⚠ **The phrase table is the precision.** Only phrasings whose "may" is a
/// resolution choice belong in it. "you may pay" (kicker / ward / multikicker
/// reminder text), "you may search" (CR 701.23c — a hidden-zone search may
/// always fail to find, so the engine's `Decision::SearchLibrary` already
/// models it), "you may sacrifice" / "you may exile" / "you may return"
/// (additional and alternative *costs*) and "you may mill" (dredge reminder
/// text) were each measured and are each majority false positive — 308 of 519
/// "unmodelled" for "you may pay" alone. Each row carries its own vacuity
/// floor so a phrase that stops matching fails loudly instead of going quiet.
#[test]
fn every_printed_you_may_is_a_choice() {
    /// Every way a definition can spell "the controller may decline" — the
    /// `May…` primitives, and the *shapes* that carry the choice without a
    /// name (`up_to`, a zero minimum, an any-number selector), which is the
    /// same list `scripts/audit_dropped_may.py` keeps and for the same reason.
    const OPTIONAL: [&str; 13] = [
        "MayDo", "MayPay", "MayCast", "MayDoElse", "MayPayOrElse", "Optional", "ChooseMode",
        "AnyNumber", "up_to", "min_targets: 0", "OneOf", "one_of",
        // CR 614.1a's "you may create … instead" (Flitwing): the replacement
        // itself is the controller's choice.
        "TokensMayBecome",
    ];
    /// `(printed phrase, phrasing to exclude, vacuity floor)`, lowercased and
    /// matched against the oracle with reminder text removed.
    const PHRASES: [(&str, Option<&str>, usize); 7] = [
        ("you may draw a card", None, 30),
        // "you may gain control of" is a different mechanic with its own
        // modelling; the life-gain phrasings are the resolution choice.
        ("you may gain", Some("you may gain control"), 20),
        ("you may put a +1/+1 counter", None, 15),
        ("you may destroy", None, 15),
        ("you may create", None, 15),
        ("you may move", None, 3),
        // The sentence, not the prefix: "You may shuffle." is Ponder's own
        // choice, "you may shuffle up to four target cards" is an `up_to`
        // pick the engine already asks for.
        ("you may shuffle.", None, 2),
    ];
    let cache = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../scripts/.scryfall_cache.json");
    let text = std::fs::read_to_string(&cache).expect("the committed Scryfall cache");
    let oracle: serde_json::Value = serde_json::from_str(&text).expect("cache is JSON");

    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut checked = [0usize; PHRASES.len()];
    let mut bad: Vec<String> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        // Printed with six texts; the cache holds another than the catalog's.
        if def.name == "Sly Spy" {
            continue;
        }
        // A miss is a synthesized name with no printing; a non-object entry is
        // the cache's own "looked up, not found" marker.
        let Some(printed) =
            oracle.get(def.name).and_then(|c| c.get("oracle_text")).and_then(|t| t.as_str())
        else {
            continue;
        };
        // Reminder text is parenthesised and is never the card's own choice:
        // myriad's "you may create a token copy", kicker's "you may pay",
        // dredge's "you may mill". Stripping it is what makes a phrase like
        // "you may create" precise enough to gate on at all.
        let mut lower = String::new();
        let mut depth = 0usize;
        for ch in printed.to_lowercase().chars() {
            match ch {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                c if depth == 0 => lower.push(c),
                _ => {}
            }
        }
        let mut rendered: Option<String> = None;
        for (i, (phrase, except, _)) in PHRASES.iter().enumerate() {
            if !lower.contains(phrase) {
                continue;
            }
            if except.is_some_and(|e| lower.contains(e) && !lower.replace(e, "").contains(phrase)) {
                continue;
            }
            checked[i] += 1;
            let r = rendered.get_or_insert_with(|| format!("{def:?}"));
            if !OPTIONAL.iter().any(|k| r.contains(k)) {
                bad.push(format!("{}  (\"{phrase}\")", def.name));
            }
        }
    }
    for (i, (phrase, _, floor)) in PHRASES.iter().enumerate() {
        assert!(
            checked[i] >= *floor,
            "only {} card(s) print \"{phrase}\" (floor {floor}) — the scan has gone vacuous",
            checked[i],
        );
    }
    bad.sort();
    bad.dedup();
    assert!(
        bad.is_empty(),
        "{} card(s) print a \"you may\" and model it as mandatory — wrap the body in \
         `Effect::MayDo`:\n  {}",
        bad.len(),
        bad.join("\n  "),
    );
}


/// CR 602.1 — an Aura printing "{cost}: Enchanted creature …" (outside a
/// quoted grant) has that ability itself: its controller activates it. Written
/// as an `EquipBonus` / `GrantActivatedAbility` grant, the host's controller
/// held it — on an opponent's creature, the wrong seat (Freed from the Real,
/// Firebreathing, Regeneration and five more, 2026-12-04).
#[test]
fn an_auras_own_ability_is_not_granted_to_its_host() {
    use crabomination::effect::StaticEffect;
    let cache = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/.scryfall_cache.json");
    let oracle: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&cache).expect("the committed Scryfall cache")).expect("JSON");
    let mut seen: HashSet<&'static str> = HashSet::new();
    let (mut checked, mut bad) = (0usize, Vec::new());
    for factory in all_known_factories() {
        let def = factory();
        if !def.is_aura() || !seen.insert(def.name) {
            continue;
        }
        let Some(printed) = oracle.get(def.name).and_then(|c| c.get("oracle_text")).and_then(|t| t.as_str()) else {
            continue;
        };
        let own = printed.lines().any(|l| {
            let l = l.to_lowercase();
            !l.contains('"') && l.starts_with('{') && l.split_once(": ").is_some_and(|(_, e)| e.contains("enchanted "))
        });
        // A card that also grants a quoted ability (Ocular Halo's "{T}: Draw a
        // card") rightly carries a grant beside its own.
        if !own || printed.contains("\"{") {
            continue;
        }
        checked += 1;
        let granted = def.equipped_bonus.as_ref().is_some_and(|b| !b.activated_abilities.is_empty())
            || def.static_abilities.iter().any(|sa| matches!(sa.effect, StaticEffect::GrantActivatedAbility { .. }));
        if granted {
            bad.push(def.name);
        }
    }
    assert!(checked >= 20, "only {checked} Auras print their own ability — the scan has gone vacuous");
    assert!(bad.is_empty(), "Auras granting their own ability to the host: {bad:?}");
}

// ── Census: a friendly-filtered slot whose verb reads hostile ──────────────

/// ⚠ **A census, not a gate.** It prints the size of a known bot-quality gap
/// so the next run can price the fix instead of guessing at it.
///
/// `auto_target_for_effect_*` picks a seat to prefer from
/// `Effect::prefers_friendly_target`, which classifies the **verb**. When the
/// slot's own filter already says `ControlledByYou`, the verb cannot be wrong
/// about whose permanent it is — but the picker does not read the filter, so a
/// verb that defaults to hostile (every blink: `ExileAndReturnToOwner`,
/// `ExileReturnToOwnerNextEndStep`) ranks the opponent's board first and, on a
/// `min_targets: 0` slot, declines rather than pick your own creature. Eerie
/// Interlude and Hide on the Ceiling are both on it.
///
/// The fix is **not** "make blink friendly": the same effects are used
/// hostilely (Mystifying Maze blinks an *attacking* creature), so the answer
/// has to come from the slot's filter. What that costs is the number below —
/// every one of these cards would have its auto-target seat preference change,
/// which is a 2-player bot-policy change and re-blesses golden traces. Price
/// it before taking it.
///
/// Run: `cargo nextest run -p crabomination_tests --test core_rules \
///   -E 'test(friendly_filtered_slot)' --run-ignored all --no-capture`
#[test]
#[ignore = "census; prints, run manually with --run-ignored all --nocapture"]
fn friendly_filtered_slot_with_a_hostile_verb_census() {
    use crabomination::card::SelectionRequirement as R;

    /// Does this requirement force "a permanent you control" on every branch?
    fn forces_your_control(req: &R) -> bool {
        match req {
            R::ControlledByYou => true,
            R::And(a, b) => forces_your_control(a) || forces_your_control(b),
            R::Or(a, b) => forces_your_control(a) && forces_your_control(b),
            _ => false,
        }
    }

    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut hits: Vec<&'static str> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        let mut effects: Vec<&crabomination::effect::Effect> = vec![&def.effect];
        effects.extend(def.triggered_abilities.iter().map(|t| &t.effect));
        effects.extend(def.activated_abilities.iter().map(|a| &a.effect));
        for eff in effects {
            if eff.prefers_friendly_target() {
                continue;
            }
            if eff.primary_target_filter().is_some_and(forces_your_control) {
                hits.push(def.name);
                break;
            }
        }
    }
    hits.sort_unstable();
    println!(
        "\n{} cards pair a `ControlledByYou` target slot with a verb the \
         classifier calls hostile.\n",
        hits.len(),
    );
    for n in &hits {
        println!("  {n}");
    }
}

/// CR 601.2f — every static the spell-cost walks match is one the
/// cost-static source filter admits (`static_affects_spell_cost`). The bot's
/// affordability read walks only the sources that filter keeps, so a missing
/// variant silently drops the discount — three were missing (Zimone,
/// Infinite Analyst's per-counter discount; Advanced Reconstruction's
/// non-hand one; Gonti, Canny Acquisitor's spells-you-don't-own one) and a
/// strict six-seat pod tripped the reduction audit (seed 22024). Read off the
/// source: the variants `cost_reduction_for_spell_full_over`,
/// `extra_cost_for_spell_over` and `colored_spell_tax_for_spell_over` name
/// against the ones the filter lists.
#[test]
fn every_static_the_spell_cost_walks_read_is_admitted_by_the_cost_filter() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let actions = std::fs::read_to_string(format!("{root}/crabomination/src/game/actions.rs")).expect("actions.rs");
    let effect = std::fs::read_to_string(format!("{root}/crabomination_base/src/effect.rs")).expect("effect.rs");
    let body = |src: &str, head: &str| -> String {
        let start = src.find(head).unwrap_or_else(|| panic!("{head} not found"));
        let rest = &src[start..];
        let end = rest.find("\n}\n").map_or(rest.len(), |e| e + 3);
        rest[..end].to_string()
    };
    let names = |text: &str, prefix: &str| -> HashSet<String> {
        text.match_indices(prefix)
            .map(|(i, _)| text[i + prefix.len()..].chars().take_while(|c| c.is_alphanumeric()).collect::<String>())
            .filter(|n| !n.is_empty())
            .collect()
    };
    let filter = names(&body(&effect, "pub fn static_affects_spell_cost("), "SE::");
    let mut read: HashSet<String> = HashSet::new();
    for head in [
        "pub(crate) fn cost_reduction_for_spell_full_over",
        "pub(crate) fn extra_cost_for_spell_over",
        "pub(crate) fn colored_spell_tax_for_spell_over",
    ] {
        read.extend(names(&body(&actions, head), "StaticEffect::"));
    }
    // The walks' tails read the *cast* card's own `SelfCost*` / `CastSelf*` statics, which
    // the source filter is not about.
    let mut missing: Vec<String> =
        read.into_iter().filter(|n| !n.starts_with("SelfCost") && !n.starts_with("CastSelf") && !filter.contains(n)).collect();
    missing.sort();
    assert!(missing.is_empty(), "spell-cost statics the cost filter drops: {missing:?}");
}

/// Index 0 of a library is its TOP (`Player::draw_top` takes `remove(0)`), so
/// `library.last()`, `library.pop()` and `library.iter().rev()` read the
/// BOTTOM. Five "top card" effects read it that way (Crumbling Sanctuary,
/// Desperate Research, Psychic Battle, Game Preserve, Clear the Land). A site
/// that means the bottom says so with "bottom" on its line or the line above.
#[test]
fn library_top_is_index_zero() {
    const PATTERNS: [&str; 4] = ["library.last()", "library.last_mut()", "library.pop()", "library.iter().rev()"];
    fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).expect("readable").flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
                continue;
            }
            if p.extension().is_none_or(|x| x != "rs") {
                continue;
            }
            let src = std::fs::read_to_string(&p).expect("utf-8");
            let lines: Vec<&str> = src.lines().collect();
            // Whitespace-free text, each kept char's line: a chain split over
            // lines (`.library\n.iter()\n.rev()`) still matches.
            let mut flat = String::new();
            let mut line_of = Vec::new();
            for (i, l) in lines.iter().enumerate() {
                let code = l.split("//").next().unwrap_or("");
                for ch in code.chars().filter(|c| !c.is_whitespace()) {
                    flat.push(ch);
                    line_of.push(i);
                }
            }
            for pat in PATTERNS {
                let mut from = 0;
                while let Some(rel) = flat[from..].find(pat) {
                    let at = from + rel;
                    from = at + pat.len();
                    let ln = line_of[at + pat.len() - 1];
                    let says_bottom = lines[ln.saturating_sub(1)..=ln].iter().any(|l| l.contains("bottom"));
                    if !says_bottom {
                        out.push(format!("{}:{} — {}", p.display(), ln + 1, lines[ln].trim()));
                    }
                }
            }
        }
    }
    let mut hits = Vec::new();
    for dir in ["game", "server"] {
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../crabomination/src").join(dir), &mut hits);
    }
    assert!(hits.is_empty(), "a library read from its end (index 0 is the top):\n  {}", hits.join("\n  "));
}

/// CR 205.3 / 305.7 / 613.1d — a battlefield permanent's creature-ness and
/// types are its current ones. The printed reads left under `game/` are off
/// the battlefield (a spell, a graveyard card), inside the layer pass, or
/// base-characteristic reads; new battlefield code goes through
/// `computed_is_creature`, `computed_has_card_type`,
/// `permanent_has_creature_type` and `permanent_has_land_type`. A ratchet:
/// the counts may only fall.
#[test]
fn printed_type_line_reads_only_shrink() {
    const CAPS: [(&str, usize); 7] = [
        ("definition.is_creature()", 69),
        ("definition.subtypes.creature_types.contains", 22),
        ("definition.subtypes.land_types.contains", 10),
        ("definition.has_creature_type(", 2),
        ("definition.is_artifact()", 7),
        ("definition.is_enchantment()", 0),
        ("definition.is_planeswalker()", 5),
    ];
    fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).expect("readable").flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs")
                && !p.ends_with("layers.rs")
                && !p.ends_with("creature_type.rs")
            {
                let src = std::fs::read_to_string(&p).expect("utf-8");
                out.extend(src.lines().map(|l| l.split("//").next().unwrap_or("").to_string()));
            }
        }
    }
    let mut code = Vec::new();
    walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../crabomination/src/game"), &mut code);
    for (pat, cap) in CAPS {
        let n: usize = code.iter().map(|l| l.matches(pat).count()).sum();
        assert!(n <= cap, "{n} printed `{pat}` reads under game/ (cap {cap}): use the layer-aware helper");
    }
}

/// CR 608.2d — a parked ask that prompted a seat must name it. A seat-less
/// `PendingEffectState` is answered by the resume's owner (the caster), so
/// an arm that gated on `seat_prompts(p)` / `seat_suspends(p)` for anyone
/// else — and `ctx.controller` is a fan-out's opponent under `EachPlayerDoes`
/// — had the caster answer for them (26 sites, 2026-10-08, off "each
/// opponent may draw"). Wrap with `PendingEffectState::seated(p, …)` or use a
/// variant `answering_player` maps. `scripts/audit_seatless_ask.py` is the
/// same scan.
#[test]
fn a_parked_ask_names_the_seat_it_prompted() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../crabomination/src/game");
    let types = std::fs::read_to_string(root.join("types.rs")).expect("types.rs");
    let body = &types[types.find("fn answering_player").expect("answering_player")..];
    let body = &body[..body.find("\n    }\n").expect("end of answering_player")];
    let seated: Vec<&str> = body
        .split("PendingEffectState::")
        .skip(1)
        .map(|s| s.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or(""))
        .collect();
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).expect("engine source dir") {
            let p = e.expect("dir entry").path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(&root, &mut files);
    files.sort();
    let (mut bad, mut parked) = (Vec::new(), 0usize);
    for f in &files {
        let text = std::fs::read_to_string(f).expect("engine source file");
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let Some(at) = line.find("PendingEffectState::") else { continue };
            let variant: String = line[at + 20..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            let before = lines[i.saturating_sub(8)..=i].join("\n");
            if !before.contains("suspend_signal = Some") && !before.contains("suspend_signal =\n") {
                continue;
            }
            parked += 1;
            if variant == "Seated" || seated.contains(&variant.as_str()) || lines[i.saturating_sub(2)..=i].iter().any(|l| l.contains("seated(")) {
                continue;
            }
            let gate = (i.saturating_sub(60)..=i).rev().find_map(|j| {
                ["seat_prompts(", "seat_suspends("].iter().find_map(|g| lines[j].find(g).map(|k| lines[j][k..].to_string()))
            });
            if let Some(gate) = gate {
                bad.push(format!("{}:{}: {variant} after {gate}", f.display(), i + 1));
            }
        }
    }
    assert!(parked >= 40, "the scan found only {parked} parked asks — it has gone vacuous");
    assert!(bad.is_empty(), "{} parked ask(s) prompt a seat and name none:\n  {}", bad.len(), bad.join("\n  "));
}

/// CR 601.2c — the cast path rejects a cast that leaves a required slot of a
/// multi-slot spell empty (`Effect::required_target_slots`), so a spell that
/// prints "up to N target" / "any number of target" must declare those slots
/// optional or it can't be cast short. Ratchet over the oracle cache: no
/// spell that requires two or more slots prints an optional target phrase,
/// bar the reviewed rows where that phrase lies past the required slots.
#[test]
fn spells_requiring_two_targets_print_no_optional_target() {
    use crabomination::effect::Effect;
    /// Reviewed: a divided amount needs at least one target (CR 601.2d), so
    /// "divided among any number of targets" plus a target opponent is two.
    /// Friendly Rivalry requires its two creatures and makes only the third
    /// slot (the "up to one other" legend) optional (`OptionalTargets { min: 2 }`).
    /// Rhino's Rampage's "up to one" is its reflexive trigger's target (CR
    /// 603.7d), chosen when that triggers, not a slot of the cast. Magma Opus
    /// taps two target permanents and divides among at least one more.
    const REVIEWED: &[&str] = &["Fiery Justice", "Friendly Rivalry", "Magma Opus", "Rhino's Rampage"];
    let raw = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../scripts/.scryfall_cache.json"))
        .expect(".scryfall_cache.json");
    let cache: std::collections::HashMap<String, serde_json::Value> = serde_json::from_str(&raw).expect("JSON object");
    let mut seen: HashSet<&'static str> = HashSet::new();
    let (mut strict, mut bad) = (0usize, Vec::new());
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) || def.is_permanent() {
            continue;
        }
        let Some(text) = cache.get(def.name).and_then(|c| c.get("oracle_text")).and_then(|t| t.as_str()) else {
            continue;
        };
        let text = text.to_lowercase();
        let optional = text.contains("any number of target")
            || text.match_indices("up to ").any(|(i, _)| text[i..].split('.').next().is_some_and(|c| c.contains("target")));
        let modes: Vec<Option<usize>> = match &def.effect {
            Effect::ChooseMode(m) => (0..m.len()).map(Some).collect(),
            _ => vec![None],
        };
        for mode in modes {
            if def.effect.required_target_slots(mode, 0, false).is_some_and(|r| r >= 2) {
                strict += 1;
                if optional && !REVIEWED.contains(&def.name) {
                    bad.push(format!("{} (mode {mode:?})", def.name));
                }
            }
        }
    }
    assert!(strict >= 100, "only {strict} spells require two slots — the walk has gone vacuous");
    assert!(bad.is_empty(), "{} spell(s) require every slot but print an optional target:\n  {}", bad.len(), bad.join("\n  "));
}

/// Bug fix (seed 22104, a 4-seat pod): `GainControl`'s `to` is ONE new
/// controller, resolved by the singular `resolve_player`, so a fan-out ref
/// there ("an opponent gains control" written as `EachOpponent`) panics at
/// 3+ seats. Five cards had it; no card may.
#[test]
fn no_gain_control_hands_a_permanent_to_a_set_of_players() {
    use crabomination::effect::Effect;
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut hits: Vec<&'static str> = Vec::new();
    let bad = |e: &Effect| matches!(e, Effect::GainControl { to: Some(p), .. } if p.is_fan_out());
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        let mut effects: Vec<&Effect> = vec![&def.effect];
        effects.extend(def.triggered_abilities.iter().map(|t| &t.effect));
        effects.extend(def.activated_abilities.iter().map(|a| &a.effect));
        effects.extend(def.loyalty_abilities.iter().map(|a| &a.effect));
        if effects.iter().any(|e| e.any_nested(&bad)) {
            hits.push(def.name);
        }
    }
    assert!(hits.is_empty(), "GainControl to a fan-out PlayerRef: {hits:?}");
}

/// Bug fix (rulings pass 3451-3650): a "you may discard your hand" body written
/// as `Discard { You, Const(99) }` reads to `may_do_cost_unpayable` as 99 cards
/// to pay, so the may was never offered (Clive, Ifrit's Dominant; Vaultguard
/// Trooper). "Your hand" is `Value::HandSizeOf(You)`.
#[test]
fn no_optional_discard_your_hand_is_a_huge_constant() {
    use crabomination::effect::{Effect, Selector, Value};
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut hits: Vec<&'static str> = Vec::new();
    let huge = |e: &Effect| {
        matches!(e, Effect::Discard { who: Selector::You, amount: Value::Const(n), .. } if *n >= 10)
    };
    let bad = |e: &Effect| matches!(e, Effect::MayDo { body, .. } if body.any_nested(&huge));
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        let mut effects: Vec<&Effect> = vec![&def.effect];
        effects.extend(def.triggered_abilities.iter().map(|t| &t.effect));
        effects.extend(def.activated_abilities.iter().map(|a| &a.effect));
        effects.extend(def.loyalty_abilities.iter().map(|a| &a.effect));
        if effects.iter().any(|e| e.any_nested(&bad)) {
            hits.push(def.name);
        }
    }
    assert!(hits.is_empty(), "MayDo discarding a huge constant: {hits:?}");
}

/// Bug fix (seed 31401, a 4-seat pod with Zurzoth's deck): `Search`'s `who`
/// is ONE searcher, resolved by the singular `resolve_player`, so Hired
/// Giant's "each other player may search" written as `who: EachOpponent`
/// searched one library and panicked the debug fan-out guard at 3+ seats.
/// A per-player search wraps the body in `EachPlayerDoes`.
#[test]
fn no_library_search_names_a_set_of_searchers() {
    use crabomination::effect::Effect;
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut hits: Vec<&'static str> = Vec::new();
    let bad = |e: &Effect| {
        matches!(
            e,
            Effect::Search { who, .. } | Effect::SearchZones { who, .. } | Effect::SearchPickedBy { who, .. }
                if who.is_fan_out()
        )
    };
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        let mut effects: Vec<&Effect> = vec![&def.effect];
        effects.extend(def.triggered_abilities.iter().map(|t| &t.effect));
        effects.extend(def.activated_abilities.iter().map(|a| &a.effect));
        effects.extend(def.loyalty_abilities.iter().map(|a| &a.effect));
        if effects.iter().any(|e| e.any_nested(&bad)) {
            hits.push(def.name);
        }
    }
    assert!(hits.is_empty(), "Search with a fan-out searcher: {hits:?}");
}

/// CR 601.2f — every board-source cost tax the extra-cost walk charges must be
/// admitted by `static_affects_spell_cost`, or the bot's narrowed
/// `CostStaticSources` list drops the source and misprices the spell (the
/// long pod test's cost-static audit fired on Arachne's chosen-card-type tax
/// against Generous Gift, 2026-10-14).
#[test]
fn the_cost_source_filter_admits_the_chosen_card_type_tax() {
    use crabomination::effect::{StaticEffect, static_affects_spell_cost};
    assert!(static_affects_spell_cost(&StaticEffect::ChosenCardTypeSpellsCostMore { amount: 1 }));
}

/// A move's destination names ONE player: `ZoneDest`'s controller / owner is
/// read with the singular resolver, so a fan-out `PlayerRef` there drops every
/// seat but one — a debug-assert panic in an N-seat pod (Verdant Mastery's
/// "under an opponent's control", 14-seat pod seed 31501). Bug fix.
#[test]
fn no_move_destination_names_a_fan_out_player() {
    use serde_json::Value;
    const FAN_OUT: &[&str] = &["EachOpponent", "EachPlayer", "EachTeammate", "EachPlayerWithoutMaxSpeed"];
    fn fans(v: &Value) -> bool {
        v.as_str().is_some_and(|s| FAN_OUT.contains(&s))
    }
    fn dest_fans(v: &Value) -> bool {
        let Value::Object(m) = v else { return false };
        m.get("Hand").is_some_and(fans)
            || m.get("Battlefield").and_then(|b| b.get("controller")).is_some_and(fans)
            || m.get("Library").and_then(|b| b.get("who")).is_some_and(fans)
    }
    fn walk(v: &Value, hit: &mut bool) {
        match v {
            Value::Object(map) => {
                for (k, inner) in map {
                    if k == "to" && dest_fans(inner) {
                        *hit = true;
                    }
                    walk(inner, hit);
                }
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, hit)),
            _ => {}
        }
    }
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut bad = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        let mut hit = false;
        walk(&serde_json::to_value(&def).expect("CardDefinition serializes"), &mut hit);
        if hit {
            bad.push(def.name);
        }
    }
    bad.sort_unstable();
    assert!(bad.is_empty(), "a move destination fans out: {bad:?}");
}

/// CR 702.190a — a printed `Keyword::Sneak(cost)` is display only; the cast
/// lives in `alternative_cost`. Raphael's Technique, Elektra and Leonardo,
/// Cutting Edge carried the keyword alone and could never be sneaked. Bug fix.
#[test]
fn every_sneak_keyword_has_its_alternative_cost() {
    use crabomination::card::Keyword;
    let mut bad = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        for kw in def.keywords.iter() {
            if let Keyword::Sneak(c) = kw
                && !def.alternative_cost.as_ref().is_some_and(|a| a.sneak && a.mana_cost == *c)
            {
                bad.push(def.name);
            }
        }
    }
    bad.sort_unstable();
    bad.dedup();
    assert!(bad.is_empty(), "sneak keyword without its alt cost: {bad:?}");
}

/// CR 601.2c — `OtherThanTargetSlot` is a targeting-time filter (it reads the
/// slots being chosen and is vacuously true otherwise), so inside a
/// non-target selector it excludes nothing: Intimidation Bolt's "other
/// creatures can't attack" also stopped its own target, and Sigil Blessing's
/// "other creatures you control" pumped it twice. Exclude a resolved target
/// with `Selector::EachPermanentExceptTargets`. Bug fix.
#[test]
fn no_board_selector_filters_on_a_target_slot() {
    fn has_slot(v: &serde_json::Value) -> bool {
        match v {
            serde_json::Value::Object(m) => m.contains_key("OtherThanTargetSlot") || m.values().any(has_slot),
            serde_json::Value::Array(a) => a.iter().any(has_slot),
            _ => false,
        }
    }
    fn walk(v: &serde_json::Value, hit: &mut bool) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, sub) in m {
                    if matches!(k.as_str(), "EachPermanent" | "EachMatching" | "CardsInZone") && has_slot(sub) {
                        *hit = true;
                    }
                    walk(sub, hit);
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, hit)),
            _ => {}
        }
    }
    let mut bad = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        let mut hit = false;
        walk(&serde_json::to_value(&def).expect("CardDefinition serializes"), &mut hit);
        if hit {
            bad.push(def.name);
        }
    }
    bad.sort_unstable();
    bad.dedup();
    assert!(bad.is_empty(), "a board selector reads a target slot: {bad:?}");
}

/// CR 502.3 — the untap-step readers (`untap_prevented_by_static` and the
/// untap step's own walk) know three `PreventUntap` shapes: `This`,
/// `AttachedTo(This)` and `EachPermanent(..)`; any other selector silently
/// never locks (Stop Cold carried `AttachedToMe`, "what is attached to me").
#[test]
fn every_prevent_untap_static_uses_a_shape_the_untap_step_reads() {
    fn ok(sel: &serde_json::Value) -> bool {
        match sel {
            serde_json::Value::String(s) => s == "This",
            serde_json::Value::Object(m) if m.len() == 1 => {
                m.get("AttachedTo").is_some_and(|i| i == "This") || m.contains_key("EachPermanent")
            }
            _ => false,
        }
    }
    fn walk(v: &serde_json::Value, hit: &mut bool) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, sub) in m {
                    if matches!(k.as_str(), "PreventUntap" | "PreventUntapGlobal")
                        && let Some(sel) = sub.get("applies_to")
                        && !ok(sel)
                    {
                        *hit = true;
                    }
                    walk(sub, hit);
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, hit)),
            _ => {}
        }
    }
    let mut bad = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        let mut hit = false;
        walk(&serde_json::to_value(&def).expect("CardDefinition serializes"), &mut hit);
        if hit {
            bad.push(def.name);
        }
    }
    bad.sort_unstable();
    bad.dedup();
    assert!(bad.is_empty(), "a PreventUntap selector the untap step can't read: {bad:?}");
}

/// CR 303.4 / 301.5 — nothing is attached to an Aura or an Equipment, so its
/// own abilities naming "the permanents attached to this" select nothing
/// (Soul Channeling's regeneration, Stop Cold's untap lock). Abilities it
/// *grants* (`equipped_bonus`, the `Grant*` statics) run on the host, where
/// that selector is right.
#[test]
fn no_aura_or_equipment_selects_what_is_attached_to_itself() {
    fn walk(v: &serde_json::Value, hit: &mut bool) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, sub) in m {
                    if matches!(
                        k.as_str(),
                        "equipped_bonus" | "GrantActivatedAbility" | "GrantTriggeredAbility" | "GrantStaticAbility"
                    ) {
                        continue;
                    }
                    if k == "AttachedToMe" && sub == "This" {
                        *hit = true;
                    }
                    walk(sub, hit);
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, hit)),
            _ => {}
        }
    }
    let mut bad = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        let attachable = def.subtypes.enchantment_subtypes.contains(&crabomination::card::EnchantmentSubtype::Aura)
            || def.subtypes.artifact_subtypes.contains(&crabomination::card::ArtifactSubtype::Equipment);
        if !attachable {
            continue;
        }
        let mut hit = false;
        walk(&serde_json::to_value(&def).expect("CardDefinition serializes"), &mut hit);
        if hit {
            bad.push(def.name);
        }
    }
    bad.sort_unstable();
    bad.dedup();
    assert!(bad.is_empty(), "an Aura / Equipment selects what is attached to itself: {bad:?}");
}

/// CR 601.2c / 800 — "for each opponent, … up to one target … that player
/// controls" names one target per opponent, and a pod seats up to eight
/// (seven opponents): a `ForEachOpponentTarget` whose `ApplyToTargets` ceiling
/// is below seven silently drops opponents past it. Shellshock carried 1 and
/// thirteen cards 5. Bug fix. (Protector of the Wastes reuses the wrapper for
/// "two targets controlled by different players".)
#[test]
fn for_each_opponent_targets_reach_every_opponent_of_an_eight_seat_pod() {
    fn ceilings(v: &serde_json::Value, inside: bool, out: &mut Vec<u64>) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, sub) in m {
                    let here = inside || k == "ForEachOpponentTarget";
                    if here && k == "max_targets" {
                        out.extend(sub.as_u64());
                    }
                    ceilings(sub, here, out);
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| ceilings(x, inside, out)),
            _ => {}
        }
    }
    let (mut bad, mut seen) = (Vec::new(), 0);
    for factory in all_known_factories() {
        let def = factory();
        if def.name == "Protector of the Wastes" {
            continue;
        }
        let mut out = Vec::new();
        ceilings(&serde_json::to_value(&def).expect("CardDefinition serializes"), false, &mut out);
        seen += usize::from(!out.is_empty());
        if out.iter().any(|&n| n < 7) {
            bad.push(def.name);
        }
    }
    assert!(seen >= 20, "the walk found only {seen} per-opponent target cards — has the serde shape changed?");
    bad.sort_unstable();
    bad.dedup();
    assert!(bad.is_empty(), "a per-opponent target ceiling below seven: {bad:?}");
}

/// "Destroy all X" is one simultaneous destroy (CR 608.2c, `Effect::Destroy`
/// over `EachPermanent`), not a `ForEach` of single destroys: the bot's sweep
/// readers (`keyword_shield`, `modal_wipe`, `mode_life`) and Dr. McCoy's
/// replacement match only the former. 49 wraths had shipped as the latter.
#[test]
fn no_wrath_is_a_for_each_of_single_destroys() {
    use crabomination::card::{CardDefinition, Selector};
    use crabomination::effect::Effect;
    fn bad(e: &Effect) -> bool {
        e.any_nested(&|e| {
            matches!(e, Effect::ForEach { selector: Selector::EachPermanent(_), body }
                if matches!(**body, Effect::Destroy { what: Selector::TriggerSource }
                    | Effect::DestroyNoRegen { what: Selector::TriggerSource }))
        })
    }
    fn walk(d: &CardDefinition) -> bool {
        bad(&d.effect)
            || d.triggered_abilities.iter().any(|t| bad(&t.effect))
            || d.activated_abilities.iter().any(|a| bad(&a.effect))
            || d.loyalty_abilities.iter().any(|a| bad(&a.effect))
            || d.back_face.as_deref().is_some_and(walk)
    }
    let mut hits: Vec<&'static str> =
        all_known_factories().into_iter().map(|f| f()).filter(walk).map(|d| d.name).collect();
    hits.sort();
    hits.dedup();
    assert!(hits.is_empty(), "write these as Effect::Destroy {{ what: EachPermanent(..) }}: {hits:?}");
}

/// Every "Phyrexian Germ" token is a Phyrexian **Germ** (living weapon, CR
/// 702.92a); sixteen defs had shipped typed Phyrexian only.
#[test]
fn every_phyrexian_germ_token_is_a_germ() {
    use crabomination::card::{CreatureType, TokenDefinition};
    use crabomination::effect::Effect;
    fn bad(t: &TokenDefinition) -> bool {
        t.name == "Phyrexian Germ" && !t.subtypes.creature_types.contains(&CreatureType::Germ)
    }
    let mut hits: Vec<&'static str> = Vec::new();
    for f in all_known_factories() {
        let d = f();
        let mut effects: Vec<&Effect> = vec![&d.effect];
        effects.extend(d.triggered_abilities.iter().map(|t| &t.effect));
        effects.extend(d.activated_abilities.iter().map(|a| &a.effect));
        if effects.iter().any(|e| e.any_nested(&|e| matches!(e, Effect::CreateToken { definition, .. } if bad(definition)))) {
            hits.push(d.name);
        }
    }
    assert!(hits.is_empty(), "{hits:?}");
}

/// CR 702.124c — "Partner with [name]" prints an ETB trigger ("target player
/// may put [name] into their hand from their library"); the keyword alone is
/// deck construction. Nine cards shipped the keyword without the trigger.
#[test]
fn every_partner_with_card_carries_its_search_trigger() {
    use crabomination::card::{Keyword, SelectionRequirement};
    use crabomination::effect::Effect;
    let mut bad = Vec::new();
    let mut seen: HashSet<&'static str> = HashSet::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        for k in &def.keywords {
            let Keyword::PartnerWith(name) = k else { continue };
            let has = def.triggered_abilities.iter().any(|t| match &t.effect {
                Effect::MayDoBy { body, .. } => matches!(&**body,
                    Effect::SearchUpToN { filter: SelectionRequirement::HasName(n), .. } if n == name),
                _ => false,
            });
            if !has {
                bad.push(def.name);
            }
        }
    }
    assert!(bad.is_empty(), "Partner with but no search trigger (use `partner_with_search`): {bad:?}");
}

/// Bug class (rulings pass 4251-4650): `Move { what: Selector::one_of(
/// CardsInZone { hand | graveyard }) }` takes the first card in zone order, so
/// "return a creature card from your graveyard" / "put an Equipment card from
/// your hand" was the engine's pick (Stoneforge Mystic, Corpse Churn). A
/// printed choice is `shortcut::choose_one_then`. Ratchet: the rest are
/// cube-frozen or the generated Strixhaven fillers; the count may only fall.
#[test]
fn zone_take_one_moves_do_not_grow() {
    use crabomination::card::Zone;
    use crabomination::effect::{Effect, Selector, Value};
    const FLOOR: usize = 109;
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut hits: Vec<&'static str> = Vec::new();
    let bad = |e: &Effect| {
        matches!(e, Effect::Move { what: Selector::Take { inner, count }, .. }
            if matches!(**count, Value::Const(1))
                && matches!(**inner, Selector::CardsInZone { zone: Zone::Hand | Zone::Graveyard, .. }))
    };
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        let mut effects: Vec<&Effect> = vec![&def.effect];
        effects.extend(def.triggered_abilities.iter().map(|t| &t.effect));
        effects.extend(def.activated_abilities.iter().map(|a| &a.effect));
        effects.extend(def.loyalty_abilities.iter().map(|a| &a.effect));
        if effects.iter().any(|e| e.any_nested(&bad)) {
            hits.push(def.name);
        }
    }
    hits.sort_unstable();
    assert!(hits.len() <= FLOOR, "{} zone take-one moves (floor {FLOOR}): {hits:?}", hits.len());
}

/// CR 702.41a — "Affinity for [text]" counts the [text] permanents *you
/// control*, and `affinity_filter` is read over the whole battlefield, so an
/// affinity card must scope its own filter. Two censuses (the forty-first and
/// forty-fourth runs) found 30 that didn't; this is the gate (granted affinity
/// included since the forty-fifth). The allowlist is
/// cards whose printed reduction really is global, plus the cube-frozen ones
/// (fix at the next net retrain).
#[test]
fn cr_702_41a_affinity_filters_name_a_controller() {
    use crabomination::effect::StaticEffect;
    const ALLOW: &[&str] = &[
        // Frozen pools: exact fix is `.and(ControlledByYou)`.
        "Urza, Chief Artificer", "Somber Hoverguard", "Broodstar", "Sojourner's Companion",
        "Qumulox", "Thought Monitor", "Frogmite", "Myr Enforcer",
        // Printed as a global count ("each creature on the battlefield",
        // "each attacking creature", "each creature that attacked this turn").
        "Ancient Stone Idol", "Blasphemous Act", "Rowdy Research", "Static Snare",
        "Stone Idol Trap", "Vanquish the Horde",
    ];
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut bad: Vec<String> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        // The printed keyword plus the granted forms (Tezzeret, Master of the
        // Bridge; Mycosynth Golem), which `actions.rs` reads the same way.
        let granted = def.static_abilities.iter().filter_map(|s| match &s.effect {
            StaticEffect::GrantAffinityToSpells { permanent_filter, .. }
            | StaticEffect::GrantAffinityToISSpells { permanent_filter } => Some(permanent_filter),
            _ => None,
        });
        for f in def.affinity_filter.iter().chain(granted) {
            let dbg = format!("{f:?}");
            if !dbg.contains("ControlledBy") && !dbg.contains("Yours") && !ALLOW.contains(&def.name) {
                bad.push(format!("{}: {dbg}", def.name));
            }
        }
    }
    bad.sort();
    assert!(bad.is_empty(), "affinity filters with no controller scope:\n{}", bad.join("\n"));
}

/// CR 305.1 — "whenever [a player] plays a land" hears a land *play*, not a land
/// put onto the battlefield; `EventKind::LandPlayed` fires on both, so every
/// such trigger carries `land_was_played()` (event amount ≥ 1). Infernal
/// Sovereign and six more drew / bounced off ramp (forty-sixth rulings pass).
#[test]
fn cr_305_1_plays_a_land_triggers_filter_out_put_onto_battlefield() {
    use crabomination::card::EventKind;
    // Cube-frozen: exact fix is `.with_filter(land_was_played())`.
    const ALLOW: &[&str] = &["Burgeoning", "The Endstone"];
    let raw = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../scripts/.scryfall_cache.json"))
        .expect(".scryfall_cache.json");
    let cache: std::collections::HashMap<String, serde_json::Value> = serde_json::from_str(&raw).expect("JSON object");
    let plays = regex_lite_plays_a_land;
    let mut seen: HashSet<&'static str> = HashSet::new();
    let (mut checked, mut bad) = (0usize, Vec::new());
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) || ALLOW.contains(&def.name) {
            continue;
        }
        let Some(text) = cache.get(def.name).and_then(|c| c.get("oracle_text")).and_then(|t| t.as_str()) else {
            continue;
        };
        if !plays(&text.to_lowercase()) {
            continue;
        }
        for t in def.triggered_abilities.iter().filter(|t| matches!(t.event.kind, EventKind::LandPlayed)) {
            checked += 1;
            if !format!("{:?}", t.event.filter).contains("TriggerEventAmount") {
                bad.push(def.name.to_string());
            }
        }
    }
    assert!(checked >= 5, "only {checked} land-play triggers — the walk has gone vacuous");
    bad.sort();
    bad.dedup();
    assert!(bad.is_empty(), "\"plays a land\" triggers that hear a land put onto the battlefield:\n  {}", bad.join("\n  "));
}

/// "Whenever/When … play(s) a [kind] land" in a trigger sentence (not "you may
/// play an additional land", which is no trigger).
fn regex_lite_plays_a_land(text: &str) -> bool {
    text.split(['.', '\n']).any(|s| {
        let s = s.trim_start();
        (s.starts_with("whenever") || s.starts_with("when "))
            && s.split(',').next().is_some_and(|head| {
                (head.contains(" plays a") || head.contains(" play a")) && head.contains("land")
            })
    })
}

/// CR 603.7 — a delayed trigger's body runs in a later resolution, where
/// `Selector::LastMoved` is empty (the scratch is per resolution): Hornet
/// Cannon's token, Dragon Mask's creature, Planeswalker's Mischief's card and
/// Dawn of the Dead's creature were never touched. Resolve the object now
/// (`ExileAtNextEndStep { what }` and kin, `DelayUntilWithCapture`). Allowed:
/// a body that moves something first and then reads its own move (said by its
/// `ClearLastMoved`, or listed). The same
/// for `block_map` reads in an end-step body (Tangle Asp). Bug fix.
#[test]
fn no_delayed_body_reads_last_moved_from_its_scheduling_resolution() {
    use serde_json::Value;
    const MOVES_FIRST: &[&str] = &["Legion's Initiative"];
    fn walk(v: &Value, hit: &mut bool) {
        match v {
            Value::Object(map) => {
                for (k, inner) in map {
                    if (k == "AtNextEndStep" || k == "DelayUntil")
                        && let Some(body) = inner.get("body")
                    {
                        let b = body.to_string();
                        // Combat partners are gone by the end step too (Tangle Asp).
                        let combat = k == "AtNextEndStep"
                            && (b.contains("\"BlockedAttacker\"") || b.contains("\"BlockingCreatures\""));
                        let own_move = b.contains("\"ClearLastMoved\"");
                        if b.contains("\"LastMoved\"") && !own_move || combat {
                            *hit = true;
                        }
                    }
                    walk(inner, hit);
                }
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, hit)),
            _ => {}
        }
    }
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut bad = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) || MOVES_FIRST.contains(&def.name) {
            continue;
        }
        let mut hit = false;
        walk(&serde_json::to_value(&def).expect("CardDefinition serializes"), &mut hit);
        if hit {
            bad.push(def.name);
        }
    }
    bad.sort_unstable();
    assert!(bad.is_empty(), "a delayed body reads an empty LastMoved: {bad:?}");
}

/// `Keyword::Regenerate(n)` is read by nothing in the engine: River Boa, Run
/// Wild and Witherbloom Bonewight (b129) printed it and never regenerated.
/// "{X}: Regenerate" is an `ActivatedAbility` running `Effect::Regenerate`.
/// Bug fix.
#[test]
fn no_card_carries_the_unread_regenerate_keyword() {
    use serde_json::Value;
    fn walk(v: &Value, hit: &mut bool) {
        match v {
            Value::Object(map) => {
                for (k, inner) in map {
                    if k == "Regenerate" && inner.is_number() {
                        *hit = true;
                    }
                    walk(inner, hit);
                }
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, hit)),
            _ => {}
        }
    }
    let mut bad = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        let mut hit = false;
        walk(&serde_json::to_value(&def).expect("CardDefinition serializes"), &mut hit);
        if hit {
            bad.push(def.name);
        }
    }
    bad.sort_unstable();
    bad.dedup();
    assert!(bad.is_empty(), "Keyword::Regenerate is never read: {bad:?}");
}

/// CR 603.3d / 608.2b — `ResolutionScratch::trigger_subject` is stamped only
/// from a trigger's primary target filter (`stamp_trigger_subject`), so a
/// trigger-subject atom anywhere else in the body reads a stale or empty
/// subject. Every trigger that names one must name it in that filter.
#[test]
fn trigger_subject_atoms_sit_in_the_stamped_target_filter() {
    const ATOMS: &[&str] = &[
        "\"OtherThanTriggerSubject\"",
        "\"ToughnessLessThanTriggerSubject\"",
        "\"ManaValueEqualsTriggerSubject\"",
        "\"SameNameAsTriggerSubject\"",
    ];
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut bad = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        for t in &def.triggered_abilities {
            let body = serde_json::to_string(&t.effect).expect("Effect serializes");
            if !ATOMS.iter().any(|a| body.contains(a)) {
                continue;
            }
            if !t.effect.primary_target_filter().is_some_and(|f| f.mentions_trigger_subject()) {
                bad.push(def.name);
            }
        }
    }
    bad.sort_unstable();
    assert!(bad.is_empty(), "a trigger-subject atom outside the stamped target filter: {bad:?}");
}

/// Every `scripts/audit_*.py --gate` holds (`scripts/audit_gates.py`). The gates
/// rotted eight red unseen when nothing ran them, one hiding a card regression
/// (Kangee's trigger turned into an enters-with); the dumps they read are
/// written in-process (`crabomination::dump_cards`). Skipped without python3.
#[test]
fn every_audit_gate_holds() {
    use std::process::Command;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("workspace root").to_path_buf();
    let script = root.join("scripts/audit_gates.py");
    let Ok(list) = Command::new("python3").arg(&script).arg("--list-dumps").current_dir(&root).output() else {
        eprintln!("python3 not found: skipping the audit gates");
        return;
    };
    assert!(list.status.success(), "--list-dumps: {}", String::from_utf8_lossy(&list.stderr));
    let wanted: std::collections::BTreeMap<String, Vec<String>> =
        serde_json::from_slice(&list.stdout).expect("--list-dumps JSON");
    let dir = std::env::temp_dir().join(format!("crab_gates_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut index = serde_json::Map::new();
    for (i, (flags, argv)) in wanted.iter().enumerate() {
        let path = dir.join(format!("dump{i}.tsv"));
        let mut out = std::io::BufWriter::new(std::fs::File::create(&path).expect("dump file"));
        crabomination::dump_cards::dump(argv, &mut out).expect("dump");
        drop(out);
        index.insert(flags.clone(), path.to_string_lossy().into_owned().into());
    }
    let index_path = dir.join("index.json");
    std::fs::write(&index_path, serde_json::to_string(&index).unwrap()).expect("index");
    let run = Command::new("python3")
        .arg(&script)
        .arg("--verbose")
        .env("CRAB_GATE_DUMPS", &index_path)
        .current_dir(&root)
        .output()
        .expect("audit_gates.py");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        run.status.success(),
        "audit gates failed:\n{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
}

/// `GrantKeywordToMatchingThisTurn` holds its filter as a live layer effect; a
/// filter with no layer form grants nothing at all (Rally the Forces'
/// "attacking creatures" was silently dead). Bind such a set at resolution with
/// `GrantKeyword` over `EachPermanent` instead (CR 611.2c — "gain" locks anyway).
#[test]
fn every_live_keyword_grant_filter_has_a_layer_form() {
    use crabomination::effect::Effect;
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut bad: Vec<String> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        let mut roots: Vec<&Effect> = vec![&def.effect];
        roots.extend(def.triggered_abilities.iter().map(|t| &t.effect));
        roots.extend(def.activated_abilities.iter().map(|a| &a.effect));
        roots.extend(def.loyalty_abilities.iter().map(|a| &a.effect));
        roots.extend(def.saga_chapters.iter().map(|(_, e)| e));
        fn walk<'a>(e: &'a Effect, out: &mut Vec<&'a Effect>) {
            out.push(e);
            e.for_each_inner(&mut |x| walk(x, out));
        }
        let mut all = Vec::new();
        for r in roots {
            walk(r, &mut all);
        }
        for e in all {
            if let Effect::GrantKeywordToMatchingThisTurn { filter, .. } = e
                && !layer_filter_is_expressible(filter)
            {
                bad.push(format!("{}: {filter:?}", def.name));
            }
        }
    }
    assert!(bad.is_empty(), "live keyword grants with no layer form:\n{}", bad.join("\n"));
}

/// CR 115.1 — a target slot whose filter names a stack object must be one a
/// target walker walks the stack for: the stack-spell gate
/// (`is_stack_spell_atom`) or the stack-ability gate. Rebuff the Wicked's
/// bare `SpellTargetsMatching` and Wash Away's bare `SpellNotCastFromHand`
/// were outside the walker's hand list, so no bot ever found their targets.
#[test]
fn every_stack_target_filter_is_walked() {
    use crabomination::effect::Effect;
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut bad: Vec<String> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        let mut roots: Vec<&Effect> = vec![&def.effect];
        roots.extend(def.triggered_abilities.iter().map(|t| &t.effect));
        roots.extend(def.activated_abilities.iter().map(|a| &a.effect));
        roots.extend(def.loyalty_abilities.iter().map(|a| &a.effect));
        fn walk<'a>(e: &'a Effect, out: &mut Vec<&'a Effect>) {
            out.push(e);
            e.for_each_inner(&mut |x| walk(x, out));
        }
        let mut all = Vec::new();
        for r in roots {
            walk(r, &mut all);
        }
        for e in all {
            for slot in 0..4u8 {
                if let Some(f) = e.target_filter_for_slot(slot)
                    && f.mentions_stack_object()
                    && !f.mentions_offboard_zone()
                    && !f.mentions_stack_spell()
                    && !f.mentions_stack_ability()
                {
                    bad.push(format!("{} slot {slot}: {f:?}", def.name));
                }
            }
        }
    }
    bad.sort();
    bad.dedup();
    assert!(bad.is_empty(), "stack target filters no walker walks:\n{}", bad.join("\n"));
}


/// CR 115.1 / 701.6a — "counter target spell" targets a spell on the stack, but
/// the engine reads a counter's slot filter as written: Swan Song's "enchantment
/// spell" filter took March of the World Ooze on the battlefield (8 seats 32090
/// game 884, a Bird into eight Adrix and Nevs) and Negate's "noncreature" any land.
/// Every counter arm's target filter carries `IsSpellOnStack` (or a `Spell*` /
/// `*AbilityOnStack` read).
#[test]
fn every_counter_target_filter_reads_the_stack() {
    use serde_json::Value;
    const ARMS: &[&str] = &[
        "CounterSpell",
        "CounterSpellExileSameNamed",
        "CounterSpellDrawIfUnderpaid",
        "CounterSpellToZone",
        "MoveSpellToZone",
        "CounterUnlessPaid",
        "CounterUnless",
    ];
    fn stack_read(v: &Value) -> bool {
        match v {
            Value::String(s) => s.ends_with("OnStack") || s.starts_with("Spell"),
            Value::Object(m) => m.iter().any(|(k, x)| k.ends_with("OnStack") || k.starts_with("Spell") || stack_read(x)),
            Value::Array(a) => a.iter().any(stack_read),
            _ => false,
        }
    }
    fn walk(v: &Value, hits: &mut usize) {
        match v {
            Value::Object(m) => {
                for (k, x) in m {
                    if ARMS.contains(&k.as_str())
                        && let Some(f) = x.get("what").and_then(|w| w.get("TargetFiltered")).and_then(|t| t.get("filter"))
                        && !stack_read(f)
                    {
                        *hits += 1;
                    }
                    walk(x, hits);
                }
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, hits)),
            _ => {}
        }
    }
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut flagged: Vec<&'static str> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) {
            continue;
        }
        let mut hits = 0;
        walk(&serde_json::to_value(&def).expect("CardDefinition serializes"), &mut hits);
        if hits > 0 {
            flagged.push(def.name);
        }
    }
    flagged.sort();
    assert!(flagged.is_empty(), "{} counter target filter(s) admit a permanent: {flagged:#?}", flagged.len());
}

/// CR 701.6a — Swan Song names an enchantment *spell*: a battlefield
/// enchantment is no target (32090 game 884), an enchantment on the stack is.
#[test]
fn cr_701_6a_a_counter_cant_target_a_permanent() {
    use crabomination::catalog;
    use crabomination::mana::Color;
    let mut g = multi_player_game(4);
    let season = g.add_card_to_battlefield(1, catalog::doubling_season());
    let swan = g.add_card_to_hand(0, catalog::swan_song());
    g.players[0].mana_pool.add(Color::Blue, 1);
    let cast = |g: &mut GameState, t: CardId| {
        g.perform_action(GameAction::CastSpell {
            card_id: swan,
            target: Some(Target::Permanent(t)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
    };
    assert_eq!(cast(&mut g, season).unwrap_err(), GameError::SelectionRequirementViolated);
    let spell = g.add_card_to_hand(0, catalog::doubling_season());
    g.players[0].mana_pool.add(Color::Green, 5);
    g.perform_action(GameAction::CastSpell { card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("Doubling Season");
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::Blue, 1);
    cast(&mut g, spell).expect("an enchantment spell is a target");
}

/// Every binary or example that simulates games sets mimalloc as its global
/// allocator. The swap is worth +21.9 % on the bench (PERF), and on
/// 2026-12-20 `fra_card_eval`, `bot_puzzles`, the deck trainers and the
/// `fra_*` / decision examples were found running glibc malloc because each
/// new tool copied a `main` without the three lines. A tool that never plays
/// a game goes in `EXEMPT` with its reason.
#[test]
fn every_simulating_binary_sets_mimalloc() {
    use std::path::PathBuf;
    // (file stem, why it doesn't need the allocator)
    const EXEMPT: &[(&str, &str)] = &[
        ("dump_cards", "prints card definitions, plays no game"),
        ("audit_incomplete", "walks definitions, plays no game"),
    ];
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let dirs = [
        "crabomination/src/bin",
        "crabomination/examples",
        "crabomination_ml/src/bin",
        "crabomination_ml/examples",
        "crabomination_server/src",
    ];
    let mut missing = Vec::new();
    let mut seen = 0;
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(root.join(dir)) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
            // In `crabomination_server/src` only the binary root counts.
            if dir.ends_with("server/src") && stem != "main" {
                continue;
            }
            seen += 1;
            if EXEMPT.iter().any(|(s, _)| *s == stem) {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            if !text.contains("#[global_allocator]") || !text.contains("mimalloc::MiMalloc") {
                missing.push(format!("{dir}/{stem}.rs"));
            }
        }
    }
    assert!(seen >= 10, "found only {seen} binaries — did a directory move?");
    assert!(
        missing.is_empty(),
        "these binaries simulate games on glibc malloc; add the `#[cfg(feature = \"mimalloc\")] \
         #[global_allocator]` block from bot_ladder.rs (or exempt them with a reason): {missing:?}"
    );
}

/// CR 608.2c — "destroy target creature. Its controller creates …" removes
/// first (Rapid Hybridization on a Soul Warden heard its own Frog); CR 701.23 —
/// "search for an A card and a B card" is one search (`shortcut::one_search`).
#[test]
fn a_removal_pays_last_and_one_search_is_one() {
    use crabomination::effect::{Effect, Selector};
    // Frozen duel definitions: the removals play in order at a Commander table (`commander_texts`).
    const REVIEWED: &[&str] = &[
        "Beast Within", "Brightglass Gearhulk", "Generous Gift", "Lay Down Arms", "Nature's Claim", "Oust",
        "Path of Peace", "Planar Engineering", "Pongify", "Ranger of Eos", "Rapid Hybridization", "Reality Shift",
        "Smash to Smithereens", "Springbloom Druid", "Tooth and Nail", "Vapor Snag",
        // Unification prints the draw first.
        "Unification",
    ];
    fn removes(e: &Effect) -> bool {
        matches!(
            e,
            Effect::Destroy { what } | Effect::DestroyNoRegen { what } | Effect::Exile { what } | Effect::Move { what, .. }
                if matches!(what, Selector::TargetFiltered { slot: 0, .. } | Selector::Target(0))
        )
    }
    fn pays(e: &Effect) -> bool {
        let pay = matches!(
            e,
            Effect::CreateToken { .. } | Effect::CreateTokenCopyOf { .. } | Effect::GainLife { .. } | Effect::LoseLife { .. }
                | Effect::Draw { .. } | Effect::Scry { .. } | Effect::Cloak { .. } | Effect::Manifest { .. }
                | Effect::SearchUpToN { .. } | Effect::Search { .. } | Effect::DealDamage { .. }
        );
        let s = format!("{e:?}");
        s.contains("ControllerOf(Target(0))") || s.contains("OwnerOf(Target(0))") || match e {
            Effect::If { then, else_, .. } => pays(then) || pays(else_),
            _ => pay && s.contains("Target(0)"),
        }
    }
    /// Whose library `e` searches, looking inside a condition.
    fn searcher(e: &Effect) -> Option<String> {
        match e {
            Effect::Search { who, .. } | Effect::SearchUpToN { who, .. } => Some(format!("{who:?}")),
            Effect::If { then, else_, .. } => searcher(then).or_else(|| searcher(else_)),
            _ => None,
        }
    }
    fn walk(e: &Effect, one: bool, bad: &mut Vec<&'static str>) {
        if let Effect::Seq(v) = e {
            if let Some(j) = v.iter().position(removes)
                && v[..j].iter().any(pays)
            {
                bad.push("pays before it removes");
            }
            let mut searchers = v.iter().filter_map(searcher);
            if !one && searchers.next().is_some_and(|w| searchers.any(|x| x == w)) {
                bad.push("searches twice");
            }
        }
        if let Effect::Repeat { body, .. } = e
            && matches!(**body, Effect::Search { .. })
        {
            bad.push("searches over and over");
        }
        let one = one || matches!(e, Effect::OneSearch { .. });
        e.for_each_inner(&mut |x| walk(x, one, bad));
    }
    let mut rows: std::collections::BTreeMap<&'static str, Vec<&'static str>> = Default::default();
    for factory in all_known_factories() {
        let def = factory();
        let mut bad = Vec::new();
        for face in [Some(&def), def.back_face.as_deref()].into_iter().flatten() {
            let roots = [&face.effect]
                .into_iter()
                .chain(face.triggered_abilities.iter().map(|t| &t.effect))
                .chain(face.activated_abilities.iter().map(|a| &a.effect))
                .chain(face.loyalty_abilities.iter().map(|a| &a.effect))
                .chain(face.saga_chapters.iter().map(|(_, e)| e));
            roots.for_each(|e| walk(e, false, &mut bad));
        }
        if !bad.is_empty() {
            rows.insert(def.name, bad);
        }
    }
    let new: Vec<_> = rows.iter().filter(|(n, _)| !REVIEWED.contains(n)).collect();
    let stale: Vec<_> = REVIEWED.iter().filter(|n| !rows.contains_key(*n)).collect();
    assert!(new.is_empty() && stale.is_empty(), "new: {new:#?}\nstale: {stale:?}");
}

/// CR 204.2 / 712.8a — a transforming back face has no mana cost, so its colour
/// is its indicator; ~95 of them had none and were colourless.
#[test]
fn a_back_face_without_a_cost_has_its_colour() {
    // Colourless as printed, or coloured by an ability; the rest are frozen and
    // corrected at a Commander table (`commander_texts`).
    const COLOURLESS: &[&str] = &[
        "Conduit of Storms", "Curious Homunculus", "Docent of Perfection", "Extricator of Sin", "Grizzled Angler",
        "Kessig Prowler", "Liliana's Other Contract", "Lone Rider", "Shrill Howler", "Smoldering Werewolf", "Tangleclaw Werewolf", "The Kami War",
        "Ulvenwald Captive", "Vildin-Pack Outcast", "Voldaren Pariah",
    ];
    let mut bad: Vec<&str> = Vec::new();
    for factory in all_known_factories() {
        let def = crabomination::catalog::commander_text(&factory()).unwrap_or_else(factory);
        let Some(back) = def.back_face.as_deref() else { continue };
        let coloured = |d: &crabomination::card::CardDefinition| !d.printed_colors().is_empty();
        if back.cost.symbols.is_empty()
            && !back.is_land()
            && !back.is_artifact()
            && coloured(&def)
            && !coloured(back)
            && !COLOURLESS.contains(&def.name)
        {
            bad.push(def.name);
        }
    }
    bad.sort_unstable();
    bad.dedup();
    assert!(bad.is_empty(), "{bad:?}");
}

/// CR 605.1a: an activated ability without a target that could add mana is a mana ability, whatever
/// wraps the mana. `effect_could_add_mana` lists the wrappers, and one it misses uses the stack.
#[test]
fn cr_605_1a_every_ability_that_adds_mana_is_known_to() {
    use crabomination::effect::Effect;
    // Read: a coin, a die or a player's payment decides, and no payment counts on it; a draw (605.1a) or a "when you do".
    const STACK: [&str; 6] =
        ["Mana Screw", "Everythingamajig", "Jack-in-the-Mox", "Rhystic Cave", "Selvala, Explorer Returned", "Oyaminartok, Polar Werebear"];
    let mut seen: HashSet<&'static str> = HashSet::new();
    let mut bad: Vec<String> = Vec::new();
    for factory in all_known_factories() {
        let def = factory();
        if !seen.insert(def.name) || STACK.contains(&def.name) {
            continue;
        }
        let lent = def.equipped_bonus.iter().flat_map(|b| &b.activated_abilities);
        for a in def.activated_abilities.iter().chain(lent) {
            let adds = a.effect.any_nested(&|e: &Effect| matches!(e, Effect::AddMana { .. } | Effect::DoubleUnspentMana));
            if adds && !a.effect.requires_target() && !crabomination::game::actions::effect_could_add_mana(&a.effect) {
                bad.push(format!("{}: {:.200}", def.name, format!("{:?}", a.effect)));
            }
        }
    }
    assert!(bad.is_empty(), "{} abilities that add mana use the stack:\n{}", bad.len(), bad.join("\n"));
}
