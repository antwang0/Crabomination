//! `decks::alchemy_i` — seek, conjure, boons, spellbooks and perpetual change, O to Z.

use crabomination::card::{CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, ZoneDest};
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn held(g: &GameState, seat: usize) -> Vec<&'static str> {
    g.players[seat].hand.iter().map(|c| c.definition.name).collect()
}

/// Teysa's Spirits grow by her intensity; she slips out for a turn and grows again.
#[test]
fn teysa_comes_back_stronger() {
    let mut g = pod(2);
    let teysa = enters(&mut g, 0, catalog::teysa_of_the_ghost_council());
    let ghost = tokens(&g, 0)[0];
    assert_eq!((pt(&g, teysa), pt(&g, ghost)), ((1, 5), (2, 1)));
    script(&mut g, [yes()]);
    end_step(&mut g, 0);
    assert!(exiled(&g, teysa));
    until(&mut g, 0, TurnStep::Draw);
    assert!(on_board(&g, teysa) && has(&g, teysa, Keyword::Haste));
    assert_eq!(pt(&g, teysa), (2, 5));
}

/// Rankle gets +1/+0 for good for each card anyone discards.
#[test]
fn rankle_feeds_on_discards() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    hand(&mut g, 0, catalog::opt());
    hand(&mut g, 1, catalog::opt());
    script(&mut g, [yes()]);
    let rankle = enters(&mut g, 0, catalog::rankle_pitiless_trickster());
    // Each discards one and sacrifices one: the Bears, and Rankle itself.
    assert!(!on_board(&g, bear) && life(&g, 0) == 19);
    let r = g.players[0].graveyard.iter().find(|c| c.id == rankle).unwrap();
    assert_eq!(r.definition.power, 3);
    let again = ready(&mut g, 0, catalog::rankle_pitiless_trickster());
    assert!(has(&g, again, Keyword::Lifelink), "the opponent has no creatures");
}

/// The attack triggers that conjure and strip.
#[test]
fn thorna_turns_counters_into_life() {
    let mut g = pod(2);
    let thorna = enters(&mut g, 0, catalog::thorna_and_twigtooth());
    g.clear_sickness(thorna);
    assert_eq!(pt(&g, thorna), (4, 5));
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(thorna))]);
    assert!(attack(&mut g, thorna, 1));
    assert_eq!((pt(&g, thorna), life(&g, 0), life(&g, 1)), ((6, 7), 22, 18));
    let d = g.players[0].library.iter().find(|c| c.id == bear).unwrap().definition.arc();
    assert_eq!((d.power, d.toughness), (4, 4));
}

/// Thought Partition: white, and {5}, in every zone after.
#[test]
fn thought_partition_reprices_a_card() {
    let mut g = pod(2);
    let bolt = hand(&mut g, 1, catalog::lightning_bolt());
    script(&mut g, [DecisionAnswer::Cards(vec![bolt])]);
    cast(&mut g, catalog::thought_partition(), &[Target::Player(1)]);
    let d = g.players[1].hand[0].definition.arc();
    assert_eq!((d.cost.cmc(), d.printed_colors()), (5, vec![Color::White]));
}

/// Thought-String Analyst pays life for a card it may play off any mana.
#[test]
fn analyst_pays_for_what_it_reads() {
    let mut g = pod(2);
    let bear = on_top(&mut g, 1, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::thought_string_analyst());
    upkeep(&mut g, 0);
    assert_eq!(life(&g, 0), 18);
    let c = g.exile.iter().find(|c| c.id == bear).unwrap();
    assert!(c.face_down && c.may_play_until.as_ref().is_some_and(|m| m.player == 0));
}

/// Thendar repays each nonbasic land with a tapped Wastes, to whoever lost it.
#[test]
fn thendar_leaves_wastes() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::thendar_the_overminer());
    let land = ready(&mut g, 1, catalog::cephalid_coliseum());
    destroy(&mut g, land);
    let wastes = g.battlefield.iter().find(|c| c.definition.name == "Wastes").unwrap();
    assert!(wastes.controller == 1 && wastes.tapped);
}

/// Paradox Kraken sends a Hatchling ahead, and climbs out of a deep graveyard.
#[test]
fn paradox_kraken_outgrows_the_library() {
    let mut g = pod(2);
    let kraken = ready(&mut g, 0, catalog::paradox_kraken());
    destroy(&mut g, kraken);
    assert_eq!(held(&g, 0), ["Kraken Hatchling"]);
    assert!(!activate(&mut g, kraken, 0, &[]));
    g.players[0].library.clear();
    assert!(activate(&mut g, kraken, 0, &[]));
    assert!(on_board(&g, kraken));
}

/// Scintillating Encore brings a creature back tapped, its bonus kept.
#[test]
fn an_encore_brings_it_back() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::scintillating_encore(), &[perm(bear)]);
    destroy(&mut g, bear);
    assert!(on_board(&g, bear) && tapped(&g, bear));
    assert_eq!(pt(&g, bear), (4, 2));
}

/// Valiant Farewell's boon is the fallen creature's.
#[test]
fn a_farewell_leaves_a_boon() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::valiant_farewell(), &[perm(bear)]);
    let early = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(pt(&g, early), (2, 2));
    destroy(&mut g, bear);
    let heir = cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(pt(&g, heir), (4, 2));
}

/// Sarkhan's Dragons cost their mana value, less {1}, off any mana.
#[test]
fn sarkhan_reprices_dragons() {
    let mut g = pod(2);
    let sarkhan = ready(&mut g, 0, catalog::sarkhan_wanderer_to_shiv());
    assert!(loyalty(&mut g, sarkhan, 1, None));
    assert_eq!(held(&g, 0), ["Shivan Dragon"]);
    let other = ready(&mut g, 0, catalog::sarkhan_wanderer_to_shiv());
    assert!(loyalty(&mut g, other, 0, None));
    let d = g.players[0].hand[0].definition.arc();
    assert_eq!(d.alternative_cost.as_ref().unwrap().mana_cost.cmc(), 6);
    assert_eq!(d.static_abilities.len(), 1);
}

fn loyalty(g: &mut GameState, id: CardId, index: usize, target: Option<Target>) -> bool {
    g.priority.player_with_priority = 0;
    let ok = g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: id, ability_index: index, target, x_value: None });
    drain_stack(g);
    ok.is_ok()
}

/// Oko, Quintorius: tax, a silenced creature, and the counters.
#[test]
fn walkers_of_the_fae() {
    let mut g = pod(2);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    let oko = ready(&mut g, 0, catalog::oko_lord_of_the_fae());
    assert!(loyalty(&mut g, oko, 0, Some(perm(angel))));
    assert!(!has(&g, angel, Keyword::Flying));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!has(&g, angel, Keyword::Flying));
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(has(&g, angel, Keyword::Flying));

    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let quin = enters(&mut g, 0, catalog::quintorius_fate_splitter());
    assert!(loyalty(&mut g, quin, 2, None) && loyalty(&mut g, quin, 0, None), "twice the turn he enters");
    assert_eq!((pt(&g, bear), life(&g, 0)), ((4, 4), 23), "a counter, proliferated");
    assert!(!loyalty(&mut g, quin, 0, None));
}

/// The finishers: Verdant Rejuvenation, Variable Solutions, Wildgrove Summoner.
#[test]
fn seekers_onto_the_battlefield() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::grizzly_bears());
    for _ in 0..3 {
        on_top(&mut g, 0, catalog::serra_angel());
    }
    cast(&mut g, catalog::verdant_rejuvenation(), &[]);
    assert_eq!(named(&g, "Serra Angel"), 2);

    some_stream(|g| {
        let rock = ready(g, 1, catalog::sol_ring());
        let spell = hand(g, 0, catalog::variable_solutions());
        assert!(cast_x(g, spell, &[], Some(4), None));
        assert!(!on_board(g, rock) && named(g, "Island") >= 1);
        g.battlefield.iter().any(|c| c.definition.is_creature() && c.definition.cost.cmc() == 4)
    });

    let mut g = pod(2);
    let wood = hand(&mut g, 0, catalog::forest());
    for _ in 0..2 {
        g.add_card_to_library(0, catalog::forest());
    }
    let summoner = enters(&mut g, 0, catalog::wildgrove_summoner());
    assert!(g.players[0].hand.iter().find(|c| c.id == wood).unwrap().definition.is_creature());
    destroy(&mut g, summoner);
    let walkers: Vec<CardId> =
        g.battlefield.iter().filter(|c| c.definition.name == "Forest").map(|c| c.id).collect();
    assert_eq!(walkers.len(), 2);
    assert!(walkers.iter().all(|&f| pt(&g, f) == (3, 4) && has(&g, f, Keyword::Haste)));
}

/// Skywriter Djinn stops once the hand matches the domain; Slayer's Bounty and the Tome open their books.
#[test]
fn books_are_opened() {
    let mut g = pod(2);
    for land in [catalog::island, catalog::plains, catalog::forest] {
        ready(&mut g, 0, land());
    }
    enters(&mut g, 0, catalog::skywriter_djinn());
    assert_eq!(cards(&g, 0), 3);

    let mut g = pod(2);
    let bounty = ready(&mut g, 0, catalog::slayers_bounty());
    assert!(activate(&mut g, bounty, 0, &[]));
    assert_eq!(cards(&g, 0), 2, "a draw and a draft");

    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let tome = ready(&mut g, 0, catalog::tome_of_gadwick());
    g.battlefield_find_mut(tome).unwrap().attached_to = Some(bear);
    assert!(attack(&mut g, bear, 1));
    assert_eq!((pt(&g, bear), cards(&g, 0)), ((3, 2), 1));
}

/// Ulder, Unexpected Allies: double team for a turn only.
#[test]
fn double_team_for_a_turn() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    bury(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::unexpected_allies(), &[perm(bear)]);
    assert!(has(&g, bear, Keyword::FirstStrike) && pt(&g, bear) == (4, 2));
    assert!(attack(&mut g, bear, 1));
    assert_eq!(held(&g, 0), ["Grizzly Bears"]);

    let mut g = pod(2);
    let ulder = ready(&mut g, 0, catalog::ulder_ravengard_marshal());
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    assert!(attack_all(&mut g, &[(ulder, 1), (elf, 1)]));
    assert_eq!(held(&g, 0), ["Llanowar Elves"]);
}

/// Sproutwatch Dryad copies the keywords it can see.
#[test]
fn the_dryad_learns_from_hand_and_board() {
    let mut g = pod(2);
    let dryad = ready(&mut g, 0, catalog::sproutwatch_dryad());
    hand(&mut g, 0, catalog::serra_angel());
    ready(&mut g, 0, catalog::colossal_dreadmaw());
    begin(&mut g, 0, TurnStep::BeginCombat);
    let learned = [Keyword::Flying, Keyword::Vigilance, Keyword::Trample].map(|k| has(&g, dryad, k));
    assert_eq!((learned, has(&g, dryad, Keyword::Haste)), ([true; 3], false));
}

/// Ursine Guide enters prepared; Rootha prepares for an artifact; Richlau mends one.
#[test]
fn artisans_and_guides() {
    let mut g = pod(2);
    let guide = enters(&mut g, 0, catalog::ursine_guide());
    assert_eq!(count(&g, guide, CounterType::Prepared), 1);
    let rootha = ready(&mut g, 0, catalog::rootha_ardent_artisan());
    let rock = ready(&mut g, 0, catalog::sol_ring());
    assert!(activate(&mut g, rootha, 0, &[]) && !on_board(&g, rock));
    assert_eq!(count(&g, rootha, CounterType::Prepared), 1);

    ready(&mut g, 0, catalog::richlau_headmaster());
    g.players[0].mana_pool.add_colorless(1);
    script(&mut g, [yes()]);
    flood(&mut g, 0);
    end_step(&mut g, 0);
    assert_eq!(g.players[0].library[1].id, rock);
}

/// Veteran Ghoulcaller doubles what a graveyard gives back; Water Weird and Turbocharged Escape.
#[test]
fn small_change() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::veteran_ghoulcaller());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    resolve(&mut g, &Effect::Move { what: Selector::This, to: ZoneDest::Hand(PlayerRef::You) }, bear, 0);
    assert_eq!(held(&g, 0), ["Grizzly Bears"; 2]);

    let mut g = pod(2);
    on_top(&mut g, 0, catalog::opt());
    let weird = ready(&mut g, 0, catalog::water_weird());
    assert!(attack(&mut g, weird, 1));
    combat(&mut g);
    assert_eq!(pt(&g, weird), (4, 5));

    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let ship = ready(&mut g, 0, catalog::support_skyforge());
    cast(&mut g, catalog::turbocharged_escape(), &[]);
    assert!(!on_board(&g, bear) && g.battlefield_find(ship).unwrap().definition.is_creature());
    assert!(attack(&mut g, ship, 1));
    assert!(g.players[0].hand[0].definition.card_types.contains(&CardType::Creature));

    // Sune's Intervention, all at once.
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::grizzly_bears());
    let spell = hand(&mut g, 0, catalog::sunes_intervention());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellSpree {
        card_id: spell,
        spree_modes: vec![0, 1, 4],
        target: Some(Target::Player(0)),
        additional_targets: vec![],
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!((tokens(&g, 0).len(), held(&g, 0), life(&g, 0)), (2, vec!["Grizzly Bears"], 23));
}

/// Slivers off the Weftwinder: warp from hand, and a card each.
#[test]
fn slivers_warp_in() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sliver_weftwinder());
    let library = g.players[0].library.len();
    let sliver = enters(&mut g, 0, catalog::predatory_sliver());
    assert_eq!((cards(&g, 0), g.players[0].library.len()), (1, library));
    assert!(g.battlefield_find(sliver).unwrap().definition.subtypes.creature_types.contains(&CreatureType::Sliver));
}

/// Scalar Scholar cheapens {X} cards everywhere; Phantasmal Extraction reaches hand and graveyard.
#[test]
fn scalars_and_extractions() {
    let mut g = pod(2);
    let spell = hand(&mut g, 0, catalog::variable_solutions());
    enters(&mut g, 0, catalog::scalar_scholar());
    assert_eq!(g.players[0].hand.iter().find(|c| c.id == spell).unwrap().definition.static_abilities.len(), 1);

    let dead = bury(&mut g, 1, catalog::colossal_dreadmaw());
    script(&mut g, [DecisionAnswer::Cards(vec![dead])]);
    cast(&mut g, catalog::phantasmal_extraction(), &[Target::Player(1)]);
    assert!(exiled(&g, dead));
}

/// Waystone's Guidance marches with the first creature spell; Volatile Orbit burns beside a Planet.
#[test]
fn guidance_and_orbit() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::waystones_guidance());
    let first = cast(&mut g, catalog::grizzly_bears(), &[]);
    let second = cast(&mut g, catalog::grizzly_bears(), &[]);
    let gained = |g: &GameState, id| g.battlefield_find(id).unwrap().definition.triggered_abilities.len();
    assert_eq!((gained(&g, first), gained(&g, second)), (1, 0));

    let mut g = pod(2);
    let orbit = ready(&mut g, 0, catalog::volatile_orbit());
    assert!(activate(&mut g, orbit, 0, &[]));
    let planet = g.battlefield.last().unwrap();
    assert!(planet.tapped && planet.counter_count(CounterType::Charge) == 8);
    let foe = ready(&mut g, 1, catalog::serra_angel());
    enters(&mut g, 0, catalog::volatile_orbit());
    assert!(in_graveyard(&g, 1, foe) || life(&g, 1) == 16);
}

/// Pep's raids make artifacts, and artifacts make mana.
#[test]
fn pep_plunders() {
    let mut g = pod(2);
    let bear = on_top(&mut g, 1, catalog::grizzly_bears());
    let pep = ready(&mut g, 0, catalog::pep_raucous_raider());
    assert!(attack(&mut g, pep, 1));
    combat(&mut g);
    let loot = g.exile.iter().find(|c| c.id == bear).unwrap();
    assert!(loot.definition.is_artifact() && loot.may_play_until.is_some());
}
