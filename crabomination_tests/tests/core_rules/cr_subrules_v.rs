//! The two-hundred-twenty-ninth run, second part: replacement effects meeting
//! each other, and permissions meeting restrictions, on much-played cards.

use super::cr_subrules_a::*;
use super::cr_subrules_u::*;
use crabomination::card::{CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::game::*;
use crabomination::mana::Color;

fn flashback(card_id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastFlashback { card_id, target, additional_targets: vec![], mode: None, x_value: None }
}

fn on_top(g: &mut GameState, p: usize, def: CardDefinition) -> CardId {
    let id = g.next_id();
    g.players[p].add_to_library_top(id, def);
    id
}

fn named(g: &GameState, name: &str) -> usize {
    g.battlefield.iter().filter(|c| c.definition.name == name).count()
}

/// CR 614.12 / 122.6 — Vorinclex halves the counters an opponent's planeswalker
/// enters with, and doubles his controller's.
#[test]
fn cr_614_12_vorinclex_and_entering_loyalty() {
    for (p, want) in [(0, 8), (1, 2)] {
        let mut g = game(2);
        g.add_card_to_battlefield(0, catalog::vorinclex_monstrous_raider());
        let id = play(&mut g, p, catalog::oko_thief_of_crowns(), None);
        assert_eq!(g.battlefield_find(id).unwrap().counter_count(CounterType::Loyalty), want);
    }
}

/// CR 614.1a — The Ozolith and Hardened Scales: the counters moved are counters
/// put, one more of them.
#[test]
fn cr_614_1a_hardened_scales_reads_moved_counters() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::hardened_scales());
    let worker = g.add_card_to_battlefield(0, catalog::arcbound_worker());
    g.battlefield_find_mut(worker).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    let other = g.add_card_to_battlefield(0, catalog::memnite());
    script(&mut g, vec![DecisionAnswer::Bool(true), DecisionAnswer::Bool(true)]);
    play(&mut g, 1, catalog::murder(), perm(worker));
    assert_eq!(pt(&g, other), (3, 3), "modular 1 and one more");
}

/// CR 616.1 — Anointed Procession and Doubling Season: one token is four.
#[test]
fn cr_616_1_two_token_doublers() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::anointed_procession());
    g.add_card_to_battlefield(0, catalog::doubling_season());
    play(&mut g, 0, catalog::raise_the_alarm(), None);
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), 8);
}

/// CR 614.6 — Leyline of the Void: an opponent's milled Narcomoeba is exiled and
/// triggers nothing.
#[test]
fn cr_614_6_leyline_of_the_void_and_the_mill() {
    for leyline in [false, true] {
        let mut g = game(2);
        if leyline {
            g.add_card_to_battlefield(1, catalog::leyline_of_the_void());
        }
        let id = on_top(&mut g, 0, catalog::narcomoeba());
        script(&mut g, vec![DecisionAnswer::Bool(true); 3]);
        play(&mut g, 1, catalog::tome_scour(), Some(Target::Player(0)));
        assert_eq!((on_board(&g, id), exiled(&g, id)), (!leyline, leyline));
    }
}

/// CR 702.34a — a flashed back spell that is countered is exiled.
#[test]
fn cr_702_34a_a_countered_flashback_is_exiled() {
    let mut g = game(2);
    let id = g.add_card_to_graveyard(0, catalog::faithless_looting());
    fund(&mut g, 0);
    g.active_player_idx = 0;
    assert!(act(&mut g, 0, flashback(id, None)));
    let stop = g.add_card_to_hand(1, catalog::counterspell());
    fund(&mut g, 1);
    assert!(act(&mut g, 1, plain(stop, perm(id))));
    drain_stack(&mut g);
    assert!(exiled(&g, id));
}

/// CR 702.34a / 601.3b — flashback keeps the card's timing: a sorcery not on an
/// opponent's turn, unless a flash grant covers it.
#[test]
fn cr_702_34_flashback_keeps_the_cards_timing() {
    for flash in [false, true] {
        let mut g = game(2);
        if flash {
            g.add_card_to_battlefield(0, catalog::leyline_of_anticipation());
        }
        let id = g.add_card_to_graveyard(0, catalog::faithless_looting());
        fund(&mut g, 0);
        g.active_player_idx = 1;
        assert_eq!(act(&mut g, 0, flashback(id, None)), flash);
    }
}

/// CR 702.8 — a vanilla creature under Vedalken Orrery, cast in response.
#[test]
fn cr_702_8_vedalken_orrery() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::vedalken_orrery());
    put_on_stack(&mut g, 1, catalog::divination(), None);
    let id = g.add_card_to_hand(0, catalog::grizzly_bears());
    fund(&mut g, 0);
    assert!(act(&mut g, 0, plain(id, None)));
}

/// CR 101.2 — Teferi, Time Raveler beats Leyline of Anticipation.
#[test]
fn cr_101_2_teferi_beats_a_flash_grant() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::teferi_time_raveler());
    g.add_card_to_battlefield(0, catalog::leyline_of_anticipation());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    fund(&mut g, 0);
    g.active_player_idx = 1;
    assert!(!act(&mut g, 0, plain(bolt, Some(Target::Player(1)))));
    g.active_player_idx = 0;
    assert!(act(&mut g, 0, plain(bolt, Some(Target::Player(1)))));
}

/// CR 701.23 / 101.2 — a fetch land under Ashiok, Dream Render: its controller
/// can't search, and the land is still gone.
#[test]
fn cr_701_23_a_search_that_cant_happen() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::ashiok_dream_render());
    let fetch = g.add_card_to_battlefield(0, catalog::evolving_wilds());
    assert!(go(&mut g, 0, ability(fetch, 0, None)));
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0).count(), 0);
}

/// CR 707.2 / 400.7 — Clone is Serra Angel in play and Clone in the graveyard.
#[test]
fn cr_707_2_a_clone_off_the_battlefield() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::serra_angel());
    script(&mut g, vec![DecisionAnswer::Bool(true); 2]);
    let first = play(&mut g, 0, catalog::clone_card(), None);
    assert_eq!(pt(&g, first), (4, 4));
    play(&mut g, 1, catalog::wrath_of_god(), None);
    assert_eq!(named(&g, "Serra Angel"), 0);
    assert!(buried(&g, 0, first));
    let card = g.players[0].graveyard.iter().find(|c| c.id == first).unwrap();
    assert_eq!(card.definition.name, "Clone", "the copy ends off the battlefield");
}

/// CR 613.1f / 613.4 — Humility: a later anthem and a later grant both apply.
#[test]
fn cr_613_1f_humility_and_a_late_anthem() {
    let mut g = game(2);
    play(&mut g, 0, catalog::humility(), None);
    let angel = play(&mut g, 0, catalog::serra_angel(), None);
    assert_eq!(pt(&g, angel), (1, 1));
    play(&mut g, 0, catalog::glorious_anthem(), None);
    assert_eq!(pt(&g, angel), (2, 2));
    play(&mut g, 0, catalog::rancor(), perm(angel));
    assert!(has(&g, angel, &Keyword::Trample), "a grant after the strip");
    assert_eq!(pt(&g, angel), (4, 2));
}

/// CR 704.5m — an Aura whose host stops being legal falls off: Pacifism on an
/// animated land after the turn.
#[test]
fn cr_704_5m_an_aura_on_a_land_that_was_a_creature() {
    let mut g = game(2);
    let land = g.add_card_to_battlefield(0, catalog::treetop_village());
    assert!(go(&mut g, 0, ability(land, 1, None)));
    let aura = play(&mut g, 0, catalog::pacifism(), perm(land));
    assert!(on_board(&g, aura));
    step_to(&mut g, TurnStep::Upkeep);
    assert!(!on_board(&g, aura) && buried(&g, 0, aura));
}

/// CR 704.5n — Equipment on it stays in play, unattached.
#[test]
fn cr_704_5n_equipment_on_a_land_that_was_a_creature() {
    let mut g = game(2);
    let land = g.add_card_to_battlefield(0, catalog::treetop_village());
    let axe = g.add_card_to_battlefield(0, catalog::bonesplitter());
    assert!(go(&mut g, 0, ability(land, 1, None)));
    assert!(go(&mut g, 0, GameAction::Equip { equipment: axe, target: land }));
    assert_eq!(pt(&g, land), (5, 3));
    step_to(&mut g, TurnStep::Upkeep);
    assert_eq!(g.battlefield_find(axe).unwrap().attached_to, None);
}

/// CR 510.1c — a deathtouch trampler needs one damage a blocker, protection or
/// not, indestructible or not.
#[test]
fn cr_702_19c_deathtouch_trample() {
    let mut g = game(2);
    let a = g.add_card_to_battlefield(0, body("Both", 5, 5, vec![Keyword::Deathtouch, Keyword::Trample]));
    let b = g.add_card_to_battlefield(1, body("Wall", 0, 9, vec![Keyword::Indestructible]));
    attack(&mut g, &[a], 1);
    block(&mut g, &[(b, a)]);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.players[1].life, 16);
    assert!(on_board(&g, b));
}

/// CR 702.2b — any nonzero deathtouch damage kills, a fight's and a ping's.
#[test]
fn cr_702_2b_deathtouch_outside_combat() {
    let mut g = game(2);
    let snake = g.add_card_to_battlefield(0, catalog::typhoid_rats());
    let big = g.add_card_to_battlefield(1, body("Huge", 1, 9, vec![]));
    let id = g.add_card_to_hand(0, catalog::prey_upon());
    fund(&mut g, 0);
    let cast = GameAction::CastSpell {
        card_id: id,
        target: perm(snake),
        additional_targets: vec![Target::Permanent(big)],
        mode: None,
        x_value: None,
    };
    assert!(act(&mut g, 0, cast));
    drain_stack(&mut g);
    assert!(!on_board(&g, big));
}

/// CR 120.6 — damage stays marked: a creature that loses its anthem dies then.
#[test]
fn cr_120_6_damage_stays_when_an_anthem_goes() {
    let mut g = game(2);
    let anthem = g.add_card_to_battlefield(0, catalog::glorious_anthem());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    play(&mut g, 1, catalog::pyroclasm(), None);
    assert!(on_board(&g, bear));
    play(&mut g, 1, catalog::disenchant(), perm(anthem));
    assert!(!on_board(&g, bear));
}

/// CR 704.5q — +1/+1 and -1/-1 counters annihilate; the pair gone, undying
/// works again.
#[test]
fn cr_704_5q_annihilated_counters_and_undying() {
    let mut g = game(2);
    let wolf = g.add_card_to_battlefield(0, catalog::young_wolf());
    play(&mut g, 1, catalog::murder(), perm(wolf));
    assert_eq!(pt(&g, wolf), (2, 2));
    g.add_card_to_battlefield(1, body("Other", 5, 5, vec![]));
    play(&mut g, 1, catalog::black_suns_zenith(), None);
    g.battlefield_find_mut(wolf).unwrap().add_counters(CounterType::MinusOneMinusOne, 1);
    g.check_state_based_actions();
    assert_eq!(pt(&g, wolf), (1, 1));
    play(&mut g, 1, catalog::murder(), perm(wolf));
    assert!(on_board(&g, wolf));
}

/// CR 119.4 — a cost paid with life is a loss of life: Exquisite Blood gains.
#[test]
fn cr_119_4_paying_life_is_losing_life() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::exquisite_blood());
    let id = g.add_card_to_hand(1, catalog::street_wraith());
    let life = g.players[0].life;
    assert!(go(&mut g, 1, GameAction::Cycle { card_id: id, x_value: None }));
    assert_eq!(g.players[0].life - life, 2);
}

/// CR 603.10a — Blood Artist dying in a sweep sees every creature that died
/// with it.
#[test]
fn cr_603_10a_blood_artist_in_a_wrath() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::blood_artist());
    g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let life = g.players[1].life;
    play(&mut g, 1, catalog::day_of_judgment(), None);
    assert_eq!(life - g.players[1].life, 3, "itself and the two that died with it");
}

/// CR 608.2c / 701.8 — "destroy all" regenerates nobody under Wrath of God; Day
/// of Judgment allows it.
#[test]
fn cr_701_19_wrath_forbids_regeneration() {
    for wrath in [false, true] {
        let mut g = game(2);
        let skel = g.add_card_to_battlefield(0, catalog::drudge_skeletons());
        assert!(go(&mut g, 0, ability(skel, 0, None)));
        play(&mut g, 1, if wrath { catalog::wrath_of_god() } else { catalog::day_of_judgment() }, None);
        assert_eq!(on_board(&g, skel), !wrath);
    }
}

/// CR 118.12 — Smothering Tithe asks for each card drawn; a paid tax
/// makes nothing.
#[test]
fn cr_118_12_smothering_tithe_paid() {
    for paid in [false, true] {
        let mut g = game(2);
        g.add_card_to_battlefield(0, catalog::smothering_tithe());
        script(&mut g, vec![DecisionAnswer::Bool(paid); 4]);
        play(&mut g, 1, catalog::divination(), None);
        let made = g.battlefield.iter().filter(|c| c.is_token && c.controller == 0).count();
        assert_eq!(made, if paid { 0 } else { 2 });
    }
}

/// CR 614.16 — under Solemnity Hangarback Walker for two dies at once and
/// leaves nothing.
#[test]
fn cr_614_16_solemnity_kills_an_x_creature() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::solemnity());
    let id = g.add_card_to_hand(0, catalog::hangarback_walker());
    assert!(go(&mut g, 0, plain_x(id, 2)));
    assert!(!on_board(&g, id));
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), 0);
}

/// CR 702.26b — a phased-out board escapes a Wrath and comes back whole.
#[test]
fn cr_702_26b_a_phased_out_permanent_is_not_there() {
    let mut g = game(2);
    let lord = g.add_card_to_battlefield(0, catalog::glorious_anthem());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert_eq!(pt(&g, bear), (3, 3));
    play(&mut g, 0, catalog::teferis_protection(), None);
    assert!(!on_board(&g, lord) && !on_board(&g, bear));
    let wrath = g.add_card_to_hand(1, catalog::wrath_of_god());
    assert!(go(&mut g, 1, plain(wrath, None)));
    until_turn_of(&mut g, 0);
    assert_eq!(pt(&g, bear), (3, 3));
}

fn until_turn_of(g: &mut GameState, p: usize) {
    for _ in 0..400 {
        if g.active_player_idx == p && g.step == TurnStep::PreCombatMain {
            return;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    panic!("no turn");
}

/// CR 707.10 — Dualcaster Mage copies the Bolt it was cast in response to.
#[test]
fn cr_707_10_dualcaster_mage_copies_a_spell() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let id = put_on_stack(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    let mage = g.add_card_to_hand(0, catalog::dualcaster_mage());
    fund(&mut g, 0);
    assert!(act(&mut g, 0, plain(mage, None)));
    drain_stack(&mut g);
    assert!(on_board(&g, mage) && on_board(&g, bear) && buried(&g, 0, id));
    assert_eq!(g.players[1].life, 14);
}

/// CR 702.73a / 604.3 — a changeling card in a graveyard is a Goblin.
#[test]
fn cr_702_73a_a_changeling_is_every_type_everywhere() {
    let mut g = game(2);
    let id = g.add_card_to_graveyard(0, catalog::universal_automaton());
    let filter = crabomination::card::SelectionRequirement::HasCreatureType(CreatureType::Goblin);
    let card = g.players[0].graveyard.iter().find(|c| c.id == id).unwrap().clone();
    assert!(g.evaluate_requirement_on_card(&filter, &card, 0));
}

/// CR 111.7 / 700.4 — a token that dies goes to the graveyard first: Blood
/// Artist hears it, Rest in Peace keeps it from dying.
#[test]
fn cr_111_7_a_token_dies() {
    for rip in [false, true] {
        let mut g = game(2);
        g.add_card_to_battlefield(0, catalog::blood_artist());
        if rip {
            g.add_card_to_battlefield(1, catalog::rest_in_peace());
        }
        play(&mut g, 0, catalog::raise_the_alarm(), None);
        let life = g.players[1].life;
        play(&mut g, 1, catalog::zealous_persecution(), None);
        assert_eq!(life - g.players[1].life, if rip { 0 } else { 3 }, "the Artist dies with them");
    }
}

/// CR 104.3c — the draw step's card from an empty library loses the game.
#[test]
fn cr_104_3c_the_turns_draw_from_an_empty_library() {
    let mut g = game(2);
    g.players[1].library.clear();
    g.active_player_idx = 0;
    for _ in 0..200 {
        if g.is_game_over() {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    assert_eq!(g.game_over, Some(Some(0)));
}

/// CR 603.10a — Blood Artist dying first in a state-based sweep still sees the
/// others, tokens or not, in combat too.
#[test]
fn cr_603_10a_blood_artist_in_a_state_based_sweep() {
    let mut g = game(2);
    let artist = g.add_card_to_battlefield(0, catalog::blood_artist());
    let bears = [0, 0].map(|_| g.add_card_to_battlefield(0, catalog::grizzly_bears()));
    let raiders: Vec<CardId> = (0..3).map(|_| g.add_card_to_battlefield(1, body("Raider", 3, 9, vec![]))).collect();
    g.active_player_idx = 1;
    attack(&mut g, &raiders, 0);
    block(&mut g, &[(artist, raiders[0]), (bears[0], raiders[1]), (bears[1], raiders[2])]);
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!((g.players[0].life, g.players[1].life), (23, 17));
}

/// CR 508.1d / 506.2 — a goaded creature with only its goader to attack attacks
/// them.
#[test]
fn cr_701_15b_a_goaded_creature_in_a_duel() {
    let mut g = game(2);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.clear_sickness(bear);
    play(&mut g, 0, catalog::disrupt_decorum(), None);
    until_turn_of(&mut g, 1);
    step_to(&mut g, TurnStep::DeclareAttackers);
    g.priority.player_with_priority = 1;
    assert!(g.perform_action(GameAction::DeclareAttackers(vec![])).is_err(), "it must attack");
}

/// CR 702.18 / 115.4 — an Aura spell needs a legal target, an Aura put onto the
/// battlefield doesn't target.
#[test]
fn cr_303_4a_an_aura_spell_targets() {
    let mut g = game(2);
    let hex = g.add_card_to_battlefield(1, body("Shrouded", 2, 2, vec![Keyword::Shroud]));
    let id = g.add_card_to_hand(0, catalog::pacifism());
    assert!(!go(&mut g, 0, plain(id, perm(hex))));
}

/// CR 305.9 / 305.1 — a land put onto the battlefield is no land play.
#[test]
fn cr_305_4_a_fetched_land_is_no_play() {
    let mut g = game(2);
    let fetch = g.add_card_to_battlefield(0, catalog::evolving_wilds());
    g.add_card_to_library(0, catalog::forest());
    assert!(go(&mut g, 0, ability(fetch, 0, None)));
    let land = g.add_card_to_hand(0, catalog::forest());
    assert!(go(&mut g, 0, GameAction::PlayLand(land)));
    let next = g.add_card_to_hand(0, catalog::forest());
    assert!(!go(&mut g, 0, GameAction::PlayLand(next)));
}

/// CR 202.3 / 707.2 — a token copy has the original's mana value.
#[test]
fn cr_202_3_a_copied_tokens_mana_value() {
    let mut g = game(2);
    let angel = g.add_card_to_battlefield(0, catalog::serra_angel());
    play(&mut g, 0, catalog::cackling_counterpart(), perm(angel));
    let copy = g.battlefield.iter().find(|c| c.is_token).unwrap().id;
    assert_eq!(mv(&g, copy), 5);
}

/// CR 613.4d — two switches cancel.
#[test]
fn cr_613_4d_two_switches() {
    let mut g = game(2);
    let id = g.add_card_to_battlefield(0, body("Odd", 1, 4, vec![]));
    for want in [(4, 1), (1, 4)] {
        play(&mut g, 0, catalog::twisted_image(), perm(id));
        assert_eq!(pt(&g, id), want);
    }
}

/// CR 205.1b / 613.1d — March of the Machines: an artifact with mana value zero
/// dies, an Equipment comes off.
#[test]
fn cr_704_5f_march_of_the_machines() {
    let mut g = game(2);
    let rock = g.add_card_to_battlefield(0, catalog::mox_opal());
    let axe = g.add_card_to_battlefield(0, catalog::bonesplitter());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    assert!(go(&mut g, 0, GameAction::Equip { equipment: axe, target: bear }));
    play(&mut g, 1, catalog::march_of_the_machines(), None);
    assert!(!on_board(&g, rock));
    assert_eq!((pt(&g, axe), pt(&g, bear)), ((1, 1), (2, 2)));
    assert!(g.computed_permanent(axe).unwrap().card_types().contains(&CardType::Creature));
}

/// CR 106.4 — mana empties between steps, except under Upwelling.
#[test]
fn cr_106_4_mana_empties_between_steps() {
    for kept in [false, true] {
        let mut g = game(2);
        if kept {
            g.add_card_to_battlefield(0, catalog::upwelling());
        }
        pool(&mut g, 0, 0, 0);
        g.players[0].mana_pool.add(Color::Green, 3);
        step_to(&mut g, TurnStep::DeclareAttackers);
        assert_eq!(g.players[0].mana_pool.total(), if kept { 3 } else { 0 });
    }
}
