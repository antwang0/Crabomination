//! `game/challenge.rs`, `decks::hero_path` — the three Theros challenge decks and the Heroes. The rules cited are the decks' inserts.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::challenge::ChallengeKind;
use crabomination::game::types::{Attack, AttackTarget};
use crabomination::game::{GameAction, GameState, TurnStep, drain_stack};

use super::cmdr_kit::*;

/// `n` seats, the last of them the challenge; its library is `top`, first card first.
fn facing(n: usize, kind: ChallengeKind, level: usize, top: Vec<CardDefinition>) -> GameState {
    let mut g = pod(n);
    g.seat_challenge(n - 1, kind, level);
    g.players[n - 1].library.clear();
    for def in top {
        g.add_card_to_library(n - 1, def);
    }
    g
}

/// The challenge seat's main phase begins, and everything it does there is done.
fn its_main_phase(g: &mut GameState, seat: usize) {
    begin(g, seat, TurnStep::PreCombatMain);
    drain_stack(g);
}

fn strike(g: &mut GameState, attacker: CardId, at: CardId) -> bool {
    g.step = TurnStep::DeclareAttackers;
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    let hit = vec![Attack { attacker, target: AttackTarget::Battle(at) }];
    if g.perform_action(GameAction::DeclareAttackers(hit)).is_err() {
        return false;
    }
    combat(g);
    drain_stack(g);
    true
}

/// "Reveal the top card of the Hydra's library. The Hydra casts that card. … 1 damage to you for each untapped card named Hydra
/// Head it controls and 2 for each untapped elite Head."
#[test]
fn the_hydra_casts_a_card_and_bites() {
    let mut g = facing(3, ChallengeKind::Hydra, 2, vec![catalog::ravenous_brute_head()]);
    let before = [life(&g, 0), life(&g, 1)];
    its_main_phase(&mut g, 2);
    assert_eq!(named(&g, "Ravenous Brute Head"), 1);
    assert_eq!([before[0] - life(&g, 0), before[1] - life(&g, 1)], [4, 4], "two Heads and an elite one, for each player");
}

/// "You can attack Heads directly." "Whenever a Head leaves the battlefield, reveal the top two cards … put any Heads onto the
/// battlefield and any sorcery cards into the Hydra's graveyard."
#[test]
fn a_fallen_head_grows_back() {
    let mut g = facing(2, ChallengeKind::Hydra, 1, vec![catalog::snapping_fang_head(), catalog::unified_lunge(), catalog::hydra_head()]);
    let head = g.battlefield.iter().find(|c| c.definition.name == "Hydra Head").unwrap().id;
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let mut at_the_player = g.clone();
    at_the_player.step = TurnStep::DeclareAttackers;
    let face = vec![Attack { attacker: wurm, target: AttackTarget::Player(1) }];
    assert!(at_the_player.perform_action(GameAction::DeclareAttackers(face)).is_err(), "there is only what it controls to attack");
    let was = life(&g, 0);
    assert!(strike(&mut g, wurm, head));
    assert!(in_graveyard(&g, 1, head));
    assert_eq!(life(&g, 0), was + 2, "Hero's Reward");
    assert_eq!((named(&g, "Snapping Fang Head"), named(&g, "Hydra Head"), g.players[1].graveyard.len()), (1, 0, 2));
}

/// "If the Hydra would be dealt damage or lose life, instead deal that much damage to a Head of your choice."
#[test]
fn what_would_hurt_the_hydra_hurts_a_head() {
    let mut g = facing(2, ChallengeKind::Hydra, 1, vec![]);
    let head = g.battlefield.iter().find(|c| c.definition.name == "Hydra Head").unwrap().id;
    let total = life(&g, 1);
    cast(&mut g, catalog::lightning_bolt(), &[crabomination::game::types::Target::Player(1)]);
    drain_stack(&mut g);
    assert_eq!((on_board(&g, head), life(&g, 1)), (false, total));
}

/// "At the end of any turn, if there are no Heads on the battlefield, you win!"
#[test]
fn a_headless_hydra_has_lost_as_the_turn_ends() {
    let mut g = facing(3, ChallengeKind::Hydra, 1, vec![]);
    let head = g.battlefield.iter().find(|c| c.definition.name == "Hydra Head").unwrap().id;
    destroy(&mut g, head);
    drain_stack(&mut g);
    assert!(g.game_over.is_none(), "not before then");
    end_step(&mut g, 0);
    for _ in 0..12 {
        if g.is_game_over() {
            break;
        }
        let _ = g.perform_action(GameAction::PassPriority);
    }
    assert!(matches!(g.game_over, Some(Some(0 | 1))), "{:?}", g.game_over);
}

/// The sorceries of Face the Hydra, one board each.
#[test]
fn what_the_hydra_breathes() {
    let cast_of = |heads: usize, def: CardDefinition, set: &dyn Fn(&mut GameState)| {
        let mut g = facing(2, ChallengeKind::Hydra, heads, vec![def]);
        // Its bites would blur what the sorcery does.
        for c in g.battlefield.iter_mut() {
            c.tapped = true;
        }
        set(&mut g);
        let was = life(&g, 0);
        its_main_phase(&mut g, 1);
        let lost = was - life(&g, 0);
        (g, lost)
    };
    let none = |_: &mut GameState| {};
    assert_eq!(cast_of(3, catalog::unified_lunge(), &none).1, 3);
    assert_eq!(cast_of(2, catalog::torn_between_heads(), &none).1, 5);
    // The hero picks: 5 damage is the first of the two.
    assert_eq!(cast_of(1, catalog::noxious_hydra_breath(), &none).1, 5);
    let (g, lost) = cast_of(1, catalog::noxious_hydra_breath(), &|g| {
        let bear = ready(g, 0, catalog::grizzly_bears());
        g.battlefield_find_mut(bear).unwrap().tapped = true;
        script(g, [DecisionAnswer::Amount(1)]);
    });
    assert_eq!((lost, named(&g, "Grizzly Bears"), named(&g, "Hydra Head")), (0, 0, 1));
    // Nothing to sacrifice: 3 life.
    assert_eq!(cast_of(1, catalog::distract_the_hydra(), &none).1, 3);
    // Two stumps grow back; with fewer, the next Head is dug up.
    let (g, _) = cast_of(1, catalog::grown_from_the_stump(), &|g| {
        for _ in 0..2 {
            bury(g, 1, catalog::hydra_head());
        }
    });
    assert_eq!(named(&g, "Hydra Head"), 3);
    let (g, _) = cast_of(1, catalog::grown_from_the_stump(), &|g| {
        g.add_card_to_library(1, catalog::unified_lunge());
        g.add_card_to_library(1, catalog::ravenous_brute_head());
    });
    assert_eq!(named(&g, "Ravenous Brute Head"), 1);
    let (g, _) = cast_of(1, catalog::hydras_impenetrable_hide(), &none);
    let head = g.battlefield.iter().find(|c| c.definition.name == "Hydra Head").unwrap().id;
    assert!(has(&g, head, Keyword::Indestructible));
    // An elite Head is another turn for it.
    let (g, _) = cast_of(0, catalog::strike_the_weak_spot(), &|g| {
        ready(g, 1, catalog::ravenous_brute_head());
    });
    assert_eq!((named(&g, "Ravenous Brute Head"), g.players[1].extra_turns), (0, 1));
    // Players can't cast spells until its next turn.
    let (mut g, _) = cast_of(1, catalog::disorienting_glower(), &none);
    begin(&mut g, 0, TurnStep::PreCombatMain);
    assert!(!legal(&g, catalog::divination(), &[]));
}

/// Swallow the Hero Whole: a Head that leaves before the Hydra's next turn gives the creature back.
#[test]
fn a_swallowed_hero_is_cut_free() {
    let mut g = facing(2, ChallengeKind::Hydra, 1, vec![catalog::swallow_the_hero_whole()]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    its_main_phase(&mut g, 1);
    assert!(exiled(&g, bear));
    let head = g.battlefield.iter().find(|c| c.definition.name == "Hydra Head").unwrap().id;
    destroy(&mut g, head);
    drain_stack(&mut g);
    assert_eq!(named(&g, "Grizzly Bears"), 1);
}

/// "If the Horde would lose life, put that many cards from the top of its library into its graveyard." "Hero's Reward — when it is
/// put into a graveyard from anywhere."
#[test]
fn the_horde_bleeds_cards() {
    let mut g = facing(2, ChallengeKind::Horde, 1, vec![catalog::refreshing_elixir(), catalog::minotaur_younghorn(), catalog::minotaur_younghorn()]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let was = life(&g, 0);
    assert!(attack(&mut g, bear, 1));
    combat(&mut g);
    drain_stack(&mut g);
    assert_eq!((g.players[1].library.len(), life(&g, 0)), (1, was + 5));
    assert!(g.game_over.is_none());
    // "You win the game if the Horde has no cards left in its library and controls no creatures."
    cast(&mut g, catalog::lightning_bolt(), &[crabomination::game::types::Target::Player(1)]);
    drain_stack(&mut g);
    assert_eq!(g.game_over, Some(Some(0)));
}

/// "At the beginning of the Horde's precombat main phase, reveal the top two cards. Then the Horde casts those cards. (The
/// Horde's artifacts each cause an additional card, starting the turn after.)"
#[test]
fn the_horde_grows() {
    let young = || catalog::minotaur_younghorn();
    let mut g = facing(2, ChallengeKind::Horde, 1, vec![young(), catalog::plundered_statue(), young(), young(), young(), young()]);
    its_main_phase(&mut g, 1);
    assert_eq!((named(&g, "Minotaur Younghorn"), named(&g, "Plundered Statue")), (1, 1));
    its_main_phase(&mut g, 1);
    assert_eq!(named(&g, "Minotaur Younghorn"), 4);
}

/// "You take three turns at the start of the game, before the Horde takes its first turn."
#[test]
fn three_turns_before_the_horde() {
    let mut g = facing(2, ChallengeKind::Horde, 3, vec![catalog::minotaur_younghorn(); 9]);
    for _ in 0..20 {
        g.add_card_to_library(0, catalog::island());
    }
    let mut turns = vec![g.active_player_idx];
    let mut last = g.turn_number;
    for _ in 0..400 {
        g.perform_action(GameAction::PassPriority).unwrap();
        if g.turn_number != last {
            last = g.turn_number;
            turns.push(g.active_player_idx);
        }
        if turns.last() == Some(&1) {
            break;
        }
    }
    assert_eq!(turns, [0, 0, 0, 1]);
}

/// The Horde's sorceries wait for its Minotaurs to attack.
#[test]
fn a_raging_minotaur_burns_out() {
    let mut g = facing(2, ChallengeKind::Horde, 1, vec![catalog::consuming_rage(), catalog::touch_of_the_horned_god(), catalog::minotaur_younghorn()]);
    let chosen = ready(&mut g, 1, catalog::mogiss_chosen());
    its_main_phase(&mut g, 1);
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: chosen, target: AttackTarget::Player(0) }])).unwrap();
    drain_stack(&mut g);
    assert_eq!((pt(&g, chosen), has(&g, chosen, Keyword::Deathtouch)), ((7, 4), true));
    until(&mut g, 1, TurnStep::PostCombatMain);
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 1, chosen));
}

/// "Xenagos Ascended can't leave the battlefield as long as a Reveler is on the battlefield. When he leaves, each player wins."
#[test]
fn xenagos_outlasts_everyone_but_his_revelers() {
    let mut g = facing(3, ChallengeKind::God, 1, vec![]);
    let find = |g: &GameState, name: &str| g.battlefield.iter().find(|c| c.definition.name == name).map(|c| c.id);
    let god = find(&g, "Xenagos Ascended").unwrap();
    let throng = find(&g, "Rollicking Throng").unwrap();
    let mut early = g.clone();
    cast(&mut early, catalog::murder(), &[perm(god)]);
    assert!(on_board(&early, god) && early.game_over.is_none());
    destroy(&mut g, throng);
    drain_stack(&mut g);
    cast(&mut g, catalog::unsummon(), &[perm(god)]);
    drain_stack(&mut g);
    assert!(matches!(g.game_over, Some(Some(0 | 1))), "{:?}", g.game_over);
}

/// "Xenagos Ascended and Reveler creatures don't attack unless a card specifically says they do."
#[test]
fn a_revel_attacks_when_it_is_told_to() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let goes = |top: Vec<CardDefinition>| {
        let mut g = facing(2, ChallengeKind::God, 1, top);
        its_main_phase(&mut g, 1);
        let mut bot = HeuristicBot::new();
        for _ in 0..40 {
            if g.step == TurnStep::EndCombat || g.active_player_idx != 1 {
                break;
            }
            let who = g.player_with_priority();
            let act = if who == 1 { bot.next_action(&g, 1).unwrap() } else { GameAction::PassPriority };
            if let GameAction::DeclareAttackers(a) = &act {
                return a.len();
            }
            g.perform_action(act).unwrap();
        }
        0
    };
    assert_eq!(goes(vec![catalog::xenagoss_strike(), catalog::xenagoss_strike()]), 0);
    assert_eq!(goes(vec![catalog::xenagoss_scorn(), catalog::xenagoss_strike()]), 1, "the god alone");
    assert_eq!(goes(vec![catalog::impulsive_charge(), catalog::xenagoss_strike()]), 1, "the Reveler alone");
}

/// What the rest of the god's deck does as combat begins, or to who has nothing to give up.
#[test]
fn a_god_gets_impulsive() {
    let hurt = |top: Vec<CardDefinition>, throngs: usize| {
        let mut g = facing(2, ChallengeKind::God, throngs, top);
        let was = life(&g, 0);
        its_main_phase(&mut g, 1);
        let main = was - life(&g, 0);
        until(&mut g, 1, TurnStep::BeginCombat);
        drain_stack(&mut g);
        (main, was - life(&g, 0) - main)
    };
    assert_eq!(hurt(vec![catalog::xenagoss_strike(), catalog::impulsive_destruction()], 1), (7, 0));
    assert_eq!(hurt(vec![catalog::impulsive_return()], 2), (0, 2));
    assert_eq!(hurt(vec![catalog::rip_to_pieces()], 3), (0, 3));
}

/// A Hero is on the battlefield as the game begins; the Slayer and the Vanquisher have done their part by then.
#[test]
fn heroes_take_the_field() {
    let mut g = pod(2);
    let (total, held) = (life(&g, 0), g.starting_hand_size(0));
    g.seat_hero(0, catalog::the_slayer());
    g.seat_hero(0, catalog::the_vanquisher());
    assert_eq!((life(&g, 0), g.starting_hand_size(0), g.players[0].max_hand_size), (total + 7, held + 1, Some(8)));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let foe = ready(&mut g, 1, catalog::grizzly_bears());
    flood(&mut g, 0);
    let hunter = g.seat_hero(0, catalog::the_hunter());
    assert!(activate(&mut g, hunter, 0, &[perm(bear)]));
    assert_eq!((pt(&g, bear), tapped(&g, hunter)), ((3, 3), true));
    let provider = g.seat_hero(0, catalog::the_provider());
    let was = life(&g, 0);
    assert!(activate(&mut g, provider, 0, &[perm(bear)]));
    assert_eq!((count(&g, bear, CounterType::PlusOnePlusOne), life(&g, 0) - was, exiled(&g, provider)), (2, 5, true));
    let savant = g.seat_hero(0, catalog::the_savant());
    assert!(activate(&mut g, savant, 0, &[]));
    assert!(tapped(&g, foe) && !tapped(&g, bear));
    let tyrant = g.seat_hero(0, catalog::the_tyrant());
    assert!(activate(&mut g, tyrant, 0, &[]));
    assert_eq!(pt(&g, foe), (1, 1));
}

/// Each deck to the end under bots, one hero and three: nobody is stuck, and somebody wins.
#[test]
fn bots_take_every_challenge() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let play = |kind: ChallengeKind, heroes: usize, seed: u64| {
        let mut g = pod(heroes + 1);
        g.rng.reseed(seed);
        g.seat_challenge(heroes, kind, kind.usual_level());
        for seat in 0..heroes {
            g.players[seat].library.clear();
            for i in 0..60 {
                g.add_card_to_library(seat, if i % 5 < 2 { catalog::forest() } else { catalog::grizzly_bears() });
            }
            for _ in 0..7 {
                hand(&mut g, seat, catalog::forest());
            }
        }
        let mut bots: Vec<HeuristicBot> = (0..=heroes).map(|_| HeuristicBot::new()).collect();
        for _ in 0..20_000 {
            if g.is_game_over() {
                return true;
            }
            let who = g.pending_decision.as_ref().map_or(g.player_with_priority(), |p| p.acting_player());
            let act = bots[who].next_action(&g, who).unwrap_or(GameAction::PassPriority);
            if g.perform_action(act).is_err() {
                g.perform_action(GameAction::PassPriority).unwrap();
            }
        }
        false
    };
    std::thread::scope(|s| {
        for kind in ChallengeKind::ALL {
            for heroes in [1, 3] {
                s.spawn(move || assert!(play(kind, heroes, 7), "{kind:?} against {heroes}"));
            }
        }
    });
}
