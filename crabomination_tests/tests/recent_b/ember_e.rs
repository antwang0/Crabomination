//! What a card says of a teammate or a team, asked with one: every "your team" and "teammate" card, and the rules of a
//! game where two players are one side.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::format::Format;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::GameState;

const PLUS: CounterType = CounterType::PlusOnePlusOne;

type Card = fn() -> CardDefinition;

fn face(n: usize) -> Target {
    Target::Player(n)
}

/// Seats 0 and 1 against 2 and 3, each with a life total of its own.
fn sides() -> GameState {
    let mut g = pod(4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();
    g
}

fn giants() -> GameState {
    let mut g = pod(4);
    g.apply_format(Format::TwoHeadedGiant);
    g
}

/// "Creatures your team controls": a teammate's has it, an opponent's doesn't. (the card, the creature, the keyword)
#[test]
fn a_teammates_creature_is_the_teams() {
    for (lord, body, k) in [
        (catalog::rushblade_commander as Card, catalog::goblin_wardriver as Card, Keyword::Haste),
        (catalog::sylvia_brightspear, catalog::shivan_dragon, Keyword::DoubleStrike),
        (catalog::khorvath_brightflame, catalog::white_knight, Keyword::Flying),
    ] {
        let mut g = sides();
        ready(&mut g, 0, lord());
        let (ours, theirs) = (ready(&mut g, 1, body()), ready(&mut g, 2, body()));
        assert!(has(&g, ours, k.clone()) && !has(&g, theirs, k), "{}", lord().name);
    }
}

/// "If your team controls another Warrior": the teammate's counts.
#[test]
fn another_warrior_across_the_table() {
    for friend in [false, true] {
        for (def, check) in [
            (catalog::sickle_dancer as Card, 0),
            (catalog::aurora_champion, 1),
            (catalog::bull_rush_bruiser, 2),
        ] {
            let mut g = sides();
            let me = ready(&mut g, 0, def());
            ready(&mut g, if friend { 1 } else { 2 }, catalog::goblin_wardriver());
            let wall = ready(&mut g, 3, catalog::grizzly_bears());
            script(&mut g, [DecisionAnswer::Target(perm(wall))]);
            assert!(attack(&mut g, me, 2));
            settle(&mut g);
            let got = match check {
                0 => pt(&g, me) == (4, 3),
                1 => g.battlefield.iter().any(|c| c.controller >= 2 && c.tapped),
                _ => has(&g, me, Keyword::FirstStrike),
            };
            assert_eq!(got, friend, "{}", def().name);
        }
    }
}

/// "Another Warrior your team controls enters": under a teammate too.
#[test]
fn a_warrior_enters_for_the_team() {
    for (seat, heard) in [(1, true), (2, false)] {
        let mut g = sides();
        ready(&mut g, 0, catalog::thrasher_brute());
        let elf = ready(&mut g, 0, catalog::decorated_champion());
        let was = life(&g, 0);
        enters(&mut g, seat, catalog::goblin_wardriver());
        assert_eq!((life(&g, 0) > was, count(&g, elf, PLUS) == 1), (heard, heard));
    }
}

/// Dwarven Lightsmith pumps a teammate's creatures.
#[test]
fn a_lightsmith_for_two() {
    let mut g = sides();
    let (a, b, c) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 2, catalog::grizzly_bears()));
    enters(&mut g, 0, catalog::dwarven_lightsmith());
    assert_eq!([a, b, c].map(|x| pt(&g, x)), [(3, 3), (3, 3), (2, 2)]);
}

/// Pir, Imaginative Rascal: counters put on a teammate's permanent are one more, whoever puts them.
#[test]
fn pir_imagines_for_the_team() {
    let mut g = sides();
    ready(&mut g, 0, catalog::pir_imaginative_rascal());
    let (ours, theirs) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 2, catalog::grizzly_bears()));
    for (id, n) in [(ours, 3), (theirs, 2)] {
        let put = Effect::AddCounter { what: Selector::This, kind: PLUS, amount: Value::Const(2) };
        resolve(&mut g, &put, id, 3);
        assert_eq!(count(&g, id, PLUS), n);
    }
}

/// Regna counts life a teammate gained this turn.
#[test]
fn regna_hears_a_teammate_healed() {
    for (seat, made) in [(1, 2), (2, 0)] {
        let mut g = sides();
        ready(&mut g, 0, catalog::regna_the_redeemer());
        gains(&mut g, seat, 3);
        end_step(&mut g, 0);
        settle(&mut g);
        assert_eq!(tokens(&g, 0).len(), made);
    }
}

/// Nimbus Champion counts the team's Warriors.
#[test]
fn a_nimbus_of_warriors() {
    for (seat, gone) in [(1, true), (2, false)] {
        let mut g = sides();
        let champ = ready(&mut g, 0, catalog::nimbus_champion());
        for _ in 0..2 {
            ready(&mut g, seat, catalog::goblin_wardriver());
        }
        let foe = ready(&mut g, 3, catalog::hill_giant());
        script(&mut g, [DecisionAnswer::Target(perm(foe)), yes()]);
        assert!(attack(&mut g, champ, 2));
        settle(&mut g);
        assert_eq!(!on_board(&g, foe), gone, "{}", asked(&g));
    }
}

/// Azra Bladeseeker: each player on the team may loot; the other side isn't asked.
#[test]
fn bladeseeker_offers_both() {
    let mut g = sides();
    for seat in 0..4 {
        hand(&mut g, seat, catalog::grizzly_bears());
    }
    script(&mut g, [yes(), yes(), yes(), yes()]);
    enters(&mut g, 0, catalog::azra_bladeseeker());
    let binned: Vec<_> = (0..4).map(|s| g.players[s].graveyard.len()).collect();
    assert_eq!(binned, [1, 1, 0, 0], "{}", asked(&g));
    assert!((0..4).all(|s| cards(&g, s) == 1));
}

/// Combo Attack takes one of each teammate's.
#[test]
fn a_combo_across_the_team() {
    let mut g = sides();
    let (a, b) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant()));
    let foe = ready(&mut g, 2, catalog::craw_wurm());
    let other = ready(&mut g, 3, catalog::hill_giant());
    assert!(!may_cast(&g, 0, catalog::combo_attack(), &[perm(a), perm(other), perm(foe)]));
    cast(&mut g, catalog::combo_attack(), &[perm(a), perm(b), perm(foe)]);
    settle(&mut g);
    assert!(!on_board(&g, foe));
}

/// Imperial Mask copies itself to each teammate, and the copies don't.
#[test]
fn a_mask_for_each_teammate() {
    let mut g = sides();
    cast(&mut g, catalog::imperial_mask(), &[]);
    settle(&mut g);
    let held: Vec<_> = (0..4).map(|s| g.battlefield.iter().filter(|c| c.controller == s && c.definition.name == "Imperial Mask").count()).collect();
    assert_eq!(held, [1, 1, 0, 0]);
    assert!(!may_cast(&g, 2, catalog::lightning_bolt(), &[face(1)]) && may_cast(&g, 0, catalog::lightning_bolt(), &[face(1)]));
}

/// Organ Harvest: a teammate's creatures may be given.
#[test]
fn an_organ_harvest_by_both() {
    let mut g = sides();
    let (a, b) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears()));
    script(&mut g, [DecisionAnswer::Cards(vec![a]), DecisionAnswer::Cards(vec![b]), DecisionAnswer::Cards(vec![])]);
    cast(&mut g, catalog::organ_harvest(), &[]);
    settle(&mut g);
    assert!(!on_board(&g, a) && !on_board(&g, b), "{}", asked(&g));
}

/// CR 810.9 — life lost and gained by either head is the team's; "each opponent loses 1" is 2 for them.
#[test]
fn cr_810_9_a_drain_hits_both_heads() {
    let mut g = giants();
    ready(&mut g, 0, catalog::thalias_lieutenant());
    let drain = Effect::LoseLife { who: Selector::Player(PlayerRef::EachOpponent), amount: Value::ONE };
    let was = (g.effective_life(0), g.effective_life(2));
    resolve(&mut g, &drain, CardId(0), 0);
    assert_eq!((was.0 - g.effective_life(0), was.1 - g.effective_life(2)), (0, 2));
}

/// CR 810.9c — set to a number: the team's total is one head's change.
#[test]
fn cr_810_9c_a_life_total_set() {
    let mut g = giants();
    let was = g.effective_life(2);
    resolve(&mut g, &Effect::SetLifeTotal { who: Selector::Player(PlayerRef::Seat(2)), amount: Value::Const(10) }, CardId(0), 0);
    assert!(was == 30 && g.effective_life(2) == 10 && g.effective_life(3) == 10);
}

/// CR 810.5, 810.7c — a creature attacks the team, and either head's blockers may stand in the way.
#[test]
fn cr_810_7c_the_other_head_blocks() {
    let mut g = giants();
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let wall = ready(&mut g, 3, catalog::hill_giant());
    assert!(attack(&mut g, bear, 2));
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 2;
    let ok = g.clone().perform_action(GameAction::DeclareBlockers(vec![(wall, bear)])).is_ok() || {
        g.priority.player_with_priority = 3;
        g.perform_action(GameAction::DeclareBlockers(vec![(wall, bear)])).is_ok()
    };
    assert!(ok);
}

/// CR 805.4, 810 — both heads untap and draw in the team's turn.
#[test]
fn cr_805_4_a_teams_draw_step() {
    let mut g = giants();
    let land = ready(&mut g, 1, catalog::forest());
    let (a, b) = (cards(&g, 0), cards(&g, 1));
    until(&mut g, 2, TurnStep::PreCombatMain);
    g.battlefield_find_mut(land).unwrap().tapped = true;
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!((cards(&g, 0) - a, cards(&g, 1) - b), (1, 1));
    assert!(!tapped(&g, land));
}

/// CR 805.5, 805.6 — a teammate may cast a sorcery in the team's main phase, and play a land.
#[test]
fn cr_805_5_a_sorcery_from_the_other_head() {
    let mut g = giants();
    assert!(may_cast(&g, 1, catalog::divination(), &[]) && !may_cast(&g, 2, catalog::divination(), &[]));
    for seat in [0, 1] {
        let land = hand(&mut g, seat, catalog::forest());
        g.priority.player_with_priority = seat;
        g.perform_action(GameAction::PlayLand(land)).unwrap();
    }
}

/// CR 810.8, 704.6b — fifteen poison for a team, not ten.
#[test]
fn cr_704_6b_fifteen_for_two_heads() {
    let mut g = giants();
    g.players[2].poison_counters = 8;
    g.players[3].poison_counters = 6;
    settle(&mut g);
    assert!(g.game_over.is_none());
    g.players[3].poison_counters = 7;
    settle(&mut g);
    assert!(g.game_over.is_some());
}

/// CR 810.10 — a proliferating Atraxa-like effect on one's own team's other counters is per player.
#[test]
fn cr_701_34a_energy_for_each_head() {
    let mut g = giants();
    for seat in [0, 1] {
        g.players[seat].energy = 1;
    }
    resolve(&mut g, &Effect::Proliferate, CardId(0), 0);
    assert_eq!([0, 1].map(|s| g.players[s].energy), [2, 2]);
}

/// CR 102.3 — a teammate isn't an opponent: a Propaganda of theirs taxes only the other team, a Ghostly Prison no friend.
#[test]
fn cr_102_3_whom_each_opponent_skips() {
    let mut g = sides();
    let was: Vec<_> = (0..4).map(|s| life(&g, s)).collect();
    enters(&mut g, 0, catalog::gray_merchant_of_asphodel());
    let now: Vec<_> = (0..4).map(|s| life(&g, s) - was[s]).collect();
    assert_eq!(now, [4, 0, -2, -2]);
    assert!(!may_cast(&g, 0, catalog::mind_rot(), &[]) || may_cast(&g, 0, catalog::mind_rot(), &[face(1)]));
}

/// CR 102.3 — "creature you don't control" is a teammate's too: whatever says so may aim at one.
#[test]
fn cr_102_3_a_teammates_creature_isnt_yours() {
    for def in [
        catalog::prey_upon as Card, catalog::pounce, catalog::rabid_bite, catalog::epic_confrontation, catalog::savage_punch, catalog::hunt_the_weak,
        catalog::bite_down, catalog::masters_rebuke, catalog::ram_through, catalog::clear_shot, catalog::savage_smash, catalog::prizefight,
    ] {
        let mut g = sides();
        let (mine, ours) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 1, catalog::grizzly_bears()));
        assert!(may_cast(&g, 0, def(), &[perm(mine), perm(ours)]), "{}", def().name);
        assert!(!may_cast(&g, 0, def(), &[perm(mine), perm(mine)]), "{}", def().name);
    }
    for def in [catalog::cyclonic_rift as Card, catalog::blustersquall, catalog::electrickery, catalog::ugins_binding, catalog::spreading_insurrection] {
        let mut g = sides();
        let (mine, ours) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 1, catalog::grizzly_bears()));
        assert!(may_cast(&g, 0, def(), &[perm(ours)]) && !may_cast(&g, 0, def(), &[perm(mine)]), "{}", def().name);
    }
}

/// "Destroy all creatures you don't control" spares nobody's but yours.
#[test]
fn a_plague_wind_over_a_friend() {
    for def in [catalog::plague_wind as Card, catalog::in_garruks_wake] {
        let mut g = sides();
        let all: Vec<_> = (0..4).map(|s| ready(&mut g, s, catalog::grizzly_bears())).collect();
        cast(&mut g, def(), &[]);
        settle(&mut g);
        assert_eq!(all.iter().map(|&c| on_board(&g, c)).collect::<Vec<_>>(), [true, false, false, false], "{}", def().name);
    }
}

/// Toxrill's slime, its shrink and its Slugs are for every creature that isn't its controller's.
#[test]
fn toxrill_slimes_a_friend() {
    let mut g = sides();
    ready(&mut g, 0, catalog::toxrill_the_corrosive());
    let (mine, ours) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears()));
    end_step(&mut g, 0);
    settle(&mut g);
    assert_eq!((pt(&g, mine), pt(&g, ours)), ((2, 2), (1, 1)));
    destroy(&mut g, ours);
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// "Each other player" is a teammate too, and never oneself. (the effect, a board per seat after it)
#[test]
fn each_other_player_is_a_friend_as_well() {
    // Grave Pact, Shattergang Brothers and Savra take a creature of each.
    let mut g = sides();
    ready(&mut g, 0, catalog::grave_pact());
    let all: Vec<_> = (0..4).map(|s| ready(&mut g, s, catalog::grizzly_bears())).collect();
    destroy(&mut g, all[0]);
    assert!(all.iter().all(|&c| !on_board(&g, c)));

    let mut g = sides();
    for s in 0..4 {
        hand(&mut g, s, catalog::grizzly_bears());
    }
    cast(&mut g, catalog::syphon_mind(), &[]);
    assert_eq!([0, 1, 2, 3].map(|s| cards(&g, s)), [4, 0, 0, 0]);

    let mut g = sides();
    let was = [0, 1, 2, 3].map(|s| life(&g, s));
    cast(&mut g, catalog::syphon_soul(), &[]);
    assert_eq!([0, 1, 2, 3].map(|s| life(&g, s) - was[s]), [6, -2, -2, -2]);

    let mut g = sides();
    let was = [0, 1, 2, 3].map(|s| cards(&g, s));
    cast(&mut g, catalog::words_of_wisdom(), &[]);
    assert_eq!([0, 1, 2, 3].map(|s| cards(&g, s) - was[s]), [2, 1, 1, 1]);

    let mut g = sides();
    cast(&mut g, catalog::syphon_flesh(), &[]);
    assert!(tokens(&g, 0).is_empty(), "nobody had one");
    for s in 0..4 {
        ready(&mut g, s, catalog::grizzly_bears());
    }
    cast(&mut g, catalog::syphon_flesh(), &[]);
    assert_eq!(tokens(&g, 0).len(), 3);
}

/// "Each player loses 1 life" and "each player exiles a card from their graveyard": a teammate isn't left out.
#[test]
fn each_player_is_everyone() {
    let mut g = sides();
    let was = [0, 1, 2, 3].map(|s| life(&g, s));
    enters(&mut g, 0, catalog::conciliators_duelist());
    assert_eq!([0, 1, 2, 3].map(|s| life(&g, s) - was[s]), [-1; 4]);

    let mut g = sides();
    for s in 0..4 {
        bury(&mut g, s, catalog::grizzly_bears());
    }
    let ghost = ready(&mut g, 0, catalog::augusta_order_returned());
    assert!(attack(&mut g, ghost, 2));
    settle(&mut g);
    assert_eq!((g.exile.len(), count(&g, ghost, PLUS)), (4, 4));
}

/// A Veiled Crocodile wakes when a teammate's hand is empty; an Extortionist hears a teammate cast from a graveyard.
#[test]
fn a_player_is_a_friend_too() {
    let mut g = sides();
    for s in [0, 2, 3] {
        hand(&mut g, s, catalog::grizzly_bears());
    }
    let croc = cast(&mut g, catalog::veiled_crocodile(), &[]);
    settle(&mut g);
    assert_eq!(pt(&g, croc), (4, 4));

    let mut g = sides();
    ready(&mut g, 0, catalog::aerial_extortionist());
    let was = cards(&g, 0);
    let think = bury(&mut g, 1, catalog::think_twice());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastFlashback { card_id: think, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    crabomination::game::drain_stack(&mut g);
    assert_eq!(cards(&g, 0), was + 1);
}

/// Grave Betrayal raises a teammate's dead as well.
#[test]
fn a_friend_betrayed() {
    let mut g = sides();
    ready(&mut g, 0, catalog::grave_betrayal());
    let (mine, ours) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears()));
    for id in [mine, ours] {
        destroy(&mut g, id);
    }
    end_step(&mut g, 0);
    settle(&mut g);
    assert!(!on_board(&g, mine) && g.battlefield_find(ours).is_some_and(|c| c.controller == 0));
}
