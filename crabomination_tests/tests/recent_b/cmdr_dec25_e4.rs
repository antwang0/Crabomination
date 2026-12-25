//! Seated cards against their own rulings (two-hundred-twenty-eighth), part 4.

use crabomination::card::{CounterType, Keyword, Value};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, Selector};
use crabomination::game::types::{Attack, AttackTarget, GameAction, Target, TurnStep};

use super::cmdr_kit::*;

/// CR 508.4 — Najeela's Warrior attacks whomever its controller chooses, not only the player
/// the triggering Warrior attacks.
#[test]
fn najeelas_warrior_picks_its_own_defender() {
    let mut g = pod(3);
    let najeela = ready(&mut g, 0, catalog::najeela_the_blade_blossom());
    script(&mut g, [DecisionAnswer::Target(Target::Player(2))]);
    assert!(attack(&mut g, najeela, 1));
    let warrior = tokens(&g, 0)[0];
    let aim = g.attacking().iter().find(|a| a.attacker == warrior).unwrap().target;
    assert_eq!(aim, AttackTarget::Player(2));
}

/// Maralen counts every Elf and Faerie you control, a kindred enchantment (Bitterblossom) included.
#[test]
fn maralen_counts_a_faerie_enchantment() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::bitterblossom());
    let bears = on_top(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::maralen_fae_ascendant(), &[]);
    assert!(exiled(&g, bears));
    g.priority.player_with_priority = 0;
    let free = GameAction::CastFromZoneWithoutPaying {
        card_id: bears,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    assert!(g.perform_action(free).is_ok());
}

/// Stream of Consciousness with no card targeted still has the target player shuffle.
#[test]
fn stream_of_consciousness_shuffles_with_no_cards() {
    let mut g = pod(2);
    let order = |g: &crabomination::game::GameState| g.players[1].library.iter().map(|c| c.id).collect::<Vec<_>>();
    let before = order(&g);
    cast(&mut g, catalog::stream_of_consciousness(), &[Target::Player(1)]);
    assert_ne!(order(&g), before);
}

/// CR 603.12 — Hans Eriksson's fight is a reflexive trigger: it waits on the stack after the
/// creature has entered.
#[test]
fn hans_erikssons_fight_can_be_responded_to() {
    let mut g = pod(2);
    let bears = on_top(&mut g, 0, catalog::grizzly_bears());
    let hans = ready(&mut g, 0, catalog::hans_eriksson());
    g.step = TurnStep::DeclareAttackers;
    g.perform_action(GameAction::DeclareAttackers(vec![Attack { attacker: hans, target: AttackTarget::Player(1) }]))
        .unwrap();
    for _ in 0..2 {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(on_board(&g, bears));
    assert_eq!((g.stack.len(), g.battlefield_find(hans).unwrap().damage), (1, 0));
    crabomination::game::drain_stack(&mut g);
    assert_eq!(g.battlefield_find(hans).unwrap().damage, 2);
}

/// Atraxa's Skitterfang's ruling — the keyword is chosen as the reflexive trigger resolves.
#[test]
fn atraxas_skitterfang_chooses_on_resolution() {
    let mut g = pod(2);
    let fang = ready(&mut g, 0, catalog::atraxas_skitterfang());
    g.battlefield_find_mut(fang).unwrap().add_counters(CounterType::Oil, 1);
    script(&mut g, [yes(), DecisionAnswer::Amount(2)]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(has(&g, fang, Keyword::Deathtouch));
}

/// Fortune's Favor targets the opponent who separates the cards.
#[test]
fn fortunes_favor_targets_an_opponent() {
    let g = pod(3);
    assert!(catalog::fortunes_favor().effect.requires_target());
    assert!(legal(&g, catalog::fortunes_favor(), &[Target::Player(2)]));
    assert!(!legal(&g, catalog::fortunes_favor(), &[Target::Player(0)]));
}

/// Anoint with Affliction's ruling — any creature is a legal target; what is exiled is asked as it
/// resolves.
#[test]
fn anoint_with_affliction_asks_on_resolution() {
    for poison in [0, 3] {
        let mut g = pod(2);
        let wurm = ready(&mut g, 1, catalog::craw_wurm());
        g.players[1].poison_counters = poison;
        cast(&mut g, catalog::anoint_with_affliction(), &[perm(wurm)]);
        assert_eq!(exiled(&g, wurm), poison == 3);
    }
}

/// Arni Brokenbrow's boast sets his base power (CR 613.4b): counters on him don't make it a loss.
#[test]
fn arni_brokenbrow_compares_with_his_base_power() {
    let mut g = pod(2);
    let arni = ready(&mut g, 0, catalog::arni_brokenbrow());
    ready(&mut g, 0, catalog::serra_angel());
    let c = g.battlefield_find_mut(arni).unwrap();
    c.add_counters(CounterType::PlusOnePlusOne, 3);
    c.attacked_this_turn = true;
    assert!(activate(&mut g, arni, 0, &[]));
    assert_eq!(pt(&g, arni), (8, 6));
}

/// Horrid Shadowspinner's ruling — the discard is its power as you chose to draw, though the cards
/// drawn have grown it since (Empyrial Armor).
#[test]
fn horrid_shadowspinner_discards_the_power_it_drew() {
    let mut g = pod(2);
    let spinner = ready(&mut g, 0, catalog::horrid_shadowspinner());
    let armor = ready(&mut g, 0, catalog::empyrial_armor());
    g.battlefield_find_mut(armor).unwrap().attached_to = Some(spinner);
    hand(&mut g, 0, catalog::forest());
    assert_eq!(pt(&g, spinner).0, 3);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, spinner, 1));
    assert_eq!((cards(&g, 0), g.players[0].graveyard.len()), (1, 3));
}

/// Venom destroys each non-Wall creature blocking its host, not the Wall beside it, and still does
/// once the Aura has moved on.
#[test]
fn venom_spares_the_wall_in_a_double_block() {
    let mut g = pod(2);
    let giant = ready(&mut g, 0, catalog::hill_giant());
    let other = ready(&mut g, 0, catalog::hill_giant());
    let venom = ready(&mut g, 0, catalog::venom());
    g.battlefield_find_mut(venom).unwrap().attached_to = Some(giant);
    let wall = ready(&mut g, 1, catalog::wall_of_stone());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    assert!(attack(&mut g, giant, 1));
    assert!(block(&mut g, &[(wall, giant), (angel, giant)]));
    g.battlefield_find_mut(venom).unwrap().attached_to = Some(other);
    combat(&mut g);
    assert!(on_board(&g, wall) && !on_board(&g, angel));
}

/// CR 107.1b — Arahbo's X is 0 for a Cat with negative power, not a loss.
#[test]
fn arahbos_bonus_is_never_negative() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::arahbo_roar_of_the_world());
    let lions = ready(&mut g, 0, catalog::savannah_lions());
    let shrink = Effect::PumpPT {
        what: Selector::This,
        power: Value::Const(-3),
        toughness: Value::ZERO,
        duration: Duration::EndOfTurn,
    };
    resolve(&mut g, &shrink, lions, 0);
    let before = pt(&g, lions);
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    assert!(attack(&mut g, lions, 1));
    assert!(has(&g, lions, Keyword::Trample));
    assert_eq!(pt(&g, lions), before);
}

/// Galloping Lizrog's ruling — the +1/+1 counters it has itself may be removed and doubled too.
#[test]
fn galloping_lizrog_doubles_its_own_counters() {
    let mut g = pod(2);
    let lizrog = ready(&mut g, 0, catalog::galloping_lizrog());
    let bears = ready(&mut g, 0, catalog::grizzly_bears());
    for id in [lizrog, bears] {
        g.battlefield_find_mut(id).unwrap().add_counters(CounterType::PlusOnePlusOne, 1);
    }
    resolve(&mut g, &Effect::DoubleP1P1CountersFromYourCreatures, lizrog, 0);
    assert_eq!((count(&g, lizrog, CounterType::PlusOnePlusOne), count(&g, bears, CounterType::PlusOnePlusOne)), (4, 0));
}

/// CR 406.3 — Ignorant Bliss exiles the hand face down.
#[test]
fn ignorant_bliss_hides_the_hand() {
    let mut g = pod(2);
    let bears = hand(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::ignorant_bliss(), &[]);
    assert!(g.exile.iter().find(|c| c.id == bears).unwrap().face_down);
    end_step(&mut g, 0);
    assert!(in_hand(&g, 0, bears));
    assert!(!g.players[0].hand.iter().any(|c| c.face_down));
}
