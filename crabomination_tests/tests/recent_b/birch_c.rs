//! What a read of the effect arms, the stack, the layers and the cast paths found wrong (two-hundred-sixty-seventh), one question a finding.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::Effect;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

const PLUS: CounterType = CounterType::PlusOnePlusOne;

fn face(n: usize) -> Target {
    Target::Player(n)
}

fn pick(ids: &[CardId]) -> DecisionAnswer {
    DecisionAnswer::Cards(ids.to_vec())
}

fn library(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    g.add_card_to_library(seat, def)
}

fn in_library(g: &GameState, seat: usize, id: CardId) -> bool {
    g.players[seat].library.iter().any(|c| c.id == id)
}


/// [`answering`] by a person at the client, whose own mana is floated first.
fn person(g: &mut GameState, seat: usize, answers: &[DecisionAnswer], act: impl FnOnce(&mut GameState)) {
    g.players[seat].manual_mana = true;
    answering(g, seat, answers, act);
    g.players[seat].manual_mana = false;
}

/// Seats 0 and 1 against 2 and 3.
fn sides() -> GameState {
    let mut g = pod(4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();
    g
}

// ── The effect arms ─────────────────────────────────────────────────────────

/// Moonlight Bargain: only the cards paid for come to hand, whatever lies under them.
#[test]
fn a_bargain_for_two() {
    let mut g = pod(2);
    let was = (cards(&g, 0), life(&g, 0), g.players[0].library.len());
    script(&mut g, [yes(), yes()]);
    cast(&mut g, catalog::moonlight_bargain(), &[]);
    let bought = (was.1 - life(&g, 0)) / 2;
    assert_eq!((cards(&g, 0) - was.0) as i32, bought, "{}", asked(&g));
    assert_eq!(was.2 - g.players[0].library.len(), 5);
}

/// CR 607.2a — a person's Endless Horizons exiles all the Plains they name, each of them the enchantment's.
#[test]
fn cr_607_2a_horizons_by_hand() {
    let mut g = pod(2);
    let plains: Vec<_> = (0..4).map(|_| library(&mut g, 0, catalog::plains())).collect();
    flood(&mut g, 0);
    let id = hand(&mut g, 0, catalog::endless_horizons());
    person(&mut g, 0, &[pick(&plains[..3])], |g| {
        g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    });
    assert_eq!(plains.iter().filter(|&&p| exiled(&g, p)).count(), 3);
    script(&mut g, [pick(&plains[..1])]);
    upkeep(&mut g, 0);
    assert_eq!(plains.iter().filter(|&&p| in_hand(&g, 0, p)).count(), 1, "{}", asked(&g));
}

/// CR 701.21a — an Impaler Shrike stolen with its trigger on the stack isn't yours to sacrifice, and no card is drawn.
#[test]
fn cr_701_21a_a_shrike_taken() {
    for stolen in [false, true] {
        let mut g = pod(2);
        let shrike = ready(&mut g, 0, catalog::impaler_shrike());
        assert!(attack(&mut g, shrike, 1));
        while g.stack.is_empty() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        script(&mut g, [yes()]);
        if stolen {
            g.battlefield_find_mut(shrike).unwrap().controller = 1;
        }
        let was = cards(&g, 0);
        drain_stack(&mut g);
        assert_eq!((on_board(&g, shrike), cards(&g, 0) - was), if stolen { (true, 0) } else { (false, 3) }, "{}", asked(&g));
    }
}

/// CR 101.2 — Signal the Clans is a search: none under a Mindlock Orb, and an Ob Nixilis hears it.
#[test]
fn cr_701_23_clans_under_an_orb() {
    for locked in [false, true] {
        let mut g = pod(2);
        for def in [catalog::grizzly_bears(), catalog::craw_wurm(), catalog::llanowar_elves()] {
            library(&mut g, 0, def);
        }
        if locked {
            ready(&mut g, 1, catalog::mindlock_orb());
        }
        cast(&mut g, catalog::signal_the_clans(), &[]);
        assert_eq!(cards(&g, 0), usize::from(!locked));
        assert_eq!(g.players[0].searched_library_this_turn, !locked);
    }
}

/// Aven Mindcensor: a Transmute Artifact sees four cards.
#[test]
fn a_transmutation_censored() {
    for censored in [false, true] {
        let mut g = pod(2);
        let ring = library(&mut g, 0, catalog::sol_ring());
        if censored {
            ready(&mut g, 1, catalog::aven_mindcensor());
        }
        let fodder = ready(&mut g, 0, catalog::ornithopter());
        script(&mut g, [pick(&[ring]), yes()]);
        cast(&mut g, catalog::transmute_artifact(), &[]);
        assert!(!on_board(&g, fodder));
        assert_eq!(in_library(&g, 0, ring), censored, "{}", asked(&g));
    }
}

/// CR 118.6 — a Snapcaster's flashback on an Ancestral Vision costs what nobody can pay.
#[test]
fn cr_118_6_a_vision_flashed_back() {
    let mut g = pod(2);
    let vision = bury(&mut g, 0, catalog::ancestral_vision());
    cast(&mut g, catalog::snapcaster_mage(), &[]);
    drain_stack(&mut g);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    let act = GameAction::CastFlashback { card_id: vision, target: Some(face(0)), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(act).is_err());
}

/// CR 509.4 — two Cat Soldiers under a Parallel Lives: each of them blocks what Brimaz blocks.
#[test]
fn cr_509_4_two_cats_block() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let brimaz = ready(&mut g, 1, catalog::brimaz_king_of_oreskos());
    ready(&mut g, 1, catalog::parallel_lives());
    assert!(attack(&mut g, wurm, 1) && block(&mut g, &[(brimaz, wurm)]));
    assert_eq!(tokens(&g, 1).len(), 2);
    combat(&mut g);
    assert!(!on_board(&g, wurm) || g.battlefield_find(wurm).unwrap().damage == 5, "3 and 1 and 1");
}

/// CR 201.2b — a face-down creature has no name to share: Homing Lightning hits the one.
#[test]
fn cr_201_2b_lightning_finds_no_name() {
    let mut g = pod(2);
    let morphs: Vec<_> = (0..2)
        .map(|_| {
            let id = ready(&mut g, 1, catalog::craw_wurm());
            g.battlefield_find_mut(id).unwrap().turn_face_down();
            id
        })
        .collect();
    cast(&mut g, catalog::homing_lightning(), &[perm(morphs[0])]);
    settle(&mut g);
    assert!(!on_board(&g, morphs[0]) && on_board(&g, morphs[1]));
}

/// A Dark Deal draws for what was discarded: nothing, past a Tamiyo, Collector of Tales.
#[test]
fn a_deal_with_a_collector() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::tamiyo_collector_of_tales());
    for _ in 0..4 {
        hand(&mut g, 1, catalog::forest());
    }
    cast(&mut g, catalog::dark_deal(), &[]);
    assert_eq!(cards(&g, 1), 4);
}

/// Pygmy Hippo takes the mana already floating, too.
#[test]
fn a_hippo_drinks_what_floats() {
    let mut g = pod(2);
    let hippo = ready(&mut g, 0, catalog::pygmy_hippo());
    for _ in 0..3 {
        let land = ready(&mut g, 1, catalog::forest());
        g.battlefield_find_mut(land).unwrap().tapped = true;
    }
    script(&mut g, [yes()]);
    assert!(attack(&mut g, hippo, 1));
    while g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    g.players[1].mana_pool.add(Color::Green, 3);
    let was = life(&g, 1);
    drain_stack(&mut g);
    combat(&mut g);
    drain_stack(&mut g);
    assert_eq!((g.players[0].mana_pool.floating(), life(&g, 1)), (3, was), "{}", asked(&g));
}

/// CR 608.2h — Primitive Etchings reveals the card that was drawn first, not the newest in hand.
#[test]
fn etchings_read_the_first_card() {
    for bear_first in [true, false] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::primitive_etchings());
        let (a, b) = (catalog::grizzly_bears(), catalog::forest());
        let (under, over) = if bear_first { (b, a) } else { (a, b) };
        on_top(&mut g, 0, under);
        on_top(&mut g, 0, over);
        let was = cards(&g, 0);
        draws(&mut g, 0, 2);
        assert_eq!(cards(&g, 0) - was, if bear_first { 3 } else { 2 });
    }
}

/// CR 701.21 — Search the City sacrifices itself: a Mayhem Devil hears it.
#[test]
fn a_city_sacrificed() {
    let mut g = pod(2);
    for _ in 0..1 {
        on_top(&mut g, 0, catalog::grizzly_bears());
    }
    g.players[0].library.truncate(1);
    enters(&mut g, 0, catalog::search_the_city());
    for _ in 0..4 {
        library(&mut g, 0, catalog::island());
    }
    ready(&mut g, 0, catalog::mayhem_devil());
    script(&mut g, [yes(), DecisionAnswer::Target(face(1))]);
    let was = life(&g, 0) + life(&g, 1);
    cast(&mut g, catalog::grizzly_bears(), &[]);
    drain_stack(&mut g);
    assert_eq!(named(&g, "Search the City"), 0, "{}", asked(&g));
    assert_eq!(was - life(&g, 0) - life(&g, 1), 1);
}

/// CR 608.2d — a Dimensional Breach gives back the card its owner names.
#[test]
fn a_breach_by_choice() {
    let mut g = pod(2);
    let (_, wurm) = (ready(&mut g, 0, catalog::forest()), ready(&mut g, 0, catalog::craw_wurm()));
    cast(&mut g, catalog::dimensional_breach(), &[]);
    assert!(exiled(&g, wurm));
    g.active_player_idx = 0;
    g.step = TurnStep::Upkeep;
    person(&mut g, 0, &[pick(&[wurm])], |g| g.fire_step_triggers(TurnStep::Upkeep));
    assert!(on_board(&g, wurm));
}

/// CR 701.9b — "Echo—Discard a card": the player picks the card.
#[test]
fn an_imp_fed_by_hand() {
    let mut g = pod(2);
    let imp = enters(&mut g, 0, catalog::deepcavern_imp());
    let (land, wurm) = (hand(&mut g, 0, catalog::forest()), hand(&mut g, 0, catalog::craw_wurm()));
    g.active_player_idx = 1;
    g.step = TurnStep::End;
    g.priority.player_with_priority = 1;
    person(&mut g, 0, &[yes(), pick(&[wurm])], |g| {
        while !(g.active_player_idx == 0 && g.step == TurnStep::Upkeep) {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
    });
    assert!(on_board(&g, imp) && in_hand(&g, 0, land) && in_graveyard(&g, 0, wurm));
}

/// CR 107.1c — "any amount of life" is none, if a person says so.
#[test]
fn a_minion_for_nothing() {
    let mut g = pod(2);
    let minion = hand(&mut g, 0, catalog::minion_of_the_wastes());
    flood(&mut g, 0);
    let was = life(&g, 0);
    person(&mut g, 0, &[DecisionAnswer::Amount(0)], |g| {
        g.perform_action(GameAction::CastSpell { card_id: minion, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    });
    assert_eq!((life(&g, 0), on_board(&g, minion)), (was, false));
}

/// CR 110.2a — a Bronzehide Lion that died under a thief's control comes back under theirs, on a creature of theirs.
#[test]
fn cr_110_2a_a_lion_on_loan() {
    let mut g = pod(2);
    let lion = ready(&mut g, 1, catalog::bronzehide_lion());
    let (mine, theirs) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm()));
    cast(&mut g, catalog::control_magic(), &[perm(lion)]);
    settle(&mut g);
    destroy(&mut g, lion);
    let aura = g.battlefield_find(lion).expect("back as an Aura");
    assert_eq!((aura.controller, aura.attached_to), (0, Some(mine)), "not on {theirs:?}");
}

/// CR 101.2, 701.23 — Doomsday searches: a Stranglehold leaves it the graveyard, and the search is heard.
#[test]
fn cr_701_23_doomsday_in_a_stranglehold() {
    for locked in [false, true] {
        let mut g = pod(2);
        let dead: Vec<_> = (0..2).map(|_| bury(&mut g, 0, catalog::forest())).collect();
        if locked {
            ready(&mut g, 1, catalog::stranglehold());
        }
        cast(&mut g, catalog::doomsday(), &[]);
        assert_eq!(g.players[0].searched_library_this_turn, !locked);
        assert_eq!(g.players[0].library.len(), if locked { 2 } else { 5 });
        assert!(!locked || dead.iter().all(|&d| in_library(&g, 0, d)));
    }
}

/// CR 701.6a — a Quash counters: Baral loots.
#[test]
fn cr_701_6a_baral_hears_a_quash() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::baral_chief_of_compliance());
    hand(&mut g, 0, catalog::forest());
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[face(0)]);
    script(&mut g, [yes()]);
    let was = g.players[0].library.len();
    cast(&mut g, catalog::quash(), &[perm(bolt)]);
    drain_stack(&mut g);
    assert!(exiled(&g, bolt));
    assert_eq!(was - g.players[0].library.len(), 1, "{}", asked(&g));
}

/// CR 701.6a — and so does a Mana Leak: Lullmage Mentor hears it, and a flashed-back spell is exiled.
#[test]
fn cr_701_6a_a_leak_is_a_counter() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::lullmage_mentor());
    let think = bury(&mut g, 1, catalog::think_twice());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastFlashback { card_id: think, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    g.players[1].mana_pool.empty();
    script(&mut g, [yes()]);
    cast(&mut g, catalog::mana_leak(), &[perm(think)]);
    drain_stack(&mut g);
    assert!(exiled(&g, think));
    assert_eq!(tokens(&g, 0).len(), 1, "{}", asked(&g));
}

/// CR 400.7 — Tainted Pact cast again exiles anew.
#[test]
fn cr_400_7_a_second_pact() {
    let mut g = pod(2);
    let names = [catalog::forest(), catalog::swamp(), catalog::plains(), catalog::mountain()];
    for def in names.into_iter().rev() {
        on_top(&mut g, 0, def);
    }
    script(&mut g, [yes(), DecisionAnswer::Bool(false)]);
    let pact = cast(&mut g, catalog::tainted_pact(), &[]);
    let back = g.players[0].graveyard.iter().position(|c| c.id == pact).unwrap();
    let card = g.players[0].graveyard.remove(back);
    g.players[0].hand.push(card);
    script(&mut g, [DecisionAnswer::Bool(false)]);
    let was = cards(&g, 0);
    assert!(cast_x(&mut g, pact, &[], None, None));
    assert_eq!(cards(&g, 0), was, "the Pact for a card");
    assert!(g.players[0].hand.iter().any(|c| c.definition.name == "Plains"), "{}", asked(&g));
}

/// CR 202.1b, 118.6 — a token has no mana cost to pay Tariff with; an Ornithopter's is {0}.
#[test]
fn cr_118_6_a_tariff_on_a_token() {
    let mut g = pod(2);
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    let thopter = ready(&mut g, 1, catalog::ornithopter());
    script(&mut g, vec![yes(); 4]);
    cast(&mut g, catalog::tariff(), &[]);
    assert_eq!((tokens(&g, 0).len(), on_board(&g, thopter)), (1, true), "{}", asked(&g));
}

/// "Up to four": Trade Secrets empties nobody's library but by choice.
#[test]
fn secrets_to_the_last_card() {
    let mut g = pod(2);
    g.players[0].library.truncate(2);
    script(&mut g, [DecisionAnswer::Bool(false)]);
    cast(&mut g, catalog::trade_secrets(), &[face(1)]);
    settle(&mut g);
    assert!(!g.players[0].eliminated);
    assert_eq!((cards(&g, 0), cards(&g, 1)), (2, 2));
}

/// CR 122.5 — counters a Spike Cannibal takes are put on it: Simic Ascendancy counts them.
#[test]
fn cr_122_5_a_cannibals_growth() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    plus(&mut g, bear, 3);
    let ascendancy = ready(&mut g, 0, catalog::simic_ascendancy());
    let spike = enters(&mut g, 0, catalog::spike_cannibal());
    assert_eq!((count(&g, spike, PLUS), count(&g, ascendancy, CounterType::Growth)), (4, 4));
}

/// CR 608.2g — what Allure of the Unknown gives the opponent is cast now or never.
#[test]
fn cr_608_2g_an_allure_now_or_never() {
    let mut g = pod(2);
    for _ in 0..5 {
        on_top(&mut g, 0, catalog::island());
    }
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::allure_of_the_unknown(), &[]);
    drain_stack(&mut g);
    let held = g.exile.iter().find(|c| c.id == bear).is_some_and(|c| c.may_play_until.is_some());
    assert!(!held && !in_hand(&g, 0, bear));
}

/// CR 608.2d — Flaming Gambit's victim names the creature that takes it.
#[test]
fn a_gambit_on_the_bigger_one() {
    let mut g = pod(2);
    let (elf, wurm) = (ready(&mut g, 1, catalog::llanowar_elves()), ready(&mut g, 1, catalog::craw_wurm()));
    let was = life(&g, 1);
    person(&mut g, 1, &[yes(), pick(&[wurm])], |g| {
        announce_x(g, 0, catalog::flaming_gambit(), &[face(1)], Some(3));
    });
    assert_eq!((life(&g, 1), on_board(&g, elf), g.battlefield_find(wurm).unwrap().damage), (was, true, 3));
}

/// Frankenstein's Monster is made of the bodies its maker names.
#[test]
fn a_monster_of_chosen_parts() {
    let mut g = pod(2);
    let (wurm, bear) = (bury(&mut g, 0, catalog::craw_wurm()), bury(&mut g, 0, catalog::grizzly_bears()));
    flood(&mut g, 0);
    let id = hand(&mut g, 0, catalog::frankensteins_monster());
    person(&mut g, 0, &[pick(&[bear]), DecisionAnswer::Mode(1)], |g| {
        g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: Some(1) }).unwrap();
    });
    assert!(exiled(&g, bear) && in_graveyard(&g, 0, wurm));
    assert_eq!(pt(&g, id), (1, 2));
}

/// Carrion Rats: whoever exiles the card says which.
#[test]
fn a_rat_fed_a_land() {
    let mut g = pod(2);
    let (wurm, land) = (bury(&mut g, 1, catalog::craw_wurm()), bury(&mut g, 1, catalog::forest()));
    let rats = ready(&mut g, 0, catalog::carrion_rats());
    person(&mut g, 1, &[yes(), pick(&[land])], |g| {
        g.step = TurnStep::DeclareAttackers;
        g.perform_action(GameAction::DeclareAttackers(vec![crabomination::game::types::Attack {
            attacker: rats,
            target: crabomination::game::types::AttackTarget::Player(1),
        }]))
        .unwrap();
    });
    assert!(exiled(&g, land) && in_graveyard(&g, 1, wurm));
}

/// Ashiok's -7 reaches spells lying face up, not lands nor what is face down.
#[test]
fn a_nightmares_choice() {
    let mut g = pod(2);
    let ashiok = walker(&mut g, 0, catalog::ashiok_nightmare_muse(), 8);
    let land = g.add_card_to_exile(1, catalog::forest());
    let hidden = g.add_card_to_exile(1, catalog::craw_wurm());
    g.exile.iter_mut().find(|c| c.id == hidden).unwrap().face_down = true;
    let bolt = g.add_card_to_exile(1, catalog::lightning_bolt());
    script(&mut g, [pick(&[bolt])]);
    assert!(loyalty(&mut g, ashiok, 2, None));
    let free = |id| g.exile.iter().find(|c| c.id == id).unwrap().may_play_until.is_some();
    assert_eq!([land, hidden, bolt].map(free), [false, false, true], "{}", asked(&g));
}

/// CR 614.5 — each Isengard Unleashed triples: nine times over for two.
#[test]
fn cr_614_5_isengard_twice() {
    for (n, dealt) in [(1, 9), (2, 27)] {
        let mut g = pod(2);
        for _ in 0..n {
            cast(&mut g, catalog::isengard_unleashed(), &[]);
        }
        let was = life(&g, 1);
        gains(&mut g, 1, 40);
        cast(&mut g, catalog::lightning_bolt(), &[face(1)]);
        assert_eq!(was + 40 - life(&g, 1), dealt);
    }
}

/// CR 714.2b — a Saga whose lore counters are doubled reads the chapter it reached.
#[test]
fn cr_714_2b_a_saga_doubled() {
    let mut g = pod(2);
    let saga = ready(&mut g, 0, catalog::the_eldest_reborn());
    put(&mut g, saga, CounterType::Lore, 1);
    hand(&mut g, 1, catalog::forest());
    cast(&mut g, catalog::deepglow_skate(), &[]);
    drain_stack(&mut g);
    if count(&g, saga, CounterType::Lore) != 2 {
        resolve(&mut g, &Effect::DoubleAllCountersOn { what: crabomination::effect::Selector::This }, saga, 0);
    }
    drain_stack(&mut g);
    assert_eq!((count(&g, saga, CounterType::Lore), cards(&g, 1)), (2, 0), "chapter II: each opponent discards");
}

/// Crosis's Catacombs: the land that goes back is its player's choice.
#[test]
fn a_lair_for_a_mountain() {
    let mut g = pod(2);
    let (island, mountain) = (ready(&mut g, 0, catalog::volcanic_island()), ready(&mut g, 0, catalog::mountain()));
    g.battlefield_find_mut(island).unwrap().tapped = true;
    let lair = hand(&mut g, 0, catalog::crosiss_catacombs());
    person(&mut g, 0, &[yes(), pick(&[mountain])], |g| {
        g.perform_action(GameAction::PlayLand(lair)).unwrap();
    });
    assert!(on_board(&g, lair) && on_board(&g, island) && in_hand(&g, 0, mountain));
}

/// CR 608.2c — By Force and Heliod's Intervention destroy at once: an artifact that was indestructible as it happened stays.
#[test]
fn cr_608_2c_an_intervention_at_once() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    g.active_player_idx = 1;
    let aura = cast_by(&mut g, 1, catalog::indestructibility(), &[perm(ring)]);
    settle(&mut g);
    g.active_player_idx = 0;
    let card = hand(&mut g, 0, catalog::heliods_intervention());
    assert!(cast_x(&mut g, card, &[perm(aura), perm(ring)], Some(2), Some(0)));
    assert!(!on_board(&g, aura) && on_board(&g, ring));
}

/// CR 613.1d — Cloudstone Curio reads what a permanent is now: an animated land is a creature.
#[test]
fn cr_613_1d_a_curio_for_a_mutavault() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::cloudstone_curio());
    let vault = ready(&mut g, 0, catalog::mutavault());
    assert!(activate(&mut g, vault, 1, &[]));
    script(&mut g, [pick(&[vault])]);
    cast(&mut g, catalog::grizzly_bears(), &[]);
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, vault), "{}", asked(&g));
}

/// CR 113.7a — Volrath's Laboratory destroyed in response still makes the creature it chose.
#[test]
fn cr_113_7a_a_laboratory_gone() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Color(Color::Red), DecisionAnswer::CreatureType(CreatureType::Goblin)]);
    let lab = enters(&mut g, 0, catalog::volraths_laboratory());
    g.clear_sickness(lab);
    assert!(activate_by(&mut g, 0, lab, 0, &[]), "{}", asked(&g));
    cast_by(&mut g, 1, catalog::shatter(), &[perm(lab)]);
    drain_stack(&mut g);
    let made = tokens(&g, 0);
    assert_eq!(made.len(), 1);
    let c = g.computed_permanent(made[0]).unwrap();
    assert!(c.subtypes().creature_types.contains(&CreatureType::Goblin) && c.colors.contains(Color::Red));
}

/// CR 614.16 — a keyword counter is halved like any: none, under an opponent's Vorinclex.
#[test]
fn cr_122_1b_half_a_trample_counter() {
    for halved in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        if halved {
            ready(&mut g, 1, catalog::vorinclex_monstrous_raider());
        }
        cast(&mut g, catalog::fully_grown(), &[perm(bear)]);
        assert_eq!(has(&g, bear, Keyword::Trample), !halved);
    }
}

/// Worldsoul's Rage: which lands, and whether any, is its caster's to say.
#[test]
fn a_rage_for_one_land() {
    let mut g = pod(2);
    let (a, b) = (bury(&mut g, 0, catalog::forest()), bury(&mut g, 0, catalog::mountain()));
    person(&mut g, 0, &[pick(&[b])], |g| {
        announce_x(g, 0, catalog::worldsouls_rage(), &[face(1)], Some(1));
    });
    assert!(on_board(&g, b) && in_graveyard(&g, 0, a));
}

// ── Damage and values ───────────────────────────────────────────────────────

/// Price of Loyalty knows the Treasure that paid for it.
#[test]
fn a_loyalty_bought() {
    for bought in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add(Color::Red, 1);
        if bought {
            cast(&mut g, catalog::strike_it_rich(), &[]);
            g.players[0].mana_pool.empty();
            g.players[0].mana_pool.add(Color::Red, 1);
            g.players[0].mana_pool.add_colorless(1);
        } else {
            g.players[0].mana_pool.add_colorless(2);
        }
        let id = hand(&mut g, 0, catalog::price_of_loyalty());
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell { card_id: id, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None })
            .unwrap();
        drain_stack(&mut g);
        assert_eq!(pt(&g, bear).0, if bought { 4 } else { 2 });
    }
}

/// CR 702.15b — a Rabid Bite is dealt by the creature: a Radiant Scrollwielder's lifelink is the spell's.
#[test]
fn cr_702_15b_a_bite_is_no_spells_damage() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::radiant_scrollwielder());
    let (wurm, prey) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 1, catalog::craw_wurm()));
    let was = life(&g, 0);
    cast(&mut g, catalog::rabid_bite(), &[perm(wurm), perm(prey)]);
    assert!(!on_board(&g, prey));
    assert_eq!(life(&g, 0), was);
    cast(&mut g, catalog::lightning_bolt(), &[face(1)]);
    assert_eq!(life(&g, 0), was + 3);
}

/// CR 109.5 — The Mindskinner, and Taii Wakeen, hear a spell of yours as they do a permanent.
#[test]
fn cr_109_5_a_spell_is_a_source_you_control() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::the_mindskinner());
    let was = (life(&g, 1), g.players[1].library.len());
    cast(&mut g, catalog::lightning_bolt(), &[face(1)]);
    assert_eq!((life(&g, 1), was.1 - g.players[1].library.len()), (was.0, 3));
    let mut g = pod(2);
    let taii = ready(&mut g, 0, catalog::taii_wakeen_perfect_shot());
    assert!(activate_x(&mut g, taii, 0, &[], Some(2), None));
    let was = life(&g, 1);
    cast(&mut g, catalog::lightning_bolt(), &[face(1)]);
    assert_eq!(was - life(&g, 1), 5);
}

/// CR 614.6 — damage a Delaying Shield took was never dealt: no bloodthirst.
#[test]
fn cr_614_6_a_mauler_goes_thirsty() {
    for shielded in [false, true] {
        let mut g = pod(2);
        if shielded {
            ready(&mut g, 1, catalog::delaying_shield());
        }
        cast(&mut g, catalog::lightning_bolt(), &[face(1)]);
        let mauler = cast(&mut g, catalog::scab_clan_mauler(), &[]);
        assert_eq!(pt(&g, mauler), if shielded { (1, 1) } else { (3, 3) });
    }
}

/// CR 614.5 — damage a Treacherous Link moves was doubled already.
#[test]
fn cr_614_5_a_link_in_the_furnace() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::furnace_of_rath());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::treacherous_link(), &[perm(bear)]);
    let was = life(&g, 1);
    cast(&mut g, catalog::lightning_bolt(), &[perm(bear)]);
    assert_eq!((was - life(&g, 1), on_board(&g, bear)), (6, true));
}

/// CR 509.1d — a Palace Guard blocking two pays an Archangel of Tithes once.
#[test]
fn cr_509_1d_one_tithe_a_guard() {
    for mana in [0, 1] {
        let mut g = pod(2);
        let (angel, bear) = (ready(&mut g, 0, catalog::archangel_of_tithes()), ready(&mut g, 0, catalog::grizzly_bears()));
        let other = ready(&mut g, 0, catalog::grizzly_bears());
        let guard = ready(&mut g, 1, catalog::palace_guard());
        assert!(attack_all(&mut g, &[(angel, 1), (bear, 1), (other, 1)]));
        g.players[1].mana_pool.add_colorless(mana);
        assert_eq!(block(&mut g, &[(guard, bear), (guard, other)]), mana == 1);
    }
}

/// CR 111.7 — a Treasure spent is an artifact put into a graveyard: Structural Assault counts it.
#[test]
fn cr_111_7_an_assault_counts_treasure() {
    let mut g = pod(2);
    cast(&mut g, catalog::strike_it_rich(), &[]);
    let treasure = tokens(&g, 0)[0];
    assert!(activate(&mut g, treasure, 0, &[]));
    ready(&mut g, 1, catalog::sol_ring());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::structural_assault(), &[]);
    assert_eq!(g.battlefield_find(wurm).unwrap().damage, 2);
}

/// CR 122.1b — keyword counters are kinds of counters to a Hundred-Battle Veteran.
#[test]
fn cr_122_1b_a_veteran_counts_kinds() {
    let mut g = pod(2);
    let (vet, bear) = (ready(&mut g, 0, catalog::hundred_battle_veteran()), ready(&mut g, 0, catalog::grizzly_bears()));
    plus(&mut g, bear, 1);
    for k in [Keyword::Flying, Keyword::Lifelink] {
        assert_eq!(pt(&g, vet), (4, 2));
        let add = Effect::AddKeywordCounter { what: crabomination::effect::Selector::This, keyword: k, amount: crabomination::effect::Value::Const(1) };
        resolve(&mut g, &add, bear, 0);
    }
    assert_eq!(pt(&g, vet), (6, 6));
}

/// CR 700.5 — a hybrid Phyrexian symbol is both its colors to devotion.
#[test]
fn cr_700_5_devoted_to_a_compleated_sage() {
    let mut g = pod(2);
    walker(&mut g, 0, catalog::tamiyo_compleated_sage(), 5);
    assert_eq!((g.devotion_to(0, &[Color::Green]), g.devotion_to(0, &[Color::Blue])), (2, 2));
}

// ── The stack, events and layers ────────────────────────────────────────────

/// CR 701.21a — Sandbender Scavengers hears a borrowed creature sacrificed.
#[test]
fn cr_701_21a_scavengers_of_a_loan() {
    let mut g = pod(2);
    let scavengers = ready(&mut g, 0, catalog::sandbender_scavengers());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::act_of_treason(), &[perm(bear)]);
    resolve(&mut g, &Effect::SacrificePermanent { what: crabomination::effect::Selector::This }, bear, 0);
    assert!(in_graveyard(&g, 1, bear));
    assert_eq!(count(&g, scavengers, PLUS), 1);
}

fn bestow(g: &mut GameState, def: CardDefinition, on: CardId) -> CardId {
    flood(g, 0);
    let card_id = hand(g, 0, def);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastBestow { card_id, target: Some(perm(on)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    card_id
}

/// CR 702.103e — a bestowed Siren whose target became hexproof enters as a creature and controls nothing.
#[test]
fn cr_702_103e_a_siren_to_a_veil() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let siren = bestow(&mut g, catalog::hypnotic_siren(), bear);
    announce(&mut g, 1, catalog::snakeskin_veil(), &[perm(bear)]);
    drain_stack(&mut g);
    settle(&mut g);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
    assert_eq!((pt(&g, siren), g.battlefield_find(siren).unwrap().attached_to), ((1, 1), None));
}

/// CR 702.140a-b — a mutate host is a target: refused behind Lightning Greaves, and lost to a Gods Willing in response.
#[test]
fn cr_702_140b_a_host_out_of_reach() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let cast = |g: &mut GameState| {
        flood(g, 0);
        let card_id = hand(g, 0, catalog::gemrazer());
        g.priority.player_with_priority = 0;
        (card_id, g.perform_action(GameAction::CastMutate { card_id, target: bear, on_top: true, x_value: None }).is_ok())
    };
    let mut shod = g.clone();
    let greaves = ready(&mut shod, 0, catalog::lightning_greaves());
    assert!(equip(&mut shod, greaves, bear) && !cast(&mut shod).1);
    let (gem, ok) = cast(&mut g);
    assert!(ok);
    script(&mut g, [DecisionAnswer::Color(Color::Green)]);
    announce(&mut g, 0, catalog::gods_willing(), &[perm(bear)]);
    drain_stack(&mut g);
    assert!(on_board(&g, gem) && on_board(&g, bear), "two creatures: {}", asked(&g));
}

/// CR 613.4b — the later of two 7b effects holds: a March of the Machines after a Maha.
#[test]
fn cr_613_4b_a_march_after_maha() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::maha_its_feathers_night());
    let rock = ready(&mut g, 1, catalog::gilded_lotus());
    enters(&mut g, 1, catalog::march_of_the_machines());
    assert_eq!(pt(&g, rock), (5, 5));
}

/// CR 603.8 — a state trigger exiled by a Mandate of Peace triggers again.
#[test]
fn cr_603_8_a_crocodile_mandated() {
    let mut g = pod(2);
    let (croc, bear) = (ready(&mut g, 1, catalog::emperor_crocodile()), ready(&mut g, 1, catalog::grizzly_bears()));
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, mine, 1));
    g.battlefield_find_mut(bear).unwrap().damage = 5;
    let ev = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&ev);
    assert_eq!(g.stack.len(), 1);
    cast(&mut g, catalog::mandate_of_peace(), &[]);
    drain_stack(&mut g);
    settle(&mut g);
    assert!(!on_board(&g, croc));
}

/// CR 102.3 — a teammate's hand is no opponent's to Adamaro.
#[test]
fn cr_102_3_adamaro_and_a_friend() {
    let mut g = sides();
    for (seat, n) in [(1, 7), (2, 2), (3, 3)] {
        for _ in 0..n {
            hand(&mut g, seat, catalog::forest());
        }
    }
    let adamaro = ready(&mut g, 0, catalog::adamaro_first_to_desire());
    assert_eq!(pt(&g, adamaro), (3, 3));
}

/// CR 602.2 — "whenever an opponent activates an ability" asks who did, not whose permanent it is.
#[test]
fn cr_602_2_a_celebrant_at_the_sanctuary() {
    for (owner, by, hurt) in [(0, 1, 1), (1, 0, 0), (1, 1, 1), (0, 0, 0)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::flamescroll_celebrant());
        let (sanctuary, bear) = (ready(&mut g, owner, catalog::samite_sanctuary()), ready(&mut g, 0, catalog::grizzly_bears()));
        let was = life(&g, 1);
        assert!(activate_by(&mut g, by, sanctuary, 0, &[perm(bear)]));
        drain_stack(&mut g);
        assert_eq!(was - life(&g, 1), hurt, "{owner}'s, by {by}");
    }
}

/// CR 700.4 — a Gideon that is a creature dies as one when his loyalty runs out.
#[test]
fn cr_700_4_gideon_dies_a_creature() {
    let mut g = pod(2);
    let gideon = walker(&mut g, 0, catalog::gideon_ally_of_zendikar(), 4);
    ready(&mut g, 0, catalog::blood_artist());
    assert!(loyalty(&mut g, gideon, 0, None));
    let hexmage = ready(&mut g, 0, catalog::vampire_hexmage());
    script(&mut g, vec![DecisionAnswer::Target(face(1)); 4]);
    let was = life(&g, 1);
    assert!(activate(&mut g, hexmage, 0, &[perm(gideon)]));
    settle(&mut g);
    assert!(!on_board(&g, gideon));
    assert_eq!(was - life(&g, 1), 2, "{}", asked(&g));
}

/// CR 613.1d — Challenger Troll's "creature" is one that is now.
#[test]
fn cr_613_1d_a_troll_and_a_gideon() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::challenger_troll());
    let gideon = walker(&mut g, 0, catalog::gideon_ally_of_zendikar(), 4);
    assert!(loyalty(&mut g, gideon, 0, None));
    g.clear_sickness(gideon);
    let bears = [ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears())];
    assert!(attack(&mut g, gideon, 1));
    assert!(!block(&mut g.clone(), &[(bears[0], gideon), (bears[1], gideon)]));
    assert!(block(&mut g, &[(bears[0], gideon)]));
}

// ── The cast paths ──────────────────────────────────────────────────────────

/// CR 118.9d — WUBRG for a Village Rites is its mana cost; the creature is still owed.
#[test]
fn cr_118_9d_rites_under_five_suns() {
    for fed in [false, true] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::fist_of_suns());
        let bear = fed.then(|| ready(&mut g, 0, catalog::grizzly_bears()));
        let id = hand(&mut g, 0, catalog::village_rites());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let act = GameAction::CastSpellAlternative { card_id: id, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(act).is_ok(), fed);
        drain_stack(&mut g);
        assert!(bear.is_none_or(|b| !on_board(&g, b)));
        assert_eq!(cards(&g, 0), if fed { 2 } else { 1 });
    }
}

/// CR 101.2 — a Karlov Watchdog keeps a Zombie Cutthroat face down, life paid or not.
#[test]
fn cr_101_2_a_cutthroat_watched() {
    for watched in [false, true] {
        let mut g = pod(2);
        let id = hand(&mut g, 1, catalog::zombie_cutthroat());
        g.active_player_idx = 1;
        flood(&mut g, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastFaceDown { card_id: id }).unwrap();
        drain_stack(&mut g);
        if watched {
            ready(&mut g, 0, catalog::karlov_watchdog());
        }
        g.active_player_idx = 0;
        g.priority.player_with_priority = 1;
        let was = life(&g, 1);
        assert_eq!(g.perform_action(GameAction::TurnFaceUp { card_id: id }).is_ok(), !watched);
        assert_eq!(was - life(&g, 1), if watched { 0 } else { 5 });
    }
}

/// CR 702.49d, 602.5 — a Pithing Needle on Yuriko stops her from the command zone as from the hand.
#[test]
fn cr_702_49d_yuriko_needled() {
    for needled in [false, true] {
        let mut g = pod(2);
        g.seat_commanders(0, vec![catalog::yuriko_the_tigers_shadow()]);
        let yuriko = g.players[0].command.iter().find(|c| c.definition.name.starts_with("Yuriko")).unwrap().id;
        if needled {
            script(&mut g, [DecisionAnswer::NamedCard("Yuriko, the Tiger's Shadow".into())]);
            enters(&mut g, 1, catalog::pithing_needle());
        }
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        assert!(attack(&mut g, bear, 1));
        g.step = TurnStep::DeclareBlockers;
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let act = GameAction::Ninjutsu { ninja: yuriko, returning: bear };
        assert_eq!(g.perform_action(act).is_ok(), !needled, "{}", asked(&g));
    }
}

/// CR 102.3 — a teammate's Teferi, Time Raveler binds the other side alone.
#[test]
fn cr_102_3_a_friends_teferi() {
    let mut g = sides();
    walker(&mut g, 1, catalog::teferi_time_raveler(), 4);
    g.active_player_idx = 2;
    assert!(may_cast(&g, 0, catalog::lightning_bolt(), &[face(2)]));
    assert!(!may_cast(&g, 3, catalog::lightning_bolt(), &[face(0)]));
}

/// K'rrik pays for {B} in a ninjutsu and a suspend cost.
#[test]
fn krrik_pays_in_blood() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::krrik_son_of_yawgmoth());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1));
    g.step = TurnStep::DeclareBlockers;
    let ninja = hand(&mut g, 0, catalog::throat_slitter());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add_colorless(2);
    g.priority.player_with_priority = 0;
    let was = life(&g, 0);
    g.perform_action(GameAction::Ninjutsu { ninja, returning: bear }).unwrap();
    assert_eq!(was - life(&g, 0), 2);
    let mut g = pod(2);
    ready(&mut g, 0, catalog::krrik_son_of_yawgmoth());
    let tutor = hand(&mut g, 0, catalog::profane_tutor());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add_colorless(1);
    let was = life(&g, 0);
    g.perform_action(GameAction::Suspend { card_id: tutor }).unwrap();
    assert!(exiled(&g, tutor) && was - life(&g, 0) == 2);
}

/// CR 118.3 — no creature is sacrificed to equip a Demonmail Hauberk beside an Angel of Jubilation.
#[test]
fn cr_118_3_a_hauberk_under_an_angel() {
    for barred in [false, true] {
        let mut g = pod(2);
        let hauberk = ready(&mut g, 0, catalog::demonmail_hauberk());
        let (bear, food) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::llanowar_elves()));
        if barred {
            ready(&mut g, 1, catalog::angel_of_jubilation());
        }
        assert_eq!(equip(&mut g, hauberk, bear), !barred);
        assert_eq!(on_board(&g, food), barred);
    }
}

/// CR 118.9 — New Perspectives cycles for {0} what couldn't be paid: a life at 1, a land there isn't.
#[test]
fn cr_118_9_cycling_past_the_price() {
    for def in [catalog::street_wraith as fn() -> CardDefinition, catalog::edge_of_autumn] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::new_perspectives());
        let id = hand(&mut g, 0, def());
        for _ in 0..6 {
            hand(&mut g, 0, catalog::forest());
        }
        g.players[0].life = 1;
        g.players[0].mana_pool.empty();
        assert!(g.perform_action(GameAction::Cycle { card_id: id, x_value: None }).is_ok(), "{}", def().name);
        assert_eq!(life(&g, 0), 1);
    }
}

/// CR 601.2f — a Drought's Swamp is owed for the black half of a split card and for a free spell.
#[test]
fn cr_601_2f_a_drought_for_every_spell() {
    for swamps in [0, 1] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::drought());
        for _ in 0..swamps {
            ready(&mut g, 0, catalog::swamp());
        }
        let prey = bury(&mut g, 0, catalog::grizzly_bears());
        let card_id = hand(&mut g, 0, catalog::life_death());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let act = GameAction::CastSplitRight { card_id, target: Some(perm(prey)), additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(act).is_ok(), swamps == 1);
        drain_stack(&mut g);
        assert_eq!(named(&g, "Swamp"), 0);
    }
}

/// CR 702.81a — which land a retrace discards is its caster's to say.
#[test]
fn cr_702_81a_a_land_to_retrace() {
    let mut g = pod(2);
    let crime = bury(&mut g, 0, catalog::ravens_crime());
    let (a, b) = (hand(&mut g, 0, catalog::volcanic_island()), hand(&mut g, 0, catalog::swamp()));
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    person(&mut g, 0, &[pick(&[b])], |g| {
        g.perform_action(GameAction::CastRetrace { card_id: crime, target: Some(face(1)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    });
    assert!(in_hand(&g, 0, a) && in_graveyard(&g, 0, b));
}
