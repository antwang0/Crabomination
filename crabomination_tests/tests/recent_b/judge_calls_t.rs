//! Judge questions, twentieth part: piles, faces and names; phased out; and who may act at all.

use crabomination::card::{CardId, CardType, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn mutate(g: &mut GameState, card: CardId, target: CardId, on_top: bool) {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastMutate { card_id: card, target, on_top, x_value: None }).unwrap();
    drain_stack(g);
}

#[test]
fn cr_730_3_a_pile_bounced_and_tucked() {
    for (spell, home) in [(catalog::unsummon as fn() -> _, true), (catalog::hallowed_burial, false)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let gem = hand(&mut g, 0, catalog::gemrazer());
        mutate(&mut g, gem, bear, true);
        assert_eq!((name(&g, bear), pt(&g, bear)), ("Gemrazer", (4, 4)));
        let targets = [perm(bear)];
        cast(&mut g, spell(), if home { &targets } else { &[] });
        for id in [bear, gem] {
            assert!(!on_board(&g, id));
            assert_eq!(in_hand(&g, 0, id), home);
            assert_eq!(g.players[0].library.iter().any(|c| c.id == id), !home);
        }
    }
}

#[test]
fn cr_730_2_a_card_over_a_token() {
    // The topmost component is a card, so the permanent is no token; flickered, the token part is gone and the card is back.
    let mut g = pod(2);
    cast(&mut g, catalog::advent_of_the_wurm(), &[]);
    let wurm = tokens(&g, 0)[0];
    let gem = hand(&mut g, 0, catalog::gemrazer());
    mutate(&mut g, gem, wurm, true);
    assert!(!g.battlefield_find(wurm).unwrap().is_token, "a Gemrazer card on top");
    assert_eq!(pt(&g, wurm), (4, 4));
    cast(&mut g, catalog::cloudshift(), &[perm(wurm)]);
    assert_eq!((named(&g, "Gemrazer"), g.battlefield.len()), (1, 1));
}

#[test]
fn cr_730_a_commander_in_a_pile() {
    // The commander goes to the command zone, the other card where the pile went.
    let mut g = super::cmdr_kit::pod(2);
    let brokkos = g.seat_commanders(0, vec![now(catalog::brokkos_apex_of_forever())])[0];
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let i = g.players[0].command.iter().position(|c| c.id == brokkos).unwrap();
    let card = g.players[0].command.remove(i);
    g.players[0].hand.push(card);
    mutate(&mut g, brokkos, bear, true);
    // CR 903.3a: the whole pile is the commander: its damage is commander damage.
    assert!(attack(&mut g, bear, 1));
    combat(&mut g);
    assert_eq!(g.commander_damage.get(&(1, brokkos)), Some(&6));
    destroy(&mut g, bear);
    assert!(in_graveyard(&g, 0, bear));
    assert!(g.players[0].command.iter().any(|c| c.id == brokkos));
}

#[test]
fn cr_702_140_a_copy_of_a_pile() {
    let mut g = pod(2);
    let nighthawk = ready(&mut g, 0, catalog::vampire_nighthawk());
    let gem = hand(&mut g, 0, catalog::gemrazer());
    mutate(&mut g, gem, nighthawk, true);
    let clone = cast_copy(&mut g, catalog::clone_card(), nighthawk);
    assert_eq!((name(&g, clone), pt(&g, clone)), ("Gemrazer", (4, 4)));
    for k in [Keyword::Flying, Keyword::Deathtouch, Keyword::Lifelink, Keyword::Trample] {
        assert!(has(&g, clone, k.clone()), "{k:?}");
    }
}

#[test]
fn cr_702_140_starrix_counts_its_mutations() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    for _ in 0..4 {
        on_top(&mut g, 0, catalog::memnite());
    }
    let one = hand(&mut g, 0, catalog::auspicious_starrix());
    mutate(&mut g, one, bear, true);
    assert_eq!(named(&g, "Memnite"), 1);
    let two = hand(&mut g, 0, catalog::auspicious_starrix());
    mutate(&mut g, two, bear, true);
    assert_eq!((named(&g, "Memnite"), named(&g, "Island")), (4, 1), "both abilities trigger, each for two");
}

#[test]
fn cr_201_3_the_name_of_either_face() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::NamedCard("Tibalt, Cosmic Impostor".into())]);
    enters(&mut g, 1, catalog::nevermore());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    let valki = hand(&mut g, 0, catalog::valki_god_of_lies());
    let back = GameAction::CastSpellBack { card_id: valki, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.clone().perform_action(back).is_err());
    let front = GameAction::CastSpell { card_id: valki, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(front).is_ok());
    // A named spell's land back may still be played.
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::NamedCard("Bala Ged Recovery".into())]);
    enters(&mut g, 1, catalog::nevermore());
    let bala = hand(&mut g, 0, catalog::bala_ged_recovery());
    g.priority.player_with_priority = 0;
    assert!(g.perform_action(GameAction::PlayLandBack(bala)).is_ok());
    // An adventure's name stops the adventure alone.
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::NamedCard("Stomp".into())]);
    enters(&mut g, 1, catalog::nevermore());
    let giant = hand(&mut g, 0, catalog::bonecrusher_giant());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    let stomp = GameAction::CastAdventure { card_id: giant, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.clone().perform_action(stomp).is_err());
    let cast = GameAction::CastSpell { card_id: giant, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast).is_ok());
}

#[test]
fn cr_702_26_an_oubliette_holds_until_it_goes() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    plus(&mut g, bear, 1);
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    let pit = cast(&mut g, catalog::oubliette(), &[]);
    assert!(!on_board(&g, bear));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!on_board(&g, bear), "it doesn't phase in with its controller's untap step");
    until(&mut g, 0, TurnStep::PreCombatMain);
    destroy(&mut g, pit);
    assert_eq!((pt(&g, bear), tapped(&g, bear)), ((3, 3), true));
}

#[test]
fn cr_702_26_a_guardian_before_a_wrath() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    let soldier = tokens(&g, 0)[0];
    let wrath = announce(&mut g, 0, catalog::wrath_of_god(), &[]);
    script(&mut g, [DecisionAnswer::Target(perm(bear)), DecisionAnswer::Target(perm(soldier)), DecisionAnswer::DeclineTarget]);
    let guard = announce(&mut g, 0, catalog::guardian_of_faith(), &[]);
    drain_stack(&mut g);
    let _ = wrath;
    assert!(!on_board(&g, guard));
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Upkeep);
    assert!(on_board(&g, bear) && on_board(&g, soldier), "tokens phase too: {}", asked(&g));
}

#[test]
fn cr_702_26_slipping_out_of_a_murder_and_of_combat() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    announce(&mut g, 0, catalog::murder(), &[perm(bear)]);
    cast_by(&mut g, 1, catalog::slip_out_the_back(), &[perm(bear)]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(pt(&g, bear), (3, 3));
    // An attacker that phases out deals nothing.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1));
    cast_by(&mut g, 1, catalog::slip_out_the_back(), &[perm(bear)]);
    combat(&mut g);
    assert_eq!(life(&g, 1), 20);
}

#[test]
fn cr_702_26d_a_ring_phased_out_returns_nothing() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    let priest = cast(&mut g, catalog::banisher_priest(), &[]);
    assert!(exiled(&g, bear));
    cast(&mut g, catalog::slip_out_the_back(), &[perm(priest)]);
    assert!(!on_board(&g, priest) && exiled(&g, bear), "it didn't leave the battlefield");
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Upkeep);
    assert!(on_board(&g, priest) && exiled(&g, bear));
    destroy(&mut g, priest);
    assert!(on_board(&g, bear));
}

#[test]
fn cr_101_2_silence_and_the_spell_before_it() {
    let mut g = pod(2);
    let bear = announce(&mut g, 1, catalog::ancestral_recall(), &[Target::Player(1)]);
    let _ = bear;
    let held = cards(&g, 1);
    cast_by(&mut g, 0, catalog::silence(), &[]);
    assert_eq!(cards(&g, 1), held + 3, "already cast");
    let bolt = hand(&mut g, 1, catalog::lightning_bolt());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    let cast = GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(cast).is_err());
    // Abilities are no spells.
    let pinger = ready(&mut g, 1, catalog::prodigal_sorcerer());
    assert!(activate_by(&mut g, 1, pinger, 0, &[Target::Player(0)]));
}

#[test]
fn cr_101_2_an_abolisher_and_lands() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::grand_abolisher());
    let pinger = ready(&mut g, 1, catalog::prodigal_sorcerer());
    let forest = ready(&mut g, 1, catalog::forest());
    let chandra = walker(&mut g, 1, catalog::chandra_torch_of_defiance(), 4);
    let _ = chandra;
    assert!(!activate_by(&mut g, 1, pinger, 0, &[Target::Player(0)]));
    assert!(activate_by(&mut g, 1, forest, 0, &[]));
    // On their own turn they do as they like.
    g.active_player_idx = 1;
    assert!(activate_by(&mut g, 1, pinger, 0, &[Target::Player(0)]));
}

#[test]
fn cr_708_a_clone_of_a_face_down_creature() {
    // A 2/2 with no name, no abilities, and nothing to turn up.
    let mut g = pod(2);
    let angel = hand(&mut g, 0, catalog::exalted_angel());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFaceDown { card_id: angel }).unwrap();
    drain_stack(&mut g);
    let clone = cast_copy(&mut g, catalog::clone_card(), angel);
    assert_eq!(pt(&g, clone), (2, 2));
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    assert!(g.clone().perform_action(GameAction::TurnFaceUp { card_id: clone }).is_err());
    g.perform_action(GameAction::TurnFaceUp { card_id: angel }).unwrap();
    assert_eq!((pt(&g, angel), pt(&g, clone)), ((4, 5), (2, 2)));
}

#[test]
fn cr_701_40_a_manifested_instant_stays_down() {
    let mut g = pod(2);
    let bolt = on_top(&mut g, 0, catalog::lightning_bolt());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::cloudform(), &[]);
    assert!(on_board(&g, bolt), "{}", asked(&g));
    assert_eq!((pt(&g, bolt), flying(&g, bolt), has(&g, bolt, Keyword::Hexproof)), ((2, 2), true, true));
    flood(&mut g, 0);
    assert!(g.perform_action(GameAction::TurnFaceUp { card_id: bolt }).is_err());
    // It dies as the card it is.
    destroy(&mut g, bolt);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bolt && c.definition.is_instant()));
}

#[test]
fn cr_708_a_flickered_manifest_is_a_card_again() {
    let mut g = pod(2);
    let angel = on_top(&mut g, 0, catalog::serra_angel());
    cast(&mut g, catalog::cloudform(), &[]);
    // Hexproof, but it's ours.
    cast(&mut g, catalog::cloudshift(), &[perm(angel)]);
    assert_eq!((name(&g, angel), pt(&g, angel)), ("Serra Angel", (4, 4)));
    // An instant flickered stays in exile (CR 400.4a).
    let mut g = pod(2);
    let bolt = on_top(&mut g, 0, catalog::lightning_bolt());
    cast(&mut g, catalog::cloudform(), &[]);
    cast(&mut g, catalog::cloudshift(), &[perm(bolt)]);
    assert!(exiled(&g, bolt));
}

#[test]
fn cr_702_140_an_illegal_host() {
    // Humans, and what somebody else owns.
    let mut g = pod(2);
    let human = ready(&mut g, 0, catalog::champion_of_the_parish());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::act_of_treason(), &[perm(theirs)]);
    let gem = hand(&mut g, 0, catalog::gemrazer());
    for host in [human, theirs] {
        flood(&mut g, 0);
        assert!(g.clone().perform_action(GameAction::CastMutate { card_id: gem, target: host, on_top: true, x_value: None }).is_err());
    }
}

#[test]
fn cr_704_an_etrata_with_three_hits() {
    let mut g = pod(2);
    let etrata = ready(&mut g, 0, catalog::etrata_the_silencer());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    for _ in 0..2 {
        let id = g.add_card_to_exile(1, catalog::memnite());
        g.exile.iter_mut().find(|c| c.id == id).unwrap().add_counters(CounterType::Hit, 1);
    }
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    assert!(attack(&mut g, etrata, 1));
    while !g.is_game_over() && g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.game_over, Some(Some(0)));
    let _ = CardType::Creature;
}
