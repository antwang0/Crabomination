//! CR 205.3 / 702.73a — a permanent's creature types are its current ones: a
//! changeling is every creature type, and an animated land is a creature of
//! the types its animation gives. Battlefield walks that read the printed
//! type line got both wrong (`GameState::permanent_has_creature_type`).

use crabomination::card::{CreatureType, CardDefinition};
use crabomination::catalog;
use crabomination::decision::{DecisionAnswer, ScriptedDecider};
use crabomination::game::types::{GameAction, Target};
use crabomination::game::*;
use crabomination::mana::Color;
use crabomination::TurnStep;

fn main_phase() -> GameState {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g
}

fn activate(g: &mut GameState, id: crabomination::card::CardId, index: usize, target: Option<Target>) {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: index, target, additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("activate");
    drain_stack(g);
}

/// Crippling Fear naming Elf: a changeling keeps its size, an animated Treetop
/// Village (a creature that isn't an Elf) shrinks — the printed read had both
/// backwards (the Village isn't a printed creature, the Outcast isn't a
/// printed Elf).
#[test]
fn cr_702_73a_crippling_fear_reads_current_types() {
    let mut g = main_phase();
    let outcast = g.add_card_to_battlefield(1, catalog::changeling_outcast());
    let village = g.add_card_to_battlefield(1, catalog::treetop_village());
    g.clear_sickness(village);
    g.battlefield_find_mut(village).unwrap().controller = 0;
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    activate(&mut g, village, 1, None);
    g.battlefield_find_mut(village).unwrap().controller = 1;
    let fear = g.add_card_to_hand(0, catalog::crippling_fear());
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::CreatureType(CreatureType::Elf)]));
    g.perform_action(GameAction::CastSpell { card_id: fear, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(outcast).is_some(), "a changeling is an Elf");
    assert!(g.battlefield_find(village).is_none(), "the 3/3 Ape took -3/-3");
}

/// Elvish Guidance ("an additional {G} for each Elf on the battlefield") and
/// Sliver Legion (+1/+1 per other Sliver) count a changeling.
#[test]
fn cr_702_73a_type_counts_include_changelings() {
    let mut g = main_phase();
    let land = g.add_card_to_battlefield(0, catalog::forest());
    let guidance = g.add_card_to_battlefield(0, catalog::elvish_guidance());
    g.battlefield_find_mut(guidance).unwrap().attached_to = Some(land);
    g.add_card_to_battlefield(0, catalog::llanowar_elves());
    g.add_card_to_battlefield(1, catalog::changeling_outcast());
    activate(&mut g, land, 0, None);
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 3, "{{G}} + Elves + the changeling");

    let mut g = main_phase();
    let legion: CardDefinition = catalog::sliver_legion();
    let legion = g.add_card_to_battlefield(0, legion);
    g.add_card_to_battlefield(1, catalog::changeling_outcast());
    assert_eq!(g.computed_permanent(legion).unwrap().power, 8, "7/7 + one other Sliver");
}

/// CR 613.1d — "is a creature" on the battlefield is the layer view: Living
/// Death's "sacrifices all creatures they control" takes an animated Treetop
/// Village (the walk read the printed type line and left it).
#[test]
fn cr_613_1d_living_death_sacrifices_an_animated_land() {
    let mut g = main_phase();
    let village = g.add_card_to_battlefield(0, catalog::treetop_village());
    g.clear_sickness(village);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    activate(&mut g, village, 1, None);
    let ld = g.add_card_to_hand(0, catalog::living_death());
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell { card_id: ld, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(village).is_none(), "the 3/3 Ape was a creature");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == village));
}

/// CR 702.14c / 305.7 — landwalk reads the defender's current land types:
/// Urborg makes their Forest a Swamp, so Bog Wraith's swampwalk makes it
/// unblockable (the check read the printed type line).
#[test]
fn cr_702_14c_swampwalk_sees_urborg() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::urborg_tomb_of_yawgmoth());
    let wraith = g.add_card_to_battlefield(0, catalog::bog_wraith());
    g.clear_sickness(wraith);
    g.add_card_to_battlefield(1, catalog::forest());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: wraith, target: AttackTarget::Player(1) }]))
        .expect("attack");
    drain_stack(&mut g);
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    assert!(g.perform_action(GameAction::DeclareBlockers(vec![(bear, wraith)])).is_err(), "the Forest is a Swamp");
}

/// CR 105.2 — "colors among permanents you control" are current colours: an
/// animated Treetop Village is a green Ape, so Shimmercreep (black) drains 2,
/// not 1 (the count read the Village's printed, colourless line).
#[test]
fn cr_105_2_vivid_counts_an_animated_lands_colour() {
    let mut g = main_phase();
    let village = g.add_card_to_battlefield(0, catalog::treetop_village());
    g.clear_sickness(village);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    activate(&mut g, village, 1, None);
    let opp = g.players[1].life;
    g.move_card_to_battlefield_for_test(0, catalog::shimmercreep());
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, opp - 2, "black + green");
}

/// CR 613.1d / 702.73a — Shared Animosity counts an animated Mutavault (a
/// creature with every creature type while animated) as an attacker sharing
/// the Elf's type: the walk read the printed, noncreature line.
#[test]
fn cr_613_1d_shared_animosity_counts_an_animated_mutavault() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::shared_animosity());
    let elf = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    let vault = g.add_card_to_battlefield(0, catalog::mutavault());
    g.clear_sickness(elf);
    g.clear_sickness(vault);
    g.players[0].mana_pool.add_colorless(1);
    activate(&mut g, vault, 1, None);
    g.step = TurnStep::DeclareAttackers;
    let at = |attacker| Attack { attacker, target: AttackTarget::Player(1) };
    g.perform_action(GameAction::DeclareAttackers(vec![at(elf), at(vault)])).expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(elf).unwrap().power, 2, "1 + the other attacking Elf-typed creature");
}

/// CR 613.1d — "an artifact" on the battlefield is the layer view: a Mutavault
/// made an artifact by Liquimetal Coating is one to Tezzeret, Betrayer of
/// Flesh, so its {1} animation costs nothing (the discount read the printed,
/// non-artifact line).
#[test]
fn cr_613_1d_liquimetal_coated_land_is_an_artifact_to_tezzeret() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::tezzeret_betrayer_of_flesh());
    let coating = g.add_card_to_battlefield(0, catalog::liquimetal_coating());
    let vault = g.add_card_to_battlefield(0, catalog::mutavault());
    // The Coating's effect, not its activation: activating the Coating (an
    // artifact) would itself spend Tezzeret's once-a-turn discount.
    let coat = catalog::liquimetal_coating().activated_abilities[0].effect.clone();
    let ctx = crabomination::game::effects::EffectContext::for_trigger(coating, 0, Some(Target::Permanent(vault)), 0);
    g.resolve_effect(&coat, &ctx).unwrap();
    // Tapped, so it can't pay its own {1}: only the discount covers it.
    g.battlefield_find_mut(vault).unwrap().tapped = true;
    activate(&mut g, vault, 1, None);
    assert!(g.computed_permanent(vault).unwrap().card_types().contains(&crabomination::card::CardType::Creature));
}

/// Two abilities of one permanent pushed by hand, a 1-life and a 5-life gain;
/// returns (source, lower ability id, upper ability id).
fn two_abilities_of_one_source(g: &mut GameState) -> (crabomination::card::CardId, crabomination::card::CardId, crabomination::card::CardId) {
    use crabomination::effect::{Effect, Selector, Value};
    use crabomination::game::types::TriggerPush;
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let gain = |n| Effect::GainLife { who: Selector::You, amount: Value::Const(n) };
    g.push_stack(TriggerPush::new(src, 0, gain(1)).build());
    g.push_stack(TriggerPush::new(src, 0, gain(5)).build());
    let ids: Vec<_> = g.stack.iter().filter_map(|si| match si {
        StackItem::Trigger { ability_id, .. } => Some(crabomination::card::CardId(*ability_id)),
        _ => None,
    }).collect();
    assert_ne!(ids[0], ids[1], "each ability is its own object");
    (src, ids[0], ids[1])
}

use crabomination::game::types::StackItem;

/// CR 115.1 / 113.7 — "copy target triggered ability" names one ability, not
/// its source: of two abilities of one permanent on the stack, Strionic
/// Resonator copies the LOWER one when that is the one targeted (the old
/// source-addressed target always took the topmost). The source permanent
/// itself is no longer a legal target.
#[test]
fn cr_115_1_strionic_resonator_copies_the_targeted_one_of_two_abilities() {
    let mut g = main_phase();
    let resonator = g.add_card_to_battlefield(0, catalog::strionic_resonator());
    let (src, lower, upper) = two_abilities_of_one_source(&mut g);
    g.players[0].mana_pool.add_colorless(2);
    let legal = g.legal_targets_for_filter(
        &crabomination::card::SelectionRequirement::HasTriggeredAbilityOnStack
            .and(crabomination::card::SelectionRequirement::ControlledByYou),
        false,
        0,
        Some(resonator),
    );
    assert_eq!(legal, vec![Target::Permanent(upper), Target::Permanent(lower)], "both abilities, topmost first");
    let by_source = GameAction::ActivateAbility {
        card_id: resonator, ability_index: 0, target: Some(Target::Permanent(src)),
        additional_targets: vec![], x_value: None, mode: None,
    };
    assert!(g.perform_action(by_source).is_err(), "the source is not an ability");
    let life = g.players[0].life;
    activate(&mut g, resonator, 0, Some(Target::Permanent(lower)));
    assert_eq!(g.players[0].life, life + 1 + 5 + 1, "the 1-life ability was copied");
}

/// CR 115.1 — Stifle counters the targeted ability; the other ability of the
/// same source still resolves.
#[test]
fn cr_115_1_stifle_counters_the_targeted_one_of_two_abilities() {
    let mut g = main_phase();
    let (_, lower, _) = two_abilities_of_one_source(&mut g);
    let stifle = g.add_card_to_hand(0, catalog::stifle());
    g.players[0].mana_pool.add(Color::Blue, 1);
    let life = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: stifle, target: Some(Target::Permanent(lower)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Stifle the lower ability");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 5, "only the 5-life ability resolved");
}

/// CR 707.10 — a copy of an ability is a new object with its own id, so a
/// second copier can't confuse it with the original.
#[test]
fn cr_707_10_a_copied_ability_gets_its_own_id() {
    let mut g = main_phase();
    let resonator = g.add_card_to_battlefield(0, catalog::strionic_resonator());
    let (_, _, upper) = two_abilities_of_one_source(&mut g);
    g.players[0].mana_pool.add_colorless(2);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: resonator, ability_index: 0, target: Some(Target::Permanent(upper)),
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("activate");
    // Resolve only the Resonator's ability: the copy lands on top.
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    let ids: Vec<u32> = g.stack.iter().filter_map(|si| match si {
        StackItem::Trigger { ability_id, .. } => Some(*ability_id),
        _ => None,
    }).collect();
    assert_eq!(ids.len(), 3, "two originals and the copy: {ids:?}");
    let mut uniq = ids.clone();
    uniq.sort_unstable();
    uniq.dedup();
    assert_eq!(uniq.len(), 3, "every ability on the stack has its own id");
}

/// CR 303.4f — an Aura card a plain "return it to the battlefield" puts there
/// enters attached to something it can enchant (its controller's choice), not
/// unattached for the state-based check to bin (CR 704.5m). Rise to Glory's
/// Aura mode returns Wild Growth onto a land; with nothing to enchant it
/// stays in the graveyard (CR 303.4i).
#[test]
fn cr_303_4f_an_aura_returned_to_the_battlefield_enters_attached() {
    let mut g = main_phase();
    let growth = g.add_card_to_graveyard(0, catalog::wild_growth());
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, Some(Target::Permanent(growth)), 0, 0);
    let mode = match &catalog::rise_to_glory().effect {
        crabomination::effect::Effect::ChooseModesCast { modes, .. } => modes[1].clone(),
        other => panic!("{other:?}"),
    };
    g.resolve_effect(&mode, &ctx).expect("no land: stays");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == growth), "nothing to enchant: it stays put");
    let forest = g.add_card_to_battlefield(0, catalog::forest());
    g.resolve_effect(&mode, &ctx).expect("return");
    g.check_state_based_actions();
    assert_eq!(g.battlefield_find(growth).and_then(|c| c.attached_to), Some(forest));
}

/// CR 110.2 — a permanent enters under the control the effect names: a
/// `ZoneDest` naming a TARGETED player puts it under that player even though
/// the placement runs in a context without the caster's targets. It used to
/// pass `PlayerRef::Target(0)` through unresolved, so the card landed under
/// whoever the bare context read as slot 0 (The Beamtown Bullies at three
/// seats gave the creature to its own controller).
#[test]
fn cr_110_2_a_zone_dest_naming_a_target_player_resolves_it() {
    use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    let wurm = g.add_card_to_graveyard(0, catalog::craw_wurm());
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let mut ctx = crabomination::game::effects::EffectContext::for_ability(src, 0, None);
    ctx.targets = vec![Target::Player(2), Target::Permanent(wurm)];
    let effect = Effect::Move {
        what: Selector::Target(1),
        to: ZoneDest::Battlefield { controller: PlayerRef::Target(0), tapped: false },
    };
    g.resolve_effect(&effect, &ctx).expect("move");
    assert_eq!(g.battlefield_find(wurm).map(|c| c.controller), Some(2));
}

/// CR 611.2a — a continuous effect from a resolved ability lasts for its
/// stated duration even if its source leaves: a creature's "until end of
/// turn" base-P/T change and an Island granted "for as long as it has a
/// flood counter" both outlive the creature.
#[test]
fn cr_611_2a_resolved_effects_outlive_their_source() {
    use crabomination::card::{CounterType, LandType};
    use crabomination::effect::{Duration, Effect, Selector, Value};
    let mut g = crabomination::game::two_player_game();
    let src = g.add_card_to_battlefield(0, crabomination::catalog::grizzly_bears());
    let wurm = g.add_card_to_battlefield(1, crabomination::catalog::craw_wurm());
    let land = g.add_card_to_battlefield(0, crabomination::catalog::forest());
    g.battlefield_find_mut(land).unwrap().add_counters(CounterType::Flood, 1);
    let run = |g: &mut crabomination::game::GameState, effect: Effect, t: crabomination::card::CardId| {
        let target = crabomination::game::types::Target::Permanent(t);
        let mut ctx = crabomination::game::effects::EffectContext::for_ability(src, 0, Some(target.clone()));
        ctx.targets = vec![target];
        g.resolve_effect(&effect, &ctx).expect("resolves");
    };
    run(&mut g, Effect::SetBasePT { what: Selector::Target(0), power: Value::Const(0), toughness: Value::Const(1), duration: Duration::EndOfTurn }, wurm);
    run(
        &mut g,
        Effect::GainLandType { what: Selector::Target(0), land_type: LandType::Island, duration: Duration::WhileHasCounter(CounterType::Flood) },
        land,
    );
    g.destroy_permanent(src, false, &mut Vec::new());
    g.check_state_based_actions();
    assert_eq!(g.computed_permanent(wurm).unwrap().power, 0, "the base 0/1 lasts until end of turn");
    assert!(g.computed_permanent(land).unwrap().subtypes().land_types.contains(&LandType::Island));
}

/// CR 611.2c — a resolved "creatures you control get +3/+3" locks its
/// affected set as it resolves: a creature entering later isn't pumped.
#[test]
fn cr_611_2c_a_resolved_pump_skips_later_creatures() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ov = g.add_card_to_hand(0, catalog::overrun());
    g.players[0].mana_pool.add(Color::Green, 3);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell { card_id: ov, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    drain_stack(&mut g);
    let late = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert_eq!(g.computed_permanent(bear).unwrap().power, 5);
    assert_eq!(g.computed_permanent(late).unwrap().power, 2, "entered after Overrun resolved");
    assert!(!g.computed_permanent(late).unwrap().keywords().contains(&crabomination::card::Keyword::Trample));
}

/// CR 119.9 / 120.3f — two lifelinkers' combat damage is dealt at once, but
/// each source causes its own life gain: Ajani's Pridemate triggers twice.
#[test]
fn cr_119_9_each_lifelink_source_is_its_own_life_gain() {
    use crabomination::card::CounterType;
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = main_phase();
    let cat = g.add_card_to_battlefield(0, catalog::ajanis_pridemate());
    let a = g.add_card_to_battlefield(0, catalog::vampire_nighthawk());
    let b = g.add_card_to_battlefield(0, catalog::vampire_nighthawk());
    g.clear_sickness(a);
    g.clear_sickness(b);
    g.step = TurnStep::DeclareAttackers;
    g.declare_attackers(vec![
        Attack { attacker: a, target: AttackTarget::Player(1) },
        Attack { attacker: b, target: AttackTarget::Player(1) },
    ])
    .expect("attack");
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 24);
    assert_eq!(g.battlefield_find(cat).unwrap().counter_count(CounterType::PlusOnePlusOne), 2);
}

/// CR 702.73a / 613.8 — a creature GIVEN changeling by a static (Maskwood
/// Nexus) is every creature type inside the layer pass too: a Goblin lord's
/// type-filtered anthem reaches it.
#[test]
fn cr_702_73a_granted_changeling_is_every_creature_type() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::maskwood_nexus());
    g.add_card_to_battlefield(0, catalog::goblin_king());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert_eq!(g.computed_permanent(bear).unwrap().power, 3, "Goblin King pumps the Nexus-made Goblin");
}

/// CR 613.8 — a color-filtered anthem reads colors after layer 5: Honor of the
/// Pure pumps a creature made white and stops pumping a white one made red.
#[test]
fn cr_613_8_a_color_anthem_reads_layer_5_colors() {
    use crabomination::effect::{Duration, Effect, Selector};
    use crabomination::mana::Color;
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::honor_of_the_pure());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let knight = g.add_card_to_battlefield(0, catalog::white_knight());
    let paint = |g: &mut GameState, id, color| {
        let t = Target::Permanent(id);
        let mut ctx = crabomination::game::effects::EffectContext::for_ability(id, 0, Some(t.clone()));
        ctx.targets = vec![t];
        let e = Effect::BecomeColor { what: Selector::Target(0), colors: vec![color], duration: Duration::EndOfTurn, additive: false };
        g.resolve_effect(&e, &ctx).expect("resolves");
    };
    assert_eq!(g.computed_permanent(knight).unwrap().power, 3);
    paint(&mut g, bear, Color::White);
    paint(&mut g, knight, Color::Red);
    assert_eq!(g.computed_permanent(bear).unwrap().power, 3, "made white");
    assert_eq!(g.computed_permanent(knight).unwrap().power, 2, "made red");
}

/// CR 613.8 — a keyword-filtered anthem reads layer-6 abilities: Favorable
/// Winds pumps a creature Levitation gives flying.
#[test]
fn cr_613_8_a_keyword_anthem_reads_granted_keywords() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::favorable_winds());
    g.add_card_to_battlefield(0, catalog::levitation());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&crabomination::card::Keyword::Flying));
    assert_eq!(g.computed_permanent(bear).unwrap().power, 3, "Levitation's flying meets Favorable Winds");
}

/// CR 603.2c / 120.3 — one damage-dealing sentence is one damage event per
/// source: Pestilence Demon's "1 damage to each creature and each player"
/// fires Spirit Link's recipient-agnostic "whenever enchanted creature deals
/// damage" ONCE, for the total, not once per recipient.
#[test]
fn cr_603_2c_a_noncombat_sweep_fires_deals_damage_once() {
    let mut g = main_phase();
    let demon = g.add_card_to_battlefield(0, catalog::pestilence_demon());
    let link = g.add_card_to_battlefield(0, catalog::spirit_link());
    g.battlefield_find_mut(link).unwrap().attached_to = Some(demon);
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let sweep = g.battlefield_find(demon).unwrap().definition.activated_abilities[0].effect.clone();
    let ctx = crabomination::game::effects::EffectContext::for_ability(demon, 0, None);
    g.resolve_effect(&sweep, &ctx).expect("resolves");
    let fires: Vec<u32> = g
        .stack
        .iter()
        .filter_map(|si| match si {
            crabomination::game::types::StackItem::Trigger { source, event_amount, .. } if *source == link => {
                Some(*event_amount)
            }
            _ => None,
        })
        .collect();
    assert_eq!(fires, vec![5], "three creatures and two players: one fire for 5");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 24, "19 after the ping, +5");
}

/// CR 603.2 — an ability triggers when its event happens, not when the
/// resolution ends: Martial Coup (X = 5) makes five Soldiers and THEN
/// destroys every other creature, so Soul Warden, on the battlefield as each
/// Soldier entered, gains 1 life five times though it is dead by dispatch.
#[test]
fn cr_603_2_a_listener_the_resolution_removes_saw_the_entries_before() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, catalog::soul_warden());
    let coup = g.add_card_to_hand(0, catalog::martial_coup());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(GameAction::CastSpell {
        card_id: coup,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: Some(5),
    })
    .expect("cast Martial Coup for X=5");
    drain_stack(&mut g);
    assert!(!g.battlefield.iter().any(|c| c.definition.name == "Soul Warden"), "the sweep took the Warden");
    assert_eq!(g.players[0].life, 25, "one life per Soldier that entered before the sweep");
}

/// CR 704.3 — state-based actions aren't checked part-way through a
/// resolution: an Aura whose host a spell destroys is still on the
/// battlefield until the spell is done, then goes in the sweep, and its own
/// "put into a graveyard" trigger still fires (Reach for the Sky draws).
#[test]
fn cr_704_3_an_orphaned_aura_goes_in_the_sweep_after_the_resolution() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let aura = g.add_card_to_hand(0, catalog::reach_for_the_sky());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: aura,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast Reach for the Sky");
    drain_stack(&mut g);
    g.add_card_to_library(0, catalog::forest());
    let hand = g.players[0].hand.len();
    let blade = g.add_card_to_hand(0, catalog::doom_blade());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: blade,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast Doom Blade");
    drain_stack(&mut g);
    assert!(g.battlefield_find(aura).is_none(), "swept once the spell resolved");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == aura));
    assert_eq!(g.players[0].hand.len(), hand + 1, "the Aura's trigger drew one");
}

/// CR 603.2 — the same for a "whenever you gain life" listener: a resolution
/// that gains life and then destroys every creature still triggers Marauding
/// Blight-Priest, which was on the battlefield when the life came in.
#[test]
fn cr_603_2_a_departed_life_gain_listener_saw_the_gain() {
    use crabomination::card::SelectionRequirement;
    use crabomination::effect::{Effect, Selector, Value};
    let mut g = main_phase();
    let priest = g.add_card_to_battlefield(0, catalog::marauding_blight_priest());
    let seq = Effect::Seq(vec![
        Effect::GainLife { who: Selector::You, amount: Value::Const(3) },
        Effect::ForEach {
            selector: Selector::EachPermanent(SelectionRequirement::Creature),
            body: Box::new(Effect::Destroy { what: Selector::TriggerSource }),
        },
    ]);
    let ctx = crabomination::game::effects::EffectContext::for_ability(priest, 0, None);
    let events = g.resolve_effect(&seq, &ctx).expect("resolves");
    g.dispatch_triggers_for_events(&events);
    drain_stack(&mut g);
    assert!(g.battlefield_find(priest).is_none(), "the sweep took the priest");
    assert_eq!(g.players[0].life, 23);
    assert_eq!(g.players[1].life, 19, "the priest saw the gain before it died");
}

/// CR 111.8 / 700.11 — a token that dies is no card: it doesn't count as a
/// card put into your graveyard this turn and doesn't descend. A creature
/// card dying does both.
#[test]
fn cr_111_8_a_dying_token_is_no_card_put_into_a_graveyard() {
    use crabomination::effect::{Effect, Selector};
    let mut g = main_phase();
    let tok = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(tok).unwrap().is_token = true;
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(&Effect::Destroy { what: Selector::ExactObjects(vec![tok]) }, &ctx).unwrap();
    assert!(!g.players[0].descended_this_turn, "a token doesn't descend");
    assert_eq!(g.players[0].cards_to_graveyard_this_turn, 0);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.resolve_effect(&Effect::Destroy { what: Selector::ExactObjects(vec![bear]) }, &ctx).unwrap();
    assert!(g.players[0].descended_this_turn, "a permanent card does");
    assert_eq!(g.players[0].cards_to_graveyard_this_turn, 1);
}

/// CR 111.7 / 704.5d — a token that died this resolution sits in the
/// graveyard until the next state-based check, but it is never a card: a
/// "cards in your graveyard" count read in the same resolution skips it.
#[test]
fn cr_111_7_a_dead_token_is_not_a_graveyard_card() {
    use crabomination::card::SelectionRequirement;
    use crabomination::effect::{Effect, PlayerRef, Selector, Value};
    let mut g = main_phase();
    let spirit = g.add_card_to_hand(0, catalog::raise_the_alarm());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell { card_id: spirit, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("tokens");
    drain_stack(&mut g);
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let seq = Effect::Seq(vec![
        Effect::ForEach {
            selector: Selector::EachPermanent(SelectionRequirement::Creature),
            body: Box::new(Effect::Destroy { what: Selector::TriggerSource }),
        },
        Effect::GainLife { who: Selector::You, amount: Value::GraveyardSizeOf(PlayerRef::You) },
    ]);
    let ctx = crabomination::game::effects::EffectContext::for_ability(spirit, 0, None);
    g.resolve_effect(&seq, &ctx).expect("resolves");
    assert_eq!(g.players[0].life, 22, "the Bears and Raise the Alarm, not the two Soldiers");
}

/// CR 707.2 — a copy takes the copiable values only: an ability an effect
/// granted (baked into the definition for as long as the object lasts) is not
/// one. A Bear that gained flying for good, copied, makes a Bear without it.
#[test]
fn cr_707_2_a_permanent_keyword_grant_is_not_copied() {
    use crabomination::card::Keyword;
    use crabomination::effect::{Duration, Effect, Selector};
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let copier = g.add_card_to_battlefield(0, catalog::hill_giant());
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    let grant = Effect::GrantKeyword {
        what: Selector::ExactObjects(vec![bear]),
        keyword: Keyword::Flying,
        duration: Duration::Permanent,
    };
    g.resolve_effect(&grant, &ctx).expect("grant");
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Flying));
    let copy = Effect::BecomeCopyOf {
        what: Selector::ExactObjects(vec![copier]),
        source: Selector::ExactObjects(vec![bear]),
        extra_creature_types: vec![],
        keep_own_triggered: false,
        keep_own_activated: false,
        keep_name: false,
    };
    g.resolve_effect(&copy, &ctx).expect("copy");
    let cp = g.computed_permanent(copier).unwrap();
    assert_eq!(g.battlefield_find(copier).unwrap().definition.name, "Grizzly Bears");
    assert!(!cp.keywords().contains(&Keyword::Flying), "the grant was an effect, not a copiable value");
}

/// CR 707.2 — the same for a token copy: a token copy of a Bear that gained
/// flying for good is a Bear without flying.
#[test]
fn cr_707_2_a_token_copy_skips_a_permanent_keyword_grant() {
    use crabomination::card::Keyword;
    use crabomination::effect::{Duration, Effect, PlayerRef, Selector, Value};
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    let grant = Effect::GrantKeyword {
        what: Selector::ExactObjects(vec![bear]),
        keyword: Keyword::Flying,
        duration: Duration::Permanent,
    };
    g.resolve_effect(&grant, &ctx).expect("grant");
    let copy = Effect::CreateTokenCopyOf {
        extra_keywords: vec![],
        who: PlayerRef::You,
        count: Value::ONE,
        source: Selector::ExactObjects(vec![bear]),
        extra_creature_types: vec![],
        extra_card_types: vec![],
        override_pt: None,
        override_colors: None,
        enters_tapped: false,
        non_legendary: false,
        legendary: false,
        no_mana_cost: false,
        enters_with_counters: None,
        remove_keywords: vec![],
    };
    g.resolve_effect(&copy, &ctx).expect("token copy");
    let token = g.battlefield.iter().find(|c| c.is_token).expect("a token").id;
    assert!(!g.computed_permanent(token).unwrap().keywords().contains(&Keyword::Flying));
}

/// CR 111.8 — a creature TOKEN sacrificed earlier in the resolution is no
/// creature card in the graveyard: a land, an instant and an artifact read
/// three card types (delirium's count), not four.
#[test]
fn cr_111_8_a_dead_token_is_no_card_type_for_delirium() {
    use crabomination::card::{SelectionRequirement as R, Value};
    use crabomination::effect::{Effect, PlayerRef, Selector};
    let mut g = main_phase();
    g.add_card_to_graveyard(0, catalog::forest());
    g.add_card_to_graveyard(0, catalog::lightning_bolt());
    g.add_card_to_graveyard(0, catalog::sol_ring());
    let tok = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(tok).unwrap().is_token = true;
    let life = g.players[0].life;
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    let body = Effect::Seq(vec![
        Effect::Sacrifice { who: Selector::You, count: Value::ONE, filter: R::Creature },
        Effect::GainLife { who: Selector::You, amount: Value::CardTypesInGraveyard(PlayerRef::You) },
    ]);
    g.resolve_effect(&body, &ctx).unwrap();
    assert_eq!(g.players[0].life, life + 3);
}

/// CR 400.7 — "a black Zombie in addition to its other types" (Grave
/// Betrayal) is an effect on the returned permanent: once it dies again, the
/// card in the graveyard is a new object without it.
#[test]
fn cr_400_7_grave_betrayals_zombie_ends_with_the_permanent() {
    use crabomination::card::CreatureType;
    use crabomination::effect::{Effect, Selector};
    let mut g = main_phase();
    let bear = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let mut ctx = crabomination::game::effects::EffectContext::for_spell(0, Some(Target::Permanent(bear)), 0, 0);
    ctx.targets = vec![Target::Permanent(bear)];
    g.resolve_effect(&Effect::GraveBetrayalReanimate, &ctx).expect("reanimate");
    let back = g.battlefield_find(bear).expect("returned under Grave Betrayal's controller");
    assert!(back.definition.subtypes.creature_types.contains(&CreatureType::Zombie));
    let mut evs = g
        .resolve_effect(&Effect::Destroy { what: Selector::ExactObjects(vec![bear]) }, &ctx)
        .expect("destroy");
    evs.extend(g.check_state_based_actions());
    g.dispatch_triggers_for_events(&evs);
    let card = g.players[1].graveyard.iter().find(|c| c.id == bear).expect("in its owner's graveyard");
    assert!(!card.definition.subtypes.creature_types.contains(&CreatureType::Zombie));
}

/// CR 118.3 / 608.2c — "you may discard a card. If you do, draw a card": with
/// nothing in hand the discard can't be paid, so it isn't offered and no card
/// is drawn; with a card it is.
#[test]
fn cr_118_3_an_unpayable_may_cost_gives_no_payoff() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::effect::{Effect, Selector, Value};
    let loot = Effect::MayDo {
        description: "Discard a card to draw a card?".into(),
        body: Box::new(Effect::Seq(vec![
            Effect::Discard { who: Selector::You, amount: Value::ONE, random: false },
            Effect::Draw { who: Selector::You, amount: Value::ONE },
        ])),
    };
    let mut g = main_phase();
    g.add_card_to_library(0, catalog::forest());
    g.players[0].hand.clear();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let ctx = crabomination::game::effects::EffectContext::for_ability(crabomination::card::CardId(0), 0, None);
    g.resolve_effect(&loot, &ctx).expect("resolves");
    assert_eq!(g.players[0].hand.len(), 0, "no discard, no draw");
    g.add_card_to_hand(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.resolve_effect(&loot, &ctx).expect("resolves");
    assert_eq!(g.players[0].hand.len(), 1, "discarded the Bears, drew the Forest");
    assert_eq!(g.players[0].graveyard.len(), 1);
}

/// CR 118.3 — the same for "you may exile a card from your hand" and "put a
/// card from your hand on the bottom": an empty hand pays neither, so the
/// draw never comes (Forsaken City, The Wrath of Khan, Manhole Missile).
#[test]
fn cr_118_3_a_may_cost_from_an_empty_hand_gives_no_payoff() {
    use crabomination::card::SelectionRequirement as R;
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::effect::{Effect, Selector, Value};
    let costs = [
        Effect::ExileChosenFromHand { from: Selector::You, count: Value::ONE, filter: R::Any, link_to_source: false, face_down: false },
        Effect::PutCardsFromHandOnBottom { who: Selector::You, count: Value::ONE },
    ];
    for cost in costs {
        let may = Effect::MayDo {
            description: "Pay from hand to draw?".into(),
            body: Box::new(Effect::Seq(vec![cost, Effect::Draw { who: Selector::You, amount: Value::ONE }])),
        };
        let mut g = main_phase();
        g.add_card_to_library(0, catalog::forest());
        g.players[0].hand.clear();
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
        let ctx = crabomination::game::effects::EffectContext::for_ability(crabomination::card::CardId(0), 0, None);
        g.resolve_effect(&may, &ctx).expect("resolves");
        assert_eq!(g.players[0].hand.len(), 0, "nothing paid, nothing drawn");
    }
}

/// CR 118.3 / 701.68b / 701.26a — "you may sacrifice another creature",
/// "you may blight 1" and "you may tap it" each need something to pay with:
/// no other creature, no creature at all, or an already-tapped source, and the
/// draw never comes; with it, it does.
#[test]
fn cr_118_3_sacrifice_blight_and_tap_costs_need_a_payer() {
    use crabomination::card::SelectionRequirement as R;
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::effect::{Effect, PlayerRef, Selector, Value};
    let costs = [
        Effect::SacrificeAndRemember { who: PlayerRef::You, filter: R::Creature.and(R::OtherThanSource) },
        Effect::Blight { n: Value::ONE },
        Effect::Tap { what: Selector::This },
    ];
    for (i, cost) in costs.into_iter().enumerate() {
        let may = Effect::MayDo {
            description: "Pay to draw?".into(),
            body: Box::new(Effect::Seq(vec![cost, Effect::Draw { who: Selector::You, amount: Value::ONE }])),
        };
        for payable in [false, true] {
            let mut g = main_phase();
            g.add_card_to_library(0, catalog::forest());
            g.players[0].hand.clear();
            // The source: a noncreature permanent, tapped unless the tap is payable.
            let src = g.add_card_to_battlefield(0, catalog::sol_ring());
            g.battlefield_find_mut(src).unwrap().tapped = !(payable && i == 2);
            if payable && i < 2 {
                g.add_card_to_battlefield(0, catalog::serra_angel());
            }
            g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
            let ctx = crabomination::game::effects::EffectContext::for_ability(src, 0, None);
            g.resolve_effect(&may, &ctx).expect("resolves");
            assert_eq!(g.players[0].hand.len(), usize::from(payable), "cost {i}, payable {payable}");
        }
    }
}

/// CR 118.3 — the same for "you may remove a counter from this. If you do":
/// with no counter on the source nothing is drawn; with one it is.
#[test]
fn cr_118_3_a_may_counter_cost_needs_the_counter() {
    use crabomination::card::CounterType;
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::effect::{Effect, Selector, Value};
    let body = Effect::MayDo {
        description: "Remove an oil counter to draw?".into(),
        body: Box::new(Effect::Seq(vec![
            Effect::RemoveCounter { what: Selector::This, kind: CounterType::Oil, amount: Value::ONE },
            Effect::Draw { who: Selector::You, amount: Value::ONE },
        ])),
    };
    let mut g = main_phase();
    g.players[0].hand.clear();
    g.add_card_to_library(0, catalog::forest());
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let ctx = crabomination::game::effects::EffectContext::for_ability(src, 0, None);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.resolve_effect(&body, &ctx).expect("resolves");
    assert_eq!(g.players[0].hand.len(), 0, "no counter to remove, no draw");
    g.battlefield_find_mut(src).unwrap().add_counters(CounterType::Oil, 1);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.resolve_effect(&body, &ctx).expect("resolves");
    assert_eq!(g.players[0].hand.len(), 1);
}

/// CR 400.7 — a blinked creature is a new object: an until-end-of-turn pump
/// on the old one doesn't follow it back (Giant Growth, then Ephemerate).
#[test]
fn cr_400_7_a_pump_does_not_follow_a_blink() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let gg = g.add_card_to_hand(0, catalog::giant_growth());
    let eph = g.add_card_to_hand(0, catalog::ephemerate());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    for id in [gg, eph] {
        g.perform_action(GameAction::CastSpell {
            card_id: id, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
        })
        .expect("cast");
        drain_stack(&mut g);
    }
    let back = g
        .battlefield
        .iter()
        .find(|c| c.definition.name == "Grizzly Bears")
        .expect("returned")
        .id;
    let cp = g.computed_permanent(back).unwrap();
    assert_eq!((cp.power, cp.toughness), (2, 2));
}

/// CR 118.3 — "you may pay {1} and sacrifice a creature. If you do": with no
/// creature the combined cost can't be paid, so nothing is asked, no mana
/// is spent and the payoff doesn't happen.
#[test]
fn cr_118_3_a_combined_may_pay_cost_needs_every_part() {
    use crabomination::card::SelectionRequirement;
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::effect::{Effect, Selector, Value};
    let pay = Effect::MayPay {
        description: "Pay {1} and sacrifice a creature to draw?".into(),
        mana_cost: crabomination::mana::cost(&[crabomination::mana::generic(1)]),
        body: Box::new(Effect::Seq(vec![
            Effect::Sacrifice { who: Selector::You, count: Value::ONE, filter: SelectionRequirement::Creature },
            Effect::Draw { who: Selector::You, amount: Value::ONE },
        ])),
        else_: None,
    };
    let mut g = main_phase();
    g.players[0].hand.clear();
    g.add_card_to_library(0, catalog::forest());
    g.players[0].mana_pool.add_colorless(1);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let ctx = crabomination::game::effects::EffectContext::for_ability(crabomination::card::CardId(0), 0, None);
    g.resolve_effect(&pay, &ctx).expect("resolves");
    assert_eq!(g.players[0].hand.len(), 0, "no creature to sacrifice, no draw");
    assert_eq!(g.players[0].mana_pool.total(), 1, "and no mana spent");
}

/// CR 118.3 — "you may exile two cards from your graveyard. If you do":
/// with one card there the cost can't be paid, so it stays and Aegis
/// Sculptor doesn't grow.
#[test]
fn cr_118_3_an_exile_from_graveyard_cost_needs_every_card() {
    let mut g = main_phase();
    let src = g.add_card_to_battlefield(0, catalog::aegis_sculptor());
    let body = g.battlefield_find(src).unwrap().definition.triggered_abilities[0].effect.clone();
    g.add_card_to_graveyard(0, catalog::island());
    let ctx = crabomination::game::effects::EffectContext::for_ability(src, 0, None);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.resolve_effect(&body, &ctx).expect("resolves");
    assert_eq!(g.players[0].graveyard.len(), 1, "the lone card stays");
    assert_eq!(g.computed_permanent(src).unwrap().power, 2, "and no counter");
}

/// CR 400.7 — "when another creature dies, you may exile it. If you do":
/// the card shuffled back into its library is a new object, so it stays
/// there and Brenard, Ginger Sculptor makes no copy.
#[test]
fn cr_400_7_a_may_exile_of_a_card_gone_to_a_hidden_zone_is_not_offered() {
    use crabomination::game::effects::{EffectContext, EntityRef};
    let mut g = main_phase();
    let src = g.add_card_to_battlefield(0, catalog::brenard_ginger_sculptor());
    let body = g.battlefield_find(src).unwrap().definition.triggered_abilities[0].effect.clone();
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    let mut ctx = EffectContext::for_ability(src, 0, None);
    ctx.trigger_source = Some(EntityRef::Card(bear));
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.resolve_effect(&body, &ctx).expect("resolves");
    assert!(g.players[0].library.iter().any(|c| c.id == bear), "still in the library");
    assert!(!g.battlefield.iter().any(|c| c.is_token), "no copy");
}

/// CR 707.2 / 614.1c — "enter as a copy" is a replacement on every battlefield
/// entry, not only a cast: a reanimated Clone becomes a copy of a creature on
/// the battlefield instead of entering as a 0/0 that dies to SBA.
#[test]
fn cr_707_2_a_reanimated_clone_enters_as_a_copy() {
    let mut g = main_phase();
    g.add_card_to_battlefield(1, catalog::serra_angel());
    let clone = g.add_card_to_graveyard(0, catalog::clone_card());
    let reanimate = g.add_card_to_hand(0, catalog::reanimate());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: reanimate,
        target: Some(Target::Permanent(clone)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    let c = g.battlefield_find(clone).expect("the Clone survived as a copy");
    assert_eq!(c.definition.name, "Serra Angel");
    assert_eq!(c.controller, 0);
}

/// CR 611.2c — Rootwater Matriarch steals "for as long as that creature is
/// enchanted": control returns once its last Aura is gone. The steal had been
/// permanent.
#[test]
fn cr_611_2c_rootwater_matriarch_steal_ends_with_the_aura() {
    let mut g = main_phase();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let aura = g.add_card_to_battlefield(1, catalog::pacifism());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    let matriarch = g.add_card_to_battlefield(0, catalog::rootwater_matriarch());
    g.clear_sickness(matriarch);
    activate(&mut g, matriarch, 0, Some(Target::Permanent(bear)));
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0, "stolen while enchanted");
    g.check_state_based_actions();
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0, "still enchanted, still stolen");
    // The Aura falls off: the steal ends.
    g.battlefield_find_mut(aura).unwrap().attached_to = None;
    g.check_state_based_actions();
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1, "returned once unenchanted");
}

/// CR 603.7c / 701.21a — Braids, Arisen Nightmare against a prompting
/// opponent: each opponent's "sacrifice one that shares a type" is theirs to
/// answer, and a seat that sacrifices is spared the 2 life while one that
/// can't loses it (and Braids' controller draws). Pods found the opponent's
/// yes left unconsumed in the answer log.
#[test]
fn cr_603_7c_braids_asks_a_prompting_opponent_and_honours_the_answer() {
    use crabomination::decision::Decision;
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.step = TurnStep::End;
    g.players[0].wants_ui = true;
    g.players[1].wants_ui = true;
    g.add_card_to_battlefield(0, catalog::braids_arisen_nightmare());
    // A token: it ceases to exist (CR 111.7) while the resolution waits on
    // seat 1, and the "shares a card type" read must survive that.
    let mine = g.add_card_to_battlefield(0, catalog::sol_ring());
    g.battlefield_find_mut(mine).unwrap().is_token = true;
    let theirs = g.add_card_to_battlefield(1, catalog::sol_ring());
    g.add_card_to_library(0, catalog::island());
    let (hand, life1, life2) = (g.players[0].hand.len(), g.players[1].life, g.players[2].life);
    g.fire_step_triggers(TurnStep::End);
    let mut asked_seat_one = false;
    for _ in 0..40 {
        let Some(p) = g.pending_decision.as_ref() else {
            if g.stack.is_empty() {
                break;
            }
            g.perform_action(GameAction::PassPriority).expect("pass");
            continue;
        };
        let answer = match &p.decision {
            Decision::ChooseMode { .. } => DecisionAnswer::Mode(0),
            Decision::OptionalTrigger { .. } => {
                asked_seat_one = true;
                DecisionAnswer::Bool(true)
            }
            Decision::ChooseCards { candidates, .. } => DecisionAnswer::Cards(vec![candidates[0].0]),
            Decision::ChooseTarget { .. } => {
                DecisionAnswer::Target(Target::Permanent(mine))
            }
            other => panic!("unexpected ask {other:?}"),
        };
        g.perform_action(GameAction::SubmitDecision(answer)).expect("answer");
    }
    assert!(g.pending_decision.is_none(), "every ask answered");
    assert!(asked_seat_one, "the opponent with an artifact is asked");
    assert!(g.battlefield_find(mine).is_none(), "Braids' controller sacrificed the Sol Ring");
    assert!(g.battlefield_find(theirs).is_none(), "seat 1 sacrificed theirs");
    assert_eq!(g.players[1].life, life1, "and is spared the 2 life");
    assert_eq!(g.players[2].life, life2 - 2, "seat 2 had nothing to sacrifice");
    assert_eq!(g.players[0].hand.len(), hand + 1, "one draw, for seat 2");
}

/// CR 608.2h — "you gain life equal to the greatest power among creatures
/// sacrificed this way" survives a resolution parked on an opponent's pick:
/// the dispatch that runs while it waits clears the death snapshots.
#[test]
fn cr_608_2h_shadowgrange_reads_the_sacrifice_after_a_parked_pick() {
    use crabomination::decision::Decision;
    let mut g = multi_player_game(3);
    g.active_player_idx = 0;
    g.players[1].wants_ui = true;
    // Two 3/3s tie for greatest power, so seat 1 is asked which goes.
    let a = g.add_card_to_battlefield(1, catalog::hill_giant());
    g.add_card_to_battlefield(1, catalog::hill_giant());
    g.battlefield_find_mut(a).unwrap().is_token = true;
    let life = g.players[0].life;
    let fiend = g.add_card_to_battlefield(0, catalog::shadowgrange_archfiend());
    g.fire_self_etb_triggers(fiend, 0);
    for _ in 0..40 {
        let Some(p) = g.pending_decision.as_ref() else {
            if g.stack.is_empty() {
                break;
            }
            g.perform_action(GameAction::PassPriority).expect("pass");
            continue;
        };
        let answer = match &p.decision {
            Decision::ChooseCards { candidates, .. } => DecisionAnswer::Cards(vec![candidates[0].0]),
            Decision::ChooseTarget { .. } => DecisionAnswer::Target(Target::Permanent(a)),
            other => panic!("unexpected ask {other:?}"),
        };
        g.perform_action(GameAction::SubmitDecision(answer)).expect("answer");
    }
    assert!(g.battlefield_find(a).is_none(), "the token Giant went");
    assert_eq!(g.players[0].life, life + 3, "gained the sacrificed Giant's power");
}

/// CR 614.10 — "Skipping a step … the turn-based actions of that step don't
/// happen", but the turn still begins. Under Stasis nothing untaps, yet the
/// land drop resets (CR 305.2), summoning sickness lifts (CR 302.6 — it is
/// about control since the turn began), and "until your next turn" effects
/// end (CR 611.2b; Teferi's Protection's life lock). All of that lived inside
/// the untapping, so a skipped untap step left the player unable to play a
/// land or attack, and their life locked, for the rest of the game.
#[test]
fn cr_614_10_a_skipped_untap_step_still_begins_the_turn() {
    let mut g = two_player_game();
    for seat in 0..2 {
        for _ in 0..10 {
            g.add_card_to_library(seat, catalog::island());
        }
    }
    g.add_card_to_battlefield(1, catalog::stasis());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().summoning_sick = true;
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    g.players[0].lands_played_this_turn = 1;
    g.players[0].life_locked_until_next_turn = true;
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.step = TurnStep::End;
    for _ in 0..20 {
        if g.active_player_idx == 0 && g.step != TurnStep::Untap {
            break;
        }
        let _ = g.advance_step(Vec::new());
    }
    assert_eq!(g.active_player_idx, 0, "seat 0's turn began");
    let b = g.battlefield_find(bear).unwrap();
    assert!(b.tapped, "Stasis: nothing untaps");
    assert!(!b.summoning_sick, "but control since the turn began is control since the turn began");
    assert_eq!(g.players[0].lands_played_this_turn, 0, "a fresh land drop");
    assert!(!g.players[0].life_locked_until_next_turn, "and 'until your next turn' is over");
}

/// CR 608.2c — one resolution's "this way" and "the token" references span
/// the whole resolution. An arm that resolved a sub-effect as a fresh nested
/// resolution (`GrantCantAttackYou`, the Bird/Saproling mints, Kami of the
/// Crescent Moon's draw, …) reset the outer resolution's scratch on the way
/// in: here the token the first step created was forgotten by the third.
#[test]
fn cr_608_2c_a_nested_step_keeps_the_resolutions_token() {
    use crabomination::effect::{Duration, Effect, PlayerRef, Selector, Value};
    use crabomination::game::effects::EffectContext;
    let mut g = two_player_game();
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let body = Effect::Seq(vec![
        Effect::CreateToken {
            who: PlayerRef::You,
            count: Value::ONE,
            definition: std::sync::Arc::new(crabomination_base::tokens::phyrexian_mite_token()),
        },
        Effect::GrantCantAttackYou { what: Selector::LastCreatedToken, duration: Duration::EndOfTurn },
        Effect::PumpPT {
            what: Selector::LastCreatedToken,
            power: Value::Const(2),
            toughness: Value::Const(0),
            duration: Duration::EndOfTurn,
        },
    ]);
    g.resolve_effect(&body, &EffectContext::for_ability(src, 0, None)).expect("resolve");
    let mite = g.battlefield.iter().find(|c| c.is_token).map(|c| c.id).expect("the token");
    assert_eq!(g.computed_permanent(mite).unwrap().power, 3, "the third step still names the token");
}

/// A 1/1 with "whenever another creature `kind`s, you gain 1 life. This
/// ability triggers only once each turn."
fn once_each_turn_watcher(kind: crabomination::effect::EventKind) -> CardDefinition {
    use crabomination::card::{CardType, TriggeredAbility};
    use crabomination::effect::{Effect, EventScope, EventSpec, Selector, Value};
    CardDefinition {
        name: "Once Watcher",
        card_types: vec![CardType::Creature],
        power: 1,
        toughness: 1,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(kind, EventScope::AnotherOfYours).once_per_turn(),
            effect: Effect::GainLife { who: Selector::You, amount: Value::Const(1) },
        }],
        ..Default::default()
    }
}

fn cast_martial_coup(g: &mut GameState) {
    let coup = g.add_card_to_hand(0, catalog::martial_coup());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(GameAction::CastSpell { card_id: coup, target: None, additional_targets: vec![], mode: None, x_value: Some(5) })
        .expect("cast Martial Coup for X=5");
    drain_stack(g);
}

/// CR 603.2 / 603.3d — a once-each-turn listener the resolution removed saw the
/// entries before it left, and fires once for them (it fired never: the
/// departed pass skipped once-each-turn listeners).
#[test]
fn cr_603_3d_a_departed_once_each_turn_listener_fires_once() {
    let mut g = main_phase();
    g.add_card_to_battlefield(0, once_each_turn_watcher(crabomination::effect::EventKind::EntersBattlefield));
    cast_martial_coup(&mut g);
    assert_eq!(g.players[0].life, 21, "one fire for the five Soldiers");
}

/// CR 603.3d — and not at all once the turn's fire is spent.
#[test]
fn cr_603_3d_a_departed_once_each_turn_listener_respects_the_spent_fire() {
    let mut g = main_phase();
    let w = g.add_card_to_battlefield(0, once_each_turn_watcher(crabomination::effect::EventKind::EntersBattlefield));
    g.triggered_once_per_turn_used.insert((w, 0));
    cast_martial_coup(&mut g);
    assert_eq!(g.players[0].life, 20);
}

/// CR 400.7 / 603.3d — a once-each-turn listener blinked after its fire is a new
/// object with its own budget: the next entry this turn fires it again. Bug fix
/// (ninety-second run): the spent mark was keyed on the card until cleanup.
#[test]
fn cr_400_7_a_blinked_once_each_turn_listener_fires_again() {
    let mut g = main_phase();
    let w = g.add_card_to_battlefield(0, once_each_turn_watcher(crabomination::effect::EventKind::EntersBattlefield));
    g.triggered_once_per_turn_used.insert((w, 0));
    let shift = g.add_card_to_hand(0, catalog::cloudshift());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell { card_id: shift, target: Some(Target::Permanent(w)), additional_targets: vec![], mode: None, x_value: None })
        .expect("Cloudshift");
    drain_stack(&mut g);
    let life = g.players[0].life;
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast the bear");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 1, "the new object's first fire this turn");
}

/// CR 603.10a / 603.3d — creatures that die together see each other die, but a
/// once-each-turn death listener whose fire is spent stays quiet (the look-back
/// pass ignored the turn's budget).
#[test]
fn cr_603_3d_a_simultaneous_death_observer_respects_the_spent_fire() {
    let mut g = main_phase();
    let w = g.add_card_to_battlefield(0, once_each_turn_watcher(crabomination::effect::EventKind::CreatureDied));
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.triggered_once_per_turn_used.insert((w, 0));
    let wrath = g.add_card_to_hand(0, catalog::wrath_of_god());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell { card_id: wrath, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast Wrath");
    drain_stack(&mut g);
    assert!(g.battlefield.is_empty());
    assert_eq!(g.players[0].life, 20);
}
