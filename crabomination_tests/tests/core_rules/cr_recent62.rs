//! CR conformance for this run's engine work:
//! - CR 728 — restarting the game (Karn Liberated's −14).
//! - CR 806 — the Free-for-All variant's default options.
//! - CR 614 / 616 — the new damage-threshold replacements and their
//!   interaction with the doubling/halving chain.
//! - CR 601.2f — a coloured cost *increase* (the Invasion Leech cycle).
//! - CR 702.88a — rebound's upkeep trigger is an optional cast (Commander games).
//! - CR 704.5j — the headless legend keep counts cards exiled "until it leaves".

use crabomination::catalog;
use crabomination::game::effects::EntityRef;
use crabomination::game::types::GameAction;
use crabomination::game::*;
use crabomination::game::{AttackOption, multi_player_game};

fn main_phase(seats: usize) -> GameState {
    let mut g = multi_player_game(seats);
    g.active_player_idx = 0;
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g
}

// ── CR 728 — Restarting the Game ────────────────────────────────────────────

/// CR 728.1/728.2 — a restart ends the game with no winner and rebuilds every
/// player's library from all the cards that were in the game.
#[test]
fn cr_728_1_restart_returns_every_card_to_its_owners_library() {
    let mut g = main_phase(2);
    for _ in 0..10 {
        g.add_card_to_library(0, catalog::grizzly_bears());
        g.add_card_to_library(1, catalog::grizzly_bears());
    }
    g.add_card_to_battlefield(0, catalog::mountain());
    g.add_card_to_hand(1, catalog::opt());
    g.players[0].graveyard.push(crabomination::card::CardInstance::new(
        crabomination::card::CardId(9001),
        catalog::forest(),
        0,
    ));
    let owned_before: Vec<usize> = (0..2)
        .map(|p| {
            g.players[p].library.len()
                + g.players[p].hand.len()
                + g.players[p].graveyard.len()
                + g.battlefield.iter().filter(|c| c.owner == p).count()
        })
        .collect();
    g.players[0].life = 3;

    let mut events = Vec::new();
    g.restart_game(1, Vec::new(), &mut events);

    assert!(g.game_over.is_none(), "the restarted game is live, not over");
    assert_eq!(g.active_player_idx, 1, "CR 728.1a — the restarter goes first");
    assert!(g.battlefield.is_empty(), "no permanents carry over");
    for (p, before) in owned_before.iter().enumerate() {
        assert_eq!(g.players[p].hand.len(), 7, "CR 103.4 — a fresh opening hand");
        assert_eq!(
            g.players[p].library.len() + g.players[p].hand.len(),
            *before,
            "every owned card is back in the deck"
        );
        assert_eq!(g.players[p].life, g.players[p].starting_life);
    }
    assert!(events.iter().any(|e| matches!(e, GameEvent::GameRestarted { starter: 1 })));
}

/// CR 728.2 / 111.7 — a restart gathers cards: a token on the battlefield is
/// no card and does not join its owner's new library. Pod seed 29443 game 259:
/// a Go-Shintai Shrine token came back as a nontoken library card.
#[test]
fn cr_728_2_a_restart_leaves_tokens_behind() {
    let mut g = main_phase(2);
    for _ in 0..10 {
        g.add_card_to_library(0, catalog::grizzly_bears());
        g.add_card_to_library(1, catalog::grizzly_bears());
    }
    g.add_card_to_battlefield(0, catalog::mountain());
    let token = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield.iter_mut().find(|c| c.id == token).unwrap().is_token = true;
    let mut events = Vec::new();
    g.restart_game(0, Vec::new(), &mut events);
    let cards = g.players[0].library.len() + g.players[0].hand.len();
    assert_eq!(cards, 11, "ten Bears and the Mountain; no token");
    assert!(g.players[0].library.iter().chain(g.players[0].hand.iter()).all(|c| !c.is_token));
}

/// CR 728.2 / 400.7 — every card starts the new game as printed: a Clone, a manifested card and a transformed one are themselves
/// again, a mutated pile is its cards, and a spell's copy is no card.
#[test]
fn cr_728_2_a_restart_deals_printed_cards() {
    use crabomination::effect::{Duration, Effect, Selector};
    use crabomination::game::effects::EffectContext;
    use crabomination::game::types::Target;
    let mut g = main_phase(2);
    g.add_card_to_library(1, catalog::forest());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    let copy = Effect::BecomeCopyOfFor {
        what: Selector::This,
        source: Selector::ExactObjects(vec![angel]),
        duration: Duration::Permanent,
        non_legendary: false,
    };
    g.resolve_effect(&copy, &EffectContext::for_ability(bear, 0, None)).unwrap();
    let hidden = g.add_card_to_battlefield(0, catalog::craw_wurm());
    g.battlefield_find_mut(hidden).unwrap().turn_face_down();
    let delver = g.add_card_to_battlefield(0, catalog::delver_of_secrets());
    let flip = Effect::Transform { what: Selector::This };
    g.resolve_effect(&flip, &EffectContext::for_ability(delver, 0, None)).unwrap();
    assert_eq!(g.battlefield_find(delver).unwrap().definition.name, "Insectile Aberration");
    let host = g.add_card_to_battlefield(0, catalog::llanowar_elves());
    let mut under = g.battlefield_find(host).unwrap().clone();
    under.set_definition(catalog::hill_giant().into());
    under.id = g.next_id();
    let top = g.battlefield_find(host).unwrap().clone();
    g.battlefield_find_mut(host).unwrap().mutate_stack = vec![top, under];
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    let cast = GameAction::CastSpell { card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    let twice = Effect::CopySpell { what: Selector::Target(0), count: crabomination::effect::Value::ONE };
    g.resolve_effect(&twice, &EffectContext::for_spell(0, Some(Target::Permanent(bolt)), 0, 0)).unwrap();
    assert_eq!(g.stack.len(), 2);
    g.restart_game(1, Vec::new(), &mut Vec::new());
    let mut names: Vec<_> = g.players[0].library.iter().chain(g.players[0].hand.iter()).map(|c| c.definition.name).collect();
    names.sort();
    assert_eq!(names, ["Craw Wurm", "Delver of Secrets", "Grizzly Bears", "Hill Giant", "Lightning Bolt", "Llanowar Elves"]);
}

/// CR 728.1a, 728.4 — the player who restarted is the starting player, and the table plays under the options it had.
#[test]
fn cr_728_1_a_restart_keeps_the_table() {
    let mut g = main_phase(6);
    g.seat_emperors(vec![vec![0, 1, 2], vec![3, 4, 5]]);
    g.players[0].manual_mana = true;
    let ranges = g.range_matrix.clone();
    g.restart_game(3, Vec::new(), &mut Vec::new());
    assert_eq!(g.starting_player, 3);
    assert!(g.deploy_creatures && g.attack_adjacent_only && g.players[1].is_emperor && g.players[0].manual_mana);
    assert_eq!(g.range_matrix, ranges);
}

/// CR 728.1 / 103.8a / 810.4 — the new game is a game: its starting player skips the first draw though the old one's already had, and a
/// team starts at its starting life total.
#[test]
fn cr_728_1_a_restart_starts_over() {
    let mut g = main_phase(2);
    g.skip_first_draw = false;
    g.restart_game(1, Vec::new(), &mut Vec::new());
    assert!(g.skip_first_draw);
    let mut g = game_with_format(crabomination::format::Format::TwoHeadedGiant, 4);
    let start = g.effective_life(0);
    g.adjust_life(0, -7);
    g.restart_game(2, Vec::new(), &mut Vec::new());
    assert_eq!((g.effective_life(0), g.effective_life(3)), (start, start));
}

/// CR 728.5: what Karn deploys enters: a planeswalker with its loyalty, and its abilities trigger.
#[test]
fn cr_728_5_what_karn_deploys_enters() {
    let mut g = main_phase(2);
    for p in 0..2 {
        for _ in 0..10 {
            g.add_card_to_library(p, catalog::forest());
        }
    }
    let karn = g.add_card_to_battlefield(0, catalog::karn_liberated());
    g.battlefield_find_mut(karn).unwrap().add_counters(crabomination::card::CounterType::Loyalty, 14);
    let ajani = g.add_card_to_exile(1, catalog::ajani_goldmane());
    let elves = g.add_card_to_exile(0, catalog::elvish_visionary());
    for c in g.exile.iter_mut() {
        c.exiled_with = Some(karn);
    }
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: karn, ability_index: 2, target: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    let there = g.battlefield_find(ajani).expect("its loyalty keeps it");
    assert_eq!((there.controller, there.counter_count(crabomination::card::CounterType::Loyalty)), (0, 4));
    assert!(g.battlefield_find(elves).is_some());
    assert_eq!(g.players[0].hand.len(), 8, "the Visionary's card");
}

/// CR 730.2, 730.2d — a subgame of a Commander game is one: its life total, the commanders in the command zone, the seats still in
/// the game, and whoever the dice say first.
#[test]
fn cr_730_2_a_subgame_of_a_commander_game() {
    let mut g = game_with_format(crabomination::format::Format::Commander, 3);
    g.seat_commanders(0, vec![catalog::grizzly_bears()]);
    let away = g.seat_commanders(1, vec![catalog::grizzly_bears()])[0];
    g.players[1].command.retain(|c| c.id != away);
    for p in 0..3 {
        for _ in 0..10 {
            g.add_card_to_library(p, catalog::forest());
        }
    }
    g.concede(2);
    let first: Vec<usize> = (0..20).map(|_| {
        let sub = g.deal_subgame();
        assert_eq!((sub.players[0].life, sub.players[0].library.len()), (40, 10));
        assert_eq!((sub.players[0].command.len(), sub.players[1].command.len()), (1, 0));
        assert!(!sub.players[2].is_alive());
        sub.active_player_idx
    }).collect();
    assert!(first.contains(&0) && first.contains(&1) && !first.contains(&2), "{first:?}");
}

/// CR 730.2 — the cards of a Commander game's subgame are the cards of its main game: their Commander wording, an edit, was made to them
/// twice (Parallax Nexus panicked a pod, seed 37516; Aether Figment lost its other trigger).
#[test]
fn cr_730_2_a_subgames_cards_are_worded_once() {
    let mut g = game_with_format(crabomination::format::Format::Commander, 2);
    for name in ["Parallax Nexus", "Aether Figment", "Overlord of the Balemurk"] {
        g.add_card_to_library(0, catalog::lookup_by_name(name).unwrap());
    }
    g.seat_commanders(0, vec![catalog::grizzly_bears()]);
    let worded = |g: &GameState| {
        let mut all: Vec<String> = g.players[0].library.iter().map(|c| format!("{:?}", **c.definition)).collect();
        all.sort();
        all
    };
    assert_eq!(worded(&g.deal_subgame()), worded(&g));
}

/// CR 400.7 / 111.7 — a dead token copy of Cavalier of Gales can't be
/// shuffled into a library, and its dies trigger must not flag the NEXT spell
/// to resolve for the shuffle either. Pod seed 29444 game 101: a kicked
/// Consult the Star Charts shuffled into its owner's library, still kicked.
#[test]
fn cr_400_7_a_gone_tokens_shuffle_self_does_not_take_the_next_spell() {
    let mut g = main_phase(2);
    for _ in 0..10 {
        g.add_card_to_library(0, catalog::island());
    }
    let cav = g.add_card_to_battlefield(0, catalog::cavalier_of_gales());
    g.battlefield.iter_mut().find(|c| c.id == cav).unwrap().is_token = true;
    let doom = g.add_card_to_hand(0, catalog::doom_blade());
    g.players[0].mana_pool.add(crabomination::mana::Color::Black, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: doom,
        target: Some(crabomination::game::types::Target::Permanent(cav)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("doom blade");
    drain_stack(&mut g);
    assert!(g.battlefield_find(cav).is_none());
    let opt = g.add_card_to_hand(0, catalog::opt());
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
    g.perform_action(GameAction::CastSpell { card_id: opt, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("opt");
    drain_stack(&mut g);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == opt), "Opt resolves into the graveyard");
}

/// CR 613.1d / 604.3 — a characteristic-defining P/T counting a land type
/// sees layer 4: Yavimaya makes the Island a Forest, so Traproot Kami counts
/// it (it read printed types inside the layer pass).
#[test]
fn cr_604_3_a_land_type_cda_counts_layer_four_types() {
    let mut g = main_phase(2);
    let kami = g.add_card_to_battlefield(0, catalog::traproot_kami());
    g.add_card_to_battlefield(0, catalog::island());
    g.add_card_to_battlefield(1, catalog::yavimaya_cradle_of_growth());
    assert_eq!(g.computed_permanent(kami).unwrap().toughness, 2, "Yavimaya and the Island");
    // The filter-based CDA too: Squelching Leeches counts Swamps you control,
    // and Urborg makes the Forest (and itself) one.
    let leeches = g.add_card_to_battlefield(0, catalog::squelching_leeches());
    g.add_card_to_battlefield(0, catalog::forest());
    g.add_card_to_battlefield(0, catalog::urborg_tomb_of_yawgmoth());
    let cp = g.computed_permanent(leeches).unwrap();
    assert_eq!((cp.power, cp.toughness), (3, 3), "the Island, the Forest and Urborg");
}

/// CR 728.5 — exempted cards skip the reshuffle; Karn's −14 puts the cards it
/// exiled onto the battlefield under its controller's control.
#[test]
fn cr_728_5_karn_deploys_its_exiled_cards_after_the_restart() {
    let mut g = main_phase(2);
    for _ in 0..10 {
        g.add_card_to_library(0, catalog::grizzly_bears());
        g.add_card_to_library(1, catalog::grizzly_bears());
    }
    // A permanent Karn exiled, owned by the opponent.
    let stolen = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let karn = g.add_card_to_battlefield(0, catalog::karn_liberated());
    g.battlefield
        .iter_mut()
        .find(|c| c.id == karn)
        .unwrap()
        .counters
        .insert(crabomination::card::CounterType::Loyalty, 14);
    let card = g.battlefield.iter().position(|c| c.id == stolen).unwrap();
    let mut inst = g.battlefield.remove(card);
    inst.exiled_with = Some(karn);
    g.exile.push(inst);

    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateLoyaltyAbility {
        card_id: karn,
        ability_index: 2,
        target: None,
        x_value: None,
    })
    .expect("Karn ultimate");
    drain_stack(&mut g);

    let deployed = g
        .battlefield
        .iter()
        .find(|c| c.id == stolen)
        .expect("the Karn-exiled card came back");
    assert_eq!(deployed.controller, 0, "under Karn's controller");
    assert_eq!(deployed.owner, 1, "CR 728.2 — ownership never changes");
    assert!(g.exile.is_empty(), "the exempt card left exile");
    assert_eq!(g.active_player_idx, 0);
    assert!(g.battlefield.iter().all(|c| c.id != karn), "Karn itself is reshuffled");
}

// ── CR 806 — Free-for-All Variant ───────────────────────────────────────────

/// CR 806.1 — Free-for-All players compete as individuals: one singleton team
/// per seat, so no two seats share a life total or win together.
#[test]
fn cr_806_1_free_for_all_seats_are_individuals() {
    let g = multi_player_game(4);
    assert_eq!(g.teams.len(), 4);
    for (i, t) in g.teams.iter().enumerate() {
        assert_eq!(t.members, vec![i]);
        assert!(t.shared_life.is_none());
    }
    for a in 0..4 {
        for b in 0..4 {
            assert_eq!(g.same_team(a, b), a == b);
        }
    }
}

/// CR 806.2b — exactly one attack option is in force, and Free-for-All's
/// default is attack-multiple-players (rule 802).
#[test]
fn cr_806_2b_free_for_all_defaults_to_attack_multiple_players() {
    let g = multi_player_game(4);
    assert_eq!(g.attack_option, AttackOption::MultiplePlayers);
    // Every opponent is a legal defender under the default.
    assert_eq!(g.attackable_players_for(0), vec![1, 2, 3]);
}

// ── CR 614 / 616 — damage-threshold replacements ────────────────────────────

/// CR 614 — Divine Presence replaces a 4+ damage event with exactly 3; the cap
/// applies after the doubling/halving chain (CR 616.1 ordering is fixed here
/// because only one such replacement can apply to a given event).
#[test]
fn cr_614_divine_presence_caps_after_doubling() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(0, catalog::divine_presence());
    let ent = EntityRef::Player(1);
    assert_eq!(g.scale_damage_to(None, ent, 2), 2, "small events pass through");
    assert_eq!(g.scale_damage_to(None, ent, 9), 3);
    // Furnace of Rath doubles first; the cap still lands the event on 3.
    g.add_card_to_battlefield(0, catalog::furnace_of_rath());
    assert_eq!(g.scale_damage_to(None, ent, 1), 2, "1 doubled to 2 is under the cap");
    assert_eq!(g.scale_damage_to(None, ent, 3), 3, "3 doubled to 6 is capped");
}

/// CR 615 — Callous Giant's prevention is all-or-nothing on the whole event:
/// a 3-point hit is fully prevented, a 4-point hit is untouched.
#[test]
fn cr_615_callous_giant_prevention_is_all_or_nothing() {
    let mut g = main_phase(2);
    let giant = g.add_card_to_battlefield(0, catalog::callous_giant());
    let mut events = Vec::new();
    g.deal_damage_to_from(EntityRef::Permanent(giant), 3, None, &mut events);
    assert_eq!(g.battlefield_find(giant).unwrap().damage, 0);
    assert!(events.iter().any(|e| matches!(e, GameEvent::DamagePrevented { amount: 3, .. })));
    g.deal_damage_to_from(EntityRef::Permanent(giant), 4, None, &mut events);
    assert_eq!(g.battlefield_find(giant).unwrap().damage, 4);
}

// ── CR 601.2f — coloured cost increases ─────────────────────────────────────

/// CR 601.2f — a coloured surcharge is added to the cost before any reduction,
/// so a discount can never eat it.
#[test]
fn cr_601_2f_colored_tax_survives_a_cost_reduction() {
    let mut g = main_phase(2);
    g.add_card_to_battlefield(0, catalog::jade_leech());
    // Urza's Filter shaves {2} generic off multicoloured spells.
    g.add_card_to_battlefield(0, catalog::urzas_filter());
    let spell = g.add_card_to_hand(0, catalog::wandering_stream());
    let card = g.players[0].hand.iter().find(|c| c.id == spell).unwrap();
    let tax = crabomination::game::actions::colored_spell_tax_for_spell(&g, 0, card);
    assert_eq!(tax.cmc(), 1, "one {{G}} pip owed to Jade Leech");
    assert!(
        tax.symbols
            .iter()
            .any(|s| matches!(s, crabomination::mana::ManaSymbol::Colored(
                crabomination::mana::Color::Green
            ))),
        "the surcharge is a coloured pip, not generic"
    );
}

/// CR 728.1 / 903.6 / 728.5a — a Commander restart: the seat that already
/// left stays out of the new game, each commander starts it in the command
/// zone (not shuffled into the library) and is still a commander there (a
/// bounce offers the 903.9b redirect), and the pod's first-turn draw rule
/// carries over. A pod sweep's Karn Liberated restart (seed 924892) let an
/// eliminated seat back in and shuffled the commanders into the libraries.
#[test]
fn cr_728_1_a_commander_restart_keeps_the_pod_and_the_command_zone() {
    use crabomination::format::Format;
    let mut g = game_with_format(Format::Commander, 3);
    let cmds = g.seat_commanders(0, vec![catalog::grizzly_bears()]);
    for p in 0..3 {
        for _ in 0..10 {
            g.add_card_to_library(p, catalog::forest());
        }
    }
    g.concede(2);
    let pos = g.players[0].command.iter().position(|c| c.id == cmds[0]).unwrap();
    let card = g.players[0].command.remove(pos);
    g.players[0].graveyard.push(card);
    let skip = g.skip_first_draw;
    let mut events = Vec::new();
    g.restart_game(1, Vec::new(), &mut events);
    assert!(!g.players[2].is_alive(), "the departed seat stays out");
    assert!(g.players[2].hand.is_empty() && g.players[2].library.is_empty());
    assert!(g.players[0].command.iter().any(|c| c.id == cmds[0]), "the commander starts in the command zone");
    assert!(g.players[0].library.iter().all(|c| c.id != cmds[0]));
    assert_eq!(g.players[0].hand.len(), 7);
    assert_eq!(g.skip_first_draw, skip);
    assert_eq!(g.resolve_zone_change(cmds[0], crabomination::card::Zone::Battlefield, crabomination::card::Zone::Hand),
        crabomination::card::Zone::Command, "still a commander: the 903.9b redirect is armed");
}

// ── CR 702.88a — Rebound ────────────────────────────────────────────────────

/// Seat 0 casts Staggershock from hand at seat 1 in a two-seat Commander game,
/// then the turn passes to seat 0's next upkeep (the rebound trigger resolves).
fn staggershock_to_next_upkeep(decider: Option<Box<dyn crabomination::decision::Decider + Send + Sync>>) -> (GameState, crabomination::card::CardId) {
    use crabomination::format::Format;
    use crabomination::game::types::Target;
    use crabomination::mana::Color;
    let mut g = game_with_format(Format::Commander, 2);
    g.seat_commanders(0, vec![catalog::grizzly_bears()]);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::PreCombatMain;
    let shock = g.add_card_to_hand(0, catalog::staggershock());
    g.players[0].mana_pool.add(Color::Red, 3);
    g.perform_action(GameAction::CastSpell {
        card_id: shock, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Staggershock casts for {2}{R}");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == shock), "rebound exiles a hand-cast Staggershock");
    if let Some(d) = decider {
        g.decider = d;
    }
    g.step = TurnStep::Cleanup;
    g.active_player_idx = 1;
    for _ in 0..20 {
        if g.active_player_idx == 0 && g.step == TurnStep::Upkeep && g.stack.is_empty() {
            break;
        }
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    (g, shock)
}

/// CR 702.88a — "you may cast this card from exile": the rebound is a cast (a
/// spell this turn, on the stack), and a card cast from exile doesn't rebound
/// again — it goes to the graveyard (it used to re-run the effect, uncounted).
#[test]
fn cr_702_88a_a_rebound_casts_the_card_from_exile() {
    let (g, shock) = staggershock_to_next_upkeep(None);
    assert_eq!(g.players[1].life, 36, "both Staggershocks hit seat 1");
    assert_eq!(g.players[0].spells_cast_this_turn, 1, "the rebound is a cast this turn");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == shock), "cast from exile, it goes to the graveyard");
    assert!(g.delayed_triggers.is_empty(), "no second rebound");
}

/// CR 702.88a — the cast is optional: declined, the card stays in exile.
#[test]
fn cr_702_88a_a_declined_rebound_stays_in_exile() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let (g, shock) = staggershock_to_next_upkeep(Some(Box::new(ScriptedDecider::new([DecisionAnswer::Bool(false)]))));
    assert_eq!(g.players[1].life, 38, "only the hand cast hit");
    assert_eq!(g.players[0].spells_cast_this_turn, 0);
    assert!(g.exile.iter().any(|c| c.id == shock), "a declined rebound stays exiled");
}

// ── CR 704.5j — the headless legend keep ────────────────────────────────────

/// CR 704.5j — the controller chooses; the headless keep reads board state (the
/// cards an Abdel Adrian holds in exile until it leaves count), and in a
/// Commander game a tie keeps the card over a token copy (pod seed 32201, 6
/// seats, game 581: a 6,000-play Abdel / Preston, the Vanisher / Karmic Guide loop).
#[test]
fn cr_704_5j_the_legend_keep_counts_held_cards_and_prefers_the_card() {
    use crabomination::mana::Color;
    let mut g = main_phase(2);
    g.seat_commanders(1, vec![catalog::grizzly_bears()]);
    let bears = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let abdel = g.add_card_to_hand(0, catalog::abdel_adrian_gorions_ward());
    g.players[0].mana_pool.add(Color::White, 5);
    g.perform_action(GameAction::CastSpell {
        card_id: abdel, target: None, additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("Abdel casts for {4}{W}");
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == bears), "Abdel holds the Bears");
    g.add_card_to_battlefield(0, catalog::abdel_adrian_gorions_ward());
    g.check_state_based_actions();
    assert!(g.battlefield_find(abdel).is_some(), "the Abdel holding a card is kept");
    assert!(g.exile.iter().any(|c| c.id == bears), "and the Bears stay exiled");
    // In a Commander game a tie keeps the card over a token copy (Preston, the
    // Vanisher's 0/1 copy used to win as the newest; duels still keep newest).
    let preston = g.add_card_to_battlefield(0, catalog::preston_the_vanisher());
    let copy = g.add_card_to_battlefield(0, catalog::preston_the_vanisher());
    g.battlefield_find_mut(copy).unwrap().is_token = true;
    g.check_state_based_actions();
    assert!(g.battlefield_find(preston).is_some() && g.battlefield_find(copy).is_none(), "the card is kept");
}
