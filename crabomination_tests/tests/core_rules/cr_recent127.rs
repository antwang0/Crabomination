//! An off-battlefield damage source's identity (CR 113.7a, 608.2h): the
//! fifteenth `modern_decks` Commander run's paired-path probes — a left
//! ability source is not a spell, and keeps the colors it had.

use crabomination::card::{CardId, Keyword, StaticAbility, StaticEffect};
use crabomination::catalog;
use crabomination::game::types::{Target, TurnStep};
use crabomination::game::*;
use crabomination::mana::Color;

/// Seat 0 sacrifices a ready Mogg Fanatic at `target`; `pre` builds the board.
fn fanatic_at(pre: impl FnOnce(&mut GameState) -> Target) -> GameState {
    let mut g = two_player_game();
    let target = pre(&mut g);
    let fanatic = g.add_card_to_battlefield(0, catalog::mogg_fanatic());
    g.clear_sickness(fanatic);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: fanatic,
        ability_index: 0,
        target: Some(target),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("activate");
    drain_stack(&mut g);
    g
}

/// A 3/3 with protection from red for seat 1.
fn pro_red(g: &mut GameState) -> CardId {
    let mut def = catalog::hill_giant();
    def.keywords = vec![Keyword::Protection(Color::Red)];
    g.add_card_to_battlefield(1, def)
}

/// CR 113.7a with CR 614.1 — Sulfuric Vapors adds 1 to a red *spell*; a
/// sacrificed Mogg Fanatic's ability is not one (the thirteenth run's
/// left-source arm had made it one).
#[test]
fn cr_113_7a_a_left_sources_ability_is_not_a_red_spell() {
    let g = fanatic_at(|g| {
        g.add_card_to_battlefield(0, catalog::sulfuric_vapors());
        Target::Player(1)
    });
    assert_eq!(g.players[1].life, 19, "no Vapors bonus");
}

/// CR 113.7a — Disciples of the Inferno adds 2 for a *noncreature* source; a
/// sacrificed Mogg Fanatic was a creature.
#[test]
fn cr_113_7a_a_left_creature_source_is_still_a_creature() {
    let g = fanatic_at(|g| {
        let mut def = catalog::hill_giant();
        def.static_abilities = vec![StaticAbility {
            description: "noncreature sources you control deal +2",
            effect: StaticEffect::NoncreatureSourceDamageBonus { amount: 2 },
        }];
        g.add_card_to_battlefield(0, def);
        Target::Player(1)
    });
    assert_eq!(g.players[1].life, 19, "a creature source: no bonus");
}

/// CR 608.2h / 702.16e — the ability's source is the Fanatic as it last
/// existed: Darkest Hour made it black only, so protection from red does
/// not stop its damage (the graveyard card's printed red did).
#[test]
fn cr_608_2h_a_left_sources_lki_colors_meet_protection() {
    let mut giant = None;
    let g = fanatic_at(|g| {
        g.add_card_to_battlefield(0, catalog::darkest_hour());
        let id = pro_red(g);
        giant = Some(id);
        Target::Permanent(id)
    });
    assert_eq!(g.battlefield_find(giant.unwrap()).expect("alive").damage, 1, "a black source");
}

/// CR 702.114a with CR 702.16e — a devoid spell is colorless: Touch of the
/// Void's damage is not prevented by protection from red (the protection read
/// took the cost's pips, not the printed colors).
#[test]
fn cr_702_114a_a_devoid_spell_passes_protection_from_its_pips_color() {
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let giant = pro_red(&mut g);
    let touch = g.add_card_to_hand(0, catalog::touch_of_the_void());
    g.players[0].mana_pool.add(Color::Red, 3);
    g.perform_action(GameAction::CastSpell {
        card_id: touch,
        target: Some(Target::Permanent(giant)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("a colorless spell may target it");
    drain_stack(&mut g);
    assert!(g.battlefield_find(giant).is_none(), "3 damage killed the 3/3");
}

/// CR 113.7a with CR 704.5i — Pyromancer's Gauntlet adds 2 for a red
/// planeswalker its controller controls; a Chandra whose −3 took her last
/// loyalty is in the graveyard as the ability resolves, and still counts.
#[test]
fn cr_113_7a_a_walker_dead_to_its_own_cost_meets_pyromancers_gauntlet() {
    use crabomination::card::CounterType;
    let mut g = two_player_game();
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    g.add_card_to_battlefield(0, catalog::pyromancers_gauntlet());
    let chandra = g.add_card_to_battlefield(0, catalog::chandra_torch_of_defiance());
    let c = g.battlefield_find_mut(chandra).unwrap();
    c.counters.clear();
    c.counters.insert(CounterType::Loyalty, 3);
    let mut def = catalog::hill_giant();
    def.toughness = 7;
    let giant = g.add_card_to_battlefield(1, def);
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: chandra,
        ability_index: 2,
        target: Some(Target::Permanent(giant)),
        x_value: None,
    })
    .expect("-3");
    drain_stack(&mut g);
    assert!(g.battlefield_find(chandra).is_none(), "0 loyalty");
    assert_eq!(g.battlefield_find(giant).expect("alive").damage, 6, "4 + the Gauntlet's 2");
}

/// CR 608.2b with CR 702.16b / 113.7a — protection from black gained in
/// response makes Seal of Doom's target illegal: the Seal, sacrificed as the
/// cost, is still a black source (the recheck read no source and passed).
#[test]
fn cr_608_2b_protection_gained_in_response_stops_a_sacrificed_seal() {
    let mut g = two_player_game();
    let seal = g.add_card_to_battlefield(0, catalog::seal_of_doom());
    let bears = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: seal,
        ability_index: 0,
        target: Some(Target::Permanent(bears)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("activate");
    g.battlefield_find_mut(bears).unwrap().definition_make_mut().keywords.push(Keyword::Protection(Color::Black));
    drain_stack(&mut g);
    assert!(g.battlefield_find(bears).is_some(), "the ability fizzled");
}

/// CR 608.2b with CR 702.16b / 113.7a — True-Name Nemesis's protection from
/// the chosen player stops an ability of a source that player controlled as
/// it was sacrificed, even one they'd stolen (the graveyard card reads its
/// owner).
#[test]
fn cr_608_2b_protection_from_a_player_reads_a_left_sources_controller() {
    let mut g = two_player_game();
    let tnn = g.add_card_to_battlefield(0, catalog::true_name_nemesis());
    g.battlefield_find_mut(tnn).unwrap().chosen_player = None;
    let fanatic = g.add_card_to_battlefield(0, catalog::mogg_fanatic());
    g.battlefield_find_mut(fanatic).unwrap().controller = 1;
    g.clear_sickness(fanatic);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::ActivateAbility {
        card_id: fanatic,
        ability_index: 0,
        target: Some(Target::Permanent(tnn)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("activate");
    g.battlefield_find_mut(tnn).unwrap().chosen_player = Some(1);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(tnn).expect("alive").damage, 0, "fizzled");
}

/// CR 613.4c — Improvised Arsenal's "+1/+0 for each artifact you control" counts
/// per controller; the gather shares one count among copies with one
/// controller (pod seed 29990, 4 seats, game 99: ~300 copies at ~18 s a
/// decision), never across controllers.
#[test]
fn cr_613_4c_shared_arsenal_counts_stay_per_controller() {
    let mut g = two_player_game();
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let theirs = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    for (seat, host, n) in [(0, mine, 3), (1, theirs, 1)] {
        for _ in 0..n {
            let a = g.add_card_to_battlefield(seat, catalog::improvised_arsenal());
            g.battlefield_find_mut(a).unwrap().attached_to = Some(host);
        }
    }
    let power = |g: &GameState, id| g.computed_permanent(id).unwrap().power;
    assert_eq!(power(&g, mine), 2 + 3 * 3, "three Arsenals, three artifacts");
    assert_eq!(power(&g, theirs), 2 + 1, "one Arsenal, one artifact");
}
