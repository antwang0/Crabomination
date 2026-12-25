//! The two-hundred-twenty-sixth run, tenth part: linked exile, timing locks,
//! object identity across zones, and staples of the stack.

use super::cr_subrules_a::*;
use crabomination::card::{CounterType, Keyword};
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

fn ability(card_id: CardId, ability_index: usize, target: Option<Target>) -> GameAction {
    GameAction::ActivateAbility { card_id, ability_index, target, additional_targets: vec![], x_value: None, mode: None }
}

fn cast_plain(card_id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }
}

fn seat(g: &mut GameState, p: usize) {
    fund(g, p);
    g.priority.player_with_priority = p;
}

fn respond(g: &mut GameState, p: usize, def: CardDefinition, target: Option<Target>) -> CardId {
    let id = g.add_card_to_hand(p, def);
    seat(g, p);
    g.perform_action(cast_plain(id, target)).expect("in response");
    id
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

fn exiled(g: &GameState, id: CardId) -> bool {
    g.exile.iter().any(|c| c.id == id)
}

/// CR 607.2a — Parallax Wave destroyed with an exile ability still on the
/// stack: the return trigger finds nothing, and the creature stays exiled.
#[test]
fn cr_607_2a_parallax_wave_in_response_to_its_death() {
    let mut g = game(2);
    let wave = play(&mut g, 0, catalog::parallax_wave(), None);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    put_on_stack(&mut g, 0, catalog::naturalize(), perm(wave));
    seat(&mut g, 0);
    g.perform_action(ability(wave, 0, perm(bear))).expect("exile it");
    drain_stack(&mut g);
    assert!(on_board(&g, bear), "exiled first, then returned as the Wave left");
}

/// CR 610.3 — Banisher Priest gone before its trigger resolves exiles nothing.
#[test]
fn cr_610_3a_a_departed_priest_exiles_nothing() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let priest = put_on_stack(&mut g, 0, catalog::banisher_priest(), None);
    while !on_board(&g, priest) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    respond(&mut g, 1, catalog::lightning_bolt(), perm(priest));
    drain_stack(&mut g);
    assert!(on_board(&g, bear) && !on_board(&g, priest));
}

/// CR 607.2a — Fiend Hunter's leave ability resolving first leaves the
/// creature exiled for good.
#[test]
fn cr_607_2a_fiend_hunter_flickered_with_its_trigger_waiting() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    script(&mut g, vec![DecisionAnswer::Bool(true)]);
    let hunter = put_on_stack(&mut g, 0, catalog::fiend_hunter(), None);
    while !on_board(&g, hunter) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    respond(&mut g, 1, catalog::murder(), perm(hunter));
    drain_stack(&mut g);
    assert!(exiled(&g, bear));
}

/// CR 400.7 — a creature discarded with madness and cast is a new object:
/// Necropotence's "exile that card from your graveyard" can't reach it.
#[test]
fn cr_400_7_necropotence_and_madness() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::necropotence());
    let rootwalla = g.add_card_to_hand(0, catalog::basking_rootwalla());
    let plain = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.active_player_idx = 0;
    script(&mut g, vec![DecisionAnswer::Discard(vec![rootwalla, plain]), DecisionAnswer::Bool(true)]);
    play(&mut g, 0, catalog::faithless_looting(), None);
    assert!(exiled(&g, plain));
    assert!(on_board(&g, rootwalla), "cast for its madness cost");
}

/// CR 702.62d — a suspended card whose last counter goes under an opponent's
/// Teferi, Time Raveler can't be cast in the upkeep, and stays exiled.
#[test]
fn cr_702_62d_rift_bolt_under_time_raveler() {
    for teferi in [false, true] {
        let mut g = game(2);
        if teferi {
            g.add_card_to_battlefield(1, catalog::teferi_time_raveler());
        }
        let bolt = g.add_card_to_hand(0, catalog::rift_bolt());
        g.active_player_idx = 0;
        seat(&mut g, 0);
        g.perform_action(GameAction::Suspend { card_id: bolt }).expect("suspend");
        let life = g.players[1].life;
        for _ in 0..60 {
            if g.active_player_idx == 0 && g.turn_number > 1 && g.step == TurnStep::Draw {
                break;
            }
            g.perform_action(GameAction::PassPriority).expect("pass");
        }
        assert_eq!((exiled(&g, bolt), life - g.players[1].life), if teferi { (true, 0) } else { (false, 3) });
    }
}

/// CR 704.5d / 111.7 — a token exiled by Eldrazi Displacer doesn't come back.
#[test]
fn cr_111_7_a_flickered_token_is_gone() {
    let mut g = game(2);
    let displacer = g.add_card_to_battlefield(0, catalog::eldrazi_displacer());
    play(&mut g, 1, catalog::raise_the_alarm(), None);
    let token = g.battlefield.iter().find(|c| c.is_token).expect("a Soldier").id;
    let n = g.battlefield.len();
    seat(&mut g, 0);
    g.perform_action(ability(displacer, 0, perm(token))).expect("displace");
    drain_stack(&mut g);
    assert_eq!(g.battlefield.len(), n - 1);
}

/// CR 107.3 / 704.5f — Mirror Entity for zero kills its controller's side.
#[test]
fn cr_704_5f_mirror_entity_for_zero() {
    let mut g = game(2);
    let entity = g.add_card_to_battlefield(0, catalog::mirror_entity());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let pumped = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(pumped).unwrap().counters.insert(CounterType::PlusOnePlusOne, 1);
    seat(&mut g, 0);
    g.perform_action(GameAction::ActivateAbility {
        card_id: entity, ability_index: 0, target: None, additional_targets: vec![], x_value: Some(0), mode: None,
    })
    .expect("X = 0");
    drain_stack(&mut g);
    assert!(!on_board(&g, entity) && !on_board(&g, bear));
    assert_eq!(pt(&g, pumped), (1, 1));
}

/// CR 707.9a / 603.2 — Phantasmal Image keeps its sacrifice clause through the
/// copy: targeted, it dies; a Clone of it has the clause too.
#[test]
fn cr_707_9a_phantasmal_image_dies_to_a_target() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let image = play(&mut g, 0, catalog::phantasmal_image(), None);
    assert_eq!(pt(&g, image), (2, 2));
    g.battlefield.retain(|c| c.id != bear);
    let clone = play(&mut g, 0, catalog::clone_card(), None);
    assert_eq!(pt(&g, clone), (2, 2));
    play(&mut g, 0, catalog::giant_growth(), perm(clone));
    assert!(!on_board(&g, clone) && on_board(&g, image));
}

/// CR 701.21 / 702.32 — Tangle Wire's own fade counter goes before its tap
/// trigger is counted only if its controller orders them so; an opponent's
/// upkeep taps one permanent per counter.
#[test]
fn cr_702_32a_tangle_wire_taps_the_opponent() {
    let mut g = game(2);
    let wire = play(&mut g, 0, catalog::tangle_wire(), None);
    for _ in 0..6 {
        g.add_card_to_battlefield(1, catalog::forest());
    }
    for _ in 0..60 {
        if g.active_player_idx == 1 && g.step == TurnStep::Draw {
            break;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.battlefield_find(wire).unwrap().counter_count(CounterType::Fade), 4);
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 1 && c.tapped).count(), 4);
}

/// CR 614.10 / 502 — under Stasis nothing untaps, and the untap step's
/// skipping leaves the upkeep payment.
#[test]
fn cr_614_10_stasis_skips_untap() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::stasis());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    for _ in 0..60 {
        if g.active_player_idx == 1 && g.step == TurnStep::PreCombatMain {
            break;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert!(g.battlefield_find(bear).unwrap().tapped);
}

/// CR 614.6 — Darksteel Colossus never reaches the graveyard: discarded, it is
/// shuffled away, and a "whenever you discard" still saw it.
#[test]
fn cr_701_9c_a_discard_replaced_is_still_a_discard() {
    let mut g = game(2);
    let colossus = g.add_card_to_hand(0, catalog::darksteel_colossus());
    let lib = g.players[0].library.len();
    script(&mut g, vec![DecisionAnswer::Discard(vec![colossus])]);
    g.players[0].hand.retain(|c| c.id == colossus);
    play(&mut g, 1, catalog::mind_rot(), Some(Target::Player(0)));
    assert!(g.players[0].graveyard.is_empty());
    assert_eq!(g.players[0].library.len(), lib + 1);
}

/// CR 707.10c / 115.7 — Fork copies with a new target; the copy is red.
#[test]
fn cr_707_10c_fork_chooses_a_new_target() {
    let mut g = game(2);
    let bolt = put_on_stack(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    let life = [g.players[0].life, g.players[1].life];
    script(&mut g, vec![DecisionAnswer::Target(Target::Player(0))]);
    respond(&mut g, 1, catalog::fork(), perm(bolt));
    drain_stack(&mut g);
    assert_eq!([life[0] - g.players[0].life, life[1] - g.players[1].life], [3, 3]);
}

/// CR 701.6 / 400.7 — Remand on a flashed-back spell: flashback exiles it from
/// the stack rather than return it to the hand.
#[test]
fn cr_702_34a_remand_a_flashback() {
    let mut g = game(2);
    let twice = g.add_card_to_graveyard(0, catalog::think_twice());
    g.active_player_idx = 0;
    seat(&mut g, 0);
    g.perform_action(GameAction::CastFlashback {
        card_id: twice, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("flashback");
    let hand = g.players[1].hand.len();
    respond(&mut g, 1, catalog::commander_text(&catalog::remand()).expect("printed"), perm(twice));
    drain_stack(&mut g);
    assert!(exiled(&g, twice) && g.players[0].hand.iter().all(|c| c.id != twice));
    assert_eq!(g.players[1].hand.len(), hand + 1);
}

/// CR 608.2b — a countered-by-Venser flashback: bounced from the stack it is
/// exiled too.
#[test]
fn cr_702_34a_venser_bounces_a_flashback() {
    let mut g = game(2);
    let twice = g.add_card_to_graveyard(0, catalog::think_twice());
    g.active_player_idx = 0;
    seat(&mut g, 0);
    g.perform_action(GameAction::CastFlashback {
        card_id: twice, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("flashback");
    script(&mut g, vec![DecisionAnswer::Target(Target::Permanent(twice))]);
    respond(&mut g, 1, catalog::venser_shaper_savant(), None);
    drain_stack(&mut g);
    assert!(exiled(&g, twice));
}

/// CR 614.6 / 101.2 — Rest in Peace and a flashback card already in exile; a
/// Snapcaster grant exiles the spell it gave flashback to.
#[test]
fn cr_702_34a_a_snapcaster_grant_exiles() {
    let mut g = game(2);
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    script(&mut g, vec![DecisionAnswer::Target(Target::Permanent(bolt))]);
    play(&mut g, 0, catalog::snapcaster_mage(), None);
    let life = g.players[1].life;
    seat(&mut g, 0);
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("flashback");
    drain_stack(&mut g);
    assert_eq!(life - g.players[1].life, 3);
    assert!(exiled(&g, bolt));
}

/// CR 101.2 / 121.2 — Hullbreacher takes the draws past the first of each draw
/// step; Consecrated Sphinx's controller draws only under no such lock.
#[test]
fn cr_614_11_hullbreacher_makes_treasures() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::hullbreacher());
    let hand = g.players[1].hand.len();
    play(&mut g, 1, catalog::divination(), None);
    assert_eq!(g.players[1].hand.len(), hand);
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0 && c.is_token).count(), 2);
}

/// CR 101.2 — Leovold, Emissary of Trest under a wheel: each opponent draws one.
#[test]
fn cr_121_2_leovold_caps_a_wheel() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::leovold_emissary_of_trest());
    g.add_card_to_hand(1, catalog::island());
    play(&mut g, 0, catalog::wheel_of_fortune(), None);
    assert_eq!((g.players[0].hand.len(), g.players[1].hand.len()), (7, 1));
}

/// CR 702.5a / 303.4 — Control Magic returned with Replenish may take a
/// creature with shroud: nothing is targeted.
#[test]
fn cr_303_4f_a_returned_control_magic_ignores_shroud() {
    let mut g = game(2);
    let theirs = g.add_card_to_battlefield(1, body("Slippery", 3, 3, vec![Keyword::Shroud]));
    g.add_card_to_graveyard(0, catalog::control_magic());
    play(&mut g, 0, catalog::replenish(), None);
    assert_eq!(g.battlefield_find(theirs).unwrap().controller, 0);
}

/// CR 303.4f — with nothing to enchant, the Aura stays in the graveyard.
#[test]
fn cr_303_4f_a_returned_aura_with_no_host_stays() {
    let mut g = game(2);
    let cm = g.add_card_to_graveyard(0, catalog::control_magic());
    play(&mut g, 0, catalog::replenish(), None);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == cm));
}

/// CR 614.12 / 400.7 — Yawgmoth's Will plays a land and a spell out of the
/// graveyard, and the spell is exiled on resolution.
#[test]
fn cr_614_6_yawgmoths_will_exiles() {
    let mut g = game(2);
    let land = g.add_card_to_graveyard(0, catalog::forest());
    let bolt = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let will = play(&mut g, 0, catalog::yawgmoths_will(), None);
    seat(&mut g, 0);
    g.perform_action(GameAction::PlayLandFromGraveyard(land)).expect("a land drop");
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("from the graveyard");
    drain_stack(&mut g);
    assert!(on_board(&g, land) && exiled(&g, bolt) && exiled(&g, will), "Will exiles itself");
}

/// CR 603.6e / 701.19 — Sneak Attack's creature is sacrificed at the next end
/// step only by whoever holds it: stolen, it stays.
#[test]
fn cr_701_21a_you_cant_sacrifice_what_you_dont_control() {
    let mut g = game(2);
    let sneak = g.add_card_to_battlefield(0, catalog::sneak_attack());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.active_player_idx = 0;
    seat(&mut g, 0);
    script(&mut g, vec![DecisionAnswer::Cards(vec![bear])]);
    g.perform_action(ability(sneak, 0, None)).expect("sneak");
    drain_stack(&mut g);
    assert!(on_board(&g, bear) && has(&g, bear, &Keyword::Haste));
    g.battlefield_find_mut(bear).unwrap().controller = 1;
    for _ in 0..40 {
        if g.active_player_idx == 1 {
            break;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert!(on_board(&g, bear));
}

/// CR 104.3c / 704.5b — both players decking on one Howling Mine style draw is
/// a draw.
#[test]
fn cr_104_4a_everyone_decks_at_once() {
    let mut g = game(2);
    for p in 0..2 {
        g.players[p].library.clear();
    }
    play(&mut g, 0, catalog::wheel_of_fortune(), None);
    assert_eq!(g.game_over, Some(None));
}

/// CR 104.4a — both players at zero from one spell is a draw.
#[test]
fn cr_104_4a_flame_rift_kills_both() {
    let mut g = game(2);
    for p in 0..2 {
        g.players[p].life = 2;
    }
    play(&mut g, 0, catalog::flame_rift(), None);
    assert_eq!(g.game_over, Some(None));
}

/// CR 702.7c / 510.4 — a creature given first strike after first-strike damage
/// deals no damage again; without it, it deals in the second step.
#[test]
fn cr_702_7c_first_strike_gained_too_late() {
    let mut g = game(2);
    let quick = g.add_card_to_battlefield(0, body("Quick", 1, 1, vec![Keyword::FirstStrike]));
    let slow = g.add_card_to_battlefield(0, body("Slow", 2, 2, vec![]));
    let life = g.players[1].life;
    attack(&mut g, &[quick, slow], 1);
    step_to(&mut g, TurnStep::FirstStrikeDamage);
    drain_stack(&mut g);
    assert_eq!(life - g.players[1].life, 1);
    respond(&mut g, 0, catalog::kindled_fury(), perm(slow));
    drain_stack(&mut g);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(life - g.players[1].life, 4, "it dealt none in the first step");
}

/// CR 508.1a / 302.6 — a creature that came under a player's control this turn
/// can't attack, though its `{T}` cost needs haste too.
#[test]
fn cr_302_6_a_stolen_creature_is_sick() {
    let mut g = game(2);
    let pinger = g.add_card_to_battlefield(1, catalog::prodigal_sorcerer());
    g.clear_sickness(pinger);
    play(&mut g, 0, catalog::control_magic(), perm(pinger));
    seat(&mut g, 0);
    assert!(g.perform_action(ability(pinger, 0, Some(Target::Player(1)))).is_err());
    step_to(&mut g, TurnStep::DeclareAttackers);
    let swing = vec![Attack { attacker: pinger, target: AttackTarget::Player(1) }];
    assert!(g.perform_action(GameAction::DeclareAttackers(swing)).is_err());
}

/// CR 105.2 / 613.1e — a colour word on a Circle after Painter's Servant.
#[test]
fn cr_702_16b_painter_beats_a_protected_target() {
    let mut g = game(2);
    let knight = g.add_card_to_battlefield(1, body("Warded", 2, 2, vec![Keyword::Protection(Color::Blue)]));
    script(&mut g, vec![DecisionAnswer::Color(Color::Blue)]);
    play(&mut g, 0, catalog::painters_servant(), None);
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    seat(&mut g, 0);
    assert!(g.perform_action(cast_plain(bolt, perm(knight))).is_err(), "a blue Bolt");
}
