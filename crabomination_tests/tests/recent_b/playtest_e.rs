//! `decks::playtest_e` — Mystery Booster 2's playtest cards.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::{GameAction, GameState, drain_stack};

use super::cmdr_kit::*;

fn loyalty(g: &mut GameState, id: CardId, index: usize, target: Option<Target>) -> bool {
    let ok = g
        .perform_action(GameAction::ActivateLoyaltyAbility { card_id: id, ability_index: index, target, x_value: None })
        .is_ok();
    drain_stack(g);
    ok
}

fn untapped(g: &mut GameState, id: CardId) {
    g.battlefield_find_mut(id).unwrap().tapped = false;
}

#[test]
fn there_their_and_theyre() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    cast(&mut g, catalog::there(), &[perm(bear)]);
    assert!(on_board(&g, bear) && !tapped(&g, bear));
    cast(&mut g, catalog::theyre(), &[perm(bear)]);
    assert!(has(&g, bear, Keyword::Unblockable));
    cast(&mut g, catalog::their(), &[Target::Player(1), perm(bear)]);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 1);
}

/// What each land does when tapped, and what it asks first.
#[test]
fn playtest_lands() {
    let mut g = pod(2);
    let town = enters(&mut g, 0, catalog::value_town());
    assert!(tapped(&g, town));
    let water = enters(&mut g, 0, catalog::slumbering_waterways());
    assert!(tapped(&g, water) && has(&g, water, Keyword::Flying));

    let elevator = ready(&mut g, 0, catalog::temur_elevator());
    assert!(activate(&mut g, elevator, 0, &[]));
    assert_eq!(life(&g, 0), 19);
    g.players[0].city_blessing = true;
    untapped(&mut g, elevator);
    assert!(activate(&mut g, elevator, 1, &[]));
    assert_eq!(life(&g, 0), 19);

    let goblin = ready(&mut g, 0, catalog::gobland());
    assert!(activate(&mut g, goblin, 0, &[]) && pt(&g, goblin) == (2, 1));
    let seen = g.computed_permanent(goblin).unwrap();
    assert!(seen.subtypes().land_types.contains(&LandType::Mountain));
    assert!(seen.subtypes().creature_types.contains(&CreatureType::Goblin));
}

/// Played from hand it is tapped; fetched, it isn't.
#[test]
fn fetching_garden_wants_fetching() {
    let mut g = pod(2);
    let garden = hand(&mut g, 0, catalog::fetching_garden());
    g.perform_action(GameAction::PlayLand(garden)).unwrap();
    assert!(tapped(&g, garden));
    let fetched = enters(&mut g, 0, catalog::fetching_garden());
    assert!(!tapped(&g, fetched));
}

#[test]
fn under_construction_skyscraper_goes_up() {
    let mut g = pod(2);
    let tower = ready(&mut g, 0, catalog::under_construction_skyscraper());
    assert!(!activate(&mut g, tower, 2, &[]), "no colors at the ground floor");
    assert!(activate(&mut g, tower, 1, &[]));
    assert!(activate(&mut g, tower, 2, &[]));
    untapped(&mut g, tower);
    g.battlefield_find_mut(tower).unwrap().add_counters(CounterType::Level, 7);
    assert!(!activate(&mut g, tower, 2, &[]) && activate(&mut g, tower, 5, &[]));
}

/// Land casualty: a creature of power 2 or more buys a second Hideout.
#[test]
fn maestros_hideout_takes_a_casualty() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let land = hand(&mut g, 0, catalog::maestros_totally_safe_hideout());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![bear])]);
    g.perform_action(GameAction::PlayLand(land)).unwrap();
    drain_stack(&mut g);
    assert!(!on_board(&g, bear));
    assert_eq!((named(&g, "Maestros' Totally Safe Hideout"), tapped(&g, land)), (2, true));
}

#[test]
fn processing_plant_recycles_or_exiles() {
    let mut g = pod(2);
    let deck = g.players[1].library.len();
    let plant = enters(&mut g, 0, catalog::processing_plant());
    assert!(tapped(&g, plant) && g.exile.len() == 1 && g.players[1].library.len() == deck - 1);
    let waste = g.exile[0].id;
    script(&mut g, [DecisionAnswer::Cards(vec![waste])]);
    let plant = enters(&mut g, 0, catalog::processing_plant());
    assert!(!tapped(&g, plant) && in_graveyard(&g, 1, waste));
}

/// Thirteen exiles, and Emrakul is cast off the Moon.
#[test]
fn the_heron_moon_releases_emrakul() {
    let mut g = pod(2);
    let moon = ready(&mut g, 0, catalog::the_heron_moon());
    let bottom = g.players[1].library.last().unwrap().id;
    assert!(activate(&mut g, moon, 1, &[Target::Player(1)]));
    assert!(exiled(&g, bottom));
    assert_eq!(count(&g, moon, CounterType::Lore), 1);
    g.battlefield_find_mut(moon).unwrap().add_counters(CounterType::Lore, 11);
    untapped(&mut g, moon);
    assert!(activate(&mut g, moon, 1, &[Target::Player(1)]));
    assert!(!on_board(&g, moon));
    assert_eq!(named(&g, "Emrakul, the Promised End"), 1);
}

#[test]
fn wrenn_and_one_is_a_land_with_loyalty() {
    let mut g = pod(2);
    let wrenn = hand(&mut g, 0, catalog::wrenn_and_one());
    g.perform_action(GameAction::PlayLand(wrenn)).unwrap();
    assert_eq!(count(&g, wrenn, CounterType::Loyalty), 1);
    assert!(!activate(&mut g, wrenn, 0, &[]));
    assert!(loyalty(&mut g, wrenn, 0, None));
    let made = |g: &GameState| g.computed_permanent(wrenn).is_some() && g.players[0].mana_pool.total() > 0;
    g.players[0].mana_pool.empty();
    assert!(activate(&mut g, wrenn, 0, &[]) && made(&g));
    g.battlefield_find_mut(wrenn).unwrap().add_counters(CounterType::Loyalty, 3);
    g.battlefield_find_mut(wrenn).unwrap().loyalty_uses_this_turn = 0;
    ready(&mut g, 0, catalog::grizzly_bears());
    assert!(loyalty(&mut g, wrenn, 2, None));
    g.players[0].mana_pool.empty();
    begin(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(g.players[0].mana_pool.total(), 1, "{{G}} for the Bear");
}

/// Everything on the list, or nothing happens.
#[test]
fn wowzer_wants_the_whole_list() {
    let all = |blood: bool| {
        let mut g = pod(2);
        let wowzer = ready(&mut g, 0, catalog::wowzer_the_aspirational());
        use crabomination_base::tokens::*;
        let mut kit = vec![clue_token(), food_token(), map_token(), powerstone_token(), treasure_token()];
        kit.extend(blood.then(blood_token));
        let src = bury(&mut g, 0, catalog::island());
        for t in kit {
            let mint = Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: std::sync::Arc::new(t) };
            resolve(&mut g, &mint, src, 0);
        }
        resolve(&mut g, &Effect::AddEnergy(Value::ONE), src, 0);
        resolve(&mut g, &Effect::BecomeMonarch { who: PlayerRef::You }, src, 0);
        resolve(&mut g, &Effect::TakeInitiative { who: PlayerRef::You }, src, 0);
        g.players[0].city_blessing = true;
        assert!(attack(&mut g, wowzer, 1));
        drain_stack(&mut g);
        g.game_over == Some(Some(0))
    };
    assert!(all(true) && !all(false));
}

#[test]
fn wisedrafters_will_draws_or_counters() {
    let mut g = pod(2);
    let secret = hand(&mut g, 1, catalog::island());
    let will = ready(&mut g, 0, catalog::wisedrafters_will());
    assert!(g.hand_visible_to(0, 1), "{secret:?}");
    let had = cards(&g, 0);
    assert!(activate(&mut g, will, 0, &[]));
    assert!(!on_board(&g, will) && cards(&g, 0) == had + 1);
}

/// "Activate only as a sorcery" doesn't bind Terry Pin's controller: an outlast in combat, an equip on their turn.
#[test]
fn terry_pin_ignores_sorcery_timing() {
    for (turtle, allowed) in [(false, false), (true, true)] {
        let mut g = pod(2);
        if turtle {
            ready(&mut g, 0, catalog::terry_pin_turboturtle());
        }
        let khan = ready(&mut g, 0, catalog::abzan_falconer());
        let blade = ready(&mut g, 0, catalog::bonesplitter());
        g.active_player_idx = 1;
        g.step = TurnStep::Upkeep;
        g.priority.player_with_priority = 0;
        flood(&mut g, 0);
        let outlast = GameAction::ActivateAbility {
            card_id: khan,
            ability_index: 0,
            target: None,
            additional_targets: vec![],
            x_value: None,
            mode: None,
        };
        let done = g.perform_action(outlast);
        assert_eq!(done.is_ok(), allowed, "{done:?}");
        drain_stack(&mut g);
        g.priority.player_with_priority = 0;
        assert_eq!(g.perform_action(GameAction::Equip { equipment: blade, target: khan }).is_ok(), allowed);
    }
}

/// Forest, Equipment, Vehicle: three subtypes, and the creature types don't count.
#[test]
fn subgoyf_counts_the_other_subtypes() {
    let mut g = pod(2);
    let goyf = ready(&mut g, 0, catalog::subgoyf());
    assert_eq!(pt(&g, goyf), (0, 1));
    bury(&mut g, 0, catalog::forest());
    bury(&mut g, 1, catalog::unicycle());
    bury(&mut g, 1, catalog::grizzly_bears());
    assert_eq!(pt(&g, goyf), (3, 4));
}

#[test]
fn sliver_of_hope_shields_attacking_slivers() {
    let mut g = pod(2);
    let sliver = ready(&mut g, 0, catalog::sliver_of_hope());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert!(attack(&mut g, sliver, 1) && block(&mut g, &[(wurm, sliver)]));
    combat(&mut g);
    assert!(on_board(&g, sliver) && g.battlefield_find(sliver).unwrap().damage == 0);
}

#[test]
fn combat_damage_payoffs() {
    let mut g = pod(2);
    let pinchy = ready(&mut g, 0, catalog::pinchy_mcstingbutt());
    let walker = ready(&mut g, 0, catalog::plain_walker());
    assert!(has(&g, walker, Keyword::Landwalk(LandType::Plains)));
    assert!(attack_all(&mut g, &[(pinchy, 1), (walker, 1)]));
    combat(&mut g);
    let stings = ["Death of a Thousand Stings", "Lethal Sting", "Stinging Shot"];
    assert_eq!(g.players[0].hand.iter().filter(|c| stings.contains(&c.definition.name)).count(), 1);
}

/// The copy is black, whatever the original was, and only a trip to the graveyard makes one.
#[test]
fn penumbra_umbra_leaves_a_shadow() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let umbra = cast(&mut g, catalog::penumbra_umbra(), &[perm(bear)]);
    destroy(&mut g, bear);
    assert!(on_board(&g, bear) && !on_board(&g, umbra), "umbra armor");
    let copy = tokens(&g, 0);
    assert_eq!(copy.len(), 1);
    let seen = g.computed_permanent(copy[0]).unwrap();
    assert_eq!(seen.colors.to_vec(), [crabomination::mana::Color::Black]);
    assert_eq!(pt(&g, copy[0]), (2, 2));
}

#[test]
fn new_master_of_arms_disarms() {
    let mut g = pod(2);
    let master = ready(&mut g, 0, catalog::new_master_of_arms());
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert!(!activate(&mut g, master, 0, &[perm(wurm)]), "not blocking it");
    assert!(attack(&mut g, master, 1) && block(&mut g, &[(wurm, master)]));
    g.priority.player_with_priority = 0;
    assert!(activate(&mut g, master, 0, &[perm(wurm)]));
    combat(&mut g);
    assert!(on_board(&g, master));
}

/// A draw with a hand is a loot, without one a mill.
#[test]
fn magus_of_the_chains_chains() {
    let mut g = pod(2);
    let magus = ready(&mut g, 0, catalog::magus_of_the_chains());
    let draw = Effect::Draw { who: Selector::You, amount: Value::ONE };
    g.players[0].hand.clear();
    resolve(&mut g, &draw, magus, 0);
    assert_eq!((cards(&g, 0), g.players[0].graveyard.len()), (0, 1));
    hand(&mut g, 0, catalog::island());
    resolve(&mut g, &draw, magus, 0);
    assert_eq!((cards(&g, 0), g.players[0].graveyard.len()), (1, 2));
}

#[test]
fn luxior_ignited_equips_itself() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let luxior = cast(&mut g, catalog::luxior_ignited(), &[]);
    assert!(loyalty(&mut g, luxior, 0, Some(perm(bear))));
    assert_eq!(pt(&g, bear), (4, 4), "two loyalty");
}

#[test]
fn random_cards_are_cast_or_copied() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, std::iter::repeat_n(yes(), 6));
    cast(&mut g, catalog::jund_em_out(), &[]);
    assert!(g.stack.is_empty());
    cast(&mut g, catalog::whos_that_praetor(), &[]);
    let praetor = |c: &&crabomination::card::CardInstance| c.is_token && c.definition.subtypes.creature_types.contains(&CreatureType::Praetor);
    let ebon = |c: &&crabomination::card::CardInstance| c.is_token && c.definition.name == "Ebon Praetor";
    assert!(g.battlefield.iter().any(|c| praetor(&c) || ebon(&c)));
}

/// Opponents' tokens and counters are halved, rounded down; yours are not.
#[test]
fn halving_season_halves_theirs() {
    let mut g = pod(2);
    let season = ready(&mut g, 0, catalog::halving_season());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let mint = |n| Effect::CreateToken {
        who: PlayerRef::You,
        count: Value::Const(n),
        definition: std::sync::Arc::new(crabomination_base::tokens::treasure_token()),
    };
    resolve(&mut g, &mint(5), season, 1);
    resolve(&mut g, &mint(1), season, 1);
    resolve(&mut g, &mint(3), season, 0);
    assert_eq!((tokens(&g, 1).len(), tokens(&g, 0).len()), (2, 3));
    let grow = Effect::AddCounter {
        what: Selector::ExactObjects(vec![bear]),
        kind: CounterType::PlusOnePlusOne,
        amount: Value::Const(3),
    };
    resolve(&mut g, &grow, season, 1);
    assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), 1);
    resolve(&mut g, &grow, season, 0);
    assert_eq!(count(&g, bear, CounterType::PlusOnePlusOne), 4);
}

/// Three Gunks to each opponent's library for the Guardian, and for each Ooze after it.
#[test]
fn fludge_gunks_up_libraries() {
    let mut g = pod(3);
    enters(&mut g, 0, catalog::fludge_gunk_guardian());
    let gunk = |g: &GameState, p: usize| g.players[p].library.iter().filter(|c| c.definition.name == "Gunk").count();
    assert_eq!((gunk(&g, 0), gunk(&g, 1), gunk(&g, 2)), (0, 3, 3));
    enters(&mut g, 0, catalog::acidic_slime());
    assert_eq!(gunk(&g, 1), 6);
    enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(gunk(&g, 1), 6);
}

/// Negamorph: turned up, it comes a -1/-1 counter short, and roars again.
#[test]
fn flavor_disaster_turns_up_smaller() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let card = hand(&mut g, 0, catalog::flavor_disaster());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFaceDown { card_id: card }).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, card), (2, 2));
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    g.perform_action(GameAction::TurnFaceUp { card_id: card }).unwrap();
    drain_stack(&mut g);
    assert_eq!(count(&g, card, CounterType::MinusOneMinusOne), 1);
    assert_eq!(pt(&g, card).0 + pt(&g, bear).0, 3 + 2 + 3);
}

/// A Bear is nobody's familiar; a Bird is, and so is anything called one.
#[test]
fn chea_counts_familiars() {
    let mut g = pod(3);
    let chea = ready(&mut g, 0, catalog::chea_friend_to_maybe_too_many());
    ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::birds_of_paradise());
    ready(&mut g, 0, catalog::stormscape_familiar());
    ready(&mut g, 0, catalog::arcbound_ravager());
    assert!(activate(&mut g, chea, 0, &[]));
    assert_eq!((life(&g, 1), life(&g, 2)), (18, 18));
}

#[test]
fn catch_of_the_day_is_made_to_order() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Amount(2), DecisionAnswer::Amount(2), DecisionAnswer::Amount(0)]);
    let fish = cast(&mut g, catalog::catch_of_the_day(), &[]);
    assert_eq!(pt(&g, fish), (6, 2));
    assert!(has(&g, fish, Keyword::Landwalk(LandType::Island)) && !has(&g, fish, Keyword::Vigilance));
}

#[test]
fn bolshack_dragon_burns_for_the_red_dead() {
    let mut g = pod(2);
    let dragon = ready(&mut g, 0, catalog::bolshack_dragon());
    bury(&mut g, 0, catalog::shock());
    bury(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(pt(&g, dragon), (6, 6));
    assert!(attack(&mut g, dragon, 1));
    assert_eq!(pt(&g, dragon), (7, 6));
}

#[test]
fn avacyns_collar_shackles_theirs() {
    let mut g = pod(2);
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    let mine = ready(&mut g, 0, catalog::llanowar_elves());
    let collar = ready(&mut g, 0, catalog::avacyns_collar_the_symbol_of_her_church());
    assert!(!activate(&mut g, collar, 0, &[perm(mine)]));
    assert!(activate(&mut g, collar, 0, &[perm(elf)]));
    assert!(has(&g, elf, Keyword::CantAttack) && has(&g, elf, Keyword::CantBlock));
    g.priority.player_with_priority = 1;
    assert!(!activate(&mut g, elf, 0, &[]));
}

#[test]
fn anax_cymede_kynaios_and_tiro_share_the_land() {
    let mut g = pod(3);
    let four = ready(&mut g, 0, catalog::anax_and_cymede_and_kynaios_and_tiro());
    let land = hand(&mut g, 1, catalog::island());
    g.players[2].hand.clear();
    let (one, two) = (cards(&g, 1), cards(&g, 2));
    cast(&mut g, catalog::giant_growth(), &[perm(four)]);
    assert!(on_board(&g, land));
    assert_eq!((cards(&g, 1), cards(&g, 2)), (one - 1, two + 1));
}

/// Nagas and Serpents join the Snakes, and share what the Snakes have.
#[test]
fn hish_makes_snakes_of_serpents() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::hish_of_the_snake_cult());
    let serpent = ready(&mut g, 0, catalog::sea_serpent());
    let theirs = ready(&mut g, 1, catalog::sea_serpent());
    for (id, snake) in [(serpent, true), (theirs, false)] {
        let seen = g.computed_permanent(id).unwrap();
        assert_eq!(seen.subtypes().creature_types.contains(&CreatureType::Snake), snake);
        assert_eq!(has(&g, id, Keyword::Poisonous(2)) && has(&g, id, Keyword::Deathtouch), snake);
    }
}

/// Exactly two Mothers may stand together (CR 704.5j); a third puts the legend rule back.
#[test]
fn mothers_yamazaki_come_in_twos() {
    let mut g = pod(2);
    let one = ready(&mut g, 0, catalog::mothers_yamazaki());
    assert_eq!(pt(&g, one), (2, 2));
    ready(&mut g, 0, catalog::mothers_yamazaki());
    g.check_state_based_actions();
    assert_eq!((named(&g, "Mothers Yamazaki"), pt(&g, one)), (2, (6, 6)), "each of the two says so");
    assert!(has(&g, one, Keyword::Vigilance) && has(&g, one, Keyword::Haste));
    ready(&mut g, 0, catalog::mothers_yamazaki());
    g.check_state_based_actions();
    assert_eq!(named(&g, "Mothers Yamazaki"), 1);
}

#[test]
fn questing_cosplayer_dresses_up_a_bear() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    enters(&mut g, 0, catalog::questing_cosplayer());
    let dressed: Vec<CardId> = g.battlefield.iter().filter(|c| has(&g, c.id, Keyword::CantBeBlockedByPowerAtMost(2))).map(|c| c.id).collect();
    assert_eq!(dressed.len(), 1);
    assert!(has(&g, dressed[0], Keyword::Deathtouch) && has(&g, dressed[0], Keyword::Haste));
}

/// Five resources; a discard is worth two of them.
#[test]
fn alberix_trades_in_resources() {
    let mut g = pod(2);
    let world = enters(&mut g, 0, catalog::alberix_the_trade_planet());
    assert!(on_board(&g, world) && g.exile.len() == 5);
    g.players[0].hand.clear();
    hand(&mut g, 0, catalog::island());
    script(&mut g, [DecisionAnswer::Mode(0)]);
    begin(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!((g.exile.len(), cards(&g, 0)), (3, 2));
}

/// CR 614 — the loss that would have been turns the Contract over; under the Minion you can't lose.
#[test]
fn lilianas_other_contract_reads_the_small_print() {
    let mut g = pod(2);
    let deal = cast(&mut g, catalog::lilianas_other_contract(), &[]);
    assert_eq!(life(&g, 0), 17);
    resolve(&mut g, &Effect::LoseLife { who: Selector::You, amount: Value::Const(17) }, deal, 0);
    g.check_state_based_actions();
    assert!(g.game_over.is_none() && g.players[0].is_alive());
    let minion = g.battlefield_find(deal).unwrap();
    assert_eq!((minion.definition.name, count(&g, deal, CounterType::Loyalty)), ("Liliana's Undead Minion", 5));
    destroy(&mut g, deal);
    g.check_state_based_actions();
    assert!(g.game_over.is_some());
}

#[test]
fn indicate_and_recall() {
    let mut g = pod(2);
    let land = ready(&mut g, 1, catalog::island());
    assert!(legal(&g, catalog::indicate(), &[perm(land)]));
    let had = cards(&g, 1);
    cast(&mut g, catalog::cant_quite_recall(), &[Target::Player(1)]);
    assert_eq!(cards(&g, 1), had + 3);
}

/// The Equipment in hand takes the bearer over, and the Things go to hand.
#[test]
fn arcanum_things_swaps_with_the_hand() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let things = ready(&mut g, 0, catalog::arcanum_things());
    g.battlefield_find_mut(things).unwrap().attached_to = Some(bear);
    assert!(has(&g, bear, Keyword::Flying));
    let axe = hand(&mut g, 0, catalog::bonesplitter());
    script(&mut g, [DecisionAnswer::Cards(vec![axe])]);
    assert!(activate(&mut g, things, 0, &[]));
    assert!(in_hand(&g, 0, things) && pt(&g, bear) == (4, 2) && !has(&g, bear, Keyword::Flying));
}

/// No lore as it enters or in the main phase; a chapter each end step.
#[test]
fn night_of_the_flying_merfolk_is_told_at_bedtime() {
    let mut g = pod(2);
    let story = cast(&mut g, catalog::night_of_the_flying_merfolk(), &[]);
    let lore = |g: &GameState| count(g, story, CounterType::Lore);
    assert_eq!(lore(&g), 0);
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    assert_eq!((lore(&g), named(&g, "Merfolk")), (1, 2));
    until(&mut g, 1, TurnStep::End);
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert_eq!(lore(&g), 1);
    let fish = tokens(&g, 0)[0];
    g.battlefield_find_mut(fish).unwrap().tapped = true;
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    assert!(lore(&g) == 2 && has(&g, fish, Keyword::Flying) && !has(&g, tokens(&g, 0)[1], Keyword::Flying));
}

#[test]
fn a_girl_and_her_dogs_names_each() {
    let mut g = pod(2);
    let girl = enters(&mut g, 0, catalog::a_girl_and_her_dogs());
    let dog = g.battlefield_find(tokens(&g, 0)[0]).unwrap();
    assert!(dog.definition.is_legendary() && !dog.definition.name.is_empty());
    g.battlefield_find_mut(girl).unwrap().clear_summoning_sickness();
    assert!(attack(&mut g, girl, 1));
    assert_eq!(pt(&g, girl), (4, 4));
}
