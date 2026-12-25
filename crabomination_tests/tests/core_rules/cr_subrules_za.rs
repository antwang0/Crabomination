//! The two-hundred-twenty-ninth run, last part: subrules of 701 no test had
//! cited (`scripts/cr_coverage.py --uncited 701`).

use super::cr_subrules_a::*;
use super::cr_subrules_u::*;
use crabomination::card::{CardDefinition, CardType, Keyword, SelectionRequirement, Zone};
use crabomination::catalog;
use crabomination::effect::shortcut::etb;
use crabomination::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crabomination::game::*;

fn tokens(g: &GameState, p: usize) -> Vec<CardId> {
    g.battlefield.iter().filter(|c| c.is_token && c.controller == p).map(|c| c.id).collect()
}

fn find(g: &GameState, name: &str) -> Option<CardId> {
    g.battlefield.iter().find(|c| c.definition.name == name).map(|c| c.id)
}

/// CR 701.14d — damage from a fight isn't combat damage: a
/// Fog doesn't stop it.
#[test]
fn cr_701_14d_a_fight_deals_no_combat_damage() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, catalog::serra_angel());
    let b = g.add_card_to_battlefield(1, catalog::hill_giant());
    play(&mut g, 0, catalog::fog(), None);
    let id = g.add_card_to_hand(0, catalog::pit_fight());
    let cast = GameAction::CastSpell {
        card_id: id,
        target: perm(a),
        additional_targets: vec![Target::Permanent(b)],
        mode: None,
        x_value: None,
    };
    assert!(go(&mut g, 0, cast));
    assert!(!on_board(&g, b) && on_board(&g, a));
}

/// CR 701.24b — Vampiric Tutor's card isn't part of the shuffle: it is on top.
#[test]
fn cr_701_24b_the_found_card_goes_on_top() {
    let mut g = game(2);
    let want = g.add_card_to_library(0, catalog::black_lotus());
    script(&mut g, vec![DecisionAnswer::Search(Some(want))]);
    play(&mut g, 0, catalog::vampiric_tutor(), None);
    assert_eq!(g.players[0].library.first().map(|c| c.id), Some(want));
    assert_eq!((g.players[0].library.len(), g.players[0].life), (11, 18));
}

/// CR 701.24e — an empty library shuffled still triggers a shuffle watcher.
#[test]
fn cr_701_24e_shuffling_an_empty_library_triggers() {
    let mut g = game(2);
    let trickster = g.add_card_to_battlefield(0, catalog::cosis_trickster());
    let fetch = g.add_card_to_battlefield(1, catalog::evolving_wilds());
    g.players[1].library.clear();
    script(&mut g, vec![DecisionAnswer::Search(None), DecisionAnswer::Bool(true)]);
    assert!(go(&mut g, 1, ability(fetch, 0, None)));
    assert_eq!(pt(&g, trickster), (2, 2));
}

/// CR 701.37c — "X" in a becomes-monstrous trigger is the monstrosity's X.
#[test]
fn cr_701_37c_the_monstrosity_x() {
    let mut g = game(2);
    let hydra = g.add_card_to_battlefield(0, catalog::hydra_broodmaster());
    fund(&mut g, 0);
    g.active_player_idx = 0;
    let grow = GameAction::ActivateAbility {
        card_id: hydra,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: Some(3),
        mode: None,
    };
    assert!(act(&mut g, 0, grow));
    drain_stack(&mut g);
    assert_eq!(pt(&g, hydra), (10, 10));
    let made = tokens(&g, 0);
    assert_eq!(made.len(), 3);
    assert!(made.iter().all(|&t| pt(&g, t) == (3, 3)));
}

/// CR 701.40b — a manifested creature card turns up for its mana cost, a land not
/// at all.
#[test]
fn cr_701_40b_a_manifested_card_turned_up() {
    for (def, up) in [(catalog::grizzly_bears(), true), (catalog::forest(), false)] {
        let mut g = game(2);
        let id = g.next_id();
        g.players[0].add_to_library_top(id, def);
        play(&mut g, 0, catalog::soul_summons(), None);
        assert_eq!(pt(&g, id), (2, 2));
        assert_eq!(go(&mut g, 0, GameAction::TurnFaceUp { card_id: id }), up);
    }
}

/// CR 701.27d / 707.2 — a permanent that isn't double-faced doesn't transform:
/// a Clone of a werewolf's back face stays that face.
#[test]
fn cr_701_27d_a_clone_of_a_back_face_stays() {
    let mut g = game(2);
    let thing = g.add_card_to_battlefield(0, catalog::huntmaster_of_the_fells());
    g.transform_permanent(thing, &mut vec![]);
    let back = pt(&g, thing);
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    let copy = play(&mut g, 0, catalog::clone_card(), None);
    assert_eq!(pt(&g, copy), back);
    g.transform_permanent(copy, &mut vec![]);
    assert_eq!(pt(&g, copy), back);
}

/// CR 608.2c — Humble Defector: two cards, then the target opponent has it.
#[test]
fn cr_608_2c_humble_defector_changes_hands() {
    let mut g = game(2);
    let id = g.add_card_to_battlefield(0, catalog::humble_defector());
    g.clear_sickness(id);
    assert!(go(&mut g, 0, ability(id, 0, Some(Target::Player(1)))));
    assert_eq!(g.players[0].hand.len(), 2);
    assert_eq!(g.computed_permanent(id).unwrap().controller, 1);
}

/// CR 701.7b — a doubled token is doubled as created: each of the two enters,
/// and each is counted by an enters trigger.
#[test]
fn cr_701_7b_doubled_tokens_each_enter() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::parallel_lives());
    g.add_card_to_battlefield(0, catalog::soul_warden());
    let life = g.players[0].life;
    play(&mut g, 0, catalog::raise_the_alarm(), None);
    assert_eq!((tokens(&g, 0).len(), g.players[0].life - life), (4, 4));
}

/// CR 712.8 — Westvale Abbey's five sacrifices, and Ormendahl is no
/// land: Blood Moon leaves him alone.
#[test]
fn cr_712_8_a_transformed_land_is_no_land() {
    let mut g = game(2);
    let abbey = g.add_card_to_battlefield(0, catalog::westvale_abbey());
    for _ in 0..5 {
        g.add_card_to_battlefield(0, catalog::memnite());
    }
    let index = catalog::westvale_abbey().activated_abilities.len() - 1;
    assert!(go(&mut g, 0, ability(abbey, index, None)));
    assert!(find(&g, "Memnite").is_none());
    g.add_card_to_battlefield(1, catalog::blood_moon());
    let prince = g.computed_permanent(abbey).unwrap();
    assert!(!prince.card_types().contains(&CardType::Land));
    assert_eq!(pt(&g, abbey), (9, 7));
    assert!(has(&g, abbey, &Keyword::Lifelink));
}

/// CR 712.18 — Soul Seizer comes back as an Aura on the creature it
/// takes, and leaves with it.
#[test]
fn cr_712_18_a_creature_that_becomes_an_aura() {
    let mut g = game(2);
    let seizer = g.add_card_to_battlefield(0, catalog::soul_seizer());
    let giant = g.add_card_to_battlefield(1, catalog::hill_giant());
    script(&mut g, vec![DecisionAnswer::Bool(true); 2]);
    attack(&mut g, &[seizer], 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.battlefield_find(seizer).unwrap().attached_to, Some(giant));
    assert_eq!(g.computed_permanent(giant).unwrap().controller, 0);
    play(&mut g, 1, catalog::disenchant(), perm(seizer));
    assert_eq!(g.computed_permanent(giant).unwrap().controller, 1);
}

/// CR 701.15d — goaded twice by one player is goaded once: it may attack the
/// third player freely.
#[test]
fn cr_701_15d_goaded_twice_by_one_player() {
    let mut g = game(3);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    for _ in 0..2 {
        play(&mut g, 0, catalog::disrupt_decorum(), None);
    }
    main_of(&mut g, 1);
    g.clear_sickness(bear);
    step_to(&mut g, TurnStep::DeclareAttackers);
    g.priority.player_with_priority = 1;
    let at = |seat| GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(seat) }]);
    assert!(g.clone().perform_action(at(0)).is_err(), "not at the goader");
    assert!(g.perform_action(at(2)).is_ok());
}

/// CR 614.12b — two shock lands entering at once with three life: only one can be
/// paid for.
#[test]
fn cr_614_12b_two_shock_lands_at_three_life() {
    let mut g = game(2);
    g.players[0].life = 3;
    let lands = [catalog::steam_vents(), catalog::blood_crypt()].map(|d| g.add_card_to_graveyard(0, d));
    script(&mut g, vec![DecisionAnswer::Mode(0); 2]);
    let all = Effect::Move {
        what: Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: SelectionRequirement::Land },
        to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
    };
    let mut rite = catalog::divination();
    rite.effect = all;
    play(&mut g, 0, rite, None);
    let untapped = lands.iter().filter(|&&l| !g.battlefield_find(l).unwrap().tapped).count();
    assert_eq!((g.players[0].life, untapped), (1, 1));
}

/// CR 603.2a — Teferi, Time Raveler stops casts, not triggers.
#[test]
fn cr_603_2a_triggers_go_on_under_teferi() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::teferi_time_raveler());
    g.add_card_to_battlefield(1, catalog::soul_warden());
    let life = g.players[1].life;
    play(&mut g, 0, catalog::grizzly_bears(), None);
    assert_eq!(g.players[1].life, life + 1);
}

/// CR 303.4e — a stolen creature's Aura stays its caster's: Rancor on a
/// creature that changes hands comes back to its owner's hand.
#[test]
fn cr_303_4e_an_aura_keeps_its_controller() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let rancor = play(&mut g, 0, catalog::rancor(), perm(bear));
    play(&mut g, 1, catalog::control_magic(), perm(bear));
    assert_eq!(g.computed_permanent(rancor).unwrap().controller, 0);
    assert_eq!(pt(&g, bear), (4, 2));
    play(&mut g, 0, catalog::murder(), perm(bear));
    assert!(held(&g, 0, rancor));
}

/// CR 400.7 — a pump ends with the object it was on.
#[test]
fn cr_400_7_a_pump_ends_with_the_object() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    play(&mut g, 0, catalog::giant_growth(), perm(bear));
    play(&mut g, 0, catalog::cloudshift(), perm(bear));
    assert_eq!(pt(&g, bear), (2, 2));
}

/// CR 608.2j — "a creature with power 4 or greater" reads the live power: a
/// pumped Bear is ferocious.
#[test]
fn cr_608_2j_ferocious_reads_live_power() {
    for pumped in [false, true] {
        let mut g = game(2);
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        if pumped {
            play(&mut g, 0, catalog::giant_growth(), perm(bear));
        }
        play(&mut g, 0, catalog::temur_battle_rage(), perm(bear));
        assert_eq!(has(&g, bear, &Keyword::Trample), pumped);
        assert!(has(&g, bear, &Keyword::DoubleStrike));
    }
}

/// A free cast's automatic targets (Etali finding Soulfire Eruption) are every
/// opponent and their creatures, never the caster or their board (CR 601.2c).
#[test]
fn a_hostile_fan_out_spares_its_own_caster() {
    let mut g = game(3);
    let mine = g.add_card_to_battlefield(0, catalog::serra_angel());
    let theirs = g.add_card_to_battlefield(1, catalog::hill_giant());
    let (first, mut got) =
        g.auto_targets_for_effect_all_slots_x(&catalog::soulfire_eruption().effect, 0, None, false, None, None);
    got.extend(first);
    for t in [Target::Player(1), Target::Player(2), Target::Permanent(theirs)] {
        assert!(got.contains(&t), "{t:?} missing: {got:?}");
    }
    assert!(!got.contains(&Target::Player(0)) && !got.contains(&Target::Permanent(mine)), "{got:?}");
}

/// The same for an enters trigger: 1 damage to each of up to four targets, one
/// of the steps aiming at nobody.
#[test]
fn a_hostile_trigger_goes_on_from_seats_to_creatures() {
    let mut g = game(3);
    let mine = g.add_card_to_battlefield(0, catalog::serra_angel());
    let theirs = g.add_card_to_battlefield(1, catalog::hill_giant());
    let pinger = CardDefinition {
        triggered_abilities: vec![etb(Effect::ApplyToTargets {
            max_targets: 4,
            min_targets: 0,
            filter: SelectionRequirement::Creature.or(SelectionRequirement::Player),
            effect: Box::new(Effect::Seq(vec![
                Effect::Scry { who: PlayerRef::You, amount: Value::ONE },
                Effect::DealDamage { to: Selector::Target(0), amount: Value::ONE },
            ])),
        })],
        ..catalog::grizzly_bears()
    };
    let life: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    play(&mut g, 0, pinger, None);
    let hurt = |g: &GameState, c| g.battlefield.iter().find(|x| x.id == c).unwrap().damage;
    assert_eq!(g.players.iter().zip(&life).map(|(p, l)| l - p.life).collect::<Vec<_>>(), [0, 1, 1]);
    assert_eq!((hurt(&g, mine), hurt(&g, theirs)), (0, 1));
}
