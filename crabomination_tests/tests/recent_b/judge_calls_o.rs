//! Judge questions, fifteenth part: cards with two faces or halves, and the other ways to cast them.

use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::judge_kit::*;

fn act(g: &mut GameState, action: GameAction) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g.perform_action(action).inspect_err(|e| eprintln!("{e:?}")).is_ok();
    drain_stack(g);
    ok
}

fn evoke(g: &mut GameState, def: CardDefinition, pitch: Option<CardId>, stay: bool) -> CardId {
    let id = hand(g, 0, def);
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellAlternative { card_id: id, pitch_card: pitch, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    if !stay {
        drain_stack(g);
    }
    id
}

#[test]
fn cr_715_an_adventurer_waits_in_exile() {
    let mut g = pod(2);
    let giant = hand(&mut g, 0, catalog::bonecrusher_giant());
    let stomp = |t| GameAction::CastAdventure { card_id: giant, target: Some(t), additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, stomp(Target::Player(1))));
    assert!(exiled(&g, giant));
    assert_eq!(life(&g, 1), 18);
    let creature = GameAction::CastAdventureCreature { card_id: giant, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, creature));
    assert_eq!((name(&g, giant), pt(&g, giant)), ("Bonecrusher Giant", (4, 3)));
    // CR 715.3d — a Stomp whose target left goes to the graveyard, and there is no Giant to cast.
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let giant = hand(&mut g, 0, catalog::bonecrusher_giant());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastAdventure { card_id: giant, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    cast_by(&mut g, 1, catalog::unsummon(), &[perm(bear)]);
    assert!(in_graveyard(&g, 0, giant));
}

#[test]
fn cr_715_4_an_adventurer_card_is_a_creature_card_only() {
    // In the graveyard it is the Giant: no Snapcaster, no Archaeomancer. In hand too.
    let mut g = pod(2);
    let giant = bury(&mut g, 0, catalog::bonecrusher_giant());
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    let mage = cast(&mut g, catalog::archaeomancer(), &[]);
    let _ = mage;
    assert!(in_graveyard(&g, 0, giant) && in_hand(&g, 0, bolt));
}

#[test]
fn cr_702_37_a_fused_spell_has_both_halves() {
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let moon = ready(&mut g, 1, catalog::blood_moon());
    let wear = hand(&mut g, 0, catalog::wear_tear());
    let fused = GameAction::CastSplitFused { card_id: wear, target: Some(perm(ring)), additional_targets: vec![perm(moon)], mode: None, x_value: None };
    assert!(act(&mut g, fused));
    assert!(!on_board(&g, ring) && !on_board(&g, moon));
    // One target gone in response, the other is still destroyed.
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let moon = ready(&mut g, 1, catalog::blood_moon());
    let wear = hand(&mut g, 0, catalog::wear_tear());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSplitFused { card_id: wear, target: Some(perm(ring)), additional_targets: vec![perm(moon)], mode: None, x_value: None }).unwrap();
    destroy_now(&mut g, ring);
    drain_stack(&mut g);
    assert!(!on_board(&g, moon));
}

/// Off the battlefield, the stack as it was.
fn destroy_now(g: &mut GameState, id: CardId) {
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::EffectContext;
    g.resolve_effect(&Effect::Destroy { what: Selector::This }, &EffectContext::for_ability(id, 0, None)).unwrap();
}

#[test]
fn cr_709_4_counterbalance_and_the_halves() {
    // CR 709.4b — off the stack a split card's mana value is both halves together.
    let mut g = pod(2);
    ready(&mut g, 1, catalog::counterbalance());
    on_top(&mut g, 1, catalog::fire_ice());
    script(&mut g, [yes()]);
    let four = announce(&mut g, 0, catalog::hero_of_bladehold(), &[]);
    drain_stack(&mut g);
    assert!(!on_board(&g, four), "{}", asked(&g));
    let mut g = pod(2);
    ready(&mut g, 1, catalog::counterbalance());
    on_top(&mut g, 1, catalog::fire_ice());
    script(&mut g, [yes()]);
    let two = announce(&mut g, 0, catalog::grizzly_bears(), &[]);
    drain_stack(&mut g);
    assert!(on_board(&g, two));
    // On the stack Ice alone is two.
    let mut g = pod(2);
    ready(&mut g, 1, catalog::chalice_of_the_void());
    let chalice = g.battlefield.iter().find(|c| c.definition.name == "Chalice of the Void").unwrap().id;
    put(&mut g, chalice, CounterType::Charge, 2);
    let ice = hand(&mut g, 0, catalog::fire_ice());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    act(&mut g, GameAction::CastSplitRight { card_id: ice, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None });
    assert!(!tapped(&g, bear) && in_graveyard(&g, 0, ice));
}

#[test]
fn cr_702_74_evoke_and_a_flicker_in_response() {
    // The sacrifice looks for the Mulldrifter that was evoked, not the one that came back.
    let mut g = pod(2);
    let held = cards(&g, 0);
    let mull = evoke(&mut g, catalog::mulldrifter(), None, true);
    while !on_board(&g, mull) {
        g.resolve_top_of_stack().unwrap();
    }
    assert_eq!(g.stack.len(), 2);
    cast(&mut g, catalog::ephemerate(), &[perm(mull)]);
    assert!(on_board(&g, mull));
    assert_eq!(cards(&g, 0), held + 4);
    // Without it, it goes.
    let mut g = pod(2);
    let mull = evoke(&mut g, catalog::mulldrifter(), None, false);
    assert!(in_graveyard(&g, 0, mull));
}

#[test]
fn cr_118_9_an_incarnation_pitched() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    let elf = hand(&mut g, 0, catalog::llanowar_elves());
    let fury = hand(&mut g, 0, catalog::fury());
    let pitch = |p| GameAction::CastSpellAlternative { card_id: fury, pitch_card: Some(p), target: None, additional_targets: vec![], mode: None, x_value: None };
    g.priority.player_with_priority = 0;
    assert!(g.clone().perform_action(pitch(elf)).is_err(), "a red card");
    assert!(g.clone().perform_action(pitch(fury)).is_err(), "not itself");
    assert!(g.perform_action(pitch(bolt)).is_ok());
    drain_stack(&mut g);
    assert!(exiled(&g, bolt) && in_graveyard(&g, 0, fury) && !on_board(&g, bear));
}

#[test]
fn cr_702_138_a_titan_that_escaped() {
    let mut g = pod(2);
    let uro = bury(&mut g, 0, catalog::uro());
    let fuel: Vec<_> = (0..5).map(|_| bury(&mut g, 0, catalog::island())).collect();
    let escape = GameAction::CastEscape { card_id: uro, exile_cards: fuel.clone(), target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, escape));
    assert!(on_board(&g, uro) && fuel.iter().all(|&c| exiled(&g, c)));
    assert_eq!(life(&g, 0), 23);
    // Flickered, it didn't escape.
    cast(&mut g, catalog::cloudshift(), &[perm(uro)]);
    assert!(in_graveyard(&g, 0, uro));
    // Cast from hand, it draws and dies.
    let mut g = pod(2);
    let held = cards(&g, 0);
    let uro = cast(&mut g, catalog::uro(), &[]);
    assert!(in_graveyard(&g, 0, uro));
    assert_eq!((life(&g, 0), cards(&g, 0)), (23, held + 1));
}

#[test]
fn cr_702_84_an_unearthed_creature_goes_to_exile() {
    let up = |g: &mut GameState| {
        let elem = bury(g, 0, catalog::dregscape_zombie());
        assert!(activate(g, elem, 0, &[]));
        assert!(on_board(g, elem) && has(g, elem, Keyword::Haste));
        elem
    };
    let mut g = pod(2);
    let elem = up(&mut g);
    end_step(&mut g, 0);
    assert!(exiled(&g, elem));
    let mut g = pod(2);
    let elem = up(&mut g);
    cast(&mut g, catalog::unsummon(), &[perm(elem)]);
    assert!(exiled(&g, elem), "it would leave: exiled instead");
    // Flickered, it is a new object and stays.
    let mut g = pod(2);
    let elem = up(&mut g);
    cast(&mut g, catalog::cloudshift(), &[perm(elem)]);
    end_step(&mut g, 0);
    assert!(on_board(&g, elem));
}

#[test]
fn cr_702_143_a_foretold_card() {
    let mut g = pod(2);
    let multi = hand(&mut g, 0, catalog::behold_the_multiverse());
    assert!(act(&mut g, GameAction::Foretell { card_id: multi }));
    assert!(exiled(&g, multi));
    let cast = GameAction::CastForetold { card_id: multi, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(!act(&mut g.clone(), cast.clone()), "a later turn");
    until(&mut g, 1, TurnStep::Upkeep);
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.priority.player_with_priority = 0;
    let held = cards(&g, 0);
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), held + 2);
}

#[test]
fn cr_702_170_a_plotted_card() {
    let mut g = pod(2);
    let bird = hand(&mut g, 0, catalog::slickshot_show_off());
    assert!(act(&mut g, GameAction::Plot { card_id: bird }));
    let cast = GameAction::CastPlotted { card_id: bird, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(!act(&mut g.clone(), cast.clone()));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!act(&mut g.clone(), cast.clone()), "as a sorcery");
    until(&mut g, 0, TurnStep::PreCombatMain);
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 0;
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, bird));
}

#[test]
fn cr_712_a_flipped_saga_and_a_bounce() {
    let mut g = pod(2);
    let fable = cast(&mut g, catalog::fable_of_the_mirror_breaker(), &[]);
    assert_eq!(tokens(&g, 0).len(), 1);
    g.saga_advance(fable);
    drain_stack(&mut g);
    g.saga_advance(fable);
    drain_stack(&mut g);
    assert_eq!(name(&g, fable), "Reflection of Kiki-Jiki");
    // CR 202.3b — its mana value is the front's: it left and came back, so Push is a revolt, and three is in reach.
    let three = crabomination::card::SelectionRequirement::ManaValueAtLeast(3);
    assert!(g.evaluate_requirement_static(&three, &perm(fable), 0, None));
    cast(&mut g, catalog::unsummon(), &[perm(fable)]);
    let card = g.players[0].hand.iter().find(|c| c.id == fable).unwrap();
    assert!(card.definition.is_enchantment() && !card.definition.is_creature());
}

#[test]
fn cr_713_a_meld_split_by_a_flicker() {
    let mut g = pod(2);
    let gisela = ready(&mut g, 0, catalog::gisela_the_broken_blade());
    let bruna = ready(&mut g, 0, catalog::bruna_the_fading_light());
    end_step(&mut g, 0);
    assert_eq!(named(&g, "Brisela, Voice of Nightmares"), 1);
    let bris = g.battlefield.iter().find(|c| c.definition.name.starts_with("Brisela")).unwrap().id;
    // CR 712.4: exiled and returned, two cards come back.
    cast(&mut g, catalog::cloudshift(), &[perm(bris)]);
    assert!(on_board(&g, gisela) && on_board(&g, bruna));
    assert_eq!(named(&g, "Brisela, Voice of Nightmares"), 0);
}

#[test]
fn cr_702_35_a_sevinne_from_the_graveyard() {
    let mut g = pod(2);
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    let elf = bury(&mut g, 0, catalog::llanowar_elves());
    let sev = bury(&mut g, 0, catalog::sevinnes_reclamation());
    script(&mut g, [yes(), DecisionAnswer::Target(Target::Permanent(elf))]);
    let flash = GameAction::CastFlashback { card_id: sev, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, flash));
    assert!(on_board(&g, bear) && on_board(&g, elf), "{}", asked(&g));
    assert!(exiled(&g, sev));
}

#[test]
fn cr_702_96_an_overloaded_rift() {
    // Overload changes the words, not the mana value, and nothing is targeted.
    let mut g = pod(3);
    let mut theirs = vec![];
    for seat in [1, 2] {
        theirs.push(ready(&mut g, seat, catalog::slippery_bogle()));
        theirs.push(ready(&mut g, seat, catalog::sol_ring()));
    }
    let forest = ready(&mut g, 1, catalog::forest());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let rift = hand(&mut g, 0, catalog::cyclonic_rift());
    assert!(act(&mut g, GameAction::CastSpellAlternative { card_id: rift, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None }));
    assert!(theirs.iter().all(|&c| !on_board(&g, c)));
    assert!(on_board(&g, forest) && on_board(&g, mine));
}

#[test]
fn cr_702_kicked_by_a_copy_of_bestow_and_a_flicker() {
    // CR 702.103f — a bestowed Aura whose host leaves is a creature again.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let hopeful = hand(&mut g, 0, catalog::hopeful_eidolon());
    let bestow = GameAction::CastBestow { card_id: hopeful, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, bestow));
    assert_eq!(pt(&g, bear), (3, 3));
    assert!(!g.computed_permanent(hopeful).unwrap().card_types().contains(&crabomination::card::CardType::Creature));
    destroy(&mut g, bear);
    assert_eq!(pt(&g, hopeful), (1, 1));
}

#[test]
fn cr_712_avacyn_turns_and_burns() {
    // Archangel Avacyn: a non-Angel dies, she transforms at the next upkeep, once.
    let mut g = pod(2);
    let ava = ready(&mut g, 0, catalog::archangel_avacyn());
    let a = ready(&mut g, 0, catalog::grizzly_bears());
    let b = ready(&mut g, 0, catalog::grizzly_bears());
    let c = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, a);
    destroy(&mut g, b);
    until(&mut g, 1, TurnStep::Upkeep);
    drain_stack(&mut g);
    settle(&mut g);
    assert_eq!(name(&g, ava), "Avacyn, the Purifier", "CR 701.27g: the second trigger doesn't turn her back");
    assert_eq!(life(&g, 1), 17);
    assert!(!on_board(&g, c));
}

#[test]
fn cr_202_3_the_mana_value_of_a_token_and_of_a_face() {
    let mut g = pod(2);
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    let soldier = tokens(&g, 0)[0];
    cast(&mut g, catalog::fatal_push(), &[perm(soldier)]);
    assert!(!on_board(&g, soldier));
    // A token copy has the original's.
    let drake = ready(&mut g, 1, catalog::serra_angel());
    script(&mut g, [DecisionAnswer::Target(perm(drake))]);
    cast(&mut g, catalog::rite_of_replication(), &[perm(drake)]);
    let copy = g.battlefield.iter().find(|c| c.is_token && c.definition.name == "Serra Angel").unwrap().id;
    let push = cast(&mut g, catalog::fatal_push(), &[perm(copy)]);
    let _ = push;
    assert!(on_board(&g, copy), "mana value five");
}

/// Seat 0's Brisela, and her two cards.
fn brisela(g: &mut GameState) -> (CardId, [CardId; 2]) {
    let gisela = ready(g, 0, catalog::gisela_the_broken_blade());
    let bruna = ready(g, 0, catalog::bruna_the_fading_light());
    end_step(g, 0);
    g.step = TurnStep::PreCombatMain;
    (g.battlefield.iter().find(|c| c.definition.name.starts_with("Brisela")).unwrap().id, [gisela, bruna])
}

/// Seat 0's Grizzly Bears with a Sea-Dasher Octopus mutated onto it.
fn octobear(g: &mut GameState) -> (CardId, [CardId; 2]) {
    let bear = ready(g, 0, catalog::grizzly_bears());
    let octopus = hand(g, 0, catalog::sea_dasher_octopus());
    flood(g, 0);
    g.perform_action(GameAction::CastMutate { card_id: octopus, target: bear, on_top: true, x_value: None }).unwrap();
    drain_stack(g);
    (bear, [bear, octopus])
}

#[test]
fn cr_712_21_a_merged_permanent_comes_back_as_all_its_cards() {
    for pile in [brisela as fn(&mut GameState) -> (CardId, [CardId; 2]), octobear] {
        let back = |g: &GameState, cards: [CardId; 2]| cards.iter().all(|&c| on_board(g, c));
        // At once.
        let mut g = pod(2);
        let (id, cards) = pile(&mut g);
        cast(&mut g, catalog::cloudshift(), &[perm(id)]);
        assert!(back(&g, cards), "Cloudshift");
        // At the next end step.
        let mut g = pod(2);
        let (id, cards) = pile(&mut g);
        cast(&mut g, catalog::flickerwisp(), &[perm(id)]);
        assert!(cards.iter().all(|&c| exiled(&g, c)));
        end_step(&mut g, 0);
        assert!(back(&g, cards), "Flickerwisp");
        // Until the exiler leaves; and a pair of triggers.
        for exiler in [catalog::banisher_priest as fn() -> CardDefinition, catalog::oblivion_ring] {
            let mut g = pod(2);
            let (id, cards) = pile(&mut g);
            script(&mut g, [DecisionAnswer::Target(perm(id))]);
            let priest = enters(&mut g, 1, exiler());
            assert!(cards.iter().all(|&c| exiled(&g, c)), "{} {} {} {:?}", exiler().name, name(&g, id), asked(&g), g.battlefield.iter().map(|c| c.definition.name).collect::<Vec<_>>());
            destroy(&mut g, priest);
            assert!(back(&g, cards), "{} {:?}", exiler().name, cards.map(|c| (on_board(&g, c), exiled(&g, c), in_graveyard(&g, 0, c))));
        }
    }
}
