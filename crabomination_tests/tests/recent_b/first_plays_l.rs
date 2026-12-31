//! Cards no test had played that pair two pieces no played card pairs, second part.

use crabomination::card::{CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{drain_stack, GameState};
use crabomination::mana::Color;

use super::judge_kit::*;

fn held(g: &GameState, seat: usize) -> usize {
    g.players[seat].hand.len()
}

/// Chapter II's ability is each Angel's own, measured by its own power.
#[test]
fn firjas_retribution() {
    let mut g = pod(2);
    let saga = enters(&mut g, 0, catalog::firjas_retribution());
    let angel = of_name(&g, "Angel Warrior")[0];
    g.clear_sickness(angel);
    let (small, big) = (ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::craw_wurm()));
    chapter(&mut g, saga, 2);
    let n = g.battlefield_find(angel).unwrap().definition.activated_abilities.len();
    assert!(!activate(&mut g.clone(), angel, n, &[perm(big)]));
    assert!(activate(&mut g, angel, n, &[perm(small)]));
    assert!(!on_board(&g, small));
}

/// It flips for the death of anything it damaged this turn, whatever killed it.
#[test]
fn bushi_tenderfoot() {
    let mut g = pod(2);
    let boy = ready(&mut g, 0, catalog::bushi_tenderfoot());
    let ogre = ready(&mut g, 1, catalog::wall_of_wood());
    fight_out(&mut g, &[(boy, 1)], &[(ogre, boy)]);
    assert_eq!(name(&g, boy), "Bushi Tenderfoot");
    cast(&mut g, catalog::murder(), &[perm(ogre)]);
    assert_eq!((name(&g, boy), pt(&g, boy)), ("Kenzo the Hardhearted", (3, 4)));
    assert!(has(&g, boy, Keyword::DoubleStrike));
}

/// Two energy or the robot; it may be its own fuel.
#[test]
fn liberty_prime_recharged() {
    let mut g = pod(2);
    let prime = ready(&mut g, 0, catalog::liberty_prime_recharged());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    script(&mut g, [DecisionAnswer::Cards(vec![ring])]);
    assert!(activate(&mut g, prime, 0, &[]));
    assert_eq!((g.players[0].energy, on_board(&g, ring), held(&g, 0)), (2, false, 1), "{}", asked(&g));
    g.battlefield_find_mut(prime).unwrap().tapped = false;
    script(&mut g, [yes()]);
    assert!(attack(&mut g, prime, 1));
    assert_eq!((g.players[0].energy, on_board(&g, prime)), (0, true), "{}", asked(&g));
    combat(&mut g);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(attack(&mut g, prime, 1));
    assert!(!on_board(&g, prime));
}

/// Tokens are exiled too, so nothing sees them die.
#[test]
fn corpseweaver_prodigy() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::corpseweaver_prodigy());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, theirs);
    assert!(g.exile.iter().any(|c| c.id == theirs));
    gains(&mut g, 0, 1);
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert_eq!(g.players[0].graveyard.iter().filter(|c| c.definition.name == "Bridge from Below").count(), 1);
}

/// Your opponents, until your next turn.
#[test]
fn failure_comply() {
    let mut g = pod(2);
    let card = bury(&mut g, 0, catalog::failure_comply());
    flood(&mut g, 0);
    script(&mut g, [DecisionAnswer::NamedCard("Lightning Bolt".into())]);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastAftermath { card_id: card, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(!may_cast(&g, 1, catalog::lightning_bolt(), &[Target::Player(0)]), "{}", asked(&g));
    assert!(may_cast(&g, 1, catalog::shock(), &[Target::Player(0)]));
    assert!(may_cast(&g, 0, catalog::lightning_bolt(), &[Target::Player(1)]));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!may_cast(&g, 1, catalog::lightning_bolt(), &[Target::Player(0)]));
    until(&mut g, 0, TurnStep::Upkeep);
    assert!(may_cast(&g, 1, catalog::lightning_bolt(), &[Target::Player(0)]));
}

/// The spell's controller makes the copy and has it.
#[test]
fn meletis_charlatan() {
    let mut g = pod(2);
    let trick = ready(&mut g, 0, catalog::meletis_charlatan());
    let opt = announce(&mut g, 1, catalog::inspiration(), &[Target::Player(1)]);
    assert!(activate(&mut g, trick, 0, &[perm(opt)]));
    assert_eq!((held(&g, 0), held(&g, 1)), (0, 4));
}

/// Only in the declare attackers step, and only for a player who was attacked.
#[test]
fn command_of_unsummoning() {
    let mut g = pod(3);
    let bears: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    assert!(!may_cast(&g, 1, catalog::command_of_unsummoning(), &[perm(bears[0])]));
    assert!(attack_all(&mut g, &[(bears[0], 1), (bears[1], 1)]));
    assert!(!may_cast(&g, 2, catalog::command_of_unsummoning(), &[perm(bears[0])]));
    assert!(!may_cast(&g, 1, catalog::command_of_unsummoning(), &[perm(bears[0]), perm(bears[0])]));
    cast_by(&mut g, 1, catalog::command_of_unsummoning(), &[perm(bears[0]), perm(bears[1])]);
    assert_eq!(held(&g, 0), 2);
}

/// One enchantment card for each green card shown.
#[test]
fn rofellos_gift() {
    let mut g = pod(2);
    let green: Vec<_> = (0..2).map(|_| hand(&mut g, 0, catalog::grizzly_bears())).collect();
    for _ in 0..3 {
        bury(&mut g, 0, catalog::glorious_anthem());
    }
    script(&mut g, [DecisionAnswer::Cards(green)]);
    cast(&mut g, catalog::rofellos_gift(), &[]);
    let anthems = g.players[0].hand.iter().filter(|c| c.definition.name == "Glorious Anthem").count();
    assert_eq!(anthems, 2, "{}", asked(&g));
}

/// The mana comes in the next main phase, as much as the spell was worth.
#[test]
fn scattering_stroke() {
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::craw_wurm());
    let wurm = announce(&mut g, 1, catalog::opportunity(), &[Target::Player(1)]);
    script(&mut g, [yes(), yes(), yes()]);
    cast_by(&mut g, 0, catalog::scattering_stroke(), &[perm(wurm)]);
    assert!(in_graveyard(&g, 1, wurm));
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert_eq!(g.players[0].mana_pool.total(), 6, "{}", asked(&g));
}

/// Borg, artifact, and nothing else it was.
#[test]
fn assimilation_assessor() {
    let mut g = pod(2);
    let bear = bury(&mut g, 1, catalog::grizzly_bears());
    let borg = enters(&mut g, 0, catalog::assimilation_assessor());
    g.clear_sickness(borg);
    assert!(g.exile.iter().any(|c| c.id == bear));
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    assert!(attack(&mut g, borg, 1));
    let c = g.computed_permanent(bear).unwrap();
    assert_eq!((c.controller, c.power, c.subtypes().creature_types.clone().into_iter().collect::<Vec<_>>()), (0, 3, vec![CreatureType::Borg]));
}

/// Two counters a helper, there as it enters.
#[test]
fn ancient_imperiosaur() {
    let mut g = pod(2);
    let helpers: Vec<_> = (0..3).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    let rex = hand(&mut g, 0, catalog::ancient_imperiosaur());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    let cast = GameAction::CastSpellConvoke {
        card_id: rex,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
        convoke_creatures: helpers,
    };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert_eq!(pt(&g, rex), (12, 12));
}

/// Cheaper by an Aura each; and a card when the Aura goes on something of yours already modified.
#[test]
fn pearl_ear_imperial_advisor() {
    let mut g = pod(2);
    let fox = ready(&mut g, 0, catalog::pearl_ear_imperial_advisor());
    cast(&mut g, catalog::holy_strength(), &[perm(fox)]);
    assert_eq!(held(&g, 0), 0, "not yet modified");
    let id = hand(&mut g, 0, catalog::glorious_anthem());
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add(Color::White, 2);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    cast(&mut g, catalog::holy_strength(), &[perm(fox)]);
    assert_eq!(held(&g, 0), 1);
}

/// What it ate stays eaten: flying outlasts the counters.
#[test]
fn hellkite_hatchling() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    let whelp = announce(&mut g, 0, catalog::hellkite_hatchling(), &[]);
    while g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Cards(vec![bear]))).unwrap();
    assert!(!on_board(&g, bear) && flying(&g, whelp) && pt(&g, whelp) == (3, 3));
    g.battlefield_find_mut(whelp).unwrap().remove_counters(CounterType::PlusOnePlusOne, 1);
    assert!(flying(&g, whelp) && has(&g, whelp, Keyword::Trample));
    let hungry = enters(&mut g, 1, catalog::hellkite_hatchling());
    assert!(!flying(&g, hungry));
}

/// The price is the target's mana value, all or nothing.
#[test]
fn behemoth_of_vault_0() {
    for (def, left, gone) in [(catalog::hill_giant(), 0, true), (catalog::craw_wurm(), 4, false)] {
        let mut g = pod(2);
        let robot = enters(&mut g, 0, catalog::behemoth_of_vault_0());
        let theirs = ready(&mut g, 1, def);
        script(&mut g, [yes()]);
        destroy(&mut g, robot);
        assert_eq!((g.players[0].energy, !on_board(&g, theirs)), (left, gone), "{}", asked(&g));
    }
}

/// Three other cards from the graveyard, and its own cost.
#[test]
fn confession_dial() {
    let mut g = pod(2);
    let dial = ready(&mut g, 0, catalog::confession_dial());
    let legend = bury(&mut g, 0, catalog::isamaru_hound_of_konda());
    let rest: Vec<_> = (0..3).map(|_| bury(&mut g, 0, catalog::island())).collect();
    assert!(activate(&mut g, dial, 0, &[perm(legend)]));
    flood(&mut g, 0);
    g.perform_action(GameAction::CastEscape { card_id: legend, target: None, additional_targets: vec![], mode: None, x_value: None, exile_cards: rest.clone() }).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, legend) && rest.iter().all(|r| g.exile.iter().any(|c| c.id == *r)));
}

/// The stolen creature attacks the player it was taken from.
#[test]
fn midnight_crusader_shuttle() {
    let mut g = pod(3);
    let bus = ready(&mut g, 0, catalog::midnight_crusader_shuttle());
    let crew = ready(&mut g, 0, catalog::grizzly_bears());
    let giant = ready(&mut g, 1, catalog::hill_giant());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::Crew { vehicle: bus, crew_creatures: vec![crew] }).unwrap();
    drain_stack(&mut g);
    script(&mut g, [DecisionAnswer::Amount(1), DecisionAnswer::Cards(vec![giant])]);
    fight_out(&mut g, &[(bus, 1)], &[]);
    assert_eq!((g.players[1].life, g.players[2].life), (20 - 3 - 3, 20), "{}", asked(&g));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(g.battlefield_find(giant).unwrap().controller, 1);
}

/// Every combat phase of their next turn, and that turn only.
#[test]
fn empty_city_ruse() {
    let mut g = pod(2);
    cast(&mut g, catalog::empty_city_ruse(), &[Target::Player(1)]);
    let fought = |g: &mut GameState| {
        let mut seen = false;
        while !(g.active_player_idx == 1 && g.step == TurnStep::PostCombatMain) {
            seen |= g.active_player_idx == 1 && g.step == TurnStep::BeginCombat;
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        seen
    };
    assert!(!fought(&mut g));
    until(&mut g, 0, TurnStep::Upkeep);
    assert!(fought(&mut g));
}

/// Nothing to it and nothing from it, until your next turn.
#[test]
fn kiora_the_tides_fury() {
    let mut g = pod(2);
    let kiora = walker(&mut g, 0, catalog::kiora_the_tides_fury(), 4);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    assert!(loyalty(&mut g, kiora, 1, Some(perm(giant))));
    cast(&mut g, catalog::lightning_bolt(), &[perm(giant)]);
    assert!(on_board(&g, giant));
    until(&mut g, 1, TurnStep::PreCombatMain);
    fight_out_for(&mut g, 1, giant);
    assert_eq!(g.players[0].life, 20);
    until(&mut g, 0, TurnStep::PreCombatMain);
    cast(&mut g, catalog::lightning_bolt(), &[perm(giant)]);
    assert!(!on_board(&g, giant));
}

/// `seat`'s creature attacks the other player, unblocked.
fn fight_out_for(g: &mut GameState, seat: usize, attacker: crabomination::card::CardId) {
    assert!(attack(g, attacker, 1 - seat));
    until(g, seat, TurnStep::PostCombatMain);
}

/// The whole party pays for the search and then for the spell.
#[test]
fn coveted_prize() {
    let mut g = pod(2);
    for def in [catalog::devoted_caretaker(), catalog::cutthroat_il_dal(), catalog::fugitive_wizard(), catalog::nezumi_cutthroat()] {
        ready(&mut g, 0, def);
    }
    let found = g.add_card_to_library(0, catalog::island());
    let giant = hand(&mut g, 0, catalog::hill_giant());
    let prize = hand(&mut g, 0, catalog::coveted_prize());
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add(Color::Black, 1);
    g.priority.player_with_priority = 0;
    script(&mut g, [DecisionAnswer::Search(Some(found)), DecisionAnswer::Cards(vec![giant]), yes()]);
    g.perform_action(GameAction::CastSpell { card_id: prize, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(g.players[0].hand.iter().any(|c| c.id == found) && on_board(&g, giant), "{}", asked(&g));
}

/// X is the hand as the ability resolves, everyone's creatures.
#[test]
fn kagemaro_first_to_suffer() {
    let mut g = pod(2);
    let demon = ready(&mut g, 0, catalog::kagemaro_first_to_suffer());
    for _ in 0..3 {
        hand(&mut g, 0, catalog::island());
    }
    let (giant, wurm) = (ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::craw_wurm()));
    assert_eq!(pt(&g, demon), (3, 3));
    assert!(activate(&mut g, demon, 0, &[]));
    assert!(!on_board(&g, giant));
    assert_eq!(pt(&g, wurm), (3, 1));
}

/// "20+" is a raised roll too (CR 706.2). The lands are found before the die is rolled.
#[test]
fn druid_of_the_emerald_grove() {
    for (roll, lands) in [(5, 0), (12, 1), (20, 2)] {
        let mut g = pod(2);
        let find = |i: usize| DecisionAnswer::Search(Some(g.players[0].library[i].id));
        let answers = [find(3), find(4), DecisionAnswer::DieRoll(roll)];
        script(&mut g, answers);
        enters(&mut g, 0, catalog::druid_of_the_emerald_grove());
        assert_eq!((of_name(&g, "Island").len(), held(&g, 0)), (lands, 2 - lands), "{roll} {}", asked(&g));
        assert_eq!(g.players[0].library.len(), 8);
    }
}

/// A token copy comes along, and one creature with both strikes twice.
#[test]
fn brass_knuckles() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::brass_knuckles(), &[]);
    let pair = of_name(&g, "Brass Knuckles");
    assert_eq!(pair.len(), 2);
    assert!(equip(&mut g, pair[0], bear));
    assert!(!has(&g, bear, Keyword::DoubleStrike));
    assert!(equip(&mut g, pair[1], bear));
    assert!(has(&g, bear, Keyword::DoubleStrike));
}

/// The opponent spends a card from the graveyard, or you may draw.
#[test]
fn gravestorm() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::gravestorm());
    let card = bury(&mut g, 1, catalog::island());
    script(&mut g, [yes(), yes()]);
    upkeep(&mut g, 0);
    assert!(g.exile.iter().any(|c| c.id == card), "{}", asked(&g));
    assert_eq!(held(&g, 0), 0);
    script(&mut g, [yes(), yes()]);
    upkeep(&mut g, 0);
    assert_eq!(held(&g, 0), 1, "{}", asked(&g));
}

/// She keeps her name and the ability, and the counter comes with or without a copy.
#[test]
fn irma_part_time_mutant() {
    let mut g = pod(2);
    let irma = ready(&mut g, 0, catalog::irma_part_time_mutant());
    let angel = ready(&mut g, 0, catalog::serra_angel());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!((name(&g, irma), pt(&g, irma)), ("Irma, Part-Time Mutant", (5, 5)));
    assert!(flying(&g, irma));
    destroy(&mut g, angel);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(pt(&g, irma), (6, 6), "the ability is still hers");
}

/// Epic: X is counted anew each upkeep, and nothing else can be cast.
#[test]
fn neverending_torment() {
    let mut g = pod(2);
    for _ in 0..2 {
        hand(&mut g, 0, catalog::island());
    }
    cast(&mut g, catalog::neverending_torment(), &[Target::Player(1)]);
    assert_eq!(g.players[1].library.len(), 8);
    assert!(!may_cast(&g, 0, catalog::shock(), &[Target::Player(1)]));
    let more = hand(&mut g, 0, catalog::island());
    until(&mut g, 1, TurnStep::PostCombatMain);
    let before = g.players[1].library.len();
    until(&mut g, 0, TurnStep::Draw);
    assert_eq!(before - g.players[1].library.len(), 3);
    let _ = more;
}

/// Everyone pays into the wood for themselves.
#[test]
fn liege_of_the_hollows() {
    let mut g = pod(2);
    let liege = ready(&mut g, 0, catalog::liege_of_the_hollows());
    for seat in 0..2 {
        g.players[seat].mana_pool.add(Color::Green, 4);
    }
    script(&mut g, [DecisionAnswer::Amount(1), DecisionAnswer::Amount(3)]);
    destroy(&mut g, liege);
    let of = |seat| g.battlefield.iter().filter(|c| c.definition.name == "Squirrel" && c.controller == seat).count();
    assert_eq!((of(0), of(1)), (1, 3), "{}", asked(&g));
}

/// "Exactly two"; and the red mana outlasts the step it came in.
#[test]
fn alluring_suitor() {
    let mut g = pod(2);
    let suitor = ready(&mut g, 0, catalog::alluring_suitor());
    let bears: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    let mut three = g.clone();
    assert!(attack_all(&mut three, &[(suitor, 1), (bears[0], 1), (bears[1], 1)]));
    assert_eq!(name(&three, suitor), "Alluring Suitor");
    assert!(attack_all(&mut g, &[(bears[0], 1), (bears[1], 1)]));
    assert_eq!(name(&g, suitor), "Deadly Dancer");
    combat(&mut g);
    assert_eq!(g.players[0].mana_pool.total(), 2);
}

/// Protection from everything for the commanders alone.
#[test]
fn vexilus_praetor() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::vexilus_praetor());
    let cmd = g.players[0].commanders[0];
    let card = g.players[0].command.iter().position(|c| c.id == cmd).map(|i| g.players[0].command.remove(i)).unwrap();
    g.battlefield.push(card);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!may_cast(&g, 1, catalog::shock(), &[perm(cmd)]) && may_cast(&g, 1, catalog::shock(), &[perm(bear)]));
}

/// Only against blue, blocking or blocked, this turn.
#[test]
fn sea_troll() {
    let mut g = pod(2);
    let troll = ready(&mut g, 0, catalog::sea_troll());
    let (blue, green) = (ready(&mut g, 1, catalog::merfolk_of_the_pearl_trident()), ready(&mut g, 1, catalog::grizzly_bears()));
    assert!(!activate(&mut g.clone(), troll, 0, &[]));
    assert!(attack(&mut g, troll, 1));
    let mut other = g.clone();
    assert!(block(&mut other, &[(green, troll)]));
    assert!(!activate(&mut other, troll, 0, &[]));
    assert!(block(&mut g, &[(blue, troll)]));
    assert!(activate(&mut g, troll, 0, &[]));
}

/// A noncreature spell, free, for five mana's worth of tapping.
#[test]
fn yue_the_moon_spirit() {
    let mut g = pod(2);
    let yue = ready(&mut g, 0, catalog::yue_the_moon_spirit());
    let (bear, cards) = (hand(&mut g, 0, catalog::grizzly_bears()), hand(&mut g, 0, catalog::tidings()));
    script(&mut g, [DecisionAnswer::Cards(vec![cards]), yes()]);
    assert!(activate(&mut g, yue, 0, &[]));
    assert!(g.players[0].hand.iter().any(|c| c.id == bear) && in_graveyard(&g, 0, cards), "{}", asked(&g));
    assert_eq!(held(&g, 0), 5);
}

/// Each attacker turned on someone else, never on its own controller.
#[test]
fn windshaper_planetar() {
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1));
    script(&mut g, [DecisionAnswer::Target(Target::Player(2)), DecisionAnswer::Mode(1), yes()]);
    cast_by(&mut g, 1, catalog::windshaper_planetar(), &[]);
    combat(&mut g);
    assert_eq!((g.players[0].life, g.players[1].life + g.players[2].life), (20, 38), "{}", asked(&g));
}
