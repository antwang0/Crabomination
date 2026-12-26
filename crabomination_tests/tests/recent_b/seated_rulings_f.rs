//! Cards read against their own rulings, sixth round.

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::decision::{Decision, DecisionAnswer};
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::GameState;
use crabomination::game::types::{GameAction, Target, TurnStep};

use super::judge_kit::*;

fn answer(g: &mut GameState, a: DecisionAnswer) {
    g.perform_action(GameAction::SubmitDecision(a)).unwrap();
}

/// CR 111.4 — a token with no name of its own is called by its subtypes, all of them.
#[test]
fn unnamed_tokens_go_by_every_subtype() {
    for (def, name) in [
        (catalog::master_splicer(), "Phyrexian Golem"),
        (catalog::wing_splicer(), "Phyrexian Golem"),
        (catalog::baron_bertram_graywater(), "Vampire Rogue"),
        (catalog::allied_reinforcements(), "Knight Ally"),
        (catalog::retrieve_the_esper(), "Robot Warrior"),
        (catalog::elspeth_suns_nemesis(), "Human Soldier"),
        (catalog::draconautics_engineer(), "Dinosaur Dragon"),
        (catalog::chocobo_racetrack(), "Bird"),
        (catalog::call_the_mountain_chocobo(), "Bird"),
    ] {
        assert!(format!("{def:?}").contains(&format!("name: \"{name}\"")), "{}", def.name);
    }
}

/// CR 601.2d / 603.3d — a person names several targets for Jugan's five, as it goes on the stack.
#[test]
fn jugan_divides_among_several() {
    let mut g = pod(2);
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    let jugan = ready(&mut g, 0, catalog::jugan_the_rising_star());
    let bears: Vec<CardId> = (0..2).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    let ctx = crabomination::game::effects::EffectContext::for_ability(jugan, 0, None);
    let ev = g.resolve_effect(&Effect::Destroy { what: Selector::This }, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    g.check_state_based_actions();
    for &b in &bears {
        assert!(matches!(g.pending_decision.as_ref().unwrap().decision, Decision::ChooseTarget { .. }));
        answer(&mut g, DecisionAnswer::Target(perm(b)));
    }
    while let Some(p) = &g.pending_decision {
        let a = match &p.decision {
            Decision::ChooseTarget { .. } => DecisionAnswer::DeclineTarget,
            _ => DecisionAnswer::DamageDivision(vec![2, 3]),
        };
        answer(&mut g, a);
    }
    crabomination::game::drain_stack(&mut g);
    assert_eq!(bears.iter().map(|&b| count(&g, b, CounterType::PlusOnePlusOne)).collect::<Vec<_>>(), [2, 3]);
}

/// "Up to one target artifact and up to one target creature": no artifact, and the creature is still theirs to name.
#[test]
fn don_and_leo_ask_for_the_creature() {
    let mut g = pod(2);
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    ready(&mut g, 0, catalog::don_leo_problem_solvers());
    ready(&mut g, 0, catalog::grizzly_bears());
    g.active_player_idx = 0;
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    assert!(matches!(g.pending_decision.as_ref().map(|p| &p.decision), Some(Decision::ChooseTarget { optional: true, .. })));
    answer(&mut g, DecisionAnswer::DeclineTarget);
    assert!(g.pending_decision.is_none());
}

/// "Dealt damage this way": the War Doctor's trigger, not the rest of his turn.
#[test]
fn the_war_doctor_exiles_only_this_way() {
    let mut g = pod(2);
    let doctor = ready(&mut g, 0, catalog::the_war_doctor());
    put(&mut g, doctor, CounterType::Time, 2);
    let (a, b) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears()));
    let hit = catalog::the_war_doctor().triggered_abilities[2].effect.clone();
    let mut ctx = crabomination::game::effects::EffectContext::for_ability(doctor, 0, None);
    ctx.targets = vec![perm(a)];
    g.resolve_effect(&hit, &ctx).unwrap();
    settle(&mut g);
    ctx.targets = vec![perm(b)];
    g.resolve_effect(&Effect::DealDamage { to: Selector::Target(0), amount: Value::Const(2) }, &ctx).unwrap();
    settle(&mut g);
    assert_eq!((exiled(&g, a), in_graveyard(&g, 1, b)), (true, true));
}

/// Lier gives flashback to an adventurer card's Adventure, not to the creature.
#[test]
fn lier_and_an_adventure() {
    let mut g = pod(2);
    let giant = bury(&mut g, 0, catalog::bonecrusher_giant());
    flood(&mut g, 0);
    let stomp = |g: &mut GameState| {
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastAdventure {
            card_id: giant,
            target: Some(Target::Player(1)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .is_ok()
    };
    assert!(!stomp(&mut g));
    ready(&mut g, 0, catalog::lier_disciple_of_the_drowned());
    assert!(stomp(&mut g));
    crabomination::game::drain_stack(&mut g);
    assert_eq!((life(&g, 1), exiled(&g, giant)), (18, true));
}

/// "Put each card exiled with it into its owner's hand": the one Fear of Abduction cost, too.
#[test]
fn fear_of_abduction_gives_both_back() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let fear = cast(&mut g, catalog::fear_of_abduction(), &[]);
    assert!(exiled(&g, mine) && exiled(&g, theirs));
    destroy(&mut g, fear);
    assert!(in_hand(&g, 0, mine) && in_hand(&g, 1, theirs));
}

/// Omen Machine's card is cast if able, liked or not.
#[test]
fn omen_machine_insists() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::omen_machine());
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Bool(false)]);
    begin(&mut g, 0, TurnStep::Draw);
    assert!(on_board(&g, bear));
}

/// "For each Elf you control" counts a noncreature one (Prowess of the Fair is a Kindred Enchantment — Elf).
#[test]
fn an_elf_need_not_be_a_creature() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::prowess_of_the_fair());
    cast(&mut g, catalog::elven_ambush(), &[]);
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// Pride Sovereign alone grows, for your other Cats.
#[test]
fn pride_sovereign_keeps_it_to_itself() {
    let mut g = pod(2);
    let lion = ready(&mut g, 0, catalog::pride_sovereign());
    let cat = ready(&mut g, 0, catalog::savannah_lions());
    let theirs = ready(&mut g, 1, catalog::savannah_lions());
    assert_eq!((pt(&g, lion), pt(&g, cat), pt(&g, theirs)), ((3, 3), (2, 1), (2, 1)));
}

/// "Enters with that many counters" is one placement: Hardened Scales adds one, whatever was sacrificed.
#[test]
fn shimatsu_and_hardened_scales() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hardened_scales());
    let lands: Vec<CardId> = (0..3).map(|_| ready(&mut g, 0, catalog::forest())).collect();
    script(&mut g, [DecisionAnswer::Cards(lands)]);
    let demon = cast(&mut g, catalog::shimatsu_the_bloodcloaked(), &[]);
    assert_eq!(count(&g, demon, CounterType::PlusOnePlusOne), 4);
}

/// "Counter target spell": Patron Wizard names nothing else, and needs one.
#[test]
fn patron_wizard_wants_a_spell() {
    let mut g = pod(2);
    let wizard = ready(&mut g, 0, catalog::patron_wizard());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(!activate_by(&mut g, 0, wizard, 0, &[]));
    assert!(!activate_by(&mut g, 0, wizard, 0, &[perm(bear)]));
    begin(&mut g, 1, TurnStep::PreCombatMain);
    let spell = announce(&mut g, 1, catalog::divination(), &[]);
    assert!(activate_by(&mut g, 0, wizard, 0, &[perm(spell)]));
}

/// Legion's Initiative exiles itself to pay: its anthem is gone while the ability waits.
#[test]
fn legions_initiative_pays_with_itself() {
    let mut g = pod(2);
    let ini = ready(&mut g, 0, catalog::legions_initiative());
    let goblin = ready(&mut g, 0, catalog::raging_goblin());
    assert_eq!(pt(&g, goblin), (2, 1));
    assert!(activate_by(&mut g, 0, ini, 0, &[]));
    assert_eq!((exiled(&g, ini), pt(&g, goblin)), (true, (1, 1)));
    crabomination::game::drain_stack(&mut g);
    assert!(exiled(&g, goblin));
    begin(&mut g, 1, TurnStep::BeginCombat);
    assert!(on_board(&g, goblin));
}

/// Dryad Arbor milled is a land card and a creature card: a Treasure and an Insect.
#[test]
fn old_rutstein_mills_dryad_arbor() {
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::dryad_arbor());
    enters(&mut g, 0, catalog::old_rutstein());
    assert_eq!((named(&g, "Treasure"), named(&g, "Insect")), (1, 1));
}

/// CR 601.2a — on the stack already, Proft counts seven others.
#[test]
fn proft_counts_the_others() {
    for (n, ok) in [(6, false), (7, true)] {
        let mut g = pod(2);
        for _ in 0..n {
            bury(&mut g, 0, catalog::forest());
        }
        let mut proft = catalog::proft_sinister_mastermind();
        proft.keywords.push(crabomination::card::Keyword::Flashback(proft.cost.clone()));
        proft.keywords.push(crabomination::card::Keyword::Flash);
        let id = bury(&mut g, 0, proft);
        flood(&mut g, 0);
        let cast = GameAction::CastFlashback { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(cast).is_ok(), ok, "{n}");
    }
}

/// The Elemental's sacrifice is the spell's doing: a creature with no abilities goes all the same.
#[test]
fn purphoross_intervention_takes_it_back() {
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::purphoross_intervention());
    assert!(cast_x(&mut g, id, &[], Some(3), Some(0)));
    let token = tokens(&g, 0)[0];
    assert!(g.battlefield_find(token).unwrap().definition.triggered_abilities.is_empty());
    end_step(&mut g, 0);
    assert!(tokens(&g, 0).is_empty());
}

/// CR 615.12: damage that can't be prevented is dealt, and the rest of "prevent that damage
/// and …" still happens (Bloatfly Swarm's and Gatta and Luzzu's rulings).
#[test]
fn unpreventable_damage_keeps_the_rest_of_the_replacement() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::leyline_of_punishment());
    let swarm = ready(&mut g, 0, catalog::bloatfly_swarm());
    let c = g.battlefield_find_mut(swarm).unwrap();
    c.remove_counters(CounterType::PlusOnePlusOne, 99);
    c.add_counters(CounterType::PlusOnePlusOne, 5);
    cast_by(&mut g, 1, catalog::shock(), &[perm(swarm)]);
    let c = g.battlefield_find(swarm).unwrap();
    assert_eq!((c.counter_count(CounterType::PlusOnePlusOne), c.damage), (3, 2));
    assert_eq!(g.players.iter().map(|p| p.rad_counters).collect::<Vec<_>>(), [2, 2]);

    let mut g = pod(2);
    ready(&mut g, 1, catalog::leyline_of_punishment());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Target(perm(wurm))]);
    cast_by(&mut g, 0, catalog::gatta_and_luzzu(), &[]);
    cast_by(&mut g, 1, catalog::shock(), &[perm(wurm)]);
    let c = g.battlefield_find(wurm).unwrap();
    assert_eq!((c.counter_count(CounterType::PlusOnePlusOne), c.damage), (2, 2));
}

/// Hinder: its caster, not the spell's owner, picks top or bottom.
#[test]
fn hinder_is_its_casters_choice() {
    for top in [false, true] {
        let mut g = pod(2);
        for _ in 0..3 {
            g.add_card_to_library(1, catalog::forest());
        }
        begin(&mut g, 1, TurnStep::PreCombatMain);
        let spell = announce(&mut g, 1, catalog::divination(), &[]);
        script(&mut g, [DecisionAnswer::Amount(u32::from(top))]);
        cast_by(&mut g, 0, catalog::hinder(), &[perm(spell)]);
        let lib = &g.players[1].library;
        assert_eq!(if top { lib.first() } else { lib.last() }.unwrap().id, spell);
    }
}

/// Glarecaster: the next damage to you, not only to it, goes where you say.
#[test]
fn glarecaster_guards_its_controller() {
    let mut g = pod(2);
    let bird = ready(&mut g, 0, catalog::glarecaster());
    flood(&mut g, 0);
    assert!(activate_by(&mut g, 0, bird, 0, &[Target::Player(1)]));
    crabomination::game::drain_stack(&mut g);
    let life = [g.players[0].life, g.players[1].life];
    cast_by(&mut g, 1, catalog::shock(), &[Target::Player(0)]);
    assert_eq!([g.players[0].life, g.players[1].life], [life[0], life[1] - 2]);
    cast_by(&mut g, 1, catalog::shock(), &[Target::Player(0)]);
    assert_eq!(g.players[0].life, life[0] - 2);
}
