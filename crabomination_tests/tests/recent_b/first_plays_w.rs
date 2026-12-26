//! Cards no test had ever played: names `s` to `z`, fifth part, those with a catch in the text.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

const FOE: Target = Target::Player(1);
const ME: Target = Target::Player(0);

fn picks(ids: &[CardId]) -> DecisionAnswer {
    DecisionAnswer::Cards(ids.to_vec())
}

fn lib(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    g.add_card_to_library(seat, def)
}

fn graves(g: &GameState, seat: usize) -> usize {
    g.players[seat].graveyard.len()
}

fn mode(g: &mut GameState, def: CardDefinition, targets: &[Target], mode: usize) -> CardId {
    let (name, id) = (def.name, hand(g, 0, def));
    assert!(cast_x(g, id, targets, None, Some(mode)), "{name}");
    id
}

fn fresh(g: &mut GameState, id: CardId) {
    g.clear_sickness(id);
    g.battlefield_find_mut(id).unwrap().tapped = false;
}

fn hurt(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).unwrap().damage
}

fn is_type(g: &GameState, id: CardId, t: CardType) -> bool {
    g.computed_permanent(id).unwrap().card_types().contains(&t)
}

fn bolt(g: &mut GameState, seat: usize, at: Target) {
    cast_by(g, seat, catalog::lightning_bolt(), &[at]);
}

fn controller(g: &GameState, id: CardId) -> usize {
    g.battlefield_find(id).unwrap().controller
}

/// "Can't be blocked by more than one creature."
#[test]
fn blocked_by_one_at_most() {
    for def in [catalog::tenacious_tosk(), catalog::safewright_cavalry()] {
        let mut g = pod(2);
        let name = def.name;
        let id = ready(&mut g, 0, def);
        let foes = [ready(&mut g, 1, catalog::memnite()), ready(&mut g, 1, catalog::memnite())];
        assert!(attack(&mut g, id, 1));
        assert!(!block(&mut g.clone(), &foes.map(|f| (f, id))) && block(&mut g, &[(foes[0], id)]), "{name}");
    }
}

/// Skanos, whichever color: +X/+0 and what it has, for another attacker.
#[test]
fn skanos_lends_his_power() {
    for (def, power, keyword) in [
        (catalog::skanos_dragon_vassal(), 4, None),
        (catalog::skanos_blue_dragon_vassal(), 4, Some(Keyword::Flying)),
        (catalog::skanos_black_dragon_vassal(), 5, Some(Keyword::Menace)),
        (catalog::skanos_green_dragon_vassal(), 6, None),
    ] {
        let mut g = pod(2);
        let name = def.name;
        let (id, bear) = (ready(&mut g, 0, def), ready(&mut g, 0, catalog::grizzly_bears()));
        assert!(attack_all(&mut g, &[(id, 1), (bear, 1)]), "{name}");
        assert_eq!(pt(&g, bear), (2 + power, 2), "{name}");
        assert!(keyword.is_none_or(|k| has(&g, bear, k)), "{name}");
        assert_eq!(tapped(&g, bear), power != 6, "{name}");
    }
}

#[test]
fn silverfur_partisan() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::silverfur_partisan()), ready(&mut g, 0, catalog::grizzly_bears()));
    cast(&mut g, catalog::shell_shield(), &[perm(bear)]);
    assert_eq!(tokens(&g, 0).len(), 0);
    cast(&mut g, catalog::shell_shield(), &[perm(id)]);
    bolt(&mut g, 1, perm(id));
    assert_eq!(tokens(&g, 0).len(), 2);
}

#[test]
fn shu_yun_the_silent_tempest() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::shu_yun_the_silent_tempest());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::opt(), &[]);
    assert!(pt(&g, id) == (4, 3) && has(&g, id, Keyword::DoubleStrike), "{}", asked(&g));
}

#[test]
fn the_bath_song() {
    let mut g = pod(2);
    let saga = cast(&mut g, catalog::the_bath_song(), &[]);
    assert_eq!((cards(&g, 0), graves(&g, 0)), (1, 1));
    let lib_ = g.players[0].library.len();
    chapter(&mut g, saga, 3);
    assert!(g.players[0].library.len() >= lib_ - 1);
}

#[test]
fn set_phasers_to() {
    let mut g = pod(2);
    let (bear, giant) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant()));
    mode(&mut g, catalog::set_phasers_to(), &[perm(bear)], 0);
    assert!(tapped(&g, bear) && count(&g, bear, CounterType::Stun) == 1);
    let id = hand(&mut g, 0, catalog::set_phasers_to());
    assert!(!cast_x(&mut g, id, &[perm(giant)], None, Some(1)));
    g.active_player_idx = 1;
    assert!(attack(&mut g, giant, 0) && cast_x(&mut g, id, &[perm(giant)], None, Some(1)));
    settle(&mut g);
    assert!(!on_board(&g, giant));
}

#[test]
fn scapegoat() {
    let mut g = pod(2);
    let ids = [catalog::memnite(), catalog::grizzly_bears(), catalog::craw_wurm()].map(|d| ready(&mut g, 0, d));
    cast(&mut g, catalog::scapegoat(), &[perm(ids[1]), perm(ids[2])]);
    assert!(in_graveyard(&g, 0, ids[0]) && in_hand(&g, 0, ids[1]) && in_hand(&g, 0, ids[2]));
}

/// "Choose one": the modes each reach what they say and nothing else.
#[test]
fn modes_that_say_what_they_hit() {
    let mut g = pod(2);
    let bird = ready(&mut g, 1, catalog::air_elemental());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let card = hand(&mut g, 0, catalog::thunderbolt());
    assert!(!cast_x(&mut g, card, &[perm(wurm)], None, Some(1)));
    assert!(cast_x(&mut g, card, &[FOE], None, Some(0)) && life(&g, 1) == 17);
    mode(&mut g, catalog::thunderbolt(), &[perm(bird)], 1);
    settle(&mut g);
    assert!(!on_board(&g, bird));
    let ring = ready(&mut g, 1, catalog::sol_ring());
    mode(&mut g, catalog::shredded_sails(), &[perm(ring)], 0);
    mode(&mut g, catalog::shatter_the_source(), &[perm(wurm)], 0);
    settle(&mut g);
    assert!(!on_board(&g, ring) && !on_board(&g, wurm));
    let prop = ready(&mut g, 1, catalog::propaganda());
    mode(&mut g, catalog::unforgiving_aim(), &[perm(prop)], 1);
    mode(&mut g, catalog::unforgiving_aim(), &[], 2);
    assert!(!on_board(&g, prop) && tokens(&g, 0).len() == 1);
    let prop = ready(&mut g, 1, catalog::propaganda());
    mode(&mut g, catalog::trevas_charm(), &[perm(prop)], 0);
    assert!(!on_board(&g, prop));
}

/// CR 702.149 (intensity): each cast leaves the rest of them stronger.
#[test]
fn static_discharge() {
    let mut g = pod(2);
    let second = hand(&mut g, 0, catalog::static_discharge());
    cast(&mut g, catalog::static_discharge(), &[FOE]);
    assert_eq!(life(&g, 1), 17);
    assert!(cast_x(&mut g, second, &[FOE], None, None));
    assert_eq!(life(&g, 1), 13);
}

#[test]
fn seed_guardian() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::seed_guardian());
    for _ in 0..2 {
        bury(&mut g, 0, catalog::memnite());
    }
    destroy(&mut g, id);
    assert_eq!(pt(&g, tokens(&g, 0)[0]), (3, 3));
}

/// "You may return an Island rather than pay", "exile a green card", "exile two white cards".
#[test]
fn paid_another_way() {
    let mut g = pod(2);
    let (isle, wurm) = (ready(&mut g, 0, catalog::island()), ready(&mut g, 1, catalog::craw_wurm()));
    let pay = |g: &mut GameState, def: CardDefinition, pitch: Option<CardId>, target: Option<Target>| {
        let (name, card_id) = (def.name, hand(g, 0, def));
        g.players[0].mana_pool = Default::default();
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpellAlternative { card_id, pitch_card: pitch, target, additional_targets: vec![], mode: None, x_value: None }).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        drain_stack(g);
        card_id
    };
    script(&mut g, [yes()]);
    pay(&mut g, catalog::tidal_bore(), None, Some(perm(wurm)));
    assert!(in_hand(&g, 0, isle) && tapped(&g, wurm), "{}", asked(&g));
    let green = hand(&mut g, 0, catalog::grizzly_bears());
    let dryad = pay(&mut g, catalog::vine_dryad(), Some(green), None);
    assert!(on_board(&g, dryad) && exiled(&g, green));
    let whites = [hand(&mut g, 0, catalog::serra_angel()), hand(&mut g, 0, catalog::savannah_lions())];
    pay(&mut g, catalog::sunscour(), Some(whites[0]), None);
    assert!(whites.iter().all(|&w| exiled(&g, w)) && !on_board(&g, wurm) && !on_board(&g, dryad));
}

#[test]
fn vaultguard_trooper() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::vaultguard_trooper());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    hand(&mut g, 0, catalog::forest());
    g.battlefield_find_mut(id).unwrap().tapped = true;
    script(&mut g, [yes()]);
    end_step(&mut g, 0);
    assert_eq!(graves(&g, 0), 0);
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    script(&mut g, [yes()]);
    end_step(&mut g, 0);
    assert_eq!((graves(&g, 0), cards(&g, 0)), (1, 2));
}

#[test]
fn sleep_paralysis() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::sleep_paralysis(), &[perm(bear)]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, bear));
}

#[test]
fn super_villain_lockup() {
    let mut g = pod(2);
    let (bear, wurm) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm()));
    g.battlefield_find_mut(wurm).unwrap().tapped = true;
    let id = enters(&mut g, 0, catalog::super_villain_lockup());
    assert!(exiled(&g, wurm) && on_board(&g, bear));
    destroy(&mut g, id);
    assert!(on_board(&g, wurm) && !tapped(&g, wurm));
}

/// The first spell or ability aimed at it each turn is countered, and only the first.
#[test]
fn shimmering_glasskite() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::shimmering_glasskite());
    bolt(&mut g, 1, perm(id));
    assert!(on_board(&g, id) && hurt(&g, id) == 0);
    bolt(&mut g, 1, perm(id));
    settle(&mut g);
    assert!(!on_board(&g, id));
}

/// Artifacts and an enchantment that get up for the turn.
#[test]
fn things_that_get_up() {
    for (def, index, size, kind) in [
        (catalog::thunder_totem(), 1, (2, 2), CreatureType::Spirit),
        (catalog::silumgar_monument(), 1, (4, 4), CreatureType::Dragon),
        (catalog::simic_keyrune(), 1, (2, 3), CreatureType::Crab),
        (catalog::selesnya_keyrune(), 1, (3, 3), CreatureType::Wolf),
        (catalog::still_life(), 0, (4, 3), CreatureType::Centaur),
    ] {
        let mut g = pod(2);
        let name = def.name;
        let id = ready(&mut g, 0, def);
        let last = g.battlefield_find(id).unwrap().definition.activated_abilities.len() - 1;
        assert!(activate(&mut g, id, last.max(index), &[]), "{name}");
        assert_eq!(pt(&g, id), size, "{name}");
        assert_eq!(g.computed_permanent(id).unwrap().subtypes().creature_types.to_vec(), [kind], "{name}");
        until(&mut g, 1, TurnStep::Upkeep);
        assert!(!is_type(&g, id, CardType::Creature), "{name}");
    }
}

#[test]
fn thundering_sparkmage() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    for def in [catalog::soul_warden(), catalog::youthful_knight()] {
        ready(&mut g, 0, def);
    }
    // A Wizard and a Cleric; a Knight is no Warrior.
    enters(&mut g, 0, catalog::thundering_sparkmage());
    assert_eq!(hurt(&g, giant), 2);
}

#[test]
fn wild_wasteland() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::wild_wasteland());
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!((cards(&g, 0), g.exile.len()), (0, 2));
    let land = g.exile[0].id;
    assert!(g.perform_action(GameAction::PlayLand(land)).is_ok());
}

#[test]
fn scents() {
    let mut g = pod(2);
    let blues = [hand(&mut g, 0, catalog::opt()), hand(&mut g, 0, catalog::divination())];
    let spell = announce(&mut g, 1, catalog::lightning_bolt(), &[ME]);
    g.players[1].mana_pool = Default::default();
    g.players[1].mana_pool.add_colorless(1);
    script(&mut g, [picks(&blues)]);
    cast(&mut g, catalog::scent_of_brine(), &[perm(spell)]);
    assert!(in_graveyard(&g, 1, spell) && life(&g, 0) == 20, "{}", asked(&g));
    let whites = [hand(&mut g, 0, catalog::savannah_lions()), hand(&mut g, 0, catalog::serra_angel())];
    script(&mut g, [picks(&whites)]);
    cast(&mut g, catalog::scent_of_jasmine(), &[]);
    assert_eq!(life(&g, 0), 24, "{}", asked(&g));
}

#[test]
fn witchs_mark() {
    let mut g = pod(2);
    let (bear, land) = (ready(&mut g, 0, catalog::grizzly_bears()), hand(&mut g, 0, catalog::forest()));
    script(&mut g, [yes(), DecisionAnswer::Discard(vec![land])]);
    cast(&mut g, catalog::witchs_mark(), &[perm(bear)]);
    assert!(cards(&g, 0) == 2 && pt(&g, bear) == (3, 3), "{}", asked(&g));
}

#[test]
fn sin_collector() {
    let mut g = pod(2);
    let ids = [hand(&mut g, 1, catalog::craw_wurm()), hand(&mut g, 1, catalog::opt())];
    enters(&mut g, 0, catalog::sin_collector());
    assert!(exiled(&g, ids[1]) && in_hand(&g, 1, ids[0]));
}

/// CR 614.12: a Lair that returns a land, or is sacrificed.
#[test]
fn trevas_ruins() {
    let mut g = pod(2);
    let forest = ready(&mut g, 0, catalog::forest());
    let id = hand(&mut g, 0, catalog::trevas_ruins());
    script(&mut g, [yes(), picks(&[forest])]);
    g.perform_action(GameAction::PlayLand(id)).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, id) && in_hand(&g, 0, forest), "{}", asked(&g));
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::trevas_ruins());
    g.perform_action(GameAction::PlayLand(id)).unwrap();
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, id));
}

#[test]
fn tiller_engine() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::tiller_engine());
    script(&mut g, [DecisionAnswer::Mode(0)]);
    let id = hand(&mut g, 0, catalog::vivid_marsh());
    g.perform_action(GameAction::PlayLand(id)).unwrap();
    drain_stack(&mut g);
    assert!(!tapped(&g, id), "{}", asked(&g));
}

#[test]
fn shades_breath() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::shades_breath(), &[]);
    assert_eq!(g.computed_permanent(bear).unwrap().subtypes().creature_types.to_vec(), [CreatureType::Shade]);
    assert!(activate(&mut g, bear, 0, &[]) && activate(&mut g, bear, 0, &[]) && pt(&g, bear) == (4, 4));
}

#[test]
fn umezawas_charm() {
    let mut g = pod(2);
    let (rat, bear) = (ready(&mut g, 1, catalog::memnite()), ready(&mut g, 0, catalog::grizzly_bears()));
    mode(&mut g, catalog::umezawas_charm(), &[perm(bear)], 0);
    mode(&mut g, catalog::umezawas_charm(), &[perm(rat)], 1);
    mode(&mut g, catalog::umezawas_charm(), &[], 2);
    settle(&mut g);
    assert!(pt(&g, bear) == (4, 4) && !on_board(&g, rat) && life(&g, 0) == 22);
}

/// "The next 1 damage … is dealt to … instead" (CR 614.9), on you, a creature or any target.
#[test]
fn damage_sent_elsewhere() {
    for (def, own) in [(catalog::spirit_en_kor(), true), (catalog::warrior_en_kor(), true), (catalog::zealous_inquisitor(), false)] {
        let mut g = pod(2);
        let name = def.name;
        let id = ready(&mut g, 0, def);
        let to = ready(&mut g, usize::from(!own), catalog::craw_wurm());
        assert!(activate(&mut g, id, 0, &[perm(to)]), "{name}");
        bolt(&mut g, 1, perm(id));
        assert_eq!(hurt(&g, to), 1, "{name}");
        assert!(in_graveyard(&g, 0, id), "{name}: two still killed it");
    }
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let ward = cast(&mut g, catalog::ward_of_piety(), &[perm(wurm)]);
    assert!(activate(&mut g, ward, 0, &[FOE]));
    bolt(&mut g, 1, perm(wurm));
    assert_eq!((hurt(&g, wurm), life(&g, 1)), (2, 19));
    let mut g = pod(2);
    let (duty, legend) = (ready(&mut g, 0, catalog::vassals_duty()), ready(&mut g, 0, catalog::the_tenth_doctor()));
    assert!(activate(&mut g, duty, 0, &[perm(legend)]));
    bolt(&mut g, 1, perm(legend));
    assert_eq!((hurt(&g, legend), life(&g, 0)), (2, 19));
}

#[test]
fn surrak_dragonclaw() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::surrak_dragonclaw()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(has(&g, bear, Keyword::Trample) && !has(&g, id, Keyword::Trample));
    let wurm = announce(&mut g, 0, catalog::craw_wurm(), &[]);
    cast_by(&mut g, 1, catalog::counterspell(), &[perm(wurm)]);
    assert!(on_board(&g, wurm));
}

#[test]
fn spellbreaker_behemoth() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::spellbreaker_behemoth());
    for (def, lives) in [(catalog::craw_wurm(), true), (catalog::grizzly_bears(), false)] {
        let spell = announce(&mut g, 0, def, &[]);
        cast_by(&mut g, 1, catalog::counterspell(), &[perm(spell)]);
        assert_eq!(on_board(&g, spell), lives);
    }
}

/// "If a creature dealt damage this way would die this turn, exile it instead."
#[test]
fn yamabushis_fires() {
    let mut g = pod(2);
    let (rat, bear) = (ready(&mut g, 1, catalog::memnite()), ready(&mut g, 1, catalog::grizzly_bears()));
    cast(&mut g, catalog::yamabushis_storm(), &[]);
    settle(&mut g);
    assert!(exiled(&g, rat) && on_board(&g, bear));
    cast(&mut g, catalog::yamabushis_flame(), &[perm(bear)]);
    settle(&mut g);
    assert!(exiled(&g, bear));
}

#[test]
fn tilonallis_skinshifter() {
    let mut g = pod(2);
    let (id, wurm) = (ready(&mut g, 0, catalog::tilonallis_skinshifter()), ready(&mut g, 0, catalog::craw_wurm()));
    script(&mut g, [yes()]);
    assert!(attack_all(&mut g, &[(id, 1), (wurm, 1)]));
    assert_eq!((name(&g, id), pt(&g, id)), ("Craw Wurm", (6, 4)));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(name(&g, id), "Tilonalli's Skinshifter");
}

#[test]
fn shields_that_prevent() {
    let mut g = pod(2);
    let (archer, bear) = (ready(&mut g, 0, catalog::samite_archer()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(activate(&mut g, archer, 0, &[ME]));
    bolt(&mut g, 1, ME);
    assert_eq!(life(&g, 0), 18);
    let sanctuary = ready(&mut g, 1, catalog::samite_sanctuary());
    for _ in 0..2 {
        assert!(activate(&mut g, sanctuary, 0, &[perm(bear)]), "any player may");
    }
    bolt(&mut g, 1, perm(bear));
    assert_eq!(hurt(&g, bear), 1);
    let heretic = ready(&mut g, 0, catalog::soldevi_heretic());
    let before = cards(&g, 1);
    script(&mut g, [yes()]);
    assert!(activate(&mut g, heretic, 0, &[perm(archer), FOE]));
    assert_eq!(cards(&g, 1), before + 1, "{}", asked(&g));
}

#[test]
fn weird_harvest() {
    let mut g = pod(2);
    let mine = [lib(&mut g, 0, catalog::craw_wurm()), lib(&mut g, 0, catalog::memnite())];
    let id = hand(&mut g, 0, catalog::weird_harvest());
    script(&mut g, mine.map(|m| DecisionAnswer::Search(Some(m))));
    assert!(cast_x(&mut g, id, &[], Some(2), None));
    assert!(mine.iter().all(|&m| in_hand(&g, 0, m)), "{}", asked(&g));
}

#[test]
fn spiral_into_solitude() {
    let mut g = pod(2);
    let (foe, mine) = (ready(&mut g, 1, catalog::craw_wurm()), ready(&mut g, 0, catalog::grizzly_bears()));
    let id = cast(&mut g, catalog::spiral_into_solitude(), &[perm(foe)]);
    g.active_player_idx = 1;
    assert!(!attack(&mut g.clone(), foe, 0));
    g.active_player_idx = 0;
    assert!(activate(&mut g, id, 0, &[]) && exiled(&g, foe) && pt(&g, mine) == (1, 1));
}

#[test]
fn storied_veteran() {
    let mut g = pod(2);
    let id = bury(&mut g, 0, catalog::storied_veteran());
    flood(&mut g, 0);
    let act = |card_id| GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };
    let act2 = |card_id| GameAction::CastFlashback { card_id, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(act(id)).is_ok() || g.perform_action(act2(id)).is_ok());
    drain_stack(&mut g);
    assert_eq!(count(&g, id, CounterType::Finality), 1);
}

/// Each player's color, and whatever isn't only that goes.
#[test]
fn selective_obliteration() {
    let mut g = pod(2);
    let (elf, gold, ring) = (ready(&mut g, 0, catalog::llanowar_elves()), ready(&mut g, 0, catalog::shinechaser()), ready(&mut g, 0, catalog::sol_ring()));
    let (lion, bear) = (ready(&mut g, 1, catalog::savannah_lions()), ready(&mut g, 1, catalog::grizzly_bears()));
    script(&mut g, [DecisionAnswer::Color(Color::Green), DecisionAnswer::Color(Color::White)]);
    cast(&mut g, catalog::selective_obliteration(), &[]);
    assert_eq!([elf, gold, ring, lion, bear].map(|i| on_board(&g, i)), [true, false, true, true, false], "{}", asked(&g));
}

/// Damage or size read off a count.
#[test]
fn counted_effects() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    bury(&mut g, 0, catalog::opt());
    bury(&mut g, 0, catalog::divination());
    cast(&mut g, catalog::spite_of_mogis(), &[perm(wurm)]);
    assert_eq!(hurt(&g, wurm), 2);
    bury(&mut g, 0, catalog::sol_ring());
    bury(&mut g, 0, catalog::memnite());
    cast(&mut g, catalog::scrapyard_salvo(), &[FOE]);
    assert_eq!(life(&g, 1), 18);
    ready(&mut g, 0, catalog::mountain());
    cast(&mut g, catalog::seismic_strike(), &[perm(wurm)]);
    assert_eq!(hurt(&g, wurm), 3);
    ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::war_report(), &[]);
    assert_eq!(life(&g, 0), 22);
    cast(&mut g, catalog::ultimate_alliance(), &[perm(wurm)]);
    settle(&mut g);
    assert!(!on_board(&g, wurm));
}

#[test]
fn thundering_djinn() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::thundering_djinn());
    draws(&mut g, 0, 3);
    script(&mut g, [DecisionAnswer::Target(FOE)]);
    assert!(attack(&mut g, id, 1));
    combat(&mut g);
    assert_eq!(life(&g, 1), 14);
}

/// "You choose a … card from it": the hand revealed, and only that kind taken.
#[test]
fn taken_from_a_hand() {
    for (def, taken, spared, exile) in [
        (catalog::toll_of_the_invasion(), catalog::opt(), catalog::forest(), false),
        (catalog::the_torment_of_gollum(), catalog::opt(), catalog::forest(), false),
        (catalog::transgress_the_mind(), catalog::craw_wurm(), catalog::grizzly_bears(), true),
        (catalog::shattered_dreams(), catalog::sol_ring(), catalog::grizzly_bears(), false),
    ] {
        let mut g = pod(2);
        let name = def.name;
        let (a, b) = (hand(&mut g, 1, taken), hand(&mut g, 1, spared));
        cast(&mut g, def, &[FOE]);
        assert!(in_hand(&g, 1, b) && if exile { exiled(&g, a) } else { in_graveyard(&g, 1, a) }, "{name}");
        let army = tokens(&g, 0).first().map_or(0, |&t| pt(&g, t).0);
        assert_eq!(army, match name { "Toll of the Invasion" => 1, "The Torment of Gollum" => 2, _ => 0 }, "{name}");
    }
}

#[test]
fn warden_of_the_woods() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::warden_of_the_woods());
    cast(&mut g, catalog::shell_shield(), &[perm(id)]);
    assert_eq!(cards(&g, 0), 0);
    script(&mut g, [yes()]);
    bolt(&mut g, 1, perm(id));
    assert_eq!(cards(&g, 0), 2);
}

#[test]
fn shapers_sanctuary() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::shapers_sanctuary());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes()]);
    bolt(&mut g, 1, perm(wurm));
    assert_eq!(cards(&g, 0), 1);
}

/// CR 702.116: myriad, sorceries at instant speed, {1} less.
#[test]
fn wizards_of_thay() {
    let mut g = pod(4);
    let id = ready(&mut g, 0, catalog::wizards_of_thay());
    assert!(attack(&mut g, id, 1));
    assert_eq!(named(&g, "Wizards of Thay"), 3);
    let card_id = hand(&mut g, 0, catalog::divination());
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
}

#[test]
fn thunderous_might() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::thunderous_might(), &[perm(bear)]);
    assert!(attack(&mut g, bear, 1) && pt(&g, bear) == (3, 2));
}

#[test]
fn kicked_emissaries() {
    for (def, mine) in [(catalog::shivan_emissary(), catalog::grizzly_bears()), (catalog::verduran_emissary(), catalog::sol_ring())] {
        for kick in [false, true] {
            let mut g = pod(2);
            let name = def.name;
            let foe = ready(&mut g, 1, mine.clone());
            let card_id = hand(&mut g, 0, def.clone());
            flood(&mut g, 0);
            let act = if kick {
                GameAction::CastSpellKicked { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }
            } else {
                GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }
            };
            g.perform_action(act).unwrap();
            drain_stack(&mut g);
            assert_eq!(on_board(&g, foe), !kick, "{name}");
        }
    }
}

#[test]
fn thran_forge() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::thran_forge()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(activate(&mut g, id, 0, &[perm(bear)]));
    assert!(pt(&g, bear) == (3, 2) && is_type(&g, bear, CardType::Artifact) && !activate(&mut g, id, 0, &[perm(bear)]));
}

#[test]
fn warchanter_skald() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::warchanter_skald());
    let mut h = g.clone();
    assert!(attack(&mut h, id, 1) && tokens(&h, 0).is_empty());
    let axe = ready(&mut g, 0, catalog::bonesplitter());
    assert!(equip(&mut g, axe, id) && attack(&mut g, id, 1));
    assert_eq!(tokens(&g, 0).len(), 1);
}

#[test]
fn urborg_phantom() {
    let mut g = pod(2);
    let (id, giant) = (ready(&mut g, 0, catalog::urborg_phantom()), ready(&mut g, 1, catalog::hill_giant()));
    assert!(activate(&mut g, id, 0, &[]));
    fight_out(&mut g, &[(id, 1)], &[(giant, id)]);
    assert!(on_board(&g, id) && hurt(&g, giant) == 0);
}

#[test]
fn viridian_lorebearers() {
    let mut g = pod(3);
    let (id, bear) = (ready(&mut g, 0, catalog::viridian_lorebearers()), ready(&mut g, 0, catalog::grizzly_bears()));
    ready(&mut g, 0, catalog::sol_ring());
    for seat in 1..3 {
        ready(&mut g, seat, catalog::sol_ring());
    }
    assert!(activate(&mut g, id, 0, &[perm(bear)]) && pt(&g, bear) == (4, 4));
}

/// "Any player may activate this ability."
#[test]
fn mongers() {
    let mut g = pod(3);
    let (squall, bird) = (ready(&mut g, 1, catalog::squallmonger()), ready(&mut g, 2, catalog::air_elemental()));
    assert!(activate(&mut g, squall, 0, &[]));
    assert_eq!(([0, 1, 2].map(|s| life(&g, s)), hurt(&g, bird), hurt(&g, squall)), ([19; 3], 1, 0));
    let scandal = ready(&mut g, 1, catalog::scandalmonger());
    hand(&mut g, 2, catalog::forest());
    assert!(activate(&mut g, scandal, 0, &[Target::Player(2)]) && cards(&g, 2) == 0);
    hand(&mut g, 0, catalog::forest());
    assert!(!activate_by(&mut g, 2, scandal, 0, &[ME]), "only as a sorcery");
}

#[test]
fn thriving_lands() {
    for (def, own) in [(catalog::thriving_moor(), Color::Black), (catalog::thriving_bluff(), Color::Red)] {
        let mut g = pod(2);
        let name = def.name;
        let id = hand(&mut g, 0, def);
        script(&mut g, [DecisionAnswer::Color(Color::White)]);
        g.perform_action(GameAction::PlayLand(id)).unwrap();
        drain_stack(&mut g);
        assert!(tapped(&g, id), "{name}");
        let made: Vec<Color> = [Color::White, own]
            .into_iter()
            .filter(|&c| {
                (0..3).any(|index| {
                    let mut h = g.clone();
                    fresh(&mut h, id);
                    script(&mut h, [DecisionAnswer::Color(c)]);
                    let act = GameAction::ActivateAbility { card_id: id, ability_index: index, target: None, additional_targets: vec![], x_value: None, mode: None };
                    h.perform_action(act).is_ok() && h.players[0].mana_pool.amount(c) == 1
                })
            })
            .collect();
        assert_eq!(made, [Color::White, own], "{name}");
    }
}

#[test]
fn skewer_slinger() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::skewer_slinger()), ready(&mut g, 1, catalog::grizzly_bears()));
    assert!(attack(&mut g, id, 1) && block(&mut g, &[(bear, id)]) && hurt(&g, bear) == 1);
}

#[test]
fn soilshaper() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::soilshaper());
    let land = ready(&mut g, 0, catalog::forest());
    cast(&mut g, catalog::reach_through_mists(), &[]);
    assert!(pt(&g, land) == (3, 3) && is_type(&g, land, CardType::Land));
}

#[test]
fn sorcerers_broom() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::sorcerers_broom());
    let sphere = ready(&mut g, 0, catalog::voyager_staff());
    script(&mut g, [yes()]);
    assert!(activate(&mut g, sphere, 0, &[perm(id)]));
    assert!(named(&g, "Sorcerer's Broom") >= 1 && tokens(&g, 0).len() == 1, "{}", asked(&g));
}

#[test]
fn suppression_bonds() {
    let mut g = pod(2);
    let (elf, land) = (ready(&mut g, 1, catalog::llanowar_elves()), ready(&mut g, 1, catalog::forest()));
    assert!(!legal(&g, catalog::suppression_bonds(), &[perm(land)]));
    cast(&mut g, catalog::suppression_bonds(), &[perm(elf)]);
    assert!(!activate_by(&mut g, 1, elf, 0, &[]));
}

#[test]
fn thelonite_druid() {
    let mut g = pod(2);
    let (id, forest, isle) = (ready(&mut g, 0, catalog::thelonite_druid()), ready(&mut g, 0, catalog::forest()), ready(&mut g, 0, catalog::island()));
    ready(&mut g, 0, catalog::memnite());
    assert!(activate(&mut g, id, 0, &[]));
    assert!(pt(&g, forest) == (2, 3) && !is_type(&g, isle, CardType::Creature));
}

#[test]
fn symmetry_matrix() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::symmetry_matrix());
    for (def, drawn) in [(catalog::craw_wurm(), 0), (catalog::grizzly_bears(), 1)] {
        flood(&mut g, 0);
        script(&mut g, [yes()]);
        enters(&mut g, 0, def);
        assert_eq!(cards(&g, 0), drawn);
    }
}

/// CR 601.2d: "divided as you choose among any number of targets".
#[test]
fn divided_damage() {
    let mut g = pod(2);
    let (rat, giant) = (ready(&mut g, 1, catalog::memnite()), ready(&mut g, 1, catalog::hill_giant()));
    script(&mut g, [DecisionAnswer::DamageDivision(vec![1, 3])]);
    cast(&mut g, catalog::violent_eruption(), &[perm(rat), perm(giant)]);
    settle(&mut g);
    assert!(!on_board(&g, rat) && !on_board(&g, giant), "{}", asked(&g));
    let (wurm, foe) = (ready(&mut g, 1, catalog::craw_wurm()), FOE);
    script(&mut g, [DecisionAnswer::DamageDivision(vec![4, 2])]);
    cast(&mut g, catalog::volley_of_boulders(), &[perm(wurm), foe]);
    settle(&mut g);
    assert!(!on_board(&g, wurm) && life(&g, 1) == 18, "{}", asked(&g));
}

#[test]
fn suntail_squadron() {
    let mut g = pod(2);
    for _ in 0..3 {
        hand(&mut g, 0, catalog::forest());
    }
    cast(&mut g, catalog::suntail_squadron(), &[]);
    assert_eq!(cards(&g, 0), 7);
}

#[test]
fn tui_and_la_moon_and_ocean() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::tui_and_la_moon_and_ocean());
    assert!(attack(&mut g, id, 1) && cards(&g, 0) == 1);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(pt(&g, id), (4, 4));
}

#[test]
fn sacred_rites() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let ids = [hand(&mut g, 0, catalog::forest()), hand(&mut g, 0, catalog::forest()), hand(&mut g, 0, catalog::opt())];
    script(&mut g, [DecisionAnswer::Discard(ids[..2].to_vec())]);
    cast(&mut g, catalog::sacred_rites(), &[]);
    assert_eq!((pt(&g, bear), cards(&g, 0)), ((2, 4), 1), "{}", asked(&g));
}

#[test]
fn transguild_promenade() {
    for (mana, stays) in [(1, true), (0, false)] {
        let mut g = pod(2);
        let id = hand(&mut g, 0, catalog::transguild_promenade());
        g.players[0].mana_pool.add_colorless(mana);
        g.perform_action(GameAction::PlayLand(id)).unwrap();
        drain_stack(&mut g);
        assert_eq!(on_board(&g, id), stays);
    }
}

/// The Vows: bigger, and never at you.
#[test]
fn vows() {
    for (def, keyword) in [(catalog::vow_of_torment(), Keyword::Menace), (catalog::vow_of_flight(), Keyword::Flying)] {
        let mut g = pod(3);
        let name = def.name;
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        cast(&mut g, def, &[perm(bear)]);
        g.active_player_idx = 1;
        assert!(pt(&g, bear) == (4, 4) && has(&g, bear, keyword), "{name}");
        assert!(!attack(&mut g.clone(), bear, 0) && attack(&mut g, bear, 2), "{name}");
    }
}

/// Counterspells with a price.
#[test]
fn counters_unless_paid() {
    for (def, price) in [(catalog::spell_rupture(), 6), (catalog::spell_stutter(), 2)] {
        for (mana, countered) in [(price - 1, true), (price, false)] {
            let mut g = pod(2);
            let name = def.name;
            ready(&mut g, 0, catalog::craw_wurm());
            let spell = announce(&mut g, 1, catalog::lightning_bolt(), &[ME]);
            g.players[1].mana_pool = Default::default();
            g.players[1].mana_pool.add_colorless(mana);
            cast(&mut g, def.clone(), &[perm(spell)]);
            assert_eq!(life(&g, 0) == 20, countered, "{name} with {mana}");
        }
    }
    let mut g = pod(2);
    ready(&mut g, 0, catalog::island());
    let id = ready(&mut g, 0, catalog::soratami_savant());
    let spell = announce(&mut g, 1, catalog::lightning_bolt(), &[ME]);
    g.players[1].mana_pool = Default::default();
    assert!(activate(&mut g, id, 0, &[perm(spell)]) && in_graveyard(&g, 1, spell) && life(&g, 0) == 20);
}

#[test]
fn shivan_fire() {
    let mut g = pod(2);
    let (giant, card_id) = (ready(&mut g, 1, catalog::hill_giant()), hand(&mut g, 0, catalog::shivan_fire()));
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellKicked { card_id, target: Some(perm(giant)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    settle(&mut g);
    assert!(!on_board(&g, giant));
}

#[test]
fn sparkmages_gambit() {
    let mut g = pod(2);
    let foes = [ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant())];
    let mine = ready(&mut g, 0, catalog::memnite());
    cast(&mut g, catalog::sparkmages_gambit(), &foes.map(perm));
    assert_eq!(foes.map(|f| hurt(&g, f)), [1, 1]);
    assert!(attack(&mut g, mine, 1) && foes.iter().all(|&f| !block(&mut g.clone(), &[(f, mine)])));
}

#[test]
fn zhuge_jin_wu_strategist() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::zhuge_jin_wu_strategist()), ready(&mut g, 0, catalog::grizzly_bears()));
    let mut h = g.clone();
    assert!(attack(&mut h, bear, 1) && !activate(&mut h, id, 0, &[perm(bear)]));
    let mut h = g.clone();
    h.active_player_idx = 1;
    assert!(!activate(&mut h, id, 0, &[perm(bear)]));
    assert!(activate(&mut g, id, 0, &[perm(bear)]) && has(&g, bear, Keyword::Unblockable));
}

#[test]
fn wall_of_putrid_flesh() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::wall_of_putrid_flesh()), ready(&mut g, 1, catalog::craw_wurm()));
    cast_by(&mut g, 1, catalog::super_speed(), &[perm(bear)]);
    g.active_player_idx = 1;
    fight_out(&mut g, &[(bear, 0)], &[(id, bear)]);
    assert!(on_board(&g, id) && hurt(&g, id) == 0);
    assert!(!may_cast(&g, 1, catalog::path_to_exile(), &[perm(id)]));
}

#[test]
fn venomous_dragonfly() {
    let mut g = pod(2);
    let (id, bird) = (ready(&mut g, 0, catalog::venomous_dragonfly()), ready(&mut g, 1, catalog::air_elemental()));
    assert!(attack(&mut g, id, 1) && block(&mut g, &[(bird, id)]) && on_board(&g, bird));
    combat(&mut g);
    assert!(!on_board(&g, bird));
}

#[test]
fn shadowheart_dark_justiciar() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::shadowheart_dark_justiciar());
    ready(&mut g, 0, catalog::craw_wurm());
    assert!(activate(&mut g, id, 0, &[]) && cards(&g, 0) == 6);
}

#[test]
fn silumgar_spell_eater() {
    let mut g = pod(2);
    let card_id = hand(&mut g, 0, catalog::silumgar_spell_eater());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFaceDown { card_id }).unwrap();
    drain_stack(&mut g);
    let spell = announce(&mut g, 1, catalog::lightning_bolt(), &[ME]);
    g.players[1].mana_pool = Default::default();
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::TurnFaceUp { card_id }).unwrap();
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 1, spell) && life(&g, 0) == 20 && pt(&g, card_id) == (3, 4));
}

#[test]
fn sarkhans_scorn() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    cast(&mut g, catalog::sarkhans_scorn(), &[perm(wurm)]);
    assert_eq!(hurt(&g, wurm), 2, "the first turn and this one");
}

#[test]
fn tezzerets_simulacrum() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::tezzerets_simulacrum());
    assert!(activate(&mut g, id, 0, &[FOE]) && life(&g, 1) == 19);
    walker(&mut g, 0, catalog::tezzeret_the_seeker(), 4);
    fresh(&mut g, id);
    assert!(activate(&mut g, id, 0, &[FOE]) && life(&g, 1) == 16);
}

#[test]
fn tropical_storm() {
    let mut g = pod(2);
    let (bird, blue, bear) = (ready(&mut g, 1, catalog::air_elemental()), ready(&mut g, 1, catalog::merfolk_looter()), ready(&mut g, 1, catalog::grizzly_bears()));
    let id = hand(&mut g, 0, catalog::tropical_storm());
    assert!(cast_x(&mut g, id, &[], Some(2), None));
    assert_eq!((hurt(&g, bird), hurt(&g, bear), in_graveyard(&g, 1, blue) || hurt(&g, blue) == 1), (3, 0, true));
}

#[test]
fn songstitcher() {
    let mut g = pod(2);
    let (id, bird, bear) = (ready(&mut g, 0, catalog::songstitcher()), ready(&mut g, 1, catalog::air_elemental()), ready(&mut g, 1, catalog::grizzly_bears()));
    g.active_player_idx = 1;
    assert!(attack_all(&mut g, &[(bird, 0), (bear, 0)]));
    assert!(!activate(&mut g, id, 0, &[perm(bear)]) && activate(&mut g, id, 0, &[perm(bird)]));
    combat(&mut g);
    assert_eq!(life(&g, 0), 18);
}

#[test]
fn tidings_of_war() {
    let mut g = pod(2);
    let card_id = cast(&mut g, catalog::tidings_of_war(), &[]);
    assert_eq!(pt(&g, tokens(&g, 0)[0]), (1, 1));
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFlashback { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, tokens(&g, 0)[0]), (4, 4));
}

#[test]
fn skyfire_phoenix() {
    let mut g = pod(2);
    let id = bury(&mut g, 0, catalog::skyfire_phoenix());
    cast(&mut g, catalog::opt(), &[]);
    assert!(!on_board(&g, id));
    let card_id = g.players[0].commanders[0];
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFromCommandZone { card_id, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None }).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, id));
}

#[test]
fn zoanthrope() {
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::zoanthrope());
    script(&mut g, [DecisionAnswer::Target(FOE)]);
    assert!(cast_x(&mut g, id, &[], Some(5), None));
    assert_eq!((pt(&g, id), cards(&g, 0), life(&g, 1)), ((5, 5), 1, 15), "{}", asked(&g));
}

#[test]
fn zulaport_enforcer() {
    let mut g = pod(2);
    let (id, foe) = (ready(&mut g, 0, catalog::zulaport_enforcer()), ready(&mut g, 1, catalog::hill_giant()));
    let mut sizes = vec![pt(&g, id)];
    for _ in 0..3 {
        assert!(activate(&mut g, id, 0, &[]));
        sizes.push(pt(&g, id));
    }
    assert_eq!(sizes, [(1, 1), (3, 3), (3, 3), (5, 5)]);
    assert!(attack(&mut g, id, 1) && !block(&mut g, &[(foe, id)]));
}

#[test]
fn shrewd_negotiation() {
    let mut g = pod(2);
    let (ring, wurm, bear) = (ready(&mut g, 0, catalog::sol_ring()), ready(&mut g, 1, catalog::craw_wurm()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(!legal(&g, catalog::shrewd_negotiation(), &[perm(bear), perm(wurm)]));
    cast(&mut g, catalog::shrewd_negotiation(), &[perm(ring), perm(wurm)]);
    assert_eq!((controller(&g, ring), controller(&g, wurm)), (1, 0));
}

#[test]
fn solfatara() {
    let mut g = pod(2);
    g.active_player_idx = 1;
    let land = hand(&mut g, 1, catalog::forest());
    cast_by(&mut g, 0, catalog::solfatara(), &[FOE]);
    g.priority.player_with_priority = 1;
    assert!(g.clone().perform_action(GameAction::PlayLand(land)).is_err());
    until(&mut g, 0, TurnStep::Upkeep);
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), 1);
}

#[test]
fn traitors_clutch() {
    let mut g = pod(2);
    let (bear, foe) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::memnite()));
    cast(&mut g, catalog::traitors_clutch(), &[perm(bear)]);
    assert!(pt(&g, bear) == (3, 2) && attack(&mut g, bear, 1) && !block(&mut g, &[(foe, bear)]));
    assert!(!legal(&g, catalog::doom_blade(), &[perm(bear)]));
}

#[test]
fn ugins_insight() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::craw_wurm());
    let before = g.players[0].library.len();
    cast(&mut g, catalog::ugins_insight(), &[]);
    assert_eq!((cards(&g, 0), g.players[0].library.len()), (3, before - 3));
}

#[test]
fn vengeful_dreams() {
    let mut g = pod(2);
    let foes = [ready(&mut g, 1, catalog::memnite()), ready(&mut g, 1, catalog::craw_wurm())];
    for _ in 0..2 {
        hand(&mut g, 0, catalog::forest());
    }
    g.active_player_idx = 1;
    assert!(attack_all(&mut g, &foes.map(|f| (f, 0))));
    let id = hand(&mut g, 0, catalog::vengeful_dreams());
    assert!(cast_x(&mut g, id, &foes.map(perm), Some(2), None));
    assert!(foes.iter().all(|&f| exiled(&g, f)) && graves(&g, 0) == 3);
}

#[test]
fn winds_of_change() {
    let mut g = pod(2);
    let mine = [hand(&mut g, 0, catalog::craw_wurm()), hand(&mut g, 0, catalog::craw_wurm())];
    hand(&mut g, 1, catalog::opt());
    let _ = mine;
    cast(&mut g, catalog::winds_of_change(), &[]);
    assert_eq!((cards(&g, 0), cards(&g, 1), g.players[0].library.len(), g.players[1].library.len()), (2, 1, 10, 10));
}

#[test]
fn saddle_of_the_cavalier() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::saddle_of_the_cavalier()), ready(&mut g, 0, catalog::grizzly_bears()));
    let foes = [ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::serra_angel())];
    assert!(equip(&mut g, id, bear) && attack(&mut g, bear, 1) && pt(&g, bear) == (5, 5));
    assert!(!block(&mut g.clone(), &[(foes[0], bear)]) && block(&mut g, &[(foes[1], bear)]));
}

#[test]
fn spiritual_sanctuary() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::spiritual_sanctuary());
    ready(&mut g, 1, catalog::plains());
    upkeep(&mut g, 0);
    upkeep(&mut g, 1);
    assert_eq!((life(&g, 0), life(&g, 1)), (20, 21));
}

/// CR 702.72 and 509.1b: champion a Kithkin, and block them all.
#[test]
fn thoughtweft_trio() {
    let mut g = pod(2);
    let kin = ready(&mut g, 0, catalog::goldmeadow_harrier());
    let id = enters(&mut g, 0, catalog::thoughtweft_trio());
    assert!(exiled(&g, kin) && on_board(&g, id));
    let foes: Vec<_> = (0..4).map(|_| ready(&mut g, 1, catalog::memnite())).collect();
    g.active_player_idx = 1;
    assert!(attack_all(&mut g, &foes.iter().map(|&f| (f, 0)).collect::<Vec<_>>()));
    assert!(block(&mut g, &foes.iter().map(|&f| (id, f)).collect::<Vec<_>>()));
}

#[test]
fn sway_of_illusion() {
    let mut g = pod(2);
    let ids = [ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant())];
    script(&mut g, [DecisionAnswer::Color(Color::Black)]);
    cast(&mut g, catalog::sway_of_illusion(), &ids.map(perm));
    assert!(ids.iter().all(|&i| !legal(&g, catalog::doom_blade(), &[perm(i)])) && cards(&g, 0) == 1);
}

#[test]
fn wellgabber_apothecary() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::wellgabber_apothecary()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(!activate(&mut g, id, 0, &[perm(id)]) && !activate(&mut g, id, 0, &[perm(bear)]));
    g.battlefield_find_mut(id).unwrap().tapped = true;
    assert!(activate(&mut g, id, 0, &[perm(id)]));
    bolt(&mut g, 1, perm(id));
    assert_eq!(hurt(&g, id), 0);
}

#[test]
fn stadium_vendors() {
    let mut g = pod(2);
    g.players[0].mana_pool = Default::default();
    enters(&mut g, 0, catalog::stadium_vendors());
    assert_eq!(g.players[0].mana_pool.floating() + g.players[1].mana_pool.floating(), 2);
}

#[test]
fn siren_of_the_silent_song() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::siren_of_the_silent_song());
    for seat in 1..3 {
        hand(&mut g, seat, catalog::forest());
    }
    g.battlefield_find_mut(id).unwrap().tapped = true;
    resolve(&mut g, &Effect::Untap { what: Selector::This, up_to: None }, id, 0);
    assert_eq!([1, 2].map(|s| (cards(&g, s), graves(&g, s))), [(0, 2), (0, 2)]);
}

#[test]
fn unstable_frontier() {
    let mut g = pod(2);
    let (id, land) = (ready(&mut g, 0, catalog::unstable_frontier()), ready(&mut g, 0, catalog::forest()));
    assert!(activate(&mut g, id, 1, &[perm(land)]), "{}", asked(&g));
    let types = g.computed_permanent(land).unwrap().subtypes().land_types.to_vec();
    assert_eq!(types.len(), 1);
}

#[test]
fn storm_sculptor() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [picks(&[bear])]);
    let id = enters(&mut g, 0, catalog::storm_sculptor());
    assert!(in_hand(&g, 0, bear) != in_hand(&g, 0, id));
}
