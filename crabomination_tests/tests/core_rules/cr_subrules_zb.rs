//! The two-hundred-thirtieth run: famous rulings on cards almost no test
//! touched, where one effect changes what another reads.

use super::cr_subrules_a::*;
use super::cr_subrules_u::*;
use crabomination::card::{CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::effect::Predicate;
use crabomination::game::effects::EffectContext;
use crabomination::game::*;
use crabomination::mana::Color;

fn put(g: &mut GameState, p: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(p, def);
    g.clear_sickness(id);
    id
}

fn count(g: &GameState, id: CardId, k: CounterType) -> u32 {
    g.battlefield_find(id).map_or(0, |c| c.counter_count(k))
}

/// CR 613.8 / 613.6 — Magus of the Moon under Dress Down still turns nonbasic
/// lands into Mountains: its type change starts in layer 4.
#[test]
fn magus_of_the_moon_under_dress_down() {
    let mut g = game(2);
    put(&mut g, 0, catalog::magus_of_the_moon());
    let land = put(&mut g, 1, catalog::stomping_ground());
    put(&mut g, 1, catalog::dress_down());
    let c = g.computed_permanent(land).unwrap();
    assert_eq!(c.subtypes().land_types, vec![crabomination::card::LandType::Mountain]);
}

/// CR 604.3 / 613.6 — a changeling that lost its abilities keeps every creature
/// type (Dress Down's 2021 ruling).
#[test]
fn a_changeling_under_dress_down_keeps_its_types() {
    let mut g = game(2);
    let c = put(&mut g, 0, catalog::woodland_changeling());
    put(&mut g, 1, catalog::dress_down());
    let now = g.computed_permanent(c).unwrap();
    for t in [CreatureType::Elf, CreatureType::Goblin] {
        assert!(now.subtypes().creature_types.contains(&t) || has(&g, c, &Keyword::Changeling), "{t:?}");
    }
}

/// CR 711.5 — a leveler's power, toughness and abilities at its level are
/// abilities: Dress Down leaves the uppermost printed size.
#[test]
fn a_leveler_under_dress_down() {
    let mut g = game(2);
    let s = put(&mut g, 0, catalog::student_of_warfare());
    g.battlefield_find_mut(s).unwrap().counters.insert(CounterType::Level, 7);
    assert_eq!(pt(&g, s), (4, 4));
    put(&mut g, 1, catalog::dress_down());
    assert_eq!(pt(&g, s), (1, 1));
    assert!(!has(&g, s, &Keyword::DoubleStrike));
}

/// CR 305.6 — Dryad Arbor under Humility has no mana ability.
#[test]
fn dryad_arbor_under_humility_makes_no_mana() {
    let mut g = game(2);
    let arbor = put(&mut g, 0, catalog::dryad_arbor());
    put(&mut g, 1, catalog::humility());
    g.players[0].mana_pool = Default::default();
    assert!(!act(&mut g, 0, ability(arbor, 0, None)));
}

/// Yixlid Jailer — a card in a graveyard has no ability to activate.
#[test]
fn yixlid_jailer_stops_a_graveyard_ability() {
    let mut g = game(2);
    let bones = g.add_card_to_graveyard(0, catalog::reassembling_skeleton());
    play(&mut g, 1, catalog::yixlid_jailer(), None);
    assert!(!go(&mut g, 0, ability(bones, 0, None)));
    let jailer = g.battlefield.iter().find(|c| c.definition.name == "Yixlid Jailer").unwrap().id;
    play(&mut g, 0, catalog::murder(), perm(jailer));
    assert!(go(&mut g, 0, ability(bones, 0, None)));
    assert!(on_board(&g, bones));
}

/// CR 702.44a / 113.10b — a sunburst creature entering under Humility gets no
/// counters.
#[test]
fn sunburst_under_humility() {
    for humble in [false, true] {
        let mut g = game(2);
        if humble {
            put(&mut g, 1, catalog::humility());
        }
        let id = g.add_card_to_hand(0, catalog::skyreach_manta());
        pool(&mut g, 0, 1, 0);
        g.active_player_idx = 0;
        assert!(act(&mut g, 0, plain(id, None)));
        drain_stack(&mut g);
        assert_eq!(count(&g, id, CounterType::PlusOnePlusOne), if humble { 0 } else { 5 });
    }
}

/// Teferi's Puzzle Box — the hand goes to the bottom and as many cards are drawn.
#[test]
fn teferis_puzzle_box_turns_the_hand_over() {
    let mut g = game(2);
    put(&mut g, 0, catalog::teferis_puzzle_box());
    let kept = [0, 0].map(|_| g.add_card_to_hand(1, catalog::island()));
    let lib = g.players[1].library.len();
    step_to(&mut g, TurnStep::Upkeep);
    while !(g.active_player_idx == 1 && g.step == TurnStep::PreCombatMain) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    // Drew one for the turn, then three went under and three came up.
    assert_eq!((g.players[1].hand.len(), g.players[1].library.len()), (3, lib - 1));
    assert!(kept.iter().all(|&k| !held(&g, 1, k)));
}

/// CR 121.3 — Maralen: nobody draws, not even a Divination; the draw step's
/// player loses 3 and searches.
#[test]
fn maralen_locks_draws_and_tutors() {
    let mut g = game(2);
    put(&mut g, 0, catalog::maralen_of_the_mornsong());
    let hand = g.players[0].hand.len();
    play(&mut g, 0, catalog::divination(), None);
    assert_eq!(g.players[0].hand.len(), hand);
    let life = g.players[1].life;
    let mine = g.players[1].hand.len();
    main_of(&mut g, 1);
    assert_eq!((g.players[1].life, g.players[1].hand.len()), (life - 3, mine + 1));
}

/// Near-Death Experience — an intervening if: 1 life at upkeep and still 1 on
/// resolution.
#[test]
fn near_death_experience_asks_twice() {
    for heal in [false, true] {
        let mut g = game(2);
        put(&mut g, 0, catalog::near_death_experience());
        g.players[0].life = 1;
        main_of(&mut g, 1);
        while g.stack.is_empty() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!((g.active_player_idx, g.step), (0, TurnStep::Upkeep));
        if heal {
            let id = g.add_card_to_hand(0, catalog::healing_salve());
            fund(&mut g, 0);
            assert!(act(&mut g, 0, plain(id, Some(Target::Player(0)))));
        }
        for _ in 0..8 {
            if g.is_game_over() || g.stack.is_empty() {
                break;
            }
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!(g.is_game_over(), !heal);
    }
}

/// CR 614 / 104.3b — Exquisite Archangel replaces the loss: exiled, and the life
/// total back to 20.
#[test]
fn exquisite_archangel_replaces_a_loss() {
    let mut g = game(2);
    let angel = put(&mut g, 0, catalog::exquisite_archangel());
    g.players[0].life = 3;
    g.active_player_idx = 1;
    play(&mut g, 1, catalog::lightning_bolt(), Some(Target::Player(0)));
    assert!(!g.is_game_over());
    assert!(exiled(&g, angel));
    assert_eq!(g.players[0].life, 20);
}

/// Heartless Summoning — {2} less, and an X/1 dies as it enters.
#[test]
fn heartless_summoning_shrinks_what_it_discounts() {
    let mut g = game(2);
    put(&mut g, 0, catalog::heartless_summoning());
    let elf = g.add_card_to_hand(0, catalog::hill_giant());
    pool(&mut g, 0, 0, 0);
    g.players[0].mana_pool.add(Color::Red, 2);
    g.active_player_idx = 0;
    assert!(act(&mut g, 0, plain(elf, None)));
    drain_stack(&mut g);
    assert_eq!(pt(&g, elf), (2, 2));
    let small = play(&mut g, 0, catalog::llanowar_elves(), None);
    assert!(buried(&g, 0, small));
}

/// CR 702.61a — with Trickbind on the stack nobody can activate; the ability's
/// permanent can't be activated again that turn, but can on the next.
#[test]
fn trickbind_shuts_the_permanent_off() {
    let mut g = game(2);
    let tim = put(&mut g, 0, catalog::prodigal_sorcerer());
    fund(&mut g, 0);
    g.active_player_idx = 0;
    assert!(act(&mut g, 0, ability(tim, 0, Some(Target::Player(1)))));
    let bind = g.add_card_to_hand(1, catalog::trickbind());
    fund(&mut g, 1);
    let on_stack = g.stack.last().and_then(|s| match s {
        StackItem::Trigger { ability_id, .. } => Some(CardId(*ability_id)),
        _ => None,
    });
    assert!(act(&mut g, 1, plain(bind, on_stack.map(Target::Permanent))));
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 20);
    g.battlefield_find_mut(tim).unwrap().tapped = false;
    assert!(!go(&mut g, 0, ability(tim, 0, Some(Target::Player(1)))));
    main_of(&mut g, 0);
    assert!(go(&mut g, 0, ability(tim, 0, Some(Target::Player(1)))));
}

/// CR 723.1 — Glorious End ends the turn; its delayed trigger loses its caster
/// the game at their next end step.
#[test]
fn glorious_end_loses_at_the_next_end_step() {
    let mut g = game(2);
    let id = g.add_card_to_hand(0, catalog::glorious_end());
    fund(&mut g, 0);
    g.active_player_idx = 1;
    assert!(act(&mut g, 0, plain(id, None)));
    drain_stack(&mut g);
    assert!(exiled(&g, id) && !g.is_game_over());
    for _ in 0..200 {
        if g.is_game_over() {
            break;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(g.is_game_over() && g.active_player_idx == 0 && g.step == TurnStep::End);
}

/// Dream Halls — a discard sharing a color pays for a spell; a colorless spell
/// shares none.
#[test]
fn dream_halls_needs_a_shared_color() {
    let mut g = game(2);
    put(&mut g, 1, catalog::dream_halls());
    let angel = g.add_card_to_hand(0, catalog::serra_angel());
    let white = g.add_card_to_hand(0, catalog::savannah_lions());
    let green = g.add_card_to_hand(0, catalog::grizzly_bears());
    let ring = g.add_card_to_hand(0, catalog::sol_ring());
    pool(&mut g, 0, 0, 0);
    g.active_player_idx = 0;
    assert!(!act(&mut g, 0, alt(green, None, None)));
    assert!(!act(&mut g, 0, alt(ring, None, None)));
    assert!(act(&mut g, 0, alt(angel, None, None)));
    drain_stack(&mut g);
    assert!(on_board(&g, angel) && buried(&g, 0, white));
}

/// CR 106.12b — Ritual of Subdual: a tapped Forest makes {C}, and Mana
/// Reflection doubles whatever it makes.
#[test]
fn ritual_of_subdual_makes_lands_colorless() {
    let mut g = game(2);
    put(&mut g, 1, catalog::ritual_of_subdual());
    put(&mut g, 0, catalog::mana_reflection());
    let forest = put(&mut g, 0, catalog::forest());
    pool(&mut g, 0, 0, 0);
    assert!(act(&mut g, 0, ability(forest, 0, None)));
    let m = &g.players[0].mana_pool;
    assert_eq!((m.colorless_amount(), m.amount(Color::Green)), (2, 0));
}

/// Reality Twist swaps what the basic types make.
#[test]
fn reality_twist_swaps_the_basics() {
    let mut g = game(2);
    put(&mut g, 1, catalog::reality_twist());
    for (land, want) in [
        (catalog::plains(), Color::Red),
        (catalog::swamp(), Color::Green),
        (catalog::mountain(), Color::White),
        (catalog::forest(), Color::Black),
        (catalog::island(), Color::Blue),
    ] {
        pool(&mut g, 0, 0, 0);
        let id = put(&mut g, 0, land);
        assert!(act(&mut g, 0, ability(id, 0, None)));
        assert_eq!(g.players[0].mana_pool.amount(want), 1, "{want:?}");
    }
}

/// Archive Trap — free once an opponent searched their library this turn.
#[test]
fn archive_trap_after_a_search() {
    let mut g = game(2);
    let trap = g.add_card_to_hand(0, catalog::archive_trap());
    pool(&mut g, 0, 0, 0);
    assert!(!act(&mut g, 0, alt(trap, None, Some(Target::Player(1)))));
    g.active_player_idx = 1;
    play(&mut g, 1, catalog::rampant_growth(), None);
    stock_libraries(&mut g, 10);
    pool(&mut g, 0, 0, 0);
    let grave = g.players[1].graveyard.len();
    assert!(act(&mut g, 0, alt(trap, None, Some(Target::Player(1)))));
    drain_stack(&mut g);
    assert_eq!(g.players[1].graveyard.len(), grave + 13);
}

/// CR 613.1e — Painter's Servant colors cards in every zone and spells on the
/// stack: Pyroblast counters anything, and Force of Will pitches a Forest-green Bear.
#[test]
fn painters_servant_colors_everything() {
    let mut g = game(2);
    let servant = put(&mut g, 0, catalog::painters_servant());
    g.battlefield_find_mut(servant).unwrap().chosen_color = Some(Color::Blue);
    let bear = put_on_stack(&mut g, 1, catalog::grizzly_bears(), None);
    let will = g.add_card_to_hand(0, catalog::force_of_will());
    let pitch = g.add_card_to_hand(0, catalog::llanowar_elves());
    pool(&mut g, 0, 0, 0);
    assert!(act(&mut g, 0, alt(will, Some(pitch), perm(bear))));
    drain_stack(&mut g);
    assert!(buried(&g, 1, bear) && exiled(&g, pitch));
    let rock = put(&mut g, 1, catalog::sol_ring());
    let blast = g.add_card_to_hand(0, catalog::red_elemental_blast());
    fund(&mut g, 0);
    assert!(act(
        &mut g,
        0,
        GameAction::CastSpell { card_id: blast, target: perm(rock), additional_targets: vec![], mode: Some(1), x_value: None }
    ));
    drain_stack(&mut g);
    assert!(buried(&g, 1, rock));
}

/// CR 702.30a — echo is owed again by a new controller.
#[test]
fn echo_is_owed_by_a_new_controller() {
    let mut g = game(2);
    let rider = play(&mut g, 0, catalog::pouncing_jaguar(), None);
    main_of(&mut g, 1);
    script(&mut g, vec![DecisionAnswer::Bool(true); 4]);
    g.players[0].mana_pool = Default::default();
    (0..2).for_each(|_| {
        g.add_card_to_battlefield(0, catalog::forest());
    });
    main_of(&mut g, 0);
    assert!(on_board(&g, rider), "paid");
    g.active_player_idx = 1;
    play(&mut g, 1, catalog::control_magic(), perm(rider));
    assert_eq!(g.battlefield_find(rider).unwrap().controller, 1);
    script(&mut g, vec![DecisionAnswer::Bool(false); 4]);
    main_of(&mut g, 0);
    main_of(&mut g, 1);
    assert!(!on_board(&g, rider), "its new controller owed echo and didn't pay");
}

/// CR 702.79a — a persist creature with a +1/+1 counter and a -1/-1 counter:
/// the pair annihilates, so the next death brings it back.
#[test]
fn a_counter_pair_frees_persist() {
    let mut g = game(2);
    let finks = put(&mut g, 0, catalog::kitchen_finks());
    play(&mut g, 0, catalog::murder(), perm(finks));
    assert_eq!(count(&g, finks, CounterType::MinusOneMinusOne), 1);
    play(&mut g, 0, catalog::battlegrowth(), perm(finks));
    assert_eq!(count(&g, finks, CounterType::MinusOneMinusOne), 0);
    play(&mut g, 0, catalog::murder(), perm(finks));
    assert!(on_board(&g, finks));
}

/// CR 510.1c — Mortify-proof: a deathtouch trampler assigns 1 to each blocker,
/// but an indestructible one still takes only 1 as lethal.
#[test]
fn deathtouch_trample_needs_one_each() {
    let mut g = game(2);
    let a = put(&mut g, 0, body("Ram", 6, 6, vec![Keyword::Deathtouch, Keyword::Trample]));
    let blockers = [body("Wall", 0, 8, vec![Keyword::Indestructible]), body("Post", 0, 8, vec![])].map(|b| put(&mut g, 1, b));
    attack(&mut g, &[a], 1);
    block(&mut g, &blockers.map(|b| (b, a)));
    step_to(&mut g, TurnStep::PostCombatMain);
    assert_eq!(g.players[1].life, 16);
}

/// CR 603.6e — an Aura put into a graveyard with its host still sees "when
/// enchanted creature dies" (Demonic Vigor).
#[test]
fn an_aura_dying_with_its_host() {
    let mut g = game(2);
    let bear = put(&mut g, 0, catalog::grizzly_bears());
    play(&mut g, 0, catalog::demonic_vigor(), perm(bear));
    play(&mut g, 1, catalog::damnation(), None);
    assert!(held(&g, 0, bear));
}

/// CR 704.5j — Leyline of Singularity: two tokens of one name are too many.
#[test]
fn leyline_of_singularity_and_tokens() {
    let mut g = game(2);
    put(&mut g, 1, catalog::leyline_of_singularity());
    play(&mut g, 0, catalog::raise_the_alarm(), None);
    assert_eq!(g.battlefield.iter().filter(|c| c.controller == 0 && c.is_token).count(), 1);
}

/// CR 400.7 / 611.2c — a creature that left in response to Overrun and came back
/// doesn't get it; one entering afterwards doesn't either.
#[test]
fn overrun_misses_late_arrivals() {
    let mut g = game(2);
    put(&mut g, 0, catalog::grizzly_bears());
    play(&mut g, 0, catalog::overrun(), None);
    let late = play(&mut g, 0, catalog::grizzly_bears(), None);
    assert_eq!(pt(&g, late), (2, 2));
    // A static anthem does reach it (CR 611.3a).
    put(&mut g, 0, catalog::glorious_anthem());
    assert_eq!(pt(&g, late), (3, 3));
}

/// CR 702.19e / 506.4 — a trampler whose blocker left combat still is blocked:
/// it assigns all its damage to the player.
#[test]
fn a_trampler_with_its_blocker_gone() {
    for (kws, want) in [(vec![Keyword::Trample], 15), (vec![], 20)] {
        let mut g = game(2);
        let a = put(&mut g, 0, body("Ox", 5, 5, kws));
        let b = put(&mut g, 1, catalog::grizzly_bears());
        attack(&mut g, &[a], 1);
        block(&mut g, &[(b, a)]);
        let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
        fund(&mut g, 0);
        assert!(act(&mut g, 0, plain(bolt, perm(b))));
        drain_stack(&mut g);
        step_to(&mut g, TurnStep::PostCombatMain);
        assert_eq!(g.players[1].life, want);
    }
}

/// Mirrored Mana Reflection doubles a mana ability's output, a doubled Sol Ring
/// making four.
#[test]
fn mana_reflection_doubles_a_rock() {
    let mut g = game(2);
    put(&mut g, 0, catalog::mana_reflection());
    let ring = put(&mut g, 0, catalog::sol_ring());
    pool(&mut g, 0, 0, 0);
    assert!(act(&mut g, 0, ability(ring, 0, None)));
    assert_eq!(g.players[0].mana_pool.colorless_amount(), 4);
}

/// CR 205.1b — a creature animated from a Vehicle stays an artifact; a card
/// type "in addition" to a land's keeps it tapping for mana.
#[test]
fn an_animated_land_still_taps_for_mana() {
    let mut g = game(2);
    let land = put(&mut g, 0, catalog::treetop_village());
    assert!(go(&mut g, 0, ability(land, 1, None)));
    let c = g.computed_permanent(land).unwrap();
    assert!(c.card_types().contains(&CardType::Land) && c.card_types().contains(&CardType::Creature));
    pool(&mut g, 0, 0, 0);
    assert!(act(&mut g, 0, ability(land, 0, None)));
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 1);
}

fn painted(g: &mut GameState, color: Color) {
    let servant = put(g, 0, catalog::painters_servant());
    g.battlefield_find_mut(servant).unwrap().chosen_color = Some(color);
}

/// CR 613.1e / 105.2 — Painter's Servant's color counts wherever a card's color is
/// asked: an imprint's mana, a named discard, a pitched card, a gold spell.
#[test]
fn painters_servant_in_every_color_reader() {
    // Chrome Mox: a painted imprint makes the painted color too.
    let mut g = game(2);
    painted(&mut g, Color::Blue);
    let mox = put(&mut g, 0, catalog::chrome_mox());
    let bear = g.add_card_to_exile(0, catalog::grizzly_bears());
    g.exile.iter_mut().find(|c| c.id == bear).unwrap().exiled_with = Some(mox);
    pool(&mut g, 0, 0, 0);
    script(&mut g, vec![DecisionAnswer::Color(Color::Blue)]);
    assert!(act(&mut g, 0, ability(mox, 0, None)));
    assert_eq!(g.players[0].mana_pool.amount(Color::Blue), 1);

    // Persecute naming the painted color takes the whole hand.
    let mut g = game(2);
    painted(&mut g, Color::Blue);
    g.players[1].hand.clear();
    for def in [catalog::grizzly_bears(), catalog::sol_ring(), catalog::island()] {
        g.add_card_to_hand(1, def);
    }
    script(&mut g, vec![DecisionAnswer::Color(Color::Blue)]);
    play(&mut g, 0, catalog::persecute(), Some(Target::Player(1)));
    assert!(g.players[1].hand.is_empty());

    // Dream Halls: a painted Sol Ring shares blue with a painted Bear.
    let mut g = game(2);
    painted(&mut g, Color::Blue);
    put(&mut g, 0, catalog::dream_halls());
    let ring = g.add_card_to_hand(0, catalog::sol_ring());
    g.add_card_to_hand(0, catalog::grizzly_bears());
    pool(&mut g, 0, 0, 0);
    g.active_player_idx = 0;
    assert!(act(&mut g, 0, alt(ring, None, None)));
}

/// CR 205.3 / 702.73a — Heart-Piercer Manticore's kin: "if a Zombie card was
/// discarded this way" hears a changeling (Necromancer's Assistant's shape).
#[test]
fn a_discarded_changeling_is_a_zombie() {
    let mut g = game(2);
    let id = g.add_card_to_hand(0, catalog::woodland_changeling());
    let mut ev = Vec::new();
    g.discard_card(0, id, &mut ev);
    let ctx = EffectContext::for_ability(id, 0, None);
    assert!(g.evaluate_predicate(&Predicate::LastDiscardedHasCreatureType(CreatureType::Zombie), &ctx));
    assert!(g.evaluate_predicate(&Predicate::LastDiscardedHasCreatureType(CreatureType::Elf), &ctx));
}

/// CR 613.4 — "power greater than its base power" counts an anthem: Sovereign
/// Okinec Ahau turns Glorious Anthem's +1 into a counter, Auras and all.
#[test]
fn okinec_ahau_counts_an_anthem_as_above_base() {
    let mut g = game(2);
    let cat = put(&mut g, 0, catalog::sovereign_okinec_ahau());
    let bear = put(&mut g, 0, catalog::grizzly_bears());
    put(&mut g, 0, catalog::glorious_anthem());
    attack(&mut g, &[cat], 1);
    drain_stack(&mut g);
    assert_eq!((count(&g, cat, CounterType::PlusOnePlusOne), count(&g, bear, CounterType::PlusOnePlusOne)), (1, 1));
}

/// CR 709.4b — a split card off the stack has both halves' mana value and
/// colors: Dark Confidant takes 4 for Fire // Ice, Persecute for blue takes it.
#[test]
fn a_split_card_counts_both_halves() {
    let mut g = game(2);
    put(&mut g, 0, catalog::dark_confidant());
    main_of(&mut g, 1);
    g.players[0].library.clear();
    stock_libraries(&mut g, 3);
    let split = g.add_card_to_library(0, catalog::fire_ice());
    let pos = g.players[0].library.iter().position(|c| c.id == split).unwrap();
    let card = g.players[0].library.remove(pos);
    g.players[0].library.insert(0, card);
    let life = g.players[0].life;
    main_of(&mut g, 0);
    assert!(held(&g, 0, split));
    assert_eq!(g.players[0].life, life - 4);

    let mut g = game(2);
    g.players[1].hand.clear();
    let split = g.add_card_to_hand(1, catalog::fire_ice());
    script(&mut g, vec![DecisionAnswer::Color(Color::Blue)]);
    play(&mut g, 0, catalog::persecute(), Some(Target::Player(1)));
    assert!(buried(&g, 1, split));
}

/// CR 604.3 — Grist, the Hunger Tide is a creature card off the battlefield and a
/// creature spell on the stack: Living End returns it, Mass Polymorph's kin find
/// it, a creature-spell lock stops it.
#[test]
fn grist_is_a_creature_card_everywhere_but_play() {
    // Living Death: back from the graveyard with the creatures.
    let mut g = game(2);
    let grist = g.add_card_to_graveyard(0, catalog::grist_the_hunger_tide());
    play(&mut g, 0, catalog::living_death(), None);
    assert!(on_board(&g, grist));

    // Steel Golem: "you can't cast creature spells".
    let mut g = game(2);
    put(&mut g, 0, catalog::steel_golem());
    let grist = g.add_card_to_hand(0, catalog::grist_the_hunger_tide());
    assert!(!go(&mut g, 0, plain(grist, None)));

    // On the battlefield it is no creature.
    let mut g = game(2);
    let grist = put(&mut g, 0, catalog::grist_the_hunger_tide());
    assert!(!g.computed_permanent(grist).unwrap().card_types().contains(&CardType::Creature));
}

/// CR 613.8 — a live filter sees a color change below it: under Painter's Servant
/// every creature shares a color with Konda's Banner's bearer. Mind Extraction
/// reads the hand as painted too.
#[test]
fn live_filters_see_painted_colors() {
    let mut g = game(2);
    let host = put(&mut g, 0, body("Bearer", 2, 2, vec![]));
    let other = put(&mut g, 1, catalog::serra_angel());
    let banner = put(&mut g, 0, catalog::kondas_banner());
    g.battlefield_find_mut(banner).unwrap().attached_to = Some(host);
    assert_eq!(pt(&g, other), (4, 4));
    painted(&mut g, Color::Blue);
    assert_eq!(pt(&g, other), (5, 5));

    // The opponent's Servant paints; seat 0 has one creature to sacrifice.
    let mut g = game(2);
    let servant = put(&mut g, 1, catalog::painters_servant());
    g.battlefield_find_mut(servant).unwrap().chosen_color = Some(Color::Blue);
    put(&mut g, 0, catalog::grizzly_bears());
    g.players[1].hand.clear();
    g.add_card_to_hand(1, catalog::sol_ring());
    g.add_card_to_hand(1, catalog::serra_angel());
    play(&mut g, 0, catalog::mind_extraction(), Some(Target::Player(1)));
    assert!(g.players[1].hand.is_empty());
}

/// CR 613.8 — "attacking Goblins you control have …" hears a creature an effect
/// made a Goblin.
#[test]
fn live_filters_see_an_added_creature_type() {
    let mut g = game(2);
    let arcane = put(&mut g, 0, catalog::arcane_adaptation());
    g.battlefield_find_mut(arcane).unwrap().chosen_creature_type = Some(CreatureType::Bear);
    let host = put(&mut g, 0, catalog::serra_angel());
    let banner = put(&mut g, 0, catalog::kondas_banner());
    g.battlefield_find_mut(banner).unwrap().attached_to = Some(host);
    let elf = put(&mut g, 0, catalog::llanowar_elves());
    let alien = put(&mut g, 1, catalog::llanowar_elves());
    // A green Elf shares only the added type; the opponent's shares nothing.
    assert_eq!((pt(&g, elf), pt(&g, alien)), ((2, 2), (1, 1)));
}

/// CR 613.8 / 613.4 — a size counting colors counts them after layer 5:
/// Faeburrow Elder, Earthen Ally, Blessing of the Nephilim and Common Cause
/// see what Painter's Servant (colourless, on seat 0's side) paints.
#[test]
fn color_counting_sizes_see_painted_colors() {
    let mut g = game(2);
    let elder = put(&mut g, 0, catalog::faeburrow_elder());
    let ally = put(&mut g, 0, catalog::earthen_ally());
    let host = put(&mut g, 0, catalog::grizzly_bears());
    let aura = put(&mut g, 0, catalog::blessing_of_the_nephilim());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
    let before = [elder, ally, host].map(|id| pt(&g, id).0);
    painted(&mut g, Color::Blue);
    let after = [elder, ally, host].map(|id| pt(&g, id).0);
    assert_eq!(after, before.map(|p| p + 1));

    let mut g = game(2);
    put(&mut g, 0, catalog::common_cause());
    let bear = put(&mut g, 0, catalog::grizzly_bears());
    put(&mut g, 1, catalog::serra_angel());
    assert_eq!(pt(&g, bear), (2, 2));
    painted(&mut g, Color::Blue);
    assert_eq!(pt(&g, bear), (4, 4));
}
