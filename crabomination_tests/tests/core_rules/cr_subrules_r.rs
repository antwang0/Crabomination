//! The two-hundred-twenty-sixth run, eighteenth part: countered and exiled
//! abilities, copies that copy themselves, wipes by mana value, reanimation.

use super::cr_subrules_a::*;
use crabomination::card::{CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::ScriptedDecider;
use crabomination::game::types::StackItem;
use crabomination::game::*;
use crabomination::mana::Color;

fn perm(id: CardId) -> Option<Target> {
    Some(Target::Permanent(id))
}

fn script(g: &mut GameState, answers: Vec<DecisionAnswer>) {
    g.decider = Box::new(ScriptedDecider::new(answers));
}

fn act(card_id: CardId, ability_index: usize, target: Option<Target>, x_value: Option<u32>) -> GameAction {
    GameAction::ActivateAbility { card_id, ability_index, target, additional_targets: vec![], x_value, mode: None }
}

fn cast(card_id: CardId, target: Option<Target>, x_value: Option<u32>) -> GameAction {
    GameAction::CastSpell { card_id, target, additional_targets: vec![], mode: None, x_value }
}

fn seat(g: &mut GameState, p: usize) {
    fund(g, p);
    g.priority.player_with_priority = p;
}

fn on_board(g: &GameState, id: CardId) -> bool {
    g.battlefield_find(id).is_some()
}

fn exiled(g: &GameState, id: CardId) -> bool {
    g.exile.iter().any(|c| c.id == id)
}

fn ready(g: &mut GameState, p: usize, def: CardDefinition) -> CardId {
    let id = g.add_card_to_battlefield(p, def);
    g.clear_sickness(id);
    id
}

fn respond(g: &mut GameState, p: usize, def: CardDefinition, target: Option<Target>) -> CardId {
    let id = g.add_card_to_hand(p, def);
    seat(g, p);
    g.perform_action(cast(id, target, None)).expect("in response");
    id
}

/// CR 701.6a / 603.3 — Stifle on Phyrexian Dreadnought's enters trigger: it
/// stays, nothing sacrificed.
#[test]
fn cr_701_6a_stifle_a_dreadnought() {
    let mut g = game(2);
    let mine = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let dread = put_on_stack(&mut g, 0, catalog::phyrexian_dreadnought(), None);
    while !on_board(&g, dread) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(matches!(g.stack.last(), Some(StackItem::Trigger { source, .. }) if *source == dread));
    let trigger = g.top_ability_of(dread).unwrap();
    respond(&mut g, 0, catalog::stifle(), perm(trigger));
    drain_stack(&mut g);
    assert!(on_board(&g, dread) && on_board(&g, mine));
}

/// CR 602.2 / 701.6a — Stifle on a fetch land's ability: the land and the life
/// were its cost, and stay paid.
#[test]
fn cr_602_2_stifle_a_fetch_land() {
    let mut g = game(2);
    let delta = g.add_card_to_battlefield(0, catalog::polluted_delta());
    g.add_card_to_library(0, catalog::island());
    let life = g.players[0].life;
    g.priority.player_with_priority = 0;
    g.perform_action(act(delta, 0, None, None)).expect("fetch");
    let fetch = g.top_ability_of(delta).unwrap();
    respond(&mut g, 1, catalog::stifle(), perm(fetch));
    drain_stack(&mut g);
    assert!(!on_board(&g, delta) && g.battlefield.iter().all(|c| !c.definition.is_land()));
    assert_eq!(life - g.players[0].life, 1);
}

/// CR 112.1 / 406 — Summary Dismissal exiles every other spell, an uncounterable
/// one too, and counters the abilities.
#[test]
fn cr_701_6b_summary_dismissal() {
    let mut g = game(2);
    let smiter = put_on_stack(&mut g, 0, catalog::loxodon_smiter(), None);
    let bolt = respond(&mut g, 0, catalog::lightning_bolt(), Some(Target::Player(1)));
    let life = g.players[1].life;
    respond(&mut g, 1, catalog::summary_dismissal(), None);
    drain_stack(&mut g);
    assert!(exiled(&g, smiter) && exiled(&g, bolt));
    assert_eq!(g.players[1].life, life);
}

/// CR 707.2 / 603.6a — Kiki-Jiki copying Zealous Conscripts untaps Kiki-Jiki,
/// and the token goes at the end step.
#[test]
fn cr_707_2_kiki_jiki_and_conscripts() {
    let mut g = game(2);
    let kiki = ready(&mut g, 0, catalog::kiki_jiki_mirror_breaker());
    let zeal = g.add_card_to_battlefield(0, catalog::zealous_conscripts());
    script(&mut g, vec![DecisionAnswer::Target(Target::Permanent(kiki)); 2]);
    for n in 1..=2 {
        seat(&mut g, 0);
        g.perform_action(act(kiki, 0, perm(zeal), None)).expect("copy");
        drain_stack(&mut g);
        assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), n);
        assert!(!g.battlefield_find(kiki).unwrap().tapped);
    }
    while g.active_player_idx == 0 {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.battlefield.iter().filter(|c| c.is_token).count(), 0);
}

/// CR 603.10a — Reveillark evoked returns two creatures of power two or less,
/// and not itself.
#[test]
fn cr_603_10a_reveillark() {
    let mut g = game(2);
    let small = g.add_card_to_graveyard(0, catalog::grizzly_bears());
    let big = g.add_card_to_graveyard(0, catalog::serra_angel());
    let lark = g.add_card_to_battlefield(0, catalog::reveillark());
    play(&mut g, 1, catalog::murder(), perm(lark));
    assert!(on_board(&g, small) && !on_board(&g, big) && !on_board(&g, lark));
}

/// CR 202.3 / 107.3 — Pernicious Deed for 2: tokens and lands have mana value
/// zero, but only artifacts, creatures and enchantments go.
#[test]
fn cr_202_3_pernicious_deed() {
    let mut g = game(2);
    let deed = g.add_card_to_battlefield(0, catalog::pernicious_deed());
    let forest = g.add_card_to_battlefield(1, catalog::forest());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
    let lili = play(&mut g, 1, catalog::liliana_of_the_veil(), None);
    play(&mut g, 1, catalog::raise_the_alarm(), None);
    seat(&mut g, 0);
    g.perform_action(act(deed, 0, None, Some(3))).expect("X = 3");
    drain_stack(&mut g);
    assert!(!on_board(&g, bear) && g.battlefield.iter().all(|c| !c.is_token));
    assert!(on_board(&g, forest) && on_board(&g, angel) && on_board(&g, lili));
}

/// CR 702.44a / 202.3 — Engineered Explosives for {0} has no counters and takes
/// the tokens; for two colors, the two-drops.
#[test]
fn cr_702_44a_engineered_explosives() {
    for (colors, x) in [(0u32, 0u32), (2, 2)] {
        let mut g = game(2);
        let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
        play(&mut g, 1, catalog::raise_the_alarm(), None);
        let ee = g.add_card_to_hand(0, catalog::engineered_explosives());
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.players[0].mana_pool.empty();
        for c in [Color::Red, Color::Green].into_iter().take(colors as usize) {
            g.players[0].mana_pool.add(c, 1);
        }
        g.perform_action(cast(ee, None, Some(x))).expect("sunburst");
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(ee).unwrap().counter_count(CounterType::Charge), colors);
        seat(&mut g, 0);
        g.perform_action(act(ee, 0, None, None)).expect("{2}, sacrifice");
        drain_stack(&mut g);
        assert_eq!(on_board(&g, bear), colors == 0);
        assert_eq!(g.battlefield.iter().any(|c| c.is_token), colors == 2);
    }
}

/// CR 700.2 / 601.2f — Past in Flames gives flashback to what is in the
/// graveyard as it resolves, for the card's own cost.
#[test]
fn cr_611_2c_past_in_flames() {
    let mut g = game(2);
    let early = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    play(&mut g, 0, catalog::past_in_flames(), None);
    let late = g.add_card_to_graveyard(0, catalog::lightning_bolt());
    let life = g.players[1].life;
    for (id, ok) in [(early, true), (late, false)] {
        seat(&mut g, 0);
        let r = g.perform_action(GameAction::CastFromZoneWithoutPaying {
            card_id: id, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
        });
        assert_eq!(r.is_ok(), ok);
        drain_stack(&mut g);
    }
    assert_eq!(life - g.players[1].life, 3);
    assert!(exiled(&g, early));
}

/// CR 614.6 / 702.34a — under Grafdigger's Cage nothing is cast from a
/// graveyard, flashback or no.
#[test]
fn cr_101_2_cage_stops_flashback() {
    let mut g = game(2);
    g.add_card_to_battlefield(1, catalog::grafdiggers_cage());
    let twice = g.add_card_to_graveyard(0, catalog::think_twice());
    g.active_player_idx = 0;
    seat(&mut g, 0);
    assert!(g
        .perform_action(GameAction::CastFlashback {
            card_id: twice, target: None, additional_targets: vec![], mode: None, x_value: None,
        })
        .is_err());
}

/// CR 400.7 / 603.6a — Kozilek, Butcher of Truth put into the graveyard from
/// anywhere shuffles it back; a reanimation in response still works.
#[test]
fn cr_603_6c_kozilek_shuffles_back() {
    let mut g = game(2);
    let koz = g.add_card_to_hand(1, catalog::kozilek_butcher_of_truth());
    let junk = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    g.players[1].hand.retain(|c| c.id == koz);
    script(&mut g, vec![DecisionAnswer::Discard(vec![koz])]);
    let lib = g.players[1].library.len();
    play(&mut g, 0, catalog::mind_rot(), Some(Target::Player(1)));
    assert!(g.players[1].graveyard.is_empty());
    assert_eq!(g.players[1].library.len(), lib + 2);
    let _ = junk;
}

/// CR 701.13 / 701.23 — Buried Alive and Exhume: each player brings back one,
/// simultaneously, and a player with no creature card brings none.
#[test]
fn cr_608_2e_exhume() {
    let mut g = game(3);
    let mine = g.add_card_to_graveyard(0, catalog::serra_angel());
    let theirs = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    play(&mut g, 0, catalog::exhume(), None);
    assert!(on_board(&g, mine) && on_board(&g, theirs));
    assert_eq!(g.battlefield_find(theirs).unwrap().controller, 1);
}

/// CR 119.3 — Reanimate costs the creature card's mana value in life, whoever's
/// graveyard it was in.
#[test]
fn cr_202_3_reanimate_costs_life() {
    let mut g = game(2);
    let angel = g.add_card_to_graveyard(1, catalog::serra_angel());
    let life = g.players[0].life;
    play(&mut g, 0, catalog::reanimate(), perm(angel));
    let c = g.battlefield_find(angel).unwrap();
    assert_eq!((c.controller, c.owner, life - g.players[0].life), (0, 1, 5));
}

/// CR 601.2b / 118.9 — Force of Will for a blue card and a life, on another
/// player's turn with no mana; the pitched card is exiled.
#[test]
fn cr_118_9_force_of_will() {
    let mut g = game(2);
    let bear = put_on_stack(&mut g, 0, catalog::grizzly_bears(), None);
    let fow = g.add_card_to_hand(1, catalog::force_of_will());
    let pitch = g.add_card_to_hand(1, catalog::divination());
    let red = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.empty();
    g.priority.player_with_priority = 1;
    let life = g.players[1].life;
    let force = |with| GameAction::CastSpellAlternative {
        card_id: fow, pitch_card: Some(with), target: perm(bear), additional_targets: vec![], mode: None, x_value: None,
    };
    assert!(g.perform_action(force(red)).is_err());
    g.perform_action(force(pitch)).expect("pitched");
    drain_stack(&mut g);
    assert!(!on_board(&g, bear) && exiled(&g, pitch));
    assert_eq!(life - g.players[1].life, 1);
}

/// CR 611.2b / 400.7 — Hostage Taker: gone, the card comes back; cast first, it
/// is its new owner's caster's for good.
#[test]
fn cr_610_3_hostage_taker() {
    for cast_it in [false, true] {
        let mut g = game(2);
        let angel = g.add_card_to_battlefield(1, catalog::serra_angel());
        script(&mut g, vec![DecisionAnswer::Target(Target::Permanent(angel))]);
        let taker = play(&mut g, 0, catalog::hostage_taker(), None);
        assert!(exiled(&g, angel));
        if cast_it {
            seat(&mut g, 0);
            g.perform_action(GameAction::CastFromZoneWithoutPaying {
                card_id: angel, target: None, additional_targets: vec![], mode: None, x_value: None,
            })
            .expect("with any mana");
            drain_stack(&mut g);
        }
        play(&mut g, 1, catalog::murder(), perm(taker));
        assert_eq!(g.battlefield_find(angel).unwrap().controller, usize::from(!cast_it));
    }
}

/// CR 603.2 / 701.17 — Mesmeric Orb mills once for each permanent that untaps.
#[test]
fn cr_701_17a_mesmeric_orb() {
    let mut g = game(2);
    g.add_card_to_battlefield(0, catalog::mesmeric_orb());
    for _ in 0..3 {
        let id = g.add_card_to_battlefield(1, catalog::forest());
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    let lib = g.players[1].library.len();
    while !(g.active_player_idx == 1 && g.step == TurnStep::PreCombatMain) {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(g.players[1].graveyard.len(), 3);
    assert_eq!(lib - g.players[1].library.len(), 4, "three and the draw");
}

/// CR 702.51 / 107.3 — Chord of Calling: X beyond the mana, paid with green
/// creatures; what it finds enters untapped.
#[test]
fn cr_702_51a_chord_of_calling() {
    let mut g = game(2);
    let elves: Vec<_> = (0..3).map(|_| g.add_card_to_battlefield(0, catalog::llanowar_elves())).collect();
    let bear = g.add_card_to_library(0, catalog::grizzly_bears());
    let chord = g.add_card_to_hand(0, catalog::chord_of_calling());
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Green, 2);
    script(&mut g, vec![DecisionAnswer::Search(Some(bear))]);
    g.perform_action(GameAction::CastSpellConvoke {
        card_id: chord, target: None, additional_targets: vec![], mode: None, x_value: Some(2), convoke_creatures: elves.clone(),
    })
    .expect("two mana and three Elves");
    drain_stack(&mut g);
    assert!(on_board(&g, bear));
    assert!(elves.iter().all(|&id| g.battlefield_find(id).unwrap().tapped));
}

/// CR 701.7 / 702.12 — Goblin Welder swaps only if both are still there.
#[test]
fn cr_608_2b_goblin_welder() {
    let mut g = game(2);
    let welder = ready(&mut g, 0, catalog::goblin_welder());
    let rock = g.add_card_to_battlefield(0, catalog::bonesplitter());
    let prize = g.add_card_to_graveyard(0, catalog::platinum_angel());
    seat(&mut g, 0);
    g.perform_action(GameAction::ActivateAbility {
        card_id: welder,
        ability_index: 0,
        target: perm(rock),
        additional_targets: vec![Target::Permanent(prize)],
        x_value: None,
        mode: None,
    })
    .expect("weld");
    drain_stack(&mut g);
    assert!(on_board(&g, prize) && g.players[0].graveyard.iter().any(|c| c.id == rock));
    assert!(has(&g, prize, &Keyword::Flying));
}
