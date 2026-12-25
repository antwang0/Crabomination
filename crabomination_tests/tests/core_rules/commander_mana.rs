//! Mana provenance in Commander — "when that mana is spent to …" riders
//! (CR 106, CR 903.4). Path of Ancestry's scry trigger and Opal Palace's
//! +1/+1 counters, plus the command-zone cast path's handling of
//! spend-restricted mana generally.

use crabomination::card::{
    CardDefinition, CardType, CounterType, CreatureType, Subtypes, Supertype,
};
use crabomination::catalog;
use crabomination::format::Format;
use crabomination::game::*;
use crabomination::game::types::StackItem;
use crabomination::mana::{Color, SpendRestriction, cost, g};

/// A free-to-name legendary Bear, so the shared-creature-type half of Path of
/// Ancestry has something to share with. Costs {G} so a rider actually has
/// mana to be spent on.
fn bear_commander() -> CardDefinition {
    CardDefinition {
        name: "Test Bear Commander",
        cost: cost(&[g()]),
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![CreatureType::Bear],
            ..Default::default()
        },
        power: 2,
        toughness: 2,
        ..Default::default()
    }
}

/// A Commander game with seat 0 led by `bear_commander`, seat 0 holding
/// priority in its own pre-combat main phase.
fn commander_game() -> (GameState, crabomination::card::CardId) {
    let mut g = game_with_format(Format::Commander, 2);
    let cmd = g.seat_commanders(0, vec![bear_commander()])[0];
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    (g, cmd)
}

// ── Path of Ancestry ──────────────────────────────────────────────────────

/// Path of Ancestry: the mana is spent on a creature spell that shares a
/// creature type with the commander, so its ability triggers (CR 603.2) and
/// the trigger goes on the stack *above* the spell it funded, resolving first
/// (CR 603.3).
#[test]
fn path_of_ancestry_triggers_on_a_shared_type_creature() {
    let (mut g, _cmd) = commander_game();
    // Grizzly Bears is a Bear, like the commander. {1}{G}: one rider pip pays
    // the {G} (restricted drains first), plain mana pays the {1}, so exactly
    // one pip is spent and CR 106.6a's count is one.
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0]
        .mana_pool
        .add_restricted(Color::Green, 1, SpendRestriction::CommanderTypeScry);
    g.players[0].mana_pool.add_colorless(1);
    g.add_card_to_library(0, catalog::forest());
    g.perform_action(GameAction::CastSpell {
        card_id: bears,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("rider mana is unrestricted and pays");

    assert_eq!(g.stack.len(), 2, "the spell and its funder's trigger");
    assert!(
        matches!(g.stack[0], StackItem::Spell { .. }),
        "the spell is underneath",
    );
    assert!(
        matches!(&g.stack[1], StackItem::Trigger { controller, .. } if *controller == 0),
        "the scry trigger resolves first",
    );
}

/// The same mana on a creature spell that shares *no* type with the commander
/// doesn't trigger — nothing extra reaches the stack.
#[test]
fn path_of_ancestry_is_silent_without_a_shared_type() {
    let (mut g, _cmd) = commander_game();
    // Llanowar Elves is an Elf Druid; the commander is a Bear.
    let elves = g.add_card_to_hand(0, catalog::llanowar_elves());
    g.players[0]
        .mana_pool
        .add_restricted(Color::Green, 1, SpendRestriction::CommanderTypeScry);
    g.perform_action(GameAction::CastSpell {
        card_id: elves,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    assert_eq!(g.stack.len(), 1, "no trigger for an unshared type");
}

/// The rider names a *creature* spell, so a noncreature spell funded by the
/// same mana never triggers.
#[test]
fn path_of_ancestry_is_silent_on_a_noncreature_spell() {
    let (mut g, _cmd) = commander_game();
    let bolt = g.add_card_to_hand(0, catalog::giant_growth());
    let target = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0]
        .mana_pool
        .add_restricted(Color::Green, 1, SpendRestriction::CommanderTypeScry);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Permanent(target)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    assert_eq!(g.stack.len(), 1, "an instant is not a creature spell");
}

/// The card itself: Path of Ancestry enters tapped and its ability taps for a
/// colour in the commander's identity (CR 903.4).
#[test]
fn path_of_ancestry_enters_tapped_and_taps_for_identity_mana() {
    let (mut g, _cmd) = commander_game();
    let land = g.add_card_to_hand(0, catalog::path_of_ancestry());
    g.perform_action(GameAction::PlayLand(land)).expect("play");
    drain_stack(&mut g);
    assert!(g.battlefield_find(land).unwrap().tapped, "enters tapped");

    g.battlefield_find_mut(land).unwrap().tapped = false;
    g.perform_action(GameAction::ActivateAbility {
        card_id: land,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("tap for identity mana");
    // The commander's identity is mono-green, so that is the only legal pip.
    // The rider parks it in the restricted bucket, which the unrestricted
    // `amount` / `total` readers deliberately don't see.
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 0);
    assert_eq!(
        g.players[0].mana_pool.restricted_breakdown(),
        vec![("{G}".to_string(), 1, SpendRestriction::CommanderTypeScry)],
    );
}

/// CR 106.6a — "a separate delayed triggered ability is created for each mana
/// produced". Two Path of Ancestry pips on one creature spell (Mana Reflection
/// doubling the source) scry twice, and the ruling is explicit that this is
/// two scry-1 triggers rather than one scry 2.
#[test]
fn cr_106_6a_two_rider_pips_fire_two_triggers() {
    let (mut g, _cmd) = commander_game();
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    // Two rider pips and nothing else: both are spent on {1}{G}.
    g.players[0]
        .mana_pool
        .add_restricted(Color::Green, 2, SpendRestriction::CommanderTypeScry);
    g.add_card_to_library(0, catalog::forest());
    g.perform_action(GameAction::CastSpell {
        card_id: bears,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    assert_eq!(g.stack.len(), 3, "the spell and one trigger per rider pip");
    assert!(matches!(g.stack[0], StackItem::Spell { .. }));
    assert!(matches!(g.stack[1], StackItem::Trigger { .. }));
    assert!(matches!(g.stack[2], StackItem::Trigger { .. }));
}

// ── Study Hall ────────────────────────────────────────────────────────────

/// Study Hall: mana spent to cast your commander triggers "scry X", X the
/// command-zone casts this game with the one in progress (CR 603.2); the
/// trigger goes on the stack above the commander (CR 603.3). A non-commander
/// spell funded by the same rider triggers nothing.
#[test]
fn study_hall_scries_for_each_command_zone_cast() {
    let (mut g, cmd) = commander_game();
    g.players[0].mana_pool.add_restricted(Color::Green, 1, SpendRestriction::CommanderCastScry);
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    })
    .expect("cast from the command zone");
    assert_eq!(g.stack.len(), 2, "the commander and the scry trigger");
    let StackItem::Trigger { effect, .. } = &g.stack[1] else { panic!("trigger on top") };
    assert!(
        matches!(**effect, crabomination::effect::Effect::Scry { amount: crabomination::effect::Value::Const(1), .. }),
        "first cast: scry 1, got {effect:?}"
    );
    let (mut g, _) = commander_game();
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add_restricted(Color::Green, 1, SpendRestriction::CommanderCastScry);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: bears,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    assert_eq!(g.stack.len(), 1, "not a commander: no trigger");
}

// ── Opal Palace ───────────────────────────────────────────────────────────

/// Opal Palace: mana spent to cast your commander gives it one additional
/// +1/+1 counter per command-zone cast this game, the cast in progress
/// included (ruling 2020-11-10).
#[test]
fn opal_palace_counters_include_the_cast_in_progress() {
    let (mut g, cmd) = commander_game();
    g.players[0]
        .mana_pool
        .add_restricted(Color::Green, 1, SpendRestriction::CommanderCastCounters);
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    })
    .expect("first cast from the command zone");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(cmd).expect("commander resolved").counter_count(CounterType::PlusOnePlusOne),
        1,
        "first cast counts itself",
    );
}

/// The third cast from the command zone is worth three counters — and the
/// {4} of tax it now costs is itself payable from the rider's mana.
#[test]
fn opal_palace_counters_scale_with_the_cast_count() {
    let (mut g, cmd) = commander_game();
    g.commander_cast_count.insert(cmd, 2);
    // {G} printed + {4} tax (CR 903.8: {2} per prior cast). One rider pip for
    // the {G}, plain mana for the tax, so the CR 106.6a count is one and the
    // counters are purely the cast count.
    g.players[0]
        .mana_pool
        .add_restricted(Color::Green, 1, SpendRestriction::CommanderCastCounters);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    })
    .expect("third cast");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(cmd).expect("commander resolved").counter_count(CounterType::PlusOnePlusOne),
        3,
    );
}

/// CR 106.6a for the other rider: two doubled Opal Palace pips spent on the
/// commander are two counters for each prior command-zone cast, not one.
#[test]
fn cr_106_6a_two_opal_pips_double_the_counters() {
    let (mut g, cmd) = commander_game();
    g.commander_cast_count.insert(cmd, 1);
    // {G} printed + {2} tax, paid entirely from three rider pips.
    g.players[0]
        .mana_pool
        .add_restricted(Color::Green, 3, SpendRestriction::CommanderCastCounters);
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    })
    .expect("second cast");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(cmd).expect("resolved").counter_count(CounterType::PlusOnePlusOne),
        6,
        "3 pips x 2 command-zone casts",
    );
}

/// The rider names *your commander*: ordinary mana leaves it a plain 2/2, and
/// so does the rider's mana spent on something that isn't the commander.
#[test]
fn opal_palace_counters_only_the_commander_and_only_its_own_mana() {
    // Plain mana → no counters.
    let (mut g, cmd) = commander_game();
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(cmd).unwrap().counter_count(CounterType::PlusOnePlusOne),
        0,
    );

    // Rider mana on a non-commander creature → no counters either.
    let (mut g, _cmd) = commander_game();
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0]
        .mana_pool
        .add_restricted(Color::Green, 2, SpendRestriction::CommanderCastCounters);
    g.add_card_to_library(0, catalog::forest());
    g.perform_action(GameAction::CastSpell {
        card_id: bears,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(bears).unwrap().counter_count(CounterType::PlusOnePlusOne),
        0,
    );
}

/// The card itself: Opal Palace's first ability is the plain `{T}: Add {C}`.
#[test]
fn opal_palace_taps_for_colorless() {
    let (mut g, _cmd) = commander_game();
    let land = g.add_card_to_battlefield(0, catalog::opal_palace());
    g.perform_action(GameAction::ActivateAbility {
        card_id: land,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("tap for {C}");
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 1);
}

// ── The command-zone cast path and spend-restricted mana ──────────────────

/// CR 903.8's cast is a cast like any other: mana restricted to creature
/// spells may pay for a creature commander. Before the payment described what
/// it was funding, the command-zone path paid with an empty `SpellKind`, which
/// no restricted mana is allowed to fund — Cavern of Souls could not cast the
/// commander it named.
#[test]
fn command_zone_cast_accepts_mana_restricted_to_what_it_is() {
    let (mut g, cmd) = commander_game();
    g.players[0]
        .mana_pool
        .add_restricted(Color::Green, 1, SpendRestriction::CreatureOnly);
    g.perform_action(GameAction::CastFromCommandZone {
        card_id: cmd,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        alternative: false,
        pitch_card: None,
    })
    .expect("creature-only mana funds a creature commander");
    assert_eq!(g.commander_cast_count.get(&cmd).copied(), Some(1));
}

/// …and only what it is: noncreature-only mana still can't.
#[test]
fn command_zone_cast_rejects_mana_restricted_against_it() {
    let (mut g, cmd) = commander_game();
    g.players[0].mana_pool.add_restricted(
        Color::Green,
        1,
        SpendRestriction::NoncreatureSpellsOnly,
    );
    assert!(
        g.perform_action(GameAction::CastFromCommandZone {
            card_id: cmd,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
            alternative: false,
            pitch_card: None,
        })
        .is_err(),
        "a creature commander is a creature spell",
    );
    assert_eq!(g.commander_cast_count.get(&cmd).copied(), None);
    assert!(g.players[0].command.iter().any(|c| c.id == cmd), "put back");
}

/// CR 903.3 — `spell_kind_for` is what tells the payment the spell is the
/// payer's own commander; a copy or an opponent's card is not.
#[test]
fn spell_kind_marks_only_your_own_commander() {
    let (g, cmd) = commander_game();
    let commander = g.players[0].command.iter().find(|c| c.id == cmd).unwrap();
    assert!(g.spell_kind_for(0, commander).commander);
    assert!(!g.spell_kind_for(1, commander).commander, "not seat 1's");
}

// ── Bot support ───────────────────────────────────────────────────────────

/// A rider is spendable on anything, so the auto-tapper reaches for its
/// source. Path of Ancestry has no other ability: when the auto-tapper
/// skipped every spend-restricted source it was a land that produced nothing
/// at all for a headless seat, and a deck running it was a land short.
#[test]
fn auto_tap_reaches_a_rider_source() {
    let (mut g, _cmd) = commander_game();
    let land = g.add_card_to_battlefield(0, catalog::path_of_ancestry());
    g.battlefield_find_mut(land).unwrap().tapped = false;
    // One more land for Grizzly Bears' generic pip.
    let forest = g.add_card_to_battlefield(0, catalog::forest());
    g.battlefield_find_mut(forest).unwrap().tapped = false;
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::forest());
    g.perform_action(GameAction::CastSpell {
        card_id: bears,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("auto-tap pays {1}{G} from Path of Ancestry + a Forest");
    assert!(g.battlefield_find(land).unwrap().tapped, "the Path was tapped");
    // And the rider it carried fired: Bears shares a type with the commander.
    assert_eq!(g.stack.len(), 2, "spell + scry trigger");
}

/// A real restriction is honoured by the auto-payer: Ancient Ziggurat ("spend
/// this mana only to cast creature spells") pays for Llanowar Elves and not
/// for Lightning Bolt. (It used to be skipped outright — see
/// `cr_106_6_a_restricted_source_pays_a_matching_spell`.)
#[test]
fn auto_tap_honours_a_real_restriction() {
    for (spell, castable) in [(catalog::llanowar_elves(), true), (catalog::lightning_bolt(), false)] {
        let (mut g, _cmd) = commander_game();
        let zig = g.add_card_to_battlefield(0, catalog::ancient_ziggurat());
        g.battlefield_find_mut(zig).unwrap().tapped = false;
        let id = g.add_card_to_hand(0, spell);
        let target = (!castable).then_some(Target::Player(1));
        let r = g.perform_action(GameAction::CastSpell {
            card_id: id,
            target,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        assert_eq!(r.is_ok(), castable, "castable: {castable}");
    }
}

// ── CR 903.4 — an identity with no colours in it ──────────────────────────

/// CR 903.4 / rulings 2020-11-10 on Command Tower, Path of Ancestry and Opal
/// Palace: "If your commander is a card that has no colors in its color
/// identity, the ability produces no mana. It doesn't produce {C}."
#[test]
fn cr_903_4_a_colorless_commander_adds_no_mana_and_not_colorless() {
    use crabomination::card::{CardDefinition, CardType, Supertype};
    let colorless_commander = CardDefinition {
        name: "Test Colorless Commander",
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Creature],
        power: 2,
        toughness: 2,
        ..Default::default()
    };
    let mut g = game_with_format(Format::Commander, 2);
    g.seat_commanders(0, vec![colorless_commander]);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    assert!(g.commander_identity_colors(0).is_empty(), "no colours in the identity");

    for land in [catalog::command_tower(), catalog::path_of_ancestry()] {
        let mut g = g.clone();
        let id = g.add_card_to_battlefield(0, land);
        g.battlefield_find_mut(id).unwrap().tapped = false;
        g.perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .expect("the ability still activates");
        assert_eq!(g.players[0].mana_pool.total(), 0);
        assert_eq!(g.players[0].mana_pool.restricted_total(), 0);
        assert_eq!(g.players[0].mana_pool.colorless_amount(), 0, "and not {{C}}");
    }
}

/// The other half of the same ruling is the one place the engine answers
/// against the rules, deliberately: a seat with *no* commander keeps the
/// pre-Commander "any color", because Command Tower / Arcane Signet /
/// Commander's Sphere are fixing in the two-player cube pool and a dead land
/// there is a worse approximation than a permissive one.
#[test]
fn cr_903_4_no_commander_keeps_the_any_color_fallback() {
    let mut g = two_player_game();
    assert_eq!(g.commander_identity_colors(0).len(), 5);
    let id = g.add_card_to_battlefield(0, catalog::command_tower());
    g.battlefield_find_mut(id).unwrap().tapped = false;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("tap");
    assert_eq!(g.players[0].mana_pool.total(), 1);
}

// ── CR 903.5f — Commander games do not use sideboards ─────────────────────

/// CR 903.5f. `validate_deck_refs` takes a flat card list — which is what lets
/// CR 903.5a count the commander with the 99 — so it never sees a sideboard,
/// and a Commander deck could carry one past validation.
#[test]
fn cr_903_5f_a_commander_deck_may_not_have_a_sideboard() {
    use crabomination::format::{Deck, DeckError, validate_commander_deck};
    let mut main: Vec<CardDefinition> = vec![catalog::forest(); 99];
    main[0] = catalog::llanowar_elves();
    let legal = Deck {
        commanders: vec![bear_commander()],
        main: main.clone(),
        ..Default::default()
    };
    assert!(validate_commander_deck(&legal).is_ok(), "the 99 + 1 is legal to start with");

    let with_side = Deck { sideboard: vec![catalog::forest()], ..legal };
    let (generic, cmd) = validate_commander_deck(&with_side).expect_err("a sideboard is illegal");
    assert!(cmd.is_empty(), "nothing Commander-specific is wrong with the list");
    assert!(
        generic.contains(&DeckError::SideboardNotAllowed { found: 1 }),
        "CR 903.5f, got {generic:?}",
    );
}

// ── CR 903.5e — a deck-construction ability works only on the commander ──

/// CR 903.5e / 113.6n. Maular's Rulebreaker admits a mana value 7+ creature
/// of any identity — while Maular is the commander. The same card in the 99
/// of a mono-green deck modifies nothing, so Stormtide Leviathan is off
/// identity there (and Maular, green, is fine).
#[test]
fn cr_903_5e_a_deck_construction_ability_applies_only_from_the_commander() {
    use crabomination::format::{CommanderDeckError, Deck, validate_commander_deck};
    let deck = |commander: CardDefinition, extra: Vec<CardDefinition>| {
        let mut main = extra;
        main.resize_with(99, catalog::forest);
        Deck { commanders: vec![commander], main, ..Default::default() }
    };
    let off = |d: &Deck| -> Vec<&'static str> {
        validate_commander_deck(d).err().map_or(vec![], |(_, cmd)| {
            cmd.into_iter()
                .filter_map(|e| match e {
                    CommanderDeckError::OffColorIdentity { card_name, .. } => Some(card_name),
                    _ => None,
                })
                .collect()
        })
    };
    let led = deck(catalog::maular_the_next_evolution(), vec![catalog::stormtide_leviathan()]);
    assert!(off(&led).is_empty(), "Maular as commander lets the Leviathan in");
    let in_99 = deck(bear_commander(), vec![catalog::maular_the_next_evolution(), catalog::stormtide_leviathan()]);
    assert_eq!(off(&in_99), vec!["Stormtide Leviathan"], "Maular in the 99 lets nothing in");
}

// ── CR 106.6 — a rider narrows nothing, and the estimate has to agree ──────

/// CR 106.6/c. Path of Ancestry's "when that mana is spent…" is an ability
/// the mana *triggers*, not a restriction on what it may pay for, so the
/// floating green funds an activated ability's `{G}` like any other green.
///
/// The engine already did this; what did not was the bot's own estimate —
/// `ManaPool::total`/`amount` exclude the restricted bucket wholesale, so a
/// seat holding only this green read `by_color [0,0,0,0,0]`. On a four-seat
/// pod board that cleared `sink::AB_SAC` for Haywire Mite's `{G}, Sacrifice
/// this creature` while `pick_sacrifice_value` went on to build the
/// activation the engine then accepted and paid for — the gate audit's
/// forty-second find, which read as "an activation completed with no mana
/// anywhere" because the dump printed `total`.
#[test]
fn cr_106_6_a_rider_pays_an_activated_ability() {
    let (mut g, _cmd) = commander_game();
    let mite = g.add_card_to_battlefield(0, catalog::haywire_mite());
    g.clear_sickness(mite);
    let prey = g.add_card_to_battlefield(1, catalog::sol_ring());
    g.players[0].mana_pool.add_restricted(Color::Green, 1, SpendRestriction::CommanderTypeScry);

    g.perform_action(GameAction::ActivateAbility {
        card_id: mite,
        ability_index: 0,
        target: Some(Target::Permanent(prey)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("the rider green pays {G}");
    assert_eq!(g.players[0].mana_pool.restricted_total(), 0, "the rider pip was spent");
    assert!(g.battlefield_find(mite).is_none(), "and the sacrifice half was paid");
}

/// The control: a *real* restriction does not pay for this. Ancient
/// Ziggurat's green funds creature spells only, so the same activation is
/// rejected with the pool untouched — which is why the estimate is right to
/// keep ignoring non-rider restricted mana.
#[test]
fn cr_106_6_a_real_restriction_does_not_pay_an_activated_ability() {
    let (mut g, _cmd) = commander_game();
    let mite = g.add_card_to_battlefield(0, catalog::haywire_mite());
    g.clear_sickness(mite);
    let prey = g.add_card_to_battlefield(1, catalog::sol_ring());
    g.players[0].mana_pool.add_restricted(Color::Green, 1, SpendRestriction::CreatureOnly);

    g.perform_action(GameAction::ActivateAbility {
        card_id: mite,
        ability_index: 0,
        target: Some(Target::Permanent(prey)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect_err("creature-only mana can't fund an ability");
    assert_eq!(g.players[0].mana_pool.restricted_total(), 1, "nothing was spent");
    assert!(g.battlefield_find(mite).is_some(), "and nothing was sacrificed");
}

/// The invariant the two halves above rest on, asserted over every variant:
/// `is_rider()` — which is `label().is_none()`, the player-facing "there is
/// nothing to explain here" — must mean `allows()` is true for *every* kind.
/// `allows` now answers the rider half once by short-circuiting on the
/// predicate, so this is what stops a future variant being given a label and
/// a bare `=> true` arm, which is the shape that hid this bug.
///
/// The match is exhaustive on purpose: a new variant breaks this test's
/// compile, which is the point.
#[test]
fn cr_106_6_every_rider_allows_every_payment() {
    use crabomination::card::{CardDefinition, CreatureType};
    let all = {
        // Exhaustive by construction — the match forces a new variant to be
        // added to `all` below.
        fn _exhaustive(r: SpendRestriction) {
            use SpendRestriction::*;
            match r {
                InstantSorceryOnly | InstantSorceryOrClassLevel | InstantSorceryOrKicked | ArtifactOnly | ArtifactSpellsOnly | ArtifactAbilitiesOnly | ArtifactSpellsOrAbilities | CreatureOfTypeUncounterable(_)
                | CreatureOfType(_) | CreatureSpellOfType(_) | CreatureOfTypeOrItsAbility(_)
                | CreatureOfAnyTypes(_) | InstantSorceryOrTypes(_)
                | LandAbilitiesOnly | CreatureOnly | CreatureOnlyFromCreature | MarksCast(_)
                | CreatureOrEnchantment | CreatureSpellsOrAbilities | CreatureAbilitiesOnly | NoNonartifactSpells | AbilitiesOnly
                | LessonSpellsOnly | LessonOrShrineSpellsOnly | CommanderSpellsOnly | DevoidSpellsOnly | ForetellOnly | ForetellActionOrInstantSorcery | InstantSorceryUncounterable
                | EquipmentOnly | ColorlessSpellsOrAbilities | ColorlessSpellsOnly | HighMvOrX | ThreeColorSpells | CumulativeUpkeepOnly | SpellManaValueAtLeast4 | DragonOrOmenSpell | OmenSpell
                | EnchantmentSpell | NotGeneric | MulticoloredSpell | ColoredSpellWithoutX
                | PlaneswalkerSpellsOnly
                | LegendarySpell | LegendarySpellUncounterable | NoncreatureSpellsOnly
                | RoomSpellsOrDoors
                | FaceDownSpellsOrTurnFaceUp | TurnFaceUpOnly | CreatureHaste | DragonCreatureHaste | DragonCreatureCounterHexproof | DragonCreatureGainTwo | DragonCreatureScryTwo | PermanentSpellDiscover | CommanderTypeScry
                | CommanderCastCounters | CommanderCastScry | SmallInstantSorceryExileInstead
                | RedInstantSorceryCopy | InstantSorceryCopy | XCostsOnly
                | SpellFromGraveyard | SpellFromExile
                | MonocoloredSpellOf(_) | OutlawSpellsOrAbilities | PartySpellsOrAbilities | AssassinOrFreerunning | SpellsYouDontOwn | SpellOrAbilityCopy
                | AuraOrEquipmentSpells | KnightOrEquipmentSpells | DwarfEquipmentOrSagaSpells | CreatureSpellWithNoAbilities | MountOrVehicleSpells | PilotOrVehicleSpells | CreatureCastCounter | NonHumanCreatureCastCounter | MulticoloredCreatureCastCounter | CreatureGainsRiot
                | CreatureOfEitherTypeOrItsAbility(..) | CreatureOfTypeOrLegendaryCreature(_)
                | SpellsOnly | TypeSpellOrItsAbility(_) | ColorlessTypeSpellOrItsAbility(_) | KickedSpellsOnly | PowerUpOnly | NotSpellsFromHand
                | SpellsNotFromHand | ArtifactOrCreatureSpells | CreatureSpellMv4OrX | ElementalOrChandraPlaneswalker
                | EnchantmentDoorOrFaceUp | InstantSorceryOrDisturb
                | FlashbackSpellFromGraveyard | OnlyCard(_)
                | CreatureSpellOfColor(_) | NotFromStartingDeck => {}
            }
        }
        use SpendRestriction::*;
        vec![
            InstantSorceryOnly,
            InstantSorceryOrDisturb,
            EnchantmentDoorOrFaceUp,
            InstantSorceryOrClassLevel,
            InstantSorceryOrKicked,
            KickedSpellsOnly,
            PowerUpOnly,
            NotSpellsFromHand,
            SpellsNotFromHand,
            ArtifactOrCreatureSpells,
            CreatureSpellMv4OrX,
            ElementalOrChandraPlaneswalker,
            FlashbackSpellFromGraveyard,
            OnlyCard(1),
            CreatureSpellOfColor(Color::Red),
            NotFromStartingDeck,
            ArtifactOnly,
            ArtifactSpellsOnly,
            ArtifactAbilitiesOnly,
            ArtifactSpellsOrAbilities,
            CreatureOfTypeUncounterable(CreatureType::Bear),
            CreatureOfType(CreatureType::Bear),
            CreatureSpellOfType(CreatureType::Bear),
            SpellOrAbilityCopy,
            InstantSorceryCopy,
            DragonCreatureScryTwo,
            OutlawSpellsOrAbilities,
            PartySpellsOrAbilities,
            AssassinOrFreerunning,
            SpellsYouDontOwn,
            SpellsOnly,
            CreatureOfTypeOrItsAbility(CreatureType::Bear),
            TypeSpellOrItsAbility(CreatureType::Bear),
            CreatureOfTypeOrLegendaryCreature(CreatureType::Bear),
            CreatureOfAnyTypes([CreatureType::Bear, CreatureType::Elf, CreatureType::Elf]),
            InstantSorceryOrTypes([CreatureType::Demon, CreatureType::Spirit]),
            LandAbilitiesOnly,
            CreatureOnly,
            CreatureOnlyFromCreature,
            MarksCast(0),
            CreatureSpellsOrAbilities,
            CreatureOrEnchantment,
            CreatureAbilitiesOnly,
            NoNonartifactSpells,
            AbilitiesOnly,
            LessonSpellsOnly,
            CommanderSpellsOnly,
            DevoidSpellsOnly,
            ForetellOnly,
            ForetellActionOrInstantSorcery,
            InstantSorceryUncounterable,
            EquipmentOnly,
            AuraOrEquipmentSpells,
            KnightOrEquipmentSpells,
            DwarfEquipmentOrSagaSpells,
            CreatureSpellWithNoAbilities,
            PilotOrVehicleSpells,
            MountOrVehicleSpells,
            CreatureCastCounter,
            NonHumanCreatureCastCounter,
            MulticoloredCreatureCastCounter,
            CreatureGainsRiot,
            CreatureOfEitherTypeOrItsAbility(CreatureType::Bear, CreatureType::Elf),
            ColorlessSpellsOrAbilities,
            ColorlessSpellsOnly,
            HighMvOrX,
            ThreeColorSpells,
            CumulativeUpkeepOnly,
            SpellManaValueAtLeast4,
            DragonOrOmenSpell,
            OmenSpell,
            EnchantmentSpell,
            NotGeneric,
            MulticoloredSpell,
            ColoredSpellWithoutX,
            PlaneswalkerSpellsOnly,
            LegendarySpell,
            LegendarySpellUncounterable,
            NoncreatureSpellsOnly,
            RoomSpellsOrDoors,
            FaceDownSpellsOrTurnFaceUp,
            CreatureHaste,
            DragonCreatureHaste,
            DragonCreatureCounterHexproof,
            DragonCreatureGainTwo,
            PermanentSpellDiscover,
            CommanderTypeScry,
            CommanderCastCounters,
            CommanderCastScry,
            SmallInstantSorceryExileInstead,
            RedInstantSorceryCopy,
            XCostsOnly,
            SpellFromGraveyard,
            SpellFromExile,
            MonocoloredSpellOf(crabomination::mana::Color::Red),
        ]
    };
    // A spanning-enough set of payments: a creature spell, a noncreature
    // spell (also cast from hand), and an activated ability of a land.
    let kinds = [
        catalog::grizzly_bears().spell_kind(),
        catalog::sol_ring().spell_kind(),
        crabomination::mana::SpellKind { from_hand: true, ..catalog::sol_ring().spell_kind() },
        CardDefinition::default().ability_spend_kind(),
        catalog::forest().ability_spend_kind(),
    ];
    for r in all {
        let permits_all = kinds.iter().all(|k| r.allows(k));
        assert_eq!(
            r.is_rider(),
            permits_all,
            "{r:?}: is_rider() and 'allows every payment' must agree — a rider \
             that reports a label is mana `available_mana` will not count",
        );
    }
}

/// Titans' Nest — "spend this mana only to cast a spell that's one or more
/// colors without {X} in its mana cost": a colored spell yes; a colorless
/// spell, an {X} spell, an ability, or a bare payment no.
#[test]
fn colored_spell_without_x_restriction() {
    let r = SpendRestriction::ColoredSpellWithoutX;
    assert!(r.allows(&catalog::grizzly_bears().spell_kind()));
    assert!(!r.allows(&catalog::sol_ring().spell_kind()), "colorless");
    assert!(!r.allows(&catalog::fireball().spell_kind()), "has {{X}}");
    assert!(!r.allows(&catalog::forest().ability_spend_kind()), "an ability");
    assert!(!r.allows(&crabomination::mana::SpellKind::default()), "not a cast");
}

// ── Client view: command-zone affordances ─────────────────────────────────

/// CR 903.8 — `ClientView::castable_command` lists a commander exactly when
/// `CastFromCommandZone` (tax included) would be accepted: not with an empty
/// pool, yes with its {G}, and no again with only {G} once one earlier cast
/// has raised the price to {2}{G}. Drives the client's castable ring.
#[test]
fn view_castable_command_tracks_mana_and_commander_tax() {
    let (mut g, cmd) = commander_game();
    let view = crabomination::server::view::project(&g, 0);
    assert!(view.castable_command.is_empty(), "nothing to pay with");

    g.players[0].mana_pool.add(Color::Green, 1);
    let view = crabomination::server::view::project(&g, 0);
    assert_eq!(view.castable_command, vec![cmd]);
    // Another seat's view never lists the commander.
    assert!(crabomination::server::view::project(&g, 1).castable_command.is_empty());

    g.commander_cast_count.insert(cmd, 1);
    let view = crabomination::server::view::project(&g, 0);
    assert!(view.castable_command.is_empty(), "{{G}} can't pay {{2}}{{G}}");
    g.players[0].mana_pool.add(Color::Green, 2);
    let view = crabomination::server::view::project(&g, 0);
    assert_eq!(view.castable_command, vec![cmd]);
}

/// CR 903.10a — each commander-damage tally names its source commander's
/// id, and an attacking permanent names the player it attacks, so the client
/// can pair a hovered / attacking commander with its running totals.
#[test]
fn view_commander_damage_carries_source_id_and_attacked_player() {
    let (mut g, _cmd) = commander_game();
    let on_board = g.add_card_to_battlefield(0, bear_commander());
    g.players[0].commanders.push(on_board);
    g.commander_damage.insert((1, on_board), 12);
    g.attacking.push(Attack { attacker: on_board, target: AttackTarget::Player(1) });

    let view = crabomination::server::view::project(&g, 1);
    let entry = &view.players[1].commander_damage_taken[0];
    assert_eq!((entry.source_id, entry.amount), (Some(on_board), 12));
    let perm = view.battlefield.iter().find(|p| p.id == on_board).unwrap();
    assert!(perm.attacking);
    assert_eq!(perm.attack_target, Some(AttackTarget::Player(1)));
    // A non-attacker names no one.
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let view = crabomination::server::view::project(&g, 1);
    assert_eq!(view.battlefield.iter().find(|p| p.id == bears).unwrap().attack_target, None);
}

/// CR 106.6 — the auto-payer taps a spend-restricted source when the spell
/// may spend its mana (bug fix: restricted sources were never auto-tapped, so
/// Secluded Courtyard was a colorless land to every bot). A Courtyard naming
/// Vampire pays Vampire Nighthawk's second {B}, not Hypnotic Specter's.
#[test]
fn cr_106_6_a_restricted_source_pays_a_matching_spell() {
    for (spell, castable) in [(catalog::vampire_nighthawk(), true), (catalog::hypnotic_specter(), false)] {
        let mut g = two_player_game();
        g.add_card_to_battlefield(0, catalog::swamp());
        g.add_card_to_battlefield(0, catalog::plains());
        let court = g.add_card_to_battlefield(0, catalog::secluded_courtyard());
        g.battlefield_find_mut(court).unwrap().chosen_creature_type = Some(CreatureType::Vampire);
        let id = g.add_card_to_hand(0, spell);
        let r = g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        });
        assert_eq!(r.is_ok(), castable, "castable: {castable}");
        if !castable {
            assert!(!g.battlefield_find(court).unwrap().tapped, "a failed payment untaps");
        }
    }
}

/// CR 106.6 / 605.3a — a restricted source whose ability costs mana joins the
/// retry too: Castle Garenbrig's {2}{G}{G} for six creature-only {G} pays a
/// seven-drop creature off five lands and itself.
#[test]
fn cr_106_6_castle_garenbrig_pays_a_big_creature() {
    let mut g = two_player_game();
    for _ in 0..4 {
        g.add_card_to_battlefield(0, catalog::forest());
    }
    g.add_card_to_battlefield(0, catalog::castle_garenbrig());
    let id = g.add_card_to_hand(0, catalog::craw_wurm()); // {4}{G}{G}
    // Four Forests + Garenbrig's {G} is five mana: short of six without the castle.
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("the castle's six pays for the Wurm");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.id == id));
}

/// CR 308.3 / 106.6 — a Kindred spell carries creature types, so "[type]
/// spells" mana (Master of Dark Rites, Voldaren Estate) pays for a Kindred
/// Goblin instant while "creature spell of [type]" mana (Cavern of Souls,
/// Unclaimed Territory, The Seedcore) still doesn't.
#[test]
fn cr_308_3_kindred_spells_count_for_type_spell_mana_not_creature_mana() {
    use crabomination::card::CreatureType as T;
    let tarfire = catalog::tarfire().spell_kind();
    let spells = SpendRestriction::CreatureOfAnyTypes([T::Goblin, T::Goblin, T::Goblin]);
    assert!(spells.allows(&tarfire), "a Goblin spell");
    assert!(SpendRestriction::CreatureOfType(T::Goblin).allows(&tarfire));
    assert!(!SpendRestriction::CreatureOfTypeUncounterable(T::Goblin).allows(&tarfire));
    assert!(!SpendRestriction::CreatureSpellOfType(T::Goblin).allows(&tarfire));
    let bolt = catalog::lightning_bolt().spell_kind();
    assert!(!spells.allows(&bolt), "a plain instant has no creature type");
}

/// A creature of `t` with "{W}: you gain 1 life".
fn lifegain_body(name: &'static str, t: CreatureType) -> CardDefinition {
    use crabomination::effect::{ActivatedAbility, Effect, Selector, Value};
    CardDefinition {
        name,
        card_types: vec![CardType::Creature],
        subtypes: Subtypes { creature_types: vec![t], ..Default::default() },
        power: 1,
        toughness: 1,
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[crabomination::mana::w()]),
            effect: Effect::GainLife { who: Selector::You, amount: Value::ONE },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// CR 106.6 — Secluded Courtyard's mana also funds "an ability of a creature
/// of the chosen type": a Vampire's {W} ability, not a Bear's.
#[test]
fn cr_106_6_secluded_courtyard_pays_its_types_abilities() {
    for (t, payable) in [(CreatureType::Vampire, true), (CreatureType::Bear, false)] {
        let mut g = two_player_game();
        let court = g.add_card_to_battlefield(0, catalog::secluded_courtyard());
        g.battlefield_find_mut(court).unwrap().chosen_creature_type = Some(CreatureType::Vampire);
        let body = g.add_card_to_battlefield(0, lifegain_body("Test Body", t));
        let r = g.perform_action(GameAction::ActivateAbility {
            card_id: body,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        });
        assert_eq!(r.is_ok(), payable, "{t:?}");
    }
}

/// CR 106.6 — "[type] spell" mana is for spells only: a Vampire's ability is
/// not a Vampire spell (Voldaren Estate).
#[test]
fn cr_106_6_type_spell_mana_does_not_pay_that_types_abilities() {
    let kind = lifegain_body("Test Body", CreatureType::Vampire).ability_spend_kind();
    assert!(!SpendRestriction::CreatureOfType(CreatureType::Vampire).allows(&kind));
    assert!(SpendRestriction::CreatureOfTypeOrItsAbility(CreatureType::Vampire).allows(&kind));
}

/// CR 308.3 — "Elemental spells or abilities of Elementals" (Flamebraider,
/// Smokebraider, Primal Beyond; the Dragon, Villain and Hero lands alike)
/// counts a Kindred spell of the type, which "creature spell of the type"
/// (Secluded Courtyard) does not.
#[test]
fn cr_308_3_a_typed_spells_restriction_takes_a_kindred_spell() {
    use crabomination::card::CreatureType;
    let kindred = catalog::nameless_inversion().spell_kind();
    let elemental_spells = SpendRestriction::TypeSpellOrItsAbility(CreatureType::Elemental);
    assert!(elemental_spells.allows(&kindred), "a Kindred changeling is an Elemental spell");
    assert!(!SpendRestriction::CreatureOfTypeOrItsAbility(CreatureType::Elemental).allows(&kindred));
    assert!(elemental_spells.allows(&catalog::smokebraider().spell_kind()));
    assert!(elemental_spells.allows(&catalog::smokebraider().ability_spend_kind()), "an Elemental's ability");
    assert!(!elemental_spells.allows(&catalog::grizzly_bears().spell_kind()));
    assert!(!elemental_spells.allows(&catalog::lightning_bolt().spell_kind()));
}
