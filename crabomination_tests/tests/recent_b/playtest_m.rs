//! `decks::playtest_m` — cards off their names, their dice, their hosts and their strikes.

use crabomination::card::{CardDefinition, CounterType, CreatureType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::{GameAction, GameState, Target, TurnStep, drain_stack};

use super::cmdr_kit::*;

fn names(g: &GameState) -> Vec<&'static str> {
    g.battlefield.iter().map(|c| c.definition.name).collect()
}

// ── Hosts and augments ──────────────────────────────────────────────────────

#[test]
fn finding_an_augment() {
    let mut g = pod(2);
    let shark = on_top(&mut g, 0, catalog::half_shark_half());
    ready(&mut g, 0, catalog::dr_julius_jumblemorph());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![shark])]);
    enters(&mut g, 0, catalog::shaggy_camel());
    drain_stack(&mut g);
    assert!(names(&g).contains(&"Half-Shark, Half-Camel"));
    // Out of the graveyard too; Teacher's Pet reads the library alone.
    let bat = bury(&mut g, 0, catalog::bat());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![bat])]);
    enters(&mut g, 0, catalog::mer_man());
    drain_stack(&mut g);
    assert!(names(&g).contains(&"Bat-Man"));
    let mut g = pod(2);
    let camel = ready(&mut g, 0, catalog::shaggy_camel());
    let robo = on_top(&mut g, 0, catalog::robo());
    let pet = ready(&mut g, 0, catalog::teachers_pet());
    assert!(activate(&mut g, pet, 0, &[perm(camel)]));
    assert_eq!((names(&g), g.find_card_anywhere(robo).is_some()), (vec!["Robo-Camel"], false));
    let kitten = on_top(&mut g, 0, catalog::adorable_kitten());
    script(&mut g, [DecisionAnswer::Search(Some(kitten))]);
    cast(&mut g, catalog::clever_combo(), &[]);
    assert!(in_hand(&g, 0, kitten));
}

#[test]
fn hosts_get_the_better_of_it() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let camel = ready(&mut g, 0, catalog::shaggy_camel());
    cast(&mut g, catalog::success(), &[perm(bear)]);
    cast(&mut g, catalog::success(), &[perm(camel)]);
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Lifelink)), ((4, 4), false));
    assert_eq!((pt(&g, camel), has(&g, camel, Keyword::Lifelink)), ((5, 5), true));
    let mut g = pod(2);
    let camel = ready(&mut g, 0, catalog::shaggy_camel());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::really_epic_punch(), &[perm(camel), perm(giant)]);
    assert_eq!((pt(&g, camel), on_board(&g, giant)), ((5, 5), false));
}

// ── Names ───────────────────────────────────────────────────────────────────

#[test]
fn sweepers_that_read_the_name() {
    let board = |g: &mut GameState| {
        for def in [catalog::grizzly_bears(), catalog::serra_angel(), catalog::ornithopter()] {
            ready(g, 1, def);
        }
    };
    for (card, mode, left) in [
        (catalog::main_event_horizon as fn() -> CardDefinition, 0, vec!["Serra Angel", "Ornithopter"]),
        (catalog::main_event_horizon, 1, vec!["Grizzly Bears"]),
        (catalog::oddly_uneven, 0, vec!["Grizzly Bears", "Serra Angel"]),
        (catalog::oddly_uneven, 1, vec!["Ornithopter"]),
    ] {
        let mut g = pod(2);
        board(&mut g);
        let id = hand(&mut g, 0, card());
        assert!(cast_x(&mut g, id, &[], None, Some(mode)));
        assert_eq!(names(&g), left, "{} mode {mode}", card().name);
    }
}

#[test]
fn letters_are_chosen() {
    // G and S: a Bear and an Angel, not the Ornithopter.
    let mut g = pod(2);
    let ids = [catalog::grizzly_bears(), catalog::serra_angel(), catalog::ornithopter()].map(|d| ready(&mut g, 0, d));
    cast(&mut g, catalog::leading_performance(), &[]);
    let grown = ids.map(|id| count(&g, id, CounterType::PlusOnePlusOne));
    assert_eq!(grown.iter().sum::<u32>(), 2, "two letters, the commonest initials: {grown:?}");
    // Headless, the commonest letter of the three names, on a drain.
    let mut g = pod(3);
    ready(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::gray_merchant_of_alphabet());
    drain_stack(&mut g);
    assert_eq!((life(&g, 0), life(&g, 1), life(&g, 2)), (22, 18, 18), "a letter both have");
    // "Grizzly Bears" has two Z's and two R's: -2/-2.
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::when_fluffy_bunnies_attack(), &[perm(bear)]);
    assert!(!on_board(&g, bear));
}

#[test]
fn a_person_picks_the_letter() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.players[0].wants_ui = true;
    flood(&mut g, 0);
    let card_id = hand(&mut g, 0, catalog::when_fluffy_bunnies_attack());
    g.perform_action(GameAction::CastSpell { card_id, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(g.pending_decision.is_some(), "which letter?");
    // The last on the ballot is in the name not at all.
    g.submit_decision(DecisionAnswer::Amount(25)).unwrap();
    assert_eq!(pt(&g, bear), (2, 2));
}

#[test]
fn words_count() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::wordmail(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (4, 4));
    ready(&mut g, 0, catalog::how_is_this_a_par_three());
    let library = g.players[1].library.len();
    script(&mut g, [yes()]);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(library - g.players[1].library.len(), 2);
    // Ineffable Blessing: two words.
    let mut g = pod(2);
    let blessing = ready(&mut g, 0, catalog::ineffable_blessing());
    g.battlefield_find_mut(blessing).unwrap().chosen_number = Some(2);
    let held = cards(&g, 0);
    enters(&mut g, 0, catalog::ornithopter());
    drain_stack(&mut g);
    enters(&mut g, 0, catalog::grizzly_bears());
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), held + 1);
    // Knight of the Kitchen Sink: nothing two-worded blocks or targets it.
    let mut g = pod(2);
    let knight = ready(&mut g, 0, catalog::knight_of_the_kitchen_sink());
    assert!(!legal(&g, catalog::lightning_bolt(), &[perm(knight)]));
    assert!(legal(&g, catalog::shock(), &[perm(knight)]));
}

#[test]
fn alliteration_and_monkeys() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::treacherous_trapezist());
    let camel = ready(&mut g, 0, catalog::three_headed_goblin());
    let twin = ready(&mut g, 0, catalog::gray_merchant_of_alphabet());
    assert!(!has(&g, camel, Keyword::Flying) && !has(&g, twin, Keyword::Flying));
    let fat = ready(&mut g, 0, catalog::big_boa_constrictor());
    assert!(has(&g, fat, Keyword::Flying));
}

#[test]
fn monkeys_count_an_initial() {
    let mut g = pod(2);
    let m = ready(&mut g, 0, catalog::monkey_monkey_monkey());
    // M is letter 12, from A = 0.
    g.battlefield_find_mut(m).unwrap().chosen_number = Some(12);
    assert_eq!(pt(&g, m), (2, 2), "itself");
    ready(&mut g, 1, catalog::mox_ruby());
    ready(&mut g, 1, catalog::mountain());
    assert_eq!(pt(&g, m), (3, 3), "a Mox, but no land");
}

#[test]
fn all_twenty_six_letters_win() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::now_i_know_my_abcs());
    for def in [catalog::grizzly_bears(), catalog::serra_angel()] {
        ready(&mut g, 0, def);
    }
    upkeep(&mut g, 0);
    assert!(!g.is_game_over());
    for def in [catalog::questing_beast(), catalog::fervor(), catalog::mox_diamond(), catalog::mox_pearl(), catalog::jackknight(), catalog::craw_wurm()] {
        ready(&mut g, 0, def);
    }
    upkeep(&mut g, 0);
    assert!(g.is_game_over());
}

#[test]
fn naming_and_reading() {
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::grizzly_bears());
    for (called, drawn) in [("Serra Angel", 0), ("Grizzly Bears", 3)] {
        script(&mut g, [DecisionAnswer::NamedCard(called.into())]);
        let held = cards(&g, 0);
        cast(&mut g, catalog::mise(), &[]);
        assert_eq!(cards(&g, 0), held + drawn, "{called}");
    }
    let mut g = pod(2);
    let flier = ready(&mut g, 1, catalog::serra_angel());
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    cast(&mut g, catalog::tl_dr(), &[perm(flier)]);
    cast(&mut g, catalog::tl_dr(), &[perm(elf)]);
    assert!(on_board(&g, flier) && exiled(&g, elf));
}

// ── Strikes ─────────────────────────────────────────────────────────────────

#[test]
fn last_strike_comes_after() {
    // Blocked by a 3/3, it dies before it hits back.
    let mut g = pod(2);
    let zombie = ready(&mut g, 0, catalog::extremely_slow_zombie());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    assert!(attack(&mut g, zombie, 1));
    while g.step != TurnStep::DeclareBlockers {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(block(&mut g, &[(giant, zombie)]));
    combat(&mut g);
    assert!(!on_board(&g, zombie) && on_board(&g, giant));
    assert_eq!(g.battlefield_find(giant).unwrap().damage, 0);
    // Unblocked, it connects, once.
    let mut g = pod(2);
    let zombie = ready(&mut g, 0, catalog::extremely_slow_zombie());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack_all(&mut g, &[(zombie, 1), (bear, 1)]));
    combat(&mut g);
    assert_eq!(life(&g, 1), 15);
}

#[test]
fn triple_strike_hits_three_times() {
    let mut g = pod(2);
    let goblin = ready(&mut g, 0, catalog::three_headed_goblin());
    assert!(attack(&mut g, goblin, 1));
    let mut seen = vec![];
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
        if seen.last() != Some(&life(&g, 1)) {
            seen.push(life(&g, 1));
        }
    }
    assert_eq!(seen, [20, 17, 14, 11]);
    // The next combat starts over.
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(attack(&mut g, goblin, 1));
    combat(&mut g);
    assert_eq!(life(&g, 1), 2);
}

#[test]
fn noble_ox_blocks_them_all() {
    let mut g = pod(3);
    let ours = [catalog::grizzly_bears(), catalog::hill_giant()].map(|d| ready(&mut g, 1, d));
    let other = ready(&mut g, 1, catalog::craw_wurm());
    g.active_player_idx = 1;
    assert!(attack_all(&mut g, &[(ours[0], 0), (ours[1], 0), (other, 2)]));
    let ox = enters(&mut g, 0, catalog::noble_ox());
    drain_stack(&mut g);
    combat(&mut g);
    assert_eq!((life(&g, 0), life(&g, 2)), (20, 14), "the Wurm wasn't attacking its controller");
    assert!(!on_board(&g, ox), "five damage");
}

#[test]
fn just_desserts_is_three() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::just_desserts(), &[perm(giant)]);
    assert!(!on_board(&g, giant));
}

// ── Dice ────────────────────────────────────────────────────────────────────

#[test]
fn dice_come_out_otherwise() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::squirrel_powered_scheme());
    script(&mut g, [DecisionAnswer::DieRoll(6)]);
    enters(&mut g, 0, catalog::adorable_kitten());
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 28, "8 on a six-sided die");
    let mut g = pod(2);
    ready(&mut g, 0, catalog::krarks_other_thumb());
    script(&mut g, [DecisionAnswer::DieRoll(2), DecisionAnswer::DieRoll(5)]);
    enters(&mut g, 0, catalog::adorable_kitten());
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 25, "one of the two ignored");
}

#[test]
fn the_big_idea_thinks_bigger() {
    let mut g = pod(2);
    let idea = ready(&mut g, 0, catalog::the_big_idea());
    script(&mut g, [DecisionAnswer::DieRoll(2)]);
    assert!(activate(&mut g, idea, 0, &[]));
    assert_eq!(tokens(&g, 0).len(), 2);
    assert!(!activate(&mut g, idea, 1, &[]), "two and a tapped one are not three");
    g.battlefield_find_mut(idea).unwrap().tapped = false;
    assert!(activate(&mut g, idea, 1, &[]), "it is a Brainiac itself");
    g.battlefield_find_mut(idea).unwrap().tapped = false;
    script(&mut g, [4, 5].map(DecisionAnswer::DieRoll));
    assert!(activate(&mut g, idea, 0, &[]));
    assert_eq!(tokens(&g, 0).len(), 11);
}

/// A headless seat keeps "target creature gains 'Whenever this creature deals combat damage to a player, …'" on its own
/// side: a granted trigger read as hostile, and went to an opponent's creature.
#[test]
fn a_granted_trigger_is_a_gift() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 1, catalog::craw_wurm());
    for def in [catalog::trash_the_town(), catalog::acidic_dagger(), catalog::sygg_wanderwine_wisdom()] {
        let id = ready(&mut g, 0, def.clone());
        let bodies = def.activated_abilities.iter().map(|a| &a.effect).chain(def.triggered_abilities.iter().map(|t| &t.effect));
        for e in bodies.chain([&def.effect]).filter(|e| e.any_nested(&|e| matches!(e, crabomination::effect::Effect::GrantTriggeredAbility { .. }))) {
            if let Some(Target::Permanent(host)) = g.auto_target_for_ability(e, 0, id) {
                assert_eq!(g.battlefield_find(host).unwrap().controller, 0, "{}", def.name);
            }
        }
        g.battlefield.retain(|c| c.id != id);
    }
    assert!(on_board(&g, mine));
}

// ── The rest ────────────────────────────────────────────────────────────────

#[test]
fn gift_shop_sells_each_thing_once() {
    let mut g = pod(2);
    let shop = ready(&mut g, 0, catalog::gift_shop());
    let visit = g.battlefield_find(shop).unwrap().definition.triggered_abilities[0].effect.clone();
    for _ in 0..5 {
        resolve(&mut g, &visit, shop, 0);
        drain_stack(&mut g);
    }
    assert_eq!(tokens(&g, 0).len(), 4, "a Balloon, a Bear and two Foods");
    assert_eq!(g.battlefield_find(shop).unwrap().modes_chosen.len(), 5);
}

#[test]
fn nearby_planet_is_every_land() {
    let mut g = pod(2);
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    let planet = enters(&mut g, 0, catalog::nearby_planet());
    drain_stack(&mut g);
    assert!(tapped(&g, planet));
    let types = g.computed_permanent(planet).unwrap().subtypes().land_types.clone();
    assert!([LandType::Island, LandType::Gate, LandType::Locus, LandType::Tower].iter().all(|t| types.contains(t)));
}

#[test]
fn gorillas_and_graves() {
    let mut g = pod(2);
    cast(&mut g, catalog::gorilla_tactics(), &[]);
    assert_eq!(tokens(&g, 0).len(), 1);
    assert!(g.battlefield[0].definition.subtypes.creature_types.contains(&CreatureType::Gorilla));
    let elf = bury(&mut g, 0, catalog::llanowar_elves());
    let angel = bury(&mut g, 0, catalog::serra_angel());
    assert!(!legal(&g, catalog::graveyard_dig(), &[perm(angel)]), "neither black nor green");
    cast(&mut g, catalog::graveyard_dig(), &[perm(elf)]);
    assert!(in_hand(&g, 0, elf) && in_graveyard(&g, 0, angel));
}

#[test]
fn knights_of_land_drops() {
    assert!(crabomination::format::commanders_may_pair(&catalog::the_knight_of_land_drops(), &catalog::syr_konrad_the_grim()));
    let mut g = pod(2);
    let knight = ready(&mut g, 0, catalog::the_knight_of_land_drops());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(has(&g, knight, Keyword::Haste) && !has(&g, bear, Keyword::Haste));
    let junk = hand(&mut g, 0, catalog::shock());
    script(&mut g, [yes(), DecisionAnswer::Discard(vec![junk])]);
    end_step(&mut g, 0);
    drain_stack(&mut g);
    assert_eq!((in_graveyard(&g, 0, junk), cards(&g, 0)), (true, 1));
}

#[test]
fn very_cryptic_command_does_two() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let bird = ready(&mut g, 1, catalog::ornithopter());
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    let modes = catalog::very_cryptic_command();
    let crabomination::effect::Effect::ChooseN { modes, .. } = modes.effect else { panic!("modal") };
    assert_eq!(modes.len(), 4);
    let source = ready(&mut g, 0, catalog::sol_ring());
    hand(&mut g, 0, catalog::craw_wurm());
    hand(&mut g, 0, catalog::shock());
    resolve(&mut g, &modes[2], source, 0);
    assert_eq!((cards(&g, 0), g.players[0].graveyard.len()), (2, 3));
    let ctx = |target| crabomination::game::effects::EffectContext::for_ability(source, 0, Some(target));
    g.resolve_effect(&modes[1], &ctx(Target::Player(1))).unwrap();
    assert!(tapped(&g, bird) && !tapped(&g, ring), "one word in its name");
    g.resolve_effect(&modes[3], &ctx(perm(bolt))).unwrap();
    assert!(in_hand(&g, 0, bolt));
}
