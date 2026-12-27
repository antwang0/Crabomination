//! Cards no test had played that pair two pieces no played card pairs, third part.

use crabomination::card::{CardType, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{drain_stack, GameState};
use crabomination::mana::Color;

use super::judge_kit::*;

fn held(g: &GameState, seat: usize) -> usize {
    g.players[seat].hand.len()
}

/// Its own point of damage may be the death it waits for.
#[test]
fn initiate_of_blood() {
    let mut g = pod(2);
    let ogre = ready(&mut g, 0, catalog::initiate_of_blood());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    assert!(!activate(&mut g.clone(), ogre, 0, &[perm(giant)]), "not damaged yet");
    cast(&mut g, catalog::shock(), &[perm(giant)]);
    assert!(activate(&mut g, ogre, 0, &[perm(giant)]));
    assert_eq!((on_board(&g, giant), name(&g, ogre)), (false, "Goka the Unjust"));
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::shock(), &[perm(wurm)]);
    g.battlefield_find_mut(ogre).unwrap().tapped = false;
    assert!(activate(&mut g, ogre, 0, &[perm(wurm)]));
    assert!(!on_board(&g, wurm));
}

/// Opponents attacked this turn, each once, wherever the attackers are by now.
#[test]
fn militant_angel() {
    let mut g = pod(4);
    let bears: Vec<_> = (0..3).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    assert!(attack_all(&mut g, &[(bears[0], 1), (bears[1], 1), (bears[2], 3)]));
    destroy(&mut g, bears[2]);
    enters(&mut g, 0, catalog::militant_angel());
    assert_eq!(of_name(&g, "Knight").len(), 2);
}

/// The next spell, and only that one, this turn.
#[test]
fn flockchaser_phantom() {
    let mut g = pod(2);
    let ghost = ready(&mut g, 0, catalog::flockchaser_phantom());
    let helpers: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::fugitive_wizard())).collect();
    let convoke = |g: &mut GameState, helper| {
        let card_id = hand(g, 0, catalog::opt());
        g.players[0].mana_pool = Default::default();
        g.priority.player_with_priority = 0;
        let ok = g
            .perform_action(GameAction::CastSpellConvoke {
                card_id,
                target: None,
                additional_targets: vec![],
                mode: None,
                x_value: None,
                convoke_creatures: vec![helper],
            })
            .is_ok();
        drain_stack(g);
        ok
    };
    assert!(!convoke(&mut g.clone(), helpers[0]));
    assert!(attack(&mut g, ghost, 1));
    assert!(convoke(&mut g, helpers[0]));
    assert!(!convoke(&mut g, helpers[1]));
}

/// No life is no loss, and a -1/-1 counter finds nowhere to go.
#[test]
fn darksteel_angel() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::darksteel_angel());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    for (id, n) in [(bear, 0), (theirs, 1)] {
        let e = crabomination::effect::Effect::AddCounter {
            what: crabomination::effect::Selector::This,
            kind: CounterType::MinusOneMinusOne,
            amount: crabomination::effect::Value::ONE,
        };
        resolve(&mut g, &e, id, 1);
        assert_eq!(count(&g, id, CounterType::MinusOneMinusOne), n);
    }
    g.players[0].life = 1;
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert!(!g.is_game_over());
    let ev = g.resolve_effect(
        &crabomination::effect::Effect::Exile { what: crabomination::effect::Selector::This },
        &crabomination::game::effects::EffectContext::for_ability(angel, 1, None),
    );
    g.dispatch_triggers_for_events(&ev.unwrap());
    settle(&mut g);
    assert!(g.is_game_over());
}

/// Two damage a card from level two; level three finds one and throws one away.
#[test]
fn cool_but_rude() {
    let mut g = pod(3);
    let class = ready(&mut g, 0, catalog::cool_but_rude());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let card = hand(&mut g, 0, catalog::island());
    script(&mut g, [yes(), DecisionAnswer::Discard(vec![card])]);
    assert!(attack(&mut g, bear, 1));
    assert!(in_graveyard(&g, 0, card) && held(&g, 0) == 1, "{}", asked(&g));
    assert_eq!(g.players[2].life, 20);
    combat(&mut g);
    assert!(activate(&mut g, class, 0, &[]));
    assert!(activate(&mut g, class, 1, &[]));
    assert_eq!((g.players[1].life, g.players[2].life), (16, 18), "the random discard is heard");
    assert_eq!(held(&g, 0), 1);
}

/// Spliced onto Arcane for a tapped white creature.
#[test]
fn hundred_talon_strike() {
    let mut g = pod(2);
    let knight = ready(&mut g, 0, catalog::elite_vanguard());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::hundred_talon_strike(), &[perm(bear)]);
    assert!(pt(&g, bear) == (3, 2) && has(&g, bear, Keyword::FirstStrike));
    assert!(!tapped(&g, knight));
}

/// The whole graveyard or the spell; an empty one is easily exiled.
#[test]
fn grip_of_amnesia() {
    for cards in [2, 0] {
        let mut g = pod(2);
        for _ in 0..cards {
            bury(&mut g, 1, catalog::island());
        }
        let spell = announce(&mut g, 1, catalog::inspiration(), &[Target::Player(1)]);
        cast_by(&mut g, 0, catalog::grip_of_amnesia(), &[perm(spell)]);
        assert_eq!(held(&g, 0), 1);
        assert_eq!((held(&g, 1), g.players[1].graveyard.len()), (2, 1), "{cards}: its graveyard for the spell");
    }
}

/// Whatever it deals combat damage to, blocking or blocked, past a regeneration shield.
#[test]
fn mephitic_ooze() {
    let mut g = pod(2);
    let ooze = ready(&mut g, 0, catalog::mephitic_ooze());
    ready(&mut g, 0, catalog::ornithopter());
    let troll = ready(&mut g, 1, catalog::drudge_skeletons());
    let wall = ready(&mut g, 1, catalog::wall_of_wood());
    assert_eq!(pt(&g, ooze), (1, 5));
    assert!(activate_by(&mut g, 1, troll, 0, &[]));
    drain_stack(&mut g);
    assert!(attack(&mut g, ooze, 1));
    assert!(block(&mut g, &[(wall, ooze)]));
    combat(&mut g);
    assert!(!on_board(&g, wall) && on_board(&g, ooze));
}

/// The tenth creature turns it; the token counts.
#[test]
fn orochi_eggwatcher() {
    let mut g = pod(2);
    let egg = ready(&mut g, 0, catalog::orochi_eggwatcher());
    for _ in 0..7 {
        ready(&mut g, 0, catalog::grizzly_bears());
    }
    assert!(activate(&mut g, egg, 0, &[]));
    assert_eq!(name(&g, egg), "Orochi Eggwatcher");
    g.battlefield_find_mut(egg).unwrap().tapped = false;
    assert!(activate(&mut g, egg, 0, &[]));
    assert_eq!(name(&g, egg), "Shidako, Broodmistress");
    let snake = of_name(&g, "Snake")[0];
    script(&mut g, [DecisionAnswer::Cards(vec![snake])]);
    assert!(activate(&mut g, egg, 0, &[perm(egg)]));
    assert_eq!(pt(&g, egg), (6, 6));
}

/// Up when they play a land, back down when you do; a land merely put there is neither.
#[test]
fn hidden_stag() {
    let mut g = pod(2);
    let stag = ready(&mut g, 0, catalog::hidden_stag());
    let kinds = |g: &GameState| g.computed_permanent(stag).unwrap().card_types().iter().cloned().collect::<Vec<CardType>>();
    enters(&mut g, 1, catalog::forest());
    assert_eq!(kinds(&g), [CardType::Enchantment]);
    g.active_player_idx = 1;
    let land = hand(&mut g, 1, catalog::forest());
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::PlayLand(land)).unwrap();
    drain_stack(&mut g);
    assert_eq!((kinds(&g), pt(&g, stag)), (vec![CardType::Creature], (3, 2)));
    g.active_player_idx = 0;
    let land = hand(&mut g, 0, catalog::forest());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::PlayLand(land)).unwrap();
    drain_stack(&mut g);
    assert_eq!(kinds(&g), [CardType::Enchantment]);
}

/// The creature's mana value is the X that was paid; its mana pays for X spells alone.
#[test]
fn anina_natural_parallelist() {
    let mut g = pod(2);
    let anina = ready(&mut g, 0, catalog::anina_natural_parallelist());
    announce_x(&mut g, 0, catalog::fireball(), &[Target::Player(1)], Some(3));
    drain_stack(&mut g);
    let made: Vec<_> = g.battlefield.iter().filter(|c| c.controller == 0 && c.id != anina).collect();
    assert_eq!(made.len(), 1);
    assert!(made[0].definition.is_creature() && made[0].definition.cost.cmc() == 3, "{}", made[0].definition.name);
}

/// "A spell" is no land, and none may be cast above four.
#[test]
fn barals_expertise() {
    let mut g = pod(2);
    let theirs = ready(&mut g, 1, catalog::sol_ring());
    let (land, wurm, bear) =
        (hand(&mut g, 0, catalog::island()), hand(&mut g, 0, catalog::craw_wurm()), hand(&mut g, 0, catalog::grizzly_bears()));
    script(&mut g, [DecisionAnswer::Cards(vec![bear]), yes()]);
    cast(&mut g, catalog::barals_expertise(), &[perm(theirs)]);
    assert_eq!(held(&g, 1), 1);
    assert!(on_board(&g, bear) && !on_board(&g, wurm) && !on_board(&g, land), "{}", asked(&g));
    let mut g = pod(2);
    let land = hand(&mut g, 0, catalog::island());
    script(&mut g, [DecisionAnswer::Cards(vec![land]), yes()]);
    cast(&mut g, catalog::barals_expertise(), &[]);
    assert!(!on_board(&g, land), "{}", asked(&g));
}

/// It wants black or green company in the same attack.
#[test]
fn scarred_puma() {
    let mut g = pod(2);
    let puma = ready(&mut g, 0, catalog::scarred_puma());
    let (green, white) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::elite_vanguard()));
    assert!(!attack(&mut g.clone(), puma, 1));
    assert!(!attack_all(&mut g.clone(), &[(puma, 1), (white, 1)]));
    assert!(attack_all(&mut g, &[(puma, 1), (green, 1)]));
}

/// Each creature's own controller chooses, creature by creature.
#[test]
fn hunted_by_the_family() {
    let mut g = pod(3);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let wurm = ready(&mut g, 2, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Amount(0), DecisionAnswer::Amount(1)]);
    cast(&mut g, catalog::hunted_by_the_family(), &[perm(angel), perm(wurm)]);
    assert!(pt(&g, angel) == (1, 1) && !flying(&g, angel), "{}", asked(&g));
    let copies = of_name(&g, "Craw Wurm");
    assert_eq!(copies.iter().filter(|&&c| g.battlefield_find(c).unwrap().controller == 0).count(), 1);
    assert_eq!(pt(&g, wurm), (6, 4));
}

/// The copy arrives attacking, is gone at the end step, and the Crasher stays tapped a turn.
#[test]
fn sandstorm_crasher() {
    let mut g = pod(2);
    let bull = ready(&mut g, 0, catalog::sandstorm_crasher());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes(), DecisionAnswer::Target(perm(wurm))]);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::DeclareAttackersExerting {
        attacks: vec![crabomination::game::types::Attack {
            attacker: bull,
            target: crabomination::game::types::AttackTarget::Player(1),
        }],
        exert: vec![bull],
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(of_name(&g, "Craw Wurm").len(), 2, "{}", asked(&g));
    combat(&mut g);
    assert_eq!(g.players[1].life, 20 - 3 - 6);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(of_name(&g, "Craw Wurm").len(), 1);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(tapped(&g, bull));
}

/// Smaller creatures can't block it, and turned up it fetches any card.
#[test]
fn den_protector() {
    let mut g = pod(2);
    let den = ready(&mut g, 0, catalog::den_protector());
    let (small, even) = (ready(&mut g, 1, catalog::llanowar_elves()), ready(&mut g, 1, catalog::grizzly_bears()));
    assert!(attack(&mut g, den, 1));
    assert!(!block(&mut g.clone(), &[(small, den)]));
    assert!(block(&mut g, &[(even, den)]));
}

/// The ability is countered and what it came from destroyed.
#[test]
fn green_slime() {
    let mut g = pod(2);
    let dial = ready(&mut g, 1, catalog::jayemdae_tome());
    assert!(activate_by(&mut g, 1, dial, 0, &[]));
    cast_by(&mut g, 0, catalog::green_slime(), &[]);
    assert!(!on_board(&g, dial));
    assert_eq!(held(&g, 1), 0);
}

/// Three different modes of six, picked as it triggers.
#[test]
fn mishra_lost_to_phyrexia() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    let mishra = ready(&mut g, 0, catalog::mishra_lost_to_phyrexia());
    g.players[0].wants_ui = true;
    attack(&mut g, mishra, 1);
    for answer in [DecisionAnswer::Modes(vec![2, 4, 5]), DecisionAnswer::Target(perm(ring))] {
        if g.pending_decision.is_some() {
            g.perform_action(GameAction::SubmitDecision(answer)).unwrap();
        }
    }
    drain_stack(&mut g);
    assert!(!on_board(&g, ring) && !on_board(&g, elf), "{:?}", g.pending_decision);
    assert_eq!(of_name(&g, "Powerstone").len(), 2);
}

/// The new Warrior is attacking, untapped, and everything that attacks has menace.
#[test]
fn inquisitorial_rosette() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let badge = ready(&mut g, 0, catalog::inquisitorial_rosette());
    assert!(equip(&mut g, badge, bear));
    assert!(attack(&mut g, bear, 1));
    let agent = of_name(&g, "Astartes Warrior")[0];
    assert!(!tapped(&g, agent) && has(&g, agent, Keyword::Menace) && has(&g, bear, Keyword::Menace));
    combat(&mut g);
    assert_eq!(g.players[1].life, 16);
}

/// Only what already had a counter is safe; the proliferate comes after.
#[test]
fn mutational_advantage() {
    let mut g = pod(2);
    let (marked, plain) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears()));
    plus(&mut g, marked, 1);
    cast(&mut g, catalog::mutational_advantage(), &[]);
    assert_eq!(count(&g, marked, CounterType::PlusOnePlusOne), 2);
    assert!(!may_cast(&g, 1, catalog::shock(), &[perm(marked)]) && may_cast(&g, 1, catalog::shock(), &[perm(plain)]));
    cast(&mut g, catalog::pyroclasm(), &[]);
    assert_eq!((g.battlefield_find(marked).unwrap().damage, on_board(&g, plain)), (0, false));
}

/// Nothing shared, nothing prevented.
#[test]
fn guard_dogs() {
    for (mine, life) in [(catalog::grizzly_bears(), 20), (catalog::elite_vanguard(), 18)] {
        let mut g = pod(2);
        let dogs = ready(&mut g, 0, catalog::guard_dogs());
        ready(&mut g, 0, mine);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        assert!(activate(&mut g, dogs, 0, &[perm(bear)]));
        g.active_player_idx = 1;
        assert!(attack(&mut g, bear, 0));
        while g.step != TurnStep::PostCombatMain {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!(g.players[0].life, life);
    }
}

/// Home goes one that crewed it this turn, or nobody.
#[test]
fn getaway_car() {
    let mut g = pod(2);
    let car = ready(&mut g, 0, catalog::getaway_car());
    let (driver, other) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::hill_giant()));
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::Crew { vehicle: car, crew_creatures: vec![driver] }).unwrap();
    drain_stack(&mut g);
    g.players[0].wants_ui = true;
    assert!(attack(&mut g, car, 1));
    let Some(crabomination::decision::Decision::ChooseTarget { legal, .. }) = g.pending_decision.as_ref().map(|p| p.decision.clone()) else {
        panic!("{:?}", g.pending_decision)
    };
    assert!(legal.contains(&perm(driver)) && !legal.contains(&perm(other)), "{legal:?}");
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Target(perm(driver)))).unwrap();
    while !g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(!on_board(&g, driver) && on_board(&g, other));
}

/// Enters and becomes monstrous: two permanents, and once only.
#[test]
fn alpha_deathclaw() {
    let mut g = pod(2);
    let targets: Vec<_> = (0..3).map(|_| ready(&mut g, 1, catalog::sol_ring())).collect();
    script(&mut g, [DecisionAnswer::Target(perm(targets[0])), DecisionAnswer::Target(perm(targets[1]))]);
    let claw = cast(&mut g, catalog::alpha_deathclaw(), &[]);
    assert!(activate(&mut g, claw, 0, &[]));
    assert!(activate(&mut g, claw, 0, &[]));
    assert_eq!((of_name(&g, "Sol Ring").len(), pt(&g, claw)), (1, (10, 10)));
}

/// The color is chosen as it enters, and a blocker without flanking shrinks.
#[test]
fn pentarch_paladin() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Color(Color::Green)]);
    let knight = cast(&mut g, catalog::pentarch_paladin(), &[]);
    g.clear_sickness(knight);
    let (bear, ring) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::sol_ring()));
    assert!(!activate(&mut g.clone(), knight, 0, &[perm(ring)]));
    assert!(activate(&mut g, knight, 0, &[perm(bear)]));
    assert!(!on_board(&g, bear), "{}", asked(&g));
}

/// All the Zubera of the turn, whoever's, its own death with them.
#[test]
fn dripping_tongue_zubera() {
    let mut g = pod(2);
    for seat in [0, 0, 1] {
        ready(&mut g, seat, catalog::dripping_tongue_zubera());
    }
    cast(&mut g, catalog::damnation(), &[]);
    assert_eq!(of_name(&g, "Spirit").len(), 9);
}

/// The top card of the graveyard, no other.
#[test]
fn alms() {
    let mut g = pod(2);
    let shield = ready(&mut g, 0, catalog::alms());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let (under, top) = (bury(&mut g, 0, catalog::island()), bury(&mut g, 0, catalog::opt()));
    assert!(activate(&mut g, shield, 0, &[perm(bear)]));
    assert!(in_graveyard(&g, 0, under) && g.exile.iter().any(|c| c.id == top));
    cast_by(&mut g, 1, catalog::shock(), &[perm(bear)]);
    assert!(on_board(&g, bear));
}

/// The land's controller digs to the next land, and it all goes under.
#[test]
fn destroy_the_evidence() {
    let mut g = pod(2);
    let land = ready(&mut g, 1, catalog::forest());
    let dug: Vec<_> = (0..3).map(|_| on_top(&mut g, 1, catalog::opt())).collect();
    cast(&mut g, catalog::destroy_the_evidence(), &[perm(land)]);
    assert!(dug.iter().all(|&c| in_graveyard(&g, 1, c)));
    assert_eq!(g.players[1].graveyard.len(), 5);
}

/// What it would deal is prevented, and it stands taller by its mana value.
#[test]
fn kry_shield() {
    let mut g = pod(2);
    let shield = ready(&mut g, 0, catalog::kry_shield());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    assert!(activate(&mut g, shield, 0, &[perm(giant)]));
    assert_eq!(pt(&g, giant), (3, 7));
    fight_out(&mut g, &[(giant, 1)], &[]);
    assert_eq!(g.players[1].life, 20);
}

/// Twice X in mana, and each opponent's own hand is the measure.
#[test]
fn folio_of_fancies() {
    let mut g = pod(3);
    let book = ready(&mut g, 0, catalog::folio_of_fancies());
    assert!(activate_x(&mut g, book, 0, &[], Some(3), None));
    assert_eq!((held(&g, 0), held(&g, 1), held(&g, 2)), (3, 3, 3));
    hand(&mut g, 2, catalog::island());
    g.battlefield_find_mut(book).unwrap().tapped = false;
    assert!(activate(&mut g, book, 1, &[]));
    assert_eq!((g.players[0].graveyard.len(), g.players[1].graveyard.len(), g.players[2].graveyard.len()), (0, 3, 4));
    for _ in 0..5 {
        hand(&mut g, 0, catalog::island());
    }
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(held(&g, 0), 8, "no maximum hand size");
}

/// A Ninja at each opponent, for each copy.
#[test]
fn endless_foot_assault() {
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::endless_foot_assault());
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert_eq!((g.players[1].life, g.players[2].life), (17, 19));
}

/// Mana value three or more, by the die: a card each, a card, or the spell twice.
#[test]
fn mathise_surge_channeler() {
    for (roll, mine, theirs, life) in [(4, 1, 1, 15), (12, 1, 0, 15), (20, 0, 0, 10)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::mathise_surge_channeler());
        script(&mut g, [DecisionAnswer::DieRoll(roll)]);
        cast(&mut g, catalog::shock(), &[Target::Player(0)]);
        assert_eq!((held(&g, 0), held(&g, 1)), (0, 0), "mana value one");
        cast(&mut g, catalog::lava_axe(), &[Target::Player(1)]);
        assert_eq!((held(&g, 0), held(&g, 1), g.players[1].life), (mine, theirs, life), "{roll} {}", asked(&g));
    }
}
