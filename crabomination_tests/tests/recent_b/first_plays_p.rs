//! Cards no test had played that pair two pieces no played card pairs, sixth part.

use crabomination::card::{CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{drain_stack, GameState};
use crabomination::mana::Color;

use super::judge_kit::*;

fn held(g: &GameState, seat: usize) -> usize {
    g.players[seat].hand.len()
}

/// What stands in the way goes back on top of its owner's library.
#[test]
fn elven_warhounds() {
    let mut g = pod(2);
    let dogs = ready(&mut g, 0, catalog::elven_warhounds());
    let [a, b] = [1, 1].map(|s| ready(&mut g, s, catalog::craw_wurm()));
    fight_out(&mut g, &[(dogs, 1)], &[(a, dogs), (b, dogs)]);
    let top: Vec<_> = g.players[1].library.iter().take(2).map(|c| c.id).collect();
    assert!(top.contains(&a) && top.contains(&b) && on_board(&g, dogs));
}

/// The life lost is the exiled card's power.
#[test]
fn dread_defiler() {
    let mut g = pod(2);
    let eldrazi = ready(&mut g, 0, catalog::dread_defiler());
    assert!(!activate(&mut g, eldrazi, 0, &[Target::Player(1)]), "nothing to exile");
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    assert!(activate(&mut g, eldrazi, 0, &[Target::Player(1)]));
    assert_eq!((g.players[1].life, exiled(&g, wurm)), (14, true));
}

/// Theirs until end of turn, if its mana value is the spell's.
#[test]
fn skyfire_kirin() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::skyfire_kirin());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let who = |g: &GameState| g.battlefield_find(bear).unwrap().controller;
    script(&mut g, [DecisionAnswer::Target(perm(bear)), yes()]);
    cast(&mut g, catalog::hana_kami(), &[]);
    assert_eq!(who(&g), 1, "a one-drop Spirit reaches no two-drop");
    script(&mut g, [DecisionAnswer::Target(perm(bear)), yes()]);
    cast(&mut g, catalog::lantern_kami(), &[]);
    script(&mut g, [DecisionAnswer::Target(perm(bear)), yes()]);
    cast(&mut g, catalog::kami_of_ancient_law(), &[]);
    assert_eq!(who(&g), 0, "{}", asked(&g));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(who(&g), 1);
}

/// Back only when something other than a Skeleton died under your control.
#[test]
fn cult_conscript() {
    let mut g = pod(2);
    let bones = bury(&mut g, 0, catalog::cult_conscript());
    let (theirs, other) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 0, catalog::cult_conscript()));
    destroy(&mut g, theirs);
    destroy(&mut g, other);
    assert!(!activate(&mut g, bones, 0, &[]));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert!(activate(&mut g, bones, 0, &[]) && tapped(&g, bones));
}

/// Either way out, and the team is pumped after the enchanted one is gone.
#[test]
fn betrothed_of_fire() {
    let mut g = pod(2);
    let (host, other) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears()));
    let wolf = ready(&mut g, 0, catalog::grizzly_bears());
    let aura = cast(&mut g, catalog::betrothed_of_fire(), &[perm(host)]);
    g.battlefield_find_mut(other).unwrap().tapped = true;
    script(&mut g, [DecisionAnswer::Cards(vec![wolf])]);
    assert!(activate(&mut g, aura, 0, &[]));
    assert!(on_board(&g, other) && !on_board(&g, wolf), "an untapped creature");
    assert_eq!(pt(&g, host), (4, 2));
    assert!(activate(&mut g, aura, 1, &[]));
    assert_eq!((on_board(&g, host), on_board(&g, aura), pt(&g, other)), (false, false, (4, 2)));
}

/// Three milled, then one creature or Spacecraft comes back.
#[test]
fn fell_gravship() {
    let mut g = pod(2);
    let old = bury(&mut g, 0, catalog::craw_wurm());
    let ship = cast(&mut g, catalog::fell_gravship(), &[]);
    assert!(in_hand(&g, 0, old) && !g.computed_permanent(ship).unwrap().card_types().contains(&crabomination::card::CardType::Creature));
    g.battlefield_find_mut(ship).unwrap().add_counters(CounterType::Charge, 8);
    assert!(pt(&g, ship) == (3, 2) && has(&g, ship, Keyword::Flying) && has(&g, ship, Keyword::Lifelink));
}

/// Twice the kicks, to a face or a planeswalker.
#[test]
fn deathforge_shaman() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    cast(&mut g, catalog::deathforge_shaman(), &[]);
    assert_eq!(g.players[1].life, 20, "no kick, no damage");
}

/// Only a spell whose one target is the Dragon moves.
#[test]
fn quicksilver_dragon() {
    let mut g = pod(2);
    let dragon = ready(&mut g, 0, catalog::quicksilver_dragon());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let spell = announce(&mut g, 1, catalog::murder(), &[perm(dragon)]);
    g.priority.player_with_priority = 0;
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    assert!(activate(&mut g, dragon, 0, &[perm(spell)]));
    drain_stack(&mut g);
    assert_eq!((on_board(&g, dragon), on_board(&g, bear)), (true, false), "{}", asked(&g));
}

/// Two cards from one opponent's graveyard, then it explores.
#[test]
fn deadeye_tracker() {
    let mut g = pod(3);
    let pirate = ready(&mut g, 0, catalog::deadeye_tracker());
    let [a, b] = [1, 1].map(|s| bury(&mut g, s, catalog::grizzly_bears()));
    let c = bury(&mut g, 2, catalog::grizzly_bears());
    on_top(&mut g, 0, catalog::craw_wurm());
    assert!(!activate(&mut g, pirate, 0, &[perm(a), perm(c)]), "one graveyard");
    assert!(activate(&mut g, pirate, 0, &[perm(a), perm(b)]));
    assert!(exiled(&g, a) && exiled(&g, b));
    assert_eq!(pt(&g, pirate), (2, 2));
}

/// Two drawn, one of the hand shuffled away.
#[test]
fn see_beyond() {
    let mut g = pod(2);
    cast(&mut g, catalog::see_beyond(), &[]);
    assert_eq!(held(&g, 0), 1);
}

/// Everyone discards, everyone draws seven.
#[test]
fn reforge_the_soul() {
    let mut g = pod(3);
    let old = hand(&mut g, 2, catalog::craw_wurm());
    cast(&mut g, catalog::reforge_the_soul(), &[]);
    assert_eq!([0, 1, 2].map(|s| held(&g, s)), [7; 3]);
    assert!(in_graveyard(&g, 2, old));
}

/// The others may, not you, and only an artifact or enchantment.
#[test]
fn charmed_griffin() {
    let mut g = pod(3);
    let mine = hand(&mut g, 0, catalog::sol_ring());
    let (ring, bear) = (hand(&mut g, 1, catalog::sol_ring()), hand(&mut g, 2, catalog::grizzly_bears()));
    script(&mut g, [DecisionAnswer::Cards(vec![ring]), yes()]);
    cast(&mut g, catalog::charmed_griffin(), &[]);
    assert_eq!((on_board(&g, mine), on_board(&g, ring), on_board(&g, bear)), (false, true, false), "{}", asked(&g));
}

/// Only a spell cast from a graveyard.
#[test]
fn laquatuss_disdain() {
    let mut g = pod(2);
    let spell = announce(&mut g, 1, catalog::inspiration(), &[Target::Player(1)]);
    assert!(!may_cast(&g, 0, catalog::laquatuss_disdain(), &[perm(spell)]));
}

/// She must be blocked while equipped, and can't be destroyed beside two Zombies.
#[test]
fn enkira_hostile_scavenger() {
    let mut g = pod(2);
    let enkira = cast(&mut g, catalog::enkira_hostile_scavenger(), &[]);
    let walkers = of_name(&g, "Walker");
    for &id in walkers.iter().chain([&enkira]) {
        g.clear_sickness(id);
    }
    assert!(!has(&g, enkira, Keyword::MustBeBlocked));
    let gear = ready(&mut g, 0, catalog::bonesplitter());
    assert!(equip(&mut g, gear, enkira) && has(&g, enkira, Keyword::MustBeBlocked));
    assert!(attack_all(&mut g, &[(enkira, 1), (walkers[0], 1), (walkers[1], 1)]));
    assert!(has(&g, enkira, Keyword::Indestructible));
}

/// As many Treasures as the damage; nothing bigger can block him.
#[test]
fn ant_man_elusive_avenger() {
    let mut g = pod(2);
    let ant = ready(&mut g, 0, catalog::ant_man_elusive_avenger());
    ready(&mut g, 1, catalog::grizzly_bears());
    plus(&mut g, ant, 2);
    fight_out(&mut g, &[(ant, 1)], &[]);
    assert_eq!(of_name(&g, "Treasure").len(), 3);
}

/// The next damage from the chosen source, once the Aura is gone.
#[test]
fn kithkin_armor() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::kithkin_armor(), &[perm(bear)]);
    assert!(attack(&mut g, bear, 1));
    until(&mut g, 0, TurnStep::DeclareBlockers);
    assert!(!block(&mut g, &[(wurm, bear)]), "power 3 or greater");
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let aura = cast(&mut g, catalog::kithkin_armor(), &[perm(bear)]);
    let shot = announce(&mut g, 1, catalog::lightning_bolt(), &[perm(bear)]);
    g.priority.player_with_priority = 0;
    script(&mut g, [DecisionAnswer::Cards(vec![shot]), DecisionAnswer::Target(perm(shot))]);
    assert!(activate(&mut g, aura, 0, &[]));
    drain_stack(&mut g);
    assert!(on_board(&g, bear) && !on_board(&g, aura), "{}", asked(&g));
}

/// Shuffled away by its owner, who discovers its mana value.
#[test]
fn zoyowas_justice() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let next = on_top(&mut g, 1, catalog::sol_ring());
    let ring = ready(&mut g, 1, catalog::ornithopter());
    assert!(!may_cast(&g, 0, catalog::zoyowas_justice(), &[perm(ring)]), "mana value 1 or greater");
    let before = held(&g, 1);
    cast(&mut g, catalog::zoyowas_justice(), &[perm(wurm)]);
    let landed = |id| g.battlefield_find(id).is_some_and(|c| c.controller == 1) || in_hand(&g, 1, id);
    assert!(landed(next) || landed(wurm) || held(&g, 1) > before, "{}", asked(&g));
    assert_eq!(held(&g, 0), 0);
}

/// Three for you, then the opponent picks: three discarded or a free spell.
#[test]
fn great_intelligences_plan() {
    for pick in 0..2 {
        let mut g = pod(2);
        let theirs: Vec<_> = (0..4).map(|_| hand(&mut g, 1, catalog::craw_wurm())).collect();
        let mine = hand(&mut g, 0, catalog::craw_wurm());
        script(&mut g, [DecisionAnswer::Amount(pick), DecisionAnswer::Cards(vec![mine]), yes()]);
        cast(&mut g, catalog::great_intelligences_plan(), &[Target::Player(1)]);
        let left = theirs.iter().filter(|c| in_hand(&g, 1, **c)).count();
        assert_eq!((left, on_board(&g, mine)), if pick == 0 { (1, false) } else { (4, true) }, "{}", asked(&g));
    }
}

/// A land card, or it goes, each time it is targeted.
#[test]
fn cursed_monstrosity() {
    for land in [true, false] {
        let mut g = pod(2);
        let horror = ready(&mut g, 0, catalog::cursed_monstrosity());
        let card = hand(&mut g, 0, if land { catalog::forest() } else { catalog::craw_wurm() });
        script(&mut g, [yes(), DecisionAnswer::Cards(vec![card])]);
        cast_by(&mut g, 1, catalog::giant_growth(), &[perm(horror)]);
        assert_eq!((on_board(&g, horror), in_hand(&g, 0, card)), (land, !land), "{}", asked(&g));
    }
}

/// The cards are drawn at the next upkeep, whoever's it is.
#[test]
fn bone_harvest() {
    let mut g = pod(2);
    let [a, b] = [0, 0].map(|s| bury(&mut g, s, catalog::craw_wurm()));
    cast(&mut g, catalog::bone_harvest(), &[perm(a), perm(b)]);
    assert_eq!(held(&g, 0), 0);
    until(&mut g, 1, TurnStep::Draw);
    assert_eq!(held(&g, 0), 1);
    assert!(in_hand(&g, 0, a) || in_hand(&g, 0, b));
}

/// A card a combat, when two or more come at you from one opponent.
#[test]
fn everett_k_ross_hapless_attache() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::everett_k_ross_hapless_attache());
    let cats = [1, 1, 1].map(|s| ready(&mut g, s, catalog::grizzly_bears()));
    begin(&mut g, 1, TurnStep::PreCombatMain);
    let had = held(&g, 0);
    assert!(attack_all(&mut g, &[(cats[0], 0), (cats[1], 0), (cats[2], 2)]));
    assert_eq!(held(&g, 0), had + 1);
}

/// Two cards from the enchanted player's graveyard, in that player's upkeep.
#[test]
fn curse_of_oblivion() {
    let mut g = pod(3);
    let dead: Vec<_> = (0..3).map(|_| bury(&mut g, 1, catalog::craw_wurm())).collect();
    cast(&mut g, catalog::curse_of_oblivion(), &[Target::Player(1)]);
    until(&mut g, 1, TurnStep::Draw);
    assert_eq!(dead.iter().filter(|c| in_graveyard(&g, 1, **c)).count(), 1);
}

/// A card for two tapped; with too few, the rent goes unpaid.
#[test]
fn rent_is_due() {
    for n in [2usize, 1] {
        let mut g = pod(2);
        let due = ready(&mut g, 0, catalog::rent_is_due());
        let bears: Vec<_> = (0..n).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
        script(&mut g, [yes(), DecisionAnswer::Cards(bears.clone())]);
        end_step(&mut g, 0);
        assert_eq!((on_board(&g, due), held(&g, 0)), (n == 2, usize::from(n == 2)), "{}", asked(&g));
        assert!(bears.iter().all(|&b| tapped(&g, b) == (n == 2)));
    }
}

/// Two dollars from anyone costs you the three.
#[test]
fn rhystic_scrying() {
    let mut g = pod(2);
    cast(&mut g, catalog::rhystic_scrying(), &[]);
    assert_eq!(held(&g, 0), 3);
}

/// Seven power plays the hidden card, on the counter that made it.
#[test]
fn fight_rigging() {
    let mut g = pod(2);
    let hidden = on_top(&mut g, 0, catalog::colossal_dreadmaw());
    script(&mut g, [DecisionAnswer::Cards(vec![hidden])]);
    cast(&mut g, catalog::fight_rigging(), &[]);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Target(perm(wurm)), yes(), yes()]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(pt(&g, wurm), (7, 5));
    assert!(on_board(&g, hidden), "{}", asked(&g));
}

/// Two upkeeps' worth of counters; the third takes it.
#[test]
fn rejuvenation_chamber() {
    let mut g = pod(2);
    let vat = cast(&mut g, catalog::rejuvenation_chamber(), &[]);
    assert_eq!(count(&g, vat, CounterType::Fade), 2);
    for left in [true, true, false] {
        upkeep(&mut g, 0);
        assert_eq!(on_board(&g, vat), left);
    }
}

/// The type is chosen before the card is seen; a miss is milled.
#[test]
fn bloodline_shaman() {
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::bloodline_shaman());
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::CreatureType(CreatureType::Bear)]);
    assert!(activate(&mut g, elf, 0, &[]) && in_hand(&g, 0, bear), "{}", asked(&g));
}

/// The active player draws one more, then discards.
#[test]
fn anvil_of_bogardan() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::anvil_of_bogardan());
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!((held(&g, 1), g.players[1].graveyard.len(), held(&g, 0)), (1, 1, 0));
}

/// The colour is asked, the artifact becomes it.
#[test]
fn pucas_eye() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Color(Color::Green)]);
    let eye = cast(&mut g, catalog::pucas_eye(), &[]);
assert!(g.computed_permanent(eye).unwrap().colors.contains(Color::Green));
    assert!(!activate(&mut g, eye, 0, &[]), "one colour of five");
}

/// CR 608.2d — "or" without a bullet is chosen as it resolves: nothing is announced, and it isn't modal.
#[test]
fn a_choice_waits_for_the_resolution() {
    use crabomination::effect::Effect;
    let modal = |e: &Effect| matches!(e, Effect::ChooseMode(_));
    for def in [catalog::razor_barrier(), catalog::essence_filter(), catalog::reign_of_terror(), catalog::lava_storm(), catalog::winding_way()] {
        assert!(!modal(&def.effect), "{}", def.name);
    }
    for def in [catalog::endling(), catalog::brightling(), catalog::shorecrasher_elemental(), catalog::flowstone_sculpture()] {
        assert!(!def.activated_abilities.iter().any(|a| modal(&a.effect)), "{}", def.name);
    }
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Amount(0)]);
    cast(&mut g, catalog::razor_barrier(), &[perm(bear)]);
    assert!(has(&g, bear, Keyword::ProtectionFromCardType(crabomination::card::CardType::Artifact)), "{}", asked(&g));
    let endling = ready(&mut g, 0, catalog::endling());
    script(&mut g, [DecisionAnswer::Amount(1)]);
    assert!(activate(&mut g, endling, 3, &[]));
    assert_eq!(pt(&g, endling), (2, 4), "{}", asked(&g));
}
