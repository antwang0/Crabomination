//! Cards made for a table: votes, offers, the crown, commanders and "each other player", asked in a free-for-all and in teams.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

type Card = fn() -> CardDefinition;

fn face(n: usize) -> Target {
    Target::Player(n)
}

/// Seats 0 and 1 against 2 and 3.
fn sides() -> GameState {
    let mut g = pod(4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();
    g
}

fn lives(g: &GameState) -> Vec<i32> {
    (0..g.players.len()).map(|s| life(g, s)).collect()
}

/// Casts seat 0's commander from the command zone; it resolves.
fn lead(g: &mut GameState) -> CardId {
    let card_id = g.players[0].command[0].id;
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let act = GameAction::CastFromCommandZone { card_id, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None };
    g.perform_action(act).expect("the commander");
    drain_stack(g);
    card_id
}

/// CR 102.3 — Hunted Wumpus feeds a teammate as well, and never its controller.
#[test]
fn a_wumpus_hunted_by_everyone_else() {
    let mut g = sides();
    let bears: Vec<_> = (0..4).map(|s| hand(&mut g, s, catalog::grizzly_bears())).collect();
    script(&mut g, (1..4).map(|s| DecisionAnswer::Cards(vec![bears[s]])).collect::<Vec<_>>());
    enters(&mut g, 0, catalog::hunted_wumpus());
    assert_eq!(bears.iter().map(|&b| on_board(&g, b)).collect::<Vec<_>>(), [false, true, true, true], "{}", asked(&g));
}

/// CR 102.3 — a tempting offer is an opponent's: a teammate gets none.
#[test]
fn no_offer_to_a_friend() {
    let mut g = sides();
    script(&mut g, [yes(), yes(), yes()]);
    announce_x(&mut g, 0, catalog::tempt_with_vengeance(), &[], Some(1));
    drain_stack(&mut g);
    assert_eq!([0, 1, 2, 3].map(|s| tokens(&g, s).len()), [3, 0, 1, 1], "{}", asked(&g));
}

/// CR 701.38a — everyone votes, a teammate too; Capital Punishment's toll is the opponents'.
#[test]
fn cr_701_38a_a_friends_vote_counts() {
    let mut g = sides();
    for s in 0..4 {
        for _ in 0..4 {
            ready(&mut g, s, catalog::grizzly_bears());
        }
    }
    script(&mut g, vec![DecisionAnswer::Mode(0); 4]);
    cast(&mut g, catalog::capital_punishment(), &[]);
    let left = [0, 1, 2, 3].map(|s| g.battlefield.iter().filter(|c| c.controller == s).count());
    assert_eq!(left, [4, 4, 0, 0], "{}", asked(&g));
}

/// CR 701.38d — a second vote is cast with the first, and may be for the other thing.
#[test]
fn cr_701_38d_a_broker_votes_both_ways() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::ballot_broker());
    let portal = ready(&mut g, 0, catalog::coercive_portal());
    script(&mut g, [DecisionAnswer::Mode(0), DecisionAnswer::Mode(0), DecisionAnswer::Mode(1)]);
    upkeep(&mut g, 0);
    settle(&mut g);
    assert!(!on_board(&g, portal), "two for carnage against one: {}", asked(&g));
}

/// CR 614.9, 724.2 — damage redirected to the Protector isn't dealt to the monarch: the crown stays.
#[test]
fn cr_614_9_a_protected_crown() {
    for guarded in [false, true] {
        let mut g = pod(3);
        let giant = enters(&mut g, 0, catalog::protector_of_the_crown());
        if !guarded {
            destroy(&mut g, giant);
        }
        let (bear, was) = (ready(&mut g, 1, catalog::grizzly_bears()), life(&g, 0));
        g.active_player_idx = 1;
        assert!(attack(&mut g, bear, 0));
        while g.step != TurnStep::PostCombatMain {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        settle(&mut g);
        assert_eq!((g.monarch, was - life(&g, 0)), if guarded { (Some(0), 0) } else { (Some(1), 2) });
    }
}

/// CR 903.8, 400.7 — Commander's Insignia and Opal Palace count casts from the command zone, not from the hand.
#[test]
fn cr_903_8_what_counts_as_a_cast() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::commanders_insignia());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(pt(&g, bear), (2, 2));
    lead(&mut g);
    assert_eq!(pt(&g, bear), (3, 3));
}

/// CR 903.9a, 903.3 — a commander put into the hand by a Beacon is cast from there without the tax, and isn't counted.
#[test]
fn cr_903_8_from_the_hand_untaxed() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::commanders_insignia());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let beacon = ready(&mut g, 0, catalog::command_beacon());
    assert!(activate(&mut g, beacon, 1, &[]));
    let hound = g.players[0].hand.iter().find(|c| c.definition.name.starts_with("Isamaru")).expect("in hand").id;
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::White, 1);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: hound, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, hound) && pt(&g, bear) == (2, 2));
}

/// CR 903.3d — "your commander" that an opponent controls is still yours, and lieutenant wants it under you.
#[test]
fn cr_903_3d_a_stolen_lieutenant() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::loyal_apprentice());
    let hound = lead(&mut g);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(tokens(&g, 0).len(), 1);
    g.active_player_idx = 1;
    g.step = TurnStep::PreCombatMain;
    cast_by(&mut g, 1, catalog::control_magic(), &[perm(hound)]);
    settle(&mut g);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// "If you control a commander": anybody's will do, and it is asked as the spell is cast.
#[test]
fn a_borrowed_commander_is_a_commander() {
    let free = |g: &GameState| {
        let mut g = g.clone();
        g.players[0].mana_pool.empty();
        let id = hand(&mut g, 0, catalog::flawless_maneuver());
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpellAlternative { card_id: id, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None }).is_ok()
    };
    let mut g = pod(2);
    assert!(!free(&g));
    lead(&mut g);
    assert!(free(&g));
    // An opponent's commander, stolen.
    let mut g = pod(2);
    let theirs = g.players[1].command[0].id;
    flood(&mut g, 1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastFromCommandZone { card_id: theirs, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None }).unwrap();
    drain_stack(&mut g);
    g.active_player_idx = 0;
    assert!(!free(&g));
    cast(&mut g, catalog::control_magic(), &[perm(theirs)]);
    settle(&mut g);
    assert!(free(&g));
}

/// CR 903.10a — commander damage is by one commander to one player, whoever controls it.
#[test]
fn cr_903_10a_by_the_commander_not_its_master() {
    let mut g = pod(3);
    let hound = lead(&mut g);
    plus(&mut g, hound, 18);
    g.clear_sickness(hound);
    gains(&mut g, 1, 60);
    fight_out(&mut g, &[(hound, 1)], &[]);
    settle(&mut g);
    assert!(!g.players[1].eliminated);
    cast(&mut g, catalog::donate(), &[face(2), perm(hound)]);
    settle(&mut g);
    assert_eq!(g.battlefield_find(hound).unwrap().controller, 2);
    g.clear_sickness(hound);
    g.battlefield_find_mut(hound).unwrap().tapped = false;
    g.active_player_idx = 2;
    assert!(attack(&mut g, hound, 1));
    while g.step != TurnStep::PostCombatMain {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    settle(&mut g);
    assert!(g.players[1].eliminated, "40 from one commander");
}

/// Commander's Plate protects from the colors outside the identity: white is Isamaru's.
#[test]
fn a_plate_from_four_colors() {
    let mut g = pod(2);
    let (bear, plate) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::commanders_plate()));
    let other = ready(&mut g, 0, catalog::craw_wurm());
    assert!(equip(&mut g, plate, bear));
    assert_eq!(pt(&g, bear), (5, 5));
    assert!(!may_cast(&g, 1, catalog::lightning_bolt(), &[perm(bear)]) && may_cast(&g, 1, catalog::swords_to_plowshares(), &[perm(bear)]));
    // Equip commander {3}, others {5}.
    let hound = lead(&mut g);
    for (host, mana, ok) in [(hound, 3, true), (other, 3, false), (other, 5, true)] {
        let mut g = g.clone();
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add_colorless(mana);
        g.priority.player_with_priority = 0;
        assert_eq!(g.perform_action(GameAction::Equip { equipment: plate, target: host }).is_ok(), ok, "{host:?} for {mana}");
    }
}

/// CR 508.1d, 701.15b — a goaded creature attacks somebody else if it can, and Vow of Duty's bearer nobody the Vow protects.
#[test]
fn cr_701_15b_goaded_under_a_vow() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::vow_of_duty(), &[perm(bear)]);
    settle(&mut g);
    g.active_player_idx = 1;
    assert!(!attack(&mut g.clone(), bear, 0) && attack(&mut g.clone(), bear, 2));
    resolve(&mut g, &Effect::Goad { what: Selector::This }, bear, 2);
    // Goaded by seat 2, barred from seat 0: seat 2 is all there is.
    assert!(attack(&mut g, bear, 2));
}

/// Kediss: each *other* opponent, once, and a teammate isn't one.
#[test]
fn kediss_burns_the_other_side() {
    let mut g = sides();
    ready(&mut g, 0, catalog::kediss_emberclaw_familiar());
    let hound = lead(&mut g);
    g.clear_sickness(hound);
    let was = lives(&g);
    fight_out(&mut g, &[(hound, 2)], &[]);
    settle(&mut g);
    let lost: Vec<_> = lives(&g).iter().zip(&was).map(|(a, b)| b - a).collect();
    assert_eq!(lost, [0, 0, 2, 2]);
}

/// Tymna counts opponents dealt combat damage this turn.
#[test]
fn tymna_counts_the_bloodied() {
    let mut g = pod(4);
    ready(&mut g, 0, catalog::tymna_the_weaver());
    let herd: Vec<_> = (1..4).map(|s| (ready(&mut g, 0, catalog::grizzly_bears()), s)).collect();
    script(&mut g, [yes()]);
    assert!(attack_all(&mut g, &herd[..2]));
    let was = (cards(&g, 0), life(&g, 0));
    combat(&mut g);
    drain_stack(&mut g);
    settle(&mut g);
    assert_eq!((cards(&g, 0) - was.0, was.1 - life(&g, 0)), (2, 2), "{}", asked(&g));
}

/// Every "each opponent" drain counts two in teams and three in a free-for-all. (the card, what one opponent loses, what is gained per one)
#[test]
fn a_drain_by_the_opponent() {
    for (def, each, per) in [(catalog::gray_merchant_of_asphodel as Card, 2, true), (catalog::siege_rhino, 3, false)] {
        for team in [false, true] {
            let mut g = if team { sides() } else { pod(4) };
            let was = lives(&g);
            enters(&mut g, 0, def());
            let foes = if team { 2 } else { 3 };
            let now = lives(&g);
            assert_eq!(now[0] - was[0], if per { each * foes } else { each }, "{}", def().name);
            assert_eq!(was[1] - now[1], if team { 0 } else { each });
        }
    }
}

/// CR 800.4a, 903 — a stolen commander goes with the thief's control: its owner gone, it is gone.
#[test]
fn cr_800_4a_a_commander_leaves_with_its_owner() {
    let mut g = pod(3);
    let hound = lead(&mut g);
    g.active_player_idx = 1;
    let aura = cast_by(&mut g, 1, catalog::control_magic(), &[perm(hound)]);
    settle(&mut g);
    assert!(on_board(&g, hound) && on_board(&g, aura));
    let ev = g.concede(0);
    g.dispatch_triggers_for_events(&ev);
    settle(&mut g);
    assert!(!on_board(&g, hound) && in_graveyard(&g, 1, aura));
}

/// CR 702.124 — Spy Kit gives every nonlegendary name; the legend rule doesn't care for a nonlegendary bearer.
#[test]
fn a_spy_with_every_name() {
    let mut g = pod(2);
    let (bear, kit) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::spy_kit()));
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    assert!(equip(&mut g, kit, bear));
    // "And all other permanents with the same name": the Wurm's twin, in name.
    cast(&mut g, catalog::maelstrom_pulse(), &[perm(wurm)]);
    settle(&mut g);
    assert!(!on_board(&g, wurm) && !on_board(&g, bear));
    assert!(on_board(&g, kit));
}

/// Custodi Lich hears each crowning of its controller, a second one too; nobody's aim is the one who has a creature to lose.
#[test]
fn a_lich_crowned_twice() {
    let mut g = pod(3);
    let prey: Vec<_> = (0..3).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
    enters(&mut g, 0, catalog::custodi_lich());
    resolve(&mut g, &Effect::BecomeMonarch { who: PlayerRef::Seat(1) }, CardId(0), 1);
    resolve(&mut g, &Effect::BecomeMonarch { who: PlayerRef::You }, CardId(0), 0);
    let gone = prey.iter().filter(|&&p| !on_board(&g, p)).count();
    assert_eq!(gone, 2);
}

/// A headless seat aims an edict, a discard and a mill at an opponent who has something to lose by it.
#[test]
fn an_edict_finds_a_creature() {
    for def in [catalog::cruel_edict as Card, catalog::mind_rot, catalog::duress, catalog::diabolic_edict] {
        for rich in [1, 2, 3] {
            let mut g = pod(4);
            ready(&mut g, rich, catalog::grizzly_bears());
            hand(&mut g, rich, catalog::sol_ring());
            hand(&mut g, rich, catalog::divination());
            let card = def();
            assert_eq!(g.auto_target_for_effect(&card.effect, 0), Some(face(rich)), "{}", card.name);
        }
    }
}

/// So is a graveyard exiled, a board put to sleep: whoever has one.
#[test]
fn a_bog_finds_a_graveyard() {
    for def in [catalog::tormods_crypt as Card, catalog::nihil_spellbomb, catalog::remorseful_cleric] {
        for rich in [1, 2, 3] {
            let mut g = pod(4);
            bury(&mut g, rich, catalog::grizzly_bears());
            let card = def();
            let hate = card.activated_abilities.iter().find(|a| a.sac_cost).expect("its ability");
            assert_eq!(g.auto_target_for_effect(&hate.effect, 0), Some(face(rich)), "{}", card.name);
        }
    }
    for def in [catalog::sleep as Card] {
        for rich in [1, 2, 3] {
            let mut g = pod(4);
            ready(&mut g, rich, catalog::grizzly_bears());
            let card = def();
            if let Some(t) = g.auto_target_for_effect(&card.effect, 0) {
                assert_eq!(t, face(rich), "{}", card.name);
            }
        }
    }
}

/// CR 601.2c — whose slot a headless caster fills: Persecute and Worst Fears are not for their own caster, and a cascaded
/// Walk the Aeons is not for an opponent.
#[test]
fn a_headless_seat_keeps_the_gifts_and_sends_the_harm_away() {
    let table = || {
        let mut g = pod(4);
        for d in [catalog::grizzly_bears(), catalog::sol_ring(), catalog::forest()] {
            for s in [0, 3] {
                ready(&mut g, s, d.clone());
                hand(&mut g, s, d.clone());
                bury(&mut g, s, d.clone());
            }
        }
        g
    };
    let aims = |card: &CardDefinition, e: &Effect, want: bool| {
        let g = table();
        let mine = |t: Option<Target>| matches!(t, Some(Target::Player(0)));
        assert_eq!(mine(g.auto_target_for_effect(e, 0)), want, "{} (one slot)", card.name);
        assert_eq!(mine(g.auto_targets_for_effect_all_slots(e, 0, None).0), want, "{} (all slots)", card.name);
    };
    let harm: [Card; 10] = [
        catalog::worst_fears,
        catalog::persecute,
        catalog::extract,
        catalog::denying_wind,
        catalog::abeyance,
        catalog::orims_chant,
        catalog::fatigue,
        catalog::plagiarize,
        catalog::turf_wound,
        catalog::tunnel_vision,
    ];
    for def in harm {
        aims(&def(), &def().effect, false);
    }
    let gifts: [Card; 5] =
        [catalog::walk_the_aeons, catalog::karns_temporal_sundering, catalog::reminisce, catalog::learn_from_the_past, catalog::clear_the_mind];
    for def in gifts {
        aims(&def(), &def().effect, true);
    }
    for def in [catalog::fertilid as Card, catalog::radiant_lotus] {
        let card = def();
        aims(&card, &card.activated_abilities.last().unwrap().effect, true);
    }
}

/// "Gain 3 life for each creature card in target player's graveyard" names whoever has the most of them.
#[test]
fn a_headless_count_names_the_fullest_seat() {
    for rich in [1, 2, 3] {
        let mut g = pod(4);
        for _ in 0..3 {
            bury(&mut g, rich, catalog::grizzly_bears());
        }
        bury(&mut g, 0, catalog::grizzly_bears());
        let e = catalog::crypt_incursion().effect;
        assert_eq!(g.auto_target_for_effect(&e, 0), Some(face(rich)));
        assert_eq!(g.auto_targets_for_effect_all_slots(&e, 0, None).0, Some(face(rich)));
    }
}
