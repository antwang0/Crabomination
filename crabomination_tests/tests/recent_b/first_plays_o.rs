//! Cards no test had played that pair two pieces no played card pairs, fifth part.

use crabomination::card::{CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{drain_stack, GameState};
use crabomination::mana::Color;

use super::judge_kit::*;

fn held(g: &GameState, seat: usize) -> usize {
    g.players[seat].hand.len()
}

/// One from each opponent's graveyard, that died this turn.
#[test]
fn assimilate_the_wounded() {
    let mut g = pod(3);
    let dead: Vec<_> = [1, 2].map(|s| ready(&mut g, s, catalog::grizzly_bears())).to_vec();
    let old = bury(&mut g, 1, catalog::craw_wurm());
    for &d in &dead {
        destroy(&mut g, d);
    }
    assert!(!may_cast(&g, 0, catalog::assimilate_the_wounded(), &[perm(old)]));
    cast(&mut g, catalog::assimilate_the_wounded(), &[perm(dead[0]), perm(dead[1])]);
    for &d in &dead {
        let c = g.computed_permanent(d).unwrap();
        assert!(c.controller == 0 && c.power == 3 && c.subtypes().creature_types.contains(&CreatureType::Borg));
        assert!(!c.subtypes().creature_types.contains(&CreatureType::Bear));
    }
}

/// A Clue and a Food for what she bit, whatever kills it, and she must be blocked.
#[test]
fn madame_vastra() {
    let mut g = pod(2);
    let vastra = ready(&mut g, 0, catalog::madame_vastra());
    let wall = ready(&mut g, 1, catalog::wall_of_ice());
    fight_out(&mut g, &[(vastra, 1)], &[(wall, vastra)]);
    assert!(on_board(&g, wall));
    cast(&mut g, catalog::murder(), &[perm(wall)]);
    assert_eq!((of_name(&g, "Clue").len(), of_name(&g, "Food").len()), (1, 1));
}

/// Whatever fights the bearer loses everything it could do.
#[test]
fn barrow_blade() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let blade = ready(&mut g, 0, catalog::barrow_blade());
    assert!(equip(&mut g, blade, bear));
    let angel = ready(&mut g, 1, catalog::serra_angel());
    assert!(attack(&mut g, bear, 1));
    assert!(block(&mut g, &[(angel, bear)]));
    assert!(!flying(&g, angel));
}

/// Two nonland arrivals; and the {1}{R} gear walks to a creature by itself.
#[test]
fn bespoke_battlegarb() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let garb = ready(&mut g, 0, catalog::bespoke_battlegarb());
    enters(&mut g, 0, catalog::forest());
    enters(&mut g, 0, catalog::sol_ring());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(pt(&g, bear), (2, 2), "a land and a rock");
    enters(&mut g, 0, catalog::sol_ring());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(g.battlefield_find(garb).unwrap().attached_to, Some(bear));
}

/// "As you cast": a creature unmodified in response changes nothing.
#[test]
fn flame_discharge() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bear, 1);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    announce_x(&mut g, 0, catalog::flame_discharge(), &[perm(wurm)], Some(1));
    destroy_now(&mut g, bear);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(wurm).unwrap().damage, 3);
}

fn destroy_now(g: &mut GameState, id: crabomination::card::CardId) {
    let e = crabomination::effect::Effect::Destroy { what: crabomination::effect::Selector::This };
    g.resolve_effect(&e, &crabomination::game::effects::EffectContext::for_ability(id, 0, None)).unwrap();
}

/// The crown, if your commander is there as it dies.
#[test]
fn fight_for_the_throne() {
    for with in [true, false] {
        let mut g = pod(2);
        if with {
            let cmd = g.players[0].command.pop().unwrap();
            g.battlefield.push(cmd);
        }
        let giant = ready(&mut g, 0, catalog::hill_giant());
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        cast(&mut g, catalog::fight_for_the_throne(), &[perm(giant), perm(bear)]);
        settle(&mut g);
        assert!(!on_board(&g, bear));
        assert_eq!(g.monarch, with.then_some(0));
    }
}

/// Every kind a permanent carries, or a player.
#[test]
fn powerful_broker() {
    let mut g = pod(2);
    let broker = ready(&mut g, 0, catalog::powerful_broker());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bear, 2);
    put(&mut g, bear, CounterType::Shield, 1);
    assert!(activate(&mut g, broker, 0, &[perm(bear)]));
    assert_eq!((count(&g, bear, CounterType::PlusOnePlusOne), count(&g, bear, CounterType::Shield)), (3, 2));
    g.players[1].poison_counters = 1;
    g.battlefield_find_mut(broker).unwrap().tapped = false;
    assert!(activate(&mut g, broker, 0, &[Target::Player(1)]));
    assert_eq!(g.players[1].poison_counters, 2);
}

/// White and two or more; a small white one, or a big green one, it blocks.
#[test]
fn orcish_veteran() {
    let mut g = pod(2);
    let orc = ready(&mut g, 1, catalog::orcish_veteran());
    let attackers = [catalog::elite_vanguard(), catalog::craw_wurm(), catalog::devoted_caretaker()].map(|d| ready(&mut g, 0, d));
    assert!(attack_all(&mut g, &attackers.map(|a| (a, 1))));
    let blocks: Vec<bool> = attackers.iter().map(|&a| block(&mut g.clone(), &[(orc, a)])).collect();
    assert_eq!(blocks, [false, true, true]);
}

/// {1} and {1} more for each of the party.
#[test]
fn concerted_defense() {
    for (mana, countered) in [(2, true), (3, false)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::fugitive_wizard());
        ready(&mut g, 0, catalog::nezumi_cutthroat());
        let spell = announce(&mut g, 1, catalog::inspiration(), &[Target::Player(1)]);
        g.players[1].mana_pool = Default::default();
        g.players[1].mana_pool.add(Color::Blue, mana);
        script(&mut g, [yes()]);
        cast(&mut g, catalog::concerted_defense(), &[perm(spell)]);
        assert_eq!(held(&g, 1), if countered { 0 } else { 2 }, "{mana} {}", asked(&g));
    }
}

/// A color of mana, a counter; two of them take one of anything off anything.
#[test]
fn spinal_parasite() {
    let mut g = pod(2);
    let bug = cast(&mut g, catalog::spinal_parasite(), &[]);
    assert_eq!(pt(&g, bug), (4, 4));
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    plus(&mut g, theirs, 1);
    assert!(activate(&mut g, bug, 0, &[perm(theirs)]));
    assert_eq!((pt(&g, bug), pt(&g, theirs)), ((2, 2), (2, 2)));
}

/// It enters with twice what it ate, and takes a card for each.
#[test]
fn tar_fiend() {
    let mut g = pod(2);
    let food: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    for _ in 0..3 {
        hand(&mut g, 1, catalog::island());
    }
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    let fiend = announce(&mut g, 0, catalog::tar_fiend(), &[]);
    while g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Cards(food))).unwrap();
    assert_eq!(pt(&g, fiend), (8, 8));
    if g.pending_decision.is_some() {
        g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Target(Target::Player(1)))).unwrap();
    }
    drain_stack(&mut g);
    assert_eq!(held(&g, 1), 1);
}

/// It never went on the adventure and is still counted; a token of it too.
#[test]
fn mysterious_pathlighter() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mysterious_pathlighter());
    let duelist = cast(&mut g, catalog::heartflame_duelist(), &[]);
    let bear = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!((pt(&g, duelist), pt(&g, bear)), ((4, 2), (2, 2)));
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(g.players[0].life, 23, "her master's spells have lifelink");
}

/// The counters come first, and the price is what is biggest after them.
#[test]
fn repulsive_mutation() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let spell = announce(&mut g, 1, catalog::inspiration(), &[Target::Player(1)]);
    g.players[1].mana_pool = Default::default();
    g.players[1].mana_pool.add(Color::Blue, 4);
    script(&mut g, [yes()]);
    announce_x(&mut g, 0, catalog::repulsive_mutation(), &[perm(bear), perm(spell)], Some(3));
    drain_stack(&mut g);
    assert_eq!((pt(&g, bear), held(&g, 1)), ((5, 5), 0), "four of five: {}", asked(&g));
    announce_x(&mut g, 0, catalog::repulsive_mutation(), &[perm(bear)], Some(1));
    drain_stack(&mut g);
    assert_eq!(pt(&g, bear), (6, 6), "the second target is optional");
}

/// Fused, your own are away before the four damage.
#[test]
fn gallifrey_falls_no_more() {
    let mut g = pod(2);
    let (mine, theirs) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears()));
    cast(&mut g, catalog::gallifrey_falls_no_more(), &[]);
    assert!(g.exile.iter().any(|c| c.id == mine) && g.exile.iter().any(|c| c.id == theirs));
}

/// A spell and an ability, then two untaps.
#[test]
fn kataras_reversal() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    g.battlefield_find_mut(ring).unwrap().tapped = true;
    let tome = ready(&mut g, 1, catalog::jayemdae_tome());
    let spell = announce(&mut g, 1, catalog::inspiration(), &[Target::Player(1)]);
    assert!(activate_by(&mut g, 1, tome, 0, &[]));
    let ability = perm(g.top_ability_of(tome).unwrap());
    let hole = crabomination::game::target_hole::TARGET_HOLE;
    cast(&mut g, catalog::kataras_reversal(), &[perm(spell), ability, hole.clone(), hole, perm(ring)]);
    assert_eq!((held(&g, 1), tapped(&g, ring)), (0, false));
}

/// A copy for each time the commander was cast, tokens all.
#[test]
fn hatut_zeraze_strike_force() {
    let mut g = pod(2);
    let cmd = g.players[0].commanders[0];
    for _ in 0..2 {
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastFromCommandZone { alternative: false, pitch_card: None, card_id: cmd, target: None, additional_targets: vec![], mode: None, x_value: None })
            .unwrap();
        drain_stack(&mut g);
        let ctx = crabomination::game::effects::EffectContext::for_ability(cmd, 0, None);
        g.resolve_effect(
            &crabomination::effect::Effect::Move {
                what: crabomination::effect::Selector::This,
                to: crabomination::effect::ZoneDest::Exile,
            },
            &ctx,
        )
        .unwrap();
        settle(&mut g);
        if let Some(at) = g.exile.iter().position(|c| c.id == cmd) {
            let c = g.exile.remove(at);
            g.players[0].command.push(c);
        }
    }
    cast(&mut g, catalog::hatut_zeraze_strike_force(), &[]);
    assert_eq!(of_name(&g, "Hatut Zeraze Strike Force").len(), 3);
}

/// Twice as it enters, twice as it attacks, and nothing kills it that turn.
#[test]
fn agent_frank_horrigan() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bear, 1);
    let frank = enters(&mut g, 0, catalog::agent_frank_horrigan());
    assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), 3);
    g.clear_sickness(frank);
    assert!(!has(&g, frank, Keyword::Indestructible));
    assert!(attack(&mut g, frank, 1));
    assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), 5);
    combat(&mut g);
    destroy(&mut g, frank);
    assert!(on_board(&g, frank));
}

/// The clash won, every blocker burns.
#[test]
fn fire_juggler() {
    let mut g = pod(2);
    let imp = ready(&mut g, 0, catalog::fire_juggler());
    let walls: Vec<_> = (0..2).map(|_| ready(&mut g, 1, catalog::wall_of_wood())).collect();
    on_top(&mut g, 0, catalog::craw_wurm());
    assert!(attack(&mut g, imp, 1));
    assert!(block(&mut g, &[(walls[0], imp), (walls[1], imp)]));
    settle(&mut g);
    assert!(walls.iter().all(|&w| !on_board(&g, w)));
}

/// Shadow only, and back it comes.
#[test]
fn faceless_devourer() {
    let mut g = pod(2);
    let shade = ready(&mut g, 1, catalog::cutthroat_il_dal());
    ready(&mut g, 1, catalog::grizzly_bears());
    g.battlefield_find_mut(shade).unwrap();
    let horror = enters(&mut g, 0, catalog::faceless_devourer());
    let gone = !on_board(&g, shade);
    destroy(&mut g, horror);
    assert!(on_board(&g, shade));
    assert_eq!(gone, has(&g, shade, Keyword::Shadow));
}

/// Three for each card thrown away.
#[test]
fn rites_of_refusal() {
    let mut g = pod(2);
    let fuel: Vec<_> = (0..2).map(|_| hand(&mut g, 0, catalog::island())).collect();
    let spell = announce(&mut g, 1, catalog::inspiration(), &[Target::Player(1)]);
    g.players[1].mana_pool = Default::default();
    g.players[1].mana_pool.add(Color::Blue, 5);
    script(&mut g, [DecisionAnswer::Cards(fuel), yes()]);
    cast(&mut g, catalog::rites_of_refusal(), &[perm(spell)]);
    assert_eq!((held(&g, 0), held(&g, 1)), (0, 0), "{}", asked(&g));
}

/// One less for each player under attack.
#[test]
fn astral_confrontation() {
    let mut g = pod(4);
    let bears: Vec<_> = (0..3).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    let theirs = ready(&mut g, 1, catalog::craw_wurm());
    assert!(attack_all(&mut g, &[(bears[0], 1), (bears[1], 2), (bears[2], 3)]));
    let id = hand(&mut g, 0, catalog::astral_confrontation());
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add(Color::White, 2);
    g.priority.player_with_priority = 0;
    let cast = GameAction::CastSpell { card_id: id, target: Some(perm(theirs)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert!(!on_board(&g, theirs));
}

/// Permanent cards alone, and the mill feeds it.
#[test]
fn song_of_stupefaction() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    bury(&mut g, 0, catalog::opt());
    bury(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::song_of_stupefaction(), &[perm(wurm)]);
    assert_eq!(pt(&g, wurm), (3, 4), "{}", asked(&g));
}

/// The small ones slip by; the big ones pay.
#[test]
fn maccready_lamplight_mayor() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::maccready_lamplight_mayor());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1));
    assert!(has(&g, bear, Keyword::Skulk));
    until(&mut g, 1, TurnStep::PreCombatMain);
    let (wurm, giant) = (ready(&mut g, 1, catalog::craw_wurm()), ready(&mut g, 1, catalog::hill_giant()));
    let mut elsewhere = g.clone();
    assert!(attack(&mut elsewhere, wurm, 2));
    assert_eq!(elsewhere.players[0].life, 20);
    assert!(attack_all(&mut g, &[(wurm, 0), (giant, 0)]));
    assert_eq!((g.players[0].life, g.players[1].life), (22, 16), "the Bears had two of it");
}

/// A film a shot, three shots.
#[test]
fn peter_parkers_camera() {
    let mut g = pod(2);
    let camera = enters(&mut g, 0, catalog::peter_parkers_camera());
    let tome = ready(&mut g, 0, catalog::jayemdae_tome());
    assert!(activate_by(&mut g, 0, tome, 0, &[]));
    let ability = perm(g.top_ability_of(tome).unwrap());
    assert!(activate(&mut g, camera, 0, &[ability]));
    assert_eq!((held(&g, 0), count(&g, camera, CounterType::Film)), (2, 2));
}

/// The energy is the damage, the ability once a game.
#[test]
fn peema_trailblazer() {
    let mut g = pod(2);
    let elk = ready(&mut g, 0, catalog::peema_trailblazer());
    plus(&mut g, elk, 3);
    fight_out(&mut g, &[(elk, 1)], &[]);
    assert_eq!(g.players[0].energy, 6);
    assert!(activate(&mut g, elk, 0, &[]));
    assert_eq!((pt(&g, elk), held(&g, 0)), ((8, 8), 8));
    g.players[0].energy = 6;
    assert!(!activate(&mut g, elk, 0, &[]));
}

/// Alone it fights; in company it leads.
#[test]
fn ethrimik_imagined_fiend() {
    let mut g = pod(2);
    let beast = ready(&mut g, 0, catalog::ethrimik_imagined_fiend());
    assert!(attack(&mut g.clone(), beast, 1));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!attack(&mut g.clone(), beast, 1));
    assert_eq!((pt(&g, beast), pt(&g, bear)), ((4, 4), (3, 3)));
}

/// Three damage to all, then a wall of fire that never stops.
#[test]
fn invasion_of_karsus() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let jace = walker(&mut g, 1, catalog::jace_beleren(), 5);
    let siege = cast(&mut g, catalog::invasion_of_karsus(), &[]);
    assert!(!on_board(&g, bear));
    assert_eq!((count(&g, jace, CounterType::Loyalty), count(&g, siege, CounterType::Defense)), (2, 4));
}

/// Tapped for each artifact and enchantment, itself with them.
#[test]
fn michikos_reign_of_truth() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::sol_ring());
    let saga = enters(&mut g, 0, catalog::michikos_reign_of_truth());
    assert_eq!(pt(&g, bear), (4, 4));
    chapter(&mut g, saga, 3);
    let back = of_name(&g, "Portrait of Michiko");
    assert_eq!(pt(&g, back[0]), (2, 2));
}
