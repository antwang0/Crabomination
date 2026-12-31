//! Cards no test had ever played, ninth part: Arena's own.

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::{drain_stack, GameState};
use crabomination::game::types::{GameAction, Target, TurnStep};

use super::judge_kit::*;

fn end_step(g: &mut GameState, seat: usize) {
    until(g, seat, TurnStep::End);
    drain_stack(g);
}

fn may_pay(g: &GameState, card_id: CardId, target: Option<Target>) -> bool {
    g.would_accept(GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None })
}

/// It grows in the graveyard too, and comes back for five mana.
#[test]
fn phoenix_of_iteration() {
    let mut g = pod(2);
    let bird = ready(&mut g, 0, catalog::phoenix_of_iteration());
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!(pt(&g, bird), (3, 2));
    destroy(&mut g, bird);
    cast(&mut g, catalog::opt(), &[]);
    assert!(in_graveyard(&g, 0, bird));
    script(&mut g, [yes()]);
    cast(&mut g, catalog::tidings(), &[]);
    assert_eq!((on_board(&g, bird), tapped(&g, bird)), (true, true), "{}", asked(&g));
    assert_eq!(pt(&g, bird), (5, 4));
}

#[test]
fn jet_collector() {
    let mut g = pod(2);
    let scout = ready(&mut g, 0, catalog::jet_collector());
    let bears: Vec<_> = (0..4).map(|_| bury(&mut g, 0, catalog::grizzly_bears())).collect();
    for _ in 0..2 {
        until(&mut g, 0, TurnStep::PostCombatMain);
        drain_stack(&mut g);
        assert_eq!(g.players[0].hand.iter().filter(|c| c.definition.name == "Mox Jet").count(), 1, "only once");
        until(&mut g, 1, TurnStep::PreCombatMain);
    }
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(!activate_x(&mut g.clone(), scout, 0, &[perm(bears[0])], Some(3), None));
    assert!(activate_x(&mut g, scout, 0, &[perm(bears[0])], Some(2), None));
    assert_eq!(count(&g, bears[0], CounterType::Finality), 1);
}

/// The Aura's "-1/-1" is its own to keep: each return makes it worse.
#[test]
fn craving_of_yeenoghu() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let aura = bury(&mut g, 0, catalog::craving_of_yeenoghu());
    for body in [(4, 3), (3, 2)] {
        assert!(activate(&mut g, aura, 0, &[perm(bear)]));
        assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Haste)), (body, true));
        destroy(&mut g, aura);
        assert_eq!(pt(&g, bear), (2, 2));
    }
}

/// It is a Bear itself, but only the others grow.
#[test]
fn coalition_construct() {
    let mut g = pod(2);
    let (bear, giant) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::hill_giant()));
    let held = hand(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::CreatureType(crabomination::card::CreatureType::Bear)]);
    let robot = cast(&mut g, catalog::coalition_construct(), &[]);
    assert_eq!((pt(&g, bear), pt(&g, giant), pt(&g, robot)), ((3, 3), (3, 3), (2, 2)), "{}", asked(&g));
    let kept = g.players[0].hand.iter().find(|c| c.id == held).unwrap();
    assert_eq!((kept.power(), kept.toughness()), (3, 3));
}

/// {1} less for yours, {1} more for theirs, whoever holds them.
#[test]
fn paths_of_tuinvale() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let card_id = hand(&mut g, 0, catalog::paths_of_tuinvale());
    flood(&mut g, 0);
    let go = GameAction::CastSpellSpree { card_id, spree_modes: vec![0, 1], target: Some(perm(mine)), additional_targets: vec![perm(theirs)], x_value: None };
    g.perform_action(go).unwrap();
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, mine) && in_hand(&g, 1, theirs));
    until(&mut g, 1, TurnStep::PreCombatMain);
    for lands in 1..=3 {
        ready(&mut g, 1, catalog::forest());
        assert_eq!(may_pay(&g, theirs, None), lands == 3, "{lands}");
    }
    until(&mut g, 0, TurnStep::PreCombatMain);
    ready(&mut g, 0, catalog::forest());
    assert!(may_pay(&g, mine, None));
}

/// It mourns from the graveyard, its own death among the dead.
#[test]
fn arvad_weatherlight_smuggler() {
    let mut g = pod(2);
    let arvad = ready(&mut g, 0, catalog::arvad_weatherlight_smuggler());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, bear);
    destroy(&mut g, arvad);
    end_step(&mut g, 0);
    let c = g.players[0].graveyard.iter().find(|c| c.id == arvad).unwrap();
    assert_eq!((c.power(), c.toughness()), (3, 3));
}

#[test]
fn furgul_quag_nurturer() {
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::furgul_quag_nurturer());
    end_step(&mut g, 0);
    let leech = of_name(&g, "Slimy Dualleech")[0];
    let small = pt(&g, leech);
    until(&mut g, 1, TurnStep::PreCombatMain);
    end_step(&mut g, 0);
    assert_eq!((of_name(&g, "Slimy Dualleech").len(), pt(&g, leech).0), (1, small.0 + 1));
    destroy(&mut g, leech);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    g.players[0].mana_pool.empty();
    let go = GameAction::ActivateAbility { card_id: elf, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    script(&mut g, [DecisionAnswer::Cards(vec![wurm])]);
    g.perform_action(go).unwrap();
    assert_eq!((on_board(&g, wurm), g.players[0].mana_pool.total()), (false, 6), "{}", asked(&g));
}

/// The creature is conjured by the Dragon's power as it is then, and leaves at the end step.
#[test]
fn cosmic_sovereign() {
    let mut g = pod(2);
    let dragon = ready(&mut g, 0, catalog::cosmic_sovereign());
    plus(&mut g, dragon, 1);
    let before: Vec<CardId> = g.battlefield.iter().map(|c| c.id).collect();
    until(&mut g, 0, TurnStep::BeginCombat);
    drain_stack(&mut g);
    let new = g.battlefield.iter().find(|c| !before.contains(&c.id) && c.definition.cost.cmc() == 4).unwrap().id;
    assert!(has(&g, new, Keyword::Haste));
    end_step(&mut g, 0);
    assert!(exiled(&g, new));
}

/// Entering has spent the turn's use.
#[test]
fn oasis_of_renewal() {
    let mut g = pod(2);
    for _ in 0..6 {
        g.add_card_to_library(0, catalog::forest());
        g.add_card_to_library(0, catalog::opt());
    }
    let forests: Vec<_> = (0..3).map(|_| bury(&mut g, 0, catalog::forest())).collect();
    let held = cards(&g, 0);
    enters(&mut g, 0, catalog::oasis_of_renewal());
    assert_eq!(cards(&g, 0) - held, 2, "a land and a nonland");
    let ooze = ready(&mut g, 0, catalog::scavenging_ooze());
    assert!(activate(&mut g, ooze, 0, &[perm(forests[0])]));
    assert_eq!(cards(&g, 0) - held, 2);
    until(&mut g, 1, TurnStep::PreCombatMain);
    let held = cards(&g, 0);
    for &id in &forests[1..] {
        assert!(activate(&mut g, ooze, 0, &[perm(id)]));
    }
    assert_eq!(cards(&g, 0) - held, 1);
}

#[test]
fn niambi_beloved_protector() {
    let mut g = pod(2);
    let old = bury(&mut g, 0, catalog::hill_giant());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    cast(&mut g, catalog::niambi_beloved_protector(), &[]);
    assert!(on_board(&g, bear) && !on_board(&g, old));
    let held = cards(&g, 0);
    cast(&mut g, catalog::giant_growth(), &[perm(bear)]);
    cast(&mut g, catalog::giant_growth(), &[perm(bear)]);
    assert_eq!(cards(&g, 0) - held, 1, "once each turn");
}

#[test]
fn crucias_titan_of_the_waves() {
    for (greater, found) in [(true, "Craw Wurm"), (false, "Forest")] {
        let mut g = pod(2);
        g.players[0].library.clear();
        for card in [catalog::craw_wurm(), catalog::grizzly_bears(), catalog::forest()] {
            g.add_card_to_library(0, card);
        }
        ready(&mut g, 0, catalog::crucias_titan_of_the_waves());
        g.players[0].hand.clear();
        let bear = hand(&mut g, 0, catalog::grizzly_bears());
        script(&mut g, [yes(), DecisionAnswer::Cards(vec![bear]), DecisionAnswer::Bool(greater)]);
        end_step(&mut g, 0);
        let held: Vec<_> = g.players[0].hand.iter().map(|c| c.definition.name).collect();
        assert_eq!((held, tokens(&g, 0).len()), (vec![found], 1), "{}", asked(&g));
    }
}

#[test]
fn buxton_decorated_host() {
    let mut g = pod(2);
    g.players[0].library.clear();
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::craw_wurm());
    ready(&mut g, 0, catalog::buxton_decorated_host());
    let two: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::hill_giant())).collect();
    for id in two {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    end_step(&mut g, 0);
    assert!(on_board(&g, bear));
}

#[test]
fn charged_conjuration() {
    let mut g = pod(2);
    let relic = ready(&mut g, 0, catalog::charged_conjuration());
    let spell = hand(&mut g, 0, catalog::divination());
    upkeep(&mut g, 0);
    destroy(&mut g, relic);
    g.step = TurnStep::PreCombatMain;
    for _ in 0..2 {
        assert!(!may_pay(&g, spell, None));
        ready(&mut g, 0, catalog::island());
    }
    assert!(may_pay(&g, spell, None), "the card keeps it");
}

/// Hand, library and graveyard alike.
#[test]
fn naktamun_shines_again() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    let buried = bury(&mut g, 0, catalog::grizzly_bears());
    let saga = ready(&mut g, 0, catalog::naktamun_shines_again());
    chapter(&mut g, saga, 1);
    assert_eq!((pt(&g, bear), pt(&g, giant)), ((3, 2), (3, 3)));
    assert_eq!(g.players[0].graveyard.iter().find(|c| c.id == buried).unwrap().power(), 3);
    chapter(&mut g, saga, 3);
    assert!(flying(&g, bear) && !flying(&g, giant));
}

/// A duplicate each combat, and a permanent card's exile lets it be played.
#[test]
fn chitinous_crawler() {
    let mut g = pod(2);
    let bug = ready(&mut g, 0, catalog::chitinous_crawler());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    until(&mut g, 0, TurnStep::BeginCombat);
    drain_stack(&mut g);
    assert_eq!(g.players[0].graveyard.iter().filter(|c| c.definition.name == "Grizzly Bears").count(), 2);
    assert!(!activate(&mut g.clone(), bug, 0, &[]));
    for _ in 0..6 {
        bury(&mut g, 0, catalog::sol_ring());
    }
    g.step = TurnStep::PostCombatMain;
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    assert!(activate(&mut g, bug, 0, &[]), "{}", asked(&g));
    let gone = g.exile.iter().next().unwrap().id;
    flood(&mut g, 0);
    assert!(g.would_accept(GameAction::CastFromZoneWithoutPaying { card_id: gone, target: None, additional_targets: vec![], mode: None, x_value: None }));
}

/// Nothing exiled, nothing sought.
#[test]
fn puppet_raiser() {
    for buried in [true, false] {
        let mut g = pod(2);
        g.players[0].library.clear();
        let giant = g.add_card_to_library(0, catalog::phyrexian_walker());
        let next = g.add_card_to_library(0, catalog::hill_giant());
        for _ in 0..3 {
            g.add_card_to_library(0, catalog::llanowar_elves());
        }
        ready(&mut g, 0, catalog::puppet_raiser());
        let elf = if buried { Some(bury(&mut g, 0, catalog::centaur_courser())) } else { None };
        let held = cards(&g, 0);
        end_step(&mut g, 0);
        assert_eq!(cards(&g, 0) - held, usize::from(buried), "{}", asked(&g));
        if let Some(id) = elf {
            assert!(exiled(&g, id) && in_hand(&g, 0, next) && !in_hand(&g, 0, giant));
            assert!(g.players[0].hand.iter().find(|c| c.id == next).unwrap().has_keyword(&Keyword::Menace));
        }
    }
}

/// Any creature entering and any creature dying, at one table.
#[test]
fn perennial_gravewarden() {
    for died in [false, true] {
        let mut g = pod(3);
        let elf = bury(&mut g, 0, catalog::perennial_gravewarden());
        let bear = enters(&mut g, 2, catalog::grizzly_bears());
        if died {
            destroy(&mut g, bear);
        }
        end_step(&mut g, 0);
        assert_eq!(on_board(&g, elf), died);
        if died {
            assert_eq!((tapped(&g, elf), pt(&g, elf)), (true, (2, 2)));
        }
    }
}

#[test]
fn runecarved_obelisk() {
    let mut g = pod(2);
    g.players[0].library.clear();
    g.add_card_to_library(0, catalog::craw_wurm());
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::llanowar_elves());
    let stone = ready(&mut g, 0, catalog::runecarved_obelisk());
    assert!(activate(&mut g, stone, 0, &[]));
    g.battlefield_find_mut(stone).unwrap().tapped = false;
    assert!(activate(&mut g, stone, 1, &[]));
    assert!(in_hand(&g, 0, bear) && !on_board(&g, stone));
}

/// CR 702.177a — each exhaust ability is its own, once.
#[test]
fn audacious_knuckleblade() {
    let mut g = pod(2);
    let twin = g.add_card_to_library(0, catalog::audacious_knuckleblade());
    let ogre = ready(&mut g, 0, catalog::audacious_knuckleblade());
    assert!(activate(&mut g, ogre, 0, &[]));
    assert!(on_board(&g, twin) && tapped(&g, twin));
    assert!(!activate(&mut g, ogre, 0, &[]) && activate(&mut g, ogre, 2, &[]));
    assert!(has(&g, twin, Keyword::Haste) && activate(&mut g, twin, 2, &[]));
}

#[test]
fn preponderant_pearl() {
    let mut g = pod(2);
    let pearl = enters(&mut g, 0, catalog::preponderant_pearl());
    assert_eq!(g.players[0].hand.iter().filter(|c| c.definition.name == "Ponder").count(), 1);
    let fish: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::merfolk_of_the_pearl_trident())).collect();
    fight_out(&mut g, &[(fish[0], 1), (fish[1], 1)], &[]);
    assert_eq!((on_board(&g, pearl), g.players[0].hand.iter().filter(|c| c.definition.name == "Flooded Strand").count()), (false, 1));
}

/// Another battle cry for every Lizard.
#[test]
fn marshland_hordemaster() {
    let mut g = pod(2);
    let chief = enters(&mut g, 0, catalog::marshland_hordemaster());
    let lizard = enters(&mut g, 0, catalog::marshland_hordemaster());
    g.clear_sickness(chief);
    g.clear_sickness(lizard);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack_all(&mut g, &[(chief, 1), (bear, 1)]));
    assert_eq!((pt(&g, chief), pt(&g, bear)), ((2, 2), (4, 2)));
    let lost = life(&g, 1);
    destroy(&mut g, lizard);
    assert_eq!(lost - life(&g, 1), 2, "the dead one and the chief both saw it");
}

#[test]
fn pampered_loamfrill() {
    let mut g = pod(2);
    let lizard = bury(&mut g, 0, catalog::pampered_loamfrill());
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    assert!(!activate(&mut g.clone(), lizard, 0, &[perm(lizard)]));
    assert!(activate(&mut g, lizard, 0, &[perm(wurm)]));
    let top = &g.players[0].library[0];
    assert_eq!((top.definition.name, top.power(), top.has_keyword(&Keyword::Deathtouch)), ("Craw Wurm", 7, true));
    assert!(exiled(&g, lizard) && in_graveyard(&g, 0, wurm));
}

/// The one on the battlefield and the one in the library keep the same count.
#[test]
fn arek_false_goldwarden() {
    let mut g = pod(2);
    let arek = ready(&mut g, 0, catalog::arek_false_goldwarden());
    for _ in 0..2 {
        enters(&mut g, 0, catalog::grizzly_bears());
    }
    enters(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, arek, 0, &[Target::Player(1)]));
    let gained = life(&g, 0) - 20;
    assert_eq!((20 - life(&g, 1), gained), (gained, gained));
    assert!(gained >= 2, "{gained}");
}

/// Three trips at most: a 4/3, a 3/2, a 2/1.
#[test]
fn diminished_returner() {
    let mut g = pod(2);
    let bones = bury(&mut g, 0, catalog::diminished_returner());
    for body in [(3, 2), (2, 1)] {
        assert!(activate(&mut g, bones, 0, &[]));
        assert_eq!((pt(&g, bones), tapped(&g, bones)), (body, true));
        destroy(&mut g, bones);
    }
    assert!(!activate(&mut g, bones, 0, &[]));
}

/// The power it died with is the gift.
#[test]
fn dina_flesh_sower() {
    let mut g = pod(2);
    let dina = ready(&mut g, 0, catalog::dina_flesh_sower());
    g.players[0].hand.clear();
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    for _ in 0..2 {
        gains(&mut g, 0, 1);
        settle(&mut g);
    }
    assert_eq!(pt(&g, dina), (3, 3));
    destroy(&mut g, dina);
    let c = g.players[0].hand.iter().find(|c| c.id == bear).unwrap();
    assert_eq!((c.power(), c.has_keyword(&Keyword::Trample)), (5, true));
    assert_eq!(g.players[0].graveyard.iter().find(|c| c.id == dina).unwrap().power(), 3);
}

/// The feeblest first, and it goes with the last of them.
#[test]
fn penregon_besieged() {
    let mut g = pod(2);
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let siege = ready(&mut g, 0, catalog::penregon_besieged());
    end_step(&mut g, 0);
    assert_eq!((on_board(&g, elf), pt(&g, bear), on_board(&g, siege)), (false, (2, 2), true));
    destroy(&mut g, bear);
    assert!(!on_board(&g, siege));
}

#[test]
fn ravenous_pursuit() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.players[0].hand.clear();
    let held = hand(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::ravenous_pursuit(), &[perm(wurm), perm(bear)]);
    assert!(!on_board(&g, bear));
    assert_eq!(g.players[0].hand.iter().find(|c| c.id == held).unwrap().power(), 6);
}

/// X is counted before the creature leaves, the lands among the permanent cards.
#[test]
fn mycoid_resurrection() {
    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    bury(&mut g, 0, catalog::forest());
    bury(&mut g, 0, catalog::opt());
    cast(&mut g, catalog::mycoid_resurrection(), &[]);
    assert_eq!(pt(&g, bear), (4, 4));
}

/// It finds what the damage was, for the turn.
#[test]
fn killian_spotlight_chaser() {
    let mut g = pod(2);
    g.players[0].library.clear();
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::llanowar_elves());
    ready(&mut g, 0, catalog::killian_spotlight_chaser());
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    assert!(in_hand(&g, 0, bear));
    end_step(&mut g, 0);
    assert!(in_graveyard(&g, 0, bear));
}

/// Every artifact creature card you own, wherever it is.
#[test]
fn network_marauder() {
    let mut g = pod(2);
    let deep = g.add_card_to_library(0, catalog::ornithopter());
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    let robot = enters(&mut g, 0, catalog::network_marauder());
    assert_eq!(pt(&g, robot), (2, 3));
    enters(&mut g, 0, catalog::sol_ring());
    assert_eq!(pt(&g, robot), (2, 3));
    enters(&mut g, 0, catalog::gilded_lotus());
    assert_eq!(pt(&g, robot), (3, 4));
    assert_eq!(g.players[0].library.iter().find(|c| c.id == deep).unwrap().power(), 2);
    assert_eq!(g.players[0].hand.iter().find(|c| c.id == bear).unwrap().power(), 2);
}

/// The Treasure is paid once: the spell forgets the ability.
#[test]
fn racketeer_boss() {
    let mut g = pod(2);
    g.players[0].hand.clear();
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    enters(&mut g, 0, catalog::racketeer_boss());
    for made in [1, 1] {
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
        drain_stack(&mut g);
        assert_eq!(tokens(&g, 0).len(), made, "{}", asked(&g));
        cast(&mut g, catalog::unsummon(), &[perm(bear)]);
    }
}

#[test]
fn patchplate_resolute() {
    let mut g = pod(2);
    let soldier = enters(&mut g, 0, catalog::patchplate_resolute());
    destroy(&mut g, soldier);
    let bear = cast(&mut g, catalog::grizzly_bears(), &[]);
    let next = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!((pt(&g, bear), pt(&g, next)), ((4, 4), (2, 2)), "both boons hear the first");
}

/// Its own draw is no draw of a Dragon; the found Dragon and it grow.
#[test]
fn darigaazs_whelp() {
    let mut g = pod(2);
    let whelp = ready(&mut g, 0, catalog::darigaazs_whelp());
    let dragon = on_top(&mut g, 0, catalog::shivan_dragon());
    draws(&mut g, 0, 1);
    settle(&mut g);
    assert_eq!(pt(&g, whelp), (2, 1));
    assert_eq!(g.players[0].hand.iter().find(|c| c.id == dragon).unwrap().power(), 6);
}
