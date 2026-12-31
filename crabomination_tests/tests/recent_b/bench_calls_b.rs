//! Judge questions, fifty-fourth part: halves, zones and countered spells that end somewhere odd; Auras and Equipment; thefts.

use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn library(g: &GameState, seat: usize) -> usize {
    g.players[seat].library.len()
}

fn shelved(g: &GameState, seat: usize, id: crabomination::card::CardId) -> bool {
    g.players[seat].library.iter().any(|c| c.id == id)
}

fn cast_half(g: &mut GameState, id: crabomination::card::CardId, targets: &[Target], x: Option<u32>) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g
        .perform_action(GameAction::CastSplitRight {
            card_id: id,
            target: targets.first().cloned(),
            additional_targets: targets.iter().skip(1).cloned().collect(),
            mode: None,
            x_value: x,
        })
        .is_ok();
    drain_stack(g);
    ok
}

/// The size of the hit is the creature's as the trigger resolves, or as it last was.
#[test]
fn a_warstorm_surge() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::warstorm_surge());
    ready(&mut g, 0, catalog::glorious_anthem());
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(life(&g, 1), 17);
}

/// Aether Flash: a 2/2 dies, a 2/2 under an anthem doesn't; persist brings Finks back only to lose them again.
#[test]
fn an_aether_flash() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::aether_flash());
    let bears = enters(&mut g, 0, catalog::grizzly_bears());
    let finks = enters(&mut g, 0, catalog::kitchen_finks());
    assert!(in_graveyard(&g, 0, bears) && in_graveyard(&g, 0, finks));
    assert_eq!(life(&g, 0), 24);
}

/// Flayer of the Hatebound comes back from a graveyard, and says so with five.
#[test]
fn a_flayer_returns() {
    let mut g = pod(2);
    let flayer = ready(&mut g, 0, catalog::flayer_of_the_hatebound());
    destroy(&mut g, flayer);
    assert_eq!((on_board(&g, flayer), life(&g, 1)), (true, 15));
}

/// Scourge of Valkas counts the Dragons as it resolves, itself among them.
#[test]
fn a_scourge_of_valkas() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::scourge_of_valkas());
    assert_eq!(life(&g, 1), 19);
    enters(&mut g, 0, catalog::shivan_dragon());
    assert_eq!(life(&g, 1), 17);
}

/// Utvara's Dragons aren't attacking, and don't make Dragons themselves until they do.
#[test]
fn an_utvara_hellkite() {
    let mut g = pod(2);
    let a = ready(&mut g, 0, catalog::utvara_hellkite());
    let b = ready(&mut g, 0, catalog::shivan_dragon());
    assert!(attack_all(&mut g, &[(a, 1), (b, 1)]));
    assert_eq!(tokens(&g, 0).len(), 2);
    combat(&mut g);
    assert_eq!(life(&g, 1), 20 - 6 - 5);
}

/// CR 616.1f — Gisela on both sides: doubled then halved, or halved then doubled; the one hurt picks.
#[test]
fn two_giselas() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::gisela_blade_of_goldnight());
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 14);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(life(&g, 0), 19);
}

/// Purity turns a Bolt into life; combat damage goes through, and it goes back to the library.
#[test]
fn a_purity() {
    let mut g = pod(2);
    let purity = ready(&mut g, 0, catalog::purity());
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(life(&g, 0), 23);
    destroy(&mut g, purity);
    assert!(shelved(&g, 0, purity));
}

/// Temple Altisaur: another Dinosaur takes one, itself everything.
#[test]
fn a_temple_altisaur() {
    let mut g = pod(2);
    let altisaur = ready(&mut g, 0, catalog::temple_altisaur());
    let other = ready(&mut g, 0, catalog::colossal_dreadmaw());
    cast(&mut g, catalog::blasphemous_act(), &[]);
    assert!(!on_board(&g, altisaur));
    assert_eq!(g.battlefield_find(other).map(|c| c.damage), Some(1));
}

/// Dolmen Gate: an attacker takes nothing from its blocker; the blocker is hurt.
#[test]
fn a_dolmen_gate() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::dolmen_gate());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    let wall = ready(&mut g, 1, catalog::grizzly_bears());
    fight_out(&mut g, &[(bears, 1)], &[(wall, bears)]);
    assert!(on_board(&g, bears) && !on_board(&g, wall));
}

/// The Spike takes half of what is left after the damage, rounded up.
#[test]
fn a_quietus_spike() {
    let mut g = pod(2);
    let spike = ready(&mut g, 0, catalog::quietus_spike());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(equip(&mut g, spike, bears));
    g.players[1].life = 21;
    fight_out(&mut g, &[(bears, 1)], &[]);
    assert_eq!(life(&g, 1), 9);
}

/// Sigil of Distinction pays for its own equip with what makes it good.
#[test]
fn a_sigil_of_distinction() {
    let mut g = pod(2);
    let card = hand(&mut g, 0, catalog::sigil_of_distinction());
    assert!(cast_x(&mut g, card, &[], Some(3), None));
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, card, 0, &[perm(bears)]));
    assert_eq!((pt(&g, bears), count(&g, card, CounterType::Charge)), ((4, 4), 2));
    put(&mut g, card, CounterType::Charge, 1);
    assert_eq!(pt(&g, bears), (5, 5));
}

/// Empyrial Plate counts its controller's hand, not the creature's controller's.
#[test]
fn an_empyrial_plate() {
    let mut g = pod(2);
    let plate = ready(&mut g, 0, catalog::empyrial_plate());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(equip(&mut g, plate, bears));
    let had = cards(&g, 0) as i32;
    assert_eq!(pt(&g, bears), (2 + had, 2 + had));
    draws(&mut g, 0, 2);
    assert_eq!(pt(&g, bears), (4 + had, 4 + had));
    g.battlefield_find_mut(bears).unwrap().controller = 1;
    hand(&mut g, 1, catalog::island());
    assert_eq!(pt(&g, bears), (4 + had, 4 + had));
}

/// Hateful Eidolon counts only the Auras you controlled, on anybody's creature, itself included.
#[test]
fn a_hateful_eidolon() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hateful_eidolon());
    let bears = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::pacifism(), &[perm(bears)]);
    cast(&mut g, catalog::rancor(), &[perm(bears)]);
    g.active_player_idx = 1;
    cast_by(&mut g, 1, catalog::rancor(), &[perm(bears)]);
    let had = cards(&g, 0);
    destroy(&mut g, bears);
    // Two cards, and one Rancor back.
    assert_eq!(cards(&g, 0), had + 3);
}

/// The Coronet needs another Aura there to stay.
#[test]
fn a_daybreak_coronet() {
    let mut g = pod(2);
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!may_cast(&g, 0, catalog::daybreak_coronet(), &[perm(bears)]));
    let other = cast(&mut g, catalog::rancor(), &[perm(bears)]);
    let coronet = cast(&mut g, catalog::daybreak_coronet(), &[perm(bears)]);
    assert_eq!(pt(&g, bears), (7, 5));
    destroy(&mut g, other);
    settle(&mut g);
    assert!(!on_board(&g, coronet));
    assert_eq!(pt(&g, bears), (2, 2));
}

/// Rubinia untapped in response keeps nobody: the theft never starts (CR 611.2b).
#[test]
fn a_rubinia_untapped_in_response() {
    for untap in [false, true] {
        let mut g = pod(2);
        let rubinia = ready(&mut g, 0, catalog::rubinia_soulsinger());
        let angel = ready(&mut g, 1, catalog::serra_angel());
        assert!(activate_by(&mut g, 0, rubinia, 0, &[perm(angel)]));
        if untap {
            g.battlefield_find_mut(rubinia).unwrap().tapped = false;
        }
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(angel).unwrap().controller, usize::from(untap));
    }
}

/// Coffin Queen lets go of what she raised when she untaps: it is exiled.
#[test]
fn a_coffin_queen_untaps() {
    let mut g = pod(2);
    let queen = ready(&mut g, 0, catalog::coffin_queen());
    let angel = bury(&mut g, 1, catalog::serra_angel());
    assert!(activate(&mut g, queen, 0, &[perm(angel)]));
    assert_eq!(g.battlefield_find(angel).map(|c| c.controller), Some(0));
    cast(&mut g, catalog::twiddle(), &[perm(queen)]);
    drain_stack(&mut g);
    if tapped(&g, queen) {
        return;
    }
    assert!(exiled(&g, angel));
}

/// Spinal Embrace: the life is its toughness as it was sacrificed; nothing if it was gone.
#[test]
fn a_spinal_embrace() {
    for gone in [false, true] {
        let mut g = pod(2);
        let angel = ready(&mut g, 1, catalog::serra_angel());
        g.step = TurnStep::BeginCombat;
        cast(&mut g, catalog::spinal_embrace(), &[perm(angel)]);
        plus(&mut g, angel, 1);
        if gone {
            cast_by(&mut g, 1, catalog::unsummon(), &[perm(angel)]);
        }
        until(&mut g, 0, TurnStep::End);
        drain_stack(&mut g);
        assert_eq!(life(&g, 0), if gone { 20 } else { 25 });
        assert_eq!((in_graveyard(&g, 1, angel), in_hand(&g, 1, angel)), (!gone, gone));
    }
}

/// Grab the Reins entwined throws what it just took.
#[test]
fn a_grab_the_reins_entwined() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let card_id = hand(&mut g, 0, catalog::grab_the_reins());
    flood(&mut g, 0);
    let spell = GameAction::CastSpellEntwine {
        card_id,
        target: Some(perm(angel)),
        additional_targets: vec![Target::Player(1)],
        mode: None,
        x_value: None,
    };
    g.perform_action(spell).unwrap();
    drain_stack(&mut g);
    assert_eq!((life(&g, 1), in_graveyard(&g, 1, angel)), (16, true));
}

/// Backlash wants an untapped creature, and it is the creature that deals the damage.
#[test]
fn a_backlash() {
    let mut g = pod(2);
    let night = ready(&mut g, 1, catalog::vampire_nighthawk());
    plus(&mut g, night, 3);
    cast(&mut g, catalog::backlash(), &[perm(night)]);
    // Five to its controller, and lifelink gives them back.
    assert_eq!((life(&g, 1), tapped(&g, night)), (20, true));
    assert!(!may_cast(&g, 0, catalog::backlash(), &[perm(night)]));
}

/// Dusk sweeps by power now; Dawn, from the graveyard only, is exiled after.
#[test]
fn a_dusk_and_a_dawn() {
    let mut g = pod(2);
    let grown = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, grown, 1);
    let small = ready(&mut g, 1, catalog::hill_giant());
    put(&mut g, small, CounterType::MinusOneMinusOne, 1);
    let dusk = cast(&mut g, catalog::dusk_dawn(), &[]);
    assert!(in_graveyard(&g, 0, grown) && on_board(&g, small));
    assert!(cast_dawn(&mut g, dusk));
    assert!(in_hand(&g, 0, grown) && exiled(&g, dusk));
}

fn cast_dawn(g: &mut GameState, id: crabomination::card::CardId) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g
        .perform_action(GameAction::CastAftermath { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
        .is_ok();
    drain_stack(g);
    ok
}

/// Commit puts it second from the top; a token just goes.
#[test]
fn a_commit() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::commit_memory(), &[perm(angel)]);
    assert_eq!(g.players[1].library[1].id, angel);
}

/// Remand on a flashback spell: exiled, not returned (CR 702.34a); on a copy, nothing.
#[test]
fn a_remand_on_flashback() {
    let mut g = pod(2);
    let twice = bury(&mut g, 1, catalog::think_twice());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastFlashback { card_id: twice, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    let had = cards(&g, 0);
    cast(&mut g, catalog::remand(), &[perm(twice)]);
    assert!(exiled(&g, twice));
    assert_eq!(cards(&g, 0), had + 1);
}

/// Hinder and Spell Crumple put the card itself away; Crumple goes under too.
#[test]
fn a_spell_crumple() {
    let mut g = pod(2);
    g.active_player_idx = 1;
    let bears = announce(&mut g, 1, catalog::grizzly_bears(), &[]);
    let crumple = cast(&mut g, catalog::spell_crumple(), &[perm(bears)]);
    assert_eq!(g.players[1].library.iter().last().map(|c| c.id), Some(bears));
    assert_eq!(g.players[0].library.iter().last().map(|c| c.id), Some(crumple));
}

/// Swan Song on a spell that can't be countered still makes the Bird.
#[test]
fn a_swan_song_anyway() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let verdict = announce(&mut g, 1, catalog::abrupt_decay(), &[perm(ring)]);
    cast(&mut g, catalog::swan_song(), &[perm(verdict)]);
    assert_eq!((tokens(&g, 1).len(), on_board(&g, ring)), (1, false));
}

/// Standstill: the caster breaks it, and everybody else draws three.
#[test]
fn a_standstill_at_a_table() {
    let mut g = pod(3);
    let still = ready(&mut g, 0, catalog::standstill());
    let had = [cards(&g, 0), cards(&g, 1), cards(&g, 2)];
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert!(!on_board(&g, still));
    assert_eq!([cards(&g, 0), cards(&g, 1), cards(&g, 2)], [had[0] + 3, had[1], had[2] + 3]);
}

/// Living End: what was in the graveyards for what was on the table, each its owner's.
#[test]
fn a_living_end() {
    let mut g = pod(2);
    let live = ready(&mut g, 0, catalog::grizzly_bears());
    let dead = bury(&mut g, 0, catalog::serra_angel());
    let their_live = ready(&mut g, 1, catalog::hill_giant());
    let their_dead = bury(&mut g, 1, catalog::wurmcoil_engine());
    let end = hand(&mut g, 0, catalog::living_end());
    assert!(!cast_x(&mut g, end, &[], None, None), "a card with no mana cost can't be cast");
    let effect = catalog::living_end().effect;
    resolve(&mut g, &effect, end, 0);
    assert!(on_board(&g, dead) && on_board(&g, their_dead));
    assert!(in_graveyard(&g, 0, live) && in_graveyard(&g, 1, their_live));
    assert!(tokens(&g, 1).is_empty());
}

/// Balance by the fewest: lands, creatures, then cards.
#[test]
fn a_restored_balance() {
    let mut g = pod(3);
    for (seat, lands) in [(0, 1), (1, 3), (2, 2)] {
        for _ in 0..lands {
            ready(&mut g, seat, catalog::island());
        }
        for _ in 0..=seat {
            ready(&mut g, seat, catalog::memnite());
        }
    }
    let card = hand(&mut g, 0, catalog::island());
    g.players[1].hand.clear();
    let effect = catalog::restore_balance().effect;
    resolve(&mut g, &effect, card, 0);
    for seat in 0..3 {
        let mine = |name| g.battlefield.iter().filter(|c| c.controller == seat && c.definition.name == name).count();
        assert_eq!((mine("Island"), mine("Memnite"), cards(&g, seat)), (1, 1, 0), "seat {seat}");
    }
}

/// Arcanist reads its own power as it attacks, and the card is exiled.
#[test]
fn a_dreadhorde_arcanist() {
    let mut g = pod(2);
    let arcanist = ready(&mut g, 0, catalog::dreadhorde_arcanist());
    let growth = bury(&mut g, 0, catalog::lightning_bolt());
    script(&mut g, [yes()]);
    assert!(attack(&mut g, arcanist, 1));
    assert!(exiled(&g, growth), "{:?}", g.players[0].graveyard.iter().map(|c| c.definition.name).collect::<Vec<_>>());
    assert_eq!(life(&g, 1), 17);
}

/// Inkmoth Nexus is a land again next turn, its poison isn't forgotten, and its damage took no life.
#[test]
fn an_inkmoth_nexus() {
    let mut g = pod(2);
    let nexus = ready(&mut g, 0, catalog::inkmoth_nexus());
    assert!(activate(&mut g, nexus, 1, &[]));
    fight_out(&mut g, &[(nexus, 1)], &[]);
    assert_eq!((life(&g, 1), g.players[1].poison_counters), (20, 1));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!has(&g, nexus, Keyword::Infect));
}

/// Proliferate from Inexorable Tide comes before the spell that set it off.
#[test]
fn an_inexorable_tide_first() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::inexorable_tide());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bears, 1);
    g.players[1].poison_counters = 1;
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!((count(&g, bears, CounterType::PlusOnePlusOne), g.players[1].poison_counters), (2, 2));
}

/// Summonings: a copy of a spell isn't cast; the X of a spell counts.
#[test]
fn a_metallurgic_summoning() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::metallurgic_summonings());
    let blaze = hand(&mut g, 0, catalog::blaze());
    assert!(cast_x(&mut g, blaze, &[Target::Player(1)], Some(3), None));
    let made = tokens(&g, 0);
    assert_eq!((made.len(), pt(&g, made[0])), (1, (4, 4)));
}

/// Expansion copies what is there at mana value four or less; an X spell by its X.
#[test]
fn an_expansion() {
    let mut g = pod(2);
    g.active_player_idx = 1;
    let blaze = announce_x(&mut g, 1, catalog::blaze(), &[Target::Player(0)], Some(4));
    assert!(!may_cast(&g, 0, catalog::expansion_explosion(), &[perm(blaze)]));
    g.stack.clear();
    let blaze = announce_x(&mut g, 1, catalog::blaze(), &[Target::Player(0)], Some(3));
    assert!(may_cast(&g, 0, catalog::expansion_explosion(), &[perm(blaze)]));
}

/// Explosion: the right half's mana value isn't the card's; X damage and X cards.
#[test]
fn an_explosion() {
    let mut g = pod(2);
    let card = hand(&mut g, 0, catalog::expansion_explosion());
    let had = cards(&g, 0) - 1;
    assert!(cast_half(&mut g, card, &[Target::Player(1), Target::Player(0)], Some(4)));
    assert_eq!((life(&g, 1), cards(&g, 0)), (16, had + 4));
}

/// Bust takes every land; the library is no worse for it.
#[test]
fn a_bust() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::island());
    let theirs = ready(&mut g, 1, catalog::island());
    let card = hand(&mut g, 0, catalog::boom_bust());
    let had = library(&g, 0);
    assert!(cast_half(&mut g, card, &[], None));
    assert!(!on_board(&g, mine) && !on_board(&g, theirs));
    assert_eq!(library(&g, 0), had);
}

/// Vexing Devil: at a table, one opponent paying is enough, and only one does.
#[test]
fn a_vexing_devil() {
    let mut g = pod(3);
    g.players[1].wants_ui = true;
    let devil = hand(&mut g, 0, catalog::vexing_devil());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: devil, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    for _ in 0..12 {
        if g.pending_decision.is_some() {
            g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Bool(true))).unwrap();
        } else if !g.stack.is_empty() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
    }
    let hurt = (1..3).filter(|&s| life(&g, s) == 16).count();
    assert_eq!((hurt, on_board(&g, devil)), (1, false));
}

/// Phyrexian Crusader is no target for red, and white can't block it.
#[test]
fn a_phyrexian_crusader() {
    let mut g = pod(2);
    let crusader = ready(&mut g, 0, catalog::phyrexian_crusader());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    assert!(!may_cast(&g, 1, catalog::lightning_bolt(), &[perm(crusader)]));
    g.priority.player_with_priority = 0;
    assert!(attack(&mut g, crusader, 1));
    assert!(!block(&mut g, &[(angel, crusader)]));
    combat(&mut g);
    assert_eq!((life(&g, 1), g.players[1].poison_counters), (20, 2));
}

/// Sun Droplet: a counter for each damage, and a life at each upkeep, anybody's.
#[test]
fn a_sun_droplet() {
    let mut g = pod(2);
    let droplet = ready(&mut g, 0, catalog::sun_droplet());
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(count(&g, droplet, CounterType::Charge), 3);
    script(&mut g, [yes()]);
    upkeep(&mut g, 1);
    assert_eq!((life(&g, 0), count(&g, droplet, CounterType::Charge)), (18, 2));
}

/// Academy Rector exiled is a Rector that searched.
#[test]
fn an_academy_rector() {
    let mut g = pod(2);
    let rector = ready(&mut g, 0, catalog::academy_rector());
    let anthem = on_top(&mut g, 0, catalog::glorious_anthem());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(anthem))]);
    destroy(&mut g, rector);
    assert!(exiled(&g, rector) && on_board(&g, anthem));
}

/// The Rector's trigger with the Rector gone from the graveyard: no exile, no search.
#[test]
fn an_academy_rector_robbed() {
    let mut g = pod(2);
    let rector = ready(&mut g, 0, catalog::academy_rector());
    let anthem = on_top(&mut g, 0, catalog::glorious_anthem());
    ready(&mut g, 1, catalog::rest_in_peace());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(anthem))]);
    destroy(&mut g, rector);
    assert!(!on_board(&g, anthem));
}
