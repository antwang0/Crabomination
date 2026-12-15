//! CR 707.10 — a copy of a spell is not cast. Magecraft says "whenever you
//! cast OR COPY an instant or sorcery spell", so it fires for the copy too
//! (`EventSpec::or_copy`, run by the dispatcher once per `SpellsCopied`),
//! while a plain "whenever you cast" trigger still does not.

use crabomination::catalog;
use crabomination::game::types::{GameAction, Target};
use crabomination::game::*;
use crabomination::mana::Color;
use crabomination::TurnStep;

/// Bolt, then Reverberate copying it: returns how many of `name` seat 0 has.
fn bolt_and_copy(listener: crabomination::card::CardDefinition, name: &str) -> usize {
    let mut g = two_player_game();
    bolt_and_copy_into(&mut g, listener);
    g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.name == name).count()
}

/// Seat 0 casts Bolt at seat 1, then Reverberate copying it, beside `listener`.
fn bolt_and_copy_into(g: &mut GameState, listener: crabomination::card::CardDefinition) {
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.add_card_to_battlefield(0, listener);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    let rev = g.add_card_to_hand(0, catalog::reverberate());
    g.players[0].mana_pool.add(Color::Red, 3);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Bolt");
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: rev,
        target: Some(Target::Permanent(bolt)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Reverberate");
    drain_stack(g);
    assert_eq!(g.players[1].life, 14, "the Bolt and its copy both hit");
}

#[test]
fn cr_707_10_magecraft_fires_for_a_copy() {
    // Bolt cast, Reverberate cast, the copy: three.
    assert_eq!(bolt_and_copy(catalog::storm_kiln_artist(), "Treasure"), 3);
}

#[test]
fn cr_707_10_a_cast_trigger_ignores_the_copy() {
    // "Whenever you cast an instant or sorcery spell": the two casts only.
    assert_eq!(bolt_and_copy(catalog::young_pyromancer(), "Elemental"), 2);
}

/// CR 707.10 — Archmage Emeritus is Magecraft ("cast or copy", 2021-04-16
/// ruling): Bolt and Reverberate cast, plus the copy, draw three.
#[test]
fn cr_707_10_archmage_emeritus_draws_for_a_copy() {
    let mut g = two_player_game();
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::island());
    }
    let before = g.players[0].library.len();
    bolt_and_copy_into(&mut g, catalog::archmage_emeritus());
    assert_eq!(before - g.players[0].library.len(), 3);
}

/// CR 305.1 — Emry's "you may cast target artifact card" is no land drop
/// (2019-10-04 ruling): an artifact land in the graveyard can't be played.
#[test]
fn cr_305_1_emry_cannot_play_an_artifact_land() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let emry = g.add_card_to_battlefield(0, catalog::emry_lurker_of_the_loch());
    g.clear_sickness(emry);
    let land = g.add_card_to_graveyard(0, catalog::seat_of_the_synod());
    g.perform_action(GameAction::ActivateAbility {
        card_id: emry,
        ability_index: 0,
        target: Some(Target::Permanent(land)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Emry");
    drain_stack(&mut g);
    assert!(g.perform_action(GameAction::PlayLand(land)).is_err(), "cast-only permission");
}

/// CR 603.2 — "Whenever THIS creature becomes the target of a spell or
/// ability an opponent controls" (Mossdog): an opponent's Giant Growth on
/// another of your creatures doesn't grow it; one on Mossdog does.
#[test]
fn cr_603_2_mossdog_counts_only_itself_being_targeted() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let dog = g.add_card_to_battlefield(0, catalog::mossdog());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let counters = |g: &GameState| g.battlefield_find(dog).unwrap().counter_count(CounterType::PlusOnePlusOne);
    let growth_on = |g: &mut GameState, target| {
        g.active_player_idx = 1;
        g.priority.player_with_priority = 1;
        g.step = TurnStep::PreCombatMain;
        let spell = g.add_card_to_hand(1, catalog::giant_growth());
        g.players[1].mana_pool.add(Color::Green, 1);
        g.perform_action(GameAction::CastSpell {
            card_id: spell,
            target: Some(Target::Permanent(target)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("Giant Growth");
        drain_stack(g);
    };
    growth_on(&mut g, bear);
    assert_eq!(counters(&g), 0, "another creature was targeted");
    growth_on(&mut g, dog);
    assert_eq!(counters(&g), 1, "Mossdog itself was targeted");
}

/// CR 305.1 / 601 — "you may CAST spells from among them" (Apex of Power)
/// is no land drop: an exiled Forest is marked cast-only, and playing it is
/// refused, while an exiled spell stays castable.
#[test]
fn cr_305_1_a_cast_permission_does_not_play_a_land() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let forest = g.add_card_to_library(0, catalog::forest());
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt());
    let apex = catalog::apex_of_power();
    g.resolve_effect(&apex.effect, &crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0))
        .expect("resolve");
    let perm = |id| g.exile.iter().find(|c| c.id == id).and_then(|c| c.may_play_until);
    assert!(perm(forest).is_some_and(|p| p.cast_only), "the Forest is cast-only");
    assert!(perm(bolt).is_some(), "the Bolt is castable");
    assert!(g.perform_action(GameAction::PlayLand(forest)).is_err(), "no land drop from a cast permission");
}

/// CR 500.4 — mana kept "as steps and phases end" (Savage Ventmaw) survives a step
/// only while unspent: three kept, two spent, one crosses the step (the
/// whole three used to be re-seeded at every step change), and none of it
/// comes back after being spent too.
#[test]
fn cr_500_4_kept_mana_is_not_restored_once_spent() {
    use crabomination::effect::{Effect, PlayerRef, Value};
    use crabomination::mana::{cost, generic, Color};
    let mut g = two_player_game();
    let keep = Effect::AddManaKeptThisTurnCount { who: PlayerRef::You, color: Color::Green, amount: Value::Const(3) };
    g.resolve_effect(&keep, &crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0)).unwrap();
    g.players[0].mana_pool.pay(&cost(&[generic(2)])).expect("pay two");
    g.empty_mana_pools();
    assert_eq!(g.players[0].mana_pool.total(), 1, "only the unspent one kept");
    g.players[0].mana_pool.pay(&cost(&[generic(1)])).expect("pay the last");
    g.empty_mana_pools();
    assert_eq!(g.players[0].mana_pool.total(), 0);
}

/// Klauth's kept mana is "only to cast spells" (`SpendRestriction::SpellsOnly`):
/// it floats as restricted mana, and an unspent pip survives the step.
#[test]
fn cr_106_6_klauth_mana_is_for_spells_and_kept() {
    use crabomination::effect::{Effect, PlayerRef, Value};
    let mut g = two_player_game();
    let keep = Effect::AddManaKeptThisTurnAnyColors { who: PlayerRef::You, amount: Value::Const(2) };
    g.resolve_effect(&keep, &crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0)).unwrap();
    assert_eq!((g.players[0].mana_pool.total(), g.players[0].mana_pool.restricted_total()), (0, 2));
    g.empty_mana_pools();
    assert_eq!(g.players[0].mana_pool.restricted_total(), 2, "kept across the step");
}

/// CR 614.9 — Heroic Sacrifice redirects damage to "you and CREATURES you
/// control": a Bolt at you goes to the chosen creature, a Bolt at your
/// planeswalker doesn't (Gideon's Sacrifice's "permanents" would take it).
#[test]
fn cr_614_9_heroic_sacrifice_covers_you_and_creatures_only() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let wurm = g.add_card_to_battlefield(0, catalog::craw_wurm());
    let pw = g.add_card_to_battlefield(0, catalog::professor_onyx());
    let hs = catalog::heroic_sacrifice();
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, Some(Target::Permanent(wurm)), 0, 0);
    g.resolve_effect(&hs.effect, &ctx).expect("resolve");
    let bolt_at = |g: &mut GameState, target| {
        g.active_player_idx = 1;
        g.priority.player_with_priority = 1;
        g.step = TurnStep::PreCombatMain;
        let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
        g.players[1].mana_pool.add(Color::Red, 1);
        g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(target), additional_targets: vec![], mode: None, x_value: None })
            .expect("Bolt");
        drain_stack(g);
    };
    let (life, loyalty) = (g.players[0].life, g.battlefield_find(pw).unwrap().counter_count(CounterType::Loyalty));
    bolt_at(&mut g, Target::Player(0));
    assert_eq!(g.players[0].life, life, "redirected to the Wurm");
    assert_eq!(g.battlefield_find(wurm).unwrap().damage, 3);
    bolt_at(&mut g, Target::Permanent(pw));
    assert_eq!(g.battlefield_find(pw).unwrap().counter_count(CounterType::Loyalty), loyalty - 3, "a planeswalker isn't covered");
}

/// CR 106.6 — "Spend this mana only to …" riders are restricted mana:
/// Sliver Hive's colored mana (Sliver spells) and Cultivator Drone's {C}
/// (colorless spells and abilities) float restricted, not free.
#[test]
fn cr_106_6_printed_spend_restrictions_float_restricted() {
    for (def, ability) in [(catalog::sliver_hive(), 1usize), (catalog::cultivator_drone(), 0)] {
        let mut g = two_player_game();
        let id = g.add_card_to_battlefield(0, def);
        g.clear_sickness(id);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::ActivateAbility {
            card_id: id,
            ability_index: ability,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        })
        .expect("tap for mana");
        assert_eq!(g.players[0].mana_pool.restricted_total(), 1);
        assert_eq!(g.players[0].mana_pool.total(), 0);
    }
}

/// Vampiric Embrace — "Whenever a creature dealt damage by enchanted creature
/// this turn dies, put a +1/+1 counter on that creature": the enchanted Wurm
/// kills a blocking Hawk and grows (the trigger was missing).
#[test]
fn vampiric_embrace_grows_the_host_off_a_kill() {
    use crabomination::card::CounterType;
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = two_player_game();
    let wurm = g.add_card_to_battlefield(0, catalog::craw_wurm());
    let aura = g.add_card_to_battlefield(0, catalog::vampiric_embrace());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(wurm);
    // A flyer: the Embrace gives the Wurm flying.
    let bear = g.add_card_to_battlefield(1, catalog::suntail_hawk());
    g.clear_sickness(wurm);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    g.declare_attackers(vec![Attack { attacker: wurm, target: AttackTarget::Player(1) }]).expect("attack");
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareBlockers(vec![(bear, wurm)])).expect("block");
    for _ in 0..30 {
        if g.step == TurnStep::EndCombat || g.step == TurnStep::PostCombatMain {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
        drain_stack(&mut g);
    }
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "the Hawk died");
    assert_eq!(g.battlefield_find(wurm).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
}

/// CR 602.5b — "Equip {0}. Activate only once each turn." (Leather Armor)
/// and Dark Knight's Greatsword's "Equip—Pay 3 life. Activate only once each
/// turn.": the second equip in a turn is refused, and the Greatsword's equip
/// costs life, not mana.
#[test]
fn equip_once_each_turn() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let armor = g.add_card_to_battlefield(0, catalog::leather_armor());
    g.perform_action(GameAction::Equip { equipment: armor, target: a }).expect("first equip");
    drain_stack(&mut g);
    assert!(g.perform_action(GameAction::Equip { equipment: armor, target: b }).is_err());
    assert_eq!(g.battlefield_find(armor).unwrap().attached_to, Some(a));

    let sword = g.add_card_to_battlefield(0, catalog::dark_knights_greatsword());
    let life = g.players[0].life;
    g.perform_action(GameAction::Equip { equipment: sword, target: b }).expect("pay 3 life");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life - 3);
    assert!(g.perform_action(GameAction::Equip { equipment: sword, target: a }).is_err());
}

/// CR 602.2b — mana abilities may be activated while paying an equip cost, so
/// equip auto-taps lands like every other activated cost. Regression: equip
/// paid only from the floated pool, so a seat that doesn't pre-float (every
/// bot, since they stopped pre-tapping lands) could never equip — 1-2 Equip
/// actions per ~700 Equipment casts in 1,200 FRA games (2026-11-22).
#[test]
fn cr_602_2b_equip_auto_taps_lands_and_the_bot_equips() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let f1 = g.add_card_to_battlefield(0, catalog::forest());
    let f2 = g.add_card_to_battlefield(0, catalog::forest());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    let axe = g.add_card_to_battlefield(0, catalog::hunters_axe());
    assert!(g.players[0].mana_pool.is_empty());
    let action = HeuristicBot::new().next_action(&g, 0);
    assert_eq!(action, Some(GameAction::Equip { equipment: axe, target: bear }), "the bot equips its only creature");
    g.perform_action(GameAction::Equip { equipment: axe, target: bear }).expect("equip {2} from two untapped lands");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(axe).unwrap().attached_to, Some(bear));
    assert!(g.battlefield_find(f1).unwrap().tapped && g.battlefield_find(f2).unwrap().tapped);
    // Nothing left to pay with: a second equip is refused and changes nothing.
    let other = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(g.perform_action(GameAction::Equip { equipment: axe, target: other }).is_err());
    assert_eq!(g.battlefield_find(axe).unwrap().attached_to, Some(bear));
}

/// CR 602.5b — Luxurious Locomotive's "Crew 1. Activate only once each
/// turn." caps the printed crew only: a second crew is refused, but Kotori's
/// granted crew 2 still animates it.
#[test]
fn crew_once_each_turn_caps_the_printed_crew_only() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let loco = g.add_card_to_battlefield(0, catalog::luxurious_locomotive());
    let c1 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let c2 = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.perform_action(GameAction::Crew { vehicle: loco, crew_creatures: vec![c1] }).expect("crew");
    drain_stack(&mut g);
    assert!(g.perform_action(GameAction::Crew { vehicle: loco, crew_creatures: vec![c2] }).is_err());
    g.add_card_to_battlefield(0, catalog::kotori_pilot_prodigy());
    g.perform_action(GameAction::Crew { vehicle: loco, crew_creatures: vec![c2] })
        .expect("Kotori's crew 2 is a separate ability");
    drain_stack(&mut g);
}

/// CR 602.5b — Phyrexian Battleflies' "{B}: +1/+0. Activate no more than
/// twice each turn." pumps twice and refuses a third (it was an uncapped copy
/// plus a once-per-turn copy, so it pumped without limit).
#[test]
fn phyrexian_battleflies_pumps_at_most_twice() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let flies = g.add_card_to_battlefield(0, catalog::phyrexian_battleflies());
    assert_eq!(g.battlefield_find(flies).unwrap().definition.activated_abilities.len(), 1);
    g.players[0].mana_pool.add(Color::Black, 3);
    let pump = GameAction::ActivateAbility {
        card_id: flies, ability_index: 0, target: None,
        additional_targets: Vec::new(), x_value: None, mode: None,
    };
    for _ in 0..2 {
        g.perform_action(pump.clone()).expect("pump");
        drain_stack(&mut g);
    }
    assert!(g.perform_action(pump).is_err(), "a third pump");
    assert_eq!(g.computed_permanent(flies).unwrap().power, 2);
}

/// CR 602.2b / 602.5b — "Remove a counter from this" is a COST, paid as the
/// ability is activated: Spike Feeder with two +1/+1 counters can gain life
/// twice while both activations wait on the stack, and not a third time
/// (the removal used to happen on resolution, behind a condition that read
/// the counters still there — so a one-counter creature activated forever).
#[test]
fn a_remove_counter_cost_is_paid_on_activation() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let feeder = g.add_card_to_battlefield(0, catalog::spike_feeder());
    g.battlefield_find_mut(feeder).unwrap().add_counters(CounterType::PlusOnePlusOne, 2);
    let gain = GameAction::ActivateAbility {
        card_id: feeder, ability_index: 1, target: None,
        additional_targets: Vec::new(), x_value: None, mode: None,
    };
    g.perform_action(gain.clone()).expect("first");
    assert_eq!(g.battlefield_find(feeder).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
    g.priority.player_with_priority = 0;
    g.perform_action(gain.clone()).expect("second, holding priority");
    g.priority.player_with_priority = 0;
    assert!(g.perform_action(gain).is_err(), "no counter left to pay with");
    let life = g.players[0].life;
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 4);
}

/// CR 702.16b / 608.2b — protection from a colour granted in response makes
/// the spell's target illegal as it resolves: Mother of Runes answers a
/// Murder aimed at a Bear, the Murder fizzles into the graveyard and the Bear
/// lives. (The resolution re-check read Shroud and Hexproof, never
/// protection, so the Bear died with protection from black; the colour pick
/// also named the densest opposing colour rather than the Murder's.)
#[test]
fn protection_granted_in_response_fizzles_the_spell() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    g.active_player_idx = 1;
    g.step = TurnStep::PreCombatMain;
    let mother = g.add_card_to_battlefield(0, catalog::mother_of_runes());
    g.clear_sickness(mother);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    // A red board on the other side: the densest opposing colour isn't black.
    for _ in 0..3 {
        g.add_card_to_battlefield(1, catalog::goblin_guide());
    }
    let murder = g.add_card_to_hand(1, catalog::murder());
    g.players[1].mana_pool.add(Color::Black, 3);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: murder, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Murder");
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: mother, ability_index: 0, target: Some(Target::Permanent(bear)),
        additional_targets: Vec::new(), x_value: None, mode: None,
    })
    .expect("Mother of Runes");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some(), "Murder fizzled");
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Protection(Color::Black)));
    assert!(g.players[1].graveyard.iter().any(|c| c.id == murder));
}

/// CR 608.2b / 702.11b / 702.16b — an ability's sole target that gains
/// hexproof or protection from its source in response is illegal as the
/// ability resolves: Prodigal Sorcerer's ping at a Bear does nothing after
/// Blossoming Defense, or after Mother of Runes names blue. (The ability
/// path re-read only the target filter.)
#[test]
fn an_ability_fizzles_when_its_target_gains_hexproof_or_protection() {
    for answer in ["hexproof", "protection"] {
        let mut g = two_player_game();
        g.active_player_idx = 1;
        g.step = TurnStep::PreCombatMain;
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let sorcerer = g.add_card_to_battlefield(1, catalog::prodigal_sorcerer());
        g.clear_sickness(sorcerer);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::ActivateAbility {
            card_id: sorcerer, ability_index: 0, target: Some(Target::Permanent(bear)),
            additional_targets: Vec::new(), x_value: None, mode: None,
        })
        .expect("ping");
        g.priority.player_with_priority = 0;
        if answer == "hexproof" {
            let defense = g.add_card_to_hand(0, catalog::blossoming_defense());
            g.players[0].mana_pool.add(Color::Green, 1);
            g.perform_action(GameAction::CastSpell {
                card_id: defense, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
            })
            .expect("Blossoming Defense");
        } else {
            let mother = g.add_card_to_battlefield(0, catalog::mother_of_runes());
            g.clear_sickness(mother);
            g.perform_action(GameAction::ActivateAbility {
                card_id: mother, ability_index: 0, target: Some(Target::Permanent(bear)),
                additional_targets: Vec::new(), x_value: None, mode: None,
            })
            .expect("Mother of Runes");
        }
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(bear).map(|c| c.damage), Some(0), "{answer}: the ping fizzled");
    }
}

/// CR 608.2b / 702.16b — an Aura spell whose target gains protection from its
/// colour in response doesn't resolve: Pacifism at a Bear, Gods Willing
/// naming white, and the Pacifism goes to the graveyard instead of the
/// battlefield.
#[test]
fn an_aura_spell_fizzles_on_protection_gained_in_response() {
    let mut g = two_player_game();
    g.active_player_idx = 1;
    g.step = TurnStep::PreCombatMain;
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let pacifism = g.add_card_to_hand(1, catalog::pacifism());
    g.players[1].mana_pool.add(Color::White, 2);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: pacifism, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Pacifism");
    g.priority.player_with_priority = 0;
    let willing = g.add_card_to_hand(0, catalog::gods_willing());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: willing, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Gods Willing");
    let events = drain_stack(&mut g);
    // Not merely swept by CR 704.5m afterwards: it never entered.
    assert!(!events.iter().any(|e| matches!(e, GameEvent::PermanentEntered { card_id } if *card_id == pacifism)));
    assert!(g.battlefield_find(pacifism).is_none());
    assert!(g.players[1].graveyard.iter().any(|c| c.id == pacifism));
}

/// CR 702.16b — protection stops spells of that colour from targeting the
/// permanent whoever controls them: its own controller can't aim a white
/// Gods Willing at a Bear that already has protection from white. (Unlike
/// hexproof, CR 702.11b, there is no "your opponents" clause; the cast gate
/// used to skip the caster's own permanents.)
#[test]
fn protection_stops_your_own_spells_too() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let mut bear = catalog::grizzly_bears();
    bear.keywords.push(Keyword::Protection(Color::White));
    let bear = g.add_card_to_battlefield(0, bear);
    let willing = g.add_card_to_hand(0, catalog::gods_willing());
    g.players[0].mana_pool.add(Color::White, 1);
    assert!(g
        .perform_action(GameAction::CastSpell {
            card_id: willing, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
        })
        .is_err());
}

/// CR 702.11e / 608.2b — hexproof from a colour gained in response makes the
/// spell's target illegal as it resolves: a Murder at a Bear, and a Sign in
/// Blood at its controller, both fizzle after Veil of Summer ("you and
/// permanents you control gain hexproof from blue and from black"). The
/// colour-hexproof check ran at cast only.
#[test]
fn veil_of_summer_in_response_fizzles_the_spell() {
    for at_player in [false, true] {
        let mut g = two_player_game();
        g.active_player_idx = 1;
        g.step = TurnStep::PreCombatMain;
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        for _ in 0..3 {
            g.add_card_to_library(0, catalog::forest());
        }
        let (spell, target) = if at_player {
            (g.add_card_to_hand(1, catalog::sign_in_blood()), Target::Player(0))
        } else {
            (g.add_card_to_hand(1, catalog::murder()), Target::Permanent(bear))
        };
        g.players[1].mana_pool.add(Color::Black, 3);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell {
            card_id: spell, target: Some(target), additional_targets: vec![], mode: None, x_value: None,
        })
        .expect("cast");
        g.priority.player_with_priority = 0;
        let veil = g.add_card_to_hand(0, catalog::veil_of_summer());
        g.players[0].mana_pool.add(Color::Green, 1);
        g.perform_action(GameAction::CastSpell {
            card_id: veil, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
        .expect("Veil of Summer");
        let life = g.players[0].life;
        drain_stack(&mut g);
        assert!(g.battlefield_find(bear).is_some(), "at_player {at_player}");
        assert_eq!(g.players[0].life, life, "at_player {at_player}");
        // Veil's own draw only (an opponent cast a black spell this turn),
        // not Sign in Blood's two.
        assert_eq!(g.players[0].library.len(), 2, "at_player {at_player}");
    }
}

/// CR 702.16b — protection blocks every target slot of a spell, not only the
/// first: Reckless Spite ("destroy two target nonblack creatures") can't name
/// a creature with protection from black second. (The cast gate read slot 0
/// only.)
#[test]
fn protection_blocks_a_later_target_slot() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.step = TurnStep::PreCombatMain;
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let mut warded = catalog::grizzly_bears();
    warded.keywords.push(Keyword::Protection(Color::Black));
    let b = g.add_card_to_battlefield(0, warded);
    let spite = g.add_card_to_hand(1, catalog::reckless_spite());
    g.players[1].mana_pool.add(Color::Black, 3);
    g.players[1].mana_pool.add_colorless(1);
    let cast = GameAction::CastSpell {
        card_id: spite,
        target: Some(Target::Permanent(a)),
        additional_targets: vec![Target::Permanent(b)],
        mode: None,
        x_value: None,
    };
    assert!(g.perform_action(cast).is_err());
    assert!(g.players[1].hand.iter().any(|c| c.id == spite), "back in hand");
}

/// CR 702.16b / 608.2b — a player who gains protection from a colour in
/// response is an illegal target for a spell of that colour: Seht's Tiger
/// flashed in naming red (the colour of the Bolt on the stack) fizzles a
/// Lightning Bolt at its controller's face.
#[test]
fn player_protection_gained_in_response_fizzles_the_spell() {
    let mut g = two_player_game();
    g.active_player_idx = 1;
    g.step = TurnStep::PreCombatMain;
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Bolt");
    g.priority.player_with_priority = 0;
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new(vec![
        crabomination::decision::DecisionAnswer::Color(Color::Red),
    ]));
    let tiger = g.add_card_to_hand(0, catalog::sehts_tiger());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: tiger, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Seht's Tiger");
    let life = g.players[0].life;
    drain_stack(&mut g);
    assert!(g.players[0].protection_colors_eot.contains(Color::Red));
    assert_eq!(g.players[0].life, life, "the Bolt fizzled");
}

/// CR 608.2b / 702.11e — an ability aimed at a player fizzles once that
/// player gains hexproof from its source's colour: Prodigal Sorcerer (blue)
/// pings a player who answers with Veil of Summer.
#[test]
fn an_ability_at_a_player_fizzles_after_veil_of_summer() {
    let mut g = two_player_game();
    g.active_player_idx = 1;
    g.step = TurnStep::PreCombatMain;
    let sorcerer = g.add_card_to_battlefield(1, catalog::prodigal_sorcerer());
    g.clear_sickness(sorcerer);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::ActivateAbility {
        card_id: sorcerer, ability_index: 0, target: Some(Target::Player(0)),
        additional_targets: Vec::new(), x_value: None, mode: None,
    })
    .expect("ping");
    g.priority.player_with_priority = 0;
    let veil = g.add_card_to_hand(0, catalog::veil_of_summer());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: veil, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Veil of Summer");
    let life = g.players[0].life;
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life, "the ping fizzled");
}

/// CR 702.16j / 608.2b — a player who gains protection from a card type while
/// a spell of that type is on the stack is an illegal target for it: Serra's
/// Emissary naming instant arrives (here, put into play mid-stack) under a
/// Lightning Bolt at its controller, and the Bolt fizzles.
#[test]
fn player_protection_from_a_card_type_fizzles_the_spell() {
    use crabomination::card::CardType;
    let mut g = two_player_game();
    g.active_player_idx = 1;
    g.step = TurnStep::PreCombatMain;
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Bolt");
    let angel = g.add_card_to_battlefield(0, catalog::serras_emissary());
    g.battlefield_find_mut(angel).unwrap().chosen_card_type = Some(CardType::Instant);
    let life = g.players[0].life;
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life, "the Bolt fizzled");
}

/// CR 702.16e — a resolving spell's damage is prevented by protection from
/// its colour, for a creature and for a player: Pyroclasm leaves a
/// protection-from-red Bear unharmed, and Flame Rift does nothing to a
/// player with protection from red. (The resolving card is held by the
/// resolver, out of every zone, so the source lookups found no colours and
/// both took the damage.)
#[test]
fn a_resolving_spell_s_damage_respects_protection() {
    use crabomination::card::Keyword;
    let mut g = two_player_game();
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.step = TurnStep::PreCombatMain;
    let mut warded = catalog::grizzly_bears();
    warded.keywords.push(Keyword::Protection(Color::Red));
    let bear = g.add_card_to_battlefield(0, warded);
    let clasm = g.add_card_to_hand(1, catalog::pyroclasm());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.players[1].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: clasm, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Pyroclasm");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).map(|c| c.damage), Some(0), "the pro-red Bear took nothing");

    // Flame Rift ("4 damage to each player") against a player with
    // protection from red (Seht's Tiger's grant): only its caster is hurt.
    g.players[0].protection_colors_eot.insert(Color::Red);
    let rift = g.add_card_to_hand(1, catalog::flame_rift());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.players[1].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 1;
    let (mine, theirs) = (g.players[0].life, g.players[1].life);
    g.perform_action(GameAction::CastSpell {
        card_id: rift, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Flame Rift");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, mine, "protection from red");
    assert_eq!(g.players[1].life, theirs - 4);
}

/// CR 702.73a / 205.3 — a GRANTED changeling is every creature type for a
/// "Slivers have …" grant: Omo's everything counter makes Wonderscape Sage a
/// Sliver, so it has Hibernation Sliver's "Pay 2 life: return this permanent
/// to its owner's hand". (The grant scan's printed fast path read changeling
/// off the printed line; a debug pod's grant audit caught it, seed 9600037.)
#[test]
fn a_granted_changeling_gets_sliver_grants() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::omo_queen_of_vesuva());
    g.add_card_to_battlefield(0, catalog::hibernation_sliver());
    let sage = g.add_card_to_battlefield(0, catalog::wonderscape_sage());
    assert!(g.granted_abilities_for(sage).is_empty(), "not a Sliver yet");
    g.battlefield_find_mut(sage).unwrap().add_counters(CounterType::Everything, 1);
    assert_eq!(g.granted_abilities_for(sage).len(), 1, "a Sliver through the granted changeling");
}

/// CR 608.2b / 702.16b — a COPY of a spell re-checks its target too: Murder,
/// Reverberate copying it, and Mother of Runes giving the Bear protection
/// from black in answer to the copy — the copy fizzles, then the Murder.
/// (The copy inherits the original's `cast_bf_slots`, so it
/// takes the same re-check as the cast spell.)
#[test]
fn a_spell_copy_fizzles_on_protection_gained_in_response() {
    let mut g = two_player_game();
    g.active_player_idx = 1;
    g.step = TurnStep::PreCombatMain;
    let mother = g.add_card_to_battlefield(0, catalog::mother_of_runes());
    g.clear_sickness(mother);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let murder = g.add_card_to_hand(1, catalog::murder());
    let rev = g.add_card_to_hand(1, catalog::reverberate());
    g.players[1].mana_pool.add(Color::Black, 3);
    g.players[1].mana_pool.add(Color::Red, 3);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: murder, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Murder");
    g.priority.player_with_priority = 1;
    let murder_stack = g.stack.len();
    g.perform_action(GameAction::CastSpell {
        card_id: rev, target: Some(Target::Permanent(murder)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Reverberate");
    // Resolve Reverberate: the copy of Murder goes on the stack.
    g.resolve_top_of_stack().expect("Reverberate resolves");
    assert_eq!(g.stack.len(), murder_stack + 1, "the copy is on the stack");
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: mother, ability_index: 0, target: Some(Target::Permanent(bear)),
        additional_targets: Vec::new(), x_value: None, mode: None,
    })
    .expect("Mother of Runes");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some(), "both Murders fizzled");
}

/// CR 400.7 / 611.2c — a crewed Vehicle is an artifact creature "until end of
/// turn" by its own effect; flickered, it returns as a new object and that
/// effect doesn't follow it (the returned Copter isn't a creature).
#[test]
fn cr_611_2c_a_flickered_crewed_vehicle_is_no_creature() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let copter = g.add_card_to_battlefield(0, catalog::smugglers_copter());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.perform_action(GameAction::Crew { vehicle: copter, crew_creatures: vec![bear] }).expect("crew 1");
    drain_stack(&mut g);
    let is_creature = |g: &GameState, id| {
        g.computed_permanent(id).is_some_and(|c| c.card_types().contains(&crabomination::card::CardType::Creature))
    };
    assert!(is_creature(&g, copter));
    let shift = g.add_card_to_hand(0, catalog::cloudshift());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: shift, target: Some(Target::Permanent(copter)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Cloudshift");
    drain_stack(&mut g);
    let back = g.battlefield.iter().find(|c| c.definition.name == "Smuggler's Copter").map(|c| c.id).expect("returned");
    assert!(!is_creature(&g, back), "the crew animation ended with the old object");
}
