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

/// What saves a creature saves its caster's: regeneration, a damage shield, a shield counter, "when it dies, return it" all
/// went to an opponent's.
#[test]
fn a_rescue_is_for_your_own() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::craw_wurm());
    ready(&mut g, 1, catalog::grizzly_bears());
    for def in [
        catalog::death_ward(),
        catalog::reknit(),
        catalog::indestructible_aura(),
        catalog::undying_malice(),
        catalog::feign_death(),
        catalog::graceful_reprieve(),
        catalog::boon_of_safety(),
        catalog::silhouette(),
        catalog::terrifying_presence(),
        catalog::overblaze(),
    ] {
        assert_eq!(g.auto_target_for_effect(&def.effect, 0), Some(perm(mine)), "{}", def.name);
    }
}

/// A step that only names the target doesn't decide whose it is: the web goes to an opponent's creature, the untap to one's own.
#[test]
fn an_empty_step_takes_no_side() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::craw_wurm());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let spinner = catalog::arachnus_spinner();
    assert_eq!(g.auto_target_for_effect(&spinner.activated_abilities[0].effect, 0), Some(perm(theirs)));
    assert_eq!(g.auto_target_for_effect(&catalog::cerulean_wisps().effect, 0), Some(perm(mine)));
}

/// Shapes no single step decides: what is held out of phase is an opponent's; a grave's owner paid with a token is you; who draws two
/// and discards four, or gets no Dragon, is an opponent.
#[test]
fn a_whole_sequence_picks_a_side() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::craw_wurm());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let grave = [0, 1].map(|s| bury(&mut g, s, catalog::llanowar_elves()));
    let act = |d: CardDefinition| d.activated_abilities[0].effect.clone();
    assert_eq!(g.auto_target_for_effect(&act(catalog::the_pandorica()), 0), Some(perm(theirs)));
    assert_eq!(g.auto_target_for_effect(&act(catalog::pharika_god_of_affliction()), 0), Some(perm(grave[0])));
    assert_eq!(g.auto_target_for_effect(&catalog::funeral_pyre().effect, 0), Some(perm(grave[0])));
    assert_eq!(g.auto_target_for_effect(&catalog::pack_hunt().effect, 0), Some(perm(mine)));
    g.players[0].hostile_player_targets = true;
    for def in [catalog::wistful_thinking(), catalog::death_by_dragons()] {
        assert!(def.effect.player_slot_is_hostile(0, None), "{}", def.name);
    }
}

/// ... and the compulsion to attack on an opponent's: it read as a gift, like most keywords.
#[test]
fn a_compulsion_is_no_gift() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::craw_wurm());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    for def in [catalog::into_the_fray(), catalog::boiling_blood(), catalog::imps_taunt()] {
        assert_eq!(g.auto_target_for_effect(&def.effect, 0), Some(perm(theirs)), "{}", def.name);
    }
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

// ── `playtest_n` ────────────────────────────────────────────────────────────

#[test]
fn names_that_cost_you() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::disemvowel(), &[perm(angel)]);
    assert_eq!((on_board(&g, angel), life(&g, 1)), (false, 18), "an E and an A");
    // Busted!: a five-word name asks {5} of a spell whose controller has none.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::how_is_this_a_par_three());
    let bolt = hand(&mut g, 1, catalog::lightning_bolt());
    let deny = hand(&mut g, 0, catalog::busted());
    g.players[1].mana_pool.add(crabomination::mana::Color::Red, 5);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    assert!(cast_x(&mut g, deny, &[perm(bolt)], None, None));
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 20, "six words, four mana");
}

#[test]
fn denied_by_name() {
    for (called, landed) in [("Craw Wurm", 0), ("Serra Angel", 3)] {
        let mut g = pod(2);
        hand(&mut g, 1, catalog::craw_wurm());
        let bolt = hand(&mut g, 1, catalog::lightning_bolt());
        let deny = hand(&mut g, 0, catalog::denied());
        flood(&mut g, 1);
        flood(&mut g, 0);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
        script(&mut g, [DecisionAnswer::NamedCard(called.into())]);
        assert!(cast_x(&mut g, deny, &[perm(bolt)], None, None));
        drain_stack(&mut g);
        assert_eq!(20 - life(&g, 0), landed, "{called}");
    }
}

#[test]
fn initials_and_long_names() {
    let mut g = pod(2);
    let harold = ready(&mut g, 0, catalog::angelic_harold());
    let boss = ready(&mut g, 0, catalog::big_boa_constrictor());
    assert_eq!((pt(&g, harold), pt(&g, boss)), ((2, 2), (2, 3)));
    let mut g = pod(2);
    let guard = ready(&mut g, 0, catalog::alpha_guard());
    // B is letter 1, from A = 0.
    g.battlefield_find_mut(guard).unwrap().chosen_number = Some(1);
    let [boa, bear] = [catalog::big_boa_constrictor(), catalog::grizzly_bears()].map(|d| ready(&mut g, 0, d));
    for id in [boa, bear] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    assert!(!activate(&mut g, guard, 0, &[perm(bear)]));
    assert!(activate(&mut g, guard, 0, &[perm(boa)]));
    assert!(!tapped(&g, boa));
}

#[test]
fn bloodletter_reads_the_table() {
    let mut g = pod(2);
    let letter = ready(&mut g, 0, catalog::bloodletter());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    ready(&mut g, 1, catalog::big_boa_constrictor());
    g.check_state_based_actions();
    drain_stack(&mut g);
    assert!(on_board(&g, letter), "two B's");
    enters(&mut g, 1, catalog::bumbling_pangolin());
    drain_stack(&mut g);
    assert!(!on_board(&g, letter) && on_board(&g, wurm));
    assert_eq!((life(&g, 0), life(&g, 1)), (18, 18));
}

#[test]
fn squirrels_have_an_earl() {
    let mut g = pod(2);
    let earl = ready(&mut g, 0, catalog::earl_of_squirrel());
    assert!(attack(&mut g, earl, 1));
    combat(&mut g);
    drain_stack(&mut g);
    let t = tokens(&g, 0);
    assert_eq!((t.len(), pt(&g, t[0]), pt(&g, earl)), (4, (2, 2), (4, 4)));
    enters(&mut g, 0, catalog::gnome_made_engine());
    drain_stack(&mut g);
    let gnome = *tokens(&g, 0).last().unwrap();
    assert_eq!(pt(&g, gnome), (2, 2), "a Gnome Squirrel");
}

#[test]
fn a_science_project_and_a_clam() {
    for (face, size, keyword) in [(1, (2, 2), None), (4, (4, 4), Some(Keyword::FirstStrike)), (5, (4, 4), Some(Keyword::Flying)), (6, (6, 6), None)] {
        let mut g = pod(2);
        let project = ready(&mut g, 0, catalog::urzas_science_fair_project());
        script(&mut g, [DecisionAnswer::DieRoll(face)]);
        assert!(activate(&mut g, project, 0, &[]));
        assert_eq!(pt(&g, project), size, "{face}");
        assert!(keyword.is_none_or(|k| has(&g, project, k)), "{face}");
    }
    let mut g = pod(2);
    ready(&mut g, 0, catalog::clam_i_am());
    script(&mut g, [3, 6].map(DecisionAnswer::DieRoll));
    enters(&mut g, 0, catalog::adorable_kitten());
    drain_stack(&mut g);
    assert_eq!(life(&g, 0), 26);
}

#[test]
fn everythingamajig_does_three_things() {
    let mut g = pod(2);
    let thing = ready(&mut g, 0, catalog::everythingamajig());
    assert!(activate_x(&mut g, thing, 2, &[], Some(4), None));
    assert_eq!(pt(&g, thing), (4, 4));
    let held = hand(&mut g, 1, catalog::craw_wurm());
    assert!(activate(&mut g, thing, 1, &[Target::Player(1)]));
    assert!(in_graveyard(&g, 1, held));
    let frenemy = ready(&mut g, 0, catalog::frenemy_of_the_guildpact());
    assert!(legal(&g, catalog::lightning_bolt(), &[perm(frenemy)]) && !legal(&g, catalog::putrefy(), &[perm(frenemy)]), "black and green are enemies");
}
