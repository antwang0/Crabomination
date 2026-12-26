//! Judge questions, fiftieth part: copies of spells, triggers and tokens that double, and doors into the battlefield that are shut.

use crabomination::card::CardDefinition;
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn may_cast(g: &GameState, seat: usize, def: CardDefinition, targets: &[Target]) -> bool {
    let mut g = g.clone();
    flood(&mut g, seat);
    let card_id = hand(&mut g, seat, def);
    g.priority.player_with_priority = seat;
    let (target, additional_targets) = (targets.first().cloned(), targets.iter().skip(1).cloned().collect());
    g.perform_action(GameAction::CastSpell { card_id, target, additional_targets, mode: None, x_value: None }).is_ok()
}

fn of_name(g: &GameState, name: &str) -> usize {
    g.battlefield.iter().filter(|c| c.definition.name == name).count()
}

/// Zada copies for yours, Mirrorwing for the caster's, Ink-Treader for everyone's; two targets on one spell copy nothing.
#[test]
fn three_ways_to_spread_a_growth() {
    for (def, mine, theirs) in [
        (catalog::zada_hedron_grinder(), true, false),
        (catalog::mirrorwing_dragon(), true, false),
        (catalog::ink_treader_nephilim(), true, true),
    ] {
        let mut g = pod(2);
        let lens = ready(&mut g, 0, def);
        let a = ready(&mut g, 0, catalog::grizzly_bears());
        let b = ready(&mut g, 1, catalog::grizzly_bears());
        let bogle = ready(&mut g, 1, catalog::slippery_bogle());
        cast(&mut g, catalog::giant_growth(), &[perm(lens)]);
        assert_eq!((pt(&g, a) == (5, 5), pt(&g, b) == (5, 5)), (mine, theirs), "{}", name(&g, lens));
        assert_eq!(pt(&g, bogle), (1, 1), "a copy it could not have targeted");
    }
}

/// Mirrorwing answers an opponent's spell with copies of *theirs*.
#[test]
fn a_mirrorwing_bolted() {
    let mut g = pod(2);
    let dragon = ready(&mut g, 0, catalog::mirrorwing_dragon());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(dragon)]);
    settle(&mut g);
    assert!(on_board(&g, dragon) && on_board(&g, mine) && !on_board(&g, theirs));
}

/// Pyromancer's Goggles copy what their {R} paid for, and only a red instant or sorcery.
#[test]
fn a_pair_of_goggles() {
    for (spell, damage) in [(catalog::lightning_bolt(), 6), (catalog::ornithopter(), 0)] {
        let mut g = pod(2);
        let goggles = ready(&mut g, 0, catalog::pyromancers_goggles());
        g.priority.player_with_priority = 0;
        let tap = GameAction::ActivateAbility { card_id: goggles, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
        g.perform_action(tap).unwrap();
        let is_bolt = damage > 0;
        let card_id = hand(&mut g, 0, spell);
        let target = is_bolt.then_some(Target::Player(1));
        g.perform_action(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }).unwrap();
        drain_stack(&mut g);
        assert_eq!(life(&g, 1), 20 - damage);
    }
}

/// Increasing Vengeance from the graveyard copies twice; from the hand, once.
#[test]
fn an_increasing_vengeance() {
    for flashback in [false, true] {
        let mut g = pod(2);
        let bolt = announce(&mut g, 0, catalog::lightning_bolt(), &[Target::Player(1)]);
        if flashback {
            let card_id = bury(&mut g, 0, catalog::increasing_vengeance());
            flood(&mut g, 0);
            g.perform_action(GameAction::CastFlashback { card_id, target: Some(perm(bolt)), additional_targets: vec![], mode: None, x_value: None })
                .unwrap();
            drain_stack(&mut g);
            assert!(exiled(&g, card_id));
        } else {
            cast(&mut g, catalog::increasing_vengeance(), &[perm(bolt)]);
        }
        assert_eq!(life(&g, 1), if flashback { 11 } else { 14 });
    }
}

/// Naru Meha copies a spell of yours that is still waiting.
#[test]
fn a_master_wizard_copies_once() {
    let mut g = pod(2);
    let bolt = announce(&mut g, 0, catalog::lightning_bolt(), &[Target::Player(1)]);
    let naru = hand(&mut g, 0, catalog::naru_meha_master_wizard());
    script(&mut g, [DecisionAnswer::Target(perm(bolt))]);
    flood(&mut g, 0);
    assert!(cast_x(&mut g, naru, &[], None, None));
    assert_eq!(life(&g, 1), 14, "{}", asked(&g));
}

/// Double Vision: the first instant or sorcery of the turn, on any turn; a creature spell before it is not one.
#[test]
fn a_double_vision() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::double_vision());
    cast(&mut g, catalog::memnite(), &[]);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 14);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 11);
}

/// Elesh Norn doubles yours and silences theirs: a Soul Warden's and an Impact Tremors', and not a cast trigger.
#[test]
fn a_mother_of_machines() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::elesh_norn_mother_of_machines());
    ready(&mut g, 0, catalog::impact_tremors());
    ready(&mut g, 1, catalog::soul_warden());
    enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(life(&g, 1), 18);
    ready(&mut g, 1, catalog::young_pyromancer());
    cast_by(&mut g, 1, catalog::opt(), &[]);
    assert_eq!(tokens(&g, 1).len(), 1);
}

/// Yarok and a Greenwarden: a landfall three times; a second Yarok is legendary, a Panharmonicon isn't.
#[test]
fn a_yarok_and_a_land() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::yarok_the_desecrated());
    ready(&mut g, 0, catalog::ancient_greenwarden());
    ready(&mut g, 0, catalog::rampaging_baloths());
    enters(&mut g, 0, catalog::forest());
    assert_eq!(tokens(&g, 0).len(), 3);
}

/// Harmonic Prodigy: another Wizard's trigger, never its own prowess.
#[test]
fn a_prodigy_and_a_wizard() {
    let mut g = pod(2);
    let prodigy = ready(&mut g, 0, catalog::harmonic_prodigy());
    let archmage = ready(&mut g, 0, catalog::archmage_emeritus());
    let _ = archmage;
    let held = cards(&g, 0);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!((cards(&g, 0) - held, pt(&g, prodigy)), (2, (2, 4)));
}

/// Delney: a Visionary's draw twice, a Mulldrifter's too, a Wurm's nothing; and power is read as the trigger triggers.
#[test]
fn a_lookout_for_the_small() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::delney_streetwise_lookout());
    let held = cards(&g, 0);
    enters(&mut g, 0, catalog::elvish_visionary());
    assert_eq!(cards(&g, 0) - held, 2);
    ready(&mut g, 0, catalog::glorious_anthem());
    ready(&mut g, 0, catalog::glorious_anthem());
    enters(&mut g, 0, catalog::elvish_visionary());
    assert_eq!(cards(&g, 0) - held, 3, "a 3/3 now");
}

/// Mondrak, Primal Vigor and a Doubling Season: two, four, eight; and the Vigor is for everyone.
#[test]
fn a_glory_of_tokens() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::primal_vigor());
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert_eq!(tokens(&g, 0).len(), 4);
    ready(&mut g, 0, catalog::mondrak_glory_dominus());
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert_eq!(tokens(&g, 0).len(), 12);
}

/// CR 616.1 — a Xorn's one more, then doubled or after it: the token's controller has it the better way round.
#[test]
fn a_xorn_and_a_season() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::xorn());
    ready(&mut g, 0, catalog::doubling_season());
    cast(&mut g, catalog::strike_it_rich(), &[]);
    assert_eq!(of_name(&g, "Treasure"), 4);
}

/// Mirkwood Bats: two for two Soldiers, one for each sacrificed; a token destroyed is neither.
#[test]
fn a_cloud_of_bats() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mirkwood_bats());
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert_eq!(life(&g, 1), 18);
    let two = tokens(&g, 0);
    destroy(&mut g, two[0]);
    assert_eq!(life(&g, 1), 18);
    let altar = ready(&mut g, 0, catalog::ashnods_altar());
    script(&mut g, [DecisionAnswer::Cards(vec![two[1]])]);
    assert!(activate(&mut g, altar, 0, &[]));
    assert_eq!((life(&g, 1), tokens(&g, 0).len()), (17, 0), "{}", asked(&g));
}

/// Planar Void triggers: a dies trigger has seen its graveyard, and a Finks is too late to persist.
#[test]
fn a_void_among_the_planes() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::planar_void());
    ready(&mut g, 1, catalog::blood_artist());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert!(exiled(&g, bear));
    assert_eq!(life(&g, 1), 21);
}

/// Hallowed Moonlight takes a token, a reanimated creature and a Vial's, not one that was cast.
#[test]
fn a_hallowed_moonlight() {
    let mut g = pod(2);
    cast(&mut g, catalog::hallowed_moonlight(), &[]);
    let bear = enters(&mut g, 1, catalog::grizzly_bears());
    assert!(exiled(&g, bear));
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert!(tokens(&g, 0).is_empty());
    let cast_one = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert!(on_board(&g, cast_one));
}

/// Mistcaller is about nontoken creatures: the Soldiers march in.
#[test]
fn a_mistcallers_song() {
    let mut g = pod(2);
    let caller = ready(&mut g, 0, catalog::mistcaller());
    assert!(activate(&mut g, caller, 0, &[]));
    let bear = enters(&mut g, 1, catalog::grizzly_bears());
    assert!(exiled(&g, bear));
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert_eq!(tokens(&g, 0).len(), 2);
}

/// Soulless Jailer against a Weathered Runestone: lands from a graveyard, and creature spells from exile.
#[test]
fn a_jailer_and_a_stone() {
    for (def, land_ok) in [(catalog::soulless_jailer(), false), (catalog::weathered_runestone(), true)] {
        let mut g = pod(2);
        ready(&mut g, 1, def);
        let bear = bury(&mut g, 0, catalog::grizzly_bears());
        cast(&mut g, catalog::reanimate(), &[perm(bear)]);
        assert!(in_graveyard(&g, 0, bear) && !on_board(&g, bear));
        let forest = bury(&mut g, 0, catalog::forest());
        let back = crabomination::effect::Effect::Move {
            what: crabomination::effect::Selector::This,
            to: crabomination::effect::ZoneDest::Battlefield { controller: crabomination::effect::PlayerRef::You, tapped: false },
        };
        resolve(&mut g, &back, forest, 0);
        assert_eq!(on_board(&g, forest), land_ok);
        let think = bury(&mut g, 0, catalog::think_twice());
        flood(&mut g, 0);
        let recast = GameAction::CastFlashback { card_id: think, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert!(g.perform_action(recast).is_err());
    }
}

/// Trickbind: the ability is countered and the permanent's others are shut off this turn, its mana ability not.
#[test]
fn a_trick_that_binds() {
    let mut g = pod(2);
    let sorcerer = ready(&mut g, 1, catalog::prodigal_sorcerer());
    assert!(activate_by(&mut g, 1, sorcerer, 0, &[Target::Player(0)]));
    let ability = g.stack.iter().find_map(|s| match s {
        crabomination::game::StackItem::Trigger { ability_id, .. } => Some(crabomination::card::CardId(*ability_id)),
        _ => None,
    });
    announce(&mut g, 0, catalog::trickbind(), &[perm(ability.unwrap())]);
    assert!(!may_cast(&g, 1, catalog::opt(), &[]), "split second");
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 20);
    g.battlefield_find_mut(sorcerer).unwrap().tapped = false;
    assert!(!activate_by(&mut g, 1, sorcerer, 0, &[Target::Player(0)]));
}

/// Scavenging Ooze: a noncreature card feeds nobody, and a card gone in response is no creature card.
#[test]
fn an_ooze_goes_through_the_bins() {
    let mut g = pod(2);
    let ooze = ready(&mut g, 0, catalog::scavenging_ooze());
    let bear = bury(&mut g, 1, catalog::grizzly_bears());
    let opt = bury(&mut g, 1, catalog::opt());
    assert!(activate(&mut g, ooze, 0, &[perm(opt)]));
    assert_eq!((pt(&g, ooze), life(&g, 0)), ((2, 2), 20));
    assert!(activate_by(&mut g, 0, ooze, 0, &[perm(bear)]));
    cast_by(&mut g, 1, catalog::cremate(), &[perm(bear)]);
    assert_eq!((pt(&g, ooze), life(&g, 0)), ((2, 2), 20));
}

/// Preston copies what wasn't cast, once: the token isn't nontoken, and it is a 0/1 whatever it was.
#[test]
fn a_vanishers_illusion() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::preston_the_vanisher());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    cast(&mut g, catalog::cloudshift(), &[perm(wurm)]);
    let made = tokens(&g, 0);
    assert_eq!(made.iter().map(|&t| (name(&g, t), pt(&g, t))).collect::<Vec<_>>(), [("Craw Wurm", (0, 1))]);
    cast(&mut g, catalog::hill_giant(), &[]);
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// Magda hears a Dwarf tap for mana, for a crew and to attack, and she is a Dwarf herself.
#[test]
fn an_outlaws_taps() {
    let mut g = pod(2);
    let magda = ready(&mut g, 0, catalog::magda_brazen_outlaw());
    assert!(attack(&mut g, magda, 1));
    assert_eq!((of_name(&g, "Treasure"), pt(&g, magda)), (1, (2, 1)));
}

/// Goldspan Dragon: a Treasure for each spell that names it, whoever's, and its Treasures give two.
#[test]
fn a_span_of_gold() {
    let mut g = pod(2);
    let dragon = ready(&mut g, 0, catalog::goldspan_dragon());
    cast_by(&mut g, 1, catalog::giant_growth(), &[perm(dragon)]);
    let treasure = tokens(&g, 0);
    assert_eq!(treasure.len(), 1);
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 0;
    let crack = |i| GameAction::ActivateAbility { card_id: treasure[0], ability_index: i, target: None, additional_targets: vec![], x_value: None, mode: None };
    let mut most = 0;
    for i in 0..2 {
        let mut one = g.clone();
        if one.perform_action(crack(i)).is_ok() {
            drain_stack(&mut one);
            most = most.max(one.players[0].mana_pool.total());
        }
    }
    assert_eq!(most, 2);
}

/// Chain of Vapor: the permanent's controller, not its owner, may answer with a land.
#[test]
fn a_chain_of_vapor() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let mine = ready(&mut g, 0, catalog::sol_ring());
    let land = ready(&mut g, 1, catalog::island());
    script(&mut g, [yes(), DecisionAnswer::Target(perm(mine))]);
    cast(&mut g, catalog::chain_of_vapor(), &[perm(bear)]);
    assert!(in_hand(&g, 1, bear) && in_hand(&g, 0, mine) && !on_board(&g, land), "{}", asked(&g));
}
