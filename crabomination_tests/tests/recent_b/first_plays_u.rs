//! Cards no test had ever played: names `s` to `z`, third part.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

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

fn mode(g: &mut GameState, def: CardDefinition, targets: &[Target], mode: usize) -> CardId {
    let (name, id) = (def.name, hand(g, 0, def));
    assert!(cast_x(g, id, targets, None, Some(mode)), "{name}");
    id
}

/// A mana ability of `id`, off no pool; what floats after.
fn tap_for(g: &mut GameState, id: CardId, index: usize) -> u32 {
    g.players[0].mana_pool = Default::default();
    g.priority.player_with_priority = 0;
    let act = GameAction::ActivateAbility { card_id: id, ability_index: index, target: None, additional_targets: vec![], x_value: None, mode: None };
    if g.perform_action(act).is_err() {
        return 0;
    }
    drain_stack(g);
    g.players[0].mana_pool.floating()
}

fn lose(g: &mut GameState, seat: usize, n: i32) {
    resolve(g, &Effect::LoseLife { who: Selector::You, amount: Value::Const(n) }, CardId(0), seat);
}

#[test]
fn samwise_the_stouthearted() {
    let mut g = pod(2);
    let old = bury(&mut g, 0, catalog::sol_ring());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    enters(&mut g, 0, catalog::samwise_the_stouthearted());
    assert!(in_hand(&g, 0, bear) && !in_hand(&g, 0, old) && g.players[0].ring_temptations == 1);
}

#[test]
fn wirefly_hive() {
    some_stream(|g| {
        let hive = ready(g, 0, catalog::wirefly_hive());
        let mut most = 0;
        for _ in 0..12 {
            g.battlefield_find_mut(hive).unwrap().tapped = false;
            let before = named(g, "Wirefly");
            assert!(activate(g, hive, 0, &[]));
            settle(g);
            let now = named(g, "Wirefly");
            assert!(now == before + 1 || now == 0);
            most = most.max(now);
        }
        most > 1 && on_board(g, hive)
    });
}

/// Mana spent under the mana value: three damage to whoever cast it.
#[test]
fn tokka_rahzar_terrible_twos() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::tokka_rahzar_terrible_twos());
    cast_by(&mut g, 1, catalog::opt(), &[]);
    assert_eq!(life(&g, 1), 20);
    let force = hand(&mut g, 0, catalog::force_of_will());
    let blue = hand(&mut g, 0, catalog::opt());
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(1)]);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellAlternative { card_id: force, pitch_card: Some(blue), target: Some(perm(bolt)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1)), (16, 20));
}

#[test]
fn you_come_to_a_river() {
    let mut g = pod(2);
    let (bear, wurm, foe) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm()), ready(&mut g, 1, catalog::memnite()));
    mode(&mut g, catalog::you_come_to_a_river(), &[perm(wurm)], 0);
    assert!(in_hand(&g, 1, wurm));
    mode(&mut g, catalog::you_come_to_a_river(), &[perm(bear)], 1);
    assert!(attack(&mut g, bear, 1) && !block(&mut g, &[(foe, bear)]) && pt(&g, bear) == (3, 2));
}

#[test]
fn somberwald_beastmaster() {
    let mut g = pod(2);
    let id = enters(&mut g, 0, catalog::somberwald_beastmaster());
    let kids = tokens(&g, 0);
    let mut sizes: Vec<_> = kids.iter().map(|&t| pt(&g, t)).collect();
    sizes.sort_unstable();
    assert_eq!(sizes, [(2, 2), (3, 3), (4, 4)]);
    assert!(kids.iter().all(|&t| has(&g, t, Keyword::Deathtouch)) && !has(&g, id, Keyword::Deathtouch));
}

#[test]
fn sally_sparrow() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sally_sparrow());
    let bears = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears())];
    destroy(&mut g, bears[0]);
    destroy(&mut g, bears[1]);
    assert_eq!(named(&g, "Clue"), 1);
    g.active_player_idx = 1;
    assert!(may_cast(&g, 0, catalog::craw_wurm(), &[]) && !may_cast(&g, 0, catalog::divination(), &[]));
}

#[test]
fn skullmane_baku() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::skullmane_baku());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    for _ in 0..3 {
        script(&mut g, [yes()]);
        cast(&mut g, catalog::reach_through_mists(), &[]);
    }
    assert_eq!(count(&g, id, CounterType::Ki), 3);
    assert!(activate_x(&mut g, id, 0, &[perm(wurm)], Some(2), None));
    assert_eq!((pt(&g, wurm), count(&g, id, CounterType::Ki)), ((4, 2), 1));
}

#[test]
fn vesuvan_mist() {
    let mut g = pod(2);
    let (bear, card_id) = (ready(&mut g, 1, catalog::grizzly_bears()), hand(&mut g, 0, catalog::vesuvan_mist()));
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellKicked { card_id, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(in_hand(&g, 1, bear) && g.players[0].hand[0].definition.name == "Grizzly Bears");
}

#[test]
fn the_night_of_the_doctor() {
    let mut g = pod(2);
    let (doc, bear) = (ready(&mut g, 0, catalog::the_fourth_doctor()), ready(&mut g, 1, catalog::grizzly_bears()));
    let saga = cast(&mut g, catalog::the_night_of_the_doctor(), &[]);
    assert!(!on_board(&g, doc) && !on_board(&g, bear));
    script(&mut g, [DecisionAnswer::Amount(2)]);
    chapter(&mut g, saga, 2);
    assert!(on_board(&g, doc));
    let kinds = [Keyword::FirstStrike, Keyword::Vigilance, Keyword::Lifelink].map(|k| has(&g, doc, k));
    assert_eq!(kinds.iter().filter(|&&k| k).count(), 1, "{kinds:?} {}", asked(&g));
}

/// The four other Sarevoks: +X/+0 for what is in your graveyard, and a keyword with it.
#[test]
fn sarevoks_boasts() {
    for (def, keyword, x) in [
        (catalog::sarevok_mighty_usurper(), Some(Keyword::Trample), 2),
        (catalog::sarevok_ferocious_usurper(), Some(Keyword::Menace), 2),
        (catalog::sarevok_deceitful_usurper(), None, 4),
    ] {
        let mut g = pod(2);
        let name = def.name;
        let id = ready(&mut g, 0, def);
        for def in [catalog::memnite(), catalog::memnite(), catalog::opt(), catalog::divination(), catalog::forest()] {
            bury(&mut g, 0, def);
        }
        begin(&mut g, 0, TurnStep::BeginCombat);
        assert_eq!(pt(&g, id), (4 + x, 4), "{name}");
        assert!(keyword.is_none_or(|k| has(&g, id, k)), "{name}");
    }
}

#[test]
fn slaughter_priest_of_mogis() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::slaughter_priest_of_mogis());
    assert!(!activate(&mut g, id, 0, &[]));
    ready(&mut g, 0, catalog::memnite());
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!((pt(&g, id), has(&g, id, Keyword::FirstStrike)), ((4, 2), true));
}

#[test]
fn seek_the_wilds() {
    let mut g = pod(2);
    let ids = [catalog::opt(), catalog::craw_wurm()].map(|d| on_top(&mut g, 0, d));
    script(&mut g, [picks(&[ids[1]])]);
    cast(&mut g, catalog::seek_the_wilds(), &[]);
    assert!(in_hand(&g, 0, ids[1]) && g.players[0].library.len() == 11);
}

#[test]
fn scorched_ruins() {
    let mut g = pod(2);
    let lands = [ready(&mut g, 0, catalog::forest()), ready(&mut g, 0, catalog::forest())];
    let id = hand(&mut g, 0, catalog::scorched_ruins());
    script(&mut g, [yes(), picks(&lands)]);
    g.perform_action(GameAction::PlayLand(id)).unwrap();
    settle(&mut g);
    assert!(on_board(&g, id) && lands.iter().all(|&l| in_graveyard(&g, 0, l)), "{}", asked(&g));
    assert_eq!(tap_for(&mut g, id, 0), 4);
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::scorched_ruins());
    g.perform_action(GameAction::PlayLand(id)).unwrap();
    settle(&mut g);
    assert!(in_graveyard(&g, 0, id));
}

/// Shadowheart's other faces: each loss of life on your turn, turned on the table or into Knights.
#[test]
fn shadowhearts() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::shadowheart_cleric_of_war());
    lose(&mut g, 0, 3);
    assert_eq!([0, 1, 2].map(|s| life(&g, s)), [17, 17, 17]);
    end_step(&mut g, 0);
    assert_eq!([0, 1, 2].map(|s| life(&g, s)), [16, 15, 15]);
    g.active_player_idx = 1;
    lose(&mut g, 0, 3);
    assert_eq!([0, 1, 2].map(|s| life(&g, s)), [13, 15, 15]);
    let mut g = pod(2);
    ready(&mut g, 0, catalog::shadowheart_cleric_of_order());
    lose(&mut g, 0, 3);
    end_step(&mut g, 0);
    assert_eq!(tokens(&g, 0).iter().map(|&t| pt(&g, t)).collect::<Vec<_>>(), [(2, 2), (2, 2)]);
}

#[test]
fn security_bypass() {
    let mut g = pod(2);
    let (bear, other, foe) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::memnite()), ready(&mut g, 1, catalog::hill_giant()));
    cast(&mut g, catalog::security_bypass(), &[perm(bear)]);
    let mut h = g.clone();
    assert!(attack_all(&mut h, &[(bear, 1), (other, 1)]) && block(&mut h, &[(foe, bear)]));
    assert!(attack(&mut g, bear, 1) && !block(&mut g, &[(foe, bear)]));
    let wurm = hand(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Discard(vec![wurm])]);
    combat(&mut g);
    assert_eq!((count(&g, bear, CounterType::PlusOnePlusOne), cards(&g, 0)), (1, 1));
}

#[test]
fn scroll_of_the_masters() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::scroll_of_the_masters()), ready(&mut g, 0, catalog::grizzly_bears()));
    cast(&mut g, catalog::opt(), &[]);
    cast(&mut g, catalog::sol_ring(), &[]);
    cast(&mut g, catalog::memnite(), &[]);
    assert!(activate(&mut g, id, 0, &[perm(bear)]));
    assert_eq!((count(&g, id, CounterType::Lore), pt(&g, bear)), (2, (4, 4)));
}

#[test]
fn susur_secundi_void_altar() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::susur_secundi_void_altar());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let draw = |g: &GameState| (0..4).any(|i| { let mut h = g.clone(); activate(&mut h, id, i, &[]) && cards(&h, 0) == 6 && life(&h, 0) == 18 && !on_board(&h, wurm) });
    assert!(!draw(&g));
    put(&mut g, id, CounterType::Charge, 12);
    assert!(draw(&g));
}

#[test]
fn stalwart_pathlighter() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::stalwart_pathlighter());
    ready(&mut g, 0, catalog::grizzly_bears());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(!has(&g, id, Keyword::Indestructible));
    ready(&mut g, 0, catalog::memnite());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(has(&g, id, Keyword::Indestructible));
}

/// {1} less for each Ally, and the Equipment jumps to him.
#[test]
fn sokka_swordmaster() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::sokka_swordmaster());
    let axe = hand(&mut g, 0, catalog::bonesplitter());
    g.perform_action(GameAction::CastSpell { card_id: axe, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    script(&mut g, [on(axe)]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(pt(&g, id), (5, 3), "{}", asked(&g));
}

/// The Mercadian sac lands: two counters, two mana each, gone with the last.
#[test]
fn depleting_lands_of_mercadia() {
    for (def, color) in [(catalog::sandstone_needle(), Color::Red), (catalog::saprazzan_skerry(), Color::Blue)] {
        let mut g = pod(2);
        let name = def.name;
        let id = hand(&mut g, 0, def);
        g.perform_action(GameAction::PlayLand(id)).unwrap();
        settle(&mut g);
        assert!(tapped(&g, id) && count(&g, id, CounterType::Depletion) == 2, "{name}");
        for left in [true, false] {
            g.battlefield_find_mut(id).unwrap().tapped = false;
            assert_eq!(tap_for(&mut g, id, 0), 2, "{name}");
            assert_eq!((g.players[0].mana_pool.amount(color), on_board(&g, id)), (2, left), "{name}");
        }
    }
}

/// The storage lands: any number of counters, one mana each.
#[test]
fn storage_lands_of_mercadia() {
    for (def, color) in [(catalog::subterranean_hangar(), Color::Black), (catalog::saprazzan_cove(), Color::Blue)] {
        let mut g = pod(2);
        let name = def.name;
        let id = ready(&mut g, 0, def);
        for _ in 0..3 {
            g.battlefield_find_mut(id).unwrap().tapped = false;
            assert!(activate(&mut g, id, 0, &[]), "{name}");
        }
        assert_eq!(count(&g, id, CounterType::Storage), 3, "{name}");
        g.battlefield_find_mut(id).unwrap().tapped = false;
        g.players[0].mana_pool = Default::default();
        g.perform_action(GameAction::ActivateAbility { card_id: id, ability_index: 1, target: None, additional_targets: vec![], x_value: Some(2), mode: None }).unwrap();
        assert_eq!((g.players[0].mana_pool.amount(color), count(&g, id, CounterType::Storage)), (2, 1), "{name}");
    }
}

#[test]
fn vodalian_tide_mage() {
    let mut g = pod(2);
    let (mage, bear) = (ready(&mut g, 0, catalog::vodalian_tide_mage()), ready(&mut g, 0, catalog::grizzly_bears()));
    fight_out(&mut g, &[(mage, 1), (bear, 1)], &[]);
    let names: Vec<_> = g.players[0].hand.iter().map(|c| c.definition.name).collect();
    assert_eq!(names, ["Grizzly Bears"]);
}

#[test]
fn soulshriek() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    for _ in 0..3 {
        bury(&mut g, 0, catalog::memnite());
    }
    cast(&mut g, catalog::soulshriek(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (5, 2));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(in_graveyard(&g, 0, bear));
}

/// Parley: the nonland cards count, and everyone draws.
#[test]
fn parleys() {
    let table = || {
        let mut g = pod(3);
        on_top(&mut g, 0, catalog::opt());
        on_top(&mut g, 2, catalog::memnite());
        g
    };
    let mut g = table();
    cast(&mut g, catalog::selvalas_charge(), &[]);
    assert_eq!((tokens(&g, 0).len(), [0, 1, 2].map(|s| cards(&g, s))), (2, [1, 1, 1]));
    let mut g = table();
    let id = ready(&mut g, 0, catalog::selvala_explorer_returned());
    assert_eq!(tap_for(&mut g, id, 0), 2);
    assert_eq!((life(&g, 0), [0, 1, 2].map(|s| cards(&g, s))), (22, [1, 1, 1]));
}

#[test]
fn vigilant_sentry() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::vigilant_sentry()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert_eq!(pt(&g, id), (2, 2));
    for _ in 0..7 {
        bury(&mut g, 0, catalog::forest());
    }
    assert_eq!(pt(&g, id), (3, 3));
    assert!(attack(&mut g, bear, 1));
    assert!((0..3).any(|i| activate(&mut g, id, i, &[perm(bear)])));
    assert_eq!(pt(&g, bear), (5, 5));
}

#[test]
fn shuri_the_black_panther() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::shuri_the_black_panther());
    for _ in 0..2 {
        ready(&mut g, 0, catalog::sol_ring());
    }
    let mut h = g.clone();
    assert!(attack(&mut h, id, 1));
    assert_eq!((cards(&h, 0), pt(&h, id)), (0, (2, 3)));
    for _ in 0..4 {
        ready(&mut g, 0, catalog::sol_ring());
    }
    assert!(attack(&mut g, id, 1));
    assert_eq!((cards(&g, 0), pt(&g, id)), (1, (4, 5)));
}

#[test]
fn strange_augmentation() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::strange_augmentation(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (3, 3));
    for def in [catalog::forest(), catalog::opt(), catalog::memnite()] {
        bury(&mut g, 0, def);
    }
    assert_eq!(pt(&g, bear), (5, 5), "land, instant, artifact, creature");
}

#[test]
fn stone_by_sunlight() {
    let mut g = pod(2);
    let (bear, wurm) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm()));
    mode(&mut g, catalog::stone_by_sunlight(), &[perm(bear)], 1);
    destroy(&mut g, bear);
    assert!(on_board(&g, bear) && g.computed_permanent(bear).unwrap().card_types().contains(&CardType::Artifact));
    mode(&mut g, catalog::stone_by_sunlight(), &[perm(wurm)], 0);
    assert!(!on_board(&g, wurm));
}

#[test]
fn suncrusher() {
    let mut g = pod(2);
    let id = cast(&mut g, catalog::suncrusher(), &[]);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let sun = count(&g, id, CounterType::PlusOnePlusOne);
    assert!((1..=5).contains(&sun), "{sun}");
    g.clear_sickness(id);
    plus(&mut g, id, 1);
    assert!(activate(&mut g, id, 0, &[perm(wurm)]) && !on_board(&g, wurm));
    assert_eq!(count(&g, id, CounterType::PlusOnePlusOne), sun);
    assert!(activate(&mut g, id, 1, &[]) && in_hand(&g, 0, id));
}

#[test]
fn tawnoss_tinkering() {
    let mut g = pod(2);
    let (land, bear) = (ready(&mut g, 0, catalog::forest()), ready(&mut g, 0, catalog::grizzly_bears()));
    g.battlefield_find_mut(land).unwrap().tapped = true;
    cast(&mut g, catalog::tawnoss_tinkering(), &[perm(land)]);
    settle(&mut g);
    assert!(!tapped(&g, land) && pt(&g, land) == (2, 2));
    cast(&mut g, catalog::tawnoss_tinkering(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (4, 4));
}

#[test]
fn scepter_of_celebration() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::scepter_of_celebration()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(equip(&mut g, id, bear) && has(&g, bear, Keyword::Trample));
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert_eq!(tokens(&g, 0).len(), 4);
}

#[test]
fn unnatural_moonrise() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::unnatural_moonrise(), &[perm(bear)]);
    assert!(g.day_night == Some(crabomination::game::types::DayNight::Night) && pt(&g, bear) == (3, 2));
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert_eq!((cards(&g, 0), life(&g, 1)), (1, 17));
}

#[test]
fn scout_the_city() {
    let mut g = pod(2);
    let (bird, bear) = (ready(&mut g, 1, catalog::air_elemental()), ready(&mut g, 1, catalog::grizzly_bears()));
    let opt = on_top(&mut g, 0, catalog::opt());
    let mill = g.players[0].library[1].id;
    script(&mut g, [picks(&[mill])]);
    mode(&mut g, catalog::scout_the_city(), &[], 0);
    assert!(in_hand(&g, 0, mill) && in_graveyard(&g, 0, opt) && life(&g, 0) == 23, "{}", asked(&g));
    let card_id = hand(&mut g, 0, catalog::scout_the_city());
    assert!(!cast_x(&mut g, card_id, &[perm(bear)], None, Some(1)));
    assert!(cast_x(&mut g, card_id, &[perm(bird)], None, Some(1)) && !on_board(&g, bird));
}

#[test]
fn ultron_unlimited() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::ultron_unlimited());
    let wurm = hand(&mut g, 0, catalog::craw_wurm());
    flood(&mut g, 0);
    script(&mut g, [DecisionAnswer::Discard(vec![wurm]), yes()]);
    assert!(attack(&mut g, id, 1));
    assert_eq!((pt(&g, id), tokens(&g, 0).len()), ((3, 3), 1), "{}", asked(&g));
}

#[test]
fn the_notary_hobbits() {
    let mut g = pod(2);
    let id = enters(&mut g, 0, catalog::the_notary_hobbits());
    settle(&mut g);
    assert_eq!(named(&g, "The Notary Hobbits"), 3);
    g.clear_sickness(id);
    assert_eq!(tap_for(&mut g, id, 0), 3);
}

#[test]
fn transwarp_hub() {
    let mut g = pod(2);
    let ids = [catalog::sol_ring(), catalog::opt(), catalog::memnite()].map(|d| on_top(&mut g, 0, d));
    script(&mut g, [picks(&[ids[0], ids[2]])]);
    let ship = enters(&mut g, 0, catalog::transwarp_hub());
    assert_eq!((ids.map(|i| in_hand(&g, 0, i)), graves(&g, 0)), ([true, false, true], 3), "{}", asked(&g));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    put(&mut g, ship, CounterType::Charge, 3);
    assert!((0..3).any(|i| activate(&mut g, ship, i, &[perm(bear)]) && has(&g, bear, Keyword::Unblockable)));
    g.battlefield_find_mut(bear).unwrap().tapped = false;
    let foe = ready(&mut g, 1, catalog::memnite());
    assert!(attack(&mut g, bear, 1) && !block(&mut g, &[(foe, bear)]));
}

/// The Wilsons in your graveyard, each lending what it has for good.
#[test]
fn wilsons() {
    for (def, keyword) in [(catalog::wilson_ardent_bear(), Keyword::DoubleStrike), (catalog::wilson_urbane_bear(), Keyword::Lifelink)] {
        let mut g = pod(2);
        let name = def.name;
        let (id, bear) = (bury(&mut g, 0, def), ready(&mut g, 0, catalog::grizzly_bears()));
        assert!(activate(&mut g, id, 0, &[perm(bear)]), "{name}");
        until(&mut g, 1, TurnStep::Upkeep);
        assert!(exiled(&g, id) && has(&g, bear, keyword), "{name}");
    }
}

#[test]
fn silver_sable_mercenary_leader() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let id = enters(&mut g, 0, catalog::silver_sable_mercenary_leader());
    assert_eq!((pt(&g, bear), pt(&g, id)), ((3, 3), (2, 3)));
    g.clear_sickness(id);
    assert!(attack(&mut g, id, 1));
    assert!(has(&g, bear, Keyword::Lifelink));
}

#[test]
fn vikya_scorching_stalwart() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::vikya_scorching_stalwart());
    let rat = ready(&mut g, 1, catalog::memnite());
    let forest = hand(&mut g, 0, catalog::forest());
    assert!(!activate(&mut g.clone(), id, 0, &[perm(rat)]), "{{Q}} wants it tapped");
    g.battlefield_find_mut(id).unwrap().tapped = true;
    assert!(activate(&mut g, id, 0, &[perm(rat)]));
    settle(&mut g);
    assert!(!on_board(&g, rat) && !tapped(&g, id) && in_graveyard(&g, 0, forest) && cards(&g, 0) == 1);
}

#[test]
fn scorching_lava() {
    let mut g = pod(2);
    let (bear, card_id) = (ready(&mut g, 1, catalog::grizzly_bears()), hand(&mut g, 0, catalog::scorching_lava()));
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellKicked { card_id, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    settle(&mut g);
    assert!(exiled(&g, bear));
}

/// Spellshapers: a card and mana for a named creature token.
#[test]
fn spellshapers_that_make_a_creature() {
    for (def, name, size) in [(catalog::sparkspitter(), "Spark Elemental", (3, 1)), (catalog::skirk_ridge_exhumer(), "Festering Goblin", (1, 1))] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def);
        assert!(!activate(&mut g, id, 0, &[]), "{name}: no card to discard");
        hand(&mut g, 0, catalog::forest());
        assert!(activate(&mut g, id, 0, &[]), "{name}");
        let kid = of_name(&g, name)[0];
        assert_eq!(pt(&g, kid), size, "{name}");
        if name == "Spark Elemental" {
            assert!(has(&g, kid, Keyword::Trample) && has(&g, kid, Keyword::Haste));
            until(&mut g, 1, TurnStep::Upkeep);
            assert!(!on_board(&g, kid));
        } else {
            let rat = ready(&mut g, 1, catalog::memnite());
            g.battlefield_find_mut(id).unwrap().damage = 0;
            let bear = ready(&mut g, 0, catalog::craw_wurm());
            let _ = bear;
            destroy(&mut g, kid);
            settle(&mut g);
            assert!(!on_board(&g, rat));
        }
    }
}

#[test]
fn scrappy_bruiser() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::scrappy_bruiser()), ready(&mut g, 0, catalog::grizzly_bears()));
    script(&mut g, [on(bear)]);
    assert!(attack_all(&mut g, &[(id, 1), (bear, 1)]));
    assert_eq!(pt(&g, bear), (4, 2), "{}", asked(&g));
    combat(&mut g);
    assert!(in_hand(&g, 0, bear) && on_board(&g, id) && life(&g, 1) == 13);
}

#[test]
fn subterfuge() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::subterfuge());
    let bird = if flying(&g, bear) { bear } else { of_name(&g, "Subterfuge")[0] };
    assert!(flying(&g, bird));
    g.clear_sickness(bird);
    let power = pt(&g, bird).0 as usize;
    fight_out(&mut g, &[(bird, 1)], &[]);
    assert_eq!(cards(&g, 0), power);
}

#[test]
fn the_flux() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    let saga = cast(&mut g, catalog::the_flux(), &[]);
    assert!(!on_board(&g, giant));
    chapter(&mut g, saga, 2);
    let land = g.exile.last().unwrap().id;
    assert!(g.perform_action(GameAction::PlayLand(land)).is_ok());
    g.players[0].mana_pool = Default::default();
    chapter(&mut g, saga, 6);
    assert_eq!((g.players[0].mana_pool.amount(Color::Red), on_board(&g, saga)), (6, false));
}

#[test]
fn scrounging_bandar() {
    let mut g = pod(2);
    let id = cast(&mut g, catalog::scrounging_bandar(), &[]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(pt(&g, id), (2, 2));
    script(&mut g, [DecisionAnswer::Amount(1)]);
    upkeep(&mut g, 0);
    assert_eq!((pt(&g, id), pt(&g, bear)), ((1, 1), (3, 3)), "{}", asked(&g));
}

#[test]
fn sylvan_smite() {
    for (starter, dead) in [(1, true), (0, false)] {
        let mut g = pod(2);
        g.starting_player = starter;
        let (bear, giant) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant()));
        cast(&mut g, catalog::sylvan_smite(), &[perm(bear), perm(giant)]);
        settle(&mut g);
        assert_eq!(!on_board(&g, giant), dead, "{starter} started");
    }
}

#[test]
fn spatial_anomaly() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::spatial_anomaly()), ready(&mut g, 1, catalog::grizzly_bears()));
    assert!(activate(&mut g, id, 1, &[perm(bear)]));
    settle(&mut g);
    assert!(!on_board(&g, bear) && !on_board(&g, id) && tapped(&g, of_name(&g, "New Planet")[0]));
}

#[test]
fn simulacrum_shaper() {
    let mut g = pod(2);
    let forest = lib(&mut g, 0, catalog::forest());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(forest))]);
    let id = enters(&mut g, 0, catalog::simulacrum_shaper());
    assert!(on_board(&g, forest) && tapped(&g, forest), "{}", asked(&g));
    destroy(&mut g, id);
    assert_eq!(cards(&g, 0), 1);
}

#[test]
fn xavier_sal_infested_captain() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::xavier_sal_infested_captain());
    assert!(!activate(&mut g, id, 0, &[]));
    enters(&mut g, 0, catalog::saavik_stoic_student());
    let detective = { enters(&mut g, 0, catalog::scour_the_scene()); tokens(&g, 0)[0] };
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bear, 1);
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!((pt(&g, bear), tokens(&g, 0).len()), ((2, 2), 2));
    g.battlefield_find_mut(id).unwrap().tapped = false;
    plus(&mut g, detective, 1);
    assert!(activate(&mut g, id, 1, &[]));
    assert!(!on_board(&g, detective) || pt(&g, detective) == (4, 4));
}

#[test]
fn you_find_a_cursed_idol() {
    let mut g = pod(2);
    let (ring, prop) = (ready(&mut g, 1, catalog::sol_ring()), ready(&mut g, 1, catalog::propaganda()));
    mode(&mut g, catalog::you_find_a_cursed_idol(), &[perm(ring)], 0);
    mode(&mut g, catalog::you_find_a_cursed_idol(), &[perm(prop)], 1);
    assert!(!on_board(&g, ring) && !on_board(&g, prop));
    mode(&mut g, catalog::you_find_a_cursed_idol(), &[], 2);
    assert!(named(&g, "Treasure") >= 1);
}

#[test]
fn whispers_of_emrakul() {
    for (types, left) in [(false, 2), (true, 1)] {
        let mut g = pod(2);
        for _ in 0..3 {
            hand(&mut g, 1, catalog::forest());
        }
        if types {
            for def in [catalog::forest(), catalog::opt(), catalog::memnite()] {
                bury(&mut g, 0, def);
            }
        }
        cast(&mut g, catalog::whispers_of_emrakul(), &[Target::Player(1)]);
        assert_eq!(cards(&g, 1), left);
    }
}

#[test]
fn tattoo_ward() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let prop = ready(&mut g, 1, catalog::propaganda());
    let id = cast(&mut g, catalog::tattoo_ward(), &[perm(bear)]);
    settle(&mut g);
    assert!(on_board(&g, id) && pt(&g, bear) == (3, 3));
    assert!(!legal(&g, catalog::security_bypass(), &[perm(bear)]));
    assert!(activate(&mut g, id, 0, &[perm(prop)]) && !on_board(&g, prop) && !on_board(&g, id));
}

#[test]
fn ulamogs_despoiler() {
    let mut g = pod(2);
    let lost = [g.add_card_to_exile(1, catalog::forest()), g.add_card_to_exile(1, catalog::opt())];
    script(&mut g, [yes(), picks(&lost)]);
    let id = cast(&mut g, catalog::ulamogs_despoiler(), &[]);
    assert_eq!((pt(&g, id), graves(&g, 1)), ((9, 9), 2), "{}", asked(&g));
    let id = cast(&mut g, catalog::ulamogs_despoiler(), &[]);
    assert_eq!(pt(&g, id), (5, 5));
}

#[test]
fn soratami_cloud_chariot() {
    let mut g = pod(2);
    let (id, bear, giant) = (ready(&mut g, 0, catalog::soratami_cloud_chariot()), ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant()));
    assert!(!activate(&mut g, id, 0, &[perm(giant)]));
    assert!(activate(&mut g, id, 1, &[perm(bear)]));
    fight_out(&mut g, &[(bear, 1)], &[(giant, bear)]);
    assert!(on_board(&g, bear) && on_board(&g, giant) && g.battlefield_find(giant).unwrap().damage == 0);
}

#[test]
fn ultimate_magic_holy() {
    let mut g = pod(2);
    let (ring, card_id) = (ready(&mut g, 0, catalog::sol_ring()), hand(&mut g, 0, catalog::ultimate_magic_holy()));
    flood(&mut g, 0);
    g.perform_action(GameAction::Foretell { card_id }).unwrap();
    until(&mut g, 1, TurnStep::PreCombatMain);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastForetold { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    destroy(&mut g, ring);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert!(on_board(&g, ring) && life(&g, 0) == 20);
    let mut g = pod(2);
    cast(&mut g, catalog::ultimate_magic_holy(), &[]);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(life(&g, 0), 17);
}

#[test]
fn talions_messenger() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::talions_messenger());
    assert!(attack(&mut g, id, 1));
    assert_eq!((pt(&g, id), graves(&g, 0), cards(&g, 0)), ((2, 4), 1, 0));
}

#[test]
fn unbreakable_remnant() {
    let mut g = pod(2);
    let card_id = bury(&mut g, 0, catalog::unbreakable_remnant());
    let other = hand(&mut g, 0, catalog::unbreakable_remnant());
    let fuel = vec![bury(&mut g, 0, catalog::forest()), bury(&mut g, 0, catalog::forest())];
    flood(&mut g, 0);
    g.perform_action(GameAction::CastEscape { card_id, exile_cards: fuel, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, card_id), (3, 2));
    assert!(cast_x(&mut g, other, &[], None, None) && pt(&g, other) == (3, 2));
}

#[test]
fn verge_rangers() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::verge_rangers());
    let top = g.players[0].library[0].id;
    assert!(g.clone().perform_action(GameAction::PlayLand(top)).is_err());
    ready(&mut g, 1, catalog::forest());
    assert!(g.perform_action(GameAction::PlayLand(top)).is_ok());
}

#[test]
fn topaz_dragon() {
    let mut g = pod(2);
    let (bear, card_id) = (ready(&mut g, 0, catalog::grizzly_bears()), hand(&mut g, 0, catalog::topaz_dragon()));
    flood(&mut g, 0);
    g.perform_action(GameAction::CastAdventure { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(has(&g, bear, Keyword::Deathtouch) && exiled(&g, card_id));
    flood(&mut g, 0);
    g.perform_action(GameAction::CastAdventureCreature { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(pt(&g, card_id) == (4, 4) && flying(&g, card_id));
}

#[test]
fn tapping_at_the_window() {
    let mut g = pod(2);
    let ids = [catalog::opt(), catalog::craw_wurm()].map(|d| on_top(&mut g, 0, d));
    script(&mut g, [picks(&[ids[1]])]);
    let card_id = cast(&mut g, catalog::tapping_at_the_window(), &[]);
    assert!(in_hand(&g, 0, ids[1]) && graves(&g, 0) == 3);
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFlashback { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(exiled(&g, card_id) && graves(&g, 0) == 5);
}

#[test]
fn sowing_salt() {
    let mut g = pod(2);
    let ids = [ready(&mut g, 1, catalog::ancient_tomb()), bury(&mut g, 1, catalog::ancient_tomb()), hand(&mut g, 1, catalog::ancient_tomb()), lib(&mut g, 1, catalog::ancient_tomb())];
    let forest = ready(&mut g, 1, catalog::forest());
    assert!(!legal(&g, catalog::sowing_salt(), &[perm(forest)]));
    script(&mut g, [picks(&ids[1..])]);
    cast(&mut g, catalog::sowing_salt(), &[perm(ids[0])]);
    assert!(ids.iter().all(|&i| exiled(&g, i)), "{}", asked(&g));
}

#[test]
fn vladimir_and_godfrey() {
    let mut g = pod(2);
    let id = bury(&mut g, 0, catalog::vladimir_and_godfrey());
    assert!(!activate(&mut g, id, 0, &[]));
    ready(&mut g, 0, catalog::memnite());
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!((pt(&g, id), tapped(&g, id)), ((4, 3), true));
}

#[test]
fn sparkcaster() {
    let mut g = pod(2);
    let (bear, bird) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::air_elemental()));
    script(&mut g, [picks(&[bear])]);
    let id = enters(&mut g, 0, catalog::sparkcaster());
    assert!(on_board(&g, bird) && (in_hand(&g, 0, bear) != in_hand(&g, 0, id)) && life(&g, 1) == 19, "{}", asked(&g));
}

#[test]
fn the_mountain_kings_return() {
    let mut g = pod(2);
    let saga = cast(&mut g, catalog::the_mountain_kings_return(), &[]);
    let (bear, wurm) = (bury(&mut g, 0, catalog::grizzly_bears()), bury(&mut g, 0, catalog::craw_wurm()));
    chapter(&mut g, saga, 2);
    assert!(on_board(&g, bear) && !on_board(&g, wurm));
    let total = |g: &GameState| g.battlefield.iter().map(|c| c.counter_count(CounterType::PlusOnePlusOne)).sum::<u32>();
    let before = total(&g);
    script(&mut g, [on(bear)]);
    chapter(&mut g, saga, 3);
    assert_eq!(total(&g), before + 1);
}

/// The Battle for Zendikar creature lands: tapped, two colors, and up for a turn.
#[test]
fn creature_lands() {
    for (def, colors, size, keyword) in [
        (catalog::shambling_vent(), [Color::White, Color::Black], (2, 3), Keyword::Lifelink),
        (catalog::stirring_wildwood(), [Color::Green, Color::White], (3, 4), Keyword::Reach),
    ] {
        let mut g = pod(2);
        let name = def.name;
        let id = hand(&mut g, 0, def);
        g.perform_action(GameAction::PlayLand(id)).unwrap();
        assert!(tapped(&g, id), "{name}");
        g.battlefield_find_mut(id).unwrap().tapped = false;
        let last = g.battlefield_find(id).unwrap().definition.activated_abilities.len() - 1;
        assert!(activate(&mut g, id, last, &[]), "{name}");
        let c = g.computed_permanent(id).unwrap();
        assert!((c.power, c.toughness) == size && c.keywords().contains(&keyword) && c.card_types().contains(&CardType::Land), "{name}");
        assert_eq!(c.subtypes().creature_types.to_vec(), [CreatureType::Elemental], "{name}");
        until(&mut g, 1, TurnStep::Upkeep);
        assert!(!g.computed_permanent(id).unwrap().card_types().contains(&CardType::Creature), "{name}");
        until(&mut g, 0, TurnStep::PreCombatMain);
        assert_eq!(tap_for(&mut g, id, 0), 1, "{name}");
        let _ = colors;
    }
}

#[test]
fn this_is_how_it_ends() {
    let mut g = pod(2);
    let (bear, wurm) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm()));
    cast(&mut g, catalog::this_is_how_it_ends(), &[perm(wurm)]);
    assert!(!on_board(&g, wurm));
    assert_ne!(life(&g, 1) == 15, !on_board(&g, bear), "one or the other");
}

#[test]
fn silver_shroud_costume() {
    let mut g = pod(2);
    let (bear, foe) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::memnite()));
    let id = cast(&mut g, catalog::silver_shroud_costume(), &[]);
    assert!(g.battlefield_find(id).unwrap().attached_to == Some(bear) && has(&g, bear, Keyword::Shroud));
    assert!(attack(&mut g, bear, 1) && !block(&mut g, &[(foe, bear)]));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!has(&g, bear, Keyword::Shroud));
}

#[test]
fn shadow_rite_priest() {
    let mut g = pod(2);
    let (id, warden) = (ready(&mut g, 0, catalog::shadow_rite_priest()), ready(&mut g, 0, catalog::soul_warden()));
    assert_eq!((pt(&g, id), pt(&g, warden)), ((2, 2), (2, 2)));
    let vampire = lib(&mut g, 0, catalog::sengir_vampire());
    script(&mut g, [DecisionAnswer::Search(Some(vampire))]);
    assert!(activate(&mut g, id, 0, &[]));
    assert!(on_board(&g, vampire) && !on_board(&g, warden));
}

#[test]
fn vengeant_earth() {
    let mut g = pod(2);
    let (land, foe) = (ready(&mut g, 0, catalog::forest()), ready(&mut g, 1, catalog::memnite()));
    cast(&mut g, catalog::vengeant_earth(), &[perm(land)]);
    assert!(pt(&g, land) == (4, 4) && has(&g, land, Keyword::Haste) && attack(&mut g, land, 1));
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    assert!(g.clone().perform_action(GameAction::DeclareBlockers(vec![])).is_err());
    assert!(block(&mut g, &[(foe, land)]));
}

#[test]
fn tenured_oilcaster() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::tenured_oilcaster());
    for _ in 0..7 {
        bury(&mut g, 1, catalog::forest());
    }
    assert_eq!(pt(&g, id), (2, 4));
    assert!(attack(&mut g, id, 1));
    assert_eq!((pt(&g, id), graves(&g, 0)), ((5, 4), 1));
}

#[test]
fn vampiric_dragon() {
    let mut g = pod(2);
    let (id, rat, bear) = (ready(&mut g, 0, catalog::vampiric_dragon()), ready(&mut g, 1, catalog::memnite()), ready(&mut g, 1, catalog::grizzly_bears()));
    assert!(activate(&mut g, id, 0, &[perm(rat)]));
    settle(&mut g);
    assert!(!on_board(&g, rat) && pt(&g, id) == (6, 6));
    assert!(activate(&mut g, id, 0, &[perm(bear)]));
    destroy(&mut g, bear);
    assert_eq!(pt(&g, id), (7, 7));
}

#[test]
fn whispering_specter() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::whispering_specter());
    g.players[1].poison_counters = 2;
    for _ in 0..4 {
        hand(&mut g, 1, catalog::forest());
    }
    script(&mut g, [yes()]);
    fight_out(&mut g, &[(id, 1)], &[]);
    assert_eq!((g.players[1].poison_counters, life(&g, 1), cards(&g, 1), on_board(&g, id)), (3, 20, 1, false));
}

#[test]
fn trial_of_ambition() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let id = enters(&mut g, 0, catalog::trial_of_ambition());
    assert!(!on_board(&g, bear));
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::cartouche_of_zeal(), &[perm(mine)]);
    assert!(in_hand(&g, 0, id));
}

#[test]
fn venom_evil_unleashed() {
    let mut g = pod(2);
    let (id, bear) = (bury(&mut g, 0, catalog::venom_evil_unleashed()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(activate(&mut g, id, 0, &[perm(bear)]));
    assert!(exiled(&g, id) && pt(&g, bear) == (4, 4) && has(&g, bear, Keyword::Deathtouch));
}

#[test]
fn yavimaya_dryad() {
    let mut g = pod(2);
    let forest = lib(&mut g, 0, catalog::forest());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(forest))]);
    enters(&mut g, 0, catalog::yavimaya_dryad());
    assert!(on_board(&g, forest) && tapped(&g, forest), "{}", asked(&g));
}

#[test]
fn shatter_assumptions() {
    let mut g = pod(2);
    let ids = [catalog::sol_ring(), catalog::lightning_helix(), catalog::forest(), catalog::opt()].map(|d| hand(&mut g, 1, d));
    mode(&mut g, catalog::shatter_assumptions(), &[Target::Player(1)], 0);
    assert_eq!(ids.map(|i| in_hand(&g, 1, i)), [false, true, true, true]);
    mode(&mut g, catalog::shatter_assumptions(), &[Target::Player(1)], 1);
    assert_eq!(ids.map(|i| in_hand(&g, 1, i)), [false, false, true, true]);
}

#[test]
fn u_s_s_prometheus_prototype() {
    let mut g = pod(4);
    let ship = ready(&mut g, 0, catalog::u_s_s_prometheus_prototype());
    put(&mut g, ship, CounterType::Charge, 8);
    fight_out(&mut g, &[(ship, 1)], &[]);
    assert_eq!([0, 1, 2, 3].map(|s| life(&g, s)), [20, 14, 14, 14]);
}

#[test]
fn veiled_sentry() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::veiled_sentry());
    cast_by(&mut g, 1, catalog::opt(), &[]);
    assert_eq!(pt(&g, id), (1, 1));
    g.active_player_idx = 1;
    cast_by(&mut g, 1, catalog::craw_wurm(), &[]);
    assert_eq!(pt(&g, id), (1, 1), "no enchantment any more");
}

#[test]
fn smite_the_deathless() {
    let mut g = pod(2);
    let colossus = ready(&mut g, 1, catalog::darksteel_myr());
    cast(&mut g, catalog::smite_the_deathless(), &[perm(colossus)]);
    settle(&mut g);
    assert!(exiled(&g, colossus));
}

#[test]
fn uncles_musings() {
    let mut g = pod(2);
    let dead: Vec<_> = (0..4).map(|_| bury(&mut g, 0, catalog::memnite())).collect();
    let card_id = hand(&mut g, 0, catalog::uncles_musings());
    g.players[0].mana_pool.add(Color::Green, 2);
    g.players[0].mana_pool.add(Color::Red, 1);
    g.players[0].mana_pool.add(Color::Blue, 1);
    script(&mut g, [picks(&dead[..3])]);
    g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(exiled(&g, card_id));
    assert_eq!(cards(&g, 0), 3, "{}", asked(&g));
}

#[test]
fn wormfang_turtle() {
    let mut g = pod(2);
    let land = ready(&mut g, 0, catalog::forest());
    let id = enters(&mut g, 0, catalog::wormfang_turtle());
    assert!(exiled(&g, land));
    destroy(&mut g, id);
    assert!(on_board(&g, land));
}

#[test]
fn yuan_ti_scaleshield() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let wurm = lib(&mut g, 0, catalog::craw_wurm());
    let mut h = g.clone();
    cast(&mut h, catalog::yuan_ti_scaleshield(), &[]);
    assert!(has(&h, ring, Keyword::Hexproof) && has(&h, ring, Keyword::Indestructible) && !in_hand(&h, 0, wurm));
    cast_by(&mut g, 1, catalog::opt(), &[]);
    cast(&mut g, catalog::yuan_ti_scaleshield(), &[]);
    assert!(in_hand(&g, 0, wurm));
}

#[test]
fn starfleet_academy() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::starfleet_academy());
    ready(&mut g, 0, catalog::llanowar_elves());
    ready(&mut g, 0, catalog::merfolk_looter());
    script(&mut g, [DecisionAnswer::Color(Color::Red)]);
    g.players[0].mana_pool.add_colorless(5);
    g.perform_action(GameAction::ActivateAbility { card_id: id, ability_index: 1, target: None, additional_targets: vec![], x_value: None, mode: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.players[0].mana_pool.floating(), 4, "Elf, Druid, Merfolk, Rogue");
}

#[test]
fn shao_jun() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::shao_jun());
    assert!(flying(&g, id) && has(&g, id, Keyword::FirstStrike));
    assert!(!activate(&mut g, id, 0, &[]));
    for _ in 0..2 {
        ready(&mut g, 0, catalog::sol_ring());
    }
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!([0, 1, 2].map(|s| life(&g, s)), [20, 19, 19]);
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!flying(&g, id));
}
