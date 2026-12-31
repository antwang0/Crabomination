//! Cards no test had ever played: names `s` to `z`, longest text first.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

fn flip(g: &mut GameState, id: CardId) {
    let mut ev = vec![];
    g.transform_permanent(id, &mut ev);
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

/// Casts a card some effect lets seat 0 cast from a graveyard or exile.
fn cast_there(g: &mut GameState, card_id: CardId) -> bool {
    g.priority.player_with_priority = 0;
    let act = GameAction::CastFromZoneWithoutPaying { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };
    let ok = g.perform_action(act).is_ok();
    drain_stack(g);
    ok
}

/// Casts it from the graveyard for its cost.
fn cast_buried(g: &mut GameState, card_id: CardId) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let act = GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };
    let ok = g.perform_action(act).is_ok();
    drain_stack(g);
    ok
}

fn picks(ids: &[CardId]) -> DecisionAnswer {
    DecisionAnswer::Cards(ids.to_vec())
}

fn on(id: CardId) -> DecisionAnswer {
    DecisionAnswer::Target(perm(id))
}

fn lib(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    g.add_card_to_library(seat, def)
}

fn graves(g: &GameState, seat: usize) -> usize {
    g.players[seat].graveyard.len()
}

/// No spell last turn turns the Innistrad werewolves over; two from one player turn them back.
#[test]
fn werewolves_of_the_quiet_night() {
    for (def, front, back) in [
        (catalog::ulvenwald_mystics(), (3, 3), (5, 5)),
        (catalog::scorned_villager(), (1, 1), (2, 2)),
    ] {
        let mut g = pod(2);
        let name = def.name;
        let id = ready(&mut g, 0, def);
        assert_eq!(pt(&g, id), front, "{name}");
        until(&mut g, 1, TurnStep::PreCombatMain);
        assert_eq!(pt(&g, id), back, "{name}");
        for _ in 0..2 {
            cast_by(&mut g, 1, catalog::opt(), &[]);
        }
        until(&mut g, 0, TurnStep::PreCombatMain);
        assert_eq!(pt(&g, id), front, "{name}");
    }
}

#[test]
fn ulrich_pumps_and_fights() {
    let mut g = pod(2);
    let ulrich = enters(&mut g, 0, catalog::ulrich_of_the_krallenhorde());
    assert_eq!(pt(&g, ulrich), (8, 8));
    let (bear, wolf) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::ulvenwald_mystics()));
    script(&mut g, [yes()]);
    flip(&mut g, ulrich);
    settle(&mut g);
    assert!(!on_board(&g, bear) && on_board(&g, wolf), "{}", asked(&g));
}

#[test]
fn sage_of_ancient_lore() {
    let mut g = pod(2);
    for _ in 0..2 {
        hand(&mut g, 0, catalog::forest());
        hand(&mut g, 1, catalog::forest());
    }
    let sage = enters(&mut g, 0, catalog::sage_of_ancient_lore());
    assert_eq!(pt(&g, sage), (3, 3));
    flip(&mut g, sage);
    assert_eq!((pt(&g, sage), has(&g, sage, Keyword::Trample)), ((5, 5), true));
}

#[test]
fn the_restoration_of_eiganjo() {
    let mut g = pod(2);
    let plains = lib(&mut g, 0, catalog::plains());
    let (ring, forest) = (bury(&mut g, 0, catalog::sol_ring()), hand(&mut g, 0, catalog::forest()));
    script(&mut g, [DecisionAnswer::Search(Some(plains))]);
    let saga = cast(&mut g, catalog::the_restoration_of_eiganjo(), &[]);
    assert!(in_hand(&g, 0, plains));
    script(&mut g, [yes(), DecisionAnswer::Discard(vec![forest]), on(ring)]);
    chapter(&mut g, saga, 2);
    assert!(in_graveyard(&g, 0, forest) && on_board(&g, ring) && tapped(&g, ring), "{}", asked(&g));
    chapter(&mut g, saga, 3);
    let monk = of_name(&g, "Architect of Restoration")[0];
    g.clear_sickness(monk);
    assert!(attack(&mut g, monk, 1));
    assert_eq!((tokens(&g, 0).len(), tapped(&g, monk)), (1, false));
}

#[test]
fn volatile_arsonist() {
    let mut g = pod(2);
    let (rat, jace) = (ready(&mut g, 1, catalog::memnite()), walker(&mut g, 1, catalog::jace_beleren(), 3));
    let id = ready(&mut g, 0, catalog::volatile_arsonist());
    script(&mut g, [on(rat), DecisionAnswer::Target(Target::Player(1)), on(jace)]);
    assert!(attack(&mut g, id, 1));
    settle(&mut g);
    assert!(!on_board(&g, rat));
    assert_eq!((life(&g, 1), count(&g, jace, CounterType::Loyalty)), (19, 2), "{}", asked(&g));
}

#[test]
fn tribute_to_horobi() {
    let mut g = pod(3);
    let saga = cast(&mut g, catalog::tribute_to_horobi(), &[]);
    chapter(&mut g, saga, 2);
    assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len(), tokens(&g, 2).len()), (0, 2, 2));
    chapter(&mut g, saga, 3);
    assert_eq!(tokens(&g, 0).len(), 4);
    let echo = of_name(&g, "Echo of Death's Wail")[0];
    let before = cards(&g, 0);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, echo, 1));
    assert_eq!((tokens(&g, 0).len(), cards(&g, 0)), (3, before + 1));
}

#[test]
fn thaumatic_compass() {
    let mut g = pod(2);
    let compass = ready(&mut g, 0, catalog::thaumatic_compass());
    for _ in 0..6 {
        ready(&mut g, 0, catalog::island());
    }
    end_step(&mut g, 0);
    assert_eq!(name(&g, compass), "Thaumatic Compass");
    ready(&mut g, 0, catalog::island());
    end_step(&mut g, 0);
    assert_eq!(name(&g, compass), "Spires of Orazca");
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    assert!(attack(&mut g, bear, 0));
    assert!(tapped(&g, bear) && activate(&mut g, compass, 1, &[perm(bear)]));
    assert!(!tapped(&g, bear));
    combat(&mut g);
    assert_eq!(life(&g, 0), 20);
}

#[test]
fn seraph_of_new_capenna() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::seraph_of_new_capenna());
    let food = ready(&mut g, 0, catalog::memnite());
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(pt(&g, id), (3, 3));
    script(&mut g, [yes(), picks(&[food])]);
    assert!(attack(&mut g, id, 1));
    assert_eq!((pt(&g, id), on_board(&g, food)), ((5, 4), false));
}

#[test]
fn tazri_beacon_of_unity() {
    let mut g = pod(2);
    let tazri = ready(&mut g, 0, catalog::tazri_beacon_of_unity());
    let ids = [catalog::merfolk_looter(), catalog::soul_warden(), catalog::grizzly_bears()].map(|d| on_top(&mut g, 0, d));
    script(&mut g, [picks(&ids)]);
    assert!(activate(&mut g, tazri, 0, &[]));
    assert_eq!(ids.map(|id| in_hand(&g, 0, id)), [true, true, false]);
}

/// {4}{W} less one for each of a Wizard, a Cleric and a Warrior (one Wizard is one, however many).
#[test]
fn tazri_costs_less_for_the_party() {
    let mut g = pod(2);
    for def in [catalog::prodigal_sorcerer(), catalog::prodigal_sorcerer(), catalog::soul_warden()] {
        ready(&mut g, 0, def);
    }
    let id = hand(&mut g, 0, catalog::tazri_beacon_of_unity());
    g.players[0].mana_pool.add(Color::White, 1);
    let cast = GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.players[0].mana_pool.add_colorless(1);
    assert!(g.clone().perform_action(cast.clone()).is_err());
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(cast).unwrap();
}

#[test]
fn treasure_chest() {
    let open = |roll: u8, find: Option<CardDefinition>| {
        let mut g = pod(2);
        let chest = ready(&mut g, 0, catalog::treasure_chest());
        let found = find.map(|d| lib(&mut g, 0, d));
        script(&mut g, [DecisionAnswer::DieRoll(roll), DecisionAnswer::Search(found), yes()]);
        assert!(activate(&mut g, chest, 0, &[]));
        (life(&g, 0), tokens(&g, 0).len(), cards(&g, 0), found.is_some_and(|id| on_board(&g, id)))
    };
    assert_eq!(open(1, None), (17, 0, 0, false));
    assert_eq!(open(2, None), (20, 5, 0, false));
    assert_eq!(open(10, None), (23, 0, 3, false));
    assert_eq!(open(20, Some(catalog::memnite())), (20, 0, 0, true));
    assert_eq!(open(20, Some(catalog::craw_wurm())), (20, 0, 1, false));
}

#[test]
fn sphinx_of_clear_skies() {
    let mut g = pod(2);
    for def in [catalog::island(), catalog::forest(), catalog::plains(), catalog::plains()] {
        ready(&mut g, 0, def);
    }
    let id = ready(&mut g, 0, catalog::sphinx_of_clear_skies());
    fight_out(&mut g, &[(id, 1)], &[]);
    assert_eq!(cards(&g, 0) + graves(&g, 0), 3);
}

#[test]
fn vivien_natures_avenger() {
    let mut g = pod(2);
    let vivien = walker(&mut g, 0, catalog::vivien_natures_avenger(), 7);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wurm = lib(&mut g, 0, catalog::craw_wurm());
    assert!(loyalty(&mut g, vivien, 1, None));
    assert!(in_hand(&g, 0, wurm) && cards(&g, 0) == 1 && g.players[0].library.len() == 10);
    g.battlefield_find_mut(vivien).unwrap().loyalty_uses_this_turn = 0;
    assert!(loyalty(&mut g, vivien, 0, Some(perm(bear))));
    assert_eq!(pt(&g, bear), (5, 5));
    g.battlefield_find_mut(vivien).unwrap().loyalty_uses_this_turn = 0;
    assert!(loyalty(&mut g, vivien, 2, Some(perm(bear))));
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Trample)), ((15, 15), true));
}

#[test]
fn screeching_bat() {
    let mut g = pod(2);
    let bat = ready(&mut g, 0, catalog::screeching_bat());
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert_eq!((pt(&g, bat), flying(&g, bat)), ((5, 5), false));
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert_eq!((pt(&g, bat), flying(&g, bat)), ((2, 2), true));
}

#[test]
fn shoreline_scout() {
    let mut g = pod(2);
    let land = hand(&mut g, 0, catalog::forest());
    script(&mut g, [yes(), picks(&[land])]);
    let scout = enters(&mut g, 0, catalog::shoreline_scout());
    assert!(exiled(&g, land), "{}", asked(&g));
    let isle = g.players[0].hand[0].id;
    assert_eq!((g.players[0].hand[0].definition.name, pt(&g, scout)), ("Tropical Island", (1, 1)));
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::PlayLand(isle)).unwrap();
    assert_eq!(pt(&g, scout), (2, 1));
}

#[test]
fn yunas_decision() {
    let mut g = pod(2);
    let dead = [bury(&mut g, 0, catalog::sol_ring()), bury(&mut g, 0, catalog::forest())];
    let spell = hand(&mut g, 0, catalog::yunas_decision());
    assert!(cast_x(&mut g, spell, &dead.map(perm), None, Some(1)));
    assert!(dead.iter().all(|&id| in_hand(&g, 0, id)));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wurm = hand(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes(), picks(&[wurm]), yes(), picks(&[dead[1]])]);
    let spell = hand(&mut g, 0, catalog::yunas_decision());
    assert!(cast_x(&mut g, spell, &[], None, Some(0)));
    assert!(!on_board(&g, bear) && on_board(&g, wurm) && on_board(&g, dead[1]), "{}", asked(&g));
}

#[test]
fn soul_shredder() {
    let mut g = pod(2);
    let id = bury(&mut g, 0, catalog::soul_shredder());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::murder(), &[perm(bear)]);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::memnite());
    }
    assert!(activate(&mut g, id, 0, &[]));
    assert!(on_board(&g, id) && named(&g, "Memnite") == 0);
    let c = g.battlefield_find(id).unwrap();
    assert_eq!((c.definition.power, c.definition.toughness).0 + c.power_bonus, 4, "both deaths grew it, once together");
}

#[test]
fn sentry_bot() {
    let mut g = pod(2);
    let hits: Vec<_> = (0..3).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
    g.active_player_idx = 1;
    assert!(attack_all(&mut g, &hits.iter().map(|&a| (a, 0)).collect::<Vec<_>>()));
    let id = hand(&mut g, 0, catalog::sentry_bot());
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.add(Color::White, 2);
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.players[0].energy, 3);
    script(&mut g, [yes()]);
    until(&mut g, 0, TurnStep::BeginCombat);
    drain_stack(&mut g);
    assert_eq!((g.players[0].energy, pt(&g, id)), (0, (3, 6)));
}

#[test]
fn worf_defiant_commander() {
    let mut g = pod(3);
    let worf = enters(&mut g, 0, catalog::worf_defiant_commander());
    g.clear_sickness(worf);
    let kid = tokens(&g, 0)[0];
    assert!(attack_all(&mut g, &[(worf, 1), (kid, 2)]));
    assert_eq!(g.exile.len(), 2);
    let land = g.exile[0].id;
    g.step = TurnStep::PostCombatMain;
    g.priority.player_with_priority = 0;
    assert!(g.perform_action(GameAction::PlayLandFromGraveyard(land)).is_ok() || g.perform_action(GameAction::PlayLand(land)).is_ok());
}

#[test]
fn the_five_doctors() {
    for kicked in [false, true] {
        let mut g = pod(2);
        let docs = [lib(&mut g, 0, catalog::the_tenth_doctor()), bury(&mut g, 0, catalog::the_fourth_doctor())];
        script(&mut g, docs.map(|d| DecisionAnswer::Search(Some(d))));
        let card_id = hand(&mut g, 0, catalog::the_five_doctors());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let act = if kicked {
            GameAction::CastSpellKicked { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }
        } else {
            GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }
        };
        g.perform_action(act).unwrap();
        drain_stack(&mut g);
        assert_eq!(docs.map(|d| in_hand(&g, 0, d)), [!kicked; 2], "{}", asked(&g));
        assert_eq!(docs.map(|d| on_board(&g, d)), [kicked; 2], "{}", asked(&g));
    }
}

/// The dead artifact creature is exiled, and the opponent picks: four life, or your copy.
#[test]
fn the_master_gallifreys_end() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::the_master_gallifreys_end());
    let memnite = ready(&mut g, 0, catalog::memnite());
    script(&mut g, [yes()]);
    destroy(&mut g, memnite);
    assert!(exiled(&g, memnite), "{}", asked(&g));
    assert_eq!((20 - life(&g, 1)) / 4 + tokens(&g, 0).len() as i32, 1);
}

#[test]
fn sphinxs_approach() {
    let mut g = pod(2);
    for _ in 0..4 {
        bury(&mut g, 0, catalog::sphinxs_approach());
    }
    let sphinx = lib(&mut g, 0, catalog::sphinx_ambassador());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(sphinx))]);
    let spell = cast(&mut g, catalog::sphinxs_approach(), &[]);
    assert!(on_board(&g, sphinx) && exiled(&g, spell) && graves(&g, 0) == 0, "{}", asked(&g));
    let mut g = pod(2);
    for _ in 0..3 {
        bury(&mut g, 0, catalog::sphinxs_approach());
    }
    let sphinx = lib(&mut g, 0, catalog::sphinx_ambassador());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(sphinx))]);
    cast(&mut g, catalog::sphinxs_approach(), &[]);
    assert!(!on_board(&g, sphinx) && graves(&g, 0) == 4 && cards(&g, 0) == 2);
}

#[test]
fn valgavoth_the_lifeline() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::valgavoth_the_lifeline());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    assert!(!cast_buried(&mut g, bear));
    gains(&mut g, 0, 1);
    assert!(cast_buried(&mut g, bear));
    assert_eq!((pt(&g, bear), count(&g, bear, CounterType::Finality)), ((3, 3), 1));
}

#[test]
fn vault_87_forced_evolution() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    script(&mut g, [on(wurm)]);
    let saga = cast(&mut g, catalog::vault_87_forced_evolution(), &[]);
    assert_eq!(g.battlefield_find(wurm).unwrap().controller, 0);
    script(&mut g, [on(wurm)]);
    chapter(&mut g, saga, 2);
    assert_eq!(pt(&g, wurm), (7, 5));
    let before = cards(&g, 0);
    chapter(&mut g, saga, 3);
    assert!(!on_board(&g, saga));
    assert_eq!((cards(&g, 0) - before, g.battlefield_find(wurm).unwrap().controller), (7, 1));
}

#[test]
fn stilt_man_towering_terror() {
    let mut g = pod(2);
    let man = ready(&mut g, 0, catalog::stilt_man_towering_terror());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    fight_out(&mut g, &[(man, 1)], &[]);
    assert_eq!(g.battlefield_find(ring).unwrap().controller, 0);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.battlefield_find(ring).unwrap().controller, 0);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(g.battlefield_find(ring).unwrap().controller, 0);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.battlefield_find(ring).unwrap().controller, 1);
}

#[test]
fn vildin_pack_outcast() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::vildin_pack_outcast());
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(pt(&g, id), (5, 3));
    assert!(activate(&mut g, id, 1, &[]));
    assert_eq!(pt(&g, id), (6, 6));
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!(pt(&g, id), (7, 6));
}

#[test]
fn time_lord_regeneration() {
    let mut g = pod(2);
    let doc = ready(&mut g, 0, catalog::the_fourth_doctor());
    let next = lib(&mut g, 0, catalog::the_tenth_doctor());
    cast(&mut g, catalog::time_lord_regeneration(), &[perm(doc)]);
    destroy(&mut g, doc);
    assert!(on_board(&g, next) && g.players[0].library.len() == 10);
    assert!(!legal(&g, catalog::time_lord_regeneration(), &[Target::Player(0)]));
}

#[test]
fn the_revelations_of_ezio() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    let saga = cast(&mut g, catalog::the_revelations_of_ezio(), &[]);
    assert!(!on_board(&g, bear));
    let killer = ready(&mut g, 0, catalog::royal_assassin());
    chapter(&mut g, saga, 2);
    assert!(attack(&mut g, killer, 1));
    assert_eq!(pt(&g, killer), (2, 2));
    destroy(&mut g, killer);
    script(&mut g, [on(killer)]);
    chapter(&mut g, saga, 3);
    assert_eq!(pt(&g, killer), (2, 2));
}

#[test]
fn shaman_of_forgotten_ways() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::shaman_of_forgotten_ways());
    assert!(!activate(&mut g, id, 1, &[]));
    ready(&mut g, 0, catalog::craw_wurm());
    assert!(activate(&mut g, id, 1, &[]));
    assert_eq!((life(&g, 0), g.players[1].is_alive()), (2, false));
}

#[test]
fn sanguine_soothsayer() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::sanguine_soothsayer());
    assert!(attack(&mut g, id, 1));
    let at = g.players[0].library.iter().position(|c| c.definition.name == "Sanguine Bond").unwrap();
    assert!(at < 15);
    let card = g.players[0].library.remove(at);
    let bond = card.id;
    g.players[0].hand.push(card);
    g.step = TurnStep::PostCombatMain;
    g.priority.player_with_priority = 0;
    let before = cards(&g, 0);
    g.perform_action(GameAction::CastSpellAlternative { pitch_card: None, card_id: bond, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, bond));
    assert_eq!(cards(&g, 0), before);
}

#[test]
fn the_master_mesmerist() {
    let mut g = pod(3);
    let master = ready(&mut g, 0, catalog::the_master_mesmerist());
    let (bear, wurm) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm()));
    assert!(!activate(&mut g, master, 0, &[perm(wurm)]));
    assert!(activate(&mut g, master, 0, &[perm(bear)]));
    assert!(has(&g, bear, Keyword::Skulk));
    g.active_player_idx = 1;
    g.clear_sickness(bear);
    fight_out(&mut g, &[(bear, 2)], &[]);
    assert_eq!((pt(&g, master), cards(&g, 0)), ((4, 4), 1));
}

#[test]
fn seven_of_nine_unassimilated() {
    let mut g = pod(2);
    let seven = ready(&mut g, 0, catalog::seven_of_nine_unassimilated());
    for def in [catalog::island(), catalog::forest(), catalog::plains(), catalog::swamp(), catalog::wastes()] {
        ready(&mut g, 0, def);
    }
    assert!(!activate(&mut g, seven, 0, &[]));
    begin(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!((cards(&g, 0), graves(&g, 0)), (1, 0));
    for def in [catalog::mountain(), catalog::ancient_tomb()] {
        ready(&mut g, 0, def);
    }
    assert!(activate(&mut g, seven, 0, &[]));
    assert_eq!(pt(&g, seven), (7, 9));
}

#[test]
fn tempest_trapper() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::tempest_trapper());
    g.players[0].library.clear();
    for _ in 0..5 {
        lib(&mut g, 0, catalog::craw_wurm());
    }
    for n in 0..3 {
        assert_eq!(g.exile.len(), 0, "{n}");
        cast(&mut g, catalog::memnite(), &[]);
    }
    let wurm = g.exile[0].id;
    g.players[0].mana_pool = Default::default();
    assert!(cast_there(&mut g, wurm) && on_board(&g, wurm));
}

/// The Tarkir monuments: a basic of the clan's as they enter, and a body when sold.
#[test]
fn monuments_of_the_clans() {
    for (def, basic, other, bodies) in [
        (catalog::sultai_monument(), catalog::swamp(), catalog::plains(), vec![(2, 2), (2, 2)]),
        (catalog::temur_monument(), catalog::mountain(), catalog::plains(), vec![(5, 5)]),
    ] {
        let mut g = pod(2);
        let name = def.name;
        g.players[0].library.clear();
        let (want, _) = (lib(&mut g, 0, basic), lib(&mut g, 0, other));
        let id = cast(&mut g, def, &[]);
        assert!(in_hand(&g, 0, want), "{name}");
        g.clear_sickness(id);
        assert!(activate(&mut g, id, 0, &[]), "{name}");
        assert_eq!(tokens(&g, 0).iter().map(|&t| pt(&g, t)).collect::<Vec<_>>(), bodies, "{name}");
    }
}

#[test]
fn sinuous_benthisaur() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hidden_volcano());
    for _ in 0..2 {
        bury(&mut g, 0, catalog::hidden_volcano());
    }
    enters(&mut g, 0, catalog::sinuous_benthisaur());
    assert_eq!((cards(&g, 0), g.players[0].library.len()), (2, 8));
}

#[test]
fn sizzling_soloist() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sizzling_soloist());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let memnite = enters(&mut g, 0, catalog::memnite());
    g.clear_sickness(memnite);
    enters(&mut g, 0, catalog::memnite());
    assert!(attack(&mut g, memnite, 1));
    assert!(!block(&mut g, &[(bear, memnite)]));
    until(&mut g, 1, TurnStep::PreCombatMain);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    assert!(g.clone().perform_action(GameAction::DeclareAttackers(vec![])).is_err());
    assert!(attack(&mut g, bear, 0));
}

#[test]
fn scroll_of_isildur() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let bears = [ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm())];
    script(&mut g, [on(ring)]);
    let saga = cast(&mut g, catalog::scroll_of_isildur(), &[]);
    assert_eq!((g.battlefield_find(ring).unwrap().controller, g.players[0].ring_temptations), (0, 1));
    script(&mut g, bears.map(on));
    chapter(&mut g, saga, 2);
    assert!(bears.iter().all(|&b| tapped(&g, b) && count(&g, b, CounterType::Stun) == 1), "{}", asked(&g));
    let before = cards(&g, 0);
    chapter(&mut g, saga, 3);
    assert_eq!((cards(&g, 0) - before, g.battlefield_find(ring).unwrap().controller), (2, 1));
}

#[test]
fn vigorbloom_vanguard() {
    let mut g = pod(2);
    let id = enters(&mut g, 0, catalog::vigorbloom_vanguard());
    assert!(!has(&g, id, Keyword::Vigilance));
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    let act = GameAction::CastPrepareSpell { creature_id: id, target: Some(perm(id)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(act).unwrap();
    drain_stack(&mut g);
    assert_eq!((pt(&g, id), has(&g, id, Keyword::Vigilance), life(&g, 0)), ((3, 3), true, 21));
}

#[test]
fn u_s_s_voyager_lone_wanderer() {
    let mut g = pod(2);
    let ids = [catalog::forest(), catalog::opt(), catalog::island()].map(|d| on_top(&mut g, 0, d));
    let ship = enters(&mut g, 0, catalog::u_s_s_voyager_lone_wanderer());
    assert_eq!(ids.map(|id| on_board(&g, id)), [true, false, true]);
    assert!(tapped(&g, ids[0]) && tapped(&g, ids[2]) && g.players[0].library.len() == 11);
    put(&mut g, ship, CounterType::Charge, 8);
    assert!(flying(&g, ship) && has(&g, ship, Keyword::Vigilance) && pt(&g, ship) == (3, 3));
}

#[test]
fn transmogrifying_licid() {
    let mut g = pod(2);
    let licid = ready(&mut g, 0, catalog::transmogrifying_licid());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, licid, 0, &[perm(bear)]));
    assert_eq!(pt(&g, bear), (3, 3));
    assert!(g.computed_permanent(bear).unwrap().card_types().contains(&CardType::Artifact));
    assert!(!g.computed_permanent(licid).unwrap().card_types().contains(&CardType::Creature));
    settle(&mut g);
    assert!(on_board(&g, licid));
}

#[test]
fn unification() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [on(bear)]);
    let saga = cast(&mut g, catalog::unification(), &[]);
    assert!(!on_board(&g, bear));
    assert_eq!((cards(&g, 1), g.players[1].library.len()), (2, 9));
    let ship = bury(&mut g, 0, catalog::u_s_s_stargazer_here_and_there());
    script(&mut g, [yes(), picks(&[ship])]);
    chapter(&mut g, saga, 2);
    assert!(on_board(&g, ship), "{}", asked(&g));
    let (me, you) = (cards(&g, 0), cards(&g, 1));
    chapter(&mut g, saga, 3);
    assert_eq!((cards(&g, 0) - me, cards(&g, 1) - you), (2, 2));
}

#[test]
fn the_naked_time() {
    let mut g = pod(2);
    let peak = lib(&mut g, 0, catalog::mountain());
    let saga = cast(&mut g, catalog::the_naked_time(), &[]);
    assert!(on_board(&g, peak) && tapped(&g, peak));
    chapter(&mut g, saga, 2);
    let bear = enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Haste)), ((3, 3), true));
    chapter(&mut g, saga, 3);
    assert!(!on_board(&g, peak) && !on_board(&g, saga));
}

#[test]
fn tempest_hart() {
    let mut g = pod(2);
    let hart = ready(&mut g, 0, catalog::tempest_hart());
    cast(&mut g, catalog::craw_wurm(), &[]);
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(pt(&g, hart), (4, 5));
    let card_id = hand(&mut g, 0, catalog::tempest_hart());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastAdventure { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(exiled(&g, card_id));
    assert_eq!((cards(&g, 0), graves(&g, 0)), (0, 2));
}

#[test]
fn vault_12_the_necropolis() {
    let mut g = pod(3);
    let saga = cast(&mut g, catalog::vault_12_the_necropolis(), &[]);
    assert_eq!([0, 1, 2].map(|s| g.players[s].rad_counters), [3, 3, 3]);
    g.players[1].rad_counters = 1;
    resolve_chapter(&mut g, saga, 2);
    assert_eq!(tokens(&g, 0).len(), 7);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    resolve_chapter(&mut g, saga, 3);
    assert_eq!((pt(&g, tokens(&g, 0)[0]), pt(&g, bear)), ((4, 4), (2, 2)));
}

/// Chapter `n` read with no turn going by (rad counters would mill).
fn resolve_chapter(g: &mut GameState, id: CardId, n: u32) {
    g.battlefield_find_mut(id).unwrap().remove_counters(CounterType::Lore, 99);
    put(g, id, CounterType::Lore, n - 1);
    let add = crabomination::effect::Effect::AddCounter {
        what: crabomination::effect::Selector::This,
        kind: CounterType::Lore,
        amount: crabomination::effect::Value::Const(1),
    };
    resolve(g, &add, id, 0);
}

#[test]
fn witness_the_future() {
    let mut g = pod(2);
    let dead: Vec<_> = (0..4).map(|_| bury(&mut g, 1, catalog::opt())).collect();
    let mut targets = vec![Target::Player(1)];
    targets.extend(dead.iter().map(|&d| perm(d)));
    let mine = bury(&mut g, 0, catalog::opt());
    assert!(!legal(&g, catalog::witness_the_future(), &[Target::Player(1), perm(mine)]));
    cast(&mut g, catalog::witness_the_future(), &targets);
    assert_eq!((graves(&g, 1), g.players[1].library.len(), cards(&g, 0), g.players[0].library.len()), (0, 14, 1, 9));
}

#[test]
fn typhoid_mary_fractured() {
    for (mode, want) in [(0, (1, 0, 20)), (1, (0, 1, 20)), (2, (0, 0, 22))] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, catalog::typhoid_mary_fractured());
        g.players[0].cards_discarded_this_turn = 1;
        script(&mut g, [DecisionAnswer::Mode(mode)]);
        assert!(attack(&mut g, id, 1));
        assert_eq!((tokens(&g, 0).len(), cards(&g, 0), life(&g, 0)), want, "{}", asked(&g));
    }
}

#[test]
fn seething_skitter_priest() {
    let mut g = pod(2);
    let (bear, held) = (ready(&mut g, 0, catalog::grizzly_bears()), hand(&mut g, 0, catalog::craw_wurm()));
    let priest = enters(&mut g, 0, catalog::seething_skitter_priest());
    destroy(&mut g, bear);
    let mite = tokens(&g, 0)[0];
    assert!(pt(&g, mite) == (1, 1) && has(&g, mite, Keyword::Toxic(1)));
    assert!(cast_x(&mut g, held, &[], None, None));
    destroy(&mut g, held);
    destroy(&mut g, priest);
    assert_eq!(tokens(&g, 0).len(), 3);
}

#[test]
fn shining_shoal() {
    let mut g = pod(2);
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    script(&mut g, [picks(&[bolt]), DecisionAnswer::Target(Target::Player(1))]);
    let shoal = hand(&mut g, 0, catalog::shining_shoal());
    assert!(cast_x(&mut g, shoal, &[Target::Player(1)], Some(2), None));
    assert_eq!((life(&g, 0), life(&g, 1)), (19, 18), "{}", asked(&g));
}

#[test]
fn the_modern_age() {
    let mut g = pod(2);
    let saga = cast(&mut g, catalog::the_modern_age(), &[]);
    assert_eq!((cards(&g, 0), graves(&g, 0)), (0, 1));
    chapter(&mut g, saga, 3);
    let glider = of_name(&g, "Vector Glider")[0];
    assert!(pt(&g, glider) == (2, 3) && flying(&g, glider));
}

#[test]
fn stalwart_speartail() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::stalwart_speartail());
    let raptor = ready(&mut g, 0, catalog::ancient_brontodon());
    let held = hand(&mut g, 0, catalog::ancient_brontodon());
    let memnite = ready(&mut g, 1, catalog::memnite());
    assert!(attack(&mut g, id, 1));
    settle(&mut g);
    assert!(!on_board(&g, memnite));
    assert_eq!((pt(&g, id), pt(&g, raptor)), ((4, 4), (10, 10)));
    g.step = TurnStep::PostCombatMain;
    assert!(cast_x(&mut g, held, &[], None, None));
    assert_eq!(pt(&g, held), (10, 10));
}

#[test]
fn theres_coffee_in_that_nebula() {
    let mut g = pod(2);
    let ids = [catalog::plains(), catalog::craw_wurm(), catalog::opt(), catalog::sol_ring()].map(|d| on_top(&mut g, 0, d));
    script(&mut g, [picks(&[ids[1]])]);
    let mut h = g.clone();
    cast(&mut g, catalog::theres_coffee_in_that_nebula(), &[]);
    assert!(!in_hand(&g, 0, ids[1]));
    script(&mut h, [picks(&[ids[3]])]);
    cast(&mut h, catalog::theres_coffee_in_that_nebula(), &[]);
    assert!(in_hand(&h, 0, ids[3]), "{}", asked(&h));
}

/// Three spores make a Saproling; the Devourer eats it.
#[test]
fn thallids() {
    for def in [catalog::thallid_devourer(), catalog::thallid_shell_dweller()] {
        let mut g = pod(2);
        let name = def.name;
        let id = ready(&mut g, 0, def);
        for _ in 0..2 {
            upkeep(&mut g, 0);
        }
        assert!(!activate(&mut g, id, 0, &[]), "{name}");
        upkeep(&mut g, 0);
        assert!(activate(&mut g, id, 0, &[]), "{name}");
        assert_eq!(tokens(&g, 0).len(), 1, "{name}");
        if name == "Thallid Devourer" {
            assert!(activate(&mut g, id, 1, &[]));
            assert_eq!((pt(&g, id), tokens(&g, 0).len()), ((3, 4), 0));
        }
    }
}

#[test]
fn shadowheart_cleric_of_twilight() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::shadowheart_cleric_of_twilight());
    let (bear, giant) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant()));
    end_step(&mut g, 0);
    assert_eq!(([0, 1, 2].map(|s| life(&g, s)), pt(&g, id)), ([19, 19, 19], (5, 5)));
    assert!(attack(&mut g, id, 1));
    assert!(!block(&mut g, &[(bear, id)]) && block(&mut g, &[(giant, id)]));
}

#[test]
fn seatower_imprisonment() {
    let mut g = pod(2);
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    cast(&mut g, catalog::seatower_imprisonment(), &[perm(elf)]);
    assert_eq!(named(&g, "Soldiers of the Watch"), 1);
    assert!(!activate_by(&mut g, 1, elf, 0, &[]));
    g.active_player_idx = 1;
    assert!(!attack(&mut g, elf, 0));
}

#[test]
fn sarek_federation_ambassador() {
    let mut g = pod(2);
    let sarek = ready(&mut g, 0, catalog::sarek_federation_ambassador());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(cards(&g, 0), 0);
    // Vulcan, Advisor; Elf, Druid; Goblin, Warrior: six.
    for def in [catalog::llanowar_elves(), catalog::goblin_piker()] {
        ready(&mut g, 0, def);
    }
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!((cards(&g, 0), pt(&g, sarek)), (1, (0, 5)));
}

/// "Search your library and/or graveyard for a card named …" as a permanent enters.
#[test]
fn heralds_that_enter() {
    for (herald, wanted) in [
        (catalog::visage_of_bolas(), catalog::nicol_bolas_the_deceiver()),
        (catalog::yanlings_harbinger(), catalog::mu_yanling_celestial_wind()),
        (catalog::sun_blessed_mount(), catalog::huatli_dinosaur_knight()),
        (catalog::sorins_guide(), catalog::sorin_vampire_lord()),
    ] {
        for buried in [false, true] {
            let mut g = pod(2);
            let name = herald.name;
            let id = if buried { bury(&mut g, 0, wanted.clone()) } else { lib(&mut g, 0, wanted.clone()) };
            script(&mut g, [yes(), DecisionAnswer::Search(Some(id))]);
            enters(&mut g, 0, herald.clone());
            assert!(in_hand(&g, 0, id), "{name}, buried: {buried}: {}", asked(&g).chars().take(600).collect::<String>());
        }
    }
}

#[test]
fn sarkhans_dragonfire() {
    let mut g = pod(2);
    let ids = [catalog::lightning_bolt(), catalog::opt()].map(|d| on_top(&mut g, 0, d));
    script(&mut g, [picks(&[ids[0]])]);
    cast(&mut g, catalog::sarkhans_dragonfire(), &[Target::Player(1)]);
    assert!(life(&g, 1) == 17 && in_hand(&g, 0, ids[0]) && !in_hand(&g, 0, ids[1]));
}

#[test]
fn search_for_dagger() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::search_for_dagger());
    let legend = on_top(&mut g, 0, catalog::the_tenth_doctor());
    let commander = g.players[0].commanders[0];
    script(&mut g, [picks(&[legend])]);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastFromCommandZone { card_id: commander, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None }).unwrap();
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, legend), "{}", asked(&g));
}

#[test]
fn summon_magus_sisters() {
    let mut g = pod(2);
    let id = cast(&mut g, catalog::summon_magus_sisters(), &[]);
    assert!(has(&g, id, Keyword::Haste) && count(&g, id, CounterType::Lore) == 1);
    for n in 2..=3 {
        chapter(&mut g, id, n);
    }
    assert!(!on_board(&g, id));
}

#[test]
fn summon_esper_valigarmanda() {
    let mut g = pod(2);
    let (bolt, opt) = (bury(&mut g, 0, catalog::lightning_bolt()), bury(&mut g, 1, catalog::opt()));
    let id = cast(&mut g, catalog::summon_esper_valigarmanda(), &[]);
    assert!(exiled(&g, bolt) && exiled(&g, opt) && flying(&g, id));
    g.players[0].mana_pool = Default::default();
    script(&mut g, [picks(&[opt]), yes()]);
    chapter(&mut g, id, 2);
    assert!(!exiled(&g, opt) || !exiled(&g, bolt), "{}", asked(&g));
}

#[test]
fn scarlet_witch_chaotic_avenger() {
    let mut g = pod(2);
    let witch = ready(&mut g, 0, catalog::scarlet_witch_chaotic_avenger());
    let ids = [catalog::divination(), catalog::grizzly_bears()].map(|d| on_top(&mut g, 0, d));
    script(&mut g, [yes(), picks(&[ids[0]]), yes()]);
    fight_out(&mut g, &[(witch, 1)], &[]);
    assert!(in_graveyard(&g, 0, ids[0]) && exiled(&g, ids[1]) && cards(&g, 0) == 2, "{}", asked(&g));
}

#[test]
fn voda_sea_scavenger() {
    let mut g = pod(2);
    for def in [catalog::island(), catalog::forest()] {
        ready(&mut g, 0, def);
    }
    let ids = [catalog::opt(), catalog::sol_ring()].map(|d| on_top(&mut g, 0, d));
    script(&mut g, [picks(&[ids[0]])]);
    enters(&mut g, 0, catalog::voda_sea_scavenger());
    assert_eq!((g.players[0].library[0].id, g.players[0].library.last().unwrap().id), (ids[0], ids[1]), "{}", asked(&g));
}

#[test]
fn veko_deaths_doorkeeper() {
    let mut g = pod(2);
    let veko = ready(&mut g, 0, catalog::veko_deaths_doorkeeper());
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    ready(&mut g, 0, catalog::memnite());
    assert!(activate(&mut g, veko, 0, &[perm(wurm)]));
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add(Color::Black, 1);
    g.perform_action(GameAction::CastSpellAlternative { pitch_card: None, card_id: wurm, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, wurm), (1, 1));
    assert!(g.computed_permanent(wurm).unwrap().subtypes().creature_types.contains(&CreatureType::Spirit));
}
