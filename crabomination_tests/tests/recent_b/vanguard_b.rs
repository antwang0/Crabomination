//! `decks::vanguard_b`: each avatar doing what it says from the command zone (CR 902.5).

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, CreatureType, Keyword, TokenDefinition};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

type Card = fn() -> CardDefinition;

/// A Commander table of `n`, seat 0 with the avatar.
fn with(n: usize, def: Card) -> (GameState, CardId) {
    let mut g = pod(n);
    let id = g.seat_vanguard(0, def());
    (g, id)
}

fn bear(g: &mut GameState, seat: usize) -> CardId {
    ready(g, seat, catalog::grizzly_bears())
}

/// Its creature types as a filter reads them, changeling and all.
fn is_a(g: &GameState, id: CardId, t: CreatureType) -> bool {
    let c = g.computed_permanent(id).unwrap();
    c.subtypes().creature_types.contains(&t) || c.keywords().contains(&Keyword::Changeling)
}

fn wurm(g: &mut GameState, seat: usize) -> CardId {
    ready(g, seat, catalog::craw_wurm())
}

/// What `seat`'s library holds, top first.
fn library(g: &mut GameState, seat: usize, defs: &[Card]) {
    g.players[seat].library.clear();
    for d in defs {
        g.add_card_to_library(seat, d());
    }
}

fn play_land(g: &mut GameState, id: CardId) -> bool {
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::PlayLand(id)).is_ok()
}

fn start(g: &mut GameState) {
    g.fire_start_of_game_effects();
    settle(g);
}

/// CR 902.4 — the hand and life modifiers are the printed ones.
#[test]
fn cr_902_4_hand_and_life() {
    for (def, hand, life) in [
        (catalog::titania as Card, 2, -5),
        (catalog::gerrard, -4, 0),
        (catalog::morinfen_avatar, 0, 30),
        (catalog::orim, 0, 12),
        (catalog::gix, -2, 18),
        (catalog::takara, 3, -8),
    ] {
        let was = pod(2);
        let (g, _) = with(2, def);
        assert_eq!(g.players[0].life - was.players[0].life, life, "{}", def().name);
        assert_eq!(g.players[0].max_hand_size, Some((7 + hand) as usize), "{}", def().name);
        assert_eq!(g.starting_hand_size(0) as i32, 7 + hand);
    }
}

/// Lands, hands and prices.
#[test]
fn statics_on_the_player() {
    let (mut g, _) = with(2, catalog::titania);
    let two = [hand(&mut g, 0, catalog::island()), hand(&mut g, 0, catalog::island()), hand(&mut g, 0, catalog::island())];
    assert_eq!(two.map(|id| play_land(&mut g, id)), [true, true, false]);

    // Squee: seat 0 sees seat 1's hand, and not the other way.
    let (mut g, _) = with(2, catalog::squee);
    hand(&mut g, 1, catalog::shock());
    hand(&mut g, 0, catalog::shock());
    let seen = |g: &GameState, viewer: usize, of: usize| {
        crabomination::server::view::project(g, viewer).players[of]
            .hand
            .iter()
            .all(|c| matches!(c, crabomination::net::HandCardView::Known(_)))
    };
    assert_eq!((seen(&g, 0, 1), seen(&g, 1, 0)), (true, false));

    // Tawnos: a creature on an opponent's turn, and no sorcery.
    let (mut g, _) = with(2, catalog::tawnos);
    g.active_player_idx = 1;
    assert!(may_cast(&g, 0, catalog::grizzly_bears(), &[]));
    assert!(may_cast(&g, 0, catalog::glorious_anthem(), &[]));
    assert!(!may_cast(&g, 0, catalog::divination(), &[]));

    // Hanna: a Bear for {G}. Nekrataal: a black creature without its {B}.
    let pays = |def: Card, card: Card, colors: &[Color]| {
        let (mut g, _) = with(2, def);
        for c in colors {
            g.players[0].mana_pool.add(*c, 1);
        }
        let card_id = hand(&mut g, 0, card());
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).is_ok()
    };
    assert!(pays(catalog::hanna, catalog::grizzly_bears, &[Color::Green]));
    assert!(pays(catalog::nekrataal_avatar, catalog::black_knight, &[Color::Black]));
    assert!(!pays(catalog::nekrataal_avatar, catalog::grizzly_bears, &[Color::Green]));

    // Etched Oracle: five colors buy a Craw Wurm.
    let (mut g, _) = with(2, catalog::etched_oracle_avatar);
    for c in Color::ALL {
        g.players[0].mana_pool.add(c, 1);
    }
    let card_id = hand(&mut g, 0, catalog::darksteel_colossus());
    g.priority.player_with_priority = 0;
    let act = GameAction::CastSpellAlternative { card_id, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(act).unwrap();
}

/// Heartwood Storyteller Avatar — the first of each a turn, and no more.
#[test]
fn heartwood_prices_the_first_spell() {
    let (mut g, _) = with(2, catalog::heartwood_storyteller_avatar);
    let cost = |g: &mut GameState, seat: usize, def: Card, mana: u32| {
        g.active_player_idx = seat;
        g.players[seat].mana_pool.empty();
        g.players[seat].mana_pool.add(Color::Green, mana);
        let card_id = hand(g, seat, def());
        g.priority.player_with_priority = seat;
        let ok = g
            .perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None })
            .is_ok();
        drain_stack(g);
        ok
    };
    assert!(cost(&mut g, 0, catalog::grizzly_bears, 1));
    assert!(!cost(&mut g, 0, catalog::grizzly_bears, 1));
    assert!(!cost(&mut g, 1, catalog::sol_ring, 1));
    assert!(cost(&mut g, 1, catalog::sol_ring, 2));
    assert!(cost(&mut g, 1, catalog::sol_ring, 1));
}

/// Keywords and sizes on your team and nobody else's.
#[test]
fn statics_on_the_team() {
    for (def, k) in [
        (catalog::orim as Card, Keyword::Reach),
        (catalog::ertai, Keyword::Hexproof),
        (catalog::selenia, Keyword::Vigilance),
        (catalog::tahngarth, Keyword::Haste),
        (catalog::lyna, Keyword::Shadow),
        (catalog::two_headed_giant_of_foriys_avatar, Keyword::Menace),
        (catalog::two_headed_giant_of_foriys_avatar, Keyword::CanBlockAdditional(1)),
        (catalog::sisters_of_stone_death_avatar, Keyword::MustBeBlocked),
        (catalog::oni_of_wild_places_avatar, Keyword::Haste),
        (catalog::frenetic_efreet_avatar, Keyword::Phasing),
    ] {
        let (mut g, _) = with(2, def);
        let (a, b) = (bear(&mut g, 0), bear(&mut g, 1));
        assert_eq!((has(&g, a, k.clone()), has(&g, b, k.clone())), (true, false), "{} {k:?}", def().name);
    }
    for (def, size) in [
        (catalog::maraxus as Card, (3, 2)),
        (catalog::serra, (2, 4)),
        (catalog::raksha_golden_cub_avatar, (2, 3)),
        (catalog::reaper_king_avatar, (3, 3)),
        (catalog::goblin_warchief_avatar, (2, 2)),
    ] {
        let (mut g, _) = with(2, def);
        let (a, b) = (bear(&mut g, 0), bear(&mut g, 1));
        assert_eq!((pt(&g, a), pt(&g, b)), (size, (2, 2)), "{}", def().name);
    }
    let (mut g, _) = with(2, catalog::multani);
    let a = bear(&mut g, 0);
    for _ in 0..3 {
        hand(&mut g, 0, catalog::shock());
    }
    assert_eq!(pt(&g, a), (5, 2));
    let (mut g, _) = with(2, catalog::goblin_warchief_avatar);
    let a = bear(&mut g, 0);
    assert!(attack(&mut g, a, 1));
    assert_eq!(pt(&g, a), (3, 2));
    let (mut g, _) = with(2, catalog::raksha_golden_cub_avatar);
    let a = bear(&mut g, 0);
    let sword = ready(&mut g, 0, catalog::bonesplitter());
    assert!(equip(&mut g, sword, a));
    assert_eq!((pt(&g, a), has(&g, a, Keyword::FirstStrike)), ((5, 3), true));

    // Karn: a Mind Stone is a 2/2, an opponent's is not; a creature keeps its size.
    let (mut g, _) = with(2, catalog::karn);
    let (a, b) = (ready(&mut g, 0, catalog::mind_stone()), ready(&mut g, 1, catalog::mind_stone()));
    assert_eq!(pt(&g, a), (2, 2));
    assert!(!g.computed_permanent(b).unwrap().card_types().contains(&CardType::Creature));
    let steel = ready(&mut g, 0, catalog::darksteel_colossus());
    assert_eq!(pt(&g, steel), (11, 11));

    // Vampire Nocturnus: black on top, and only the black creature.
    let (mut g, _) = with(2, catalog::vampire_nocturnus_avatar);
    let (a, k) = (bear(&mut g, 0), ready(&mut g, 0, catalog::black_knight()));
    library(&mut g, 0, &[catalog::forest]);
    assert_eq!(pt(&g, k), (2, 2));
    library(&mut g, 0, &[catalog::black_knight]);
    assert_eq!((pt(&g, k), pt(&g, a)), ((4, 3), (2, 2)));
}

/// Mishra doubles what a creature deals, Ral's Vanguard adds one to what a spell deals and draws.
#[test]
fn damage_made_greater() {
    let (mut g, _) = with(2, catalog::mishra);
    let a = bear(&mut g, 0);
    let was = life(&g, 1);
    fight_out(&mut g, &[(a, 1)], &[]);
    assert_eq!(was - life(&g, 1), 4);

    let (mut g, _) = with(2, catalog::rals_vanguard);
    let was = life(&g, 1);
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    assert_eq!(was - life(&g, 1), 3);
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!(cards(&g, 0), 3);
    // Not a permanent's draw, nor an opponent's spell.
    draws(&mut g, 0, 1);
    assert_eq!(cards(&g, 0), 4);
    let was = life(&g, 0);
    cast_by(&mut g, 1, catalog::shock(), &[Target::Player(0)]);
    assert_eq!(was - life(&g, 0), 2);

    // Lyzolda: hellbent, and its end step.
    let (mut g, _) = with(3, catalog::lyzolda_the_blood_witch_avatar);
    hand(&mut g, 1, catalog::shock());
    hand(&mut g, 2, catalog::shock());
    let was = life(&g, 1);
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    assert_eq!(was - life(&g, 1), 4);
    let kept = hand(&mut g, 0, catalog::forest());
    end_step(&mut g, 0);
    assert_eq!((cards(&g, 1), cards(&g, 2)), (1, 1));
    g.players[0].remove_from_hand(kept);
    end_step(&mut g, 0);
    assert_eq!((cards(&g, 1), cards(&g, 2)), (0, 0));
}

/// What a land gives: Sisay's second mana, Mirri's and the Birds' colors.
#[test]
fn mana_made() {
    let tap = |g: &mut GameState, land: CardId, index: usize| {
        g.players[0].mana_pool.empty();
        g.priority.player_with_priority = 0;
        let act = GameAction::ActivateAbility { card_id: land, ability_index: index, target: None, additional_targets: vec![], x_value: None, mode: None };
        g.perform_action(act).unwrap();
        drain_stack(g);
    };
    let (mut g, _) = with(2, catalog::sisay);
    let f = ready(&mut g, 0, catalog::forest());
    tap(&mut g, f, 0);
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 2);

    let (mut g, _) = with(2, catalog::mirri);
    let f = ready(&mut g, 0, catalog::forest());
    script(&mut g, [DecisionAnswer::Color(Color::Red)]);
    tap(&mut g, f, 0);
    assert_eq!((g.players[0].mana_pool.amount(Color::Red), g.players[0].mana_pool.amount(Color::Green)), (1, 0));

    let (mut g, _) = with(2, catalog::birds_of_paradise_avatar);
    let f = ready(&mut g, 0, catalog::forest());
    script(&mut g, [DecisionAnswer::Color(Color::Blue)]);
    tap(&mut g, f, 1);
    assert_eq!(g.players[0].mana_pool.amount(Color::Blue), 1);

    // Orcish Squatters: a {C} for each of the opponent's lands. Eladamri: {G}{G}, for each player on their own turn.
    let (mut g, _) = with(2, catalog::orcish_squatters_avatar);
    for _ in 0..3 {
        ready(&mut g, 1, catalog::forest());
    }
    begin(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(g.players[0].mana_pool.total(), 3);
    let (mut g, _) = with(2, catalog::eladamri_lord_of_leaves_avatar);
    for seat in [1, 0] {
        begin(&mut g, seat, TurnStep::PreCombatMain);
        assert_eq!(g.players[seat].mana_pool.amount(Color::Green), 2);
    }
}

/// The abilities you activate, one by one.
#[test]
fn small_activations() {
    let (mut g, gix) = with(2, catalog::gix);
    let dead = bury(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, gix, 0, &[perm(dead)]));
    assert!(in_hand(&g, 0, dead));

    let (mut g, v) = with(2, catalog::sliver_queen_brood_mother);
    assert!(activate(&mut g, v, 0, &[]));
    assert_eq!(named(&g, "Sliver"), 1);

    let (mut g, v) = with(2, catalog::sidar_kondo);
    let b = bear(&mut g, 1);
    assert!(activate(&mut g, v, 0, &[perm(b)]));
    assert_eq!(pt(&g, b), (5, 5));

    let (mut g, v) = with(2, catalog::takara);
    assert!(!activate(&mut g, v, 0, &[Target::Player(1)]), "nothing to sacrifice");
    let b = bear(&mut g, 0);
    let was = life(&g, 1);
    assert!(activate(&mut g, v, 0, &[Target::Player(1)]));
    assert_eq!((was - life(&g, 1), on_board(&g, b)), (1, false));

    for (def, theirs) in [(catalog::xantcha as Card, true), (catalog::loxodon_hierarch_avatar, false)] {
        let (mut g, v) = with(2, def);
        let (a, b) = (bear(&mut g, 0), bear(&mut g, 1));
        ready(&mut g, 0, catalog::forest());
        ready(&mut g, 0, catalog::forest());
        script(&mut g, []);
        g.decider = Box::new(crabomination::decision::AutoDecider);
        assert!(activate(&mut g, v, 0, &[perm(a)]));
        destroy(&mut g, a);
        assert!(on_board(&g, a), "{}", def().name);
        assert_eq!(activate(&mut g, v, 0, &[perm(b)]), theirs);
    }

    let (mut g, v) = with(2, catalog::diamond_faerie_avatar);
    let a = bear(&mut g, 0);
    assert!(!activate(&mut g, v, 0, &[perm(a)]), "no snow in the flood");
    let snow = ready(&mut g, 0, catalog::snow_covered_forest());
    assert!(activate(&mut g, v, 0, &[perm(a)]));
    assert_eq!((pt(&g, a), tapped(&g, snow)), ((3, 3), true));

    let (mut g, v) = with(2, catalog::hells_caretaker_avatar);
    let (a, dead) = (bear(&mut g, 0), bury(&mut g, 0, catalog::craw_wurm()));
    assert!(activate(&mut g, v, 0, &[perm(dead)]));
    assert_eq!((on_board(&g, a), on_board(&g, dead)), (false, true));

    let (mut g, v) = with(2, catalog::maro_avatar);
    let a = bear(&mut g, 0);
    for _ in 0..4 {
        hand(&mut g, 0, catalog::shock());
    }
    assert!(activate(&mut g, v, 0, &[perm(a)]));
    assert_eq!((pt(&g, a), tapped(&g, a)), ((5, 5), true));

    // Ashling: once a game, on your turn.
    let (mut g, v) = with(2, catalog::ashling_the_extinguisher_avatar);
    let (a, land) = (bear(&mut g, 1), ready(&mut g, 1, catalog::forest()));
    g.active_player_idx = 1;
    assert!(!activate(&mut g, v, 0, &[]));
    g.active_player_idx = 0;
    assert!(activate(&mut g, v, 0, &[]));
    assert_eq!((on_board(&g, a), on_board(&g, land)), (false, true));
    assert!(!activate(&mut g, v, 0, &[]));

    // Sisters: a creature that's blocking one of yours.
    let (mut g, v) = with(2, catalog::sisters_of_stone_death_avatar);
    let (a, b, c) = (bear(&mut g, 0), bear(&mut g, 1), bear(&mut g, 1));
    assert!(attack(&mut g, a, 1));
    assert!(block(&mut g, &[(b, a)]));
    assert!(!activate(&mut g, v, 0, &[perm(c)]));
    assert!(activate(&mut g, v, 0, &[perm(b)]));
    assert!(exiled(&g, b));

    // Oracle: the attacker comes home untapped.
    let (mut g, v) = with(2, catalog::oracle);
    let a = bear(&mut g, 0);
    assert!(attack(&mut g, a, 1));
    let was = life(&g, 1);
    assert!(activate(&mut g, v, 0, &[perm(a)]));
    assert!(!tapped(&g, a));
    combat(&mut g);
    assert_eq!(life(&g, 1), was);

    // Eladamri: a point of a Shock is yours.
    let (mut g, v) = with(2, catalog::eladamri);
    let (a, was) = (bear(&mut g, 0), life(&g, 0));
    assert!(activate(&mut g, v, 0, &[perm(a)]));
    cast_by(&mut g, 1, catalog::shock(), &[perm(a)]);
    settle(&mut g);
    assert_eq!((on_board(&g, a), was - life(&g, 0)), (true, 1));
}

/// {X}, and a number chosen at random up to it.
#[test]
fn x_and_chance() {
    let (mut g, v) = with(2, catalog::bosh_iron_golem_avatar);
    let stone = ready(&mut g, 0, catalog::mind_stone());
    let was = life(&g, 1);
    assert!(!activate_x(&mut g, v, 0, &[Target::Player(1)], Some(3), None));
    assert!(activate_x(&mut g, v, 0, &[Target::Player(1)], Some(2), None));
    assert_eq!((was - life(&g, 1), on_board(&g, stone)), (2, false));

    // Figure of Destiny: fewer than X.
    let (mut g, v) = with(2, catalog::figure_of_destiny_avatar);
    let a = bear(&mut g, 0);
    assert!(!activate_x(&mut g, v, 0, &[perm(a)], Some(0), None));
    assert!(activate_x(&mut g, v, 0, &[perm(a)], Some(1), None));
    assert!(!activate_x(&mut g, v, 0, &[perm(a)], Some(1), None));
    assert!(activate_x(&mut g, v, 0, &[perm(a)], Some(2), None));
    assert_eq!(count(&g, a, CounterType::PlusOnePlusOne), 2);

    let mut seen = [false; 4];
    for seed in 0..40 {
        let (mut g, v) = with(2, catalog::jaya_ballard_avatar);
        g.rng.reseed(seed);
        let was = life(&g, 1);
        assert!(activate_x(&mut g, v, 0, &[Target::Player(1)], Some(3), None));
        seen[(was - life(&g, 1)) as usize] = true;
        assert!(!activate_x(&mut g, v, 0, &[Target::Player(1)], Some(3), None), "once each turn");
    }
    assert_eq!(seen, [true; 4]);

    let mut seen = [false; 3];
    for seed in 0..40 {
        let (mut g, v) = with(2, catalog::arcanis_the_omnipotent_avatar);
        g.rng.reseed(seed);
        let a = bear(&mut g, 0);
        assert!(!activate_x(&mut g, v, 0, &[], Some(0), None));
        assert!(activate_x(&mut g, v, 0, &[], Some(2), None));
        assert!(in_hand(&g, 0, a));
        seen[cards(&g, 0) - 1] = true;
    }
    assert_eq!(seen, [true; 3]);

    // Mirror Entity: the chosen type alone.
    let (mut g, v) = with(2, catalog::mirror_entity_avatar);
    let (a, k) = (bear(&mut g, 0), ready(&mut g, 0, catalog::black_knight()));
    script(&mut g, [DecisionAnswer::CreatureType(CreatureType::Bear)]);
    assert!(activate_x(&mut g, v, 0, &[], Some(4), None));
    assert_eq!((pt(&g, a), pt(&g, k)), ((4, 4), (2, 2)));
    assert!(is_a(&g, a, CreatureType::Goblin));

    // Ink-Eyes: X life for a creature card of mana value X.
    let (mut g, v) = with(2, catalog::ink_eyes_servant_of_oni_avatar);
    let (dead, was) = (bury(&mut g, 1, catalog::grizzly_bears()), life(&g, 0));
    assert!(!activate_x(&mut g, v, 0, &[perm(dead)], Some(1), None));
    assert!(activate_x(&mut g, v, 0, &[perm(dead)], Some(2), None));
    assert_eq!((g.battlefield_find(dead).unwrap().controller, was - life(&g, 0)), (0, 2));

    // Momir: any creature of mana value X; once, as a sorcery.
    let (mut g, v) = with(2, catalog::momir_vig_simic_visionary_avatar);
    hand(&mut g, 0, catalog::shock());
    hand(&mut g, 0, catalog::shock());
    assert!(activate_x(&mut g, v, 0, &[], Some(2), None));
    assert!(!activate_x(&mut g, v, 0, &[], Some(2), None));
    assert_eq!(cards(&g, 0), 1);
    let made = g.battlefield.iter().find(|c| c.is_token).unwrap();
    assert!(made.definition.is_creature() && made.definition.cost.cmc() == 2, "{}", made.definition.name);
}

/// "Dies" and "enters", heard from the command zone.
#[test]
fn deaths_and_arrivals() {
    let (mut g, _) = with(2, catalog::teysa_orzhov_scion_avatar);
    let b = bear(&mut g, 1);
    destroy(&mut g, b);
    let spirit = tokens(&g, 0);
    assert!(spirit.len() == 1 && flying(&g, spirit[0]));
    destroy(&mut g, spirit[0]);
    assert!(tokens(&g, 0).is_empty(), "a token leaves none");

    let (mut g, _) = with(2, catalog::fallen_angel_avatar);
    let (a, b, were) = (bear(&mut g, 0), bear(&mut g, 1), (life(&g, 0), life(&g, 1)));
    destroy(&mut g, a);
    destroy(&mut g, b);
    assert_eq!((life(&g, 0) - were.0, were.1 - life(&g, 1)), (1, 1));

    let (mut g, _) = with(2, catalog::rofellos);
    let a = bear(&mut g, 0);
    destroy(&mut g, a);
    assert_eq!(cards(&g, 0), 1);

    let (mut g, _) = with(2, catalog::grinning_demon_avatar);
    let a = bear(&mut g, 0);
    hand(&mut g, 1, catalog::shock());
    destroy(&mut g, a);
    assert_eq!(cards(&g, 1), 0);

    let (mut g, _) = with(2, catalog::volrath);
    let a = bear(&mut g, 0);
    script(&mut g, [yes()]);
    destroy(&mut g, a);
    assert_eq!(g.players[0].library[0].id, a);

    let (mut g, _) = with(2, catalog::murderous_redcap_avatar);
    let was = life(&g, 1);
    enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(life(&g, 1), was, "no counter");
    script(&mut g, [yes(), DecisionAnswer::Target(Target::Player(1))]);
    enters(&mut g, 0, catalog::triskelion());
    assert_eq!(was - life(&g, 1), 4);

    let (mut g, _) = with(2, catalog::akroma_angel_of_wrath_avatar);
    let a = enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(g.computed_permanent(a).unwrap().keywords().len(), 2);
    let b = enters(&mut g, 1, catalog::grizzly_bears());
    assert!(g.computed_permanent(b).unwrap().keywords().is_empty());

    // Flametongue Kavu: the creature deals it, and a token deals none.
    let mut seen = [false; 5];
    for seed in 0..60 {
        let (mut g, _) = with(2, catalog::flametongue_kavu_avatar);
        g.rng.reseed(seed);
        let big = ready(&mut g, 1, catalog::darksteel_colossus());
        script(&mut g, [DecisionAnswer::Target(perm(big))]);
        enters(&mut g, 0, catalog::grizzly_bears());
        let dealt: u32 = g.battlefield.iter().map(|c| c.damage as u32).sum();
        seen[dealt as usize] = true;
    }
    assert_eq!(seen, [true; 5]);

    // Stonehewer Giant: a random Equipment of lesser mana value, on it.
    let (mut g, _) = with(2, catalog::stonehewer_giant_avatar);
    let a = enters(&mut g, 0, catalog::craw_wurm());
    let gear = tokens(&g, 0);
    assert_eq!(gear.len(), 1);
    let gear = g.battlefield_find(gear[0]).unwrap();
    assert!(gear.attached_to == Some(a) && gear.definition.cost.cmc() < 6 && gear.definition.is_equipment());
}

/// CR 702.82 — Kresh hears a creature devoured, as it was, and not one merely sacrificed.
#[test]
fn kresh_hears_the_devoured() {
    let (mut g, _) = with(2, catalog::kresh_the_bloodbraided_avatar);
    // Fed without asking: a token of power 1, a 1/3 as it died.
    let snack = TokenDefinition { name: "Snack".into(), power: 1, toughness: 3, card_types: vec![CardType::Creature], ..Default::default() };
    resolve(&mut g, &crabomination::effect::shortcut::mint_token(snack, 1), CardId(0), 0);
    let fed = tokens(&g, 0)[0];
    cast(&mut g, catalog::thunder_thrash_elder(), &[]);
    settle(&mut g);
    assert!(!on_board(&g, fed));
    let ooze = tokens(&g, 0);
    assert_eq!(ooze.len(), 1);
    assert_eq!((name(&g, ooze[0]), pt(&g, ooze[0])), ("Ooze", (1, 1)));
    let b = bear(&mut g, 0);
    destroy(&mut g, b);
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// Spells cast: a Saproling, a card for {1}, a Sliver instead.
#[test]
fn spells_cast() {
    let (mut g, _) = with(2, catalog::erhnam_djinn_avatar);
    cast(&mut g, catalog::grizzly_bears(), &[]);
    cast(&mut g, catalog::sol_ring(), &[]);
    assert_eq!(named(&g, "Saproling"), 1);

    let (mut g, _) = with(2, catalog::stalking_tiger_avatar);
    script(&mut g, [yes()]);
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(cards(&g, 0), 1);

    let (mut g, _) = with(2, catalog::sliver_queen_avatar);
    let was = cast(&mut g, catalog::craw_wurm(), &[]);
    settle(&mut g);
    assert!(exiled(&g, was));
    let made: Vec<_> = tokens(&g, 0);
    assert!(made.len() <= 1, "there may be no Sliver of mana value 6");
    let was = cast(&mut g, catalog::grizzly_bears(), &[]);
    settle(&mut g);
    assert!(exiled(&g, was));
    let sliver = *tokens(&g, 0).last().unwrap();
    let c = g.battlefield_find(sliver).unwrap();
    assert!(c.definition.has_creature_type(CreatureType::Sliver) && c.definition.cost.cmc() == 2, "{}", c.definition.name);
    // A Sliver is left alone.
    let muscle = cast(&mut g, catalog::muscle_sliver(), &[]);
    assert!(on_board(&g, muscle));

    // Enigma Sphinx: a lesser colored artifact, played free, once a turn.
    let (mut g, _) = with(2, catalog::enigma_sphinx_avatar);
    library(&mut g, 0, &[catalog::sol_ring, catalog::etherium_sculptor, catalog::forest]);
    script(&mut g, [yes()]);
    cast(&mut g, catalog::sphinx_of_the_steel_wind(), &[]);
    settle(&mut g);
    assert_eq!((named(&g, "Etherium Sculptor"), named(&g, "Sphinx of the Steel Wind"), g.players[0].library.len()), (1, 1, 2));
}

/// Upkeeps and draw steps.
#[test]
fn steps() {
    let (mut g, _) = with(2, catalog::prodigal_sorcerer_avatar);
    library(&mut g, 0, &[catalog::shock, catalog::forest]);
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert_eq!((g.players[0].graveyard.len(), g.players[0].library.len()), (1, 1));

    let (mut g, _) = with(2, catalog::royal_assassin_avatar);
    let was = life(&g, 0);
    upkeep(&mut g, 0);
    assert_eq!((cards(&g, 0), was - life(&g, 0)), (1, 1));

    let (mut g, _) = with(3, catalog::rumbling_slum_avatar);
    let was = [1, 2].map(|p| life(&g, p));
    upkeep(&mut g, 0);
    assert_eq!([1, 2].map(|p| life(&g, p)), was.map(|l| l - 1));

    let (mut g, _) = with(2, catalog::morinfen_avatar);
    bear(&mut g, 0);
    bear(&mut g, 0);
    let was = life(&g, 0);
    upkeep(&mut g, 0);
    assert_eq!(was - life(&g, 0), 2);

    let (mut g, _) = with(2, catalog::hermit_druid_avatar);
    library(&mut g, 0, &[catalog::shock, catalog::forest]);
    upkeep(&mut g, 0);
    assert_eq!((named(&g, "Forest"), g.players[0].library.len()), (1, 1));

    let (mut g, _) = with(2, catalog::oni_of_wild_places_avatar);
    let a = bear(&mut g, 0);
    upkeep(&mut g, 0);
    assert!(in_hand(&g, 0, a));

    // Mayael: five power to hand; anything else may go under.
    for (top, hand_size) in [(catalog::craw_wurm as Card, 1), (catalog::grizzly_bears, 0)] {
        let (mut g, _) = with(2, catalog::mayael_the_anima_avatar);
        library(&mut g, 0, &[top, catalog::forest]);
        script(&mut g, [yes()]);
        upkeep(&mut g, 0);
        assert_eq!(cards(&g, 0), hand_size);
        assert_eq!(g.players[0].library[0].definition.name, "Forest");
    }

    // Karona: one of yours for one of theirs.
    let (mut g, _) = with(2, catalog::karona_false_god_avatar);
    let (a, b) = (bear(&mut g, 0), bear(&mut g, 1));
    upkeep(&mut g, 0);
    assert_eq!([a, b].map(|id| g.battlefield_find(id).unwrap().controller), [1, 0]);

    // Starke and Gerrard.
    let (mut g, _) = with(2, catalog::starke);
    let kept = hand(&mut g, 0, catalog::shock());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![kept])]);
    begin(&mut g, 0, TurnStep::Draw);
    assert_eq!((cards(&g, 0), g.players[0].library.last().unwrap().id), (1, kept));
    let (mut g, _) = with(2, catalog::gerrard);
    begin(&mut g, 0, TurnStep::Draw);
    assert_eq!(cards(&g, 0), 1);

    // Frenetic Efreet: about half the flips are won.
    let won = (0..20)
        .filter(|&seed| {
            let (mut g, _) = with(2, catalog::frenetic_efreet_avatar);
            g.rng.reseed(seed);
            end_step(&mut g, 0);
            g.players[0].extra_turns > 0
        })
        .count();
    assert!((3..18).contains(&won), "{won}");
}

/// Necropotence Avatar — no draw step, and one more each turn but the first.
#[test]
fn necropotence_counts() {
    let (mut g, v) = with(2, catalog::necropotence_avatar);
    let was = life(&g, 0);
    g.turn_number = 1;
    end_step(&mut g, 0);
    assert_eq!((cards(&g, 0), life(&g, 0)), (0, was));
    g.turn_number = 3;
    end_step(&mut g, 0);
    end_step(&mut g, 0);
    assert_eq!((cards(&g, 0), was - life(&g, 0)), (3, 3));
    assert_eq!(g.players[0].command.iter().find(|c| c.id == v).unwrap().counter_count(CounterType::Death), 2);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let had = cards(&g, 0);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(cards(&g, 0), had + 3, "the end step's three, and no draw step");
}

/// Combat: what is struck, what strikes, what gets through.
#[test]
fn blows() {
    let (mut g, _) = with(2, catalog::ashnod);
    let b = bear(&mut g, 1);
    g.active_player_idx = 1;
    assert!(attack(&mut g, b, 0));
    combat(&mut g);
    settle(&mut g);
    assert!(in_graveyard(&g, 1, b));

    let (mut g, _) = with(2, catalog::greven_il_vec);
    let (a, big) = (bear(&mut g, 0), wurm(&mut g, 1));
    fight_out(&mut g, &[(a, 1)], &[(big, a)]);
    assert!(in_graveyard(&g, 1, big));

    let (mut g, _) = with(2, catalog::rith_the_awakener_avatar);
    let a = bear(&mut g, 0);
    script(&mut g, [yes()]);
    flood(&mut g, 0);
    assert!(attack(&mut g, a, 1));
    for _ in 0..5 {
        ready(&mut g, 0, catalog::forest());
    }
    combat(&mut g);
    assert_eq!(named(&g, "Dragon"), 1);

    let (mut g, _) = with(2, catalog::higure_the_still_wind_avatar);
    library(&mut g, 0, &[catalog::shock, catalog::craw_wurm, catalog::forest]);
    let a = bear(&mut g, 0);
    fight_out(&mut g, &[(a, 1)], &[]);
    assert_eq!(g.players[0].hand[0].definition.name, "Craw Wurm");

    let (mut g, _) = with(2, catalog::dauntless_escort_avatar);
    let a = bear(&mut g, 0);
    bear(&mut g, 0);
    bear(&mut g, 0);
    assert!(attack(&mut g, a, 1));
    assert_eq!(pt(&g, a), (5, 5));

    let (mut g, _) = with(2, catalog::mirri_the_cursed_avatar);
    let (a, b) = (bear(&mut g, 0), bear(&mut g, 1));
    assert!(!activate(&mut g, a, 0, &[perm(a)]), "another");
    assert!(activate(&mut g, a, 0, &[perm(b)]));
    assert_eq!((pt(&g, a), pt(&g, b)), ((3, 3), (1, 1)));

    // Phage, both ways round.
    let (mut g, v) = with(2, catalog::phage_the_untouchable_avatar);
    let was = life(&g, 0);
    let b = bear(&mut g, 1);
    g.active_player_idx = 1;
    assert!(activate(&mut g, v, 0, &[]));
    assert!(attack(&mut g, b, 0));
    combat(&mut g);
    settle(&mut g);
    assert_eq!((in_graveyard(&g, 1, b), was - life(&g, 0)), (true, 3));
    let (mut g, v) = with(2, catalog::phage_the_untouchable_avatar);
    let (a, big) = (bear(&mut g, 0), wurm(&mut g, 1));
    assert!(activate(&mut g, v, 1, &[perm(a)]));
    fight_out(&mut g, &[(a, 1)], &[(big, a)]);
    assert!(in_graveyard(&g, 1, big));
}

/// Stuffy Doll — every time that source hurts you this turn, half to you and half to them.
#[test]
fn stuffy_doll_shares_the_pain() {
    let (mut g, v) = with(2, catalog::stuffy_doll_avatar);
    let sting = ready(&mut g, 1, catalog::prodigal_sorcerer());
    let big = wurm(&mut g, 1);
    script(&mut g, [DecisionAnswer::Cards(vec![big])]);
    assert!(activate(&mut g, v, 0, &[Target::Player(1)]));
    let were = (life(&g, 0), life(&g, 1));
    g.active_player_idx = 1;
    assert!(attack(&mut g, big, 0));
    combat(&mut g);
    assert_eq!((were.0 - life(&g, 0), were.1 - life(&g, 1)), (3, 3));
    assert!(activate_by(&mut g, 1, sting, 0, &[Target::Player(0)]));
    drain_stack(&mut g);
    assert_eq!(were.0 - life(&g, 0), 4, "another source is not covered");
    assert!(!activate(&mut g, v, 0, &[Target::Player(1)]), "once each turn");
}

/// Everyone at once: Tradewind Rider's toll, Peacekeeper's Arrests, Braids' three gifts.
#[test]
fn each_player() {
    let (mut g, v) = with(3, catalog::tradewind_rider_avatar);
    let all = [0, 1, 2].map(|p| ready(&mut g, p, catalog::sol_ring()));
    let were = [0, 1, 2].map(|p| life(&g, p));
    assert!(activate(&mut g, v, 0, &[]));
    for p in 0..3 {
        assert!(in_hand(&g, p, all[p]) != (were[p] - life(&g, p) == 2), "seat {p} did one or the other");
    }

    let (mut g, v) = with(3, catalog::peacekeeper_avatar);
    let b = bear(&mut g, 1);
    assert!(activate(&mut g, v, 0, &[]));
    let arrest = of_name(&g, "Arrest");
    assert_eq!(arrest.len(), 1);
    assert_eq!(g.battlefield_find(arrest[0]).unwrap().attached_to, Some(b));

    let (mut g, v) = with(2, catalog::braids_conjurer_adept_avatar);
    for p in 0..2 {
        for c in [catalog::forest(), catalog::sol_ring(), catalog::craw_wurm()] {
            hand(&mut g, p, c);
        }
    }
    for i in 0..3 {
        script(&mut g, [yes(), yes()]);
        g.decider = Box::new(crabomination::decision::AutoDecider);
        assert!(activate(&mut g, v, i, &[]));
    }
    assert_eq!((named(&g, "Forest"), named(&g, "Sol Ring"), named(&g, "Craw Wurm")), (2, 2, 2));
    assert!(of_name(&g, "Forest").iter().all(|&id| tapped(&g, id)));
    g.active_player_idx = 1;
    assert!(!activate(&mut g, v, 2, &[]), "as a sorcery");
}

/// Copies, twins and strangers: Sakashima, Viridian Zealot, Eight-and-a-Half-Tails, the Wild Hunt.
#[test]
fn shapes_and_twins() {
    let (mut g, v) = with(2, catalog::sakashima_the_impostor_avatar);
    let (a, big) = (bear(&mut g, 0), wurm(&mut g, 1));
    assert!(activate(&mut g, v, 0, &[perm(big)]));
    assert_eq!((pt(&g, a), name(&g, a)), ((6, 4), "Grizzly Bears"));

    let (mut g, v) = with(2, catalog::viridian_zealot_avatar);
    library(&mut g, 0, &[catalog::shock, catalog::grizzly_bears]);
    let (a, ring) = (bear(&mut g, 0), ready(&mut g, 1, catalog::sol_ring()));
    assert!(activate(&mut g, v, 0, &[perm(ring)]));
    assert!(!on_board(&g, a) && !on_board(&g, ring));
    assert_eq!(g.players[0].hand[0].definition.name, "Grizzly Bears");

    let (mut g, v) = with(2, catalog::eight_and_a_half_tails_avatar);
    let a = bear(&mut g, 0);
    for n in 1..=5 {
        assert!(activate(&mut g, v, 0, &[perm(a)]));
        let warded = Color::ALL.into_iter().filter(|c| has(&g, a, Keyword::Protection(*c))).count();
        assert_eq!(warded, n, "a color it isn't protected from yet");
    }

    let mut kinds = std::collections::BTreeSet::new();
    for seed in 0..40 {
        let (mut g, v) = with(2, catalog::master_of_the_wild_hunt_avatar);
        g.rng.reseed(seed);
        assert!(activate(&mut g, v, 0, &[]));
        let t = tokens(&g, 0)[0];
        kinds.insert((name(&g, t), pt(&g, t)));
    }
    assert_eq!(kinds.into_iter().collect::<Vec<_>>(), [("Antelope", (2, 3)), ("Cat", (3, 2)), ("Rhino", (4, 4)), ("Wolf", (2, 2))]);
}

/// Jhoira's three random instants, or sorceries, and Maelstrom Archangel's card at a creature's cost.
#[test]
fn random_copies() {
    let (mut g, v) = with(2, catalog::jhoira_of_the_ghitu_avatar);
    hand(&mut g, 0, catalog::forest());
    let asked = |g: &GameState| match &g.pending_decision.as_ref().unwrap().decision {
        crabomination::decision::Decision::ChooseOption { options, .. } => options.clone(),
        d => panic!("{d:?}"),
    };
    g.players[0].wants_ui = true;
    flood(&mut g, 0);
    assert!(activate_by(&mut g, 0, v, 0, &[]));
    for _ in 0..8 {
        if g.pending_decision.is_none() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
    }
    let ballot = asked(&g);
    assert_eq!((ballot.len(), ballot.last().unwrap().as_str()), (4, "None"));
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Amount(3))).unwrap();
    assert!(g.stack.is_empty() && g.pending_decision.is_none());
    g.players[0].wants_ui = false;
    hand(&mut g, 0, catalog::forest());
    g.active_player_idx = 1;
    assert!(!activate(&mut g, v, 1, &[]), "sorceries as a sorcery");

    let (mut g, _) = with(2, catalog::maelstrom_archangel_avatar);
    let a = bear(&mut g, 0);
    bear(&mut g, 0);
    g.players[0].wants_ui = true;
    for _ in 0..3 {
        ready(&mut g, 0, catalog::forest());
    }
    assert!(attack(&mut g, a, 1));
    for _ in 0..12 {
        if g.pending_decision.is_some() {
            break;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    let ballot = asked(&g);
    assert_eq!(ballot.len(), 2, "one for the one that connected: {ballot:?}");
    let drawn = catalog::lookup_arc_by_name(&ballot[0]).unwrap();
    assert_eq!(drawn.cost, catalog::grizzly_bears().cost);
}

/// Haakon — a creature card cast again from the graveyard, a black Zombie Knight that is exiled when it dies.
#[test]
fn haakon_raises_knights() {
    let (mut g, v) = with(2, catalog::haakon_stromgald_scourge_avatar);
    let (dead, was) = (bury(&mut g, 0, catalog::grizzly_bears()), life(&g, 0));
    assert!(activate(&mut g, v, 0, &[perm(dead)]));
    assert_eq!(was - life(&g, 0), 1);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastFromZoneWithoutPaying { card_id: dead, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    settle(&mut g);
    let c = g.computed_permanent(dead).unwrap();
    assert!(is_a(&g, dead, CreatureType::Zombie) && is_a(&g, dead, CreatureType::Knight) && !is_a(&g, dead, CreatureType::Bear));
    assert_eq!(c.colors.to_vec(), [Color::Black]);
    destroy(&mut g, dead);
    assert!(exiled(&g, dead));
    let plain = bear(&mut g, 0);
    destroy(&mut g, plain);
    assert!(in_graveyard(&g, 0, plain));
}

/// CR 707.2 — Dakkon: a colored card played as a basic of its color, itself again once it leaves.
#[test]
fn dakkon_plays_cards_as_lands() {
    let (mut g, _) = with(2, catalog::dakkon_blackblade_avatar);
    let (ring, a, b) = (hand(&mut g, 0, catalog::sol_ring()), hand(&mut g, 0, catalog::grizzly_bears()), hand(&mut g, 0, catalog::shock()));
    assert!(!play_land(&mut g, ring), "colorless");
    assert!(play_land(&mut g, a));
    assert_eq!(name(&g, a), "Forest");
    assert!(!play_land(&mut g, b), "one land a turn");
    destroy(&mut g, a);
    assert_eq!(g.players[0].graveyard[0].definition.name, "Grizzly Bears");
    let (mut g, _) = with(2, catalog::titania);
    let a = hand(&mut g, 0, catalog::grizzly_bears());
    assert!(!play_land(&mut g, a));
}

/// CR 702.84 — Malfegor knows what was unearthed.
#[test]
fn malfegor_and_the_unearthed() {
    let (mut g, _) = with(2, catalog::malfegor_avatar);
    let dead = bury(&mut g, 0, catalog::hellspark_elemental());
    assert!(activate(&mut g, dead, 0, &[]));
    settle(&mut g);
    assert_eq!(pt(&g, dead), (6, 1));
    end_step(&mut g, 0);
    settle(&mut g);
    assert!(!exiled(&g, dead) && g.players[0].library.iter().any(|c| c.id == dead));
    let plain = enters(&mut g, 0, catalog::hellspark_elemental());
    assert_eq!(pt(&g, plain), (3, 1));
}

/// Platinum Angel — with all four kinds, and not with three.
#[test]
fn platinum_angel_needs_all_four() {
    for (all, over) in [(true, false), (false, true)] {
        let (mut g, _) = with(2, catalog::platinum_angel_avatar);
        ready(&mut g, 0, catalog::sol_ring());
        bear(&mut g, 0);
        ready(&mut g, 0, catalog::forest());
        if all {
            ready(&mut g, 0, catalog::glorious_anthem());
        }
        g.players[0].life = 0;
        settle(&mut g);
        assert_eq!(g.is_game_over(), over);
    }
}

/// CR 103.6 — what an avatar does as the game begins.
#[test]
fn at_the_beginning_of_the_game() {
    let (mut g, _) = with(2, catalog::elvish_champion_avatar);
    start(&mut g);
    let elf = tokens(&g, 0);
    assert_eq!((elf.len(), name(&g, elf[0])), (1, "Elf"));

    let (mut g, _) = with(2, catalog::ink_eyes_servant_of_oni_avatar);
    hand(&mut g, 1, catalog::forest());
    let shock = hand(&mut g, 1, catalog::shock());
    start(&mut g);
    assert!(in_graveyard(&g, 1, shock) && cards(&g, 1) == 1);

    let (mut g, _) = with(2, catalog::seshiro_the_anointed_avatar);
    script(&mut g, [DecisionAnswer::CreatureType(CreatureType::Goblin)]);
    start(&mut g);
    let (a, b) = (bear(&mut g, 0), bear(&mut g, 1));
    let goblin = |id| is_a(&g, id, CreatureType::Goblin);
    assert_eq!((goblin(a), goblin(b)), (true, false));
    assert!(is_a(&g, a, CreatureType::Bear));

    // Maralen: three life, no draws, and one of the top three each draw step.
    let (mut g, _) = with(2, catalog::maralen_of_the_mornsong_avatar);
    let was = life(&g, 0);
    script(&mut g, [DecisionAnswer::Amount(3)]);
    start(&mut g);
    assert_eq!(was - life(&g, 0), 3);
    draws(&mut g, 0, 2);
    assert_eq!(cards(&g, 0), 0);
    library(&mut g, 0, &[catalog::forest, catalog::shock, catalog::craw_wurm, catalog::sol_ring]);
    let want = g.players[0].library[2].id;
    script(&mut g, [DecisionAnswer::Cards(vec![want])]);
    begin(&mut g, 0, TurnStep::Draw);
    assert_eq!((cards(&g, 0), g.players[0].library.len(), in_hand(&g, 0, want)), (1, 3, true));
}
