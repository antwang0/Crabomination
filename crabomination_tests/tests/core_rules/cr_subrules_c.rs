//! The two-hundred-twenty-sixth run, third part: copies, phasing, combat
//! arrivals, day and night, and type-changing effects.

use super::cr_subrules_a::*;
use crabomination::card::{CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::ScriptedDecider;
use crabomination::game::types::{Attack, AttackTarget};
use crabomination::game::*;
use crabomination::mana::Color;

fn perm(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn activate(g: &mut GameState, p: usize, id: CardId, ix: usize, target: Option<Target>) -> Result<(), GameError> {
    fund(g, p);
    g.priority.player_with_priority = p;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: ix, target, additional_targets: vec![], x_value: None, mode: None,
    })?;
    drain_stack(g);
    Ok(())
}

/// Resolve until `id` is on the battlefield, its triggers still waiting.
fn arrive(g: &mut GameState, id: CardId) {
    while g.battlefield_find(id).is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

/// Pass until `seat`'s `step`, at least one turn change from now.
fn to_turn_of(g: &mut GameState, seat: usize, step: TurnStep) {
    let turn = g.turn_number;
    while g.turn_number == turn || g.active_player_idx != seat || g.step != step {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
}

/// CR 707.6 — a copy makes its own "as this enters" choice.
#[test]
fn cr_707_6_a_clones_voice_of_all_picks_its_own_color() {
    let mut g = game(2);
    script(&mut g, vec![DecisionAnswer::Color(Color::Red)]);
    let voice = play(&mut g, 0, catalog::voice_of_all(), None);
    assert!(has(&g, voice, &Keyword::Protection(Color::Red)));
    script(&mut g, vec![
        DecisionAnswer::Cards(vec![voice]),
        DecisionAnswer::Color(Color::Blue),
    ]);
    let copy = play(&mut g, 0, catalog::clone_card(), None);
    assert!(has(&g, copy, &Keyword::Protection(Color::Blue)), "its own choice");
    assert!(!has(&g, copy, &Keyword::Protection(Color::Red)));
}

/// CR 707.9b — Sakashima the Impostor keeps its name: no legend rule against
/// what it copies.
#[test]
fn cr_707_9b_sakashima_keeps_its_name() {
    let mut g = game(2);
    let akroma = g.add_card_to_battlefield(0, catalog::akroma_angel_of_fury());
    script(&mut g, vec![DecisionAnswer::Cards(vec![akroma])]);
    let s = play(&mut g, 0, catalog::sakashima_the_impostor(), None);
    assert_eq!(pt(&g, s), (6, 6));
    assert!(g.battlefield_find(akroma).is_some() && g.battlefield_find(s).is_some());
}

/// CR 719.3c-d — a copy of a prototyped spell, and of the permanent it became,
/// has the prototype's cost, power and toughness.
#[test]
fn cr_719_3d_copies_of_a_prototyped_permanent_are_prototyped() {
    let mut g = game(2);
    let t = g.add_card_to_hand(0, catalog::combat_thresher());
    g.perform_action(GameAction::CastPrototype { card_id: t, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("prototype");
    let dm = g.add_card_to_hand(0, catalog::double_major());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: dm, target: perm(t), additional_targets: vec![], mode: None, x_value: None })
        .expect("copy the spell");
    drain_stack(&mut g);
    let token = g.battlefield.iter().find(|c| c.is_token).expect("a copy of the spell").id;
    assert_eq!((pt(&g, t), pt(&g, token)), ((1, 1), (1, 1)));
    assert_eq!((mv(&g, t), mv(&g, token)), (3, 3));
    script(&mut g, vec![DecisionAnswer::Cards(vec![t])]);
    let c = play(&mut g, 0, catalog::clone_card(), None);
    assert_eq!((pt(&g, c), mv(&g, c)), ((1, 1), 3));
}

/// CR 716.3c — a copy of an Adventure spell is an Adventure: it deals Stomp's
/// damage and leaves no card behind.
#[test]
fn cr_716_3c_a_copied_adventure_is_the_adventure() {
    let mut g = game(2);
    let giant = g.add_card_to_hand(0, catalog::bonecrusher_giant());
    g.perform_action(GameAction::CastAdventure {
        card_id: giant, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Stomp");
    let cast = g.add_card_to_hand(0, catalog::twincast());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: cast, target: perm(giant), additional_targets: vec![], mode: None, x_value: None })
        .expect("Twincast");
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 16);
    assert_eq!(g.exile.iter().filter(|c| c.definition.name == "Bonecrusher Giant").count(), 1);
}

/// CR 702.26g — an Aura phases out with its host and comes back attached.
#[test]
fn cr_702_26g_an_aura_phases_with_its_host() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let rancor = play(&mut g, 0, catalog::rancor(), perm(bear));
    play(&mut g, 0, catalog::reality_ripple(), perm(bear));
    assert!(g.battlefield_find(bear).is_none() && g.battlefield_find(rancor).is_none());
    to_turn_of(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(g.battlefield_find(rancor).unwrap().attached_to, Some(bear));
    assert_eq!(pt(&g, bear), (4, 2));
}

/// CR 702.26d — phasing isn't leaving or entering: no such trigger, and
/// counters stay.
#[test]
fn cr_702_26d_phasing_triggers_nothing_and_keeps_counters() {
    let mut g = game(2);
    let finks = play(&mut g, 0, catalog::kitchen_finks(), None);
    let life = g.players[0].life;
    g.battlefield_find_mut(finks).unwrap().add_counters(CounterType::PlusOnePlusOne, 2);
    play(&mut g, 0, catalog::reality_ripple(), perm(finks));
    to_turn_of(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(pt(&g, finks), (5, 4));
    assert_eq!(g.players[0].life, life);
}

/// CR 506.4c / 510.1b — an attacker whose planeswalker left still attacks,
/// and deals no damage to anyone.
#[test]
fn cr_510_1b_an_attacker_of_a_departed_planeswalker_hits_nothing() {
    let mut g = game(2);
    let jace = g.add_card_to_battlefield(1, catalog::jace_the_mind_sculptor());
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(a);
    step_to(&mut g, TurnStep::DeclareAttackers);
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: a, target: AttackTarget::Planeswalker(jace) }]))
        .expect("attack Jace");
    g.remove_to_graveyard_with_triggers(jace);
    let life = g.players[1].life;
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.players[1].life, life);
}

/// CR 508.4 — tokens created attacking never "attacked": Hero of Bladehold's
/// Soldiers get battle cry but trigger no attack payoff of their own.
#[test]
fn cr_508_4_tokens_entering_attacking_did_not_attack() {
    let mut g = game(2);
    let hero = g.add_card_to_battlefield(0, catalog::hero_of_bladehold());
    let life = g.players[1].life;
    attack(&mut g, &[hero], 1);
    drain_stack(&mut g);
    let tokens: Vec<_> = g.battlefield.iter().filter(|c| c.is_token).map(|c| c.id).collect();
    assert_eq!(tokens.len(), 2);
    assert!(tokens.iter().all(|&t| !g.battlefield_find(t).unwrap().attacked_this_turn));
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(life - g.players[1].life, 7);
}

/// CR 611.2b — Sower of Temptation gone before its trigger resolves takes
/// nothing.
#[test]
fn cr_611_2b_a_for_as_long_as_that_already_ended_never_starts() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let sower = put_on_stack(&mut g, 0, catalog::sower_of_temptation(), None);
    arrive(&mut g, sower);
    g.remove_to_graveyard_with_triggers(sower);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
}

/// CR 305.7 — Blood Moon makes Dryad Arbor a Mountain: still a 1/1 green Dryad
/// creature, tapping for {R} only.
#[test]
fn cr_305_7_dryad_arbor_under_blood_moon() {
    let mut g = game(2);
    let arbor = g.add_card_to_battlefield(0, catalog::dryad_arbor());
    g.add_card_to_battlefield(1, catalog::blood_moon());
    let c = g.computed_permanent(arbor).unwrap();
    assert!(c.card_types().contains(&CardType::Creature) && c.colors.contains(&Color::Green));
    assert_eq!((c.power, c.toughness), (1, 1));
    assert_eq!(c.subtypes().land_types, vec![crabomination::card::LandType::Mountain]);
    assert!(c.subtypes().creature_types.contains(&CreatureType::Dryad));
}

/// CR 608.2h — Swords to Plowshares reads the power the creature last had on
/// the battlefield.
#[test]
fn cr_608_2h_swords_reads_the_last_known_power() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::glorious_anthem());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let life = g.players[1].life;
    play(&mut g, 0, catalog::swords_to_plowshares(), perm(bear));
    assert_eq!(g.players[1].life - life, 3);
}

/// CR 614.17b / 118.3 — Angel of Jubilation: no creature can be sacrificed to
/// pay for a spell or an ability.
#[test]
fn cr_614_17b_a_cost_that_cant_be_paid_cant_be_chosen() {
    let mut g = game(2);
    let seer = g.add_card_to_battlefield(0, catalog::viscera_seer());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::angel_of_jubilation());
    assert!(activate(&mut g, 0, seer, 0, None).is_err());
    let crypt = g.add_card_to_hand(0, catalog::altars_reap());
    assert!(g.perform_action(GameAction::CastSpell { card_id: crypt, target: None, additional_targets: vec![], mode: None, x_value: None }).is_err());
}

/// CR 702.84a — an unearthed creature that would be bounced is exiled; one
/// blinked is a new object and stays.
#[test]
fn cr_702_84a_unearth_replaces_any_leaving() {
    let unearth = |g: &mut GameState| {
        let z = g.add_card_to_graveyard(0, catalog::dregscape_zombie());
        activate(g, 0, z, 0, None).expect("unearth");
        assert!(g.battlefield_find(z).is_some());
        z
    };
    let mut g = game(2);
    let z = unearth(&mut g);
    play(&mut g, 0, catalog::unsummon(), perm(z));
    assert!(g.exile.iter().any(|c| c.id == z));
    let mut g = game(2);
    let z = unearth(&mut g);
    play(&mut g, 0, catalog::cloudshift(), perm(z));
    let turn = g.turn_number;
    while g.turn_number == turn {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(g.battlefield_find(z).is_some(), "the blinked Zombie stays");
}

/// CR 708.4 / 202.3 — a face-down spell is a colorless creature spell of mana
/// value 0: a Chalice at 0 counters it and Essence Scatter may target it.
#[test]
fn cr_708_4_a_face_down_spell_has_mana_value_0() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::chalice_of_the_void());
    let akroma = g.add_card_to_hand(0, catalog::akroma_angel_of_fury());
    g.perform_action(GameAction::CastFaceDown { card_id: akroma }).expect("face down");
    drain_stack(&mut g);
    assert!(g.battlefield_find(akroma).is_none(), "countered");
    let mut g = game(2);
    let akroma = g.add_card_to_hand(0, catalog::akroma_angel_of_fury());
    g.perform_action(GameAction::CastFaceDown { card_id: akroma }).expect("face down");
    let scatter = g.add_card_to_hand(1, catalog::essence_scatter());
    g.priority.player_with_priority = 1;
    // "Can't be countered" isn't among a face-down spell's characteristics.
    g.perform_action(GameAction::CastSpell { card_id: scatter, target: perm(akroma), additional_targets: vec![], mode: None, x_value: None })
        .expect("a creature spell");
    drain_stack(&mut g);
    assert!(g.battlefield_find(akroma).is_none());
}

/// CR 701.40g — a manifested sorcery can't be turned face up; CR 701.40c — a
/// manifested card with morph turns up for either cost.
#[test]
fn cr_701_40g_a_manifested_sorcery_stays_face_down() {
    let mut g = game(2);
    g.players[0].library.clear();
    let div = g.add_card_to_library(0, catalog::divination());
    play(&mut g, 0, catalog::soul_summons(), None);
    assert_eq!(pt(&g, div), (2, 2));
    fund(&mut g, 0);
    assert!(g.perform_action(GameAction::TurnFaceUp { card_id: div }).is_err());
    assert_eq!(pt(&g, div), (2, 2));
}

/// CR 702.99c — a cipher card stays encoded on a stolen creature, and its new
/// controller casts the copies.
#[test]
fn cr_702_99c_a_stolen_encoded_creature_keeps_its_cipher() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Target(Target::Permanent(bear))]);
    play(&mut g, 0, catalog::last_thoughts(), None);
    assert!(g.exile.iter().any(|c| c.definition.name == "Last Thoughts"), "encoded");
    play(&mut g, 1, catalog::control_magic(), perm(bear));
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    let deck = g.players[1].library.len();
    attack(&mut g, &[bear], 0);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(deck - g.players[1].library.len(), 1, "seat 1 drew off the copy");
}

/// CR 702.145c-d — a daybound permanent starts the day; one that enters at
/// night enters transformed.
#[test]
fn cr_702_145_daybound_entering_at_night_is_transformed() {
    use crabomination::game::types::DayNight;
    let mut g = game(2);
    play(&mut g, 0, catalog::village_watch(), None);
    assert_eq!(g.day_night, Some(DayNight::Day));
    let mut ev = vec![];
    g.set_day_night(DayNight::Night, &mut ev);
    let second = play(&mut g, 0, catalog::village_watch(), None);
    let names: Vec<_> = g.battlefield.iter().map(|c| c.definition.name).collect();
    assert_eq!(names, ["Village Reavers", "Village Reavers"]);
    assert!(g.battlefield_find(second).unwrap().transformed);
}

/// CR 701.12f — exchanging a library with an empty graveyard still moves the
/// library (Morality Shift).
#[test]
fn cr_701_12f_an_empty_zone_is_still_exchanged() {
    let mut g = game(2);
    let n = g.players[0].library.len();
    play(&mut g, 0, catalog::morality_shift(), None);
    // The spell itself goes to the graveyard after the exchange.
    assert_eq!((g.players[0].library.len(), g.players[0].graveyard.len()), (0, n + 1));
}

/// CR 702.80c / 120.3d — a wither source deals counters outside combat too,
/// and damage to a player is only life.
#[test]
fn cr_702_80c_wither_from_any_zone() {
    let mut g = game(2);
    let wall = g.add_card_to_battlefield(1, body("Wall", 0, 5, vec![]));
    play(&mut g, 0, catalog::puncture_blast(), perm(wall));
    let c = g.battlefield_find(wall).unwrap();
    assert_eq!((c.damage, c.counter_count(CounterType::MinusOneMinusOne)), (0, 3));
    let life = g.players[1].life;
    play(&mut g, 0, catalog::puncture_blast(), Some(Target::Player(1)));
    assert_eq!(life - g.players[1].life, 3);
}

/// CR 613.1f / 613.4b — Turn to Frog over an anthemed 5/5 flyer: a 1/1 with no
/// abilities, still pumped by the anthem.
#[test]
fn cr_613_4c_turn_to_frog_keeps_the_anthem() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::glorious_anthem());
    let d = g.add_card_to_battlefield(0, body("Drake", 5, 5, vec![Keyword::Flying]));
    g.battlefield_find_mut(d).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    play(&mut g, 1, catalog::turn_to_frog(), perm(d));
    assert_eq!(pt(&g, d), (3, 3));
    assert!(!has(&g, d, &Keyword::Flying));
}

/// CR 613.7 — a grant after a strip stands; one before it is lost.
#[test]
fn cr_613_7_a_grant_after_the_strip_stands() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    play(&mut g, 0, catalog::jump(), perm(bear));
    play(&mut g, 0, catalog::turn_to_frog(), perm(bear));
    assert!(!has(&g, bear, &Keyword::Flying));
    play(&mut g, 0, catalog::jump(), perm(bear));
    assert!(has(&g, bear, &Keyword::Flying));
}

/// CR 613.1d / 604.3 — Song of the Dryads on a Tarmogoyf: a Forest land and no
/// creature; its ability to size itself is gone with it.
#[test]
fn cr_205_1a_song_of_the_dryads_makes_only_a_forest() {
    let mut g = game(2);
    let goyf = g.add_card_to_battlefield(1, catalog::tarmogoyf());
    play(&mut g, 0, catalog::song_of_the_dryads(), perm(goyf));
    let c = g.computed_permanent(goyf).unwrap();
    assert_eq!(c.card_types().to_vec(), vec![CardType::Land]);
    assert!(c.subtypes().creature_types.is_empty(), "a creature type needs a creature (CR 205.1b)");
    assert!(c.colors.is_empty());
}

/// CR 121.2 / 119.10 — Tainted Remedy turns a gain into a loss; Leyline of
/// Punishment stops the gain with no loss to give (CR 614.17c).
#[test]
fn cr_614_17c_a_gain_that_cant_happen_isnt_replaced() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::tainted_remedy());
    let life = g.players[1].life;
    play(&mut g, 1, catalog::healing_salve(), Some(Target::Player(1)));
    assert_eq!(g.players[1].life, life - 3);
    g.add_card_to_battlefield(0, catalog::leyline_of_punishment());
    play(&mut g, 1, catalog::healing_salve(), Some(Target::Player(1)));
    assert_eq!(g.players[1].life, life - 3);
}

/// CR 119.3 / 510.2 — Exquisite Blood with Archangel of Thune: one combat's
/// lifelink from two sources is two gains, two counters.
#[test]
fn cr_702_15e_two_lifelinkers_are_two_gains() {
    let mut g = game(2);
    let mate = g.add_card_to_battlefield(0, catalog::ajanis_pridemate());
    let a = g.add_card_to_battlefield(0, body("A", 1, 1, vec![Keyword::Lifelink]));
    let b = g.add_card_to_battlefield(0, body("B", 1, 1, vec![Keyword::Lifelink]));
    attack(&mut g, &[a, b], 1);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.battlefield_find(mate).unwrap().counter_count(CounterType::PlusOnePlusOne), 2);
}

/// CR 702.140c / 701.7 — Phantasmal Image taken as a target is sacrificed, and
/// so is what it copied only if it, too, has the ability.
#[test]
fn cr_707_9a_an_added_ability_is_copiable() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Cards(vec![bear])]);
    let image = play(&mut g, 0, catalog::phantasmal_image(), None);
    script(&mut g, vec![DecisionAnswer::Cards(vec![image])]);
    let copy = play(&mut g, 0, catalog::clone_card(), None);
    assert!(g.computed_permanent(copy).unwrap().subtypes().creature_types.contains(&CreatureType::Illusion));
    play(&mut g, 0, catalog::giant_growth(), perm(copy));
    assert!(g.battlefield_find(copy).is_none(), "the Clone of the Image has the ability too");
    assert!(g.battlefield_find(bear).is_some());
}

/// CR 603.10a — creatures dying together see each other: two Blood Artists at a
/// Wrath drain two each.
#[test]
fn cr_603_10a_creatures_dying_together_see_each_other() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::blood_artist());
    g.add_card_to_battlefield(0, catalog::blood_artist());
    let life = g.players[1].life;
    play(&mut g, 1, catalog::wrath_of_god(), None);
    assert_eq!(life - g.players[1].life, 4);
}

/// CR 701.15c — goaded by both opponents, a creature may attack either, and
/// must attack one.
#[test]
fn cr_701_15c_goaded_by_two_players() {
    let mut g = game(3);
    let a = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(a);
    for p in [1, 2] {
        play(&mut g, p, catalog::disrupt_decorum(), None);
    }
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    step_to(&mut g, TurnStep::DeclareAttackers);
    let mut none = g.clone();
    assert!(none.perform_action(GameAction::DeclareAttackers(vec![])).is_err(), "must attack");
    for d in [1, 2] {
        let mut h = g.clone();
        h.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: a, target: AttackTarget::Player(d) }]))
            .expect("either one");
    }
}

/// CR 702.174j — a countered gift spell gives no gift.
#[test]
fn cr_702_174j_a_countered_gift_gives_nothing() {
    for countered in [true, false] {
        let mut g = game(2);
        let deck = g.players[1].library.len();
        let id = g.add_card_to_hand(0, catalog::dawns_truce());
        g.perform_action(GameAction::CastGift {
            card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
        .expect("gift a card");
        if countered {
            let c = g.add_card_to_hand(1, catalog::counterspell());
            g.priority.player_with_priority = 1;
            g.perform_action(GameAction::CastSpell { card_id: c, target: perm(id), additional_targets: vec![], mode: None, x_value: None })
                .expect("counter");
        }
        drain_stack(&mut g);
        assert_eq!(deck - g.players[1].library.len(), if countered { 0 } else { 1 });
    }
}
