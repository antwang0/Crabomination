//! The two-hundred-twelfth Commander run's corrected cards: triggers the
//! census (`scripts/inert_census.rs`, `TRIG=1`) never saw fire, and OPEN rows.

use crabomination::card::{CardDefinition, CounterType, Keyword};
use crabomination::catalog;
use crabomination::game::drain_stack;
use crabomination::server::bot::Bot;
use crabomination::game::types::{GameAction, Target, TurnStep};

use super::cmdr_kit::*;

/// "Whenever a source you control deals damage to you": a spell is such a
/// source, though it is in the graveyard before the trigger looks at it.
#[test]
fn your_own_spell_is_a_source_you_control() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::stick_fearless_mentor());
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(g.exile.len(), 1, "Stick's impulse");

    let mut g = pod(3);
    ready(&mut g, 0, catalog::daredevil_fearless_fighter());
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(life(&g, 0), 17);
    assert_eq!(life(&g, 1) + life(&g, 2), 37, "that much to an opponent");
}

/// Farsight Mask asked for damage to you whose victim was an opponent.
#[test]
fn farsight_mask_draws_off_an_opponents_damage_while_untapped() {
    for (tapped, drawn) in [(false, 1), (true, 0)] {
        let mut g = pod(3);
        let mask = ready(&mut g, 0, catalog::farsight_mask());
        g.battlefield_find_mut(mask).unwrap().tapped = tapped;
        script(&mut g, [yes()]);
        let bolt = hand(&mut g, 1, catalog::lightning_bolt());
        flood(&mut g, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell {
            card_id: bolt, target: Some(Target::Player(0)), additional_targets: vec![], mode: None, x_value: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!((life(&g, 0), cards(&g, 0)), (17, drawn), "tapped: {tapped}");
    }
}

/// "This artifact or another nontoken artifact you control … put into exile
/// from the battlefield": the Refinery's own exile counts.
#[test]
fn slagstone_refinery_sees_its_own_exile() {
    let mut g = pod(2);
    let refinery = ready(&mut g, 0, catalog::slagstone_refinery());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    cast(&mut g, catalog::anguished_unmaking(), &[perm(ring)]);
    assert_eq!(tokens(&g, 0).len(), 1, "another artifact");
    cast(&mut g, catalog::anguished_unmaking(), &[perm(refinery)]);
    assert_eq!(tokens(&g, 0).len(), 2, "this artifact");
}

/// CR 702.43a — modular is "when this permanent is put into a graveyard from
/// the battlefield": Power Depot is a land, not a creature that dies.
#[test]
fn cr_702_43a_power_depots_modular_needs_no_creature() {
    let mut g = pod(2);
    let depot = ready(&mut g, 0, catalog::power_depot());
    g.battlefield_find_mut(depot).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    let thopter = ready(&mut g, 0, catalog::ornithopter());
    script(&mut g, [yes()]);
    destroy(&mut g, depot);
    assert_eq!(count(&g, thopter, CounterType::PlusOnePlusOne), 1);
}

/// CR 608.2b / 800.4a — "deals combat damage to a player" targets nobody: the
/// blow that puts the player out of the game still draws, connives and pays.
#[test]
fn cr_608_2b_a_killing_blow_still_triggers_the_dealer() {
    type Check = fn(&crabomination::game::GameState) -> bool;
    let rows: [(fn() -> CardDefinition, Check); 5] = [
        (catalog::toski_bearer_of_secrets, |g| cards(g, 0) == 1),
        (catalog::coastal_piracy, |g| cards(g, 0) == 1),
        (catalog::archivist_of_gondor, |g| g.monarch == Some(0)),
        (catalog::kediss_emberclaw_familiar, |g| life(g, 2) == 17),
        (catalog::strixhaven_stadium, |g| {
            g.battlefield.iter().any(|c| c.definition.name == "Strixhaven Stadium" && c.counter_count(CounterType::Point) == 1)
        }),
    ];
    for (def, did) in rows {
        let name = def().name;
        let mut g = pod(3);
        // Summoning sick: Toski would have to attack.
        g.add_card_to_battlefield(0, def());
        let giant = ready(&mut g, 0, catalog::hill_giant());
        g.players[0].commanders.push(giant);
        g.players[1].life = 3;
        script(&mut g, [yes()]);
        assert!(attack(&mut g, giant, 1));
        while g.step != TurnStep::PostCombatMain {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert!(!g.players[1].is_alive(), "{name}");
        assert!(did(&g), "{name}");
    }
}

/// CR 706.6 / 603.2 — "your third die each turn": three dice in one roll are
/// one third die, and a roll of three after two others still holds it once.
#[test]
fn cr_706_a_roll_of_several_dice_has_one_third_die() {
    for (before, total) in [(0u32, 1u32), (2, 1), (3, 0)] {
        let mut g = pod(2);
        let veg = ready(&mut g, 0, catalog::resolute_veggiesaur());
        g.players[0].dice_rolled_this_turn = before;
        let roll = CardDefinition {
            name: "Three Dice",
            card_types: vec![crabomination::card::CardType::Sorcery],
            effect: crabomination::effect::Effect::RollDie {
                sides: 6,
                count: crabomination::effect::Value::Const(3),
                modifier: crabomination::effect::Value::ZERO,
                reroll_at_most: 0,
                ignore_lowest: 0,
                results: vec![],
                on_doubles: None,
            },
            ..Default::default()
        };
        cast(&mut g, roll, &[]);
        assert_eq!(count(&g, veg, CounterType::PlusOnePlusOne), total, "{before} dice before");
        assert_eq!(g.players[0].dice_rolled_this_turn, before + 3);
    }
}

/// CR 706.8a — dice whose results are stored are rolled: Brazen Dwarf hears
/// Centaur of Attention.
#[test]
fn cr_706_8a_stored_dice_are_a_roll() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::brazen_dwarf());
    cast(&mut g, catalog::centaur_of_attention(), &[]);
    assert_eq!(life(&g, 1), 19);
}

/// Winter's Chill: {1} buys no combat damage *this combat* — the next one of
/// the turn deals it.
#[test]
fn cr_511_3_winters_chill_shields_one_combat() {
    use crabomination::effect::{Effect, Selector};
    let mut g = pod(2);
    let giant = ready(&mut g, 0, catalog::hill_giant());
    let shield = Effect::PreventAllCombatDamageInvolving { target: Selector::This, this_combat: true };
    assert!(attack(&mut g, giant, 1));
    let ctx = crabomination::game::effects::EffectContext::for_ability(giant, 0, None);
    g.resolve_effect(&shield, &ctx).unwrap();
    combat(&mut g);
    assert_eq!(life(&g, 1), 20, "shielded");
    g.battlefield_find_mut(giant).unwrap().tapped = false;
    assert!(attack(&mut g, giant, 1));
    combat(&mut g);
    assert_eq!(life(&g, 1), 17, "a new combat");
}

/// CR 601.2c / 603.3d — "for each opponent, … target creature that player
/// controls": a person names every opponent's, not only the first.
#[test]
fn cr_603_3d_a_person_names_each_opponents_target() {
    use crabomination::decision::{Decision, DecisionAnswer};
    let mut g = pod(3);
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    let board: Vec<_> = [1, 2]
        .map(|s| [ready(&mut g, s, catalog::grizzly_bears()), ready(&mut g, s, catalog::craw_wurm())])
        .into_iter()
        .collect();
    let gorespawn = hand(&mut g, 0, catalog::frenzied_gorespawn());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: gorespawn, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    // The Bears of both, where the engine leads with the Wurms.
    for bears in [board[0][0], board[1][0]] {
        while g.pending_decision.is_none() {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        let d = g.pending_decision.as_ref().unwrap().decision.clone();
        let Decision::ChooseTarget { legal, optional, .. } = d else { panic!("{d:?}") };
        assert!(legal.contains(&perm(bears)), "{legal:?}");
        assert!(!optional, "each opponent's is mandatory");
        g.submit_decision(DecisionAnswer::Target(perm(bears))).unwrap();
    }
    while !g.stack.is_empty() && g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    for [bears, wurm] in board {
        let goaded = |id| g.is_goaded(g.battlefield_find(id).unwrap());
        assert!(goaded(bears) && !goaded(wurm));
    }
}

/// The same for the dealer's own trigger, "that player" first in its text:
/// Dimir Cutpurse's discard finds nobody, its draw is still yours. CR 508.1k —
/// Drana's fellow attackers are attacking though the player they attacked left.
#[test]
fn cr_508_1k_attackers_outlast_the_player_they_attacked() {
    let mut g = pod(3);
    let cutpurse = ready(&mut g, 0, catalog::dimir_cutpurse());
    g.players[1].life = 2;
    assert!(attack(&mut g, cutpurse, 1));
    combat(&mut g);
    assert_eq!((g.players[1].is_alive(), cards(&g, 0)), (false, 1));

    let mut g = pod(3);
    let drana = ready(&mut g, 0, catalog::drana_liberator_of_malakir());
    let giant = ready(&mut g, 0, catalog::hill_giant());
    g.players[1].life = 2;
    assert!(attack_all(&mut g, &[(drana, 1), (giant, 1)]));
    combat(&mut g);
    assert!(!g.players[1].is_alive());
    for id in [drana, giant] {
        assert_eq!(count(&g, id, CounterType::PlusOnePlusOne), 1);
    }
    assert_eq!(life(&g, 2), 20);
}

/// A pod's bot clears the attacked player's blockers, not a third player's:
/// Goblin Heelcutter's "can't block", Alaborn Cavalier's tap.
#[test]
fn an_attack_trigger_clears_the_attacked_players_blocker() {
    use crabomination::card::Keyword;
    for seat in [1, 2] {
        let mut g = pod(3);
        let bodies: Vec<_> = [0, 1, 2].map(|s| ready(&mut g, s, catalog::craw_wurm())).into_iter().collect();
        // Bigger, and tapped: no blocker.
        let idle = ready(&mut g, seat, catalog::colossal_dreadmaw());
        g.battlefield_find_mut(idle).unwrap().tapped = true;
        let heelcutter = ready(&mut g, 0, catalog::goblin_heelcutter());
        let cavalier = ready(&mut g, 0, catalog::alaborn_cavalier());
        script(&mut g, [yes()]);
        assert!(attack_all(&mut g, &[(heelcutter, seat), (cavalier, seat)]));
        assert!(tapped(&g, bodies[seat]) && has(&g, bodies[seat], Keyword::CantBlock), "seat {seat}");
        assert!(!tapped(&g, bodies[3 - seat]) && !has(&g, bodies[3 - seat], Keyword::CantBlock));
    }
}

/// CR 603.2c — "deals noncombat damage to an opponent", "an opponent mills one
/// or more cards": once for each opponent a single effect reaches.
#[test]
fn cr_603_2c_each_opponent_reached_at_once_is_a_trigger() {
    use crabomination::card::CardType;
    use crabomination::effect::{Effect, PlayerRef, Selector, Value};
    let sorcery = |effect| CardDefinition { name: "To Each", card_types: vec![CardType::Sorcery], effect, ..Default::default() };
    let each = || Selector::Player(PlayerRef::EachOpponent);
    let ping = || sorcery(Effect::DealDamage { to: each(), amount: Value::Const(2) });
    let mill = || sorcery(Effect::Mill { who: each(), amount: Value::Const(2) });

    let mut g = pod(4);
    ready(&mut g, 0, catalog::niv_mizzet_visionary());
    cast(&mut g, ping(), &[]);
    assert_eq!(cards(&g, 0), 6, "two cards for each of three");

    let mut g = pod(4);
    let girl = ready(&mut g, 0, catalog::massacre_girl_most_wanted());
    cast(&mut g, ping(), &[]);
    assert_eq!(count(&g, girl, CounterType::PlusOnePlusOne), 3);

    let mut g = pod(4);
    let lo = ready(&mut g, 0, catalog::lo_and_li_royal_advisors());
    cast(&mut g, mill(), &[]);
    assert_eq!(count(&g, lo, CounterType::PlusOnePlusOne), 3, "not one a card, nor one in all");

    let mut g = pod(4);
    ready(&mut g, 0, catalog::zellix_sanity_flayer());
    for seat in [1, 2] {
        g.players[seat].library.clear();
        for _ in 0..2 {
            g.add_card_to_library(seat, catalog::grizzly_bears());
        }
    }
    cast(&mut g, mill(), &[]);
    assert_eq!(tokens(&g, 0).len(), 2, "the two who milled a creature card");
}

/// A pod's bot spreads two triggers of its own over two targets: the second
/// used to follow the first onto a permanent (or a card) that was leaving.
#[test]
fn two_triggers_at_once_take_two_targets() {
    let mut g = pod(3);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::hammerhead_tyrant());
    }
    for seat in [1, 2] {
        ready(&mut g, seat, catalog::craw_wurm());
    }
    // A 6-drop: each Tyrant may take a Wurm.
    script(&mut g, [yes(), yes()]);
    cast(&mut g, catalog::craw_wurm(), &[]);
    assert_eq!(cards(&g, 1) + cards(&g, 2), 2, "both Wurms home");

    let mut g = pod(3);
    for _ in 0..2 {
        let mut extus = catalog::extus_oriq_overlord();
        extus.supertypes.clear();
        ready(&mut g, 0, extus);
        bury(&mut g, 0, catalog::grizzly_bears());
    }
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(cards(&g, 0), 2, "both Bears back");
}

/// "Discard any number of cards, then draw that many": a pod bot parts with the
/// lands it no longer needs, and only those.
#[test]
fn a_pod_bot_discards_its_spare_lands_to_a_rummage() {
    for (out, held, gone) in [(8, 3, 2), (3, 3, 0)] {
        let mut g = edh(3);
        for _ in 0..out {
            ready(&mut g, 0, catalog::mountain());
        }
        for _ in 0..held {
            hand(&mut g, 0, catalog::mountain());
        }
        hand(&mut g, 0, catalog::grizzly_bears());
        for _ in 0..5 {
            on_top(&mut g, 0, catalog::craw_wurm());
        }
        cast(&mut g, catalog::cavalier_of_flame(), &[]);
        assert_eq!((g.players[0].graveyard.len(), cards(&g, 0)), (gone, held + 1), "{out} lands out");
    }
}

/// CR 509.1c — two creatures that must block, one attacker with menace: neither
/// can block it alone, so the only legal declaration is both. The bot kept them home.
#[test]
fn a_bot_gangs_its_obliged_blockers_on_a_menace_attacker() {
    for obliged in [1, 2] {
        let mut g = pod(3);
        let mut brute = catalog::craw_wurm();
        brute.keywords.push(Keyword::Menace);
        let brute = ready(&mut g, 0, brute);
        for n in 0..2 {
            let mut bear = catalog::grizzly_bears();
            if n < obliged {
                bear.keywords.push(Keyword::MustBlock);
            }
            ready(&mut g, 1, bear);
        }
        assert!(attack(&mut g, brute, 1));
        g.step = TurnStep::DeclareBlockers;
        g.priority.player_with_priority = 1;
        let blocks = crabomination::server::bot::pick_blocks_for_test(&g, 1);
        assert_eq!(blocks.len(), 2, "{obliged} obliged");
        assert!(g.clone().perform_action(GameAction::DeclareBlockers(vec![])).is_err());
        g.perform_action(GameAction::DeclareBlockers(blocks)).unwrap();
    }
}

/// CR 509.1c — the seat choosing every block (Invasion Plans) owes what the
/// defenders do: the bot sent a must-block body at the wrong attacker.
#[test]
fn a_bot_choosing_blocks_meets_must_be_blocked() {
    let mut g = edh(3);
    ready(&mut g, 0, catalog::invasion_plans());
    let hunted = {
        let mut def = catalog::savannah_lions();
        def.keywords.push(Keyword::MustBeBlocked);
        ready(&mut g, 0, def)
    };
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    assert!(attack_all(&mut g, &[(hunted, 1), (wurm, 1)]));
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 0;
    let act = crabomination::server::bot::HeuristicBot::new().next_action(&g, 0).expect("a declaration");
    assert!(matches!(&act, GameAction::DeclareBlockers(b) if b[..] == [(bear, hunted)]), "{act:?}");
    g.perform_action(act).unwrap();
}

/// Charismatic Conqueror, 2023-11-10 ruling: a permanent already tapped as the
/// ability resolves can't be tapped, so the second of two makes its Vampire.
#[test]
fn a_second_charismatic_conqueror_makes_the_vampire() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::charismatic_conqueror());
    ready(&mut g, 0, catalog::charismatic_conqueror());
    script(&mut g, [yes(), yes()]);
    let bear = enters(&mut g, 1, catalog::grizzly_bears());
    assert!(tapped(&g, bear));
    assert_eq!(tokens(&g, 0).len(), 1);
}
