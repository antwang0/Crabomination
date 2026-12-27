//! `decks::cmdr_dec23_j` — the last of the Commander-legal cards.

use crabomination::card::{CardId, CardType, CounterType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

fn spell(card_id: CardId, target: Option<Target>) -> GameAction {
    GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value: None }
}

/// CR 702.165a / 707.10 — the backup ability is copied for the other creature you point the copy at, once a turn;
/// a trigger that merely puts counters on the creature isn't backup.
#[test]
fn mirror_shield_hoplite_copies_one_backup_a_turn() {
    let mut g = pod(2);
    let hoplite = ready(&mut g, 0, catalog::mirror_shield_hoplite());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear)), DecisionAnswer::Target(perm(hoplite))]);
    cast(&mut g, catalog::golden_scale_aeronaut(), &[]);
    let boosted: Vec<_> = [hoplite, bear].into_iter().filter(|id| has(&g, *id, Keyword::Flying)).collect();
    let counters = count(&g, hoplite, CounterType::PlusOnePlusOne) + count(&g, bear, CounterType::PlusOnePlusOne);
    assert_eq!((counters, boosted.len()), (2, 2), "one counter each, and both fly");
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    cast(&mut g, catalog::golden_scale_aeronaut(), &[]);
    let counters = count(&g, hoplite, CounterType::PlusOnePlusOne) + count(&g, bear, CounterType::PlusOnePlusOne);
    assert_eq!(counters, 3, "once each turn");
}

/// The shape read is exactly the cards that print backup.
#[test]
fn backup_is_read_off_the_ability_shape() {
    let mut found: Vec<&str> = crabomination_catalog::sets::all_factories::all_catalog_card_factories()
        .map(|f| f())
        .filter(|d| d.triggered_abilities.iter().any(|t| t.is_backup()))
        .map(|d| d.name)
        .collect();
    found.sort_unstable();
    found.dedup();
    assert_eq!(
        found,
        [
            "Archpriest of Shadows",
            "Bola Slinger",
            "Boon-Bringer Valkyrie",
            "Bright-Palm, Soul Awakener",
            "Chomping Kavu",
            "Conclave Sledge-Captain",
            "Consuming Aetherborn",
            "Cragsmasher Yeti",
            "Death-Greeter's Champion",
            "Doomskar Warrior",
            "Emergent Woodwurm",
            "Enduring Bondwarden",
            "Fearless Skald",
            "Gloomfang Mauler",
            "Golden-Scale Aeronaut",
            "Guardian Scalelord",
            "Hangar Scrounger",
            "Mirror-Style Master",
            "Redcap Heelslasher",
            "Saiba Cryptomancer",
            "Scorn-Blade Berserker",
            "Serpent-Blade Assailant",
            "Sigiled Sentinel",
            "Streetwise Negotiator",
            "Voldaren Thrillseeker",
        ]
    );
}

/// Cast from hand it rolls for mana; blinked back from exile it doesn't.
#[test]
fn name_sticker_goblin_rolls_only_off_the_hand() {
    for (roll, reds) in [(6, 4), (7, 5), (15, 6)] {
        let mut g = pod(2);
        let id = hand(&mut g, 0, catalog::name_sticker_goblin());
        g.players[0].mana_pool.add(Color::Red, 3);
        script(&mut g, [DecisionAnswer::DieRoll(roll)]);
        g.perform_action(spell(id, None)).unwrap();
        drain_stack(&mut g);
        assert_eq!(g.players[0].mana_pool.amount(Color::Red), reds, "rolled {roll}");
        cast(&mut g, catalog::cloudshift(), &[perm(id)]);
        flood(&mut g, 0);
        assert!(on_board(&g, id));
    }
}

/// CR 601.3 — castable only once a red instant or sorcery has hurt you, and it answers the last one's controller.
#[test]
fn suffocation_chokes_the_last_red_mage() {
    let mut g = pod(3);
    assert!(!legal(&g, catalog::suffocation(), &[]), "nobody has burned you");
    for seat in [1, 2] {
        let bolt = hand(&mut g, seat, catalog::lightning_bolt());
        g.players[seat].mana_pool.add(Color::Red, 1);
        g.priority.player_with_priority = seat;
        g.perform_action(spell(bolt, Some(Target::Player(0)))).unwrap();
        drain_stack(&mut g);
    }
    let before = [g.players[1].life, g.players[2].life];
    cast(&mut g, catalog::suffocation(), &[]);
    assert_eq!([g.players[1].life, g.players[2].life], [before[0], before[1] - 4]);
}

/// The opponent picks: three cards for you, or two of their creatures (targeted, so hexproof ones are safe).
#[test]
fn fatal_lore_is_the_opponents_choice() {
    let mut g = pod(2);
    let size = g.players[0].hand.len();
    script(&mut g, [DecisionAnswer::Amount(0)]);
    cast(&mut g, catalog::fatal_lore(), &[]);
    assert_eq!(g.players[0].hand.len(), size + 3);

    let mut g = pod(2);
    let doomed = [ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant())];
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let safe = ready(&mut g, 1, catalog::gladecover_scout());
    script(&mut g, [DecisionAnswer::Amount(1)]);
    let held = g.players[1].hand.len();
    cast(&mut g, catalog::fatal_lore(), &[]);
    assert_eq!(doomed.map(|id| on_board(&g, id)), [false, false]);
    assert!(on_board(&g, mine) && on_board(&g, safe));
    assert!(g.players[1].hand.len() <= held + 3);
}

/// CR 201.4 — each player's name locks everybody out of the spell or the land; a basic land can't be named.
#[test]
fn null_chamber_shuts_out_two_names() {
    let mut g = pod(2);
    script(
        &mut g,
        [DecisionAnswer::NamedCard("Hill Giant".into()), DecisionAnswer::NamedCard("Strip Mine".into())],
    );
    let id = cast(&mut g, catalog::null_chamber(), &[]);
    assert!(on_board(&g, id));
    assert!(!legal(&g, catalog::hill_giant(), &[]));
    assert!(legal(&g, catalog::grizzly_bears(), &[]));
    let mine = hand(&mut g, 0, catalog::strip_mine());
    let ghost = hand(&mut g, 0, catalog::wasteland());
    assert!(g.perform_action(GameAction::PlayLand(mine)).is_err());
    g.perform_action(GameAction::PlayLand(ghost)).unwrap();

    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::NamedCard("Island".into()), DecisionAnswer::NamedCard("Island".into())]);
    cast(&mut g, catalog::null_chamber(), &[]);
    let island = hand(&mut g, 0, catalog::island());
    g.perform_action(GameAction::PlayLand(island)).unwrap();
}

fn swamp(g: &GameState, id: CardId) -> bool {
    g.computed_permanent(id).unwrap().subtypes().land_types.contains(&LandType::Swamp)
}

/// CR 611.2 — a mire lasts as long as its counter, and the dead Tomb drains one land an upkeep, only its own.
#[test]
fn cyclopean_tomb_drains_its_mires_one_by_one() {
    let mut g = pod(2);
    let tomb = ready(&mut g, 0, catalog::cyclopean_tomb());
    let lands = [ready(&mut g, 1, catalog::forest()), ready(&mut g, 1, catalog::island())];
    assert!(!activate(&mut g, tomb, 0, &[perm(lands[0])]), "only during your upkeep");
    g.step = TurnStep::Upkeep;
    for land in lands {
        assert!(activate(&mut g, tomb, 0, &[perm(land)]));
        assert!(swamp(&g, land));
        g.battlefield_find_mut(tomb).unwrap().tapped = false;
    }
    destroy(&mut g, tomb);
    drain_stack(&mut g);
    assert!(lands.iter().all(|l| swamp(&g, *l)), "the Tomb is gone, the mires aren't");
    for left in [1, 0, 0] {
        upkeep(&mut g, 0);
        assert_eq!(lands.iter().filter(|l| swamp(&g, **l)).count(), left);
    }
}

/// CR 106.7 — the untapped land's own types; no tapped land across the table, no mana.
#[test]
fn benthic_explorers_borrows_a_tapped_land() {
    let mut g = pod(2);
    let scout = ready(&mut g, 0, catalog::benthic_explorers());
    let mine = ready(&mut g, 0, catalog::swamp());
    let theirs = ready(&mut g, 1, catalog::forest());
    g.battlefield_find_mut(mine).unwrap().tapped = true;
    let tap = GameAction::ActivateAbility {
        card_id: scout,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    };
    assert!(g.perform_action(tap.clone()).is_err(), "your own land doesn't count");
    g.battlefield_find_mut(theirs).unwrap().tapped = true;
    g.perform_action(tap).unwrap();
    assert!(!tapped(&g, theirs) && tapped(&g, scout) && tapped(&g, mine));
    assert_eq!(g.players[0].mana_pool.amount(Color::Green), 1);
}

/// The card waits this turn only, at its own price.
#[test]
fn wish_plays_a_sideboard_card_this_turn() {
    let mut g = pod(2);
    let bear = g.add_card_to_sideboard(0, catalog::grizzly_bears());
    cast(&mut g, catalog::wish(), &[]);
    assert!(g.players[0].sideboard.is_empty());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: bear,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).is_some_and(|c| c.definition.card_types.contains(&CardType::Creature)));

    let mut g = pod(2);
    let id = cast(&mut g, catalog::wish(), &[]);
    assert!(in_graveyard(&g, 0, id), "CR 903.11: nothing outside the game");
}

fn tap_for_mana(card_id: CardId) -> GameAction {
    GameAction::ActivateAbility {
        card_id,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    }
}

/// CR 106.6 — another player's lands tap for you, and what they make pays for spells alone.
#[test]
fn piracy_taps_other_players_lands_for_spells() {
    let mut g = pod(2);
    let theirs = ready(&mut g, 1, catalog::mountain());
    let rock = ready(&mut g, 1, catalog::sol_ring());
    assert!(g.perform_action(tap_for_mana(theirs)).is_err());
    let id = hand(&mut g, 0, catalog::piracy());
    g.players[0].mana_pool.add(Color::Blue, 2);
    g.perform_action(spell(id, None)).unwrap();
    drain_stack(&mut g);
    assert!(g.perform_action(tap_for_mana(rock)).is_err(), "lands only");
    g.perform_action(tap_for_mana(theirs)).unwrap();
    assert!(tapped(&g, theirs));
    assert_eq!((g.players[0].mana_pool.amount(Color::Red), g.players[0].mana_pool.restricted_total()), (0, 1));
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    g.perform_action(spell(bolt, Some(Target::Player(1)))).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 17);
}

/// CR 509.1 — the piles meet attackers at random, so over many seeds one named for either attacker blocks both, and a
/// creature that can't block the one it met blocks nothing.
#[test]
fn camouflage_deals_the_piles_at_random() {
    let (mut met_bear, mut met_bird) = (0, 0);
    for seed in 0..24 {
        let mut g = pod(2);
        g.rng.reseed(seed);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let bird = ready(&mut g, 0, catalog::serra_angel());
        let wall = ready(&mut g, 1, catalog::hill_giant());
        assert!(!legal(&g, catalog::camouflage(), &[]), "only in your declare attackers step");
        assert!(attack_all(&mut g, &[(bear, 1), (bird, 1)]));
        cast(&mut g, catalog::camouflage(), &[]);
        assert!(block(&mut g, &[(wall, bear)]));
        if g.blockers_of(bear).contains(&wall) {
            met_bear += 1;
        } else {
            met_bird += 1;
            assert!(g.blockers_of(bird).is_empty(), "no reach, no block");
        }
    }
    assert!(met_bear > 0 && met_bird > 0, "{met_bear} / {met_bird}");
}

/// The mana comes back for that card alone; it is cast from exile at its own price.
#[test]
fn ice_cauldron_saves_mana_for_one_card() {
    let mut g = pod(2);
    let pot = ready(&mut g, 0, catalog::ice_cauldron());
    let giant = hand(&mut g, 0, catalog::hill_giant());
    script(&mut g, [DecisionAnswer::Cards(vec![giant])]);
    g.players[0].mana_pool.add(Color::Red, 2);
    let mut store = tap_for_mana(pot);
    if let GameAction::ActivateAbility { x_value, .. } = &mut store {
        *x_value = Some(2);
    }
    g.perform_action(store.clone()).unwrap();
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == giant));
    assert_eq!(count(&g, pot, CounterType::Charge), 1);
    g.battlefield_find_mut(pot).unwrap().tapped = false;
    assert!(g.perform_action(store).is_err(), "one charge at a time");
    let mut pour = tap_for_mana(pot);
    if let GameAction::ActivateAbility { ability_index, .. } = &mut pour {
        *ability_index = 1;
    }
    g.perform_action(pour).unwrap();
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    assert!(g.perform_action(spell(bolt, Some(Target::Player(1)))).is_err(), "only the iced card");
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::CastFromZoneWithoutPaying {
        card_id: giant,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, giant));
    assert_eq!(g.players[0].mana_pool.total() + g.players[0].mana_pool.restricted_total(), 0);
}

/// CR 708 — the {X} spent must be able to pay for the card; tapping or damage turns it up, and nothing else does.
#[test]
fn illusionary_mask_comes_off_on_the_first_blow() {
    let mut g = pod(2);
    let mask = ready(&mut g, 0, catalog::illusionary_mask());
    let giant = hand(&mut g, 0, catalog::hill_giant());
    let wear = |g: &mut GameState, colour, n| {
        g.players[0].mana_pool.add(colour, n);
        let mut a = tap_for_mana(mask);
        if let GameAction::ActivateAbility { x_value, .. } = &mut a {
            *x_value = Some(n);
        }
        g.perform_action(a).unwrap();
        drain_stack(g);
    };
    wear(&mut g, Color::Green, 4);
    assert!(in_hand(&g, 0, giant), "green mana can't pay for a red card");
    wear(&mut g, Color::Red, 4);
    assert_eq!(pt(&g, giant), (2, 2));
    g.players[0].mana_pool.add(Color::Red, 4);
    assert!(g.perform_action(GameAction::TurnFaceUp { card_id: giant }).is_err(), "it has no morph cost");
    g.clear_sickness(giant);
    assert!(attack(&mut g, giant, 1));
    assert_eq!(pt(&g, giant), (3, 3), "becoming tapped turned it up");

    let mut g = pod(2);
    let mask = ready(&mut g, 0, catalog::illusionary_mask());
    let giant = hand(&mut g, 0, catalog::hill_giant());
    g.players[0].mana_pool.add(Color::Red, 4);
    let mut a = tap_for_mana(mask);
    if let GameAction::ActivateAbility { x_value, .. } = &mut a {
        *x_value = Some(4);
    }
    g.perform_action(a).unwrap();
    drain_stack(&mut g);
    let shock = hand(&mut g, 1, catalog::shock());
    g.players[1].mana_pool.add(Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(spell(shock, Some(perm(giant)))).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, giant), (3, 3), "2 damage doesn't kill the giant under the mask");
}

/// The colors paid are known after the question too: one who is asked which creature gets it.
#[test]
fn illusionary_mask_asks_and_then_casts() {
    let mut g = pod(2);
    let mask = ready(&mut g, 0, catalog::illusionary_mask());
    let giant = hand(&mut g, 0, catalog::hill_giant());
    g.players[0].wants_ui = true;
    g.players[0].mana_pool.add(Color::Red, 4);
    let mut a = tap_for_mana(mask);
    if let GameAction::ActivateAbility { x_value, .. } = &mut a {
        *x_value = Some(4);
    }
    g.perform_action(a).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Cards(vec![giant]))).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, giant), (2, 2));
}

/// CR 723 — their Bolt, their Mountain, your target; a Mox isn't a land, and a land waits for their own turn.
#[test]
fn word_of_command_plays_their_card_for_them() {
    let mut g = pod(2);
    let bolt = hand(&mut g, 1, catalog::lightning_bolt());
    let jet = ready(&mut g, 1, catalog::mox_ruby());
    cast(&mut g, catalog::word_of_command(), &[Target::Player(1)]);
    assert!(in_hand(&g, 1, bolt) && !tapped(&g, jet), "only lands may pay");
    let mountain = ready(&mut g, 1, catalog::mountain());
    cast(&mut g, catalog::word_of_command(), &[Target::Player(1)]);
    assert!(in_graveyard(&g, 1, bolt) && tapped(&g, mountain) && !tapped(&g, jet));
    assert_eq!((g.players[0].life, g.players[1].life), (20, 17), "pointed at its own caster");
    assert_eq!(g.acting_seat_for(1), 1, "and it's over");

    let land = hand(&mut g, 1, catalog::forest());
    cast(&mut g, catalog::word_of_command(), &[Target::Player(1)]);
    assert!(in_hand(&g, 1, land), "not their turn");
    g.active_player_idx = 1;
    cast(&mut g, catalog::word_of_command(), &[Target::Player(1)]);
    assert!(on_board(&g, land));
}

/// CR 609.7 — a red spell still can't target what has protection from red, but its damage is colorless.
#[test]
fn ghostly_flame_burns_through_protection_from_red() {
    for (flame, dead) in [(false, false), (true, true)] {
        let mut g = pod(2);
        if flame {
            ready(&mut g, 0, catalog::ghostly_flame());
        }
        let knight = ready(&mut g, 1, catalog::silver_knight());
        let white = ready(&mut g, 1, catalog::grizzly_bears());
        assert!(!legal(&g, catalog::lightning_bolt(), &[perm(knight)]));
        cast(&mut g, catalog::pyroclasm(), &[]);
        assert_eq!((on_board(&g, knight), on_board(&g, white)), (!dead, false), "Ghostly Flame: {flame}");
    }
}

/// CR 106.6 — the Altar's mana pays for a flashback cast and for nothing cast from a hand.
#[test]
fn altar_of_the_lost_funds_flashback_alone() {
    let mut g = pod(2);
    let altar = ready(&mut g, 0, catalog::altar_of_the_lost());
    script(&mut g, [DecisionAnswer::Color(Color::Red), DecisionAnswer::Color(Color::Red)]);
    g.perform_action(tap_for_mana(altar)).unwrap();
    assert_eq!(g.players[0].mana_pool.restricted_total(), 2);
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    assert!(g.perform_action(spell(bolt, Some(Target::Player(1)))).is_err());
    g.players[0].mana_pool.add(Color::Red, 3);
    let dart = bury(&mut g, 0, catalog::firebolt());
    g.perform_action(GameAction::CastFlashback {
        card_id: dart,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(g.players[1].life, 18);
    assert_eq!(g.players[0].mana_pool.restricted_total(), 0);
}
