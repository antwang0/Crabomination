//! Cards no test had ever played: names `a` to `r`, second part.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

const FOE: Target = Target::Player(1);
const ME: Target = Target::Player(0);
const PLUS: CounterType = CounterType::PlusOnePlusOne;

fn picks(ids: &[CardId]) -> DecisionAnswer {
    DecisionAnswer::Cards(ids.to_vec())
}

fn on(id: CardId) -> DecisionAnswer {
    DecisionAnswer::Target(perm(id))
}

fn flip(g: &mut GameState, id: CardId) {
    let mut ev = vec![];
    g.transform_permanent(id, &mut ev);
    g.dispatch_triggers_for_events(&ev);
    drain_stack(g);
}

fn back(g: &mut GameState, def: CardDefinition) -> CardId {
    let id = ready(g, 0, def);
    flip(g, id);
    g.clear_sickness(id);
    id
}

fn graves(g: &GameState, seat: usize) -> usize {
    g.players[seat].graveyard.len()
}

fn hurt(g: &GameState, id: CardId) -> u32 {
    g.battlefield_find(id).unwrap().damage
}

fn fresh(g: &mut GameState, id: CardId) {
    g.clear_sickness(id);
    g.battlefield_find_mut(id).unwrap().tapped = false;
}

/// The ability on top of the stack, as a target.
fn top_ability(g: &GameState) -> Target {
    use crabomination::game::types::StackItem;
    match g.stack.last() {
        Some(StackItem::Trigger { ability_id, .. }) => perm(CardId(*ability_id)),
        _ => panic!("no ability"),
    }
}

fn combat_begins(g: &mut GameState) {
    begin(g, 0, TurnStep::BeginCombat);
}

fn conjured(g: &GameState, seat: usize, name: &str) -> usize {
    g.players[seat].hand.iter().filter(|c| c.definition.name == name).count()
}

#[test]
fn emerald_collector() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::emerald_collector());
    draws(&mut g, 0, 2);
    assert_eq!(conjured(&g, 0, "Mox Emerald"), 0);
    draws(&mut g, 0, 2);
    assert_eq!(conjured(&g, 0, "Mox Emerald"), 1);
    assert!(activate(&mut g, id, 0, &[]) && pt(&g, id) == (4, 4));
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Upkeep);
    draws(&mut g, 0, 4);
    assert!(conjured(&g, 0, "Mox Emerald") <= 1);
}

#[test]
fn old_one_eye() {
    let mut g = pod(2);
    let id = bury(&mut g, 0, catalog::old_one_eye());
    let two = [0; 2].map(|_| hand(&mut g, 0, catalog::island()));
    let mut h = g.clone();
    script(&mut g, [yes(), DecisionAnswer::Discard(two.to_vec())]);
    begin(&mut g, 0, TurnStep::PreCombatMain);
    assert!(in_hand(&g, 0, id) && cards(&g, 0) == 1, "{}", asked(&g));
    // One card isn't two.
    h.players[0].hand.pop();
    script(&mut h, [yes()]);
    begin(&mut h, 0, TurnStep::PreCombatMain);
    assert!(in_graveyard(&h, 0, id));
}

#[test]
fn restless_ridgeline() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::restless_ridgeline()), ready(&mut g, 0, catalog::grizzly_bears()));
    let last = g.battlefield_find(id).unwrap().definition.activated_abilities.len() - 1;
    assert!(activate(&mut g, id, last, &[]) && pt(&g, id) == (3, 4));
    assert!(attack_all(&mut g, &[(id, 1), (bear, 1)]));
    assert!(pt(&g, bear) == (4, 2) && !tapped(&g, bear) && tapped(&g, id));
}

/// From the graveyard, however many got through, once a batch.
#[test]
fn pyrewild_shaman() {
    let mut g = pod(3);
    let id = bury(&mut g, 0, catalog::pyrewild_shaman());
    let bears = [0; 2].map(|_| ready(&mut g, 0, catalog::grizzly_bears()));
    for _ in 0..3 {
        ready(&mut g, 0, catalog::mountain());
    }
    script(&mut g, [yes()]);
    fight_out(&mut g, &[(bears[0], 1), (bears[1], 1)], &[]);
    assert!(in_hand(&g, 0, id), "{}", asked(&g));
}

/// CR 601.3f / 603.7: cast when a sorcery couldn't have been, it is gone at the next cleanup.
#[test]
fn armor_of_thorns() {
    for at_instant_speed in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        if at_instant_speed {
            g.step = TurnStep::BeginCombat;
        }
        let id = cast(&mut g, catalog::armor_of_thorns(), &[perm(bear)]);
        assert_eq!(pt(&g, bear), (4, 4));
        until(&mut g, 1, TurnStep::Upkeep);
        assert_eq!(on_board(&g, id), !at_instant_speed);
    }
    let mut g = pod(2);
    let rat = ready(&mut g, 0, catalog::carnophage());
    assert!(!legal(&g, catalog::armor_of_thorns(), &[perm(rat)]));
    let _ = &mut g;
}

#[test]
fn ozox_and_jumblebones() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::ozox_the_clattering_king());
    destroy(&mut g, id);
    let bones = tokens(&g, 0)[0];
    assert_eq!((name(&g, bones), pt(&g, bones)), ("Jumblebones", (2, 1)));
    cast_by(&mut g, 1, catalog::unsummon(), &[perm(bones)]);
    assert!(in_hand(&g, 0, id));
}

#[test]
fn festering_wound() {
    let mut g = pod(2);
    let foe = ready(&mut g, 1, catalog::grizzly_bears());
    let id = cast(&mut g, catalog::festering_wound(), &[perm(foe)]);
    for _ in 0..2 {
        script(&mut g, [yes()]);
        upkeep(&mut g, 0);
    }
    assert_eq!((count(&g, id, CounterType::Infection), life(&g, 0)), (2, 20));
    upkeep(&mut g, 1);
    assert_eq!(life(&g, 1), 18);
}

#[test]
fn cait_sith() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::cait_sith_fortune_teller());
    let giant = on_top(&mut g, 0, catalog::hill_giant());
    script(&mut g, [DecisionAnswer::ScryOrder { kept_top: vec![giant], bottom: vec![] }]);
    combat_begins(&mut g);
    assert!(exiled(&g, giant) && pt(&g, id) == (7, 3), "{}", asked(&g));
    g.step = TurnStep::PostCombatMain;
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFromZoneWithoutPaying { card_id: giant, target: None, additional_targets: vec![], mode: None, x_value: None })
        .or_else(|_| g.perform_action(GameAction::CastSpell { card_id: giant, target: None, additional_targets: vec![], mode: None, x_value: None }))
        .unwrap();
}

#[test]
fn lost_in_memories() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    cast(&mut g, catalog::lost_in_memories(), &[perm(bear)]);
    fight_out(&mut g, &[(bear, 1)], &[]);
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 17);
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFlashback { card_id: bolt, target: Some(FOE), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(life(&g, 1) == 14 && exiled(&g, bolt));
}

#[test]
fn march_of_wretched_sorrow() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let id = hand(&mut g, 0, catalog::march_of_wretched_sorrow());
    assert!(cast_x(&mut g, id, &[perm(wurm)], Some(4), None));
    settle(&mut g);
    assert!(!on_board(&g, wurm) && life(&g, 0) == 24);
}

#[test]
fn memorial_to_unity() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::memorial_to_unity());
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [picks(&[bear])]);
    assert!(activate(&mut g, id, 1, &[]) && in_hand(&g, 0, bear) && in_graveyard(&g, 0, id));
}

/// "When you do": the tap is a trigger of its own, and it lasts one untap step.
#[test]
fn imoen_wily_trickster() {
    let mut g = pod(2);
    let (id, foe) = (ready(&mut g, 0, catalog::imoen_wily_trickster()), ready(&mut g, 1, catalog::craw_wurm()));
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    script(&mut g, [picks(&[bolt])]);
    fight_out(&mut g, &[(id, 1)], &[]);
    drain_stack(&mut g);
    assert!(exiled(&g, bolt) && tapped(&g, foe), "{}", asked(&g));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, foe));
}

/// Threshold gives a second trigger, not a bigger one.
#[test]
fn chlorophant() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::chlorophant());
    script(&mut g, [yes(), yes()]);
    upkeep(&mut g, 0);
    assert_eq!(count(&g, id, PLUS), 1);
    for _ in 0..7 {
        bury(&mut g, 0, catalog::island());
    }
    script(&mut g, [yes(), yes()]);
    upkeep(&mut g, 0);
    assert_eq!(count(&g, id, PLUS), 3, "{}", asked(&g));
}

#[test]
fn coveted_prize() {
    let mut g = pod(2);
    for def in [catalog::savannah_lions(), catalog::soul_warden(), catalog::carnophage()] {
        ready(&mut g, 0, def);
    }
    let want = g.add_card_to_library(0, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Search(Some(want))]);
    cast(&mut g, catalog::coveted_prize(), &[]);
    assert!(in_hand(&g, 0, want), "{}", asked(&g));
}

#[test]
fn primal_growth() {
    let mut g = pod(2);
    let fodder = ready(&mut g, 0, catalog::memnite());
    let lands = |g: &GameState| g.battlefield.iter().filter(|c| c.controller == 0 && c.definition.is_land()).count();
    cast(&mut g, catalog::primal_growth(), &[]);
    assert_eq!(lands(&g), 1);
    let card_id = hand(&mut g, 0, catalog::primal_growth());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellKicked { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(lands(&g), 3);
    assert!(!on_board(&g, fodder));
}

#[test]
fn nyami() {
    for (def, stays) in [(catalog::craw_wurm(), true), (catalog::lightning_bolt(), false)] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, catalog::nyami_class_mother_ship());
        let crew = ready(&mut g, 0, catalog::hill_giant());
        g.perform_action(GameAction::Crew { vehicle: id, crew_creatures: vec![crew] }).unwrap();
        drain_stack(&mut g);
        let top = on_top(&mut g, 0, def);
        script(&mut g, [yes()]);
        fight_out(&mut g, &[(id, 1)], &[]);
        drain_stack(&mut g);
        assert_eq!((on_board(&g, top), in_hand(&g, 0, top)), (stays, !stays), "{}", asked(&g));
    }
}

#[test]
fn killmonger() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::killmonger_ruthless_usurper());
    let [ring, vault] = [catalog::sol_ring(), catalog::mana_vault()].map(|d| ready(&mut g, 2, d));
    ready(&mut g, 1, catalog::sol_ring());
    assert!(attack(&mut g, id, 2) && pt(&g, id) == (5, 3));
    combat(&mut g);
    drain_stack(&mut g);
    assert!(on_board(&g, vault) != on_board(&g, ring));
    assert_eq!((life(&g, 2), tokens(&g, 0).len()), (15, 1));
}

/// Dragons: a tax on spells aimed at you or yours, and on no others.
#[test]
fn monastery_siege() {
    let mut g = pod(3);
    script(&mut g, [DecisionAnswer::Mode(1)]);
    cast(&mut g, catalog::monastery_siege(), &[]);
    let (mine, other) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 2, catalog::grizzly_bears()));
    let can = |g: &GameState, at: Target, extra: u32| {
        let mut g = g.clone();
        let card_id = hand(&mut g, 1, catalog::lightning_bolt());
        g.players[1].mana_pool.add(Color::Red, 1);
        g.players[1].mana_pool.add_colorless(extra);
        g.priority.player_with_priority = 1;
        g.perform_action(GameAction::CastSpell { card_id, target: Some(at), additional_targets: vec![], mode: None, x_value: None }).is_ok()
    };
    assert!(!can(&g, perm(mine), 0) && !can(&g, ME, 1) && can(&g, ME, 2) && can(&g, perm(mine), 2));
    assert!(can(&g, perm(other), 0));
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Mode(0)]);
    cast(&mut g, catalog::monastery_siege(), &[]);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!((cards(&g, 0), graves(&g, 0)), (1, 1));
}

#[test]
fn mothlight_processionist() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mothlight_processionist());
    enters(&mut g, 0, catalog::propaganda());
    assert_eq!(conjured(&g, 0, "Mothlight Processionist"), 1);
    hand(&mut g, 0, catalog::island());
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!((conjured(&g, 0, "Mothlight Processionist"), cards(&g, 0)), (0, 1));
}

#[test]
fn phyrexian_scrapyard() {
    let mut g = pod(2);
    let ids = [0; 3].map(|_| ready(&mut g, 0, catalog::phyrexian_scrapyard()));
    hand(&mut g, 0, catalog::island());
    assert!(activate(&mut g.clone(), ids[0], 1, &[]));
    assert!(activate(&mut g, ids[0], 2, &[]));
    assert_eq!((named(&g, "Soul of New Phyrexia"), named(&g, "Phyrexian Scrapyard")), (1, 0));
}

#[test]
fn exalted_flamer() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::exalted_flamer_of_tzeentch());
    let bolt = bury(&mut g, 0, catalog::opt());
    bury(&mut g, 0, catalog::grizzly_bears());
    upkeep(&mut g, 0);
    assert!(in_hand(&g, 0, bolt) && cards(&g, 0) == 1);
    g.step = TurnStep::PreCombatMain;
    assert!(cast_x(&mut g, bolt, &[], None, None));
    assert_eq!([1, 2].map(|s| life(&g, s)), [19; 2]);
}

/// Celebration counts the turn's nonland permanents, tokens too.
#[test]
fn bespoke_battlegarb() {
    let mut g = pod(2);
    let id = enters(&mut g, 0, catalog::bespoke_battlegarb());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    combat_begins(&mut g);
    assert_eq!(pt(&g, bear), (2, 2));
    enters(&mut g, 0, catalog::memnite());
    script(&mut g, [on(bear)]);
    combat_begins(&mut g);
    assert_eq!(pt(&g, bear), (4, 2), "{}", asked(&g));
    assert_eq!(g.battlefield_find(id).unwrap().attached_to, Some(bear));
}

/// Alora sends it home at the end of the turn, and only then is anyone paid.
#[test]
fn aloras() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::alora_cheerful_thief());
    let (bear, foe) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm()));
    script(&mut g, [on(bear), picks(&[foe])]);
    assert!(attack_all(&mut g, &[(id, 1), (bear, 1)]));
    assert!(!block(&mut g.clone(), &[(foe, bear)]) && block(&mut g.clone(), &[(foe, id)]));
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, bear) && pt(&g, foe) == (5, 4), "{}", asked(&g));
    let mut g = pod(2);
    ready(&mut g, 0, catalog::alora_cheerful_mastermind());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1));
    destroy(&mut g, bear);
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, bear) && tokens(&g, 0).is_empty());
}

#[test]
fn heroes_hangout() {
    let mut g = pod(2);
    let (land, bolt) = (on_top(&mut g, 0, catalog::forest()), on_top(&mut g, 0, catalog::lightning_bolt()));
    let id = hand(&mut g, 0, catalog::heroes_hangout());
    script(&mut g, [picks(&[land])]);
    assert!(cast_x(&mut g, id, &[], None, Some(0)));
    assert!(exiled(&g, land) && exiled(&g, bolt));
    assert!(g.clone().perform_action(GameAction::PlayLand(land)).is_ok(), "{}", asked(&g));
    let act = GameAction::CastSpell { card_id: bolt, target: Some(FOE), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(act).is_err());
}

#[test]
fn effie() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::effie_fast_learner());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let seek = g.add_card_to_library(0, catalog::effie_fast_learner());
    begin(&mut g, 0, TurnStep::PostCombatMain);
    assert_eq!(count(&g, id, PLUS), 0);
    for c in [id, bear] {
        g.battlefield_find_mut(c).unwrap().tapped = true;
    }
    begin(&mut g, 0, TurnStep::PostCombatMain);
    assert_eq!([id, bear].map(|c| count(&g, c, PLUS)), [1, 1]);
    assert!(!in_hand(&g, 0, seek));
}

#[test]
fn overcooked() {
    let mut g = pod(2);
    enters(&mut g, 0, catalog::overcooked());
    gains(&mut g, 1, 3);
    assert_eq!(life(&g, 1), 20);
    end_step(&mut g, 0);
    assert_eq!((named(&g, "Food"), named(&g, "Food Fight")), (1, 0));
    end_step(&mut g, 0);
    assert_eq!((named(&g, "Food"), named(&g, "Food Fight")), (1, 1));
}

#[test]
fn eager_flameguide() {
    let mut g = pod(2);
    let id = enters(&mut g, 0, catalog::eager_flameguide());
    let play = |g: &mut GameState, card_id| g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).is_ok();
    let (ring, thing) = (hand(&mut g, 0, catalog::sol_ring()), hand(&mut g, 0, catalog::memnite()));
    assert!(!play(&mut g, ring) && play(&mut g, thing));
    drain_stack(&mut g);
    let (bear, bolt) = (on_top(&mut g, 0, catalog::grizzly_bears()), on_top(&mut g, 0, catalog::sol_ring()));
    destroy(&mut g, id);
    flood(&mut g, 0);
    assert!(exiled(&g, bear) && exiled(&g, bolt));
    assert!(!play(&mut g, bolt) && play(&mut g, bear));
}

#[test]
fn cabaretti_ascendancy() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::cabaretti_ascendancy());
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [picks(&[bear])]);
    upkeep(&mut g, 0);
    assert!(in_hand(&g, 0, bear), "{}", asked(&g));
    let bolt = on_top(&mut g, 0, catalog::lightning_bolt());
    script(&mut g, [DecisionAnswer::Search(None), yes()]);
    upkeep(&mut g, 0);
    assert_eq!(g.players[0].library.last().unwrap().id, bolt, "{}", asked(&g));
}

/// "For each player who discarded a card this turn": players, not cards.
#[test]
fn azula_ruthless_firebender() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::azula_ruthless_firebender());
    for seat in [0, 1] {
        for _ in 0..3 {
            hand(&mut g, seat, catalog::island());
        }
    }
    cast(&mut g, catalog::mind_rot(), &[FOE]);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, id, 1));
    assert_eq!(g.players[0].experience, 2, "{}", asked(&g));
    assert!(activate(&mut g, id, 0, &[]) && pt(&g, id) == (5, 5) && has(&g, id, Keyword::Menace));
}

#[test]
fn hunted_by_the_family() {
    let mut g = pod(3);
    let (wurm, angel) = (ready(&mut g, 1, catalog::craw_wurm()), ready(&mut g, 2, catalog::serra_angel()));
    script(&mut g, [DecisionAnswer::Amount(0), DecisionAnswer::Amount(1)]);
    cast(&mut g, catalog::hunted_by_the_family(), &[perm(wurm), perm(angel)]);
    assert_eq!(pt(&g, wurm), (1, 1), "{}", asked(&g));
    assert!(flying(&g, angel) && of_name(&g, "Serra Angel").len() == 2 && tokens(&g, 0).len() == 1);
}

#[test]
fn alistair_the_brigadier() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::alistair_the_brigadier());
    cast(&mut g, catalog::sol_ring(), &[]);
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(tokens(&g, 0).len(), 1);
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    // Alistair himself and the Sol Ring.
    assert!(attack(&mut g, id, 1) && pt(&g, id) == (5, 5), "{:?} {}", pt(&g, id), asked(&g));
}

#[test]
fn mace_of_disruption() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::mace_of_disruption()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(equip(&mut g, id, bear) && attack(&mut g, bear, 1) && pt(&g, bear) == (2, 4));
    combat(&mut g);
    fresh(&mut g, bear);
    bury(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1) && pt(&g, bear) == (3, 4));
    let demon = ready(&mut g, 1, catalog::lord_of_the_pit());
    assert!(!block(&mut g, &[(demon, bear)]));
}

#[test]
fn diligent_farmhand() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    bury(&mut g, 0, catalog::diligent_farmhand());
    cast(&mut g, catalog::muscle_burst(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (6, 6));
}

#[test]
fn advice_from_the_fae() {
    for (mine, theirs, got) in [(2, 1, 2), (1, 1, 1)] {
        let mut g = pod(3);
        for _ in 0..mine {
            ready(&mut g, 0, catalog::memnite());
        }
        for _ in 0..theirs {
            ready(&mut g, 2, catalog::memnite());
        }
        cast(&mut g, catalog::advice_from_the_fae(), &[]);
        assert_eq!(cards(&g, 0), got);
    }
}

#[test]
fn frontier_siege() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Mode(0)]);
    cast(&mut g, catalog::frontier_siege(), &[]);
    for step in [TurnStep::PreCombatMain, TurnStep::PostCombatMain] {
        g.players[0].mana_pool = Default::default();
        begin(&mut g, 0, step);
        assert_eq!(g.players[0].mana_pool.amount(Color::Green), 2);
    }
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Mode(1)]);
    cast(&mut g, catalog::frontier_siege(), &[]);
    let foe = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::hill_giant());
    assert!(on_board(&g, foe));
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::serra_angel());
    assert!(!on_board(&g, foe), "{}", asked(&g));
}

#[test]
fn djinn_of_the_fountain() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::djinn_of_the_fountain());
    script(&mut g, [DecisionAnswer::Mode(0)]);
    cast(&mut g, catalog::opt(), &[]);
    assert_eq!(pt(&g, id), (5, 5));
    script(&mut g, [DecisionAnswer::Mode(1)]);
    cast(&mut g, catalog::opt(), &[]);
    assert!(exiled(&g, id), "{}", asked(&g));
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    assert!(on_board(&g, id));
}

/// Whenever it deals damage this turn, not only the first time.
#[test]
fn fire_giants_fury() {
    let mut g = pod(2);
    let giant = ready(&mut g, 0, catalog::hill_giant());
    let lib = g.players[0].library.len();
    cast(&mut g, catalog::fire_giants_fury(), &[perm(giant)]);
    fight_out(&mut g, &[(giant, 1)], &[]);
    drain_stack(&mut g);
    assert_eq!((life(&g, 1), g.exile.len(), g.players[0].library.len()), (15, 5, lib - 5));
    let land = g.exile[0].id;
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(g.perform_action(GameAction::PlayLand(land)).is_ok());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!legal(&g, catalog::fire_giants_fury(), &[perm(bear)]));
}

#[test]
fn kuroki() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::kuroki_thief_of_talents());
    let mut h = g.clone();
    script(&mut g, [DecisionAnswer::Bool(false)]);
    end_step(&mut g, 0);
    assert_eq!((pt(&g, id), cards(&g, 1)), ((6, 6), 0));
    let wurm = hand(&mut h, 1, catalog::craw_wurm());
    script(&mut h, [yes(), yes()]);
    end_step(&mut h, 0);
    assert_eq!((pt(&h, id), cards(&h, 1)), ((4, 4), 4), "{}", asked(&h));
    assert_eq!(h.battlefield_find(wurm).unwrap().controller, 0);
}

#[test]
fn nightmares_and_daydreams() {
    let mut g = pod(2);
    let saga = cast(&mut g, catalog::nightmares_and_daydreams(), &[]);
    script(&mut g, [DecisionAnswer::Target(FOE)]);
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!(graves(&g, 1), 3, "{}", asked(&g));
    let held = cards(&g, 0);
    let mut h = g.clone();
    chapter(&mut g, saga, 4);
    let one = cards(&g, 0) - held;
    for _ in 0..17 {
        bury(&mut h, 1, catalog::island());
    }
    chapter(&mut h, saga, 4);
    assert_eq!(cards(&h, 0) - held, one + 2);
}

/// The boon is spent by the first creature spell.
#[test]
fn arcane_archery() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::arcane_archery(), &[perm(bear)]);
    assert!(pt(&g, bear) == (5, 5) && has(&g, bear, Keyword::Trample) && has(&g, bear, Keyword::Reach));
    let ids = [0; 2].map(|_| cast(&mut g, catalog::memnite(), &[]));
    assert_eq!(ids.map(|i| pt(&g, i)), [(2, 2), (1, 1)]);
    assert!(has(&g, ids[0], Keyword::Reach) && has(&g, ids[0], Keyword::Trample));
}

#[test]
fn knight_rampager() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::knight_rampager());
    until(&mut g, 0, TurnStep::DeclareAttackers);
    assert!(g.perform_action(GameAction::DeclareAttackers(vec![])).is_err());
    destroy(&mut g, id);
    assert_eq!(life(&g, 1), 16);
}

/// "Attacks the monarch": you, once somebody else has the crown.
#[test]
fn okoye() {
    let mut g = pod(3);
    let id = cast(&mut g, catalog::okoye_mighty_and_adored(), &[]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(g.monarch, Some(0));
    script(&mut g, [on(bear)]);
    combat_begins(&mut g);
    let mut h = g.clone();
    assert!(attack(&mut g, bear, 1) && !has(&g, bear, Keyword::DoubleStrike));
    h.monarch = Some(1);
    assert!(attack(&mut h, bear, 1) && has(&h, bear, Keyword::DoubleStrike) && has(&h, bear, Keyword::Trample), "{}", asked(&h));
    let _ = id;
}

#[test]
fn chaotic_goo() {
    some_stream(|g| {
        let id = cast(g, catalog::chaotic_goo(), &[]);
        script(g, [yes()]);
        upkeep(g, 0);
        count(g, id, PLUS) == 2
    });
    some_stream(|g| {
        let id = cast(g, catalog::chaotic_goo(), &[]);
        script(g, [yes()]);
        upkeep(g, 0);
        count(g, id, PLUS) == 4
    });
}

#[test]
fn castle_doom() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::castle_doom());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    assert!(activate(&mut g, id, 2, &[]) && !on_board(&g, ring));
    assert_eq!((name(&g, tokens(&g, 0)[0]), pt(&g, tokens(&g, 0)[0])), ("Doombot", (3, 3)));
}

#[test]
fn obsessive_skinner() {
    let mut g = pod(3);
    let id = cast(&mut g, catalog::obsessive_skinner(), &[]);
    for def in [catalog::sol_ring(), catalog::island(), catalog::opt(), catalog::mind_rot()] {
        bury(&mut g, 0, def);
    }
    let was = pt(&g, id).0;
    for seat in 0..3 {
        script(&mut g, [on(id)]);
        upkeep(&mut g, seat);
    }
    assert_eq!(pt(&g, id).0, was + 2);
}

#[test]
fn an_unearthly_child() {
    let mut g = pod(2);
    for _ in 0..3 {
        on_top(&mut g, 0, catalog::island());
    }
    let shuttle = g.add_card_to_library(0, catalog::midnight_crusader_shuttle());
    cast(&mut g, catalog::an_unearthly_child(), &[]);
    assert!(in_hand(&g, 0, shuttle) && cards(&g, 0) == 1);
}

#[test]
fn kyren_flamewright() {
    let mut g = pod(2);
    let id = back(&mut g, catalog::invasion_of_mercadia());
    hand(&mut g, 0, catalog::island());
    assert!(activate(&mut g, id, 0, &[]) && tokens(&g, 0).len() == 2);
    assert!(tokens(&g, 0).iter().all(|&t| pt(&g, t) == (2, 1) && has(&g, t, Keyword::Haste)));
    assert!(!activate(&mut g, id, 0, &[]));
}

#[test]
fn captain_pike() {
    let mut g = pod(2);
    let id = cast(&mut g, catalog::captain_pike_fullness_of_time(), &[]);
    assert!(!on_board(&g, id));
    for def in [catalog::island(), catalog::island(), catalog::forest()] {
        ready(&mut g, 0, def);
    }
    let id = ready(&mut g, 0, catalog::captain_pike_fullness_of_time());
    assert_eq!(pt(&g, id), (2, 2));
    let top = on_top(&mut g, 0, catalog::swamp());
    g.perform_action(GameAction::PlayLand(top)).unwrap();
    assert_eq!(pt(&g, id), (3, 3));
}

#[test]
fn budoka_gardener() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::budoka_gardener());
    for _ in 0..9 {
        ready(&mut g, 0, catalog::forest());
    }
    let land = hand(&mut g, 0, catalog::forest());
    script(&mut g, [picks(&[land])]);
    assert!(activate(&mut g, id, 0, &[]));
    assert!(on_board(&g, land) && name(&g, id) == "Dokai, Weaver of Life", "{}", asked(&g));
    fresh(&mut g, id);
    assert!(activate(&mut g, id, 0, &[]) && pt(&g, tokens(&g, 0)[0]) == (10, 10));
}

#[test]
fn mortarion() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mortarion_daemon_primarch());
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[ME]);
    flood(&mut g, 0);
    script(&mut g, [DecisionAnswer::Amount(3)]);
    end_step(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 3, "{}", asked(&g));
}

/// The trigger is copied twice, each copy aimed where its controller likes.
#[test]
fn mister_fantastic() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::mister_fantastic());
    combat_begins(&mut g);
    assert_eq!(cards(&g, 0), 0);
    cast(&mut g, catalog::opt(), &[]);
    let held = cards(&g, 0);
    g.step = TurnStep::BeginCombat;
    g.fire_step_triggers(TurnStep::BeginCombat);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility { card_id: id, ability_index: 0, target: Some(top_ability(&g)), additional_targets: vec![], x_value: None, mode: None }).unwrap();
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), held + 3);
}

#[test]
fn baxter_stockman() {
    let mut g = pod(2);
    cast(&mut g, catalog::baxter_stockman(), &[]);
    let bot = tokens(&g, 0)[0];
    combat_begins(&mut g);
    assert!(pt(&g, bot) == (4, 1) && has(&g, bot, Keyword::FirstStrike) && has(&g, bot, Keyword::Vigilance));
}

#[test]
fn peema_trailblazer() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::peema_trailblazer());
    fight_out(&mut g, &[(id, 1)], &[]);
    drain_stack(&mut g);
    assert_eq!(g.players[0].energy, 3);
    assert!(!activate(&mut g, id, 0, &[]));
    g.players[0].energy = 12;
    assert!(activate(&mut g, id, 0, &[]));
    assert_eq!((pt(&g, id), cards(&g, 0), g.players[0].energy), ((5, 5), 5, 6));
    assert!(!activate(&mut g, id, 0, &[]), "exhausted");
}

#[test]
fn lockjaw() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::lockjaw_slobbering_teleporter());
    let (bear, foe) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::memnite()));
    cast(&mut g, catalog::opt(), &[]);
    script(&mut g, [on(bear)]);
    combat_begins(&mut g);
    assert_eq!(pt(&g, id), (2, 2));
    assert!(attack_all(&mut g, &[(id, 1), (bear, 1)]));
    assert!(!block(&mut g.clone(), &[(foe, id)]) && !block(&mut g, &[(foe, bear)]), "{}", asked(&g));
}

#[test]
fn compleated_conjurer() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::captive_weird());
    let land = on_top(&mut g, 0, catalog::forest());
    assert!(activate(&mut g, id, 0, &[]) && name(&g, id) == "Compleated Conjurer" && exiled(&g, land));
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(g.perform_action(GameAction::PlayLand(land)).is_ok());
}

#[test]
fn liliana_the_necromancer() {
    let mut g = pod(2);
    let id = walker(&mut g, 0, catalog::liliana_the_necromancer(), 7);
    let foes = [catalog::craw_wurm(), catalog::hill_giant()].map(|d| ready(&mut g, 1, d));
    script(&mut g, [picks(&foes)]);
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: id, ability_index: 2, target: Some(perm(foes[0])), x_value: None }).unwrap();
    drain_stack(&mut g);
    settle(&mut g);
    let taken = foes.iter().filter(|&&f| g.battlefield_find(f).is_some_and(|c| c.controller == 0)).count();
    assert!(taken >= 1 && !on_board(&g, id), "{taken} {}", asked(&g));
}

#[test]
fn balance_of_terror() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let saga = cast(&mut g, catalog::balance_of_terror(), &[]);
    assert!(!on_board(&g, ring) && on_board(&g, saga));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [on(bear)]);
    chapter(&mut g, saga, 2);
    assert!(exiled(&g, bear), "{}", asked(&g));
    until(&mut g, 0, TurnStep::End);
    drain_stack(&mut g);
    assert!(on_board(&g, bear));
}

#[test]
fn ingris_stingerquill() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::ingris_stingerquill());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, id, 0, &[]));
    let cadet = tokens(&g, 0)[0];
    assert!(has(&g, cadet, Keyword::Haste) && attack_all(&mut g, &[(id, 1), (bear, 1), (cadet, 2)]));
    assert_eq!([1, 2].map(|s| life(&g, s)), [17; 2]);
}

#[test]
fn adric() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::adric_mathematical_genius());
    let ping = ready(&mut g, 0, catalog::prodigal_sorcerer());
    assert!(activate_by(&mut g, 0, ping, 0, &[FOE]));
    let aim = top_ability(&g);
    assert!(activate(&mut g, id, 0, &[aim]));
    assert_eq!(life(&g, 1), 18);
    let theirs = ready(&mut g, 1, catalog::prodigal_sorcerer());
    assert!(activate_by(&mut g, 1, theirs, 0, &[ME]));
    let aim = top_ability(&g);
    assert!(activate(&mut g, id, 1, &[aim]));
    assert_eq!(life(&g, 0), 20);
}

#[test]
fn lord_dregg() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::lord_dregg_insect_invader());
    end_step(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 0);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    cast_by(&mut g, 1, catalog::boomerang(), &[perm(ring)]);
    end_step(&mut g, 0);
    assert!(tokens(&g, 0).len() == 1 && activate(&mut g, id, 0, &[]) && tokens(&g, 0).is_empty());
}

#[test]
fn kithkin_armor() {
    let mut g = pod(2);
    let (bear, giant) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant()));
    let id = cast(&mut g, catalog::kithkin_armor(), &[perm(bear)]);
    let mut h = g.clone();
    assert!(attack(&mut h, bear, 1) && !block(&mut h, &[(giant, bear)]));
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[perm(bear)]);
    script(&mut g, [picks(&[bolt])]);
    assert!(activate(&mut g, id, 0, &[]));
    assert!(on_board(&g, bear) && hurt(&g, bear) == 0, "{}", asked(&g));
}

#[test]
fn exile_into_darkness() {
    let mut g = pod(3);
    let (bear, wurm) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm()));
    let id = cast(&mut g, catalog::exile_into_darkness(), &[FOE]);
    assert!(!on_board(&g, bear) && on_board(&g, wurm));
    hand(&mut g, 0, catalog::island());
    let mut h = g.clone();
    hand(&mut h, 2, catalog::island());
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert!(in_hand(&g, 0, id));
    script(&mut h, [yes()]);
    upkeep(&mut h, 0);
    assert!(in_graveyard(&h, 0, id));
}

#[test]
fn evin() {
    let mut g = pod(3);
    let id = ready(&mut g, 0, catalog::evin_waterdeep_opportunist());
    for seat in 0..3 {
        ready(&mut g, seat, catalog::memnite());
    }
    cast(&mut g, catalog::innocent_blood(), &[]);
    assert_eq!((named(&g, "Treasure"), on_board(&g, id)), (1, true));
    assert_eq!(pt(&g, id), (4, 4));
}

/// Goka flips when what he hurt dies this turn, whoever killed it.
#[test]
fn initiate_of_blood() {
    let mut g = pod(2);
    let (id, giant) = (ready(&mut g, 0, catalog::initiate_of_blood()), ready(&mut g, 1, catalog::hill_giant()));
    assert!(!activate(&mut g, id, 0, &[perm(giant)]));
    cast(&mut g, catalog::shock(), &[perm(giant)]);
    assert!(activate(&mut g, id, 0, &[perm(giant)]));
    settle(&mut g);
    assert!(!on_board(&g, giant) && name(&g, id) == "Goka the Unjust", "{}", name(&g, id));
    let mut g = pod(2);
    let (id, wurm) = (ready(&mut g, 0, catalog::initiate_of_blood()), ready(&mut g, 1, catalog::craw_wurm()));
    cast(&mut g, catalog::shock(), &[perm(wurm)]);
    assert!(activate(&mut g, id, 0, &[perm(wurm)]) && name(&g, id) == "Initiate of Blood");
    destroy(&mut g, wurm);
    assert_eq!(name(&g, id), "Goka the Unjust");
}

#[test]
fn hazorets_undying_fury() {
    let mut g = pod(2);
    g.players[0].library = Default::default();
    for def in [catalog::hill_giant(), catalog::grizzly_bears(), catalog::craw_wurm(), catalog::memnite()] {
        g.add_card_to_library(0, def);
    }
    let land = ready(&mut g, 0, catalog::island());
    g.battlefield_find_mut(land).unwrap().tapped = true;
    script(&mut g, (0..6).map(|_| yes()));
    cast(&mut g, catalog::hazorets_undying_fury(), &[]);
    assert!(named(&g, "Craw Wurm") == 0 && named(&g, "Hill Giant") + named(&g, "Grizzly Bears") + named(&g, "Memnite") == 3, "{}", asked(&g));
    for _ in 0..3 {
        g.add_card_to_library(0, catalog::island());
    }
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(tapped(&g, land));
}

#[test]
fn enkira() {
    let mut g = pod(2);
    let id = cast(&mut g, catalog::enkira_hostile_scavenger(), &[]);
    let walkers = tokens(&g, 0);
    assert_eq!(walkers.len(), 2);
    for &w in walkers.iter().chain([&id]) {
        g.clear_sickness(w);
    }
    assert!(attack_all(&mut g, &[(id, 1), (walkers[0], 1), (walkers[1], 1)]));
    assert!(has(&g, id, Keyword::Indestructible));
}

#[test]
fn lokis_scepter() {
    let mut g = pod(2);
    let foe = ready(&mut g, 1, catalog::craw_wurm());
    g.battlefield_find_mut(foe).unwrap().tapped = true;
    cast(&mut g, catalog::lokis_scepter(), &[]);
    assert!(!tapped(&g, foe) && has(&g, foe, Keyword::Haste) && attack(&mut g, foe, 1));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.battlefield_find(foe).unwrap().controller, 1);
}

#[test]
fn kindly_stranger() {
    let mut g = pod(2);
    let (id, foe) = (ready(&mut g, 0, catalog::kindly_stranger()), ready(&mut g, 1, catalog::craw_wurm()));
    assert!(!activate(&mut g, id, 0, &[]));
    for def in [catalog::sol_ring(), catalog::island(), catalog::opt(), catalog::mind_rot()] {
        bury(&mut g, 0, def);
    }
    script(&mut g, [yes(), on(foe)]);
    assert!(activate(&mut g, id, 0, &[]) && !on_board(&g, foe), "{}", asked(&g));
}

#[test]
fn fight_rigging() {
    let mut g = pod(2);
    let wurm = on_top(&mut g, 0, catalog::serra_angel());
    script(&mut g, [picks(&[wurm])]);
    cast(&mut g, catalog::fight_rigging(), &[]);
    let big = ready(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes(), yes()]);
    combat_begins(&mut g);
    assert!(pt(&g, big) == (7, 5) && on_board(&g, wurm), "{}", asked(&g));
}

#[test]
fn corpseweaver_prodigy() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::corpseweaver_prodigy());
    let (mine, foe) = (ready(&mut g, 0, catalog::memnite()), ready(&mut g, 1, catalog::memnite()));
    destroy(&mut g, mine);
    destroy(&mut g, foe);
    assert!(in_graveyard(&g, 0, mine) && exiled(&g, foe));
    gains(&mut g, 0, 1);
    begin(&mut g, 0, TurnStep::PostCombatMain);
    assert!(g.players[0].graveyard.iter().any(|c| c.definition.name == "Bridge from Below"));
}

#[test]
fn ambergris() {
    let mut g = pod(2);
    let (id, foe) = (ready(&mut g, 0, catalog::ambergris_agent_of_tyranny()), ready(&mut g, 1, catalog::craw_wurm()));
    for _ in 0..3 {
        hand(&mut g, 0, catalog::island());
    }
    script(&mut g, [yes()]);
    assert!(attack(&mut g, id, 1), "{}", asked(&g));
    assert!(pt(&g, foe) == (3, 1) && cards(&g, 0) == 2, "{}", asked(&g));
}

/// Land creatures, and lands that become creatures under it.
#[test]
fn embodiment_of_insight() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::embodiment_of_insight());
    let land = hand(&mut g, 0, catalog::forest());
    let other = ready(&mut g, 0, catalog::island());
    script(&mut g, [yes()]);
    g.perform_action(GameAction::PlayLand(land)).unwrap();
    drain_stack(&mut g);
    let other = if g.computed_permanent(land).unwrap().card_types().contains(&CardType::Creature) { land } else { other };
    assert!(pt(&g, other) == (3, 3) && has(&g, other, Keyword::Vigilance) && has(&g, other, Keyword::Haste), "{}", asked(&g));
    assert!(g.computed_permanent(other).unwrap().card_types().contains(&CardType::Land));
}

#[test]
fn diamond_city() {
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::diamond_city());
    g.perform_action(GameAction::PlayLand(id)).unwrap();
    let bear = enters(&mut g, 0, catalog::grizzly_bears());
    assert!(count(&g, id, CounterType::Shield) == 1 && !activate(&mut g, id, 1, &[perm(bear)]));
    enters(&mut g, 0, catalog::memnite());
    assert!(activate(&mut g, id, 1, &[perm(bear)]));
    assert_eq!((count(&g, id, CounterType::Shield), count(&g, bear, CounterType::Shield)), (0, 1));
}

#[test]
fn damocles_base() {
    let mut g = pod(2);
    let (id, crew) = (ready(&mut g, 0, catalog::damocles_base_sword_of_kang()), ready(&mut g, 0, catalog::hill_giant()));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.perform_action(GameAction::Crew { vehicle: id, crew_creatures: vec![crew] }).unwrap();
    drain_stack(&mut g);
    script(&mut g, [DecisionAnswer::Amount(1)]);
    fight_out(&mut g, &[(id, 1)], &[]);
    drain_stack(&mut g);
    assert_eq!((life(&g, 1), cards(&g, 0), on_board(&g, bear)), (13, 2, true), "{}", asked(&g));
}

#[test]
fn confession_dial() {
    let mut g = pod(2);
    let id = ready(&mut g, 0, catalog::confession_dial());
    let king = bury(&mut g, 0, catalog::isamaru_hound_of_konda());
    let food = [0; 3].map(|_| bury(&mut g, 0, catalog::island()));
    assert!(activate(&mut g, id, 0, &[perm(king)]));
    flood(&mut g, 0);
    g.perform_action(GameAction::CastEscape { card_id: king, exile_cards: food.to_vec(), target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, king) && food.iter().all(|&f| exiled(&g, f)));
}

#[test]
fn familys_favor() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::familys_favor());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1) && count(&g, bear, CounterType::Shield) == 1);
    combat(&mut g);
    drain_stack(&mut g);
    assert_eq!((count(&g, bear, CounterType::Shield), cards(&g, 0)), (0, 1));
}

#[test]
fn agent_of_the_shadow_thieves() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::agent_of_the_shadow_thieves());
    let boss = g.players[0].commanders[0];
    flood(&mut g, 0);
    g.perform_action(GameAction::CastFromCommandZone { card_id: boss, target: None, additional_targets: vec![], mode: None, x_value: None, alternative: false, pitch_card: None }).unwrap();
    drain_stack(&mut g);
    g.clear_sickness(boss);
    gains(&mut g, 2, 5);
    let mut h = g.clone();
    assert!(attack(&mut g, boss, 1) && count(&g, boss, PLUS) == 0);
    assert!(attack(&mut h, boss, 2) && count(&h, boss, PLUS) == 1 && has(&h, boss, Keyword::Deathtouch));
}

#[test]
fn picnic_ruiner() {
    let mut g = pod(2);
    let (id, bear) = (ready(&mut g, 0, catalog::picnic_ruiner()), ready(&mut g, 0, catalog::grizzly_bears()));
    let mut h = g.clone();
    assert!(attack(&mut h, id, 1) && !has(&h, id, Keyword::DoubleStrike));
    plus(&mut g, bear, 2);
    assert!(attack(&mut g, id, 1) && has(&g, id, Keyword::DoubleStrike));
}
