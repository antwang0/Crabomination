//! `decks::alchemy_k` — the last of Arena's own cards, A to G.

use crabomination::card::{CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn held(g: &GameState, seat: usize) -> Vec<&'static str> {
    g.players[seat].hand.iter().map(|c| c.definition.name).collect()
}

fn buried(g: &GameState, seat: usize) -> Vec<&'static str> {
    g.players[seat].graveyard.iter().map(|c| c.definition.name).collect()
}

fn act(g: &mut GameState, seat: usize, a: GameAction) -> bool {
    flood(g, seat);
    g.priority.player_with_priority = seat;
    let done = g.perform_action(a);
    drain_stack(g);
    done.inspect_err(|e| eprintln!("{e:?}")).is_ok()
}

fn shoot(g: &mut GameState, at: CardId, amount: i32) {
    let hit = Effect::DealDamage { to: Selector::ExactObjects(vec![at]), amount: Value::Const(amount) };
    let source = ready(g, 1, catalog::mountain());
    resolve(g, &hit, source, 1);
}

/// Absorb Energy cheapens what shares a card type with the spell it countered, for good.
#[test]
fn absorb_energy_reads_the_countered_spells_types() {
    let mut g = pod(2);
    let (elf, bolt) = (hand(&mut g, 0, catalog::grizzly_bears()), hand(&mut g, 0, catalog::opt()));
    let absorb = hand(&mut g, 0, catalog::absorb_energy());
    let bear = hand(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    let cast = GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    assert!(cast_x(&mut g, absorb, &[perm(bear)], None, None));
    assert!(in_graveyard(&g, 1, bear));
    let statics = |id| g.players[0].hand.iter().find(|c| c.id == id).unwrap().definition.static_abilities.len();
    assert_eq!((statics(elf), statics(bolt)), (1, 0));
}

/// "This ability also triggers if this card is in exile."
#[test]
fn growth_goes_on_in_exile() {
    for def in [catalog::accident_prone_apprentice(), catalog::albiorix_goose_tyrant(), catalog::steady_tortoise()] {
        let (name, base) = (def.name, def.power);
        for in_exile in [false, true] {
            let mut g = pod(2);
            let id = if in_exile { g.add_card_to_exile(0, def.clone()) } else { ready(&mut g, 0, def.clone()) };
            match name {
                "Accident-Prone Apprentice" => {
                    cast(&mut g, catalog::sol_ring(), &[]);
                }
                "Steady Tortoise" => {
                    let bear = ready(&mut g, 0, catalog::grizzly_bears());
                    assert!(attack(&mut g, bear, 1));
                }
                _ => {
                    let make = Effect::Seq(vec![
                        crabomination::effect::shortcut::mint_treasures(1),
                        Effect::SacrificeSelected { what: Selector::LastCreatedToken },
                    ]);
                    resolve(&mut g, &make, id, 0);
                }
            }
            let power = g.find_card_anywhere(id).unwrap().definition.power;
            assert_eq!(power, base + 1, "{name}, in exile: {in_exile}");
        }
    }
}

/// The two Adventures: a plain Frog, and cards with a Food.
#[test]
fn the_adventures_resolve() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let otter = hand(&mut g, 0, catalog::accident_prone_apprentice());
    let side = |id, target| GameAction::CastAdventure {
        card_id: id, target, additional_targets: vec![], mode: None, x_value: None,
    };
    assert!(act(&mut g, 0, side(otter, Some(perm(angel)))));
    assert!(pt(&g, angel) == (1, 1) && !has(&g, angel, Keyword::Flying));
    let goose = hand(&mut g, 0, catalog::albiorix_goose_tyrant());
    assert!(act(&mut g, 0, side(goose, None)));
    assert_eq!((tokens(&g, 0).len(), exiled(&g, goose)), (1, true));
}

/// Class levels: mill, then growth for good, then casts from the graveyard with a finality counter.
#[test]
fn floral_invocations_levels_up() {
    let mut g = pod(2);
    let class = ready(&mut g, 0, catalog::advanced_floral_invocations());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let forest = hand(&mut g, 0, catalog::forest());
    assert!(act(&mut g, 0, GameAction::PlayLand(forest)));
    assert_eq!(g.players[0].graveyard.len(), 3);
    assert!(activate(&mut g, class, 0, &[]) && activate(&mut g, class, 1, &[]));
    enters(&mut g, 0, catalog::forest());
    let grown = |g: &GameState| g.players[0].graveyard.iter().find(|c| c.id == bear).map(|c| c.definition.power);
    assert_eq!(grown(&g), Some(3));
    let cast = GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, 0, cast));
    assert_eq!((pt(&g, bear), count(&g, bear, CounterType::Finality)), ((3, 3), 1));
}

/// A creature that had the relic trades itself for a Clue as it dies.
#[test]
fn antique_collector_marks_the_team() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::antique_collector());
    script(&mut g, [yes()]);
    destroy(&mut g, bear);
    assert!(g.players[0].library.iter().any(|c| c.id == bear));
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// Archival Whorl wheels the table.
#[test]
fn archival_whorl_wheels_everyone() {
    let mut g = pod(3);
    cast(&mut g, catalog::archival_whorl(), &[]);
    assert_eq!((0..3).map(|p| cards(&g, p)).collect::<Vec<_>>(), [7, 7, 7]);
    let mut g = pod(2);
    cast(&mut g, catalog::pool_resources(), &[]);
    assert_eq!(cards(&g, 0), 2);
}

/// X lands get up, and leave a tapped Forest.
#[test]
fn argothian_uprooting_replants() {
    let mut g = pod(2);
    let lands = [ready(&mut g, 0, catalog::island()), ready(&mut g, 0, catalog::swamp())];
    let spell = hand(&mut g, 0, catalog::argothian_uprooting());
    assert!(cast_x(&mut g, spell, &lands.map(perm), Some(2), None));
    assert!(lands.iter().all(|&l| pt(&g, l) == (2, 2) && has(&g, l, Keyword::Reach)));
    destroy(&mut g, lands[0]);
    assert_eq!(named(&g, "Forest"), 1);
}

/// Bail Out brings it back tapped and stings.
#[test]
fn bail_out_returns_it() {
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::bail_out(), &[perm(bear)]);
    destroy(&mut g, bear);
    assert!(tapped(&g, bear));
    assert_eq!((life(&g, 0) - life(&g, 1), life(&g, 0) - life(&g, 2)), (1, 1));
}

/// The excess is the Pirate's mana value; four or more is the Admiral.
#[test]
fn brazen_boarding_pays_the_excess() {
    for (def, pirate) in [
        (catalog::hill_giant(), "Spyglass Siren"),
        (catalog::grizzly_bears(), "Staunch Crewmate"),
        (catalog::llanowar_elves(), "Corsair Captain"),
    ] {
        let mut g = pod(2);
        let victim = ready(&mut g, 1, def);
        cast(&mut g, catalog::brazen_boarding(), &[perm(victim)]);
        assert_eq!(named(&g, pirate), 1, "{pirate}");
    }
}

/// Everything the opponents have is exiled as it dies, now and later.
#[test]
fn brittle_blast_marks_the_board() {
    let mut g = pod(2);
    let (angel, bear) = (ready(&mut g, 1, catalog::serra_angel()), ready(&mut g, 1, catalog::grizzly_bears()));
    cast(&mut g, catalog::brittle_blast(), &[perm(angel)]);
    assert!(exiled(&g, angel));
    destroy(&mut g, bear);
    assert!(exiled(&g, bear));
}

/// The library's Mountains are the damage, and come back as it dies.
#[test]
fn caldera_breaker_spends_mountains() {
    let mut g = pod(2);
    for _ in 0..4 {
        on_top(&mut g, 0, catalog::mountain());
    }
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let golem = enters(&mut g, 0, catalog::caldera_breaker());
    assert!(in_graveyard(&g, 1, angel));
    destroy(&mut g, golem);
    assert_eq!(named(&g, "Mountain"), 4);
    assert_eq!(g.players[0].library.iter().filter(|c| c.definition.name == "Volcanic Geyser").count(), 4);
}

/// Calim's Breath: two more Calims bring back the one discarded for it; each discard seeds another.
#[test]
fn calim_breathes_back() {
    let mut g = pod(2);
    for _ in 0..2 {
        bury(&mut g, 0, catalog::calim_djinn_emperor());
    }
    let calim = hand(&mut g, 0, catalog::calim_djinn_emperor());
    script(&mut g, [yes()]);
    assert!(activate(&mut g, calim, 0, &[]));
    assert!(on_board(&g, calim) && tapped(&g, calim));
    assert!(g.players[0].library[..7].iter().any(|c| c.definition.name == "Calim, Djinn Emperor"));
}

/// Candela rescues a creature that comes back bigger.
#[test]
fn candela_takes_one_aboard() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::candela_aegis_of_adagia());
    assert!(in_hand(&g, 0, bear));
    assert_eq!(g.players[0].hand[0].definition.power, 3);
}

/// Tapped only for the player who started, in the first three turns.
#[test]
fn captivating_crossroads_waits_for_the_starter() {
    for (seat, starter) in [(0, true), (1, false)] {
        let mut g = pod(2);
        g.starting_player = if starter { seat } else { 1 - seat };
        g.active_player_idx = seat;
        let land = enters(&mut g, seat, catalog::captivating_crossroads());
        assert_eq!(tapped(&g, land), starter);
    }
}

/// Damage stays marked through cleanup while the Case is there; solved, attackers burn.
#[test]
fn the_market_melee_keeps_score() {
    let mut g = pod(2);
    let giants: Vec<_> = (0..3).map(|_| ready(&mut g, 1, catalog::hill_giant())).collect();
    let case = ready(&mut g, 0, catalog::case_of_the_market_melee());
    for &id in &giants {
        shoot(&mut g, id, 1);
    }
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(giants.iter().all(|&id| g.battlefield_find(id).unwrap().damage == 1));
    assert!(g.battlefield_find(case).unwrap().case_solved, "three damaged creatures at its end step");
    until(&mut g, 0, TurnStep::PreCombatMain);
    let bears = [ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears())];
    let marked = |g: &GameState| g.battlefield.iter().map(|c| c.damage).sum::<u32>() as i32 - life(g, 1);
    let before = marked(&g);
    assert!(attack_all(&mut g, &bears.map(|b| (b, 1))));
    let dead = 3 - giants.iter().filter(|&&id| on_board(&g, id)).count() as i32;
    assert!(marked(&g) - before == 2 || dead > 0, "two attackers, two damage");
}

/// Its first chapter's damage never heals.
#[test]
fn the_pyrohammer_leaves_wounds() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::colossal_dreadmaw());
    cast(&mut g, catalog::victory_of_the_pyrohammer(), &[]);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.battlefield_find(wurm).unwrap().damage, 4);
}

/// Two modes, two players.
#[test]
fn chaos_balor_works_the_table() {
    let mut g = pod(3);
    let balor = ready(&mut g, 0, catalog::chaos_balor());
    let elves: Vec<_> = (1..3).map(|p| ready(&mut g, p, catalog::serra_angel())).collect();
    assert!(attack(&mut g, balor, 1));
    let grown = elves.iter().filter(|&&id| pt(&g, id).0 == 6).count();
    assert_eq!(grown, 1, "only the targeted player's creatures");
}

/// The rest of that player's team cowers.
#[test]
fn craterous_stomp_makes_cowards() {
    let mut g = pod(2);
    let (bear, angel) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::serra_angel()));
    let giant = ready(&mut g, 0, catalog::hill_giant());
    cast(&mut g, catalog::craterous_stomp(), &[perm(bear)]);
    assert!(in_graveyard(&g, 1, bear));
    assert!(g.computed_permanent(angel).unwrap().subtypes().creature_types.contains(&CreatureType::Coward));
    assert!(attack(&mut g, giant, 1));
    assert!(!block(&mut g, &[(angel, giant)]));
}

/// Both Rooms, door by door.
#[test]
fn rooms_open() {
    let mut g = pod(2);
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    let kitchen = hand(&mut g, 0, catalog::crude_abattoir_unsavory_kitchen());
    let door = |id, right| GameAction::CastRoomDoor { card_id: id, right };
    assert!(act(&mut g, 0, door(kitchen, true)));
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let hit = Effect::DealDamage { to: Selector::ExactObjects(vec![angel]), amount: Value::ONE };
    resolve(&mut g, &hit, kitchen, 0);
    let card = &g.players[0].hand.iter().find(|c| c.id == bear).unwrap().definition;
    assert!(card.power == 4 && card.keywords.contains(&Keyword::Haste));

    let mut g = pod(2);
    let study = hand(&mut g, 0, catalog::solitary_study_endless_corridor());
    assert!(act(&mut g, 0, door(study, true)));
    assert_eq!(held(&g, 0), ["Solitary Study // Endless Corridor"]);
}

/// Three upkeeps to hatch.
#[test]
fn darigaaz_lays_an_egg() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::darigaaz_shivan_champion());
    end_step(&mut g, 0);
    let egg = g.exile[0].id;
    assert!(g.exile[0].face_down && g.exile[0].counter_count(CounterType::Egg) == 3);
    for _ in 0..2 {
        upkeep(&mut g, 0);
        assert!(exiled(&g, egg));
    }
    upkeep(&mut g, 0);
    assert!(on_board(&g, egg));
}

/// The Omen's card arrives early, and leaves for the library.
#[test]
fn dragonsoul_prodigy_shows_the_dragon() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::dragonsoul_prodigy());
    let omen = hand(&mut g, 0, catalog::dirgur_island_dragon());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let side = GameAction::CastOmen {
        card_id: omen, target: Some(perm(angel)), additional_targets: vec![], mode: None, x_value: None,
    };
    assert!(act(&mut g, 0, side));
    assert_eq!(named(&g, "Dirgur Island Dragon"), 1);
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(named(&g, "Dirgur Island Dragon"), 0);
}

/// The boon crowns the next creature.
#[test]
fn dunbarrow_revivalist_crowns() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::dunbarrow_revivalist());
    let bear = enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(pt(&g, bear), (3, 3));
    let again = enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(pt(&g, again), (2, 2));
}

/// A creature from their library, as a 1/1 enchantment.
#[test]
fn fear_of_ridicule_mocks() {
    let mut g = pod(2);
    on_top(&mut g, 1, catalog::serra_angel());
    let fear = ready(&mut g, 0, catalog::fear_of_ridicule());
    assert!(has(&g, fear, Keyword::Menace) && attack(&mut g, fear, 1));
    combat(&mut g);
    let doll = tokens(&g, 0)[0];
    assert!(pt(&g, doll) == (1, 1) && has(&g, doll, Keyword::Flying));
    assert!(g.computed_permanent(doll).unwrap().card_types().contains(&CardType::Enchantment));
}

/// Dead, it waits for an equipped creature of yours to connect.
#[test]
fn forgeborn_phoenix_rises() {
    let mut g = pod(2);
    let phoenix = ready(&mut g, 0, catalog::forgeborn_phoenix());
    destroy(&mut g, phoenix);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let pick = ready(&mut g, 0, catalog::bonesplitter());
    g.battlefield_find_mut(pick).unwrap().attached_to = Some(bear);
    assert!(attack(&mut g, bear, 1));
    combat(&mut g);
    assert!(on_board(&g, phoenix) && tapped(&g, phoenix));
}

/// The returned creature takes the Automaton's power for good.
#[test]
fn forgefire_automaton_rebuilds() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::forgefire_automaton());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    upkeep(&mut g, 0);
    assert_eq!(pt(&g, bear), (8, 2));
}

/// Each opponent pays for their own.
#[test]
fn gilded_ambusher_takes_a_toll() {
    let mut g = pod(3);
    let ambusher = ready(&mut g, 0, catalog::gilded_ambusher());
    ready(&mut g, 0, catalog::sol_ring());
    for p in 1..3 {
        on_top(&mut g, p, catalog::grizzly_bears());
    }
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let before = life(&g, 1);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, ambusher, 1));
    assert!(exiled(&g, angel));
    assert_eq!((before - life(&g, 1), before - life(&g, 2)), (7, 2));
}

/// An opponent feeds it; lands learn to be cards.
#[test]
fn gitrog_is_fed() {
    let mut g = pod(2);
    let frog = ready(&mut g, 0, catalog::gitrog_horror_of_zhava());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(tapped(&g, frog) && in_graveyard(&g, 1, bear));
    let island = g.battlefield.iter().find(|c| c.definition.name == "Island").unwrap();
    let (id, abilities) = (island.id, island.definition.activated_abilities.len());
    g.battlefield_find_mut(id).unwrap().tapped = false;
    assert!(activate(&mut g, id, abilities - 1, &[]));
    assert_eq!(cards(&g, 0), 1);
}

/// However it reaches the graveyard, another follows — once, and the new one is quiet.
#[test]
fn gixian_recycler_multiplies() {
    let mut g = pod(2);
    let one = ready(&mut g, 0, catalog::gixian_recycler());
    destroy(&mut g, one);
    assert_eq!(buried(&g, 0), ["Gixian Recycler"; 2]);
    on_top(&mut g, 0, catalog::gixian_recycler());
    resolve(&mut g, &Effect::Mill { who: Selector::You, amount: Value::ONE }, one, 0);
    assert_eq!(buried(&g, 0).len(), 4);
}

/// The Vehicle crashes at the end step.
#[test]
fn goblin_crash_pilot_crashes() {
    let mut g = pod(2);
    let pilot = ready(&mut g, 0, catalog::goblin_crash_pilot());
    let car = ready(&mut g, 0, catalog::smugglers_copter());
    assert!(act(&mut g, 0, GameAction::Crew { vehicle: car, crew_creatures: vec![pilot] }));
    assert!(has(&g, car, Keyword::Haste));
    let before = life(&g, 1);
    end_step(&mut g, 0);
    assert!(in_graveyard(&g, 0, car));
    assert_eq!(before - life(&g, 1), 3);
}

/// The enlisted creature's twin is in the top five.
#[test]
fn goblin_morale_sergeant_recruits() {
    let mut g = pod(2);
    let sergeant = ready(&mut g, 0, catalog::goblin_morale_sergeant());
    ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    assert!(attack(&mut g, sergeant, 1));
    let twin = g.players[0].library[..5].iter().find(|c| c.definition.name == "Grizzly Bears").expect("in the top five");
    assert!(twin.definition.power == 3 && twin.definition.keywords.contains(&Keyword::Haste));
}

/// The sacrifice brings the Pact.
#[test]
fn graven_archfiend_signs() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let fiend = hand(&mut g, 0, catalog::graven_archfiend());
    let cast = GameAction::CastSpellKicked {
        card_id: fiend, target: None, additional_targets: vec![], mode: None, x_value: None,
    };
    assert!(act(&mut g, 0, cast));
    assert!(in_graveyard(&g, 0, bear));
    assert_eq!(named(&g, "Demonic Pact"), 1);
}

/// Each player discards a nonland card; the discard goes on, prismatic.
#[test]
fn gutmorn_passes_it_on() {
    let mut g = pod(2);
    let bear = hand(&mut g, 1, catalog::grizzly_bears());
    hand(&mut g, 1, catalog::island());
    enters(&mut g, 0, catalog::gutmorn_pactbound_servant());
    assert!(in_graveyard(&g, 1, bear));
    assert_eq!(held(&g, 0), ["Grizzly Bears"]);
    assert!(g.players[0].hand[0].definition.keywords.contains(&Keyword::Prismatic));
}

/// Two oil counters, two bigger twins.
#[test]
fn gyox_refines() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::gyox_brutal_carnivora());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().add_counters(CounterType::Oil, 2);
    destroy(&mut g, bear);
    let twins: Vec<i32> = g.players[0].library.iter().filter(|c| c.definition.is_creature()).map(|c| c.definition.power).collect();
    assert_eq!(twins, [4, 4]);
}

/// Unearth at the card's own cost; free at max speed, once a turn.
#[test]
fn highway_reaver_wakes_the_dead() {
    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::highway_reaver());
    let unearth = |g: &mut GameState, id: CardId| {
        let index = g.players[0].graveyard.iter().find(|c| c.id == id).unwrap().definition.activated_abilities.len() - 1;
        g.players[0].mana_pool.empty();
        g.priority.player_with_priority = 0;
        let ok = g
            .perform_action(GameAction::ActivateAbility {
                card_id: id, ability_index: index, target: None, additional_targets: vec![], x_value: None, mode: None,
            })
            .is_ok();
        drain_stack(g);
        ok
    };
    assert!(!unearth(&mut g, bear), "{{1}}{{G}} and no mana");
    g.players[0].speed = 4;
    assert!(unearth(&mut g, bear) && on_board(&g, bear));
    let other = bury(&mut g, 0, catalog::llanowar_elves());
    enters(&mut g, 0, catalog::highway_reaver());
    assert!(!unearth(&mut g, other), "only the first each turn");
}

/// The first creature-targeting spell of your turn is {W}{B} cheaper; the second isn't.
#[test]
fn head_of_the_class_goes_first() {
    let mut g = pod(2);
    let head = ready(&mut g, 0, catalog::head_of_the_class());
    let bear = ready(&mut g, 1, catalog::colossal_dreadmaw());
    for free in [true, false] {
        let spell = hand(&mut g, 0, catalog::disfigure());
        g.players[0].mana_pool.empty();
        g.priority.player_with_priority = 0;
        let cast = GameAction::CastSpell {
            card_id: spell, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
        };
        assert_eq!(g.perform_action(cast).is_ok(), free);
        drain_stack(&mut g);
    }
    assert_eq!(pt(&g, head), (3, 3));
    assert_eq!(g.players[0].mana_pool.amount(Color::Black), 0);
}
