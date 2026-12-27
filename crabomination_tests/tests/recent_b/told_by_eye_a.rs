//! Cards whose run in `meta_sweep told`, read beside the text, showed something else.

use crabomination::card::{CardDefinition, CardId, CounterType};
use crabomination::catalog;
use crabomination::game::{GameState, drain_stack};
use crabomination::game::types::{Target, TurnStep};

use super::judge_kit::*;

/// Domain counts the lands of the player whose upkeep it is.
#[test]
fn collapsing_borders() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::collapsing_borders());
    for d in [catalog::forest, catalog::island, catalog::swamp, catalog::mountain, catalog::plains] {
        ready(&mut g, 1, d());
    }
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert_eq!(g.players[1].life, 22);
}

/// CR 602.2b: an ability without the word "target" has none, whatever the seat sent along.
#[test]
fn cr_602_2b_an_untargeted_ability_takes_no_target() {
    let mut g = pod(2);
    let (drake, ghost) = (ready(&mut g, 0, catalog::shivan_dragon()), ready(&mut g, 1, catalog::skulking_ghost()));
    assert!(activate(&mut g, drake, 0, &[perm(ghost)]));
    assert!(on_board(&g, ghost), "nothing aimed at it");
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(activate_by(&mut g, 0, drake, 0, &[perm(bear)]));
    destroy(&mut g, bear);
    assert_eq!(pt(&g, drake).0, 7, "nothing to fizzle over");
}

/// A headless seat's gift goes where it does something, and so does its harm.
#[test]
fn an_aim_that_would_do_nothing_ranks_last() {
    let mut g = pod(2);
    let (angel, bear) = (ready(&mut g, 0, catalog::serra_angel()), ready(&mut g, 0, catalog::grizzly_bears()));
    enters(&mut g, 0, catalog::gale_swooper());
    assert!(flying(&g, bear), "the Angel flies already");
    let (fists, wurm) = (ready(&mut g, 1, catalog::darksteel_colossus()), ready(&mut g, 1, catalog::craw_wurm()));
    enters(&mut g, 0, catalog::ravenous_chupacabra());
    assert!(!on_board(&g, wurm) && on_board(&g, fists) && on_board(&g, angel));
}

/// Three seats: the next opponent's creature before an indestructible one.
#[test]
fn a_kill_goes_past_the_indestructible_to_another_opponent() {
    let mut g = pod(3);
    let (rock, bear) = (ready(&mut g, 1, catalog::darksteel_colossus()), ready(&mut g, 2, catalog::grizzly_bears()));
    g.players[1].life = 5;
    enters(&mut g, 0, catalog::ravenous_chupacabra());
    assert!(!on_board(&g, bear) && on_board(&g, rock));
}

/// Where a headless seat would aim `def`'s spell, ability or trigger.
fn aims_at(g: &GameState, def: &CardDefinition) -> CardId {
    let eff = std::iter::once(&def.effect)
        .chain(def.activated_abilities.iter().map(|a| &a.effect))
        .chain(def.triggered_abilities.iter().map(|t| &t.effect))
        .find(|e| e.requires_target());
    // A spell whose modes are chosen as it is cast declares its targets then.
    match eff.map_or_else(|| g.auto_targets_for_effect_all_slots(&def.effect, 0, None).0, |e| g.auto_target_for_effect(e, 0)) {
        Some(Target::Permanent(id)) => id,
        t => panic!("{}: {t:?}", def.name),
    }
}

/// Counters, shields and "whenever it hits" are for a creature of one's own.
#[test]
fn counters_and_shields_go_to_your_own() {
    let mut g = pod(2);
    let (mine, theirs) = (ready(&mut g, 0, catalog::ornithopter()), ready(&mut g, 1, catalog::darksteel_colossus()));
    for id in [mine, theirs] {
        plus(&mut g, id, 1);
    }
    for def in [
        catalog::arcbound_worker,
        catalog::arcbound_ravager,
        catalog::arcbound_crusher,
        catalog::simic_fluxmage,
        catalog::afiya_grove,
        catalog::explorers_cache,
        catalog::diamond_city,
        catalog::steel_dromedary,
        catalog::scrounging_bandar,
        catalog::tester_of_the_tangential,
        catalog::the_ozolith,
        catalog::vorel_of_the_hull_clade,
        catalog::gilder_bairn,
        catalog::animation_module,
        catalog::aragorn_company_leader,
        catalog::biomancers_familiar,
        catalog::charm_peddler,
        catalog::oracles_attendants,
        catalog::spiritualize,
        catalog::ride_the_avalanche,
        catalog::cass_hand_of_vengeance,
        catalog::verdant_confluence,
        catalog::rootcast_apprenticeship,
        catalog::inscription_of_abundance,
        catalog::daring_fiendbonder,
        catalog::that_which_was_taken,
        catalog::life_matrix,
        catalog::norns_dominion,
    ] {
        let def = def();
        assert_eq!(aims_at(&g, &def), mine, "{}", def.name);
    }
}

/// "Exile it if ..." is for one it exiles, "remove a -1/-1 counter" for one that has any.
#[test]
fn a_conditional_aim_meets_its_condition() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::craw_wurm());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert_eq!(aims_at(&g, &catalog::anoint_with_affliction()), bear);
    ready(&mut g, 0, catalog::craw_wurm());
    let hurt = ready(&mut g, 0, catalog::grizzly_bears());
    put(&mut g, hurt, CounterType::MinusOneMinusOne, 1);
    assert_eq!(aims_at(&g, &catalog::chainbreaker()), hurt);
}

/// What hurts a player is for an opponent, however the card gets there.
#[test]
fn harm_to_a_player_goes_across_the_table() {
    let g = pod(3);
    for def in [
        catalog::disintegrate,
        catalog::lava_burst,
        catalog::explosive_revelation,
        catalog::erratic_explosion,
        catalog::angraths_rampage,
        catalog::cut_your_losses,
        catalog::traumatize,
        catalog::coerced_confession,
        catalog::bamboozle,
        catalog::ignite_memories,
        catalog::sirocco,
        catalog::psychic_transfer,
        catalog::juxtapose,
        catalog::singularity_rupture,
        catalog::kaboom,
        catalog::harms_way,
        catalog::shining_shoal,
        catalog::divine_deflection,
        catalog::roar_of_the_crowd,
        catalog::misstep,
        catalog::mana_vapors,
        catalog::taunt,
        catalog::fireball,
        catalog::book_burning,
        catalog::lands_edge,
        catalog::vexing_arcanix,
        catalog::incinerator_of_the_guilty,
        catalog::reno_and_rude,
        catalog::ember_gale,
        catalog::goblin_bangchuckers,
    ] {
        let def = def();
        let eff = std::iter::once(&def.effect)
            .chain(def.activated_abilities.iter().map(|a| &a.effect))
            .chain(def.triggered_abilities.iter().map(|t| &t.effect))
            .find(|e| e.requires_target())
            .unwrap_or(&def.effect);
        let (first, rest) = g.auto_targets_for_effect_all_slots(eff, 0, None);
        assert!(first.is_some() && first != Some(Target::Player(0)), "{}: {first:?}", def.name);
        assert!(!rest.contains(&Target::Player(0)), "{}: {rest:?}", def.name);
    }
}

/// "Life total becomes 20" is a gift at less.
#[test]
fn blessed_wind_blows_the_right_way() {
    let mut g = pod(2);
    g.players[0].life = 5;
    let (first, _) = g.auto_targets_for_effect_all_slots(&catalog::blessed_wind().effect, 0, None);
    assert_eq!(first, Some(Target::Player(0)));
    g.players[0].life = 30;
    let (first, _) = g.auto_targets_for_effect_all_slots(&catalog::blessed_wind().effect, 0, None);
    assert_eq!(first, Some(Target::Player(1)));
}

/// With somebody ahead, the exchange is yours; with nobody, it is theirs.
#[test]
fn an_exchange_of_life_totals_is_with_whoever_has_the_most() {
    let mut g = pod(3);
    let swap = catalog::profane_transfusion().effect;
    (g.players[0].life, g.players[1].life, g.players[2].life) = (10, 12, 30);
    let (first, rest) = g.auto_targets_for_effect_all_slots(&swap, 0, None);
    assert_eq!((first, rest), (Some(Target::Player(0)), vec![Target::Player(2)]));
    g.players[0].life = 40;
    let (first, rest) = g.auto_targets_for_effect_all_slots(&swap, 0, None);
    assert_eq!((first, rest), (Some(Target::Player(1)), vec![Target::Player(2)]));
}

/// "Creatures your opponents control get -1/-0": its filter asked twice, and matched nobody.
#[test]
fn haunter_of_nightveil() {
    let mut g = pod(3);
    let [mine, a, b] = [0, 1, 2].map(|s| ready(&mut g, s, catalog::grizzly_bears()));
    ready(&mut g, 0, catalog::haunter_of_nightveil());
    assert_eq!([mine, a, b].map(|id| pt(&g, id)), [(2, 2), (1, 2), (1, 2)]);
}

/// Seat 1 casts an Aura in its own turn; it is seat 0's again after.
fn cursed(g: &mut GameState, aura: CardDefinition, host: CardId) {
    g.active_player_idx = 1;
    cast_by(g, 1, aura, &[perm(host)]);
    g.active_player_idx = 0;
}

/// Of several to sacrifice: the one borrowed for the turn, then the one under an opponent's Aura.
#[test]
fn a_seat_gives_up_what_it_is_losing_anyway() {
    let mut g = pod(2);
    let (elf, wurm) = (ready(&mut g, 0, catalog::llanowar_elves()), ready(&mut g, 0, catalog::craw_wurm()));
    cursed(&mut g, catalog::pacifism(), wurm);
    let angel = ready(&mut g, 1, catalog::serra_angel());
    cast(&mut g, catalog::act_of_treason(), &[perm(angel)]);
    cast_by(&mut g, 1, catalog::diabolic_edict(), &[Target::Player(0)]);
    assert!(!on_board(&g, angel) && on_board(&g, wurm) && on_board(&g, elf));
    cast_by(&mut g, 1, catalog::diabolic_edict(), &[Target::Player(0)]);
    assert!(!on_board(&g, wurm) && on_board(&g, elf));
}

/// The cursed creature itself goes to Inevitable End.
#[test]
fn inevitable_end_takes_its_host() {
    let mut g = pod(2);
    let (bear, angel) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::serra_angel()));
    cursed(&mut g, catalog::inevitable_end(), bear);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(!on_board(&g, bear) && on_board(&g, angel));
}

/// The permanent returned is the least of them, not the best.
#[test]
fn skyline_savior_returns_the_least() {
    let mut g = pod(2);
    let (angel, land) = (ready(&mut g, 0, catalog::serra_angel()), ready(&mut g, 0, catalog::forest()));
    enters(&mut g, 0, catalog::skyline_savior());
    assert!(on_board(&g, angel) && in_hand(&g, 0, land));
}

/// Mindreaver's heroic names its player: nothing else on the trigger did, and
/// a slot nobody declares is a slot nobody is asked for (CR 603.3d).
#[test]
fn mindreaver_heroic_exiles_a_players_top_three() {
    let mut g = pod(2);
    let reaver = ready(&mut g, 0, catalog::mindreaver());
    let before = g.players[1].library.len();
    cast(&mut g, catalog::giant_growth(), &[perm(reaver)]);
    assert_eq!(g.players[1].library.len() + 3, before);
}

/// Takklemaggot with nothing left to enchant: no Aura now, and it bites whoever lost its host, on their upkeep.
#[test]
fn takklemaggot_with_no_host_left() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let maggot = cast(&mut g, catalog::takklemaggot(), &[perm(bear)]);
    cast(&mut g, catalog::murder(), &[perm(bear)]);
    let c = g.battlefield_find(maggot).expect("back, on nothing");
    assert!(c.controller == 0 && c.attached_to.is_none() && c.definition.subtypes.enchantment_subtypes.is_empty());
    let life = [0, 1].map(|s| g.players[s].life);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!([0, 1].map(|s| g.players[s].life), [life[0], life[1] - 1]);
    // Off the battlefield it is the Aura it was printed as.
    destroy(&mut g, maggot);
    let card = g.players[0].graveyard.iter().find(|c| c.id == maggot).unwrap();
    assert_eq!((card.definition.triggered_abilities.len(), card.definition.subtypes.enchantment_subtypes.len()), (2, 1));
}

/// CR 113.6 — a spell's own static works from the stack: a creature ducks a point of the Torrent, and of nothing else.
#[test]
fn torrent_of_lava_may_be_ducked() {
    let mut g = pod(2);
    let [ducks, stands] = [0, 1].map(|_| ready(&mut g, 1, catalog::grizzly_bears()));
    assert!(!activate_by(&mut g, 1, ducks, 0, &[]), "no Torrent, no ability");
    announce_x(&mut g, 0, catalog::torrent_of_lava(), &[], Some(2));
    assert!(activate_by(&mut g, 1, ducks, 0, &[]));
    drain_stack(&mut g);
    assert!(on_board(&g, ducks) && !on_board(&g, stands));
    assert_eq!(g.battlefield_find(ducks).unwrap().damage, 1);
}

/// "This ability triggers only once each turn", granted by an Aura.
#[test]
fn well_rested_rests_once_a_turn() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::well_rested(), &[perm(bear)]);
    for _ in 0..2 {
        g.battlefield_find_mut(bear).unwrap().tapped = true;
        cast(&mut g, catalog::vitalize(), &[]);
    }
    assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne), 2);
}

/// "That player may pay {R}{R} or 2 life": the second question, asked after the
/// first is declined, is still theirs, and so is the Djinn (CR 608.2d).
#[test]
fn emberwilde_djinn_asks_the_same_player_twice() {
    use crabomination::decision::DecisionAnswer::Bool;
    let mut g = pod(2);
    let djinn = ready(&mut g, 0, catalog::emberwilde_djinn());
    for _ in 0..2 {
        ready(&mut g, 1, catalog::mountain());
    }
    let life = [0, 1].map(|s| g.players[s].life);
    until(&mut g, 0, TurnStep::End);
    answering(&mut g, 1, &[Bool(false), Bool(true)], |g| {
        while g.step != TurnStep::Upkeep {
            g.perform_action(crabomination::game::types::GameAction::PassPriority).unwrap();
        }
    });
    assert_eq!(g.battlefield_find(djinn).unwrap().controller, 1);
    assert_eq!([0, 1].map(|s| g.players[s].life), [life[0], life[1] - 2]);
}

/// "Each of your teammates": all of them, and none for you.
#[test]
fn imperial_mask_reaches_every_teammate() {
    let mut g = pod(4);
    g.assign_teams(vec![vec![0, 1, 2], vec![3]]).unwrap();
    enters(&mut g, 0, catalog::imperial_mask());
    let masks = |s: usize| g.battlefield.iter().filter(|c| c.controller == s && c.definition.name == "Imperial Mask").count();
    assert_eq!([0, 1, 2, 3].map(masks), [1, 1, 1, 0]);
}
