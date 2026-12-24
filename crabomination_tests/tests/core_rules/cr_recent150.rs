//! The hundred-twenty-third / -fourth Commander runs: CR 602.2 — equip,
//! fortify, reconfigure, crew, saddle, cycling and ninjutsu are activated
//! abilities that use the stack; they attach / animate / draw / deploy as
//! they resolve, and an illegal target by then does nothing (CR 608.2b).
//! The hundred-twenty-sixth: CR 117.3c — the caster / activator, not the
//! active player, receives priority next (Commander games).
//! The hundred-ninety-first: an effect that asks a prompting seat does nothing
//! until the answer is in (`scripts/audit_swallowed_suspend.py`).
//! The two-hundred-eighteenth: what a cost, a regeneration or a counter does to
//! a permanent is announced like anything else.
//! The hundred-sixty-seventh: CR 603.3b — a prompting attacker orders its
//! declaration's attack triggers.

use crabomination::card::{CardId, CounterType};
use crabomination::catalog;
use crabomination::game::types::{GameAction, StackItem, Target, TurnStep};
use crabomination::game::*;

fn main_phase(g: &mut GameState, seat: usize) {
    g.step = TurnStep::PreCombatMain;
    g.active_player_idx = seat;
    g.priority.player_with_priority = seat;
}

fn equip(g: &mut GameState, equipment: CardId, target: CardId) {
    g.perform_action(GameAction::Equip { equipment, target }).expect("equip");
}

fn attached(g: &GameState, id: CardId) -> Option<CardId> {
    g.battlefield_find(id).and_then(|c| c.attached_to)
}

fn activated_on_stack(g: &GameState, source: CardId) -> usize {
    g.stack.iter().filter(|it| matches!(it, StackItem::Trigger { source: s, activated: true, .. } if *s == source)).count()
}

/// CR 602.2a / 702.6a — "Equip [cost]" is an activated ability: paid, it goes
/// on the stack and the Equipment attaches only as it resolves.
#[test]
fn cr_602_2a_equip_uses_the_stack() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::bonesplitter());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(1);
    equip(&mut g, sword, bear);
    assert_eq!(g.players[0].mana_pool.total(), 0, "the cost is paid at activation");
    assert_eq!(attached(&g, sword), None);
    assert_eq!(activated_on_stack(&g, sword), 1);
    drain_stack(&mut g);
    assert_eq!(attached(&g, sword), Some(bear));
    assert_eq!(g.computed_permanent(bear).unwrap().power, 4);
}

/// CR 608.2b — the equip's only target died in response: the ability does
/// nothing and the Equipment stays on its old host.
#[test]
fn cr_608_2b_equip_does_nothing_if_its_target_died() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::bonesplitter());
    let old = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.battlefield_find_mut(sword).unwrap().attached_to = Some(old);
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(1);
    equip(&mut g, sword, bear);
    g.remove_to_graveyard_with_triggers(bear);
    drain_stack(&mut g);
    assert_eq!(attached(&g, sword), Some(old));
}

/// CR 608.2b / 702.6a — "target creature you control" is re-checked: a
/// target stolen in response is illegal, and the Equipment doesn't move.
#[test]
fn cr_608_2b_equip_target_stolen_in_response_is_illegal() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::bonesplitter());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(1);
    equip(&mut g, sword, bear);
    g.battlefield_find_mut(bear).unwrap().controller = 1;
    drain_stack(&mut g);
    assert_eq!(attached(&g, sword), None);
}

/// CR 400.7 / 608.2b — an Equipment that left the battlefield before its
/// equip resolved attaches nothing; the creature is untouched.
#[test]
fn cr_608_2b_equip_from_a_departed_equipment_does_nothing() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::bonesplitter());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(1);
    equip(&mut g, sword, bear);
    g.remove_to_graveyard_with_triggers(sword);
    drain_stack(&mut g);
    assert!(g.battlefield_find(sword).is_none());
    assert_eq!(g.computed_permanent(bear).unwrap().power, 2);
}

/// Valiant (an ability word, CR 207.2c) / CR 115.1 — an equip ability targets: the creature it
/// targets became the target of an ability its controller controls, so
/// Heartfire Hero's valiant counter lands — once, the first time each turn.
#[test]
fn valiant_hears_an_equip_targeting_it() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::bonesplitter());
    let hero = g.add_card_to_battlefield(0, catalog::heartfire_hero());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(1);
    equip(&mut g, sword, hero);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(hero).unwrap().counter_count(CounterType::PlusOnePlusOne), 1);
    assert_eq!(attached(&g, sword), Some(hero));
}

/// CR 702.67a — fortify is equip's land twin: on the stack, then attached.
#[test]
fn cr_702_67a_fortify_uses_the_stack() {
    let mut g = two_player_game();
    let garrison = g.add_card_to_battlefield(0, catalog::darksteel_garrison());
    let land = g.add_card_to_battlefield(0, catalog::plains());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(3);
    equip(&mut g, garrison, land);
    assert_eq!(attached(&g, garrison), None);
    drain_stack(&mut g);
    assert_eq!(attached(&g, garrison), Some(land));
}

/// CR 702.151a — both reconfigure abilities use the stack: the attach waits
/// for resolution (it is still a creature meanwhile), and so does the
/// unattach.
#[test]
fn cr_702_151a_reconfigure_attach_and_unattach_use_the_stack() {
    let mut g = two_player_game();
    let sash = g.add_card_to_battlefield(0, catalog::lion_sash());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::Reconfigure { equipment: sash, target: Some(bear) }).expect("reconfigure");
    assert_eq!(attached(&g, sash), None);
    assert!(g.computed_permanent(sash).is_some_and(|c| c.card_types().contains(&crabomination::card::CardType::Creature)), "still a creature on the stack");
    drain_stack(&mut g);
    assert_eq!(attached(&g, sash), Some(bear));
    g.players[0].mana_pool.add_colorless(2);
    g.perform_action(GameAction::Reconfigure { equipment: sash, target: None }).expect("unattach");
    assert_eq!(attached(&g, sash), Some(bear));
    drain_stack(&mut g);
    assert_eq!(attached(&g, sash), None);
}

/// CR 702.6a / 307.5 — equip is sorcery-speed: with its own equip on the
/// stack, the stack isn't empty, so a second activation is refused.
#[test]
fn cr_702_6a_a_second_equip_waits_for_an_empty_stack() {
    let mut g = two_player_game();
    let sword = g.add_card_to_battlefield(0, catalog::bonesplitter());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let other = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add_colorless(2);
    equip(&mut g, sword, bear);
    assert!(matches!(
        g.perform_action(GameAction::Equip { equipment: sword, target: other }),
        Err(GameError::SorcerySpeedOnly)
    ));
}


fn cycle(g: &mut GameState, card: CardId) {
    g.perform_action(GameAction::Cycle { card_id: card, x_value: None }).expect("cycle");
}

/// CR 702.29a / 602.2a — cycling's draw is an activated ability on the stack;
/// the discard is its cost, paid at activation.
#[test]
fn cr_702_29a_cycling_draws_as_its_ability_resolves() {
    let mut g = two_player_game();
    let sandbar = g.add_card_to_hand(0, catalog::lonely_sandbar());
    g.add_card_to_library(0, catalog::island());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
    cycle(&mut g, sandbar);
    assert!(g.players[0].graveyard.iter().any(|c| c.id == sandbar), "discarded as the cost");
    assert!(g.players[0].hand.is_empty(), "no draw yet");
    assert_eq!(activated_on_stack(&g, sandbar), 1);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), 1);
}

/// CR 702.29a / 701.6a — Stifle counters the cycling ability: the card stays
/// discarded and nothing is drawn.
#[test]
fn cr_702_29a_a_countered_cycling_draws_nothing() {
    let mut g = two_player_game();
    let sandbar = g.add_card_to_hand(0, catalog::lonely_sandbar());
    g.add_card_to_library(0, catalog::island());
    let stifle = g.add_card_to_hand(1, catalog::stifle());
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
    cycle(&mut g, sandbar);
    g.perform_action(GameAction::PassPriority).expect("pass");
    g.players[1].mana_pool.add(crabomination::mana::Color::Blue, 1);
    let ability = g.top_ability_of(sandbar).expect("the cycling ability");
    g.perform_action(GameAction::CastSpell {
        card_id: stifle,
        target: Some(Target::Permanent(ability)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Stifle");
    drain_stack(&mut g);
    assert!(g.players[0].hand.is_empty());
    assert!(g.players[0].graveyard.iter().any(|c| c.id == sandbar));
}

/// CR 707.10 — a copied cycling ability draws again: Rings of Brighthearth.
#[test]
fn rings_of_brighthearth_copies_a_cycling_draw() {
    let mut g = two_player_game();
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([crabomination::decision::DecisionAnswer::Bool(true)]));
    g.add_card_to_battlefield(0, catalog::rings_of_brighthearth());
    let sandbar = g.add_card_to_hand(0, catalog::lonely_sandbar());
    for _ in 0..2 {
        g.add_card_to_library(0, catalog::island());
    }
    main_phase(&mut g, 0);
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 1);
    g.players[0].mana_pool.add_colorless(2);
    cycle(&mut g, sandbar);
    drain_stack(&mut g);
    assert_eq!(g.players[0].hand.len(), 2);
}

/// CR 702.29a / 602.2a — landcycling's search is the ability: the card is
/// discarded as its cost, and the Mountain reaches the hand only as it
/// resolves. A countered one finds nothing.
#[test]
fn cr_702_29a_landcycling_searches_as_its_ability_resolves() {
    for countered in [false, true] {
        let mut g = two_player_game();
        let cougar = g.add_card_to_hand(0, catalog::chartooth_cougar());
        let mountain = g.add_card_to_library(0, catalog::mountain());
        let stifle = g.add_card_to_hand(1, catalog::stifle());
        main_phase(&mut g, 0);
        g.players[0].mana_pool.add_colorless(2);
        g.perform_action(GameAction::Landcycle { card_id: cougar }).expect("landcycle");
        assert!(g.players[0].graveyard.iter().any(|c| c.id == cougar));
        assert!(g.players[0].hand.is_empty(), "no search yet");
        if countered {
            g.perform_action(GameAction::PassPriority).expect("pass");
            g.players[1].mana_pool.add(crabomination::mana::Color::Blue, 1);
            let ability = g.top_ability_of(cougar).expect("the landcycling ability");
            g.perform_action(GameAction::CastSpell {
                card_id: stifle,
                target: Some(Target::Permanent(ability)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .expect("Stifle");
        }
        drain_stack(&mut g);
        assert_eq!(g.players[0].hand.iter().any(|c| c.id == mountain), !countered);
    }
}

/// CR 702.77a / 602.2a — reinforce's counters land as its ability resolves;
/// a target that died in response gets none (CR 608.2b).
#[test]
fn cr_702_77a_reinforce_uses_the_stack() {
    for dies in [false, true] {
        let mut g = two_player_game();
        let banneret = g.add_card_to_hand(0, catalog::brighthearth_banneret());
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        main_phase(&mut g, 0);
        g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
        g.players[0].mana_pool.add_colorless(1);
        g.perform_action(GameAction::Reinforce { card_id: banneret, target: Target::Permanent(bear) }).expect("reinforce");
        assert_eq!(g.battlefield_find(bear).unwrap().counter_count(CounterType::PlusOnePlusOne), 0);
        if dies {
            g.remove_to_graveyard_with_triggers(bear);
        }
        drain_stack(&mut g);
        assert_eq!(g.battlefield_find(bear).map(|c| c.counter_count(CounterType::PlusOnePlusOne)), (!dies).then_some(1));
    }
}

/// CR 702.122a / 602.2a — crew is an activated ability: the crew taps as the
/// cost, and the Vehicle becomes a creature only as the ability resolves; a
/// countered crew leaves it an artifact with its crew still tapped.
#[test]
fn cr_702_122a_crew_uses_the_stack() {
    for countered in [false, true] {
        let mut g = two_player_game();
        let copter = g.add_card_to_battlefield(0, catalog::smugglers_copter());
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let stifle = g.add_card_to_hand(1, catalog::stifle());
        main_phase(&mut g, 0);
        g.perform_action(GameAction::Crew { vehicle: copter, crew_creatures: vec![bear] }).expect("crew");
        assert!(g.battlefield_find(bear).unwrap().tapped, "the crew is the cost");
        let creature = |g: &GameState| {
            g.computed_permanent(copter).is_some_and(|c| c.card_types().contains(&crabomination::card::CardType::Creature))
        };
        assert!(!creature(&g), "not a creature while its crew is on the stack");
        if countered {
            g.perform_action(GameAction::PassPriority).expect("pass");
            g.players[1].mana_pool.add(crabomination::mana::Color::Blue, 1);
            let ability = g.top_ability_of(copter).expect("the crew ability");
            g.perform_action(GameAction::CastSpell {
                card_id: stifle,
                target: Some(Target::Permanent(ability)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .expect("Stifle");
        }
        drain_stack(&mut g);
        assert_eq!(creature(&g), !countered);
        assert!(g.battlefield_find(bear).unwrap().tapped);
    }
}

/// CR 702.171a / 602.2a — saddle uses the stack: the Mount becomes saddled
/// as the ability resolves, not as the riders tap.
#[test]
fn cr_702_171a_saddle_uses_the_stack() {
    let mut g = two_player_game();
    let grizzly = g.add_card_to_battlefield(0, catalog::drover_grizzly());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    main_phase(&mut g, 0);
    g.perform_action(GameAction::Saddle { mount: grizzly, creatures: vec![bear] }).expect("saddle");
    assert!(g.battlefield_find(bear).unwrap().tapped);
    assert!(!g.battlefield_find(grizzly).unwrap().saddled);
    drain_stack(&mut g);
    assert!(g.battlefield_find(grizzly).unwrap().saddled);
}

/// CR 702.122b / 702.122c / 702.122e — Stifle counters a crew ability: the
/// crew still "crewed" it (Speedway Fanatic's "whenever it crews a Vehicle"
/// hears the payment, so the Vehicle has haste; `crewed_by` holds both), but the
/// Vehicle never "becomes crewed" (Mobilizer Mech's trigger hears only the
/// resolution). Uncountered, the Mech animates the other Vehicle.
#[test]
fn cr_702_122b_crews_at_payment_becomes_crewed_at_resolution() {
    use crabomination::card::{CardType, Keyword, KeywordSlice};
    for countered in [false, true] {
        let mut g = two_player_game();
        let mech = g.add_card_to_battlefield(0, catalog::mobilizer_mech()); // Crew 3
        let chariot = g.add_card_to_battlefield(0, catalog::thundering_chariot());
        let fanatic = g.add_card_to_battlefield(0, catalog::speedway_fanatic()); // 2/1
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        let stifle = g.add_card_to_hand(1, catalog::stifle());
        main_phase(&mut g, 0);
        g.perform_action(GameAction::Crew { vehicle: mech, crew_creatures: vec![fanatic, bear] }).expect("crew");
        if countered {
            g.perform_action(GameAction::PassPriority).expect("pass");
            g.players[1].mana_pool.add(crabomination::mana::Color::Blue, 1);
            let ability = g.top_ability_of(mech).expect("the crew ability");
            g.perform_action(GameAction::CastSpell {
                card_id: stifle,
                target: Some(Target::Permanent(ability)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .expect("Stifle");
        }
        drain_stack(&mut g);
        let creature = |id| g.computed_permanent(id).is_some_and(|c| c.card_types().contains(&CardType::Creature));
        assert_eq!(g.battlefield_find(mech).unwrap().crewed_by, vec![fanatic, bear], "CR 702.122c");
        let haste = g.computed_permanent(mech).unwrap().keywords().has_kw(&Keyword::Haste);
        assert!(haste, "Speedway Fanatic crewed it (countered: {countered})");
        assert_eq!(creature(mech), !countered);
        assert_eq!(creature(chariot), !countered, "Mobilizer Mech's becomes-crewed trigger");
    }
}

/// CR 702.171a — "the first time it becomes saddled each turn" hears the
/// saddle ability resolving (Stubborn Burrowfiend's trigger only matched a
/// Burrowfiend saddling another Mount, never its own saddling).
#[test]
fn stubborn_burrowfiend_triggers_on_becoming_saddled() {
    let mut g = two_player_game();
    let fiend = g.add_card_to_battlefield(0, catalog::stubborn_burrowfiend()); // 2/2, Saddle 2
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.add_card_to_graveyard(0, catalog::grizzly_bears());
    for _ in 0..2 {
        g.add_card_to_library(0, catalog::grizzly_bears());
    }
    main_phase(&mut g, 0);
    g.perform_action(GameAction::Saddle { mount: fiend, creatures: vec![bear] }).expect("saddle");
    drain_stack(&mut g);
    assert_eq!(g.players[0].graveyard.len(), 3, "milled two");
    let c = g.computed_permanent(fiend).unwrap();
    assert_eq!((c.power, c.toughness), (5, 5), "+X/+X, X = 3 creature cards");
}

/// CR 601.2g-h / 702.49a — mana abilities are activated before ninjutsu's
/// costs are paid, so none may sacrifice the attacker the cost returns. With
/// Mycosynth Lattice spending colourless as black, the auto-tapper fed that
/// attacker to Ashnod's Altar and the "return" fetched it from the graveyard:
/// two ninjas paid for each other to the action cap (release pod 31920, 5
/// seats, game 926). Alone, the attacker can't pay; beside another creature,
/// the Altar takes that one.
#[test]
fn cr_601_2h_ninjutsu_mana_cant_sacrifice_the_returned_attacker() {
    use crabomination::game::types::{Attack, AttackTarget};
    for spare in [false, true] {
        let mut g = two_player_game();
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.clear_sickness(bear);
        g.add_card_to_battlefield(0, catalog::ashnods_altar());
        g.add_card_to_battlefield(1, catalog::mycosynth_lattice());
        let elf = spare.then(|| g.add_card_to_battlefield(0, catalog::llanowar_elves()));
        let ninja = g.add_card_to_hand(0, catalog::skullsnatcher());
        g.attacking = vec![Attack { attacker: bear, target: AttackTarget::Player(1) }];
        g.step = TurnStep::DeclareBlockers;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        let res = g.perform_action(GameAction::Ninjutsu { ninja, returning: bear });
        assert_eq!(res.is_ok(), spare, "{res:?}");
        assert!(g.players[0].graveyard.iter().all(|c| c.id != bear), "the attacker was never sacrificed");
        if let Some(elf) = elf {
            assert!(g.players[0].hand.iter().any(|c| c.id == bear), "the attacker returned as the cost");
            assert!(g.players[0].graveyard.iter().any(|c| c.id == elf), "the Altar took the other creature");
        } else {
            assert!(g.battlefield_find(bear).is_some(), "still attacking");
            assert!(g.players[0].hand.iter().any(|c| c.id == ninja), "the ninja stays in hand");
        }
    }
}

/// CR 601.2g-h — an ability's mana is made before its costs are paid, so no
/// mana ability may sacrifice what its sacrifice cost needs. Krark-Clan
/// Ironworks paid Mind Stone's "{1}, {T}, Sacrifice Mind Stone: Draw a card"
/// by sacrificing Mind Stone itself: the draw went through with the
/// Ironworks still on the board and a free {C} floating. It sacrifices itself.
#[test]
fn cr_601_2h_an_ability_cant_pay_its_mana_by_sacrificing_its_own_source() {
    let mut g = two_player_game();
    main_phase(&mut g, 0);
    let stone = g.add_card_to_battlefield(0, catalog::mind_stone());
    let kci = g.add_card_to_battlefield(0, catalog::krark_clan_ironworks());
    g.perform_action(GameAction::ActivateAbility {
        card_id: stone,
        ability_index: 1,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .expect("the Ironworks can pay by sacrificing itself");
    assert!(g.battlefield_find(kci).is_none(), "the Ironworks fed itself");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == stone), "Mind Stone paid its own sacrifice");
    assert_eq!(g.players[0].mana_pool.total(), 1, "{{C}}{{C}} less the {{1}}");
    assert_eq!(g.stack.len(), 1, "the draw is on the stack");
}

/// CR 601.2g-h — a spell's mana is made before its additional costs are paid,
/// so no mana ability may sacrifice the fodder already chosen for them. Fling
/// with its Bear chosen and one {R} floating pays its {1} through Ashnod's
/// Altar, whose lowest-power pick was that same Bear: Fling then took the
/// Hill Giant and dealt 3. The Altar takes the Giant; Fling deals the Bear's 2.
#[test]
fn cr_601_2h_a_spells_mana_cant_sacrifice_its_chosen_fodder() {
    use crabomination::decision::DecisionAnswer;
    let mut g = two_player_game();
    main_phase(&mut g, 0);
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let giant = g.add_card_to_battlefield(0, catalog::hill_giant());
    g.add_card_to_battlefield(0, catalog::ashnods_altar());
    let fling = g.add_card_to_hand(0, catalog::fling());
    g.players[0].manual_mana = true;
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.perform_action(GameAction::CastSpell {
        card_id: fling,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Fling");
    assert!(g.pending_decision.is_some(), "two creatures: the fodder is chosen");
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Target(Target::Permanent(bear)))).expect("the Bear");
    assert!([bear, giant].iter().all(|&c| g.battlefield_find(c).is_none()), "one to the Altar, one to Fling");
    let life = g.players[1].life;
    while !g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(life - g.players[1].life, 2, "Fling deals the chosen Bear's power");
}

/// CR 702.49a / 702.49c / 602.2a — ninjutsu is an activated ability: the
/// unblocked attacker returns to hand as the cost, and the ninja enters
/// tapped and attacking the same defender (here the second opponent of a
/// three-seat pod) only as the ability resolves. Stifled, the attacker stays
/// in hand and the ninja never leaves it.
#[test]
fn cr_702_49a_ninjutsu_uses_the_stack() {
    use crabomination::game::types::{Attack, AttackTarget};
    for countered in [false, true] {
        let mut g = multi_player_game(3);
        let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
        g.clear_sickness(bear);
        let kappa = g.add_card_to_hand(0, catalog::kappa_tech_wrecker());
        let stifle = g.add_card_to_hand(2, catalog::stifle());
        g.attacking = vec![Attack { attacker: bear, target: AttackTarget::Player(2) }];
        g.step = TurnStep::DeclareBlockers;
        g.active_player_idx = 0;
        g.priority.player_with_priority = 0;
        g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
        g.players[0].mana_pool.add_colorless(1);
        g.perform_action(GameAction::Ninjutsu { ninja: kappa, returning: bear }).expect("ninjutsu");
        assert!(g.players[0].hand.iter().any(|c| c.id == bear), "the attacker returned as the cost");
        assert!(g.players[0].hand.iter().any(|c| c.id == kappa), "the ninja waits in hand");
        assert_eq!(activated_on_stack(&g, kappa), 1);
        if countered {
            g.perform_action(GameAction::PassPriority).expect("pass");
            g.perform_action(GameAction::PassPriority).expect("pass");
            g.players[2].mana_pool.add(crabomination::mana::Color::Blue, 1);
            let ability = g.top_ability_of(kappa).expect("the ninjutsu ability");
            g.perform_action(GameAction::CastSpell {
                card_id: stifle,
                target: Some(Target::Permanent(ability)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .expect("Stifle");
        }
        drain_stack(&mut g);
        assert_eq!(g.players[0].hand.iter().any(|c| c.id == kappa), countered);
        assert_eq!(g.attack_for(kappa).map(|a| a.target), (!countered).then_some(AttackTarget::Player(2)));
        assert_eq!(g.battlefield_find(kappa).map(|c| c.tapped), (!countered).then_some(true));
    }
}

/// CR 117.3c — "If a player has priority when they cast a spell, activate an
/// ability, or take a special action, that player receives priority
/// afterward." A non-active seat's Bolt and cycling leave it holding
/// priority; the spell resolves once every seat passes in turn from there.
/// Duels keep the active-player hand-off (`priority_to_actor` is off).
#[test]
fn cr_117_3c_the_caster_receives_priority_after_casting() {
    for commander in [true, false] {
        let mut g = multi_player_game(3);
        if commander {
            g.apply_format(crabomination::format::Format::Commander);
        }
        let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
        let sandbar = g.add_card_to_hand(1, catalog::lonely_sandbar());
        let hand = g.players[1].hand.len() - 1;
        g.add_card_to_library(1, catalog::island());
        main_phase(&mut g, 0);
        g.priority.player_with_priority = 1;
        g.priority.consecutive_passes = 1;
        g.players[1].mana_pool.add(crabomination::mana::Color::Red, 1);
        g.players[1].mana_pool.add(crabomination::mana::Color::Blue, 1);
        let life = g.players[0].life;
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Player(0)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("Bolt");
        if !commander {
            assert_eq!(g.priority.player_with_priority, 0, "a duel pool's hand-off");
            continue;
        }
        assert_eq!(g.priority.player_with_priority, 1, "after the cast");
        cycle(&mut g, sandbar);
        assert_eq!(g.priority.player_with_priority, 1, "after the cycling");
        assert_eq!(g.stack.len(), 2);
        // Seats 1, 2, 0 pass in turn: the cycling resolves only on the third.
        for _ in 0..2 {
            g.perform_action(GameAction::PassPriority).expect("pass");
            assert_eq!(g.stack.len(), 2, "resolved before every seat passed");
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
        assert_eq!(g.stack.len(), 1);
        assert_eq!(g.players[1].hand.len(), hand, "the cycling drew (Bolt and Sandbar left)");
        drain_stack(&mut g);
        assert_eq!(g.players[0].life, life - 3);
    }
}

/// CR 117.3c / 116.2b — turning a face-down creature face up is a special
/// action: its player keeps priority and the passes before it start over, so
/// the active player still gets a chance before the step ends.
#[test]
fn cr_117_3c_a_special_action_restarts_the_round_of_passes() {
    let mut g = multi_player_game(3);
    g.apply_format(crabomination::format::Format::Commander);
    let cutthroat = g.add_card_to_hand(1, catalog::zombie_cutthroat());
    main_phase(&mut g, 1);
    g.players[1].mana_pool.add_colorless(3);
    g.perform_action(GameAction::CastFaceDown { card_id: cutthroat }).expect("face down");
    drain_stack(&mut g);
    main_phase(&mut g, 0);
    g.perform_action(GameAction::PassPriority).expect("seat 0 passes");
    assert_eq!(g.priority.player_with_priority, 1);
    g.perform_action(GameAction::TurnFaceUp { card_id: cutthroat }).expect("morph: pay 5 life");
    assert_eq!(g.priority.player_with_priority, 1, "the actor keeps priority");
    g.perform_action(GameAction::PassPriority).expect("seat 1 passes");
    g.perform_action(GameAction::PassPriority).expect("seat 2 passes");
    assert_eq!(g.step, TurnStep::PreCombatMain, "seat 0 hasn't passed since the special action");
    assert_eq!(g.priority.player_with_priority, 0);
}

// ── The hundred-thirty-first: CR 115.7a "change the target" vs 115.7d "choose new targets" ──

/// Seat 0's Lightning Bolt at seat 1's first bear (seat 1 has two), and seat
/// 0's own repointing source.
fn own_bolt_at_their_bear() -> (GameState, CardId, CardId, CardId) {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    main_phase(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Permanent(bear)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("bolt");
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    (g, bolt, bear, src)
}

fn spell_target(g: &GameState, spell: CardId) -> Option<Target> {
    g.stack.iter().find_map(|s| match s {
        StackItem::Spell { card, target, .. } if card.id == spell => target.clone(),
        _ => None,
    })
}

/// CR 115.7d — "choose new targets" may leave a target unchanged; CR 115.7a —
/// "change the target" must move it when another legal target exists. Both
/// shared the must-move walk, so Redirect / Wild Ricochet / Psychic Battle's
/// winner always moved a spell already aimed where they wanted it.
#[test]
fn cr_115_7d_choose_new_targets_may_keep_but_115_7a_change_must_move() {
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::effects::EffectContext;
    for (effect, moves) in [
        (Effect::ChangeSpellTarget { what: Selector::Target(0) }, true),
        (Effect::ChooseNewTargetsForSpell { what: Selector::Target(0) }, false),
    ] {
        let (mut g, bolt, bear, src) = own_bolt_at_their_bear();
        g.resolve_effect(&effect, &EffectContext::for_ability(src, 0, Some(Target::Permanent(bolt)))).expect("repoint");
        assert_eq!(spell_target(&g, bolt) != Some(Target::Permanent(bear)), moves, "{effect:?}");
    }
}

/// CR 115.7d — the original may stay "even if illegal", but a default that
/// keeps one would fizzle the spell: it moves to the spell's side instead.
#[test]
fn cr_115_7d_an_original_gone_illegal_moves_to_the_spells_side() {
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::effects::EffectContext;
    let (mut g, bolt, bear, src) = own_bolt_at_their_bear();
    g.resolve_effect(
        &Effect::Destroy { what: Selector::Target(0) },
        &EffectContext::for_ability(src, 1, Some(Target::Permanent(bear))),
    )
    .expect("destroy");
    g.resolve_effect(
        &Effect::ChooseNewTargetsForSpell { what: Selector::Target(0) },
        &EffectContext::for_ability(src, 0, Some(Target::Permanent(bolt))),
    )
    .expect("redirect");
    let to = spell_target(&g, bolt).expect("a target");
    let theirs = match &to {
        Target::Player(p) => *p == 1,
        Target::Permanent(id) => g.battlefield_find(*id).is_some_and(|c| c.controller == 1),
    };
    assert!(theirs, "moved onto seat 1's side, got {to:?}");
}

/// Ward triggers on `spell` from `warded` sitting on the stack.
fn ward_triggers_on(g: &GameState, warded: CardId, spell: CardId) -> usize {
    g.stack
        .iter()
        .filter(|s| matches!(s, StackItem::Trigger { source, effect, target: Some(Target::Permanent(t)), .. }
            if *source == warded && *t == spell && matches!(**effect, crabomination::effect::Effect::CounterUnless { .. })))
        .count()
}

/// CR 115.7 / 702.21a — a spell whose target is changed to a warded permanent
/// makes it "become the target": ward triggers (it heard only casts and
/// activations, so a Spellskite-style redirect onto it was free).
#[test]
fn cr_702_21a_ward_triggers_when_a_target_is_changed_to_it() {
    use crabomination::effect::{Effect, Selector};
    use crabomination::game::effects::EffectContext;
    let (mut g, bolt, _bear, _src) = own_bolt_at_their_bear();
    let adrix = g.add_card_to_battlefield(1, catalog::adrix_and_nev_twincasters());
    assert_eq!(ward_triggers_on(&g, adrix, bolt), 0);
    g.resolve_effect(
        &Effect::RedirectSpellTargetToSelf { what: Selector::Target(0) },
        &EffectContext::for_ability(adrix, 1, Some(Target::Permanent(bolt))),
    )
    .expect("redirect");
    assert_eq!(spell_target(&g, bolt), Some(Target::Permanent(adrix)));
    assert_eq!(ward_triggers_on(&g, adrix, bolt), 1, "ward hears the target change");
}

/// CR 707.10c / 702.21a — a copy aimed at a warded permanent is a new spell
/// that targets it: its ward triggers again, on the copy.
#[test]
fn cr_707_10c_a_copy_aimed_at_a_warded_permanent_triggers_ward() {
    use crabomination::effect::{Effect, Selector, Value};
    use crabomination::game::effects::EffectContext;
    let mut g = two_player_game();
    let adrix = g.add_card_to_battlefield(1, catalog::adrix_and_nev_twincasters());
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    main_phase(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Permanent(adrix)), additional_targets: vec![], mode: None, x_value: None,
    })
    .expect("bolt");
    assert_eq!(ward_triggers_on(&g, adrix, bolt), 1, "the cast's ward");
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.resolve_effect(
        &Effect::CopySpell { what: Selector::Target(0), count: Value::ONE },
        &EffectContext::for_ability(src, 0, Some(Target::Permanent(bolt))),
    )
    .expect("copy");
    let copy = g
        .stack
        .iter()
        .find_map(|s| match s {
            StackItem::Spell { card, target: Some(Target::Permanent(t)), .. } if card.id != bolt && *t == adrix => {
                Some(card.id)
            }
            _ => None,
        })
        .expect("a copy aimed at Adrix");
    assert_eq!(ward_triggers_on(&g, adrix, copy), 1, "the copy's own ward");
}

/// CR 702.21a — ward hears every target an activated ability names: a warded
/// creature as Fire Shrine Keeper's second target charged no toll.
#[test]
fn cr_702_21a_ward_triggers_on_an_activated_abilitys_second_target() {
    let mut g = two_player_game();
    let keeper = g.add_card_to_battlefield(0, catalog::fire_shrine_keeper());
    g.clear_sickness(keeper);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let adrix = g.add_card_to_battlefield(1, catalog::adrix_and_nev_twincasters());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 8);
    main_phase(&mut g, 0);
    g.perform_action(GameAction::ActivateAbility {
        card_id: keeper,
        ability_index: 0,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![Target::Permanent(adrix)],
        x_value: None,
        mode: None,
    })
    .expect("activate");
    assert_eq!(ward_triggers_on(&g, adrix, keeper), 1, "the second slot's ward");
}

/// CR 603.7d / 702.21a — a reflexive "when you do" trigger's targets become
/// targets as it goes on the stack: its ward triggers (a headless controller's
/// payoff was pushed straight onto the stack, past the trigger path's ward).
#[test]
fn cr_603_7d_a_reflexive_trigger_aimed_at_a_warded_creature_triggers_ward() {
    use crabomination::card::SelectionRequirement as R;
    use crabomination::effect::{Effect, Selector, Value};
    use crabomination::game::effects::EffectContext;
    let mut g = two_player_game();
    let adrix = g.add_card_to_battlefield(1, catalog::adrix_and_nev_twincasters());
    let src = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    main_phase(&mut g, 0);
    let body = Effect::DealDamage {
        to: Selector::TargetFiltered { slot: 0, filter: R::Creature.and(R::ControlledByOpponent) },
        amount: Value::Const(1),
    };
    g.resolve_effect(&Effect::ReflexiveTrigger { body: Box::new(body) }, &EffectContext::for_ability(src, 0, None))
        .expect("reflexive");
    assert_eq!(ward_triggers_on(&g, adrix, src), 1, "the payoff's ward");
}

/// CR 603.3d / 702.21a — a triggered ability's targets become targets as it
/// goes on the stack, whichever dispatcher pushes it: a self-ETB trigger
/// (Ravenous Chupacabra) and a dies trigger (Bogardan Firefiend) aimed at a
/// warded creature pay its ward. The dispatchers that push a headless seat's
/// trigger directly skipped the main trigger path's ward.
#[test]
fn cr_603_3d_etb_and_dies_triggers_aimed_at_a_warded_creature_trigger_ward() {
    let mut g = two_player_game();
    let adrix = g.add_card_to_battlefield(1, catalog::adrix_and_nev_twincasters());
    let chupa = g.add_card_to_battlefield(0, catalog::ravenous_chupacabra());
    main_phase(&mut g, 0);
    g.fire_self_etb_triggers(chupa, 0);
    assert_eq!(ward_triggers_on(&g, adrix, chupa), 1, "the ETB trigger's ward");

    let mut g = two_player_game();
    let adrix = g.add_card_to_battlefield(1, catalog::adrix_and_nev_twincasters());
    let fiend = g.add_card_to_battlefield(0, catalog::bogardan_firefiend());
    main_phase(&mut g, 0);
    g.remove_to_graveyard_with_triggers(fiend);
    assert_eq!(ward_triggers_on(&g, adrix, fiend), 1, "the dies trigger's ward");
}

/// CR 601.2c / 603.3d — Psychic Battle hears a player choose a triggered
/// ability's targets whichever dispatcher pushes it (a dies trigger here).
#[test]
fn cr_603_3d_psychic_battle_hears_a_dies_trigger_choose_its_target() {
    let mut g = two_player_game();
    let battle = g.add_card_to_battlefield(1, catalog::psychic_battle());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let fiend = g.add_card_to_battlefield(0, catalog::bogardan_firefiend());
    main_phase(&mut g, 0);
    g.remove_to_graveyard_with_triggers(fiend);
    assert!(
        g.stack.iter().any(|s| matches!(s, StackItem::Trigger { source, .. } if *source == battle)),
        "Psychic Battle triggered"
    );
}

/// CR 603.3 / 704.5d — a mana token sacrificed to pay Strict Proctor's tax on
/// another permanent's ETB trigger is swept before anyone gets priority. The
/// tax is paid inside the resolution's trigger dispatch, after that dispatch
/// drained the payment queue: the token sat in the graveyard, unheard, until
/// the next action (audit pod seed 3190090, Eldrazi Spawn paying for a trigger
/// on an Alien Warrior's entry).
#[test]
fn cr_704_5d_a_token_sacrificed_for_an_etb_tax_is_swept_with_the_action() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    main_phase(&mut g, 0);
    g.decider = Box::new(ScriptedDecider::new(vec![DecisionAnswer::Bool(true)]));
    g.add_card_to_battlefield(0, catalog::strict_proctor());
    g.add_card_to_battlefield(0, catalog::soul_warden());
    let spawn = crabomination_base::tokens::eldrazi_spawn_token();
    let spawns = [g.add_token_to_battlefield(0, &spawn), g.add_token_to_battlefield(0, &spawn)];
    let bears = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(crabomination::mana::Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell { card_id: bears, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("cast");
    while g.battlefield_find(bears).is_none() {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert!(spawns.iter().all(|&s| g.battlefield_find(s).is_none()), "both Spawns paid the {{2}} tax");
    assert!(g.players.iter().all(|p| p.graveyard.iter().all(|c| !c.is_token)), "no token survives the action");
}

/// CR 605.3a / 106.4 — the auto-tapper reaches every self-sacrificing mana
/// source: a {2} off two Eldrazi Spawns. The first Spawn, gone once
/// sacrificed, was re-picked for the second pip and the payment gave up
/// after one mana (every Spawn / Treasure board paid at most one of them).
#[test]
fn cr_605_3a_auto_tap_spends_two_sacrificed_mana_sources() {
    let mut g = two_player_game();
    main_phase(&mut g, 0);
    let spawn = crabomination_base::tokens::eldrazi_spawn_token();
    for _ in 0..2 {
        g.add_token_to_battlefield(0, &spawn);
    }
    let stone = g.add_card_to_hand(0, catalog::mind_stone());
    g.perform_action(GameAction::CastSpell { card_id: stone, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("Mind Stone is paid by the two Spawns");
    assert!(g.battlefield.iter().all(|c| !c.is_token), "both Spawns were sacrificed");
}

/// CR 605.3b — a payment that comes up short after sacrificing a mana source
/// keeps what it can't undo. Mana Leak's {3} auto-paid by a seat with two
/// Eldrazi Spawns sacrifices both and still fails: the Spawns' {C}{C} floats
/// and both deaths trigger Blood Artist. The rollback restored only the pool
/// and the taps, so the mana and the death events vanished with the Spawns.
#[test]
fn cr_605_3b_a_short_payment_keeps_its_sacrificed_sources_mana_and_deaths() {
    use crabomination::mana::Color;
    let mut g = two_player_game();
    main_phase(&mut g, 0);
    let spawn = crabomination_base::tokens::eldrazi_spawn_token();
    for _ in 0..2 {
        g.add_token_to_battlefield(0, &spawn);
    }
    g.add_card_to_battlefield(0, catalog::blood_artist());
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    g.players[0].mana_pool.add(Color::Green, 1);
    g.players[0].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("Bears cast");
    g.priority.player_with_priority = 1;
    let leak = g.add_card_to_hand(1, catalog::mana_leak());
    g.players[1].mana_pool.add(Color::Blue, 1);
    g.players[1].mana_pool.add_colorless(1);
    g.perform_action(GameAction::CastSpell {
        card_id: leak,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Mana Leak cast");
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    assert!(g.players[0].graveyard.iter().any(|c| c.id == bear), "two Spawns can't pay {{3}}");
    assert!(g.battlefield.iter().all(|c| !c.is_token), "the tapper sacrificed both Spawns");
    assert_eq!(g.players[0].mana_pool.total(), 2, "the Spawns' {{C}}{{C}} floats");
    assert_eq!(g.stack.len(), 2, "both Spawn deaths trigger Blood Artist");
}

/// CR 104.3d — a bot whose own Abyssal Persecutor is all that keeps an
/// opponent at 0 life in the game kills it: the removal-polarity screen
/// aimed the Murder at the opponent's Serra Angel, so the opponent never lost.
#[test]
fn cr_104_3d_the_bot_murders_its_own_persecutor_to_win() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = two_player_game();
    main_phase(&mut g, 0);
    for _ in 0..3 {
        g.add_card_to_battlefield(0, catalog::swamp());
    }
    let demon = g.add_card_to_battlefield(0, catalog::abyssal_persecutor());
    let murder = g.add_card_to_hand(0, catalog::murder());
    g.add_card_to_battlefield(1, catalog::serra_angel());
    g.players[1].life = 0;
    assert!(g.player_cant_lose_game(1));
    let action = HeuristicBot::new().next_action(&g, 0);
    assert_eq!(
        action,
        Some(GameAction::CastSpell {
            card_id: murder,
            target: Some(Target::Permanent(demon)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        }),
        "the bot removes its own Persecutor"
    );
}

/// CR 104.3d — an opponent at 0 life stays in only through their own
/// Platinum Angel: the bot exiles the Angel, not the bigger threats beside it. Absorbing Man copying a Platinum Angel kept a seat at -56,058 life for
/// 25 turns (6-seat pod 32010 game 1911).
#[test]
fn cr_104_3d_the_bot_answers_an_opponents_platinum_angel_to_win() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = two_player_game();
    main_phase(&mut g, 0);
    g.add_card_to_battlefield(0, catalog::plains());
    let swords = g.add_card_to_hand(0, catalog::swords_to_plowshares());
    let angel = g.add_card_to_battlefield(1, catalog::platinum_angel());
    for big in [catalog::grave_titan(), catalog::consecrated_sphinx(), catalog::baneslayer_angel()] {
        g.add_card_to_battlefield(1, big);
    }
    g.players[1].life = 0;
    assert!(g.player_cant_lose_game(1));
    let action = HeuristicBot::new().next_action(&g, 0);
    assert_eq!(
        action,
        Some(GameAction::CastSpell {
            card_id: swords,
            target: Some(Target::Permanent(angel)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        }),
        "the bot exiles the Platinum Angel"
    );
}

/// CR 104.3d — another seat's Abyssal Persecutor keeping a third seat at 0
/// life in is a lock too; a bot whose own loss waits on it (an empty-library
/// draw) leaves it. Three Persecutors on two seats held -524 and -186 to an
/// action cap (4 seats 32183 game 301).
#[test]
fn cr_104_3d_the_bot_answers_a_third_seats_persecutor_unless_it_shields_it() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = multi_player_game(4);
    main_phase(&mut g, 0);
    g.add_card_to_battlefield(0, catalog::plains());
    let swords = g.add_card_to_hand(0, catalog::swords_to_plowshares());
    let demon = g.add_card_to_battlefield(2, catalog::abyssal_persecutor());
    g.add_card_to_battlefield(3, catalog::baneslayer_angel());
    g.players[1].life = -10;
    assert!(g.player_cant_lose_game(1));
    let exile = GameAction::CastSpell {
        card_id: swords,
        target: Some(Target::Permanent(demon)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    assert_eq!(HeuristicBot::new().next_action(&g, 0), Some(exile.clone()), "the bot exiles p2's Persecutor");
    g.players[0].pending_deck_loss = true;
    assert_ne!(HeuristicBot::new().next_action(&g, 0), Some(exile), "it shields the bot's own loss");
}

/// CR 104.4a — a bot at 5 life whose own Descent into Avernus (four
/// counters: six to each player next upkeep) would kill it destroys it with
/// Naturalize rather than an opposing Sol Ring. Its table kills — the
/// controller's own upkeep killing it and the last opponents — were the
/// commonest undecided pod game (seed 31860, 8 seats, games 55 and 178).
#[test]
fn cr_104_4a_the_bot_answers_its_own_descent_before_it_kills_it() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = two_player_game();
    main_phase(&mut g, 0);
    for _ in 0..2 {
        g.add_card_to_battlefield(0, catalog::forest());
    }
    let naturalize = g.add_card_to_hand(0, catalog::naturalize());
    let descent = g.add_card_to_battlefield(0, catalog::descent_into_avernus());
    g.battlefield_find_mut(descent).unwrap().add_counters(CounterType::Descent, 4);
    g.add_card_to_battlefield(1, catalog::sol_ring());
    g.players[0].life = 5;
    let action = HeuristicBot::new().next_action(&g, 0);
    assert_eq!(
        action,
        Some(GameAction::CastSpell {
            card_id: naturalize,
            target: Some(Target::Permanent(descent)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        }),
        "lethal next upkeep: answer it"
    );
}

/// CR 104.4a — an opponent's Divine Intervention with its last counter left
/// draws the game at that player's next upkeep: the bot destroys it with
/// Naturalize rather than an opposing Wurmcoil Engine (32062 8 seats game 119
/// drew with a seat at 125 life).
#[test]
fn cr_104_4a_the_bot_answers_a_divine_intervention_about_to_draw() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    let mut g = two_player_game();
    main_phase(&mut g, 0);
    for _ in 0..2 {
        g.add_card_to_battlefield(0, catalog::forest());
    }
    let naturalize = g.add_card_to_hand(0, catalog::naturalize());
    let di = g.add_card_to_battlefield(1, catalog::divine_intervention());
    let c = g.battlefield_find_mut(di).unwrap();
    c.remove_counters(CounterType::Intervention, u32::MAX);
    c.add_counters(CounterType::Intervention, 1);
    let wurm = g.add_card_to_battlefield(1, catalog::wurmcoil_engine());
    g.clear_sickness(wurm);
    let action = HeuristicBot::new().next_action(&g, 0);
    assert_eq!(
        action,
        Some(GameAction::CastSpell {
            card_id: naturalize,
            target: Some(Target::Permanent(di)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        }),
        "a draw next upkeep: answer it"
    );
}

/// CR 704.3 + 104.3d + 104.2a — state-based actions are checked against one
/// board and performed together, so a "can't lose" source that dies in the
/// same check still covers its player in that check: the other seat at 0 life
/// loses alone, and the protected seat wins before a later check sees it at
/// <= 0 life. The sweep destroyed the lethally damaged source first and read
/// the protection after, so both seats lost — a draw (release pod 31876, 7
/// seats game 732: a blocked Herald of Eternal Dawn and its last opponent).
#[test]
fn cr_704_3_a_cant_lose_source_dying_in_the_same_check_still_protects() {
    type Def = fn() -> crabomination::card::CardDefinition;
    // (protector, its controller, the protected seat)
    let cases: [(Def, usize, usize); 3] = [
        (catalog::herald_of_eternal_dawn, 0, 0),
        (catalog::platinum_angel, 0, 0),
        // "Your opponents can't lose the game": it protects the other seat.
        (catalog::abyssal_persecutor, 0, 1),
    ];
    for (make, owner, safe) in cases {
        let mut g = two_player_game();
        let src = g.add_card_to_battlefield(owner, make());
        let name = g.battlefield_find(src).unwrap().definition.name;
        g.battlefield_find_mut(src).unwrap().damage = 99;
        g.players[safe].life = -3;
        g.players[1 - safe].life = 0;
        g.check_state_based_actions();
        assert!(g.battlefield_find(src).is_none(), "{name} died to its damage");
        assert_eq!(g.game_over, Some(Some(safe)), "{name}: seat {safe} was covered when the check ran");
    }
}

/// CR 734.1 / 605.3b — a payment that fails after tapping Cryptolith Fragment
/// ("add one mana of any color; each player loses 1 life") keeps the whole
/// activation: the Fragment stays tapped and its mana floats. It was untapped
/// while the life loss stood, so Emet-Selch's paid recast of Deadly Rollick
/// ({1}{B} after its discount, one source) failed, every player lost 1, and
/// the loss re-triggered Emet-Selch ~30 times to a draw (6-seat pod 31986
/// game 882). Bug fix.
#[test]
fn cr_734_1_a_failed_payment_keeps_a_mana_ability_that_did_more_than_add_mana() {
    let mut g = multi_player_game(3);
    main_phase(&mut g, 0);
    g.add_card_to_battlefield(0, catalog::emet_selch_of_the_third_seat());
    let frag = g.add_card_to_battlefield(0, catalog::cryptolith_fragment());
    g.battlefield_find_mut(frag).unwrap().tapped = false;
    let rollick = g.add_card_to_graveyard(0, catalog::deadly_rollick());
    g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let bolt = g.add_card_to_hand(1, catalog::lightning_bolt());
    g.players[1].mana_pool.add(crabomination::mana::Color::Red, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastSpell {
        card_id: bolt,
        target: Some(Target::Player(2)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Lightning Bolt");
    for _ in 0..200 {
        if g.stack.is_empty() && g.pending_decision.is_none() {
            break;
        }
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    let life: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    assert_eq!(life, vec![19, 19, 16], "one Fragment activation, not one per re-trigger");
    assert!(g.battlefield_find(frag).unwrap().tapped, "the kept activation leaves it tapped");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == rollick), "the recast was never affordable");
}

/// CR 603.3 / 701.28 — a "when this transforms" trigger fires on its event
/// even when the transformed permanent dies to the state-based check before
/// the trigger is put on the stack: a damaged 3/3 that transforms into a 1/1
/// dies at once, and its transform trigger still gains the life.
#[test]
fn cr_603_3_a_transform_trigger_survives_its_sources_sba_death() {
    use crabomination::card::{CardDefinition, CardType};
    use crabomination::effect::{ActivatedAbility, Effect, EventKind, EventScope, EventSpec, Selector, TriggeredAbility, Value};
    let back = CardDefinition {
        name: "Frail Back",
        card_types: vec![CardType::Creature],
        power: 1,
        toughness: 1,
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Transformed, EventScope::SelfSource),
            effect: Effect::GainLife { who: Selector::You, amount: Value::Const(3) },
        }],
        ..Default::default()
    };
    let front = CardDefinition {
        name: "Sturdy Front",
        card_types: vec![CardType::Creature],
        power: 3,
        toughness: 3,
        activated_abilities: vec![ActivatedAbility {
            effect: Effect::Transform { what: Selector::This },
            ..Default::default()
        }],
        back_face: Some(Box::new(back)),
        ..Default::default()
    };
    let mut g = two_player_game();
    main_phase(&mut g, 0);
    let id = g.add_card_to_battlefield(0, front);
    g.battlefield_find_mut(id).unwrap().damage = 2;
    g.perform_action(GameAction::ActivateAbility {
        card_id: id, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None,
    })
    .expect("transform");
    drain_stack(&mut g);
    assert!(g.battlefield_find(id).is_none(), "the 1/1 with 2 damage died");
    assert_eq!(g.players[0].life, 23, "its transform trigger still fired");
}

/// CR 613.6 — an effect that starts applying in layer 4 keeps applying in
/// layers 6 and 7b even when its source loses the ability in layer 6: Bello
/// under Darksteel Mutation still makes a noncreature Gilded Lotus a 4/4
/// indestructible, hasty creature on Bello's turn. Applying only the layer-4
/// half left a 0/0 that died, and a returning Enduring Courage died on every
/// return — a CR 104.4b draw (6 seats 32174 game 856).
#[test]
fn cr_613_6_a_stripped_sources_animation_keeps_its_later_layers() {
    use crabomination::card::Keyword;
    let mut g = multi_player_game(3);
    main_phase(&mut g, 0);
    let bello = g.add_card_to_battlefield(0, catalog::bello_bard_of_the_brambles());
    let mutation = g.add_card_to_battlefield(1, catalog::darksteel_mutation());
    g.battlefield_find_mut(mutation).unwrap().attached_to = Some(bello);
    let lotus = g.add_card_to_battlefield(0, catalog::gilded_lotus());
    let cp = g.computed_permanent(lotus).expect("on the battlefield");
    assert_eq!((cp.power, cp.toughness), (4, 4), "layer 7b still applies");
    assert!(cp.keywords().contains(&Keyword::Indestructible), "layer 6 still applies");
    assert_eq!(g.computed_permanent(bello).map(|b| (b.power, b.toughness)), Some((0, 1)), "Bello is stripped");
    g.check_state_based_actions();
    assert!(g.battlefield_find(lotus).is_some(), "no 0/0 creature to die");
}

use crabomination::decision::DecisionAnswer;

fn declare_two(g: &mut GameState, a: CardId, b: CardId) {
    use crabomination::game::types::{Attack, AttackTarget};
    g.clear_sickness(a);
    g.clear_sickness(b);
    g.active_player_idx = 0;
    g.priority.player_with_priority = 0;
    g.step = TurnStep::DeclareAttackers;
    let atk = |attacker| Attack { attacker, target: AttackTarget::Player(1) };
    g.declare_attackers(vec![atk(a), atk(b)]).expect("attack");
}

fn trigger_sources(g: &GameState) -> Vec<CardId> {
    g.stack.iter().filter_map(|it| match it {
        StackItem::Trigger { source, .. } => Some(*source),
        _ => None,
    }).collect()
}

fn asks_order(g: &GameState) -> bool {
    matches!(g.pending_decision.as_ref().map(|d| &d.decision), Some(crabomination::decision::Decision::OrderTriggers { player: 0, .. }))
}

/// CR 603.3b — the attacking player puts its simultaneous attack triggers on
/// the stack in any order it chooses: a prompting seat in a Commander game is
/// asked (two Dream Trawlers); an AutoDecider seat, or a duel (the frozen
/// pools), keeps the declaration order.
#[test]
fn cr_603_3b_a_prompting_attacker_orders_its_attack_triggers() {
    for (prompting, commander) in [(false, true), (true, false), (true, true)] {
        let mut g = two_player_game();
        let t1 = g.add_card_to_battlefield(0, catalog::dream_trawler());
        let t2 = g.add_card_to_battlefield(0, catalog::dream_trawler());
        if commander {
            g.players[1].commanders.push(t1);
        }
        g.players[0].wants_ui = prompting;
        let prompting = prompting && commander;
        declare_two(&mut g, t1, t2);
        assert_eq!(trigger_sources(&g), vec![t1, t2]);
        assert_eq!(asks_order(&g), prompting);
        if prompting {
            g.submit_decision(DecisionAnswer::TriggerOrder(vec![t2, t1])).expect("order");
            assert!(g.pending_decision.is_none());
            assert_eq!(trigger_sources(&g), vec![t2, t1], "the push order is applied (t1 resolves first)");
        }
    }
}

/// CR 603.3b / 603.3d — a targeted attack trigger's pick comes first; the
/// order ask follows once every trigger is on the stack (Tidus beside a
/// Dream Trawler; a Commander game).
#[test]
fn cr_603_3b_the_order_ask_follows_a_target_pick() {
    let mut g = two_player_game();
    let tidus = g.add_card_to_battlefield(0, catalog::tidus_blitzball_star());
    let trawler = g.add_card_to_battlefield(0, catalog::dream_trawler());
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.add_card_to_library(0, catalog::island());
    g.players[1].commanders.push(bear);
    g.players[0].wants_ui = true;
    declare_two(&mut g, tidus, trawler);
    for _ in 0..4 {
        if asks_order(&g) {
            break;
        }
        assert!(g.pending_decision.is_some(), "Tidus's target is asked");
        g.submit_decision(DecisionAnswer::Target(Target::Permanent(bear))).expect("target");
    }
    assert!(asks_order(&g), "then the order");
    let before = trigger_sources(&g);
    assert_eq!(before.len(), 2);
    g.submit_decision(DecisionAnswer::TriggerOrder(vec![before[1], before[0]])).expect("order");
    assert_eq!(trigger_sources(&g), vec![before[1], before[0]]);
    drain_stack(&mut g);
    assert!(g.battlefield_find(bear).unwrap().tapped, "Tidus's trigger kept its target");
}

/// CR 901.10 / 800.4p — the planar controller leaves with their face-up plane:
/// the next player still in the game becomes the planar controller and turns
/// up the top card of their own planar deck.
#[test]
fn cr_901_10_a_new_plane_turns_up_when_the_planes_owner_leaves() {
    let mut g = multi_player_game(4);
    g.active_player_idx = 1;
    g.seat_planar_deck(1, vec![catalog::naar_isle(), catalog::the_hippodrome()]);
    g.seat_planar_deck(2, vec![catalog::the_hippodrome()]);
    g.seat_planar_deck(0, vec![catalog::naar_isle()]);
    g.set_starting_plane(1);
    g.players[1].life = 0;
    g.check_state_based_actions();
    assert!(!g.players[1].is_alive());
    let owners: Vec<usize> =
        g.face_up_planes().iter().filter_map(|&id| g.find_card_anywhere(id)).map(|c| c.owner).collect();
    assert_eq!(owners, vec![2], "seat 2 is the planar controller now");
    assert_eq!(g.planar_controller(), 2);
}

/// CR 901.10 — a player leaving without the face-up plane changes nothing.
#[test]
fn cr_901_10_the_plane_stays_when_another_player_leaves() {
    let mut g = multi_player_game(4);
    g.active_player_idx = 1;
    g.seat_planar_deck(1, vec![catalog::naar_isle(), catalog::the_hippodrome()]);
    let plane = g.set_starting_plane(1);
    g.players[3].life = 0;
    g.check_state_based_actions();
    assert_eq!(g.face_up_planes(), plane.into_iter().collect::<Vec<_>>());
}

/// CR 102.3 — a teammate isn't an opponent: "each opponent" statics and
/// "in an opponent's graveyard" pass over them.
#[test]
fn cr_102_3_a_teammate_is_not_an_opponent() {
    use crabomination::card::SelectionRequirement as R;
    let mut g = multi_player_game(4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).expect("two teams");
    // Erebos, God of the Dead: "Your opponents can't gain life."
    g.add_card_to_battlefield(0, catalog::erebos_god_of_the_dead());
    let life: Vec<i32> = g.players.iter().map(|p| p.life).collect();
    for seat in 0..4 {
        g.adjust_life(seat, 3);
    }
    let gained: Vec<i32> = g.players.iter().zip(&life).map(|(p, l)| p.life - l).collect();
    assert_eq!(gained, vec![3, 3, 0, 0], "the teammate still gains");

    let theirs = g.add_card_to_graveyard(1, catalog::grizzly_bears());
    let opposing = g.add_card_to_graveyard(2, catalog::grizzly_bears());
    let in_opponents = |id: CardId| {
        g.evaluate_requirement_static(&R::InOpponentGraveyard, &Target::Permanent(id), 0, None)
    };
    assert!(!in_opponents(theirs), "a teammate's graveyard isn't an opponent's");
    assert!(in_opponents(opposing));
}

/// CR 810.6 / 103.8b — the starting team of a Two-Headed Giant game skips its
/// first draw step, both players of it.
#[test]
fn cr_810_6_the_starting_team_skips_its_first_draw_step() {
    let mut g = multi_player_game(4);
    g.apply_format(crabomination::format::Format::TwoHeadedGiant);
    g.set_starting_player(0);
    for seat in 0..4 {
        for _ in 0..5 {
            g.add_card_to_library(seat, catalog::forest());
        }
    }
    let hands = |g: &GameState| g.players.iter().map(|p| p.hand.len()).collect::<Vec<_>>();
    g.step = TurnStep::Upkeep;
    while g.step != TurnStep::PreCombatMain {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert_eq!((g.turn_number, hands(&g)), (1, vec![0, 0, 0, 0]), "no draw for the starting team");
}

/// CR 311.6 — a plane turned face down becomes a new object: Naar Isle's flame
/// counters don't wait for it at the bottom of the planar deck.
#[test]
fn cr_311_6_a_plane_turned_face_down_loses_its_counters() {
    let mut g = two_player_game();
    g.seat_planar_deck(0, vec![catalog::naar_isle(), catalog::the_hippodrome()]);
    let isle = g.set_starting_plane(0).expect("a plane");
    g.players[0].command.iter_mut().find(|c| c.id == isle).expect("face up").add_counters(CounterType::Fire, 3);
    g.planeswalk(0);
    assert_eq!(g.planeswalk(0), Some(isle), "round the two-card deck");
    assert_eq!(g.find_card_anywhere(isle).map(|c| c.counter_count(CounterType::Fire)), Some(0));
}

/// Take `action` as seat 0 with mana to spare, then pass until seat `asked`
/// (who prompts) is asked something.
fn act_until_asked(g: &mut GameState, action: GameAction, asked: usize) {
    g.players[asked].wants_ui = true;
    main_phase(g, 0);
    for c in crabomination::mana::Color::ALL {
        g.players[0].mana_pool.add(c, 6);
    }
    g.perform_action(action).expect("action");
    while g.pending_decision.is_none() && !g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert!(g.pending_decision.is_some(), "nobody was asked");
}

fn cast_plain(card_id: CardId) -> GameAction {
    GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }
}

fn activate_first(card_id: CardId, target: Option<Target>) -> GameAction {
    GameAction::ActivateAbility {
        card_id,
        ability_index: 0,
        target,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    }
}

fn answer(g: &mut GameState, a: crabomination::decision::DecisionAnswer) {
    g.perform_action(GameAction::SubmitDecision(a)).expect("answer");
}

/// CR 608.2d — a choice made as an effect resolves comes before what depends on
/// it. Five effects read the pause for a prompting seat as an answer and went on:
/// each ran on a default, then again on the real pick (or, Goblin Game, forever).
#[test]
fn cr_608_2d_an_effect_waits_for_a_prompting_seat() {
    use crabomination::decision::DecisionAnswer as A;
    // Goblin Game: nothing is lost until both players have hidden.
    let mut g = two_player_game();
    g.players[1].wants_ui = true;
    let game = g.add_card_to_hand(0, catalog::goblin_game());
    act_until_asked(&mut g, cast_plain(game), 0);
    answer(&mut g, A::Amount(3));
    assert_eq!((g.players[0].life, g.players[1].life), (20, 20));
    answer(&mut g, A::Amount(1));
    assert!(g.pending_decision.is_none());
    assert_eq!((g.players[0].life, g.players[1].life), (17, 9), "-3; -1, then half of 19 rounded up");

    // Phyrexian Dreadnought stays through the question, and an answer pays it.
    let mut g = two_player_game();
    let dread = g.add_card_to_hand(0, catalog::phyrexian_dreadnought());
    let wurms = [0, 1].map(|_| g.add_card_to_battlefield(0, catalog::craw_wurm()));
    act_until_asked(&mut g, cast_plain(dread), 0);
    assert!(g.battlefield_find(dread).is_some(), "sacrificed before the answer");
    answer(&mut g, A::Cards(wurms.to_vec()));
    assert!(g.battlefield_find(dread).is_some());
    assert!(wurms.iter().all(|w| g.battlefield_find(*w).is_none()));

    // Alaundo exiles the card that was picked, and only it.
    let mut g = two_player_game();
    let seer = g.add_card_to_battlefield(0, catalog::alaundo_the_seer());
    g.add_card_to_library(0, catalog::island()); // it draws first
    let bear = g.add_card_to_hand(0, catalog::grizzly_bears());
    let wurm = g.add_card_to_hand(0, catalog::craw_wurm());
    g.clear_sickness(seer);
    act_until_asked(&mut g, activate_first(seer, None), 0);
    assert!(g.exile.is_empty(), "exiled before the pick");
    answer(&mut g, A::Cards(vec![bear]));
    assert_eq!(g.exile.iter().map(|c| c.id).collect::<Vec<_>>(), [bear]);
    assert!(g.players[0].hand.iter().any(|c| c.id == wurm));

    // Tainted Specter: the card goes back on top instead of being discarded.
    let mut g = two_player_game();
    let specter = g.add_card_to_battlefield(0, catalog::tainted_specter());
    g.add_card_to_library(1, catalog::island());
    for _ in 0..2 {
        g.add_card_to_hand(1, catalog::grizzly_bears());
    }
    g.clear_sickness(specter);
    act_until_asked(&mut g, activate_first(specter, Some(Target::Player(1))), 1);
    assert_eq!(g.players[1].hand.len(), 2, "discarded before the answer");
    let size = g.players[1].library.len();
    answer(&mut g, A::Bool(true));
    if g.pending_decision.is_some() {
        let top = g.players[1].hand[0].id;
        answer(&mut g, A::Cards(vec![top]));
    }
    assert_eq!((g.players[1].hand.len(), g.players[1].library.len()), (1, size + 1));
    assert!(g.players[1].graveyard.is_empty());

    // Crashing Boars conscripts one blocker.
    let mut g = two_player_game();
    let boars = g.add_card_to_battlefield(0, catalog::crashing_boars());
    g.clear_sickness(boars);
    let first = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let second = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    g.players[1].wants_ui = true;
    main_phase(&mut g, 0);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![crabomination::game::types::Attack {
        attacker: boars,
        target: crabomination::game::types::AttackTarget::Player(1),
    }]))
    .expect("attack");
    while g.pending_decision.is_none() && !g.stack.is_empty() {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    answer(&mut g, A::Cards(vec![second]));
    assert_eq!(g.battlefield_find(second).unwrap().must_block, Some(boars));
    assert_eq!(g.battlefield_find(first).unwrap().must_block, None);
}

fn enchant(g: &mut GameState, aura: CardId, host: CardId) {
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(host);
    g.check_state_based_actions();
}

fn controller(g: &GameState, id: CardId) -> usize {
    g.battlefield_find(id).expect("on the battlefield").controller
}

/// CR 613.1b / 113.3d — "You control enchanted creature" is a static ability:
/// it never uses the stack, follows the Aura to a new host and a new
/// controller, and ends as the Aura leaves.
#[test]
fn cr_613_1b_control_magic_is_a_static_ability() {
    let mut g = multi_player_game(3);
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let angel = g.add_card_to_battlefield(2, catalog::serra_angel());
    main_phase(&mut g, 0);
    let aura = g.add_card_to_hand(0, catalog::control_magic());
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 4);
    g.perform_action(GameAction::CastSpell {
        card_id: aura,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("Control Magic");
    while g.battlefield_find(aura).is_none() {
        g.perform_action(GameAction::PassPriority).expect("pass");
    }
    assert!(g.stack.is_empty(), "no trigger to respond to");
    assert_eq!(controller(&g, bear), 0);
    // Moved to another creature: the first goes home.
    enchant(&mut g, aura, angel);
    assert_eq!((controller(&g, bear), controller(&g, angel)), (1, 0));
    // Under a new controller, it's their creature.
    g.battlefield_find_mut(aura).unwrap().controller = 1;
    g.check_state_based_actions();
    assert_eq!(controller(&g, angel), 1);
    g.remove_to_graveyard_with_triggers(aura);
    assert_eq!(controller(&g, angel), 2);
}

/// CR 613.7 — two Control Magics on one creature: the newer attachment wins,
/// and the older one has it back when the newer leaves.
#[test]
fn cr_613_7_the_newer_control_aura_wins() {
    let mut g = multi_player_game(3);
    let bear = g.add_card_to_battlefield(2, catalog::grizzly_bears());
    let old = g.add_card_to_battlefield(0, catalog::control_magic());
    enchant(&mut g, old, bear);
    let new = g.add_card_to_battlefield(1, catalog::mind_control());
    enchant(&mut g, new, bear);
    assert_eq!(controller(&g, bear), 1);
    g.remove_to_graveyard_with_triggers(new);
    assert_eq!(controller(&g, bear), 0);
    g.remove_to_graveyard_with_triggers(old);
    assert_eq!(controller(&g, bear), 2);
}

/// CR 601.2c — a cast from outside the hand checks its target against the
/// spell's own words too: Return names a graveyard card, a foretold or
/// flashed-back spell its printed target.
#[test]
fn cr_601_2c_a_zone_cast_refuses_a_target_its_spell_cant_have() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let rock = g.add_card_to_battlefield(1, catalog::sol_ring());
    main_phase(&mut g, 0);
    let flash = |card_id, target| GameAction::CastFlashback {
        card_id,
        target: Some(target),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    // Ancient Grudge: destroy target artifact.
    let grudge = g.add_card_to_graveyard(0, catalog::ancient_grudge());
    for c in crabomination::mana::Color::ALL {
        g.players[0].mana_pool.add(c, 6);
    }
    assert!(g.perform_action(flash(grudge, Target::Permanent(bear))).is_err(), "a creature is no artifact");
    assert!(g.players[0].graveyard.iter().any(|c| c.id == grudge), "nothing was paid or moved");
    g.perform_action(flash(grudge, Target::Permanent(rock))).expect("an artifact");
}

/// CR 603.10a / 704.5m: an Aura's "whenever enchanted creature is dealt damage"
/// triggers on the damage that kills its host. The Aura follows the host to the
/// graveyard, and the dispatcher looked for it only on the battlefield.
#[test]
fn cr_603_10a_an_auras_lent_damage_trigger_survives_lethal_damage() {
    type Read = fn(&GameState) -> i32;
    let life: Read = |g| 20 - g.players[1].life;
    let squirrels: Read = |g| g.battlefield.iter().filter(|c| c.is_token && c.controller == 1).count() as i32;
    for (aura, read) in [
        (catalog::spiteful_shadows as fn() -> _, life),
        (catalog::binding_agony, life),
        (catalog::druids_call, squirrels),
    ] {
        let mut g = two_player_game();
        let giant = g.add_card_to_battlefield(1, catalog::hill_giant());
        let aura = g.add_card_to_battlefield(0, aura());
        let name = g.battlefield_find(aura).unwrap().definition.name;
        g.battlefield_find_mut(aura).unwrap().attached_to = Some(giant);
        let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
        g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastSpell {
            card_id: bolt,
            target: Some(Target::Permanent(giant)),
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .expect("bolt");
        drain_stack(&mut g);
        assert!(g.battlefield_find(giant).is_none(), "{name}: the giant dies");
        assert_eq!(read(&g), 3, "{name}");
    }
}

/// CR 400.7 / 704.5m-n: a creature blinked within one resolution comes back a
/// new object, so its Auras are put into the graveyard and its Equipment stays
/// behind unattached. It kept its `CardId`, and both stayed on.
#[test]
fn cr_400_7_a_blinked_creature_sheds_its_attachments() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    let pacifism = g.add_card_to_battlefield(1, catalog::pacifism());
    let sword = g.add_card_to_battlefield(0, catalog::bonesplitter());
    enchant(&mut g, pacifism, bear);
    enchant(&mut g, sword, bear);
    let shift = g.add_card_to_hand(0, catalog::cloudshift());
    g.players[0].mana_pool.add(crabomination::mana::Color::White, 1);
    g.step = TurnStep::PreCombatMain;
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell {
        card_id: shift,
        target: Some(Target::Permanent(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .expect("cloudshift");
    drain_stack(&mut g);
    assert_eq!(controller(&g, bear), 0);
    assert!(g.players[1].graveyard.iter().any(|c| c.id == pacifism), "CR 704.5m");
    assert_eq!(g.battlefield_find(sword).expect("CR 704.5n").attached_to, None);
}

/// CR 400.7 / 613.1b: blinked out from under Control Magic, a creature goes
/// back to its owner for good.
#[test]
fn cr_400_7_a_blink_ends_control_magic() {
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(1, catalog::grizzly_bears());
    let magic = g.add_card_to_battlefield(0, catalog::control_magic());
    enchant(&mut g, magic, bear);
    assert_eq!(controller(&g, bear), 0);
    let ctx = crabomination::game::effects::EffectContext::for_ability(magic, 0, None);
    let blink = crabomination::effect::Effect::ExileAndReturnToOwner {
        what: crabomination::card::Selector::attached_to(crabomination::card::Selector::This),
    };
    g.resolve_effect(&blink, &ctx).expect("blink");
    g.check_state_based_actions();
    assert_eq!(controller(&g, bear), 1);
    assert!(g.battlefield_find(magic).is_none(), "CR 704.5m");
}

/// CR 701.21a — a permanent tapped to pay for something became tapped.
#[test]
fn cr_701_21a_a_tap_paid_as_a_cost_is_announced() {
    let act = |g: &mut GameState, card_id, target| {
        main_phase(g, 0);
        g.perform_action(GameAction::ActivateAbility {
            card_id, ability_index: 0, target, additional_targets: vec![], x_value: None, mode: None,
        })
        .unwrap();
        drain_stack(g);
    };
    let mut g = two_player_game();
    let drum = g.add_card_to_battlefield(0, catalog::springleaf_drum());
    g.add_card_to_battlefield(0, catalog::night_market_lookout());
    act(&mut g, drum, None);
    assert_eq!(g.players[0].life, 21, "Springleaf Drum's other creature");

    let mut g = two_player_game();
    let shepherd = g.add_card_to_battlefield(0, catalog::nullmage_shepherd());
    let lookouts = [0, 1, 2, 3].map(|_| g.add_card_to_battlefield(0, catalog::night_market_lookout()));
    g.battlefield_find_mut(shepherd).unwrap().tapped = true;
    let ring = g.add_card_to_battlefield(1, catalog::sol_ring());
    act(&mut g, shepherd, Some(Target::Permanent(ring)));
    assert_eq!(g.players[0].life, 24, "four tapped for Nullmage Shepherd");
    assert!(lookouts.iter().all(|&l| g.battlefield_find(l).unwrap().tapped));

    let mut g = two_player_game();
    let lookout = g.add_card_to_battlefield(0, catalog::night_market_lookout());
    g.battlefield_find_mut(lookout).unwrap().regeneration_shields = 1;
    let ctx = effects::EffectContext::for_ability(lookout, 1, None);
    let destroy = crabomination::effect::Effect::Destroy { what: crabomination::effect::Selector::This };
    let ev = g.resolve_effect(&destroy, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert_eq!(g.players[0].life, 21, "regenerated: tapped (CR 701.15a)");
}

/// CR 614.6 — a card binned off a library is still "put into a graveyard":
/// Rest in Peace exiles it. Petra Sphinx dropped it in raw.
#[test]
fn cr_614_6_a_misnamed_card_can_be_exiled_instead() {
    let mut g = two_player_game();
    let sphinx = g.add_card_to_battlefield(0, catalog::petra_sphinx());
    g.clear_sickness(sphinx);
    g.add_card_to_battlefield(0, catalog::rest_in_peace());
    (0..3).for_each(|_| {
        g.add_card_to_library(1, catalog::island());
    });
    let top = g.add_card_to_library(1, catalog::sol_ring());
    g.players[1].library.rotate_right(1);
    main_phase(&mut g, 0);
    g.perform_action(GameAction::ActivateAbility {
        card_id: sphinx, ability_index: 0, target: Some(Target::Player(1)), additional_targets: vec![], x_value: None, mode: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(g.exile.iter().any(|c| c.id == top) && g.players[1].graveyard.is_empty());
}

/// CR 614.6 — nor does a surveiled or a dredged-over card reach the graveyard.
#[test]
fn cr_614_6_surveil_and_dredge_answer_to_rest_in_peace() {
    use crabomination::decision::{DecisionAnswer, ScriptedDecider};
    let mut g = two_player_game();
    let peace = g.add_card_to_battlefield(1, catalog::rest_in_peace());
    let ids = [0; 6].map(|_| g.add_card_to_library(0, catalog::forest()));
    let top = g.players[0].library[0].id;
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::ScryOrder { kept_top: vec![], bottom: vec![top] }]));
    let surveil = crabomination::effect::Effect::Surveil {
        who: crabomination::effect::PlayerRef::You,
        amount: crabomination::effect::Value::ONE,
    };
    g.resolve_effect(&surveil, &effects::EffectContext::for_ability(peace, 0, None)).unwrap();
    assert!(g.exile.iter().any(|c| c.id == top) && g.players[0].graveyard.is_empty());

    let thug = g.add_card_to_graveyard(0, catalog::golgari_thug()); // Dredge 4
    g.decider = Box::new(ScriptedDecider::new([DecisionAnswer::Bool(true)]));
    g.draw_one(0, &mut vec![]);
    assert!(g.players[0].hand.iter().any(|c| c.id == thug));
    assert_eq!((g.exile.len(), g.players[0].graveyard.len()), (5, 0));
    assert_eq!(g.players[0].library.len(), ids.len() - 5);
}

/// CR 702.108b — each instance of prowess triggers: Bria's grant beside a printed one.
#[test]
fn cr_702_108b_granted_prowess_stacks_with_printed() {
    let mut g = two_player_game();
    g.add_card_to_battlefield(0, catalog::bria_riptide_rogue());
    let [monk, bear, mentor] =
        [catalog::monastery_swiftspear(), catalog::grizzly_bears(), catalog::jeskai_sage()].map(|d| g.add_card_to_battlefield(0, d));
    let bolt = g.add_card_to_hand(0, catalog::lightning_bolt());
    g.players[0].mana_pool.add(crabomination::mana::Color::Red, 1);
    main_phase(&mut g, 0);
    g.perform_action(GameAction::CastSpell {
        card_id: bolt, target: Some(Target::Player(1)), additional_targets: vec![], mode: None, x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    let power = |id| g.computed_permanent(id).unwrap().power;
    assert_eq!([power(monk), power(bear), power(mentor)], [3, 3, 3]);
}

/// CR 702.25c, 702.68b, 702.86b, 702.121b — equal grants of flanking, frenzy, annihilator and melee each work.
#[test]
fn cr_702_86b_equal_grants_each_trigger() {
    use crabomination::card::Keyword;
    use crabomination::game::types::{Attack, AttackTarget};
    let mut g = two_player_game();
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    g.clear_sickness(bear);
    for _ in 0..2 {
        for kw in [Keyword::Flanking, Keyword::Frenzy(1), Keyword::Annihilator(1), Keyword::Melee, Keyword::Firebending(1)] {
            let grant = crabomination::effect::Effect::GrantKeyword {
                what: crabomination::effect::Selector::This,
                keyword: kw,
                duration: crabomination::effect::Duration::EndOfTurn,
            };
            g.resolve_effect(&grant, &effects::EffectContext::for_ability(bear, 0, None)).unwrap();
        }
    }
    let kws = g.computed_permanent(bear).unwrap().keywords().to_vec();
    assert_eq!(kws.iter().filter(|k| **k == Keyword::Flanking).count(), 2);
    let lands = [0; 5].map(|_| g.add_card_to_battlefield(1, catalog::island()));
    main_phase(&mut g, 0);
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: bear, target: AttackTarget::Player(1) }])).unwrap();
    // One opponent attacked, twice.
    assert_eq!(g.computed_permanent(bear).unwrap().power, 4);
    drain_stack(&mut g);
    assert_eq!(lands.iter().filter(|l| g.battlefield_find(**l).is_some()).count(), 3);
    assert_eq!(g.players[0].mana_pool.amount(crabomination::mana::Color::Red), 2);
}

/// CR 614.16, 701.34a — experience, rad, tickets and energy are scaled, doubled and proliferated alike, and
/// All Will Be One hears each.
#[test]
fn cr_614_16_every_player_counter_is_scaled_and_announced() {
    use crabomination::effect::{Effect, PlayerRef, Selector, Value};
    let mut g = two_player_game();
    let snake = g.add_card_to_battlefield(0, catalog::winding_constrictor());
    let ctx = effects::EffectContext::for_ability(snake, 0, None);
    let give = [
        Effect::AddExperience(Value::ONE),
        Effect::AddEnergy(Value::ONE),
        Effect::GainTickets { who: PlayerRef::You, amount: 1 },
        Effect::AddRadCounters { who: Selector::You, amount: Value::ONE },
    ];
    let have = |g: &GameState| {
        let p = &g.players[0];
        [p.experience, p.energy, p.tickets, p.rad_counters]
    };
    for e in &give {
        g.resolve_effect(e, &ctx).unwrap();
    }
    assert_eq!(have(&g), [2; 4]);
    g.resolve_effect(&Effect::DoublePlayerCounters { who: PlayerRef::You }, &ctx).unwrap();
    assert_eq!(have(&g), [5; 4], "two more of each, and one");
    g.remove_to_graveyard_with_triggers(snake);
    g.resolve_effect(&Effect::Proliferate, &ctx).unwrap();
    assert_eq!(have(&g), [6; 4]);

    g.add_card_to_battlefield(0, catalog::all_will_be_one());
    main_phase(&mut g, 0);
    let life = g.players[1].life;
    for e in [&give[0], &give[3]] {
        let events = g.resolve_effect(e, &ctx).unwrap();
        g.dispatch_triggers_for_events(&events);
        drain_stack(&mut g);
    }
    assert_eq!(g.players[1].life, life - 2);
}
