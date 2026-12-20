//! Functionality tests for Ravnica: City of Guilds (RAV) gap cards.

use crabomination::card::Keyword;
use crabomination::catalog;
use crabomination::game::*;
use crabomination::mana::Color;

/// Barbarian Riftcutter sacrifices itself to destroy a land.
#[test]
fn barbarian_riftcutter_destroys_a_land() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let rift = g.add_card_to_battlefield(0, catalog::barbarian_riftcutter());
    g.clear_sickness(rift);
    let land = g.add_card_to_battlefield(1, catalog::forest());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: rift, ability_index: 0,
        target: Some(Target::Permanent(land)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("activate Riftcutter");
    drain_stack(&mut g);
    assert!(g.battlefield_find(land).is_none(), "target land destroyed");
    assert!(g.battlefield_find(rift).is_none(), "Riftcutter sacrificed as a cost");
}

/// Dromad Purebred gains its controller 1 life whenever it's dealt damage.
#[test]
fn dromad_purebred_gains_life_on_damage() {
    let mut g = two_player_game();
    let dromad = g.add_card_to_battlefield(0, catalog::dromad_purebred());
    let life0 = g.players[0].life;
    let mut evs = Vec::new();
    g.deal_damage_to_from(
        crabomination::game::effects::EntityRef::Permanent(dromad), 3, None, &mut evs);
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life0 + 1, "gained 1 life (once) from being dealt damage");
}

/// Gate Hound grants your creatures vigilance only while it's enchanted.
#[test]
fn gate_hound_team_vigilance_while_enchanted() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let hound = g.add_card_to_battlefield(0, catalog::gate_hound());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(!g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Vigilance),
        "no vigilance while unenchanted");
    // Enchant the hound with an aura (Pacifism), turning on the static.
    let pacifism = g.add_card_to_hand(0, catalog::pacifism());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: pacifism, target: Some(Target::Permanent(hound)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("attach aura to Gate Hound");
    drain_stack(&mut g);
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&Keyword::Vigilance),
        "your creatures gain vigilance while Gate Hound is enchanted");
}

// ─── Ravnica-block gap cards (gaps) ─────────────────────────────────────────

/// The guild bounce-lands enter tapped, bounce a land, and tap for two colors.
#[test]
fn bounce_land_enters_tapped_and_bounces() {
    let mut g = two_player_game();
    let forest = g.add_card_to_battlefield(0, catalog::forest());
    g.move_card_to_battlefield_for_test(0, catalog::dimir_aqueduct());
    drain_stack(&mut g);
    let aqueduct = g.battlefield.iter().find(|c| c.definition.name == "Dimir Aqueduct").unwrap();
    assert!(aqueduct.tapped, "enters tapped");
    assert!(g.players[0].hand.iter().any(|c| c.id == forest), "returned a land to hand");
}

/// CR 115.10 — "return a land you control" doesn't target, so it's chosen
/// as it resolves:
/// with no other land, the Aqueduct returns itself.
#[test]
fn bounce_land_with_no_other_land_returns_itself() {
    let mut g = two_player_game();
    g.move_card_to_battlefield_for_test(0, catalog::dimir_aqueduct());
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Dimir Aqueduct"));
}

/// Benevolent Ancestor's tap prevents the next 1 damage to a chosen target.
#[test]
fn benevolent_ancestor_prevents_one_damage() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let anc = g.add_card_to_battlefield(0, catalog::benevolent_ancestor());
    g.clear_sickness(anc);
    g.perform_action(GameAction::ActivateAbility {
        card_id: anc, ability_index: 0,
        target: Some(Target::Player(0)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("activate prevention");
    drain_stack(&mut g);
    let life0 = g.players[0].life;
    let mut evs = Vec::new();
    g.deal_damage_to_from(crabomination::game::effects::EntityRef::Player(0), 3, None, &mut evs);
    assert_eq!(g.players[0].life, life0 - 2, "1 of the 3 damage was prevented");
}

/// Carrion Howler pumps +2/-1 for each life paid.
#[test]
fn carrion_howler_pump() {
    let mut g = two_player_game();
    let howler = g.add_card_to_battlefield(0, catalog::carrion_howler());
    g.clear_sickness(howler);
    g.perform_action(GameAction::ActivateAbility {
        card_id: howler, ability_index: 0,
        target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("pay 1 life to pump");
    drain_stack(&mut g);
    let c = g.computed_permanent(howler).unwrap();
    assert_eq!((c.power, c.toughness), (4, 1), "+2/-1 applied");
    assert_eq!(g.players[0].life, 19, "paid 1 life");
}

/// Conclave Phalanx gains life for each creature you control on entry.
#[test]
fn conclave_phalanx_gains_life_per_creature() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let life0 = g.players[0].life;
    g.move_card_to_battlefield_for_test(0, catalog::conclave_phalanx());
    drain_stack(&mut g);
    // 1 bear + Phalanx itself = 2 creatures → gain 2.
    assert_eq!(g.players[0].life, life0 + 2, "gained life per creature controlled");
}

/// Dogpile deals damage equal to your attacking creatures.
#[test]
fn dogpile_scales_with_attackers() {
    use crabomination::game::types::{Attack, AttackTarget, Target};
    let mut g = two_player_game();
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(a);
    g.clear_sickness(b);
    g.active_player_idx = 0;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.declare_attackers(vec![
        Attack { attacker: a, target: AttackTarget::Player(1) },
        Attack { attacker: b, target: AttackTarget::Player(1) },
    ]).expect("declare two attackers");
    let dogpile = g.add_card_to_hand(0, catalog::dogpile());
    g.players[0].mana_pool.add_colorless(3);
    g.players[0].mana_pool.add(Color::Red, 1);
    let foe_life = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: dogpile, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Dogpile");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, foe_life - 2, "2 damage for two attackers");
}

/// Dimir Cutpurse's combat damage makes the player discard and draws for you.
#[test]
fn dimir_cutpurse_discard_and_draw() {
    use crabomination::game::types::{Attack, AttackTarget, TurnStep};
    let mut g = two_player_game();
    let cut = g.add_card_to_battlefield(0, catalog::dimir_cutpurse());
    g.clear_sickness(cut);
    g.add_card_to_hand(1, catalog::forest());
    g.add_card_to_library(0, catalog::island());
    let h1 = g.players[1].hand.len();
    let h0 = g.players[0].hand.len();
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: cut, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    while g.step != TurnStep::CombatDamage {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
    g.resolve_combat().expect("combat damage");
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), h1 - 1, "opponent discarded");
    assert_eq!(g.players[0].hand.len(), h0 + 1, "you drew");
}

/// Clinging Darkness saps the enchanted creature -4/-1.
#[test]
fn clinging_darkness_weakens() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::craw_wurm()); // 6/4
    let aura = g.add_card_to_hand(0, catalog::clinging_darkness());
    g.players[0].mana_pool.add_colorless(1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: aura, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("attach Clinging Darkness");
    drain_stack(&mut g);
    let c = g.computed_permanent(bear).unwrap();
    assert_eq!((c.power, c.toughness), (2, 3), "-4/-1 applied");
}

/// Consult the Necrosages' draw mode gives the target player two cards.
#[test]
fn consult_necrosages_draw_mode() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::island());
    g.add_card_to_library(0, catalog::island());
    let consult = g.add_card_to_hand(0, catalog::consult_the_necrosages());
    g.players[0].mana_pool.add_colorless(1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    let h0 = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: consult, target: Some(Target::Player(0)),
        additional_targets: vec![], mode: Some(0), x_value: None,
    }).expect("cast Consult in draw mode");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), h0 - 1 + 2, "drew two (net +1 after casting)");
}

/// Caregiver sacrifices a creature to set up a 1-damage prevention shield.
#[test]
fn caregiver_prevents_one_damage() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let cg = g.add_card_to_battlefield(0, catalog::caregiver());
    g.clear_sickness(cg);
    g.add_card_to_battlefield(0, catalog::grizzly_bears()); // sac fodder
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: cg, ability_index: 0,
        target: Some(Target::Player(0)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("activate Caregiver");
    drain_stack(&mut g);
    let life0 = g.players[0].life;
    let mut evs = Vec::new();
    g.deal_damage_to_from(crabomination::game::effects::EntityRef::Player(0), 2, None, &mut evs);
    assert_eq!(g.players[0].life, life0 - 1, "1 of the 2 damage prevented");
}

/// Cerulean Sphinx shuffles itself back into its owner's library.
#[test]
fn cerulean_sphinx_shuffles_self_away() {
    let mut g = two_player_game();
    let sphinx = g.add_card_to_battlefield(0, catalog::cerulean_sphinx());
    g.clear_sickness(sphinx);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: sphinx, ability_index: 0,
        target: None, additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("activate shuffle");
    drain_stack(&mut g);
    assert!(g.battlefield_find(sphinx).is_none(), "Sphinx left the battlefield");
    assert!(g.players[0].library.iter().any(|c| c.id == sphinx), "back in the library");
}

/// Drooling Groodion buffs one creature and shrinks another.
#[test]
fn drooling_groodion_split_pump() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let groo = g.add_card_to_battlefield(0, catalog::drooling_groodion());
    g.clear_sickness(groo);
    g.add_card_to_battlefield(0, catalog::grizzly_bears()); // sac fodder
    let mine = g.add_card_to_battlefield(0, catalog::craw_wurm()); // 6/4
    let theirs = g.add_card_to_battlefield(1, catalog::craw_wurm()); // 6/4
    g.players[0].mana_pool.add_colorless(2);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: groo, ability_index: 0,
        target: Some(Target::Permanent(mine)),
        additional_targets: vec![Target::Permanent(theirs)], x_value: None, mode: None,
    }).expect("activate Groodion");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(mine).map(|c| (c.power, c.toughness)), Some((8, 6)), "+2/+2");
    assert_eq!(g.computed_permanent(theirs).map(|c| (c.power, c.toughness)), Some((4, 2)), "-2/-2");
}

/// Dryad's Caress gains life per creature and untaps your team when {W} was spent.
#[test]
fn dryads_caress_lifegain_and_white_untap() {
    let mut g = two_player_game();
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(mine).unwrap().tapped = true;
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let caress = g.add_card_to_hand(0, catalog::dryads_caress());
    // Pay the {4} generic with white mana so {W} counts as spent.
    g.players[0].mana_pool.add(Color::White, 4);
    g.players[0].mana_pool.add(Color::Green, 2);
    let life0 = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: caress, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Dryad's Caress paying white");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life0 + 2, "gained 1 per creature on the battlefield");
    assert!(!g.battlefield_find(mine).unwrap().tapped, "white spent -> untapped your creatures");
}

/// Empty the Catacombs returns every graveyard creature to its owner's hand.
#[test]
fn empty_the_catacombs_returns_all() {
    let mut g = two_player_game();
    let a = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let b = g.add_card_to_graveyard(1, catalog::craw_wurm());
    g.add_card_to_graveyard(0, catalog::lightning_bolt()); // a noncreature stays
    let spell = g.add_card_to_hand(0, catalog::empty_the_catacombs());
    g.players[0].mana_pool.add_colorless(3);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast Empty the Catacombs");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == a), "your creature returned");
    assert!(g.players[1].hand.iter().any(|c| c.id == b), "their creature returned");
    assert!(g.players[0].graveyard.iter().any(|c| c.definition.name == "Lightning Bolt"),
        "the noncreature card stayed in the graveyard");
}

/// Conclave's Blessing grants +0/+2 for each OTHER creature you control.
#[test]
fn conclaves_blessing_scales_toughness() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let host = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let aura = g.add_card_to_hand(0, catalog::conclaves_blessing());
    g.players[0].mana_pool.add_colorless(3);
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: aura, target: Some(Target::Permanent(host)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("attach Conclave's Blessing");
    drain_stack(&mut g);
    // Two other creatures you control → +0/+4 (the host doesn't count itself).
    assert_eq!(g.computed_permanent(host).map(|c| c.toughness), Some(6), "+2 toughness per other creature");
}

/// Cackling Imp's tap ability drains a target player 1 life.
#[test]
fn cackling_imp_drains_a_life() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let imp = g.add_card_to_battlefield(0, catalog::cackling_imp());
    g.clear_sickness(imp);
    let foe_life = g.players[1].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: imp, ability_index: 0,
        target: Some(Target::Player(1)), additional_targets: Vec::new(), x_value: None, mode: None,
    }).expect("activate Cackling Imp");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, foe_life - 1, "target player lost 1 life");
    assert!(g.battlefield_find(imp).unwrap().tapped, "tapped as the cost");
}

// ── RAV gap wave 2 ───────────────────────────────────────────────────────────

/// Greater Forgeling pumps +3/-3 until end of turn.
#[test]
fn greater_forgeling_pumps() {
    let mut g = two_player_game();
    let f = g.add_card_to_battlefield(0, catalog::greater_forgeling());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: f, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("pump");
    drain_stack(&mut g);
    let cp = g.computed_permanent(f).unwrap();
    assert_eq!((cp.power, cp.toughness), (6, 1), "3/4 → 6/1 after +3/-3");
}

/// Centaur Safeguard's death trigger gains 3 life when accepted.
#[test]
fn centaur_safeguard_gains_on_death() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let c = g.add_card_to_battlefield(0, catalog::centaur_safeguard());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let life0 = g.players[0].life;
    g.battlefield_find_mut(c).unwrap().damage = 1; // lethal vs 3/1
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life0 + 3, "gained 3 on death");
}

/// Blazing Archon — creatures can't attack the player who controls it.
#[test]
fn blazing_archon_bars_attacks() {
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::blazing_archon()); // P0 is protected
    g.active_player_idx = 1;
    let attacker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(attacker);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    let res = g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(0),
    }]));
    assert!(res.is_err(), "the attack is barred by Blazing Archon");
}

/// Sell-Sword Brute deals 2 to its controller when it dies.
#[test]
fn sell_sword_brute_burns_controller_on_death() {
    let mut g = two_player_game();
    let brute = g.add_card_to_battlefield(0, catalog::sell_sword_brute());
    let life0 = g.players[0].life;
    g.battlefield_find_mut(brute).unwrap().damage = 2;
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life0 - 2, "controller took 2 on death");
}

/// Infectious Host drains a target player 2 when it dies.
#[test]
fn infectious_host_drains_on_death() {
    let mut g = two_player_game();
    let host = g.add_card_to_battlefield(0, catalog::infectious_host());
    let life1 = g.players[1].life;
    g.battlefield_find_mut(host).unwrap().damage = 1;
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life1 - 2, "target player lost 2");
}

/// Roofstalker Wight grants itself flying until end of turn.
#[test]
fn roofstalker_wight_grants_flying() {
    let mut g = two_player_game();
    let w = g.add_card_to_battlefield(0, catalog::roofstalker_wight());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    assert!(!g.computed_permanent(w).unwrap().keywords().contains(&Keyword::Flying));
    g.perform_action(GameAction::ActivateAbility {
        card_id: w, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("grant flying");
    drain_stack(&mut g);
    assert!(g.computed_permanent(w).unwrap().keywords().contains(&Keyword::Flying), "has flying now");
}

/// Sewerdreg sacrifices itself to exile a card from a graveyard.
#[test]
fn sewerdreg_exiles_a_graveyard_card() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let dreg = g.add_card_to_battlefield(0, catalog::sewerdreg());
    let corpse = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    g.perform_action(GameAction::ActivateAbility {
        card_id: dreg, ability_index: 0,
        target: Some(Target::Permanent(corpse)), additional_targets: vec![], x_value: None, mode: None,
    }).expect("sac to exile");
    drain_stack(&mut g);
    assert!(g.battlefield_find(dreg).is_none(), "Sewerdreg sacrificed");
    assert!(g.exile.iter().any(|c| c.id == corpse), "graveyard card exiled");
    assert!(!g.players[1].graveyard.iter().any(|c| c.id == corpse));
}

/// Loxodon Gatekeeper taps opponents' permanents as they enter.
#[test]
fn loxodon_gatekeeper_taps_opponents() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::loxodon_gatekeeper());
    let foe = g.move_card_to_battlefield_for_test(1, catalog::grizzly_bears());
    drain_stack(&mut g);
    assert!(g.battlefield_find(foe).unwrap().tapped, "opponent's creature entered tapped");
}

/// Oathsworn Giant gives other creatures you control +0/+2 and vigilance.
#[test]
fn oathsworn_giant_team_buff() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::oathsworn_giant());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!((cp.power, cp.toughness), (2, 4), "+0/+2 anthem");
    assert!(cp.keywords().contains(&Keyword::Vigilance), "granted vigilance");
}

/// Moroii's upkeep trigger costs its controller 1 life.
#[test]
fn moroii_upkeep_life_loss() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::moroii());
    let life0 = g.players[0].life;
    g.active_player_idx = 0;
    g.step = TurnStep::Untap;
    while g.step != TurnStep::Upkeep {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life0 - 1, "lost 1 on upkeep");
}

/// Keening Banshee shrinks a creature -2/-2 on entry.
#[test]
fn keening_banshee_shrinks_on_etb() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let banshee = g.add_card_to_hand(0, catalog::keening_banshee());
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastSpell {
        card_id: banshee, target: Some(Target::Permanent(bear)),
        additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast banshee");
    drain_stack(&mut g);
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    assert!(g.battlefield_find(bear).is_none(), "2/2 became 0/0 and died");
}

/// Primordial Sage lets you draw when you cast a creature spell.
#[test]
fn primordial_sage_draws_on_creature_cast() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::primordial_sage());
    g.add_card_to_library(0, catalog::forest());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 2);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let hand_before = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast bear");
    drain_stack(&mut g);
    // Cast the bear (-1 from hand) then drew 1 → net same hand size.
    assert_eq!(g.players[0].hand.len(), hand_before, "drew a card off the creature cast");
}

/// Junktroller tucks a graveyard card to the bottom of its owner's library.
#[test]
fn junktroller_tucks_graveyard_card() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let troll = g.add_card_to_battlefield(0, catalog::junktroller());
    g.clear_sickness(troll);
    let corpse = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    g.perform_action(GameAction::ActivateAbility {
        card_id: troll, ability_index: 0,
        target: Some(Target::Permanent(corpse)), additional_targets: vec![], x_value: None, mode: None,
    }).expect("tuck");
    drain_stack(&mut g);
    assert!(!g.players[1].graveyard.iter().any(|c| c.id == corpse), "left the graveyard");
    assert!(g.players[1].library.iter().any(|c| c.id == corpse), "on the bottom of library");
}

/// Lore Broker wheels one card for every player.
#[test]
fn lore_broker_each_player_loots() {
    let mut g = two_player_game();
    let broker = g.add_card_to_battlefield(0, catalog::lore_broker());
    g.clear_sickness(broker);
    for p in 0..2 {
        g.add_card_to_hand(p, catalog::grizzly_bears()); // a card to discard
        g.add_card_to_library(p, catalog::forest()); // a card to draw
    }
    let (h0, h1) = (g.players[0].hand.len(), g.players[1].hand.len());
    g.perform_action(GameAction::ActivateAbility {
        card_id: broker, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("wheel");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), h0, "P0 drew one, discarded one");
    assert_eq!(g.players[1].hand.len(), h1, "P1 drew one, discarded one");
}

// ── Hunted cycle (gap wave 4) ────────────────────────────────────────────────

/// Hunted Lammasu's ETB gives a *target opponent* a 4/4 Horror token.
#[test]
fn hunted_lammasu_gifts_opponent_a_horror() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let etb = catalog::hunted_lammasu().triggered_abilities[0].effect.clone();
    let mut ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    ctx.targets = vec![Target::Player(1)];
    let evs = g.resolve_effect(&etb, &ctx).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    let horrors: Vec<_> = g.battlefield.iter()
        .filter(|c| c.controller == 1 && c.definition.name == "Horror").collect();
    assert_eq!(horrors.len(), 1, "opponent got one 4/4 Horror");
    assert_eq!((horrors[0].definition.power, horrors[0].definition.toughness), (4, 4));
}

/// Hunted Horror's ETB gives the opponent two 3/3 Centaurs with protection from black.
#[test]
fn hunted_horror_centaurs_have_pro_black() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let etb = catalog::hunted_horror().triggered_abilities[0].effect.clone();
    let mut ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    ctx.targets = vec![Target::Player(1)];
    let evs = g.resolve_effect(&etb, &ctx).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    let centaurs: Vec<_> = g.battlefield.iter()
        .filter(|c| c.controller == 1 && c.definition.name == "Centaur").collect();
    assert_eq!(centaurs.len(), 2, "two Centaur tokens");
    assert!(centaurs[0].definition.keywords.contains(&Keyword::Protection(Color::Black)),
        "pro-black");
}

/// Hunted Troll can regenerate itself for {G}.
#[test]
fn hunted_troll_regenerates() {
    let mut g = two_player_game();
    let troll = g.add_card_to_battlefield(0, catalog::hunted_troll());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: troll, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("regen shield");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(troll).unwrap().regeneration_shields, 1,
        "{{G}} stamps a regeneration shield");
}

/// Stoneshaker Shaman makes the active player sacrifice an untapped land at
/// each end step.
#[test]
fn stoneshaker_shaman_eats_a_land_each_end_step() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::stoneshaker_shaman());
    let land = g.add_card_to_battlefield(0, catalog::forest()); // untapped
    g.active_player_idx = 0;
    g.step = TurnStep::PostCombatMain;
    while g.step != TurnStep::End {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    assert!(g.battlefield_find(land).is_none(), "the untapped land was sacrificed");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == land), "it's in the graveyard");
}

/// Boros Fury-Shield burns the creature's controller for its power when {R} was
/// spent to cast it.
#[test]
fn boros_fury_shield_burns_when_red_spent() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    // Player 1 attacks with a 2/2.
    g.active_player_idx = 1;
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(bear);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear, target: AttackTarget::Player(0),
    }])).expect("attack");
    // Player 0 responds with Fury-Shield, paying the two generic with red.
    g.priority.player_with_priority = 0;
    let shield = g.add_card_to_hand(0, catalog::boros_fury_shield());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add(Color::Red, 2);
    let p1_life = g.players[1].life;
    g.perform_action(GameAction::CastSpell {
        card_id: shield, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast fury-shield");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, p1_life - 2, "dealt power (2) to the creature's controller");
}

/// Siege of Towers animates a Mountain into a 3/1 that's still a land.
#[test]
fn siege_of_towers_animates_a_mountain() {
    use crabomination::card::CardType;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let mtn = g.add_card_to_battlefield(0, catalog::mountain());
    let mut ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    ctx.targets = vec![Target::Permanent(mtn)];
    let def = catalog::siege_of_towers();
    let evs = g.resolve_effect(&def.effect, &ctx).unwrap();
    g.dispatch_triggers_for_events(&evs);
    let cp = g.computed_permanent(mtn).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 1), "becomes a 3/1");
    assert!(cp.card_types().contains(&CardType::Creature), "now a creature");
    assert!(cp.card_types().contains(&CardType::Land), "still a land");
}

/// Flow of Ideas draws one card per Island you control.
#[test]
fn flow_of_ideas_draws_per_island() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_battlefield(0, catalog::island()); }
    for _ in 0..5 { g.add_card_to_library(0, catalog::forest()); }
    let h0 = g.players[0].hand.len();
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(&catalog::flow_of_ideas().effect, &ctx).unwrap();
    assert_eq!(g.players[0].hand.len(), h0 + 3, "drew a card per Island (3)");
}

/// Hour of Reckoning destroys nontoken creatures but spares tokens.
#[test]
fn hour_of_reckoning_spares_tokens() {
    use crabomination::card::{CardType, TokenDefinition};
    let mut g = two_player_game();
    let real = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let token_def = TokenDefinition {
        name: "Soldier".into(), power: 1, toughness: 1,
        card_types: vec![CardType::Creature], ..Default::default()
    };
    let token = g.add_token_to_battlefield(0, &token_def);
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    let evs = g.resolve_effect(&catalog::hour_of_reckoning().effect, &ctx).unwrap();
    g.dispatch_triggers_for_events(&evs);
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    assert!(g.battlefield_find(real).is_none(), "nontoken creature destroyed");
    assert!(g.battlefield_find(token).is_some(), "token spared");
}

// ── RAV gap wave 6 (gaps6.rs) ────────────────────────────────────────────────

/// Hammerfist Giant taps to deal 4 to each non-flyer and each player.
#[test]
fn hammerfist_giant_sweeps_grounded_and_players() {
    let mut g = two_player_game();
    let giant = g.add_card_to_battlefield(0, catalog::hammerfist_giant());
    let ground = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    let flyer = g.add_card_to_battlefield(1, catalog::serra_angel()); // flying
    g.clear_sickness(giant);
    let foe_life = g.players[1].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: giant, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("tap sweep");
    drain_stack(&mut g);
    assert!(g.battlefield_find(ground).is_none(), "grounded creature took 4, died");
    assert_eq!(g.battlefield_find(flyer).unwrap().damage, 0, "flyer untouched");
    assert_eq!(g.players[1].life, foe_life - 4, "each player took 4");
}

/// Blockbuster sacrifices for 3 damage to each tapped creature and each player.
#[test]
fn blockbuster_hits_tapped_creatures_and_players() {
    let mut g = two_player_game();
    let bb = g.add_card_to_battlefield(0, catalog::blockbuster());
    let tapped = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let untapped = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(tapped).unwrap().tapped = true;
    g.players[0].mana_pool.add_colorless(1);
    g.players[0].mana_pool.add(Color::Red, 1);
    let foe_life = g.players[1].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: bb, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("sac blast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bb).is_none(), "enchantment sacrificed");
    assert!(g.battlefield_find(tapped).is_none(), "tapped creature took 3, died");
    assert_eq!(g.battlefield_find(untapped).unwrap().damage, 0, "untapped untouched");
    assert_eq!(g.players[1].life, foe_life - 3, "each player took 3");
}

/// Flight of Fancy draws two on entry and grants the host flying.
#[test]
fn flight_of_fancy_draws_and_grants_flying() {
    let mut g = two_player_game();
    let host = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for _ in 0..2 { g.add_card_to_library(0, catalog::forest()); }
    let hand = g.players[0].hand.len();
    // Aura attached to the host grants it flying (equip bonus).
    let aura = g.add_card_to_battlefield(0, catalog::flight_of_fancy());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
    assert!(g.computed_permanent(host).unwrap().keywords().contains(&Keyword::Flying),
        "host has flying");
    // Its ETB trigger draws two cards.
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    let etb = &catalog::flight_of_fancy().triggered_abilities[0].effect;
    g.resolve_effect(etb, &ctx).unwrap();
    assert_eq!(g.players[0].hand.len(), hand + 2, "ETB drew two");
}

/// Dimir House Guard has fear and regenerates by sacrificing a creature.
#[test]
fn dimir_house_guard_fear_and_regenerate() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let guard = g.add_card_to_battlefield(0, catalog::dimir_house_guard());
    let fodder = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(g.battlefield_find(guard).unwrap().definition.keywords.contains(&Keyword::Fear));
    g.perform_action(GameAction::ActivateAbility {
        card_id: guard, ability_index: 0, target: None,
        additional_targets: vec![Target::Permanent(fodder)], x_value: None, mode: None,
    }).expect("regenerate");
    drain_stack(&mut g);
    assert!(g.battlefield_find(fodder).is_none(), "creature sacrificed");
    assert!(g.battlefield_find(guard).unwrap().regeneration_shields >= 1, "regen shield up");
}

/// Ethereal Usher makes a target creature unblockable until end of turn.
#[test]
fn ethereal_usher_grants_unblockable() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let usher = g.add_card_to_battlefield(0, catalog::ethereal_usher());
    let ally = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(usher);
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: usher, ability_index: 0, target: Some(Target::Permanent(ally)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("grant unblockable");
    drain_stack(&mut g);
    assert!(g.computed_permanent(ally).unwrap().keywords().contains(&Keyword::Unblockable));
}

/// Viashino Fangtail taps to ping any target for 1.
#[test]
fn viashino_fangtail_pings() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let fang = g.add_card_to_battlefield(0, catalog::viashino_fangtail());
    g.clear_sickness(fang);
    let life = g.players[1].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: fang, ability_index: 0, target: Some(Target::Player(1)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("ping");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 1, "pinged for 1");
}

/// Undercity Shade pumps itself +1/+1 for {B}.
#[test]
fn undercity_shade_pumps() {
    let mut g = two_player_game();
    let shade = g.add_card_to_battlefield(0, catalog::undercity_shade());
    assert!(shade_is_fearsome(&g, shade));
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: shade, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("shade pump");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(shade).unwrap().power, 2, "+1/+1");
}

fn shade_is_fearsome(g: &GameState, id: crabomination::game::CardId) -> bool {
    g.battlefield_find(id).unwrap().definition.keywords.contains(&Keyword::Fear)
}

/// Viashino Slasher trades toughness for power (+1/-1).
#[test]
fn viashino_slasher_pumps_lopsided() {
    let mut g = two_player_game();
    let slasher = g.add_card_to_battlefield(0, catalog::viashino_slasher());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: slasher, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("slasher pump");
    drain_stack(&mut g);
    let cp = g.computed_permanent(slasher).unwrap();
    assert_eq!((cp.power, cp.toughness), (2, 1), "+1/-1");
}

/// Tattered Drake regenerates for {B}.
#[test]
fn tattered_drake_regenerates() {
    let mut g = two_player_game();
    let drake = g.add_card_to_battlefield(0, catalog::tattered_drake());
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: drake, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("regen");
    drain_stack(&mut g);
    assert!(g.battlefield_find(drake).unwrap().regeneration_shields >= 1);
}

/// Surveilling Sprite draws a card when it dies (opting in).
#[test]
fn surveilling_sprite_dies_draw() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let sprite = g.add_card_to_battlefield(0, catalog::surveilling_sprite());
    g.add_card_to_library(0, catalog::forest());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let hand = g.players[0].hand.len();
    g.battlefield_find_mut(sprite).unwrap().damage = 5;
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1, "drew on death");
}

/// Zephyr Spirit bounces itself to hand when it blocks.
#[test]
fn zephyr_spirit_returns_on_block() {
    use crabomination::game::types::{Attack, AttackTarget, TurnStep};
    let mut g = two_player_game();
    // CR 103.8a — only turn 1's draw is skipped; stock both libraries so
    // crossing a turn boundary doesn't deck anyone.
    for seat in 0..2 {
        for _ in 0..5 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    // P1 attacks; P0's Zephyr Spirit blocks and returns to hand.
    let spirit = g.add_card_to_battlefield(0, catalog::zephyr_spirit());
    let attacker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(attacker);
    // Hand P1 the turn.
    while g.active_player_idx == 0 {
        g.perform_action(GameAction::PassPriority).expect("pass to P1 turn");
    }
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("advance to attacks");
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(0),
    }])).expect("P1 attacks");
    drain_stack(&mut g);
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("advance to blocks");
    }
    g.perform_action(GameAction::DeclareBlockers(vec![(spirit, attacker)])).expect("block");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == spirit), "returned to hand on block");
}

/// Cyclopean Snare taps a creature and bounces itself to hand.
#[test]
fn cyclopean_snare_taps_and_returns() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let snare = g.add_card_to_battlefield(0, catalog::cyclopean_snare());
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::ActivateAbility {
        card_id: snare, ability_index: 0, target: Some(Target::Permanent(foe)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("snare");
    drain_stack(&mut g);
    assert!(g.battlefield_find(foe).unwrap().tapped, "target tapped");
    assert!(g.players[0].hand.iter().any(|c| c.id == snare), "snare returned to hand");
}

/// Festival of the Guildpact prevents the next X damage to you and cantrips.
#[test]
fn festival_prevents_x_and_draws() {
    let mut g = two_player_game();
    g.add_card_to_library(0, catalog::forest());
    let hand = g.players[0].hand.len();
    // Cast with X = 3.
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 3);
    g.resolve_effect(&catalog::festival_of_the_guildpact().effect, &ctx).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), hand + 1, "cantrip drew");
    // Now deal 5 to player 0; only 2 should land (3 prevented).
    let life = g.players[0].life;
    let dctx = crabomination::game::effects::EffectContext::for_spell(1, None, 0, 0);
    let mut dctx2 = dctx.clone();
    dctx2.targets = vec![crabomination::game::types::Target::Player(0)];
    g.resolve_effect(&crabomination::effect::Effect::DealDamage {
        to: crabomination::effect::Selector::Target(0),
        amount: crabomination::effect::Value::Const(5),
    }, &dctx2).unwrap();
    assert_eq!(g.players[0].life, life - 2, "3 of the 5 prevented");
}

/// War-Torch Goblin sacrifices to deal 2 to a blocking creature.
#[test]
fn war_torch_goblin_burns_blocker() {
    use crabomination::game::types::{Attack, AttackTarget, Target, TurnStep};
    let mut g = two_player_game();
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let goblin = g.add_card_to_battlefield(0, catalog::war_torch_goblin());
    let blocker = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    g.clear_sickness(attacker);
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("advance to attacks");
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("advance to blocks");
    }
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker, attacker)])).expect("block");
    drain_stack(&mut g);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: goblin, ability_index: 0, target: Some(Target::Permanent(blocker)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("torch the blocker");
    drain_stack(&mut g);
    assert!(g.battlefield_find(blocker).is_none(), "2/2 blocker took 2 and died");
}

/// Votary of the Conclave regenerates for {2}{G}.
#[test]
fn votary_regenerates() {
    let mut g = two_player_game();
    let v = g.add_card_to_battlefield(0, catalog::votary_of_the_conclave());
    g.players[0].mana_pool.add_colorless(2);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: v, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("regen");
    drain_stack(&mut g);
    assert!(g.battlefield_find(v).unwrap().regeneration_shields >= 1);
}

/// Torpid Moloch sheds defender by sacrificing three lands.
#[test]
fn torpid_moloch_sheds_defender() {
    let mut g = two_player_game();
    let moloch = g.add_card_to_battlefield(0, catalog::torpid_moloch());
    let lands: Vec<_> = (0..3).map(|_| g.add_card_to_battlefield(0, catalog::forest())).collect();
    assert!(g.computed_permanent(moloch).unwrap().keywords().contains(&Keyword::Defender));
    g.perform_action(GameAction::ActivateAbility {
        card_id: moloch, ability_index: 0, target: None,
        additional_targets: lands.iter().map(|&l| Target::Permanent(l)).collect(), x_value: None, mode: None,
    }).expect("sac 3 lands");
    drain_stack(&mut g);
    assert!(!g.computed_permanent(moloch).unwrap().keywords().contains(&Keyword::Defender),
        "lost defender this turn");
}

/// Psychic Drain mills the target X and gains you X life.
#[test]
fn psychic_drain_mills_and_gains() {
    let mut g = two_player_game();
    for _ in 0..5 { g.add_card_to_library(1, catalog::forest()); }
    let gy0 = g.players[1].graveyard.len();
    let life = g.players[0].life;
    let mut ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 3);
    ctx.targets = vec![Target::Player(1)];
    g.resolve_effect(&catalog::psychic_drain().effect, &ctx).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.players[1].graveyard.len(), gy0 + 3, "milled 3");
    assert_eq!(g.players[0].life, life + 3, "gained 3");
}

/// Rolling Spoil destroys a target land.
#[test]
fn rolling_spoil_destroys_land() {
    let mut g = two_player_game();
    let land = g.add_card_to_battlefield(1, catalog::forest());
    resolve_spell_r(&mut g, catalog::rolling_spoil(), vec![Target::Permanent(land)]);
    assert!(g.battlefield_find(land).is_none(), "land destroyed");
}

/// Quickchange is a cantrip that recolors a creature.
#[test]
fn quickchange_cantrips() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::island());
    let hand = g.players[0].hand.len();
    resolve_spell_r(&mut g, catalog::quickchange(), vec![Target::Permanent(bear)]);
    assert_eq!(g.players[0].hand.len(), hand + 1, "drew a card");
}

/// Ursapine pumps a target creature +1/+1.
#[test]
fn ursapine_pumps_target() {
    let mut g = two_player_game();
    let pine = g.add_card_to_battlefield(0, catalog::ursapine());
    let ally = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: pine, ability_index: 0, target: Some(Target::Permanent(ally)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("pump");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(ally).unwrap().power, 3, "+1/+1");
}

/// Tidewater Minion untaps a target permanent.
#[test]
fn tidewater_minion_untaps() {
    let mut g = two_player_game();
    let minion = g.add_card_to_battlefield(0, catalog::tidewater_minion());
    let land = g.add_card_to_battlefield(0, catalog::forest());
    g.battlefield_find_mut(land).unwrap().tapped = true;
    g.clear_sickness(minion);
    g.perform_action(GameAction::ActivateAbility {
        card_id: minion, ability_index: 1, target: Some(Target::Permanent(land)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("untap");
    drain_stack(&mut g);
    assert!(!g.battlefield_find(land).unwrap().tapped, "target untapped");
}

/// Twisted Justice edicts the target and draws for the sacrificed power.
#[test]
fn twisted_justice_edict_and_draw() {
    let mut g = two_player_game();
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // 2/2
    for _ in 0..3 { g.add_card_to_library(0, catalog::island()); }
    let hand = g.players[0].hand.len();
    resolve_spell_r(&mut g, catalog::twisted_justice(), vec![Target::Player(1)]);
    assert!(g.battlefield_find(foe).is_none(), "opponent sacrificed its creature");
    assert_eq!(g.players[0].hand.len(), hand + 2, "drew for its power (2)");
}

/// Strands of Undeath's ETB makes the target discard two.
#[test]
fn strands_of_undeath_etb_discard() {
    let mut g = two_player_game();
    for _ in 0..2 { g.add_card_to_hand(1, catalog::forest()); }
    let etb = &catalog::strands_of_undeath().triggered_abilities[0].effect;
    let mut ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    ctx.targets = vec![Target::Player(1)];
    g.resolve_effect(etb, &ctx).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.players[1].hand.len(), 0, "discarded two");
}

fn resolve_spell_r(g: &mut GameState, def: crabomination::card::CardDefinition, targets: Vec<Target>) {
    let mut ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    ctx.targets = targets;
    let events = g.resolve_effect(&def.effect, &ctx).unwrap();
    g.dispatch_triggers_for_events(&events);
    drain_stack(g);
}

// ── gap wave 8 ───────────────────────────────────────────────────────────────

use crabomination::game::types::Target;

/// Surge of Zeal's Radiance grants haste to the target and every creature
/// that shares a color with it.
#[test]
fn surge_of_zeal_radiance_grants_haste() {
    let mut g = two_player_game();
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // green
    let b = g.add_card_to_battlefield(0, catalog::llanowar_elves()); // green
    let w = g.add_card_to_battlefield(0, catalog::savannah_lions()); // white, off-color
    resolve_spell_r(&mut g, catalog::surge_of_zeal(), vec![Target::Permanent(a)]);
    assert!(g.computed_permanent(a).unwrap().keywords().contains(&Keyword::Haste));
    assert!(g.computed_permanent(b).unwrap().keywords().contains(&Keyword::Haste), "shared green");
    assert!(!g.computed_permanent(w).unwrap().keywords().contains(&Keyword::Haste), "off-color");
}

/// Leave No Trace's Radiance destroys the target enchantment and every
/// enchantment sharing a color with it — exercising the generalized
/// `RadianceGroup` over a non-creature card type.
#[test]
fn leave_no_trace_radiance_over_enchantments() {
    let mut g = two_player_game();
    // Two white enchantments + one green enchantment.
    let a = g.add_card_to_battlefield(0, catalog::glare_of_subdual()); // GW → white
    let b = g.add_card_to_battlefield(1, catalog::copy_enchantment()); // blue
    let _ = b;
    let target = g.add_card_to_battlefield(0, catalog::glare_of_subdual());
    resolve_spell_r(&mut g, catalog::leave_no_trace(), vec![Target::Permanent(target)]);
    assert!(g.battlefield_find(target).is_none(), "target destroyed");
    assert!(g.battlefield_find(a).is_none(), "shared-color enchantment destroyed too");
}

/// Mnemonic Nexus shuffles **each** player's graveyard into their library.
///
/// ⚠ `Effect::ShuffleGraveyardIntoLibrary` resolved its `who` with the
/// singular `resolve_player`, which answers `EachPlayer` with the first living
/// seat — so "shuffle all graveyards" recycled seat 0's and left every other
/// one where it was. The test asserted seat 0 only, which is the half that
/// worked. Both seats now, and asymmetric counts so neither can borrow the
/// other's number.
#[test]
fn mnemonic_nexus_recycles_graveyards() {
    let mut g = two_player_game();
    for _ in 0..3 { g.add_card_to_graveyard(0, catalog::forest()); }
    for _ in 0..2 { g.add_card_to_graveyard(1, catalog::forest()); }
    let before = [
        (g.players[0].library.len(), g.players[0].graveyard.len()),
        (g.players[1].library.len(), g.players[1].graveyard.len()),
    ];
    assert_eq!((before[0].1, before[1].1), (3, 2));
    resolve_spell_r(&mut g, catalog::mnemonic_nexus(), vec![]);
    for (seat, (lib, gy)) in before.iter().copied().enumerate() {
        assert_eq!(g.players[seat].graveyard.len(), 0, "seat {seat} graveyard emptied");
        assert_eq!(g.players[seat].library.len(), lib + gy, "seat {seat} cards went to library");
    }
}

/// Hex destroys six target creatures.
#[test]
fn hex_destroys_six_creatures() {
    let mut g = two_player_game();
    let ids: Vec<_> = (0..6).map(|_| g.add_card_to_battlefield(1, catalog::grizzly_bears())).collect();
    resolve_spell_r(&mut g, catalog::hex(), ids.iter().map(|&i| Target::Permanent(i)).collect());
    for id in ids { assert!(g.battlefield_find(id).is_none(), "creature destroyed"); }
}

/// Excruciator carries the "damage it deals can't be prevented" static.
#[test]
fn excruciator_damage_unpreventable_static() {
    use crabomination::effect::StaticEffect;
    let e = catalog::excruciator();
    assert_eq!((e.power, e.toughness), (7, 7));
    assert!(e.static_abilities.iter().any(|a| matches!(a.effect, StaticEffect::SourceDamageCantBePrevented)));
}

/// Helldozer destroys a nonbasic land and untaps itself; a basic leaves it tapped.
#[test]
fn helldozer_untaps_on_nonbasic() {
    let mut g = two_player_game();
    let dozer = g.add_card_to_battlefield(0, catalog::helldozer());
    g.clear_sickness(dozer); // the {T} cost taps it; the nonbasic clause untaps it back
    let land = g.add_card_to_battlefield(1, catalog::duskmantle_house_of_shadow()); // nonbasic
    g.players[0].mana_pool.add(Color::Black, 3);
    g.perform_action(GameAction::ActivateAbility {
        card_id: dozer, ability_index: 0, target: Some(Target::Permanent(land)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("activate");
    drain_stack(&mut g);
    assert!(g.battlefield_find(land).is_none(), "land destroyed");
    assert!(!g.battlefield_find(dozer).unwrap().tapped, "untapped by nonbasic destruction");
}

/// Tolsimir Wolfblood anthems other green and white creatures and mints Voja.
#[test]
fn tolsimir_anthems_and_mints_voja() {
    let mut g = two_player_game();
    let tol = g.add_card_to_battlefield(0, catalog::tolsimir_wolfblood());
    let green = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // 2/2 green
    assert_eq!(g.computed_permanent(green).unwrap().power, 3, "green anthem");
    g.clear_sickness(tol);
    g.perform_action(GameAction::ActivateAbility {
        card_id: tol, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("make voja");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Voja"), "Voja token created");
}

/// Woodwraith Strangler regenerates by exiling a creature card from the graveyard.
#[test]
fn woodwraith_strangler_regenerates() {
    let mut g = two_player_game();
    let ww = g.add_card_to_battlefield(0, catalog::woodwraith_strangler());
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.clear_sickness(ww);
    g.perform_action(GameAction::ActivateAbility {
        card_id: ww, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("regen shield");
    drain_stack(&mut g);
    assert!(g.battlefield_find(ww).unwrap().regeneration_shields > 0, "regen shield set");
}

/// Stone-Seeder Hierophant untaps target lands with its tap ability.
#[test]
fn stone_seeder_untaps_land() {
    let mut g = two_player_game();
    let h = g.add_card_to_battlefield(0, catalog::stone_seeder_hierophant());
    g.clear_sickness(h);
    let land = g.add_card_to_battlefield(0, catalog::forest());
    g.battlefield_find_mut(land).unwrap().tapped = true;
    g.perform_action(GameAction::ActivateAbility {
        card_id: h, ability_index: 0, target: Some(Target::Permanent(land)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("untap");
    drain_stack(&mut g);
    assert!(!g.battlefield_find(land).unwrap().tapped, "land untapped");
}

/// Vitu-Ghazi mints a Saproling.
#[test]
fn vitu_ghazi_makes_saproling() {
    let mut g = two_player_game();
    let land = g.add_card_to_battlefield(0, catalog::vitu_ghazi_the_city_tree());
    g.clear_sickness(land);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: land, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("saproling");
    drain_stack(&mut g);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Saproling"));
}

/// Duskmantle's activated ability mills the targeted player.
#[test]
fn duskmantle_mills_target() {
    let mut g = two_player_game();
    let land = g.add_card_to_battlefield(0, catalog::duskmantle_house_of_shadow());
    g.clear_sickness(land);
    for _ in 0..3 { g.add_card_to_library(1, catalog::island()); }
    let before = g.players[1].graveyard.len();
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: land, ability_index: 1, target: Some(Target::Player(1)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("mill");
    drain_stack(&mut g);
    assert_eq!(g.players[1].graveyard.len(), before + 1, "milled one");
}

/// Sunhome grants double strike until end of turn.
#[test]
fn sunhome_grants_double_strike() {
    let mut g = two_player_game();
    let land = g.add_card_to_battlefield(0, catalog::sunhome_fortress_of_the_legion());
    g.clear_sickness(land);
    let cre = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: land, ability_index: 1, target: Some(Target::Permanent(cre)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("double strike");
    drain_stack(&mut g);
    assert!(g.computed_permanent(cre).unwrap().keywords().contains(&Keyword::DoubleStrike));
}

/// Glare of Subdual taps a target creature (paying by tapping one of your own).
#[test]
fn glare_of_subdual_taps_target() {
    let mut g = two_player_game();
    let glare = g.add_card_to_battlefield(0, catalog::glare_of_subdual());
    let _ = glare;
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(mine);
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    // Find the enchantment's ability; the tap-a-creature cost taps `mine`.
    g.perform_action(GameAction::ActivateAbility {
        card_id: glare, ability_index: 0, target: Some(Target::Permanent(foe)),
        additional_targets: vec![Target::Permanent(mine)], x_value: None, mode: None,
    }).expect("tap down");
    drain_stack(&mut g);
    assert!(g.battlefield_find(foe).unwrap().tapped, "enemy creature tapped");
}

/// Twilight Drover grows when a creature token leaves the battlefield.
#[test]
fn twilight_drover_grows_on_token_death() {
    let mut g = two_player_game();
    let drover = g.add_card_to_battlefield(0, catalog::twilight_drover());
    // Mint an actual token via Vitu-Ghazi to guarantee token-ness, then remove it.
    let land = g.add_card_to_battlefield(0, catalog::vitu_ghazi_the_city_tree());
    g.clear_sickness(land);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: land, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("saproling");
    drain_stack(&mut g);
    let sap = g.battlefield.iter().find(|c| c.definition.name == "Saproling").unwrap().id;
    // Lethal damage → SBA emits the leave/death event, firing the watcher.
    g.battlefield_find_mut(sap).unwrap().damage = 1;
    let evs = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(drover).unwrap().counter_count(crabomination::card::CounterType::PlusOnePlusOne),
        1,
        "a creature token leaving grows Twilight Drover",
    );
}

/// A bounced token leaves the battlefield too. `PermanentLeavesBattlefield`
/// matched only deaths until 2026-09-07 (`GameEvent::PermanentLeftBattlefield`
/// is the non-death half now), so every "leaves the battlefield" watcher in
/// the catalog slept through bounces and exiles.
#[test]
fn twilight_drover_grows_on_token_bounce() {
    let mut g = two_player_game();
    let drover = g.add_card_to_battlefield(0, catalog::twilight_drover());
    let land = g.add_card_to_battlefield(0, catalog::vitu_ghazi_the_city_tree());
    g.clear_sickness(land);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: land, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("saproling");
    drain_stack(&mut g);
    let sap = g.battlefield.iter().find(|c| c.definition.name == "Saproling").unwrap().id;
    let ctx = crabomination::game::effects::EffectContext::for_ability(sap, 1, Some(Target::Permanent(sap)));
    let bounce = crabomination::effect::Effect::Move {
        what: crabomination::effect::Selector::Target(0),
        to: crabomination::effect::ZoneDest::Hand(crabomination::effect::PlayerRef::OwnerOf(std::sync::Arc::new(
            crabomination::effect::Selector::Target(0),
        ))),
    };
    let evs = g.resolve_effect(&bounce, &ctx).expect("bounce resolves");
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.battlefield_find(sap).is_none(), "the token is gone");
    assert_eq!(
        g.battlefield_find(drover).unwrap().counter_count(crabomination::card::CounterType::PlusOnePlusOne),
        1,
        "a bounced creature token grows Twilight Drover",
    );
}

// ── gap wave 9 ───────────────────────────────────────────────────────────────

/// Necroplasm grows on upkeep and, at the end step, destroys every creature
/// whose mana value equals its counter count.
#[test]
fn necroplasm_wraths_at_counter_mana_value() {
    use crabomination::TurnStep;
    let mut g = two_player_game();
    let nec = g.add_card_to_battlefield(0, catalog::necroplasm());
    // Two-drops and a three-drop across the table.
    let two_a = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // MV 2
    let two_b = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // MV 2
    let three = g.add_card_to_battlefield(1, catalog::craw_wurm()); // MV 6, survives
    g.active_player_idx = 0;
    // Two upkeeps → two +1/+1 counters → MV-2 wrath.
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(nec).unwrap().counter_count(crabomination::card::CounterType::PlusOnePlusOne), 2);
    g.fire_step_triggers(TurnStep::End);
    drain_stack(&mut g);
    assert!(g.battlefield_find(two_a).is_none() && g.battlefield_find(two_b).is_none(), "MV-2 creatures destroyed");
    assert!(g.battlefield_find(three).is_some(), "MV-6 survives");
}

/// Shambling Shell sacrifices itself to put a +1/+1 counter on a creature.
#[test]
fn shambling_shell_sacs_for_counter() {
    let mut g = two_player_game();
    let shell = g.add_card_to_battlefield(0, catalog::shambling_shell());
    let ally = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(shell);
    g.perform_action(GameAction::ActivateAbility {
        card_id: shell, ability_index: 0, target: Some(Target::Permanent(ally)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("sac for counter");
    drain_stack(&mut g);
    assert!(g.battlefield_find(shell).is_none(), "sacrificed");
    assert_eq!(g.battlefield_find(ally).unwrap().counter_count(crabomination::card::CounterType::PlusOnePlusOne), 1);
    assert_eq!(catalog::shambling_shell().keywords, vec![Keyword::Dredge(3)]);
}

/// Woebringer Demon edicts the active player; with no creatures they can't, so
/// the Demon is sacrificed instead.
#[test]
fn woebringer_demon_edict_else_self() {
    use crabomination::TurnStep;
    let mut g = two_player_game();
    let demon = g.add_card_to_battlefield(0, catalog::woebringer_demon());
    let victim = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.active_player_idx = 0;
    // Player 0 controls the Demon + a bear → they sacrifice the (weakest) creature, not the Demon.
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(g.battlefield_find(demon).is_some(), "Demon survives while its controller has fodder");
    assert!(g.battlefield_find(victim).is_none(), "the bear was edicted");
    // Now on the opponent's upkeep with no creatures they control, the Demon dies.
    g.active_player_idx = 1;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(g.battlefield_find(demon).is_none(), "no creature to sacrifice → Demon sacrificed");
}

/// Perilous Forays sacrifices a creature to fetch a basic-typed land tapped.
#[test]
fn perilous_forays_fetches_land() {
    let mut g = two_player_game();
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let forays = g.add_card_to_battlefield(0, catalog::perilous_forays());
    let fodder = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let _ = fodder;
    let forest = g.add_card_to_library(0, catalog::forest());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Search(Some(forest))]));
    g.players[0].mana_pool.add_colorless(1);
    let lands_before = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.card_types.contains(&crabomination::card::CardType::Land)).count();
    g.perform_action(GameAction::ActivateAbility {
        card_id: forays, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("forays");
    drain_stack(&mut g);
    let lands_after = g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.card_types.contains(&crabomination::card::CardType::Land)).count();
    assert_eq!(lands_after, lands_before + 1, "a land entered");
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Forest" && c.tapped), "and it's tapped");
}

// ── gap wave 10 ──────────────────────────────────────────────────────────────

/// Stasis Cell keeps its enchanted creature from untapping.
#[test]
fn stasis_cell_prevents_untap() {
    let mut g = two_player_game();
    let cre = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let cell = g.add_card_to_battlefield(0, catalog::stasis_cell());
    g.battlefield_find_mut(cell).unwrap().attached_to = Some(cre);
    g.battlefield_find_mut(cre).unwrap().tapped = true;
    assert!(g.untap_prevented_by_static(cre), "enchanted creature is locked down");
}

/// Savra edicts each opponent when you sacrifice a black creature (paying 2 life).
#[test]
fn savra_edicts_on_black_sacrifice() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::effect::{Effect, Selector};
    let mut g = two_player_game();
    g.players[0].life = 20;
    g.add_card_to_battlefield(0, catalog::savra_queen_of_the_golgari());
    let black = g.add_card_to_battlefield(0, catalog::woebringer_demon()); // mono-black
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    // Pay 2 life on Savra's reflexive prompt.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let mut ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    ctx.targets = vec![Target::Permanent(black)];
    let evs = g
        .resolve_effect(&Effect::SacrificePermanent { what: Selector::Target(0) }, &ctx)
        .unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.battlefield_find(foe).is_none(), "each opponent sacrificed a creature");
    assert_eq!(g.players[0].life, 18, "paid 2 life");
}

/// Searing Meditation pings any target when you gain life and pay {2}.
#[test]
fn searing_meditation_burns_on_lifegain() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.players[1].life = 20;
    g.add_card_to_battlefield(0, catalog::searing_meditation());
    g.players[0].mana_pool.add_colorless(2);
    // Say yes to the {2} payment; the burn auto-aims at the opponent.
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.dispatch_triggers_for_events(&[GameEvent::LifeGained { player: 0, amount: 1 }]);
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 18, "2 damage dealt on the lifegain");
    assert_eq!(g.players[0].mana_pool.total(), 0, "paid the two generic");
}

/// Bathe in Light's Radiance grants protection from a chosen color to the
/// target and every creature sharing a color with it.
#[test]
fn bathe_in_light_radiance_protection() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // green
    let b = g.add_card_to_battlefield(0, catalog::llanowar_elves()); // green
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Color(Color::Red)]));
    let mut ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    ctx.targets = vec![Target::Permanent(a)];
    let evs = g.resolve_effect(&catalog::bathe_in_light().effect, &ctx).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert!(g.computed_permanent(a).unwrap().keywords().contains(&Keyword::Protection(Color::Red)));
    assert!(g.computed_permanent(b).unwrap().keywords().contains(&Keyword::Protection(Color::Red)), "shared green → protected");
}

/// Overwhelm gives your whole team +3/+3 until end of turn.
#[test]
fn overwhelm_pumps_your_team() {
    let mut g = two_player_game();
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let b = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(&catalog::overwhelm().effect, &ctx).unwrap();
    assert_eq!(g.computed_permanent(a).unwrap().power, 5, "yours +3/+3");
    assert_eq!(g.computed_permanent(b).unwrap().power, 5);
    assert_eq!(g.computed_permanent(foe).unwrap().power, 2, "opponent's untouched");
}

/// Spawnbroker exchanges control of your creature and an opponent's.
#[test]
fn spawnbroker_swaps_control() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let mut ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    ctx.targets = vec![Target::Permanent(mine), Target::Permanent(theirs)];
    let evs = g.resolve_effect(&catalog::spawnbroker().triggered_abilities[0].effect, &ctx).unwrap();
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(mine).unwrap().controller, 1, "my creature is now theirs");
    assert_eq!(g.battlefield_find(theirs).unwrap().controller, 0, "their creature is now mine");
}

/// CR 601.2c — Spawnbroker's second target must have power at most the first's:
/// a Grizzly Bears can't fetch a Serra Angel, only another 2-power creature.
#[test]
fn spawnbroker_second_target_has_lesser_or_equal_power() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    for (strong, swaps) in [(true, false), (false, true)] {
        let mut g = two_player_game();
        let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let theirs = g.add_card_to_battlefield(1, if strong { catalog::serra_angel() } else { catalog::grizzly_bears() });
        g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
        let broker = g.add_card_to_battlefield(0, catalog::spawnbroker());
        g.fire_self_etb_triggers(broker, 0);
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(theirs).unwrap().controller == 0, swaps, "opponent's is stronger: {strong}");
        assert_eq!(g.battlefield_find(mine).unwrap().controller == 1, swaps);
    }
}

/// Firemane Angel returns itself from the graveyard during your upkeep.
#[test]
fn firemane_angel_recurs_from_graveyard() {
    use crabomination::game::TurnStep;
    let mut g = two_player_game();
    let fma = g.add_card_to_graveyard(0, catalog::firemane_angel());
    g.step = TurnStep::Upkeep;
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(6);
    g.perform_action(crabomination::game::GameAction::ActivateAbility {
        card_id: fma, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("return from graveyard during upkeep");
    drain_stack(&mut g);
    assert!(g.battlefield_find(fma).is_some(), "Firemane Angel is back on the battlefield");
}

/// Halcyon Glaze animates itself into a 4/4 flyer when you cast a creature.
#[test]
fn halcyon_glaze_animates_on_creature_cast() {
    let mut g = two_player_game();
    let glaze = g.add_card_to_battlefield(0, catalog::halcyon_glaze());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears()); // {1}{G} creature
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(crabomination::game::GameAction::CastSpell {
        card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None,
    }).expect("cast a creature spell");
    drain_stack(&mut g);
    let cp = g.computed_permanent(glaze).unwrap();
    assert!(cp.card_types().contains(&crabomination::card::CardType::Creature), "now a creature");
    assert_eq!((cp.power, cp.toughness), (4, 4));
    assert!(cp.keywords().contains(&Keyword::Flying));
}

/// Light of Sanction prevents your own sources' damage to your creatures, but
/// not an opponent's damage.
#[test]
fn light_of_sanction_shields_from_your_sources() {
    use crabomination::game::effects::EntityRef;
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::light_of_sanction());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let my_src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let foe_src = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let mut evs = Vec::new();
    g.deal_damage_to_from(EntityRef::Permanent(mine), 2, Some(my_src), &mut evs);
    assert_eq!(g.battlefield_find(mine).unwrap().damage, 0, "your source's damage prevented");
    g.deal_damage_to_from(EntityRef::Permanent(mine), 2, Some(foe_src), &mut evs);
    assert_eq!(g.battlefield_find(mine).unwrap().damage, 2, "opponent's damage lands");
}

/// Trophy Hunter pings flyers and grows when a flyer it damaged dies.
#[test]
fn trophy_hunter_pings_flyers_and_grows() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let th = g.add_card_to_battlefield(0, catalog::trophy_hunter());
    g.clear_sickness(th);
    // A grounded creature isn't a legal target; a flyer is.
    let ground = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    assert!(g.perform_action(crabomination::game::GameAction::ActivateAbility {
        card_id: th, ability_index: 0, target: Some(Target::Permanent(ground)),
        additional_targets: vec![], x_value: None, mode: None,
    }).is_err(), "can't ping a non-flyer");
    let flyer = g.add_card_to_battlefield(1, catalog::wind_drake()); // 2/2 flyer
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(crabomination::game::GameAction::ActivateAbility {
        card_id: th, ability_index: 0, target: Some(Target::Permanent(flyer)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("ping the flyer");
    drain_stack(&mut g);
    // Kill the (already-damaged) flyer; Trophy Hunter grows.
    let mut evs = Vec::new();
    g.destroy_permanent(flyer, false, &mut evs);
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(th).unwrap().counter_count(crabomination::card::CounterType::PlusOnePlusOne), 1,
        "a +1/+1 counter for the flyer's death",
    );
}

/// Wojek Apothecary's Radiance prevents 1 damage to a creature and its color-mates.
#[test]
fn wojek_apothecary_radiance_prevention() {
    use crabomination::game::effects::EntityRef;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let apoth = g.add_card_to_battlefield(0, catalog::wojek_apothecary());
    g.clear_sickness(apoth);
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears()); // green
    let b = g.add_card_to_battlefield(0, catalog::llanowar_elves()); // green
    g.perform_action(crabomination::game::GameAction::ActivateAbility {
        card_id: apoth, ability_index: 0, target: Some(Target::Permanent(a)),
        additional_targets: vec![], x_value: None, mode: None,
    }).expect("radiance prevention");
    drain_stack(&mut g);
    let mut evs = Vec::new();
    g.deal_damage_to_from(EntityRef::Permanent(a), 2, None, &mut evs);
    g.deal_damage_to_from(EntityRef::Permanent(b), 2, None, &mut evs);
    assert_eq!(g.battlefield_find(a).unwrap().damage, 1, "1 of 2 prevented on the target");
    assert_eq!(g.battlefield_find(b).unwrap().damage, 1, "shared green → also shielded");
}

/// Pariah's Shield redirects the wearer's damage onto the equipped creature.
#[test]
fn pariahs_shield_redirects_player_damage() {
    use crabomination::game::effects::EntityRef;
    let mut g = two_player_game();
    let shield = g.add_card_to_battlefield(0, catalog::pariahs_shield());
    let creature = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(shield).unwrap().attached_to = Some(creature);
    let life0 = g.players[0].life;
    let mut evs = Vec::new();
    g.deal_damage_to_from(EntityRef::Player(0), 2, None, &mut evs);
    assert_eq!(g.players[0].life, life0, "no life lost — damage redirected");
    assert_eq!(g.battlefield_find(creature).unwrap().damage, 2, "equipped creature took it");
}

/// Razia redirects the next 3 damage from your creature onto another.
#[test]
fn razia_redirects_three_damage() {
    use crabomination::game::effects::EntityRef;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let razia = g.add_card_to_battlefield(0, catalog::razia_boros_archangel());
    g.clear_sickness(razia);
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let foe = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.perform_action(crabomination::game::GameAction::ActivateAbility {
        card_id: razia, ability_index: 0, target: Some(Target::Permanent(mine)),
        additional_targets: vec![Target::Permanent(foe)], x_value: None, mode: None,
    }).expect("activate Razia's redirect");
    drain_stack(&mut g);
    let mut evs = Vec::new();
    g.deal_damage_to_from(EntityRef::Permanent(mine), 4, None, &mut evs);
    assert_eq!(g.battlefield_find(mine).unwrap().damage, 1, "3 of 4 redirected away");
    assert_eq!(g.battlefield_find(foe).unwrap().damage, 3, "3 redirected onto the opponent's creature");
}

/// Grifter's Blade enters attached and pumps the equipped creature.
#[test]
fn grifters_blade_enters_attached() {
    let mut g = two_player_game();
    use crabomination::game::types::Target;
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let blade = g.add_card_to_battlefield(0, catalog::grifters_blade());
    let attach = catalog::grifters_blade().triggered_abilities[0].effect.clone();
    let mut ctx = crabomination::game::effects::EffectContext::for_trigger(blade, 0, None, 0);
    ctx.targets = vec![Target::Permanent(bear)];
    g.resolve_effect(&attach, &ctx).unwrap();
    assert_eq!(g.battlefield_find(blade).unwrap().attached_to, Some(bear), "attached on ETB");
    assert_eq!(g.computed_permanent(bear).unwrap().power, 3, "+1/+1 from the blade");
    assert!(catalog::grifters_blade().keywords.iter().any(|k| matches!(k, Keyword::Flash)));
}

/// Indentured Oaf deals no damage to red creatures but hits others.
#[test]
fn indentured_oaf_spares_red_creatures() {
    use crabomination::game::effects::EntityRef;
    let mut g = two_player_game();
    let oaf = g.add_card_to_battlefield(0, catalog::indentured_oaf());
    let red = g.add_card_to_battlefield(1, catalog::goblin_arsonist()); // red creature
    let green = g.add_card_to_battlefield(1, catalog::grizzly_bears()); // green
    let mut evs = Vec::new();
    g.deal_damage_to_from(EntityRef::Permanent(red), 2, Some(oaf), &mut evs);
    assert_eq!(g.battlefield_find(red).unwrap().damage, 0, "red creature spared");
    g.deal_damage_to_from(EntityRef::Permanent(green), 2, Some(oaf), &mut evs);
    assert_eq!(g.battlefield_find(green).unwrap().damage, 2, "non-red takes it");
}

/// CR 605.1a — Spectral Searchlight's "choose a player" is not a target, so
/// its ability is a mana ability: it adds the mana at once, with no stack
/// item. It was encoded as a player target slot, which made it a stack
/// ability the bot never tapped for mana. Ruling 2005-10-01: you may choose
/// yourself (a headless seat does).
#[test]
fn spectral_searchlight_is_a_mana_ability() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let tap = |g: &mut crabomination::game::GameState, light| {
        g.perform_action(crabomination::game::GameAction::ActivateAbility {
            card_id: light, ability_index: 0, target: None,
            additional_targets: vec![], x_value: None, mode: None,
        }).expect("tap for mana");
        assert!(g.stack.is_empty(), "a mana ability doesn't use the stack");
    };
    let mut g = two_player_game();
    let light = g.add_card_to_battlefield(0, catalog::spectral_searchlight());
    let ab = &g.battlefield_find(light).unwrap().definition.activated_abilities[0].effect;
    assert!(crabomination::game::actions::is_mana_ability_public(ab));
    tap(&mut g, light);
    assert_eq!(g.players[0].mana_pool.total(), 1);
    let mut g = two_player_game();
    let light = g.add_card_to_battlefield(0, catalog::spectral_searchlight());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Amount(1)]));
    tap(&mut g, light);
    assert_eq!((g.players[0].mana_pool.total(), g.players[1].mana_pool.total()), (0, 1), "the chosen seat's mana");
}

/// Molten Sentry flips a coin as it enters: heads → 5/2 haste, tails → 2/5 defender.
#[test]
fn molten_sentry_coin_flip_stats() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let etb = catalog::molten_sentry().triggered_abilities[0].effect.clone();
    // Heads.
    let mut g = two_player_game();
    let s = g.add_card_to_battlefield(0, catalog::molten_sentry());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let ctx = crabomination::game::effects::EffectContext::for_trigger(s, 0, None, 0);
    g.resolve_effect(&etb, &ctx).unwrap();
    let cp = g.computed_permanent(s).unwrap();
    assert_eq!((cp.power, cp.toughness), (5, 2), "heads → 5/2");
    assert!(cp.keywords().contains(&Keyword::Haste));
    // Tails.
    let mut g = two_player_game();
    let s = g.add_card_to_battlefield(0, catalog::molten_sentry());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)]));
    let ctx = crabomination::game::effects::EffectContext::for_trigger(s, 0, None, 0);
    g.resolve_effect(&etb, &ctx).unwrap();
    let cp = g.computed_permanent(s).unwrap();
    assert_eq!((cp.power, cp.toughness), (2, 5), "tails → 2/5");
    assert!(cp.keywords().contains(&Keyword::Defender));
}

/// Svogthos animates into a Plant Zombie whose P/T equals your graveyard's
/// creature count.
#[test]
fn svogthos_animates_to_graveyard_creatures() {
    let mut g = two_player_game();
    let tomb = g.add_card_to_battlefield(0, catalog::svogthos_the_restless_tomb());
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(0, catalog::lightning_bolt()); // noncreature, not counted
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(crabomination::game::GameAction::ActivateAbility {
        card_id: tomb, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None,
    }).expect("animate Svogthos");
    drain_stack(&mut g);
    let cp = g.computed_permanent(tomb).unwrap();
    assert!(cp.card_types().contains(&crabomination::card::CardType::Creature), "now a creature");
    assert!(cp.card_types().contains(&crabomination::card::CardType::Land), "still a land");
    assert_eq!((cp.power, cp.toughness), (2, 2), "two creature cards in gy");
    // CR 613.4b — the set keeps counting: a third creature card grows it, an
    // opponent's doesn't.
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let cp = g.computed_permanent(tomb).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 3));
    // A later 7b set wins by timestamp (CR 613.7).
    let ctx = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(
        &crabomination::effect::Effect::SetBasePT {
            what: crabomination::effect::Selector::ExactObjects(vec![tomb]),
            power: crabomination::effect::Value::Const(1),
            toughness: crabomination::effect::Value::Const(1),
            duration: crabomination::effect::Duration::EndOfTurn,
        },
        &ctx,
    )
    .unwrap();
    let cp = g.computed_permanent(tomb).unwrap();
    assert_eq!((cp.power, cp.toughness), (1, 1));
}

/// Shadow of Doubt stops searches this turn (a fetch finds nothing) and draws.
#[test]
fn shadow_of_doubt_locks_out_searches() {
    let mut g = two_player_game();
    // Player 1 has a basic land to fetch.
    g.add_card_to_library(1, catalog::forest());
    g.add_card_to_library(0, catalog::grizzly_bears());
    let hand0 = g.players[0].hand.len();
    let bf1 = g.battlefield.iter().filter(|c| c.controller == 1).count();
    // Resolve Shadow of Doubt for player 0.
    let ctx0 = crabomination::game::effects::EffectContext::for_spell(0, None, 0, 0);
    g.resolve_effect(&catalog::shadow_of_doubt().effect, &ctx0).unwrap();
    assert_eq!(g.players[0].hand.len(), hand0 + 1, "Shadow of Doubt cantrips");
    // Player 1's Rampant Growth now finds nothing.
    let ctx1 = crabomination::game::effects::EffectContext::for_spell(1, None, 0, 0);
    g.resolve_effect(&catalog::rampant_growth().effect, &ctx1).unwrap();
    assert_eq!(
        g.battlefield.iter().filter(|c| c.controller == 1).count(),
        bf1,
        "no land entered — the search was locked out",
    );
}

/// Belltower Sphinx mills the controller of whatever damages it, by that much.
#[test]
fn belltower_sphinx_mills_the_damager() {
    use crabomination::game::effects::EntityRef;
    let mut g = two_player_game();
    let sphinx = g.add_card_to_battlefield(0, catalog::belltower_sphinx());
    // Give player 1 a library to mill.
    for _ in 0..5 { g.add_card_to_library(1, catalog::grizzly_bears()); }
    let lib1 = g.players[1].library.len();
    // A source player 1 controls deals 3 to the Sphinx.
    let src = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let mut evs = Vec::new();
    g.deal_damage_to_from(EntityRef::Permanent(sphinx), 3, Some(src), &mut evs);
    g.dispatch_triggers_for_events(&evs);
    drain_stack(&mut g);
    assert_eq!(g.players[1].library.len(), lib1 - 3, "the damager's controller milled 3");
}

/// Phytohydra grows by the full noncombat damage instead of taking any.
#[test]
fn phytohydra_grows_from_damage() {
    use crabomination::card::CounterType;
    use crabomination::game::effects::EntityRef;
    let mut g = two_player_game();
    let hydra = g.add_card_to_battlefield(0, catalog::phytohydra());
    let mut evs = Vec::new();
    g.deal_damage_to_from(EntityRef::Permanent(hydra), 4, None, &mut evs);
    let c = g.battlefield_find(hydra).unwrap();
    assert_eq!(c.damage, 0, "no damage marked — it was replaced");
    assert_eq!(c.counter_count(CounterType::PlusOnePlusOne), 4, "grew by 4");
}

/// Phytohydra's replacement fires even when damage can't be prevented.
#[test]
fn phytohydra_grows_through_unpreventable() {
    use crabomination::card::CounterType;
    use crabomination::game::effects::EntityRef;
    let mut g = two_player_game();
    let hydra = g.add_card_to_battlefield(0, catalog::phytohydra());
    g.damage_cant_be_prevented_this_turn = true;
    let mut evs = Vec::new();
    g.deal_damage_to_from(EntityRef::Permanent(hydra), 2, None, &mut evs);
    assert_eq!(
        g.battlefield_find(hydra).unwrap().counter_count(CounterType::PlusOnePlusOne),
        2,
        "replacement (not prevention) still applies",
    );
}

/// Szadek's combat damage to a player mills that many and grows Szadek.
#[test]
fn szadek_mills_instead_of_damaging() {
    use crabomination::card::CounterType;
    use crabomination::game::types::{Attack, AttackTarget, TurnStep};
    let mut g = two_player_game();
    let szadek = g.add_card_to_battlefield(0, catalog::szadek_lord_of_secrets());
    g.clear_sickness(szadek);
    for _ in 0..10 { g.add_card_to_library(1, catalog::grizzly_bears()); }
    let lib1 = g.players[1].library.len();
    let life1 = g.players[1].life;
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: szadek, target: AttackTarget::Player(1),
    }])).expect("attack");
    drain_stack(&mut g);
    while g.step != TurnStep::CombatDamage {
        g.perform_action(GameAction::PassPriority).expect("pass priority");
    }
    g.resolve_combat().expect("combat damage");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life1, "no life lost");
    assert_eq!(g.players[1].library.len(), lib1 - 5, "milled 5 (Szadek's power)");
    assert_eq!(
        g.battlefield_find(szadek).unwrap().counter_count(CounterType::PlusOnePlusOne),
        5,
        "grew by 5",
    );
}

// ── Gap wave 19 ─────────────────────────────────────────────────────────────

/// Petrified Wood-Kin's Bloodthirst X scales off the damage dealt to opponents.
#[test]
fn petrified_wood_kin_bloodthirst_scales_with_damage() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    g.step = crabomination::game::types::TurnStep::PreCombatMain;
    g.players[1].damage_taken_this_turn = 4;
    let kin = g.add_card_to_hand(0, catalog::petrified_wood_kin());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(6);
    g.perform_action(GameAction::CastSpell {
        card_id: kin,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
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

/// Brightflame's radiance hits every creature sharing a color and its
/// controller gains that much life.
#[test]
fn brightflame_gains_life_equal_to_damage_dealt() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.step = crabomination::game::types::TurnStep::PreCombatMain;
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let other = g.add_card_to_battlefield(1, catalog::llanowar_elves());
    let bolt = g.add_card_to_hand(0, catalog::brightflame());
    g.players[0].mana_pool.add(Color::Red, 2);
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add(Color::Green, 2);
    let life = g.players[0].life;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: Some(2),
    })
    .expect("cast");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "2/2 dies to 2");
    assert!(g.battlefield_find(other).is_none(), "green Elves share green");
    assert_eq!(g.players[0].life, life + 4, "gained 2 per creature hit");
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
    assert!(g.players[0].graveyard.iter().all(|c| c.id != bear));
}

/// Beastmaster's Magemark pumps the enchanted attacker by its blocker count.
#[test]
fn beastmasters_magemark_pumps_per_blocker() {
    use crabomination::game::types::{Attack, AttackTarget, TurnStep};
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let aura = g.add_card_to_battlefield(0, catalog::beastmasters_magemark());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    g.clear_sickness(bear);
    let b1 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let b2 = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear,
        target: AttackTarget::Player(1),
    }]))
    .expect("attack");
    drain_stack(&mut g);
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareBlockers(vec![(b1, bear), (b2, bear)]))
        .expect("block");
    drain_stack(&mut g);
    // 2/2 base + 1/1 from the Magemark anthem + 2/2 from the two blockers.
    assert_eq!(g.computed_permanent(bear).unwrap().power, 5);
}

/// Gleancrawler returns only the creatures that hit the graveyard from the
/// battlefield this turn — not ones that were discarded.
#[test]
fn gleancrawler_returns_this_turns_battlefield_deaths() {
    use crabomination::game::types::TurnStep;
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::gleancrawler());
    let died = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let discarded = g.add_card_to_graveyard(0, catalog::llanowar_elves());
    let mut events = Vec::new();
    g.destroy_permanent(died, false, &mut events);
    g.step = TurnStep::EndCombat;
    while g.step != TurnStep::End {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == died), "battlefield death returns");
    assert!(
        g.players[0].graveyard.iter().any(|c| c.id == discarded),
        "a card that never hit the battlefield stays put",
    );
}

/// Mindmoil bottoms the caster's hand and refills it to the same size.
#[test]
fn mindmoil_recycles_the_hand_on_each_cast() {
    let mut g = two_player_game();
    g.step = crabomination::game::types::TurnStep::PreCombatMain;
    g.add_card_to_battlefield(0, catalog::mindmoil());
    for _ in 0..12 {
        g.add_card_to_library(0, catalog::forest());
    }
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    let keep: Vec<_> = (0..3).map(|_| g.add_card_to_hand(0, catalog::grizzly_bears())).collect();
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(crabomination::game::types::Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), 3, "same hand size");
    assert!(
        keep.iter().all(|id| !g.players[0].hand.iter().any(|c| c.id == *id)),
        "the old hand went to the bottom",
    );
}

/// Thoughtpicker Witch exiles one of the top two cards of an opponent's library.
#[test]
fn thoughtpicker_witch_exiles_off_the_top() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let witch = g.add_card_to_battlefield(0, catalog::thoughtpicker_witch());
    let fodder = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    for _ in 0..4 {
        g.add_card_to_library(1, catalog::forest());
    }
    let lib = g.players[1].library.len();
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: witch,
        ability_index: 0,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        x_value: None, mode: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    assert!(g.battlefield_find(fodder).is_none(), "a creature was sacrificed");
    assert_eq!(g.players[1].library.len(), lib - 1);
    assert_eq!(g.exile.len(), 1, "the picked card is exiled, not milled");
}

/// Razia's Purification leaves each player exactly three permanents.
#[test]
fn razias_purification_keeps_three_each() {
    let mut g = two_player_game();
    g.step = crabomination::game::types::TurnStep::PreCombatMain;
    for _ in 0..5 {
        g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.add_card_to_battlefield(1, catalog::llanowar_elves());
    }
    let purge = g.add_card_to_hand(0, catalog::razias_purification());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(4);
    g.perform_action(GameAction::CastSpell {
        card_id: purge,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    for seat in 0..2 {
        assert_eq!(
            g.battlefield.iter().filter(|c| c.controller == seat).count(),
            3,
            "seat {seat} keeps three",
        );
    }
}

/// Plague Boiler wipes the board once it reaches three plague counters.
#[test]
fn plague_boiler_pops_at_three_counters() {
    use crabomination::card::CounterType;
    use crabomination::game::types::TurnStep;
    let mut g = two_player_game();
    // CR 103.8a — only turn 1's draw is skipped; stock both libraries so
    // crossing a turn boundary doesn't deck anyone.
    for seat in 0..2 {
        for _ in 0..5 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    let boiler = g.add_card_to_battlefield(0, catalog::plague_boiler());
    g.battlefield_find_mut(boiler).unwrap().counters.insert(CounterType::Plague, 2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let land = g.add_card_to_battlefield(1, catalog::forest());
    // Next upkeep adds the third counter and the reflexive wipe fires.
    while g.turn_number < 3 || g.step != TurnStep::Upkeep {
        g.perform_action(GameAction::PassPriority).expect("pass");
        if g.turn_number >= 3 && g.step == TurnStep::Upkeep {
            break;
        }
    }
    drain_stack(&mut g);
    assert!(g.battlefield_find(boiler).is_none(), "sacrificed itself");
    assert!(g.battlefield_find(bear).is_none(), "nonlands destroyed");
    assert!(g.battlefield_find(land).is_some(), "lands survive");
}

/// Bloodletter Quill's draw costs one life per blood counter it carries.
#[test]
fn bloodletter_quill_scales_its_life_cost() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    let quill = g.add_card_to_battlefield(0, catalog::bloodletter_quill());
    g.battlefield_find_mut(quill).unwrap().counters.insert(CounterType::Blood, 2);
    g.add_card_to_library(0, catalog::forest());
    g.players[0].mana_pool.add_colorless(2);
    let life = g.players[0].life;
    g.perform_action(GameAction::ActivateAbility {
        card_id: quill,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None, mode: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life - 3, "three blood counters after the add");
}

/// Drake Familiar sacrifices itself when there's no enchantment to bounce.
#[test]
fn drake_familiar_sacrifices_without_an_enchantment() {
    fn cast_drake(g: &mut GameState) -> crabomination::card::CardId {
        g.step = crabomination::game::types::TurnStep::PreCombatMain;
        let drake = g.add_card_to_hand(0, catalog::drake_familiar());
        g.players[0].mana_pool.add(Color::Blue, 1);
        g.players[0].mana_pool.add_colorless(1);
        g.perform_action(GameAction::CastSpell {
            card_id: drake,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("cast");
        drake
    }
    let mut g = two_player_game();
    let drake = cast_drake(&mut g);
    drain_stack(&mut g);
    assert!(g.battlefield_find(drake).is_none(), "no enchantment — sacrificed");

    let mut g = two_player_game();
    let aura = g.add_card_to_battlefield(0, catalog::glorious_anthem());
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
    let drake = cast_drake(&mut g);
    drain_stack(&mut g);
    assert!(g.battlefield_find(drake).is_some(), "kept — the enchantment bounced");
    assert!(g.players[0].hand.iter().any(|c| c.id == aura));

    // "an enchantment" is anyone's: an opponent's goes to its owner's hand.
    let mut g = two_player_game();
    let theirs = g.add_card_to_battlefield(1, catalog::glorious_anthem());
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
    let drake = cast_drake(&mut g);
    drain_stack(&mut g);
    assert!(g.battlefield_find(drake).is_some(), "kept — their enchantment bounced");
    assert!(g.players[1].hand.iter().any(|c| c.id == theirs));
}

/// Leashling pays a card off the top of its own library to bounce itself.
#[test]
fn leashling_bounces_itself_for_a_card() {
    let mut g = two_player_game();
    let dog = g.add_card_to_battlefield(0, catalog::leashling());
    let pitched = g.add_card_to_hand(0, catalog::forest());
    g.perform_action(GameAction::ActivateAbility {
        card_id: dog,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None, mode: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == dog), "Leashling bounced");
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(pitched));
}

/// Instill Furor sacrifices a couch-potato enchanted creature at its
/// controller's end step.
#[test]
fn instill_furor_sacrifices_a_creature_that_didnt_attack() {
    use crabomination::game::types::TurnStep;
    let mut g = two_player_game();
    // CR 103.8a — only turn 1's draw is skipped; stock both libraries so
    // crossing a turn boundary doesn't deck anyone.
    for seat in 0..2 {
        for _ in 0..5 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let aura = g.add_card_to_battlefield(0, catalog::instill_furor());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    // Run to the enchanted creature's controller's end step.
    while !(g.active_player_idx == 1 && g.step == TurnStep::End) {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "never attacked — sacrificed");
}

/// Lurking Informant mills the top card of a target player's library.
#[test]
fn lurking_informant_mills_the_top_card() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    let spy = g.add_card_to_battlefield(0, catalog::lurking_informant());
    g.clear_sickness(spy);
    for _ in 0..3 {
        g.add_card_to_library(1, catalog::forest());
    }
    let lib = g.players[1].library.len();
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: spy,
        ability_index: 0,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        x_value: None, mode: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    assert_eq!(g.players[1].library.len(), lib - 1);
}

// ── Gap wave 20 ─────────────────────────────────────────────────────────────

/// Dream Leash only aims at a tapped permanent, and steals what it enchants.
#[test]
fn dream_leash_steals_a_tapped_permanent() {
    use crabomination::game::types::{Target, TurnStep};
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let leash = g.add_card_to_hand(0, catalog::dream_leash());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.players[0].mana_pool.add_colorless(3);
    // Untapped → illegal target.
    assert!(
        g.perform_action(GameAction::CastSpell {
            card_id: leash,
            target: Some(Target::Permanent(bear)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .is_err(),
        "can't choose an untapped permanent",
    );
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    g.perform_action(GameAction::CastSpell {
        card_id: leash,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0, "stolen");
}

/// Auratouched Mage fetches an Aura out of the library and suits up.
#[test]
fn auratouched_mage_fetches_and_attaches_an_aura() {
    use crabomination::game::types::TurnStep;
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    let aura = g.add_card_to_library(0, catalog::glorious_anthem());
    let holy = g.add_card_to_library(0, catalog::clinging_darkness());
    let mage = g.add_card_to_hand(0, catalog::auratouched_mage());
    g.players[0].mana_pool.add(Color::White, 1);
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(GameAction::CastSpell {
        card_id: mage, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    let _ = aura; // Glorious Anthem isn't an Aura, so it can't be chosen.
    assert_eq!(
        g.battlefield_find(holy).map(|c| c.attached_to),
        Some(Some(mage)),
        "the fetched Aura came down attached",
    );
}

/// Flame Fusillade turns every permanent you control into a pinger.
#[test]
fn flame_fusillade_arms_your_permanents() {
    use crabomination::game::types::{Target, TurnStep};
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    let land = g.add_card_to_battlefield(0, catalog::forest());
    let spell = g.add_card_to_hand(0, catalog::flame_fusillade());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    let life = g.players[1].life;
    let abilities = g.granted_abilities_for(land).len();
    assert!(abilities > 0, "the land picked up a granted ability");
    g.perform_action(GameAction::ActivateAbility {
        card_id: land,
        ability_index: g.battlefield_find(land).unwrap().definition.activated_abilities.len(),
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        x_value: None, mode: None,
    })
    .expect("ping");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, life - 1);
}

/// Pollenbright Wings grants flying and mints Saprolings on the connect.
#[test]
fn pollenbright_wings_mints_saprolings_on_damage() {
    use crabomination::card::Keyword as K;
    use crabomination::game::types::{Attack, AttackTarget, TurnStep};
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let wings = g.add_card_to_battlefield(0, catalog::pollenbright_wings());
    g.battlefield_find_mut(wings).unwrap().attached_to = Some(bear);
    g.clear_sickness(bear);
    assert!(g.computed_permanent(bear).unwrap().keywords().contains(&K::Flying));
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: bear, target: AttackTarget::Player(1),
    }]))
    .expect("attack");
    drain_stack(&mut g);
    while g.step != TurnStep::CombatDamage {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.resolve_combat().expect("damage");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield.iter().filter(|c| c.definition.name == "Saproling").count(),
        2,
        "one Saproling per point of combat damage",
    );
}

/// Chant of Vitu-Ghazi fogs the combat.
#[test]
fn chant_of_vitu_ghazi_fogs_combat() {
    use crabomination::card::Keyword as K;
    use crabomination::game::types::{Attack, AttackTarget, TurnStep};
    let mut g = two_player_game();
    assert!(catalog::chant_of_vitu_ghazi().keywords.contains(&K::Convoke));
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    let chant = g.add_card_to_hand(0, catalog::chant_of_vitu_ghazi());
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(6);
    g.step = TurnStep::PreCombatMain;
    g.perform_action(GameAction::CastSpell {
        card_id: chant, target: None, additional_targets: vec![], mode: None, x_value: None,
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
    let life = g.players[1].life;
    while g.step != TurnStep::CombatDamage {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.resolve_combat().expect("damage");
    assert_eq!(g.players[1].life, life, "no combat damage got through");
}

/// Moonlight Bargain buys the cards it can afford and bins the rest.
#[test]
fn moonlight_bargain_pays_life_for_the_top_five() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::game::types::TurnStep;
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::forest());
    }
    // Buy the first two, decline the rest.
    g.decider = Box::new(ScriptedDecider::new([
        DecisionAnswer::Bool(true),
        DecisionAnswer::Bool(true),
        DecisionAnswer::Bool(false),
        DecisionAnswer::Bool(false),
        DecisionAnswer::Bool(false),
    ]));
    let bargain = g.add_card_to_hand(0, catalog::moonlight_bargain());
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(3);
    let life = g.players[0].life;
    let hand = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: bargain, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life - 4, "2 life per bought card");
    assert_eq!(g.players[0].hand.len(), hand - 1 + 2, "the two bought cards");
    assert_eq!(g.players[0].graveyard.iter().filter(|c| c.definition.is_land()).count(), 3);
}

/// The headless half, and the reason it is a test: `AutoDecider` answers
/// `Bool(false)` to every `OptionalTrigger`, so before the eighty-ninth pass a
/// bot cast this for five mana and binned all five cards — the code asked a
/// question whose blanket answer contradicted the policy its own comment
/// described. Affordability is the whole decision headless.
#[test]
fn moonlight_bargain_headless_buys_every_card_it_can_afford() {
    use crabomination::game::types::TurnStep;
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    for _ in 0..5 {
        g.add_card_to_library(0, catalog::forest());
    }
    let bargain = g.add_card_to_hand(0, catalog::moonlight_bargain());
    g.players[0].mana_pool.add(Color::Black, 2);
    g.players[0].mana_pool.add_colorless(3);
    let life = g.players[0].life;
    let hand = g.players[0].hand.len();
    g.perform_action(GameAction::CastSpell {
        card_id: bargain, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, life - 10, "2 life per card, five cards");
    assert_eq!(g.players[0].hand.len(), hand - 1 + 5, "all five bought");
    assert_eq!(
        g.players[0].graveyard.iter().filter(|c| c.definition.is_land()).count(),
        0,
        "nothing binned",
    );
}

/// Tunnel Vision mills a player down to a named card.
#[test]
fn tunnel_vision_mills_down_to_the_named_card() {
    use crabomination::game::types::{Target, TurnStep};
    let mut g = two_player_game();
    g.step = TurnStep::PreCombatMain;
    // Four Forests then a Bear: the densest name is Forest, so nothing above
    // the first Forest is milled — stack a Bear on top to prove the walk.
    for _ in 0..4 {
        g.add_card_to_library(1, catalog::forest());
    }
    let bear = g.add_card_to_library(1, catalog::grizzly_bears());
    let top = g.players[1].library.len() - 1;
    g.players[1].library.swap(0, top);
    let tunnel = g.add_card_to_hand(0, catalog::tunnel_vision());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(GameAction::CastSpell {
        card_id: tunnel,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert!(g.players[1].graveyard.iter().any(|c| c.id == bear), "the Bear above got binned");
    assert!(
        g.players[1].library.first().is_some_and(|c| c.definition.name == "Forest"),
        "the named card is on top",
    );
}

/// Concerted Effort spreads one creature's flying across the whole team.
#[test]
fn concerted_effort_shares_keywords_at_upkeep() {
    use crabomination::card::Keyword as K;
    use crabomination::game::types::TurnStep;
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::concerted_effort());
    let flyer = g.add_card_to_battlefield(0, catalog::serra_angel());
    let ground = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(!g.computed_permanent(ground).unwrap().keywords().contains(&K::Flying));
    while !(g.step == TurnStep::Upkeep && g.turn_number > 1) {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    let kws = g.computed_permanent(ground).unwrap().keywords().to_vec();
    assert!(kws.contains(&K::Flying), "shared from Serra Angel");
    assert!(kws.contains(&K::Vigilance), "and vigilance");
    let _ = flyer;
}

// ── Gap wave 21 ──────────────────────────────────────────────────────────────

/// Cast `def` with mana pre-floated and drain the stack.
fn cast21(
    g: &mut GameState,
    seat: usize,
    def: crabomination::card::CardDefinition,
    target: Option<crabomination::game::types::Target>,
) -> CardId {
    let id = g.add_card_to_hand(seat, def);
    g.players[seat].mana_pool.add_colorless(20);
    for c in Color::ALL {
        g.players[seat].mana_pool.add(c, 10);
    }
    g.perform_action(GameAction::CastSpell {
        card_id: id,
        target,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast spell");
    drain_stack(g);
    id
}

/// Blood Funnel discounts your noncreature spells and taxes each one a creature.
#[test]
fn blood_funnel_discounts_then_taxes_noncreature_spells() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::blood_funnel());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    let card = g.players[0].hand.iter().find(|c| c.id == bolt).unwrap().clone();
    assert_eq!(
        crabomination::game::actions::cost_reduction_for_spell(&g, 0, &card, None),
        2,
        "noncreature spells get the full two generic off"
    );
    // No creature to feed it -> the spell is countered.
    g.players[0].mana_pool.add(Color::Red, 1);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)]));
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(crabomination::game::types::Target::Player(1)),
        additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 20, "countered — no damage");
}

/// Bottled Cloister banks the hand on an opponent's upkeep and hands it back
/// with a card on yours.
#[test]
fn bottled_cloister_banks_and_returns_the_hand() {
    use crabomination::game::types::TurnStep;
    let cloister_owner = 0;
    let mut g = two_player_game();
    let cloister = g.add_card_to_battlefield(cloister_owner, catalog::bottled_cloister());
    let held = g.add_card_to_hand(cloister_owner, catalog::grizzly_bears());
    g.add_card_to_library(cloister_owner, catalog::forest());
    g.active_player_idx = 1;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(
        g.exile.iter().any(|c| c.id == held && c.exiled_with == Some(cloister)),
        "banked under the Cloister"
    );
    g.active_player_idx = 0;
    g.fire_step_triggers(TurnStep::Upkeep);
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == held), "returned");
    assert_eq!(g.players[0].hand.len(), 2, "plus the draw");
}

/// Crown of Convergence pumps only the creatures sharing a color with a
/// revealed creature card on top, and its {G}{W} bottoms that card.
#[test]
fn crown_of_convergence_pumps_on_a_shared_color() {
    let mut g = two_player_game();
    let crown = g.add_card_to_battlefield(0, catalog::crown_of_convergence());
    let green = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let white = g.add_card_to_battlefield(0, catalog::serra_angel());
    g.players[0].library.clear();
    g.add_card_to_library(0, catalog::llanowar_elves());
    g.add_card_to_library(0, catalog::forest());
    assert_eq!(g.computed_permanent(green).unwrap().power, 3, "shares green");
    assert_eq!(g.computed_permanent(white).unwrap().power, 4, "no shared color");

    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: crown, ability_index: 0, target: None,
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("bottom the top card");
    drain_stack(&mut g);
    assert_eq!(g.computed_permanent(green).unwrap().power, 2, "top card is gone");
}

/// Dimir Doppelganger copies a graveyard creature and keeps its own ability.
#[test]
fn dimir_doppelganger_keeps_its_ability_after_copying() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let dop = g.add_card_to_battlefield(0, catalog::dimir_doppelganger());
    let corpse = g.add_card_to_graveyard(1, catalog::serra_angel());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add(Color::Black, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: dop, ability_index: 0, target: Some(Target::Permanent(corpse)),
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    let now = g.battlefield_find(dop).unwrap();
    assert_eq!(now.definition.name, "Serra Angel");
    assert_eq!(now.definition.activated_abilities.len(), 1, "kept the copy ability");
    assert!(g.exile.iter().any(|c| c.id == corpse));
}

/// Dimir Machinations strips the priciest card off the top three.
#[test]
fn dimir_machinations_exiles_from_the_top_three() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.players[1].library.clear();
    g.add_card_to_library(1, catalog::forest());
    let angel = g.add_card_to_library(1, catalog::serra_angel());
    g.add_card_to_library(1, catalog::grizzly_bears());
    cast21(&mut g, 0, catalog::dimir_machinations(), Some(Target::Player(1)));
    assert!(g.exile.iter().any(|c| c.id == angel), "the Angel was exiled");
    assert_eq!(g.players[1].library.len(), 2);
}

/// Bloodbond March reanimates every copy of a cast creature's name.
#[test]
fn bloodbond_march_reanimates_matching_names() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::bloodbond_march());
    let mine = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let ignored = g.add_card_to_graveyard(1, catalog::serra_angel());
    cast21(&mut g, 0, catalog::grizzly_bears(), None);
    assert!(g.battlefield_find(mine).is_some(), "your copy came back");
    assert!(g.battlefield_find(theirs).is_some(), "and theirs, under them");
    assert_eq!(g.battlefield_find(theirs).unwrap().controller, 1);
    assert!(g.battlefield_find(ignored).is_none(), "other names stay put");
}

/// Gaze of the Gorgon saves the blocked attacker and kills its blockers at
/// end of combat.
#[test]
fn gaze_of_the_gorgon_kills_what_it_fought() {
    use crabomination::game::types::{Attack, AttackTarget, Target, TurnStep};
    let mut g = two_player_game();
    let attacker = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let blocker = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(attacker);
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
    g.perform_action(GameAction::DeclareBlockers(vec![(blocker, attacker)]))
        .expect("block");
    cast21(&mut g, 0, catalog::gaze_of_the_gorgon(), Some(Target::Permanent(attacker)));
    while g.step != TurnStep::End {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.check_state_based_actions();
    assert!(g.battlefield_find(blocker).is_none(), "the blocker was destroyed");
    assert!(g.battlefield_find(attacker).is_some(), "regeneration saved the attacker");
}

/// Sisters of Stone Death lures a blocker, exiles it, then redeploys it.
#[test]
fn sisters_of_stone_death_eats_and_redeploys_a_blocker() {
    use crabomination::game::types::{Attack, AttackTarget, Target, TurnStep};
    let mut g = two_player_game();
    let sisters = g.add_card_to_battlefield(0, catalog::sisters_of_stone_death());
    let victim = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(sisters);
    for c in Color::ALL {
        g.players[0].mana_pool.add(c, 5);
    }
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(GameAction::ActivateAbility {
        card_id: sisters, ability_index: 0, target: Some(Target::Permanent(victim)),
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("lure");
    drain_stack(&mut g);
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: sisters,
        target: AttackTarget::Player(1),
    }]))
    .expect("attack");
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareBlockers(vec![(victim, sisters)]))
        .expect("forced block");
    for c in Color::ALL {
        g.players[0].mana_pool.add(c, 5);
    }
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(GameAction::ActivateAbility {
        card_id: sisters, ability_index: 1, target: Some(Target::Permanent(victim)),
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("exile the blocker");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == victim), "blocker exiled");
    g.perform_action(GameAction::ActivateAbility {
        card_id: sisters, ability_index: 2, target: None,
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("redeploy");
    drain_stack(&mut g);
    assert_eq!(
        g.battlefield_find(victim).map(|c| c.controller),
        Some(0),
        "redeployed under the Sisters' controller"
    );
}

// ── Gap wave 22 ──────────────────────────────────────────────────────────────

/// Cloudstone Curio bounces a permanent sharing a type with the entrant.
#[test]
fn cloudstone_curio_bounces_a_shared_type() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::cloudstone_curio());
    let old = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![old])]));
    cast21(&mut g, 0, catalog::serra_angel(), None);
    assert!(g.players[0].hand.iter().any(|c| c.id == old), "the older creature bounced");
}

/// Circu strips a card per blue/black cast and locks its name for opponents.
#[test]
fn circu_locks_the_names_it_exiles() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let circu = g.add_card_to_battlefield(0, catalog::circu_dimir_lobotomist());
    g.players[1].library.clear();
    let top = g.add_card_to_library(1, catalog::grizzly_bears());
    // A blue cast strips the top card of the targeted library.
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Target(Target::Player(1))]));
    let spell = g.add_card_to_hand(0, catalog::counterspell());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: spell, target: None, additional_targets: vec![],
        mode: None, x_value: None,
    })
    .expect("cast a blue spell");
    drain_stack(&mut g);
    assert!(
        g.exile.iter().any(|c| c.id == top && c.exiled_with == Some(circu)),
        "stripped and linked to Circu"
    );
    let blocked = g.add_card_to_hand(1, catalog::grizzly_bears());
    g.players[1].mana_pool.add(Color::Green, 2);
    assert!(
        g.perform_action(GameAction::CastSpell {
            card_id: blocked, target: None, additional_targets: vec![],
            mode: None, x_value: None,
        })
        .is_err(),
        "the opponent can't cast that name"
    );
}

/// Sins of the Past lets a graveyard spell be recast for free and exiles both.
#[test]
fn sins_of_the_past_frees_a_graveyard_spell() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let sins = cast21(&mut g, 0, catalog::sins_of_the_past(), Some(Target::Permanent(bolt)));
    assert!(g.exile.iter().any(|c| c.id == sins), "Sins exiled itself");
    let granted = g.players[0].graveyard.iter().find(|c| c.id == bolt).expect("Bolt still there");
    let perm = granted.may_play_until.as_ref().expect("castable from the graveyard");
    assert!(perm.exile_after, "and it exiles instead of returning");
}

/// Mindleech Mass casts the best card out of the defender's hand.
#[test]
fn mindleech_mass_casts_from_the_defenders_hand() {
    use crabomination::game::types::{Attack, AttackTarget, TurnStep};
    let mut g = two_player_game();
    let mass = g.add_card_to_battlefield(0, catalog::mindleech_mass());
    g.clear_sickness(mass);
    let angel = g.add_card_to_hand(1, catalog::serra_angel());
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: mass,
        target: AttackTarget::Player(1),
    }]))
    .expect("attack");
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    assert!(
        g.battlefield_find(angel).is_some_and(|c| c.controller == 0),
        "the stolen Angel entered under the attacker"
    );
}

/// Reroute points a single-target activated ability somewhere else.
#[test]
fn reroute_retargets_an_activated_ability() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let prodigal = g.add_card_to_battlefield(0, catalog::prodigal_pyromancer());
    g.clear_sickness(prodigal);
    g.add_card_to_library(0, catalog::forest());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.perform_action(GameAction::ActivateAbility {
        card_id: prodigal, ability_index: 0, target: Some(Target::Permanent(mine)),
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("ping my bear");
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Target(Target::Player(1))]));
    // CR 115.1 — the ability itself, not its source.
    let ability = g.top_ability_of(prodigal).expect("an ability on the stack");
    cast21(&mut g, 0, catalog::reroute(), Some(Target::Permanent(ability)));
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 19, "the ping went upstairs instead");
    assert_eq!(g.battlefield_find(mine).map(|c| c.damage), Some(0));
}

/// …and the retargeter is asked, rather than the decider answering for them.
/// The pick went to `self.decider`, so a `wants_ui` caster — every training seat
/// — was never asked where the ability went. Routing it needed the arm split
/// first: both legal sets are computed against the stack item as it stands
/// (the primary's excludes the CURRENT target), so writing a pick before the
/// next ask would move the next ask's legal set and a re-run would pose a
/// different question in the same cursor slot.
#[test]
fn reroute_asks_the_caster_where_the_ability_goes() {
    use crabomination::decision::DecisionAnswer;
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    g.players[0].wants_ui = true;
    let prodigal = g.add_card_to_battlefield(0, catalog::prodigal_pyromancer());
    g.clear_sickness(prodigal);
    g.add_card_to_library(0, catalog::forest());
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.perform_action(GameAction::ActivateAbility {
        card_id: prodigal, ability_index: 0, target: Some(Target::Permanent(mine)),
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("ping my bear");
    // Cast by hand: `cast21` drains, and the Reroute resolution suspends with
    // the Pyromancer's ping still on the stack — which `drain_stack` unwraps.
    let spell = g.add_card_to_hand(0, catalog::reroute());
    g.players[0].mana_pool.add_colorless(20);
    for c in Color::ALL {
        g.players[0].mana_pool.add(c, 10);
    }
    g.perform_action(GameAction::CastSpell {
        card_id: spell,
        target: Some(Target::Permanent(g.top_ability_of(prodigal).expect("an ability on the stack"))),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast Reroute");
    while !g.stack.is_empty() && g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert!(g.pending_decision.is_some(), "the caster is asked");
    g.submit_decision(DecisionAnswer::Target(Target::Player(1))).expect("send it upstairs");
    while !g.stack.is_empty() && g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert!(g.pending_decision.is_none(), "the resolution finished");
    assert_eq!(g.players[1].life, 19, "the ping went where the CASTER chose");
    assert_eq!(g.battlefield_find(mine).map(|c| c.damage), Some(0));
}

/// Warp World shuffles everyone's board away and redeploys off the top.
#[test]
fn warp_world_redeploys_from_the_library() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.players[0].library.clear();
    g.add_card_to_library(0, catalog::serra_angel());
    cast21(&mut g, 0, catalog::warp_world(), None);
    assert_eq!(
        g.battlefield.iter().filter(|c| c.controller == 0).count(),
        1,
        "one permanent in, one revealed and redeployed"
    );
    assert_eq!(g.players[0].library.len(), 1, "the other revealed card is bottomed");
}

/// Chorus of the Conclave buys extra +1/+1 counters with leftover mana.
#[test]
fn chorus_of_the_conclave_buys_counters_with_extra_mana() {
    use crabomination::card::CounterType;
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::chorus_of_the_conclave());
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Amount(3)]));
    let bear = cast21(&mut g, 0, catalog::grizzly_bears(), None);
    assert_eq!(
        g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne),
        3,
        "three extra mana, three counters"
    );
}

/// Flickerform blinks the host and its other Auras, restoring the attachments.
#[test]
fn flickerform_blinks_the_host_and_reattaches_auras() {
    use crabomination::game::types::{Target, TurnStep};
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let form = cast21(&mut g, 0, catalog::flickerform(), Some(Target::Permanent(bear)));
    let other = cast21(&mut g, 0, catalog::pacifism(), Some(Target::Permanent(bear)));
    assert_eq!(g.battlefield_find(form).unwrap().attached_to, Some(bear));
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: form, ability_index: 0, target: None,
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("blink");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "the host is in exile");
    while g.step != TurnStep::End {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::PassPriority).expect("pass");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some(), "the host came back");
    assert_eq!(
        g.battlefield_find(other).and_then(|c| c.attached_to),
        Some(bear),
        "the other Aura came back attached"
    );
}

/// CR 608.2c — Flickerform's "If you do, return the other cards": under
/// Containment Priest the host is exiled instead of returning, so the Auras
/// stay in exile too.
#[test]
fn flickerform_leaves_the_auras_exiled_when_the_host_cant_return() {
    use crabomination::game::types::{Target, TurnStep};
    let mut g = two_player_game();
    g.add_card_to_battlefield(1, catalog::containment_priest());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let form = cast21(&mut g, 0, catalog::flickerform(), Some(Target::Permanent(bear)));
    let other = cast21(&mut g, 0, catalog::pacifism(), Some(Target::Permanent(bear)));
    g.players[0].mana_pool.add(Color::White, 2);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::ActivateAbility {
        card_id: form, ability_index: 0, target: None,
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("blink");
    drain_stack(&mut g);
    while g.step != TurnStep::End {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::PassPriority).expect("pass");
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_none(), "Containment Priest exiled the returning host");
    let exiled = |id| g.exile.iter().any(|c| c.id == id);
    assert!(exiled(other), "no host came back, so Pacifism stays exiled");
    assert!(exiled(form), "and so does Flickerform");
}

/// Breath of Fury trades its host for an untap and an extra combat.
#[test]
fn breath_of_fury_buys_an_extra_combat() {
    use crabomination::game::types::{Attack, AttackTarget, Target, TurnStep};
    let mut g = two_player_game();
    let host = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let spare = g.add_card_to_battlefield(0, catalog::serra_angel());
    g.clear_sickness(host);
    g.clear_sickness(spare);
    let aura = cast21(&mut g, 0, catalog::breath_of_fury(), Some(Target::Permanent(host)));
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.perform_action(GameAction::DeclareAttackers(vec![Attack {
        attacker: host,
        target: AttackTarget::Player(1),
    }]))
    .expect("attack");
    while g.step != TurnStep::EndCombat {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    drain_stack(&mut g);
    assert!(g.battlefield_find(host).is_none(), "the host was sacrificed");
    assert_eq!(
        g.battlefield_find(aura).and_then(|c| c.attached_to),
        Some(spare),
        "the Aura moved to another creature"
    );
    // The banked phase turns into a second declare-attackers step this turn.
    let turn = g.turn_number;
    let mut saw_second_combat = false;
    for _ in 0..60 {
        g.perform_action(GameAction::PassPriority).expect("pass");
        if g.turn_number != turn {
            break;
        }
        if g.step == TurnStep::DeclareAttackers {
            saw_second_combat = true;
            break;
        }
    }
    assert!(saw_second_combat, "an extra combat phase followed");
}

/// Sunforger unattaches to fetch and free-cast a cheap red or white instant.
#[test]
fn sunforger_unattaches_to_cast_an_instant() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let forge = g.add_card_to_battlefield(0, catalog::sunforger());
    g.battlefield_find_mut(forge).unwrap().attached_to = Some(bear);
    g.players[0].library.clear();
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: forge, ability_index: 0, target: None,
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("unattach and fetch");
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(forge).unwrap().attached_to, None, "unattached as a cost");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bolt), "the Bolt was cast");
    assert_eq!(g.players[1].life, 17);
}

/// Sunforger's library search is a search: under an opponent's Opposition
/// Agent the instant it finds is exiled for the Agent's controller, uncast.
#[test]
fn sunforger_search_is_hijacked_by_opposition_agent() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let forge = g.add_card_to_battlefield(0, catalog::sunforger());
    g.battlefield_find_mut(forge).unwrap().attached_to = Some(bear);
    g.add_card_to_battlefield(1, catalog::opposition_agent());
    g.players[0].library.clear();
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.perform_action(GameAction::ActivateAbility {
        card_id: forge, ability_index: 0, target: None,
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("unattach and fetch");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 20, "nothing was cast");
    let exiled = g.exile.iter().find(|c| c.id == bolt).expect("exiled");
    assert_eq!(exiled.may_play_until.as_ref().map(|m| m.player), Some(1));
}

/// Sunforger's search is the searcher's pick (CR 701.19): with a Bolt and a
/// Lightning Helix in the library it always took the higher mana value;
/// asked, it casts the Bolt.
#[test]
fn sunforger_casts_the_instant_its_searcher_picks() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let forge = g.add_card_to_battlefield(0, catalog::sunforger());
    g.battlefield_find_mut(forge).unwrap().attached_to = Some(bear);
    g.players[0].library.clear();
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt());
    let helix = g.add_card_to_library(0, catalog::lightning_helix());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::White, 1);
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Cards(vec![bolt]), DecisionAnswer::Bool(true)]));
    g.perform_action(GameAction::ActivateAbility {
        card_id: forge, ability_index: 0, target: None,
        additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("unattach and fetch");
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bolt), "the picked Bolt was cast");
    assert!(g.players[0].library.iter().any(|c| c.id == helix), "the Helix stayed");
}

/// Eye of the Storm banks each instant/sorcery and replays the whole pile.
#[test]
fn eye_of_the_storm_replays_its_exile_pile() {
    use crabomination::game::types::Target;
    let mut g = two_player_game();
    let eye = g.add_card_to_battlefield(0, catalog::eye_of_the_storm());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cast the Bolt");
    drain_stack(&mut g);
    assert!(
        g.exile.iter().any(|c| c.id == bolt && c.exiled_with == Some(eye)),
        "the original is banked under the Eye"
    );
    assert_eq!(g.players[1].life, 17, "a free copy resolved instead");
}

/// Master Warcraft hands the caster both declarations: on the opponent's turn
/// the defender declares the *attackers*, and the active player can't.
#[test]
fn master_warcraft_moves_the_attack_declaration() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    let mw = g.add_card_to_hand(1, catalog::master_warcraft());
    g.players[1].mana_pool.add(Color::Red, 4);
    g.step = TurnStep::BeginCombat;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: mw, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast on the opponent's turn");
    drain_stack(&mut g);
    assert_eq!(g.combat_chooser, Some(1));

    // Entering Declare Attackers hands priority to the chooser, and the active
    // player's own declaration is rejected.
    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.player_with_priority(), 1, "the chooser declares");
    g.priority.player_with_priority = 0;
    assert!(matches!(
        g.declare_attackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }]),
        Err(GameError::NotYourPriority)
    ));
    g.priority.player_with_priority = 1;
    g.declare_attackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }])
        .expect("the chooser declares the active player's attackers");
    assert_eq!(g.attacking.len(), 1);
}

/// The block declaration moves too, and only the chooser may submit it.
#[test]
fn master_warcraft_moves_the_block_declaration() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    let wall = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let mw = g.add_card_to_hand(0, catalog::master_warcraft());
    g.players[0].mana_pool.add(Color::White, 4);
    g.step = TurnStep::BeginCombat;
    g.perform_action(GameAction::CastSpell {
        card_id: mw, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("cast on our own turn");
    drain_stack(&mut g);

    while g.step != TurnStep::DeclareAttackers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    g.declare_attackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }])
        .expect("declare");
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.player_with_priority(), 0, "the chooser declares blocks");
    // The defender can no longer block with its own creature.
    g.priority.player_with_priority = 1;
    assert!(matches!(g.declare_blockers(vec![(wall, bear)]), Err(GameError::NotYourPriority)));
    g.priority.player_with_priority = 0;
    g.declare_blockers(vec![]).expect("the chooser declines all blocks");
    assert!(g.blockers_declared());
}

/// "Cast only before attackers are declared" — illegal once they're on board.
#[test]
fn master_warcraft_cant_be_cast_after_attackers() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    let mw = g.add_card_to_hand(1, catalog::master_warcraft());
    g.players[1].mana_pool.add(Color::Red, 4);
    g.step = TurnStep::DeclareAttackers;
    g.declare_attackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }])
        .expect("declare");
    g.priority.player_with_priority = 1;
    assert!(g.perform_action(GameAction::CastSpell {
        card_id: mw, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .is_err());
}
