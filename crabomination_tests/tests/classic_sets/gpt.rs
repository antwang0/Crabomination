//! CR 702.55 — Haunt. Functionality tests for the Guildpact haunt cards in
//! `catalog::sets::gpt`.

use crabomination::card::Keyword;
use crabomination::catalog;
use crabomination::game::types::Target;
use crabomination::game::*;
use crabomination::mana::Color;

fn resolve_spell(g: &mut GameState, def: crabomination::card::CardDefinition, targets: Vec<Target>) {
    let mut ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    ctx.targets = targets;
    let events = g.resolve_effect(&def.effect, &ctx).unwrap();
    g.dispatch_triggers_for_events(&events);
    drain_stack(g);
}

fn advance_to(g: &mut GameState, step: TurnStep) {
    while g.step != step {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
}

/// A haunt creature is exiled (not graveyard'd) when it dies, then its haunt
/// body fires when the haunted creature dies. (Blind Hunter; this test used
/// Shrieking Grotesque, whose haunt was invented — it prints none.)
#[test]
fn blind_hunter_haunts_then_drains_on_death() {
    let mut g = two_player_game();
    g.players[0].hostile_player_targets = true;
    let hunter = g.add_card_to_battlefield(0, catalog::blind_hunter());
    let foe = g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4, survives

    g.battlefield_find_mut(hunter).unwrap().damage = 2; // lethal vs 2/2
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == hunter), "exiled haunting");
    assert!(!g.players[0].graveyard.iter().any(|c| c.id == hunter), "not in graveyard");
    let life = g.players[1].life;

    g.battlefield_find_mut(foe).unwrap().damage = 4;
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 2, "haunt payoff: drained 2");
}

/// Mourning Thrull — "whenever this creature deals damage, you gain that
/// much life". It shipped with an invented ETB and an invented haunt trigger
/// (`scripts/audit_invented_trigger.py`); the print has neither, and the
/// lifegain scales with the damage rather than being a flat 2.
#[test]
fn mourning_thrull_gains_life_equal_to_the_damage_it_deals() {
    let mut g = two_player_game();
    let thrull = g.add_card_to_battlefield(0, catalog::mourning_thrull());
    g.clear_sickness(thrull);
    // A +1/+1 counter makes the gain 2 rather than 1, so the assert reads the
    // *damage* rather than the body's printed power.
    g.battlefield_find_mut(thrull)
        .unwrap()
        .add_counters(crabomination::card::CounterType::PlusOnePlusOne, 1);
    let life = g.players[0].life;
    let hand = g.players[0].hand.len();
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: thrull, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::CombatDamage);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life + 2, "gained life equal to the damage dealt");
    assert_eq!(g.players[0].hand.len(), hand, "no card is drawn — that was invented");
}

/// A haunt spell resolves its main effect, is exiled haunting a creature (not
/// graveyard'd), then fires its haunt body when that creature dies. (Cry of
/// Contrition; this test used Douse in Gloom, whose haunt was invented.)
#[test]
fn cry_of_contrition_sorcery_haunts() {
    let mut g = two_player_game();
    g.players[0].hostile_player_targets = true;
    let foe = g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4
    for _ in 0..2 {
        g.add_card_to_hand(1, catalog::grizzly_bears());
    }
    let cry = g.add_card_to_hand(0, catalog::cry_of_contrition());
    g.players[0].mana_pool.add(Color::Black, 1);
    cast_at(&mut g, cry, Target::Player(1));
    assert_eq!(g.players[1].hand.len(), 1, "discarded one");
    assert!(g.exile.iter().any(|c| c.id == cry), "spell exiled haunting");
    assert!(!g.players[0].graveyard.iter().any(|c| c.id == cry), "not graveyard'd");

    g.battlefield_find_mut(foe).unwrap().damage = 4;
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), 0, "haunt payoff: discarded the second");
}

/// Castigate exiles a nonland card from the opponent's hand (it shipped with
/// an invented haunt that repeated it).
#[test]
fn castigate_exiles_a_nonland_card() {
    let mut g = two_player_game();
    let foe = g.add_card_to_battlefield(1, catalog::serra_angel());
    g.add_card_to_hand(1, catalog::grizzly_bears());
    g.add_card_to_hand(1, catalog::grizzly_bears());
    let cast_id = g.add_card_to_hand(0, catalog::castigate());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);

    cast_at(&mut g, cast_id, Target::Player(1));
    assert_eq!(g.players[1].hand.len(), 1, "cast exiled one nonland");
    assert!(!g.exile.iter().any(|c| c.id == cast_id), "no haunt: Castigate isn't exiled");
    let _ = foe;
}

/// Absolver Thrull's enters-or-haunt trigger destroys an enchantment.
///
/// The enchantment is a *global* one on purpose: an unattached Aura is put
/// into its owner's graveyard by SBA (CR 704.5m), so a `pacifism()` here made
/// this assert pass whether or not the trigger fired at all.
#[test]
fn absolver_thrull_etb_destroys_enchantment() {
    let mut g = two_player_game();
    let ench = g.add_card_to_battlefield(1, catalog::heat_of_battle());
    g.move_card_to_battlefield_for_test(0, catalog::absolver_thrull());
    drain_stack(&mut g);
    assert!(g.battlefield_find(ench).is_none(), "ETB destroyed the enchantment");
}

/// CR 702.55 — the *haunt half*. The delayed `WhenHauntedCreatureDies` trigger
/// registers with `target: None` (there is nothing to capture at registration),
/// so a targeting body had no slot bound and destroyed nothing; the fire site
/// auto-targets now (CR 603.7c — a delayed triggered ability chooses targets as
/// it goes on the stack). The ETB test above passes either way, because that
/// half is a bare `Destroy { TargetFiltered }` the trigger push targets
/// normally.
#[test]
fn absolver_thrull_haunt_half_destroys_an_enchantment_too() {
    let mut g = two_player_game();
    let thrull = g.add_card_to_battlefield(0, catalog::absolver_thrull());
    let host = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    // Clear the ETB half's victim before arming the haunt half.
    drain_stack(&mut g);
    let ench = g.add_card_to_battlefield(1, catalog::heat_of_battle());
    // The Thrull dies and haunts the only other creature.
    g.battlefield_find_mut(thrull).unwrap().damage = 4;
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == thrull), "exiled haunting");
    assert!(g.battlefield_find(ench).is_some(), "haunting is not the payoff");
    // The haunted creature dies: "destroy target enchantment".
    g.battlefield_find_mut(host).unwrap().damage = 4;
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.battlefield_find(ench).is_none(), "the haunt half found its target");
}

// ── GPT gap cards (non-haunt + haunt reanimator) ─────────────────────────────

/// Crystal Seer's activated ability bounces itself back to hand.
#[test]
fn crystal_seer_returns_itself() {
    let mut g = two_player_game();
    let seer = g.add_card_to_battlefield(0, catalog::crystal_seer());
    g.players[0].mana_pool.add_colorless(4);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: seer, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("bounce");
    drain_stack(&mut g);
    assert!(g.battlefield_find(seer).is_none(), "left the battlefield");
    assert!(g.players[0].hand.iter().any(|c| c.id == seer), "returned to hand");
}

/// Izzet Chronarch's ETB returns an instant/sorcery from the graveyard.
#[test]
fn izzet_chronarch_recurs_instant() {
    let mut g = two_player_game();
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_helix());
    g.move_card_to_battlefield_for_test(0, catalog::izzet_chronarch());
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == bolt), "instant returned to hand");
}

/// Drowned Rusalka loots (discard then draw) by sacrificing a creature.
#[test]
fn drowned_rusalka_loots_on_sacrifice() {
    let mut g = two_player_game();
    let rusalka = g.add_card_to_battlefield(0, catalog::drowned_rusalka());
    let fodder = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_hand(0, catalog::grizzly_bears()); // the card to discard
    g.add_card_to_library(0, catalog::forest()); // the card to draw
    g.players[0].mana_pool.add(Color::Blue, 1);
    let hand0 = g.players[0].hand.len();
    g.perform_action(GameAction::ActivateAbility {
        card_id: rusalka, ability_index: 0, target: None,
        additional_targets: vec![Target::Permanent(fodder)], x_value: None, mode: None,
    }).expect("loot");
    drain_stack(&mut g);
    assert!(g.battlefield_find(fodder).is_none(), "creature sacrificed as a cost");
    assert_eq!(g.players[0].hand.len(), hand0, "discarded one, drew one (net zero)");
}

/// Crash Landing strips flying and deals damage equal to Forests controlled.
#[test]
fn crash_landing_grounds_and_burns_by_forests() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::forest());
    g.add_card_to_battlefield(0, catalog::forest());
    let flyer = g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4 flyer
    resolve_spell(&mut g, catalog::crash_landing(), vec![Target::Permanent(flyer)]);
    let s = g.battlefield_find(flyer).unwrap();
    assert_eq!(s.damage, 2, "2 damage = number of Forests");
    assert!(!g.compute_battlefield().iter().find(|c| c.id == flyer).unwrap()
        .keywords().contains(&Keyword::Flying), "lost flying this turn");
}

/// Hissing Miasma drains the attacking player when a creature attacks you.
#[test]
fn hissing_miasma_pings_the_attacker() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::hissing_miasma());
    g.active_player_idx = 1;
    let attacker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(attacker);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    let life1 = g.players[1].life;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(0),
    }])).expect("attack");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life1 - 1, "attacking player lost 1 life");
}

/// Agent of Masks drains each opponent on your upkeep.
#[test]
fn agent_of_masks_upkeep_drain() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::agent_of_masks());
    let (l0, l1) = (g.players[0].life, g.players[1].life);
    g.active_player_idx = 0;
    g.step = TurnStep::Untap;
    advance_to(&mut g, TurnStep::Upkeep);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, l1 - 1, "opponent lost 1");
    assert_eq!(g.players[0].life, l0 + 1, "you gained that much");
}

/// Exhumer Thrull's ETB reanimates a creature card to hand.
#[test]
fn exhumer_thrull_recurs_creature() {
    let mut g = two_player_game();
    let bear = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.move_card_to_battlefield_for_test(0, catalog::exhumer_thrull());
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == bear), "creature returned to hand");
}

/// Benediction of Moons gains 1 life per player (2 in a 2-player game).
#[test]
fn benediction_of_moons_gains_per_player() {
    let mut g = two_player_game();
    let life0 = g.players[0].life;
    resolve_spell(&mut g, catalog::benediction_of_moons(), vec![]);
    assert_eq!(g.players[0].life, life0 + 2, "1 life for each of the 2 players");
}

/// Burning-Tree Shaman pings a player who activates a non-mana ability.
#[test]
fn burning_tree_shaman_pings_ability_activator() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::burning_tree_shaman());
    // Player 1 activates Crystal Seer's {4}{U} self-bounce (a non-mana ability).
    let seer = g.add_card_to_battlefield(1, catalog::crystal_seer());
    g.players[1].mana_pool.add_colorless(4);
    g.players[1].mana_pool.add(Color::Blue, 1);
    g.priority.player_with_priority = 1;
    let life1 = g.players[1].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: seer, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life1 - 1, "activator took 1 damage");
}

/// Burning-Tree Bloodscale enters with a +1/+1 counter (bloodthirst 1) when an
/// opponent was dealt damage this turn.
#[test]
fn burning_tree_bloodscale_bloodthirst() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    g.players[1].life -= 1; // stand in for "an opponent was dealt damage"
    let mut evs = Vec::new();
    g.deal_damage_to_from(
        crabomination::game::effects::EntityRef::Player(1), 1, None, &mut evs);
    let scale = g.move_card_to_battlefield_for_test(0, catalog::burning_tree_bloodscale());
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(scale).unwrap().counter_count(CounterType::PlusOnePlusOne), 1,
        "entered with a bloodthirst counter");
}

/// Culling Sun destroys creatures with mana value 3 or less and spares bigger ones.
#[test]
fn culling_sun_sweeps_cheap_creatures() {
    let mut g = two_player_game();
    let small = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // MV 2
    let big = g.add_card_to_battlefield(1, catalog::serra_angel()); // MV 5
    resolve_spell(&mut g, catalog::culling_sun(), vec![]);
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    assert!(g.battlefield_find(small).is_none(), "MV 2 destroyed");
    assert!(g.battlefield_find(big).is_some(), "MV 5 spared");
}

/// Ghostway blinks your creatures, returning them at the next end step.
#[test]
fn ghostway_blinks_your_creatures() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    resolve_spell(&mut g, catalog::ghostway(), vec![]);
    assert!(g.battlefield_find(bear).is_none(), "exiled by Ghostway");
    // Advance to the end step → the delayed trigger returns them.
    g.active_player_idx = 0;
    g.step = TurnStep::PostCombatMain;
    advance_to(&mut g, TurnStep::End);
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Grizzly Bears"),
        "returned at the next end step");
}

/// Leyline of Lifeforce makes creature spells uncounterable — a Counterspell
/// resolves with no effect and the creature spell survives on the stack.
#[test]
fn leyline_of_lifeforce_protects_creature_spells() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::leyline_of_lifeforce());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast bear");
    // Try to counter it.
    let mut ctx = crabomination::game::effects::EffectContext::for_spell(1, None, 0, 0);
    ctx.targets = vec![Target::Permanent(bear)];
    let counter = crabomination::effect::Effect::CounterSpell {
        what: crabomination::effect::Selector::Target(0),
    };
    g.resolve_effect(&counter, &ctx).unwrap();
    assert!(g.stack.iter().any(|si| matches!(si,
        crabomination::game::StackItem::Spell { card, .. } if card.id == bear)),
        "creature spell survived the counter");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some(), "and resolved onto the battlefield");
}

// ── GPT gap wave 2 (gaps2.rs) ────────────────────────────────────────────────

use crabomination::card::CounterType;

/// Fencer's Magemark anthems your enchanted creatures with +1/+1 and first
/// strike.
#[test]
fn fencers_magemark_pumps_and_grants_first_strike() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    let mark = g.add_card_to_battlefield(0, catalog::fencers_magemark());
    g.battlefield_find_mut(mark).unwrap().attached_to = Some(bear);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 3), "+1/+1 anthem");
    assert!(cp.keywords().contains(&Keyword::FirstStrike), "granted first strike");
}

/// Guardian's Magemark has flash and anthems enchanted creatures +1/+1.
#[test]
fn guardians_magemark_has_flash_and_pumps() {
    assert!(catalog::guardians_magemark().keywords.contains(&Keyword::Flash));
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let mark = g.add_card_to_battlefield(0, catalog::guardians_magemark());
    g.battlefield_find_mut(mark).unwrap().attached_to = Some(bear);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 3), "+1/+1 anthem");
}

/// Skyrider Trainee flies only while enchanted.
#[test]
fn skyrider_trainee_flies_only_while_enchanted() {
    let mut g = two_player_game();
    let sky = g.add_card_to_battlefield(0, catalog::skyrider_trainee());
    assert!(!g.computed_permanent(sky).unwrap().keywords().contains(&Keyword::Flying),
        "no flying while unenchanted");
    let aura = g.add_card_to_battlefield(0, catalog::guardians_magemark());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(sky);
    assert!(g.computed_permanent(sky).unwrap().keywords().contains(&Keyword::Flying),
        "gains flying while enchanted");
}

/// Lionheart Maverick's activated ability pumps it +1/+2.
#[test]
fn lionheart_maverick_pumps_itself() {
    let mut g = two_player_game();
    let lion = g.add_card_to_battlefield(0, catalog::lionheart_maverick()); // 1/1
    g.players[0].mana_pool.add_colorless(4);
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: lion, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("pump");
    drain_stack(&mut g);
    let cp = g.computed_permanent(lion).unwrap();
    assert_eq!((cp.power, cp.toughness), (2, 3), "+1/+2 until end of turn");
    assert!(cp.keywords().contains(&Keyword::Vigilance));
}

/// Order of the Stars chooses a color as it enters and has defender.
#[test]
fn order_of_the_stars_picks_a_color() {
    let mut g = two_player_game();
    let order = g.move_card_to_battlefield_for_test(0, catalog::order_of_the_stars());
    drain_stack(&mut g);
    assert!(g.battlefield_find(order).unwrap().chosen_color.is_some(), "chose a color on entry");
    assert!(catalog::order_of_the_stars().keywords.contains(&Keyword::Defender));
}

/// Ogre Savant bounces a creature only when {U} was spent to cast it.
#[test]
fn ogre_savant_bounces_when_blue_spent() {
    use crabomination::game::effects::EffectContext;
    let mut g = two_player_game();
    let ogre = g.add_card_to_battlefield(0, catalog::ogre_savant());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let def = catalog::ogre_savant();
    // No blue spent → no bounce.
    let mut ctx = EffectContext::for_spell_with_source(ogre, "Ogre Savant", 0, None, vec![], 0, 0, 0, 0);
    ctx.targets = vec![Target::Permanent(bear)];
    g.resolve_effect(&def.triggered_abilities[0].effect, &ctx).unwrap();
    assert!(g.battlefield_find(bear).is_some(), "no bounce without blue");
    // Blue spent → bounce.
    g.battlefield_find_mut(ogre).unwrap().cast_mana_spent_by_color = [(Color::Blue, 1)].into_iter().collect();
    let mut ctx = EffectContext::for_spell_with_source(ogre, "Ogre Savant", 0, None, vec![], 0, 0, 0, 0);
    ctx.targets = vec![Target::Permanent(bear)];
    g.resolve_effect(&def.triggered_abilities[0].effect, &ctx).unwrap();
    drain_stack(&mut g);
    assert!(g.players[1].hand.iter().any(|c| c.id == bear), "bounced when blue was spent");
}

/// Revenant Patriarch can't block; casting it with {W} makes a player skip
/// their next combat.
#[test]
fn revenant_patriarch_skips_combat_when_white_spent() {
    let mut g = two_player_game();
    assert!(catalog::revenant_patriarch().keywords.contains(&Keyword::CantBlock));
    let pat = g.add_card_to_hand(0, catalog::revenant_patriarch());
    // {4}{B}: pay the four generic with white so {W} is spent.
    g.players[0].mana_pool.add(Color::White, 4);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: pat, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast with white");
    drain_stack(&mut g);
    assert!(g.players[1].skip_next_combat >= 1, "opponent skips next combat");
}

/// Restless Bones grants swampwalk to a target creature.
#[test]
fn restless_bones_grants_swampwalk() {
    use crabomination::card::LandType;
    let mut g = two_player_game();
    let bones = g.add_card_to_battlefield(0, catalog::restless_bones());
    g.clear_sickness(bones);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(3);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: bones, ability_index: 0, target: Some(Target::Permanent(bear)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("grant swampwalk");
    drain_stack(&mut g);
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Landwalk(LandType::Swamp)));
}

/// Smogsteed Rider gives every other attacker fear when it attacks.
#[test]
fn smogsteed_rider_grants_fear_to_other_attackers() {
    let mut g = two_player_game();
    let rider = g.add_card_to_battlefield(0, catalog::smogsteed_rider());
    let ally = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(rider);
    g.clear_sickness(ally);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![
        Attack { attacker: rider, target: AttackTarget::Player(1) },
        Attack { attacker: ally, target: AttackTarget::Player(1) },
    ])).expect("attack");
    drain_stack(&mut g);
    assert!(g.computed_permanent(ally).unwrap().keywords().contains(&Keyword::Fear),
        "other attacker gained fear");
    assert!(!g.computed_permanent(rider).unwrap().keywords().contains(&Keyword::Fear),
        "the rider itself does not");
}

/// Martyred Rusalka sacrifices a creature to stop a creature from attacking.
#[test]
fn martyred_rusalka_prevents_attack() {
    let mut g = two_player_game();
    let rusalka = g.add_card_to_battlefield(0, catalog::martyred_rusalka());
    let fodder = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: rusalka, ability_index: 0, target: Some(Target::Permanent(foe)),
        additional_targets: vec![Target::Permanent(fodder)], x_value: None, mode: None,
    }).expect("prevent attack");
    drain_stack(&mut g);
    assert!(g.battlefield_find(fodder).is_none(), "sacrificed as a cost");
    assert!(g.computed_permanent(foe).unwrap().keywords().contains(&Keyword::CantAttack));
}

/// Skarrgan Firebird enters with three +1/+1 counters when an opponent was
/// dealt damage this turn (bloodthirst 3).
#[test]
fn skarrgan_firebird_bloodthirst_three() {
    let mut g = two_player_game();
    g.players[1].was_dealt_damage_this_turn = true;
    let bird = g.move_card_to_battlefield_for_test(0, catalog::skarrgan_firebird());
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bird).unwrap().counter_count(CounterType::PlusOnePlusOne), 3);
    assert!(catalog::skarrgan_firebird().keywords.contains(&Keyword::Flying));
}

/// Runeboggle counters an unpaid spell and draws a card.
#[test]
fn runeboggle_counters_and_draws() {
    use crabomination::game::types::{StackItem, Target};
    let mut g = two_player_game();
    // Opponent casts a bolt, spending all their mana.
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast bolt");
    assert!(matches!(g.stack.last(), Some(StackItem::Spell { card, .. }) if card.id == bolt));
    // Respond with Runeboggle; opponent can't pay {1}.
    g.priority.player_with_priority = 0;
    g.add_card_to_library(0, catalog::forest());
    let hand0 = g.players[0].hand.len();
    let rune = g.add_card_to_hand(0, catalog::runeboggle());
    g.players[0].mana_pool.add_colorless(2);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: rune, target: Some(Target::Permanent(bolt)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Runeboggle");
    drain_stack(&mut g);
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bolt), "bolt countered");
    assert_eq!(g.players[0].hand.len(), hand0 + 1, "drew a card (Runeboggle left hand, one drawn)");
}

/// Primeval Light destroys only the target player's enchantments.
#[test]
fn primeval_light_destroys_target_players_enchantments() {
    let mut g = two_player_game();
    // Attach each Aura to a creature so the unattached-Aura SBA doesn't destroy them.
    let mb = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let mine = g.add_card_to_battlefield(0, catalog::guardians_magemark());
    g.battlefield_find_mut(mine).unwrap().attached_to = Some(mb);
    let tb = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::guardians_magemark());
    g.battlefield_find_mut(theirs).unwrap().attached_to = Some(tb);
    resolve_spell(&mut g, catalog::primeval_light(), vec![Target::Player(1)]);
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    assert!(g.battlefield_find(mine).is_some(), "my enchantment survives");
    assert!(g.battlefield_find(theirs).is_none(), "their enchantment destroyed");
}

/// Hatching Plans draws three cards when it hits the graveyard.
#[test]
fn hatching_plans_draws_three_on_death() {
    let mut g = two_player_game();
    let plans = g.add_card_to_battlefield(0, catalog::hatching_plans());
    for _ in 0..3 { g.add_card_to_library(0, catalog::forest()); }
    let hand0 = g.players[0].hand.len();
    let mut evs = Vec::new();
    g.destroy_permanent(plans, false, &mut evs);
    g.dispatch_triggers_for_events(&evs);
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand0 + 3, "drew three cards");
}

/// Gruul War Plow anthems your creatures with trample and can animate itself.
#[test]
fn gruul_war_plow_trample_anthem_and_animate() {
    let mut g = two_player_game();
    let plow = g.add_card_to_battlefield(0, catalog::gruul_war_plow());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Trample),
        "creatures you control have trample");
    g.players[0].mana_pool.add_colorless(1);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: plow, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("animate");
    drain_stack(&mut g);
    let cp = g.computed_permanent(plow).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 4), "becomes a 4/4");
}

/// Sinstriker's Will grants the enchanted creature a tap-to-ping ability.
#[test]
fn sinstrikers_will_grants_ping_ability() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let aura = g.add_card_to_battlefield(0, catalog::sinstrikers_will());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    assert_eq!(g.granted_abilities_for(bear).len(), 1, "host gained the ping ability");
}

/// Cryptwailing exiles two creatures from your graveyard to force a discard.
#[test]
fn cryptwailing_forces_a_discard() {
    let mut g = two_player_game();
    let crypt = g.add_card_to_battlefield(0, catalog::cryptwailing());
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let victim = g.add_card_to_hand(1, catalog::forest());
    g.active_player_idx = 0;
    g.step = TurnStep::PostCombatMain;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: crypt, ability_index: 0, target: Some(Target::Player(1)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("force discard");
    drain_stack(&mut g);
    assert!(!g.players[1].hand.iter().any(|c| c.id == victim), "opponent discarded");
    assert_eq!(g.players[0].graveyard.iter().filter(|c| c.definition.name == "Grizzly Bears").count(), 0,
        "two creatures exiled from graveyard as a cost");
}

/// Nullstone Gargoyle counters the first noncreature spell of a turn but not
/// the second.
#[test]
fn nullstone_gargoyle_counters_first_noncreature_spell() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::nullstone_gargoyle());
    // First noncreature spell → countered.
    let bolt1 = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    let life0 = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt1, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast first bolt");
    drain_stack(&mut g);
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bolt1), "first noncreature spell countered");
    assert_eq!(g.players[0].life, life0, "no damage from the countered bolt");
    // Second noncreature spell the same turn → resolves.
    let bolt2 = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt2, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast second bolt");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life0 - 3, "second noncreature spell resolved");
}

/// Angel of Despair's ETB destroys any target permanent.
#[test]
fn angel_of_despair_etb_destroys_permanent() {
    let mut g = two_player_game();
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.move_card_to_battlefield_for_test(0, catalog::angel_of_despair());
    drain_stack(&mut g);
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    assert!(g.battlefield_find(foe).is_none(), "ETB destroyed the target permanent");
}

/// Debtors' Knell reanimates a creature from a graveyard each upkeep.
#[test]
fn debtors_knell_reanimates_at_upkeep() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::debtors_knell());
    let corpse = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.step = TurnStep::Untap;
    advance_to(&mut g, TurnStep::Upkeep);
    drain_stack(&mut g);
    let reanimated = g.battlefield_find(corpse).expect("returned to the battlefield");
    assert_eq!(reanimated.controller, 0, "under your control");
}

/// Hypervolt Grasp grants the enchanted creature a tap-to-ping and can bounce
/// itself.
#[test]
fn hypervolt_grasp_grants_ping_and_bounces() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let aura = g.add_card_to_battlefield(0, catalog::hypervolt_grasp());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    assert_eq!(g.granted_abilities_for(bear).len(), 1, "host gained the ping ability");
    // {1}{U}: return the aura to hand.
    g.players[0].mana_pool.add_colorless(1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: aura, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("bounce aura");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == aura), "aura returned to hand");
}

/// Invoke the Firemind's draw mode draws X cards.
#[test]
fn invoke_the_firemind_draws_x() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_library(0, catalog::forest()); }
    let invoke = g.add_card_to_hand(0, catalog::invoke_the_firemind());
    g.players[0].mana_pool.add_colorless(2); // X = 2
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add(Color::Red, 1);
    let h0 = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: invoke, target: None, additional_targets: vec![], mode: Some(0), x_value: Some(2),
    }).expect("cast Invoke in draw mode with X=2");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), h0 - 1 + 2, "drew X=2 (net +1 after casting)");
}

/// Orzhov Euthanist's haunt destroys a creature that was dealt damage this turn.
#[test]
fn orzhov_euthanist_destroys_damaged_creature() {
    let mut g = two_player_game();
    let foe = g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4
    g.battlefield_find_mut(foe).unwrap().dealt_damage_this_turn = true;
    g.move_card_to_battlefield_for_test(0, catalog::orzhov_euthanist());
    drain_stack(&mut g);
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    assert!(g.battlefield_find(foe).is_none(), "ETB destroyed the damaged creature");
}

/// Graven Dominator's ETB shrinks every other creature to base 1/1.
#[test]
fn graven_dominator_flattens_other_creatures() {
    let mut g = two_player_game();
    let foe = g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4
    g.move_card_to_battlefield_for_test(0, catalog::graven_dominator());
    drain_stack(&mut g);
    let cp = g.computed_permanent(foe).unwrap();
    assert_eq!((cp.power, cp.toughness), (1, 1), "other creature flattened to 1/1");
}

/// Seize the Soul destroys a nonwhite/nonblack creature and makes a Spirit.
#[test]
fn seize_the_soul_destroys_and_makes_a_spirit() {
    let mut g = two_player_game();
    let green = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // green, valid target
    g.add_card_to_battlefield(1, catalog::serra_angel()); // a creature for the haunt to attach to
    resolve_spell(&mut g, catalog::seize_the_soul(), vec![Target::Permanent(green)]);
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    assert!(g.battlefield_find(green).is_none(), "nonwhite/nonblack creature destroyed");
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Spirit" && c.controller == 0),
        "made a 1/1 Spirit under your control");
}

/// Leyline of Lightning pings a player when you pay {1} on a spell cast.
#[test]
fn leyline_of_lightning_pings_on_cast() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::leyline_of_lightning());
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Bool(true),
        DecisionAnswer::Target(Target::Player(1)),
    ]));
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears()); // {1}{G}, no target
    g.players[0].mana_pool.add_colorless(2); // 1 for the bear's generic, 1 for the ping
    g.players[0].mana_pool.add(Color::Green, 1);
    let p1 = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast bear");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, p1 - 1, "paid one generic to ping the opponent for 1");
}

/// Rabble-Rouser taps to pump every attacking creature by its own power.
#[test]
fn rabble_rouser_pumps_attackers_by_its_power() {
    let mut g = two_player_game();
    let rr = g.add_card_to_battlefield(0, catalog::rabble_rouser()); // 1/1
    let ally = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    g.clear_sickness(rr);
    g.clear_sickness(ally);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: ally, target: AttackTarget::Player(1),
    }])).expect("attack with the ally only");
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: rr, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("pump the attackers");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(ally).unwrap().power, 3, "attacker got +1/+0 (Rabble-Rouser's power)");
}

/// Borborygmos puts a +1/+1 counter on each of your creatures on combat damage.
#[test]
fn borborygmos_grows_your_team_on_combat_damage() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let bor = g.add_card_to_battlefield(0, catalog::borborygmos());
    let ally = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bor);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bor, target: AttackTarget::Player(1),
    }])).expect("Borborygmos attacks");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.battlefield_find(ally).unwrap().counter_count(CounterType::PlusOnePlusOne), 1,
        "each creature you control got a +1/+1 counter");
}

/// Skarrgan Skybreaker sacrifices itself to deal damage equal to its power.
#[test]
fn skarrgan_skybreaker_sacrifices_for_power_damage() {
    let mut g = two_player_game();
    let sky = g.add_card_to_battlefield(0, catalog::skarrgan_skybreaker()); // 3/3
    g.players[0].mana_pool.add_colorless(1);
    let p1 = g.players[1].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: sky, ability_index: 0, target: Some(Target::Player(1)), additional_targets: vec![], x_value: None, mode: None,
    }).expect("sacrifice for damage");
    drain_stack(&mut g);
    assert!(g.battlefield_find(sky).is_none(), "sacrificed as a cost");
    assert_eq!(g.players[1].life, p1 - 3, "dealt damage equal to its power (3)");
}

/// Dune-Brood Nephilim makes a Sand token per land you control on combat damage.
#[test]
fn dune_brood_nephilim_makes_sand_per_land() {
    let mut g = two_player_game();
    let dune = g.add_card_to_battlefield(0, catalog::dune_brood_nephilim());
    g.add_card_to_battlefield(0, catalog::forest());
    g.add_card_to_battlefield(0, catalog::forest());
    g.clear_sickness(dune);
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: dune, target: AttackTarget::Player(1),
    }])).expect("Dune-Brood attacks");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::PostCombatMain);
    let sand = g.battlefield.iter().filter(|c| c.definition.name == "Sand" && c.controller == 0).count();
    assert_eq!(sand, 2, "one Sand token per land controlled");
}

/// Glint-Eye Nephilim draws cards equal to the combat damage it deals.
#[test]
fn glint_eye_nephilim_draws_on_combat_damage() {
    let mut g = two_player_game();
    let glint = g.add_card_to_battlefield(0, catalog::glint_eye_nephilim()); // 2/2
    for _ in 0..3 { g.add_card_to_library(0, catalog::forest()); }
    g.clear_sickness(glint);
    let h0 = g.players[0].hand.len();
    advance_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: glint, target: AttackTarget::Player(1),
    }])).expect("Glint-Eye attacks");
    drain_stack(&mut g);
    advance_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.players[0].hand.len(), h0 + 2, "drew cards equal to combat damage (2)");
}

// ── GPT gap wave 4 (gaps4.rs) ────────────────────────────────────────────────

/// Storm Herd mints Pegasus tokens equal to your life total.
#[test]
fn storm_herd_tokens_equal_life() {
    let mut g = two_player_game();
    g.players[0].life = 22;
    resolve_spell(&mut g, catalog::storm_herd(), vec![]);
    let pegasi = g.battlefield.iter()
        .filter(|c| c.definition.name == "Pegasus" && c.controller == 0).count();
    assert_eq!(pegasi, 22, "one Pegasus per point of life");
}

/// Starved Rusalka sacrifices a creature to gain 1 life.
#[test]
fn starved_rusalka_sacrifices_for_life() {
    let mut g = two_player_game();
    let rusalka = g.add_card_to_battlefield(0, catalog::starved_rusalka());
    let fodder = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 1);
    let life = g.players[0].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: rusalka, ability_index: 0, target: None,
        additional_targets: vec![Target::Permanent(fodder)], x_value: None, mode: None,
    }).expect("sac for life");
    drain_stack(&mut g);
    assert!(g.battlefield_find(fodder).is_none(), "creature sacrificed");
    assert_eq!(g.players[0].life, life + 1, "gained 1 life");
}

/// Stratozeppelid can block a flyer but not a grounded attacker.
#[test]
fn stratozeppelid_blocks_only_flyers() {
    let mut g = two_player_game();
    let zep = g.add_card_to_battlefield(0, catalog::stratozeppelid());
    let flyer = g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4 flying
    let ground = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2 no flying
    assert!(g.blocker_can_block_attacker(zep, flyer), "may block a flyer");
    assert!(!g.blocker_can_block_attacker(zep, ground), "can't block a grounded attacker");
}

/// Schismotivate pumps one creature +4/+0 and shrinks another -4/-0.
#[test]
fn schismotivate_opposing_pumps() {
    let mut g = two_player_game();
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    let foe = g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4
    resolve_spell(&mut g, catalog::schismotivate(),
        vec![Target::Permanent(mine), Target::Permanent(foe)]);
    assert_eq!(g.computed_permanent(mine).unwrap().power, 6, "+4/+0");
    assert_eq!(g.computed_permanent(foe).unwrap().power, 0, "-4/-0");
}

/// To Arms! untaps your creatures and draws a card.
#[test]
fn to_arms_untaps_and_draws() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    g.add_card_to_library(0, catalog::forest());
    let hand = g.players[0].hand.len();
    resolve_spell(&mut g, catalog::to_arms(), vec![]);
    assert!(!g.battlefield_find(bear).unwrap().tapped, "creature untapped");
    assert_eq!(g.players[0].hand.len(), hand + 1, "drew a card");
}

/// Thunderheads mints a Weird token that's exiled at the next end step.
#[test]
fn thunderheads_weird_exiled_at_end_step() {
    let mut g = two_player_game();
    resolve_spell(&mut g, catalog::thunderheads(), vec![]);
    let weird = g.battlefield.iter().find(|c| c.definition.name == "Weird" && c.controller == 0)
        .map(|c| c.id).expect("Weird token created");
    advance_to(&mut g, TurnStep::End);
    drain_stack(&mut g);
    assert!(g.battlefield_find(weird).is_none(), "Weird exiled at end step");
}

/// Sky Swallower hands all your other permanents to the targeted opponent.
#[test]
fn sky_swallower_donates_permanents() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let land = g.add_card_to_battlefield(0, catalog::forest());
    // Resolve the ETB body directly with the opponent as the target player.
    let mut ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    ctx.targets = vec![Target::Player(1)];
    let effect = crabomination::effect::Effect::GainControl {
        what: crabomination::effect::Selector::EachPermanent(
            SelectionRequirement::Nonland.and(SelectionRequirement::ControlledByYou)),
        to: Some(crabomination::effect::PlayerRef::Target(0)),
        duration: crabomination::effect::Duration::Permanent,
    };
    g.resolve_effect(&effect, &ctx).unwrap();
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1, "creature donated");
    assert_eq!(g.battlefield_find(land).unwrap().controller, 0, "land kept (nonland only)");
}

/// Infiltrator's Magemark anthems the host and makes it unblockable except by
/// defenders.
#[test]
fn infiltrators_magemark_evasion_and_anthem() {
    let mut g = two_player_game();
    let host = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    let aura = g.add_card_to_battlefield(0, catalog::infiltrators_magemark());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
    assert_eq!(g.computed_permanent(host).unwrap().power, 3, "anthem +1/+1");
    let wall = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2, no defender
    assert!(!g.blocker_can_block_attacker(wall, host), "non-defender can't block");
}

/// Teysa mints a Spirit whenever another black creature you control dies.
#[test]
fn teysa_spirit_on_black_death() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::teysa_orzhov_scion());
    let corpse = g.add_card_to_battlefield(0, catalog::walking_corpse()); // black
    g.battlefield_find_mut(corpse).unwrap().damage = 99;
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    let spirits = g.battlefield.iter()
        .filter(|c| c.definition.name == "Spirit" && c.controller == 0).count();
    assert_eq!(spirits, 1, "one Spirit for the dead black creature");
}

/// Tibor and Lumia pings each creature without flying when you cast a red spell.
#[test]
fn tibor_red_cast_pings_grounded() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::tibor_and_lumia());
    let ground = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let flyer = g.add_card_to_battlefield(1, catalog::serra_angel()); // 4/4 flying
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    cast_at(&mut g, bolt, Target::Player(1));
    assert_eq!(g.battlefield_find(ground).unwrap().damage, 1, "grounded creature pinged");
    assert_eq!(g.battlefield_find(flyer).unwrap().damage, 0, "flyer untouched");
}

/// Earth Surge grows a land that is a creature by +2/+2.
#[test]
fn earth_surge_pumps_creature_lands() {
    let mut g = two_player_game();
    let arbor = g.add_card_to_battlefield(0, catalog::dryad_arbor()); // 1/1 Land Creature
    g.add_card_to_battlefield(0, catalog::earth_surge());
    assert_eq!(g.computed_permanent(arbor).unwrap().power, 3, "creature-land gets +2/+2");
}

/// Leyline of the Meek anthems creature tokens.
#[test]
fn leyline_of_the_meek_anthems_tokens() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::leyline_of_the_meek());
    resolve_spell(&mut g, catalog::storm_herd(), vec![]); // mints token Pegasi
    let token = g.battlefield.iter().find(|c| c.definition.name == "Pegasus")
        .map(|c| c.id).expect("token minted");
    assert_eq!(g.computed_permanent(token).unwrap().power, 2, "token gets +1/+1");
}

/// Leyline of Singularity makes all nonland permanents legendary, so the legend
/// rule collapses same-named duplicates.
#[test]
fn leyline_of_singularity_collapses_duplicates() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::leyline_of_singularity());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    let bears = g.battlefield.iter()
        .filter(|c| c.definition.name == "Grizzly Bears" && c.controller == 0).count();
    assert_eq!(bears, 1, "legend rule collapsed the duplicate");
}

/// Ulasht enters with a +1/+1 counter for each other red and green creature.
#[test]
fn ulasht_enters_with_counters() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::grizzly_bears()); // green
    g.add_card_to_battlefield(0, catalog::goblin_king()); // red (see below)
    let ulasht = g.move_card_to_battlefield_for_test(0, catalog::ulasht_the_hate_seed());
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(ulasht).unwrap().counter_count(CounterType::PlusOnePlusOne), 2,
        "one counter per red + green other creature");
}

/// Ulasht's ability removes a +1/+1 counter and (mode 0) pings a creature.
#[test]
fn ulasht_ability_removes_counter_and_pings() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::goblin_king()); // red → Ulasht enters 1/1
    let ulasht = g.move_card_to_battlefield_for_test(0, catalog::ulasht_the_hate_seed());
    drain_stack(&mut g);
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: ulasht, ability_index: 0, target: Some(Target::Permanent(foe)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate Ulasht");
    drain_stack(&mut g);
    // The +1/+1 counter paid as a cost drops Ulasht to 0/0 (it dies to SBA),
    // but the mode-0 ping still resolved.
    assert_eq!(g.battlefield_find(foe).unwrap().damage, 1, "mode 0 dealt 1 damage");
}

/// Sanguine Praetor sacrifices a creature to destroy every creature sharing its
/// mana value.
#[test]
fn sanguine_praetor_destroys_by_shared_mana_value() {
    let mut g = two_player_game();
    let praetor = g.add_card_to_battlefield(0, catalog::sanguine_praetor()); // MV 8
    let fodder = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // MV 2
    let peer = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // MV 2
    let bigger = g.add_card_to_battlefield(1, catalog::serra_angel()); // MV 5
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: praetor, ability_index: 0, target: None,
        additional_targets: vec![Target::Permanent(fodder)], x_value: None, mode: None,
    }).expect("sac + destroy by MV");
    drain_stack(&mut g);
    assert!(g.battlefield_find(peer).is_none(), "same-MV creature destroyed");
    assert!(g.battlefield_find(bigger).is_some(), "different-MV creature survives");
    assert!(g.battlefield_find(praetor).is_some(), "the 8-MV Praetor survives");
}

// ── gap wave 5 ───────────────────────────────────────────────────────────────

/// Skarrg pumps a creature +1/+1 and grants trample.
#[test]
fn skarrg_pumps_and_grants_trample() {
    let mut g = two_player_game();
    let land = g.add_card_to_battlefield(0, catalog::skarrg_the_rage_pits());
    g.clear_sickness(land);
    let cre = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: land, ability_index: 1, target: Some(Target::Permanent(cre)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("pump");
    drain_stack(&mut g);
    let cp = g.computed_permanent(cre).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 3));
    assert!(cp.keywords().contains(&Keyword::Trample));
}

/// Orzhova drains a target player for 1.
#[test]
fn orzhova_drains_one() {
    let mut g = two_player_game();
    g.players[0].life = 20;
    g.players[1].life = 20;
    let land = g.add_card_to_battlefield(0, catalog::orzhova_the_church_of_deals());
    g.clear_sickness(land);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::ActivateAbility {
        card_id: land, ability_index: 1, target: Some(Target::Player(1)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("drain");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 19, "target lost 1");
    assert_eq!(g.players[0].life, 21, "you gained 1");
}

/// Wreak Havoc can't be countered and destroys an artifact or land.
#[test]
fn wreak_havoc_uncounterable_destroy() {
    let wh = catalog::wreak_havoc();
    assert!(wh.keywords.contains(&Keyword::CantBeCountered));
    let mut g = two_player_game();
    let land = g.add_card_to_battlefield(1, catalog::forest());
    resolve_spell(&mut g, catalog::wreak_havoc(), vec![Target::Permanent(land)]);
    assert!(g.battlefield_find(land).is_none(), "land destroyed");
}

/// Parallectric Feedback deals a target spell's mana value to its controller.
#[test]
fn parallectric_feedback_burns_by_mana_value() {
    let mut g = two_player_game();
    g.players[0].life = 20;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    // Player 0 casts a 6-MV creature; Parallectric then hits its controller.
    let spell = g.add_card_to_hand(0, catalog::craw_wurm()); // {5}{G}, MV 6
    for _ in 0..6 { g.add_card_to_battlefield(0, catalog::forest()); }
    g.cast_spell(spell, None, vec![], None, None).expect("cast wurm");
    let target_spell = match g.stack.last() {
        Some(StackItem::Spell { card, .. }) => card.id,
        _ => panic!("spell on stack, len={}", g.stack.len()),
    };
    resolve_spell(&mut g, catalog::parallectric_feedback(), vec![Target::Permanent(target_spell)]);
    assert_eq!(g.players[0].life, 14, "6 damage = the wurm's mana value to its controller");
}

/// Quicken draws a card, and only the NEXT sorcery spell you cast this turn
/// can be cast as though it had flash.
#[test]
fn quicken_cantrips_and_flashes_the_next_sorcery() {
    let mut g = two_player_game();
    for _ in 0..6 {
        g.add_card_to_library(0, catalog::island());
    }
    let before = g.players[0].hand.len();
    resolve_spell(&mut g, catalog::quicken(), vec![]);
    assert_eq!(g.players[0].hand.len(), before + 1, "drew a card");
    g.active_player_idx = 1;
    g.step = crabomination::game::types::TurnStep::BeginCombat;
    g.priority.player_with_priority = 0;
    let first = g.add_card_to_hand(0, catalog::preordain());
    let second = g.add_card_to_hand(0, catalog::preordain());
    g.players[0].mana_pool.add(Color::Blue, 2);
    let cast = |g: &mut GameState, id| g.perform_action(crabomination::game::types::GameAction::CastSpell {
        card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
    });
    cast(&mut g, first).expect("the first sorcery has flash");
    drain_stack(&mut g);
    g.priority.player_with_priority = 0;
    assert!(cast(&mut g, second).is_err(), "the grant is spent");
}

/// Wurmweaver Coil buffs +6/+6 and can be sacrificed for a 6/6 Wurm.
#[test]
fn wurmweaver_coil_buffs_and_makes_wurm() {
    let mut g = two_player_game();
    let cre = g.add_card_to_battlefield(0, catalog::llanowar_elves()); // green 1/1
    let coil = g.add_card_to_battlefield(0, catalog::wurmweaver_coil());
    g.battlefield_find_mut(coil).unwrap().attached_to = Some(cre);
    let cp = g.computed_permanent(cre).unwrap();
    assert_eq!((cp.power, cp.toughness), (7, 7), "+6/+6");
    g.players[0].mana_pool.add(Color::Green, 3);
    g.perform_action(GameAction::ActivateAbility {
        card_id: coil, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("sac for wurm");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Wurm"), "6/6 Wurm minted");
}

/// Spelltithe Enforcer makes an opponent sacrifice a permanent unless they
/// pay {1} when they cast a spell.
#[test]
fn spelltithe_enforcer_taxes_opponent_spells() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::spelltithe_enforcer());
    let land = g.add_card_to_battlefield(1, catalog::forest());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.players[1].mana_pool.add(Color::Red, 1);
    // AutoDecider declines the {1}, so player 1 sacrifices a permanent.
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(0)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("opponent casts a spell");
    drain_stack(&mut g);
    assert!(g.battlefield_find(land).is_none(), "the Forest was sacrificed to the tax");
}

/// Goblin Flectomancer sacrifices itself to change a spell's target.
#[test]
fn goblin_flectomancer_repoints_a_spell() {
    let mut g = two_player_game();
    let gf = g.add_card_to_battlefield(0, catalog::goblin_flectomancer());
    g.clear_sickness(gf);
    // Opponent casts Lightning Bolt at us.
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(0)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("opp casts bolt at us");
    // Sacrifice Flectomancer to repoint the bolt at its caster.
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new(vec![
        crabomination::decision::DecisionAnswer::Target(Target::Player(1)),
    ]));
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: gf, ability_index: 0, target: Some(Target::Permanent(bolt)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("sacrifice to change targets");
    let life1 = g.players[1].life;
    drain_stack(&mut g);
    assert!(g.battlefield_find(gf).is_none(), "Flectomancer was sacrificed");
    assert_eq!(g.players[1].life, life1 - 3, "bolt now hits its caster");
}

/// Conjurer's Ban locks an opponent out of casting the named card and cantrips.
#[test]
fn conjurers_ban_names_and_cantrips() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::grizzly_bears());
    let hand0 = g.players[0].hand.len();
    // Name Lightning Bolt for the opponent.
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new(vec![
        crabomination::decision::DecisionAnswer::NamedCard("Lightning Bolt".to_string()),
    ]));
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(&catalog::conjurers_ban().effect, &ctx).unwrap();
    assert_eq!(g.players[0].hand.len(), hand0 + 1, "Conjurer's Ban cantrips");
    // Opponent can't cast the named spell.
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    assert!(g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(0)),
        additional_targets: vec![], mode: None, x_value: None,
    }).is_err(), "named spell is locked out");
}

/// Droning Bureaucrats stops creatures whose mana value equals the X paid.
#[test]
fn droning_bureaucrats_locks_matching_mv() {
    let mut g = two_player_game();
    let db = g.add_card_to_battlefield(0, catalog::droning_bureaucrats());
    g.clear_sickness(db);
    let two_drop = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // MV 2
    let one_drop = g.add_card_to_battlefield(1, catalog::goblin_arsonist()); // MV 1
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: db, ability_index: 0, target: None, additional_targets: vec![], x_value: Some(2), mode: None,
    }).expect("activate for X=2");
    drain_stack(&mut g);
    // A rules lock (CR 611.2c): a mana-value-2 creature arriving later is bound too.
    let late = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    for id in [two_drop, one_drop, late] {
        g.clear_sickness(id);
    }
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.step = crabomination::game::types::TurnStep::DeclareAttackers;
    let attack = |g: &mut GameState, id| {
        g.declare_attackers(vec![crabomination::game::types::Attack {
            attacker: id,
            target: crabomination::game::types::AttackTarget::Player(0),
        }])
    };
    assert!(attack(&mut g, two_drop).is_err(), "MV-2 creature can't attack");
    assert!(attack(&mut g, late).is_err(), "nor one that arrived after");
    assert!(attack(&mut g, one_drop).is_ok(), "MV-1 creature is unaffected");
}

/// Yore-Tiller Nephilim reanimates a graveyard creature tapped and attacking.
#[test]
fn yore_tiller_reanimates_attacking() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::game::types::{Attack, AttackTarget, TurnStep};
    let mut g = two_player_game();
    let neph = g.add_card_to_battlefield(0, catalog::yore_tiller_nephilim());
    g.clear_sickness(neph);
    let dead = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Target(Target::Permanent(dead))]));
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: neph, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    let bear = g.battlefield_find(dead).expect("bear reanimated to battlefield");
    assert!(bear.tapped, "reanimated tapped");
    assert!(g.attacking.iter().any(|a| a.attacker == dead), "and attacking");
}

/// Witch-Maw Nephilim grows by two counters when you cast a spell.
#[test]
fn witch_maw_grows_on_cast() {
    use crabomination::card::CounterType;
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::mana::Color;
    let mut g = two_player_game();
    let neph = g.add_card_to_battlefield(0, catalog::witch_maw_nephilim());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast bear");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(neph).unwrap().counter_count(CounterType::PlusOnePlusOne),
        2,
        "two +1/+1 counters from the cast trigger",
    );
}

/// Sabertooth Alley Cat's ability lets only defenders block it.
#[test]
fn sabertooth_only_blocked_by_defenders() {
    use crabomination::mana::Color;
    let mut g = two_player_game();
    let cat = g.add_card_to_battlefield(0, catalog::sabertooth_alley_cat());
    g.clear_sickness(cat);
    assert!(cat_has_must_attack(&g, cat), "attacks each combat if able");
    g.players[0].mana_pool.add_colorless(1);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: cat, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    let kws = g.computed_permanent(cat).unwrap().keywords().to_vec();
    assert!(
        kws.iter().any(|k| matches!(k, Keyword::CantBeBlockedExceptBy(_))),
        "gained the defender-only evasion",
    );
}

fn cat_has_must_attack(g: &crabomination::game::GameState, id: crabomination::card::CardId) -> bool {
    g.computed_permanent(id).unwrap().keywords().contains(&Keyword::MustAttack)
}

/// Orzhov Pontiff's ETB choose-one debuffs the opponent's creatures.
#[test]
fn orzhov_pontiff_etb_debuffs_opponents() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    // Pick mode 1: creatures you don't control get -1/-1.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Mode(1)]));
    let pontiff = g.add_card_to_hand(0, catalog::orzhov_pontiff());
    g.players[0].mana_pool.add_colorless(1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: pontiff, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Pontiff");
    drain_stack(&mut g);
    let cp = g.computed_permanent(foe).unwrap();
    assert_eq!((cp.power, cp.toughness), (1, 1), "opponent's 2/2 shrank to 1/1");
}

/// Bioplasm grows by the exiled card's stats when it's a creature.
#[test]
fn bioplasm_grows_from_creature() {
    use crabomination::game::types::{Attack, AttackTarget, TurnStep};
    let mut g = two_player_game();
    let bio = g.add_card_to_battlefield(0, catalog::bioplasm()); // 4/4
    g.clear_sickness(bio);
    g.add_card_to_library(0, catalog::craw_wurm()); // 6/4 on top
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bio, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    let cp = g.computed_permanent(bio).unwrap();
    assert_eq!((cp.power, cp.toughness), (10, 8), "4/4 + 6/4 exiled = 10/8");
}

// ── Gap wave 8 ──────────────────────────────────────────────────────────────

/// Petrified Wood-Kin's Bloodthirst X scales off the damage dealt to opponents.
#[test]
fn petrified_wood_kin_bloodthirst_scales_with_damage() {
    use crabomination::card::CounterType;
    use crabomination::game::types::TurnStep;
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    g.players[1].damage_taken_this_turn = 4;
    let kin = g.add_card_to_hand(0, catalog::petrified_wood_kin());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(6);
    g.perform_action(GameAction::CastSpell {
        card_id: kin, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(kin).unwrap().counter_count(CounterType::PlusOnePlusOne),
        4,
    );
    let def = catalog::petrified_wood_kin();
    assert!(def.keywords.contains(&Keyword::CantBeCountered));
    assert!(def.keywords.contains(&Keyword::ProtectionFromInstants));
}

/// Necromancer's Magemark pumps your enchanted creatures and bounces them
/// instead of letting them die.
#[test]
fn necromancers_magemark_returns_the_enchanted_creature_to_hand() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let aura = g.add_card_to_battlefield(0, catalog::necromancers_magemark());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    assert_eq!(g.computed_permanent(bear).unwrap().power, 3, "+1/+1");
    let mut events = Vec::new();
    g.destroy_permanent(bear, false, &mut events);
    assert!(g.players[0].hand.iter().any(|c| c.id == bear), "bounced, not buried");
}

/// Beastmaster's Magemark — "a creature you control that's enchanted": an
/// attacker wearing a different Aura is pumped per blocker too (it read only
/// the Magemark's own host).
#[test]
fn beastmasters_magemark_pumps_any_enchanted_attacker() {
    use crabomination::game::types::TurnStep;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let elf = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    let aura = g.add_card_to_battlefield(0, catalog::beastmasters_magemark());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(elf);
    let strength = g.add_card_to_battlefield(0, catalog::holy_strength());
    g.battlefield_find_mut(strength).unwrap().attached_to = Some(bear);
    g.clear_sickness(bear);
    let b1 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear, target: AttackTarget::Player(1),
    }]))
    .expect("attack");
    drain_stack(&mut g);
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareBlockers(vec![(b1, bear), (b2, bear)]))
        .expect("block");
    drain_stack(&mut g);
    // 2 base + 1 Holy Strength + 1 anthem + 2 for the two blockers.
    assert_eq!(g.computed_permanent(bear).unwrap().power, 6);
}

/// Nivix banks the top card of your library as a castable exile.
#[test]
fn nivix_exiles_the_top_card_with_a_cast_permission() {
    let mut g = two_player_game();
    let nivix = g.add_card_to_battlefield(0, catalog::nivix_aerie_of_the_firemind());
    let top = g.add_card_to_library(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: nivix, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == top), "exiled off the top");
}

/// Nivix's first ability is a plain colorless mana ability.
#[test]
fn nivix_taps_for_colorless() {
    let mut g = two_player_game();
    let nivix = g.add_card_to_battlefield(0, catalog::nivix_aerie_of_the_firemind());
    g.perform_action(GameAction::ActivateAbility {
        card_id: nivix, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("tap");
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 1);
}

/// Living Inferno splits its power among blockers and takes their power back.
#[test]
fn living_inferno_trades_damage_with_its_targets() {
    let mut g = two_player_game();
    let inferno = g.add_card_to_battlefield(0, catalog::living_inferno());
    g.clear_sickness(inferno);
    let a = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.perform_action(GameAction::ActivateAbility {
        card_id: inferno,
        ability_index: 0,
        target: Some(Target::Permanent(a)),
        additional_targets: vec![],
        x_value: None, mode: None,
    })
    .expect("activate");
    let _ = b;
    drain_stack(&mut g);
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    assert!(g.battlefield_find(a).is_none() || g.battlefield_find(b).is_none(), "at least one died");
    // Retaliation: the survivors swung back at the 8/5.
    assert!(g.battlefield_find(inferno).unwrap().damage > 0, "took damage back");
}

/// Mizzium Transreliquat copies another artifact until end of turn.
#[test]
fn mizzium_transreliquat_copies_an_artifact() {
    let mut g = two_player_game();
    let relic = g.add_card_to_battlefield(0, catalog::mizzium_transreliquat());
    let other = g.add_card_to_battlefield(1, catalog::sol_ring());
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::ActivateAbility {
        card_id: relic,
        ability_index: 0,
        target: Some(Target::Permanent(other)),
        additional_targets: vec![],
        x_value: None, mode: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(relic).unwrap().id, relic);
    assert_eq!(g.battlefield_find(relic).unwrap().definition.name, "Sol Ring");
}

/// Killer Instinct cheats a revealed creature in with haste, then sacrifices it.
#[test]
fn killer_instinct_deploys_and_sacrifices_the_revealed_creature() {
    use crabomination::card::Keyword as K;
    use crabomination::game::types::TurnStep;
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::killer_instinct());
    for _ in 0..30 {
        g.add_card_to_library(0, catalog::forest());
        g.add_card_to_library(1, catalog::forest());
    }
    let creature = g.add_card_to_library(0, catalog::grizzly_bears());
    let top = g.players[0].library.len() - 1;
    g.players[0].library.swap(0, top);
    // Run to the controller's next upkeep.
    while !(g.active_player_idx == 0 && g.step == TurnStep::Upkeep && g.turn_number > 1) {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    assert!(g.battlefield_find(creature).is_some(), "put onto the battlefield");
    assert!(
        g.computed_permanent(creature).unwrap().keywords().contains(&K::Haste),
        "gained haste",
    );
    while g.step != TurnStep::End {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    assert!(g.battlefield_find(creature).is_none(), "sacrificed at the end step");
}

/// Sword of the Paruns' two anthems switch on with the host's tap state.
#[test]
fn sword_of_the_paruns_anthems_follow_the_host() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::sword_of_the_paruns());
    let host = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let other = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(sword).unwrap().attached_to = Some(host);
    // Host untapped → untapped creatures get +0/+2.
    let cp = g.computed_permanent(other).unwrap();
    assert_eq!((cp.power, cp.toughness), (2, 4));
    // Host tapped → tapped creatures get +2/+0 instead.
    g.battlefield_find_mut(host).unwrap().tapped = true;
    g.battlefield_find_mut(other).unwrap().tapped = true;
    let cp = g.computed_permanent(other).unwrap();
    assert_eq!((cp.power, cp.toughness), (4, 2));
}

/// Predatory Focus lets a blocked attacker hit the player anyway — its "may"
/// is answered once, as it resolves (the card's ruling).
#[test]
fn predatory_focus_assigns_damage_past_blockers() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::game::types::TurnStep;
    let mut g = two_player_game();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    let blocker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let focus = g.add_card_to_hand(0, catalog::predatory_focus());
    g.step = TurnStep::PreCombatMain;
    g.players[0].mana_pool.add(Color::Green, 2);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: focus, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear, target: AttackTarget::Player(1),
    }]))
    .expect("attack");
    drain_stack(&mut g);
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker, bear)])).expect("block");
    drain_stack(&mut g);
    let life = g.players[1].life;
    while g.step != TurnStep::CombatDamage {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.resolve_combat().expect("damage");
    assert_eq!(g.players[1].life, life - 2, "the whole 2 got through");
}

/// Moratorium Stone exiles a card out of a graveyard.
#[test]
fn moratorium_stone_exiles_a_graveyard_card() {
    let mut g = two_player_game();
    let stone = g.add_card_to_battlefield(0, catalog::moratorium_stone());
    let dead = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: stone,
        ability_index: 0,
        target: Some(Target::Permanent(dead)),
        additional_targets: vec![],
        x_value: None, mode: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == dead));
}

// ── Gap wave 9 (set closure) ─────────────────────────────────────────────────

/// Aetherplasm swaps itself for a creature from hand, already blocking.
#[test]
fn aetherplasm_swaps_itself_for_a_blocker_from_hand() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::game::types::{Attack, AttackTarget, TurnStep};
    let mut g = two_player_game();
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(attacker);
    let plasm = g.add_card_to_battlefield(1, catalog::aetherplasm());
    let reserve = g.add_card_to_hand(1, catalog::serra_angel());
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker,
        target: AttackTarget::Player(1),
    }]))
    .expect("attack");
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Bool(true),
        DecisionAnswer::Cards(vec![reserve]),
    ]));
    g.perform_action(GameAction::DeclareBlockers(vec![(plasm, attacker)]))
        .expect("block");
    drain_stack(&mut g);
    assert!(g.players[1].hand.iter().any(|c| c.id == plasm), "Aetherplasm bounced");
    assert!(
        g.battlefield_find(reserve).is_some_and(|c| c.controller == 1),
        "the Angel came down"
    );
    assert!(g.attackers_blocked_by(reserve).contains(&attacker), "and is blocking");
}

/// Djinn Illuminatus gives your instants and sorceries replicate for their
/// own mana cost.
#[test]
fn djinn_illuminatus_grants_replicate() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::djinn_illuminatus());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.perform_action(GameAction::CastSpellReplicate {
        card_id: bolt,
        times: 1,
        target: Some(crabomination::game::types::Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("replicate the Bolt once");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 14, "original plus one copy");
}

/// Ink-Treader Nephilim spreads a spell aimed only at it across the board.
#[test]
fn ink_treader_nephilim_copies_for_each_other_creature() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let ink = g.add_card_to_battlefield(0, catalog::ink_treader_nephilim());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Permanent(ink)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("bolt the Nephilim");
    drain_stack(&mut g);
    g.check_state_based_actions();
    assert!(g.battlefield_find(mine).is_none(), "the copy killed my Bear");
    assert!(g.battlefield_find(theirs).is_none(), "and theirs");
}

/// Mimeofacture pulls a duplicate of the target out of its controller's deck.
#[test]
fn mimeofacture_steals_a_copy_from_their_library() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let twin = g.add_card_to_library(1, catalog::grizzly_bears());
    g.add_card_to_library(1, catalog::forest());
    let spell = g.add_card_to_hand(0, catalog::mimeofacture());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(Target::Permanent(theirs)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(twin).map(|c| c.controller),
        Some(0),
        "the library copy came down under the caster"
    );
}

/// Shrieking Grotesque: "When this creature enters, if {B} was spent to cast
/// it, target player discards a card" — the half shipped missing beside its
/// Haunt (the `cnt` audit column, 2026-09-10).
#[test]
fn shrieking_grotesque_makes_a_player_discard_when_black_was_spent() {
    let mut g = two_player_game();
    g.add_card_to_hand(0, catalog::forest());
    g.add_card_to_hand(1, catalog::forest());
    g.step = crabomination::game::types::TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    let grotesque = g.add_card_to_hand(0, catalog::shrieking_grotesque());
    let cards = |g: &GameState| g.players[0].hand.len() + g.players[1].hand.len();
    let before = cards(&g) - 1;
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Black, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: grotesque, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast with {B} in the payment");
    drain_stack(&mut g);
    assert_eq!(cards(&g), before - 1, "black was spent: the targeted player discarded a card");
}
