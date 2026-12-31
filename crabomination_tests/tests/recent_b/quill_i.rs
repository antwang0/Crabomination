//! Comprehensive Rules subrules no test had named: the windows "before attackers", "after blockers" and "before damage"
//! open (CR 506.8), what is put into a combat, copies with exceptions, and choices nobody made (CR 506-509, 607, 707).

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

const PLUS: CounterType = CounterType::PlusOnePlusOne;

type Card = fn() -> CardDefinition;

fn with(n: usize, mine: &[Card], theirs: &[Card]) -> GameState {
    let mut g = pod(n);
    for c in mine {
        ready(&mut g, 0, c());
    }
    for c in theirs {
        ready(&mut g, 1, c());
    }
    g
}

/// The steps of seat 0's turn, combat gone through with `attackers`, in which `seat` may cast `def` at `targets`.
fn windows(g: &mut GameState, seat: usize, def: Card, targets: &[Target], attackers: &[CardId], combats: usize) -> Vec<TurnStep> {
    let (mut open, mut fought) = (vec![], 0);
    while g.active_player_idx == 0 {
        // Nobody has priority before the attack is declared (CR 508.1).
        if g.step == TurnStep::DeclareAttackers && (fought >= combats || attackers.is_empty()) {
            g.priority.player_with_priority = 0;
            let _ = g.perform_action(GameAction::DeclareAttackers(vec![]));
        }
        if g.step == TurnStep::DeclareAttackers && fought < combats && !attackers.is_empty() {
        } else if may_cast(g, seat, def(), targets) {
            open.push(g.step);
        }
        if g.step == TurnStep::DeclareAttackers && fought < combats && !attackers.is_empty() {
            fought += 1;
            for id in attackers {
                g.battlefield_find_mut(*id).unwrap().tapped = false;
            }
            assert!(attack_all(g, &attackers.iter().map(|&a| (a, 1)).collect::<Vec<_>>()));
            if may_cast(g, seat, def(), targets) {
                open.push(g.step);
            }
        }
        let step = g.step;
        while g.step == step && g.active_player_idx == 0 {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
    }
    open
}

/// CR 506.8a — "before attackers are declared" is over once that step begins, though nobody attacked.
#[test]
fn cr_506_8a_a_call_before_attackers() {
    use TurnStep::*;
    let mut g = with(2, &[catalog::grizzly_bears], &[]);
    let open = windows(&mut g, 1, catalog::sirens_call, &[], &[], 0);
    assert_eq!(open, [PreCombatMain, BeginCombat]);
}

/// CR 506.8d-e — "only before the combat damage step": of the first combat; with no attackers, before their step ends.
#[test]
fn cr_506_8d_a_berserk_before_damage() {
    use TurnStep::*;
    let mut g = with(2, &[catalog::grizzly_bears], &[]);
    let bear = of_name(&g, "Grizzly Bears")[0];
    let open = windows(&mut g.clone(), 0, catalog::berserk, &[perm(bear)], &[bear], 1);
    assert!(open.contains(&PreCombatMain) && open.contains(&DeclareBlockers) && !open.contains(&EndCombat) && !open.contains(&PostCombatMain), "{open:?}");
    let idle = windows(&mut g.clone(), 0, catalog::berserk, &[perm(bear)], &[], 0);
    assert_eq!(idle, [PreCombatMain, BeginCombat, DeclareAttackers]);
    // A second combat phase: its damage step isn't the one that counts.
    g.additional_combat_phases = 1;
    let twice = windows(&mut g, 0, catalog::berserk, &[perm(bear)], &[bear], 2);
    assert_eq!(twice.iter().filter(|s| **s == DeclareBlockers).count(), 1, "{twice:?}");
}

/// CR 506.8b, 506.8d-e — "only before blockers are declared" is open before combat; "only during combat before …" isn't,
/// and closes with the declare attackers step when nobody attacks.
#[test]
fn cr_506_8b_a_rapid_fire_before_blocks() {
    use TurnStep::*;
    let mut g = with(2, &[catalog::grizzly_bears], &[]);
    let bear = of_name(&g, "Grizzly Bears")[0];
    let fire = windows(&mut g.clone(), 0, catalog::rapid_fire, &[perm(bear)], &[bear], 1);
    assert_eq!(fire, [PreCombatMain, BeginCombat, DeclareAttackers]);
    let cry = windows(&mut g, 0, catalog::gorilla_war_cry, &[], &[], 0);
    assert_eq!(cry, [BeginCombat, DeclareAttackers]);
}

/// CR 506.8f — "after blockers are declared" never comes in a combat without attackers.
#[test]
fn cr_506_8f_no_blockers_to_come_after() {
    let mut g = with(2, &[catalog::grizzly_bears], &[]);
    let bear = of_name(&g, "Grizzly Bears")[0];
    assert!(windows(&mut g.clone(), 0, catalog::curtain_of_light, &[perm(bear)], &[], 0).is_empty());
    let open = windows(&mut g, 0, catalog::curtain_of_light, &[perm(bear)], &[bear], 1);
    assert!(!open.is_empty() && !open.contains(&TurnStep::DeclareAttackers) && !open.contains(&TurnStep::PostCombatMain), "{open:?}");
}

/// CR 508.3a, 508.4 — a token put there attacking a player who has left attacks nobody.
#[test]
fn cr_508_4a_an_angel_attacks_nobody() {
    let mut g = with(3, &[catalog::geist_of_saint_traft], &[]);
    let geist = of_name(&g, "Geist of Saint Traft")[0];
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    let at = crabomination::game::types::Attack { attacker: geist, target: crabomination::game::types::AttackTarget::Player(1) };
    g.perform_action(GameAction::DeclareAttackers(vec![at])).unwrap();
    assert_eq!(g.stack.len(), 1);
    g.concede(1);
    drain_stack(&mut g);
    let angel = tokens(&g, 0)[0];
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert_eq!((life(&g, 2), tapped(&g, angel)), (20, true));
}

/// CR 707.9b-c — "except it's 7/7": over a size that counts, and for what copies the copy.
#[test]
fn cr_707_9b_a_gargantuan_goyf() {
    let mut g = with(2, &[], &[catalog::tarmogoyf]);
    let goyf = of_name(&g, "Tarmogoyf")[0];
    bury(&mut g, 1, catalog::shock());
    let big = cast_copy(&mut g, catalog::quicksilver_gargantuan(), goyf);
    settle(&mut g);
    assert_eq!((pt(&g, goyf), pt(&g, big)), ((1, 2), (7, 7)));
    let again = cast_copy(&mut g, catalog::clone_card(), big);
    settle(&mut g);
    assert_eq!(pt(&g, again), (7, 7));
}

/// CR 707.9f — "if it's a creature, it enters with two more counters": judged as it would be copied.
#[test]
fn cr_707_9f_a_moritte_of_a_land() {
    for (def, counters) in [(catalog::mutavault as Card, 0), (catalog::grizzly_bears, 2)] {
        let mut g = pod(2);
        let of = ready(&mut g, 0, def());
        let twin = cast_copy(&mut g, catalog::moritte_of_the_frost(), of);
        settle(&mut g);
        assert_eq!((count(&g, twin, PLUS), name(&g, twin)), (counters, def().name));
    }
}

/// CR 607.5a — an ability that speaks of a choice its permanent never made does nothing.
#[test]
fn cr_607_5a_a_voice_that_chose_nothing() {
    let mut g = with(2, &[catalog::unstable_shapeshifter], &[]);
    let shape = of_name(&g, "Unstable Shapeshifter")[0];
    script(&mut g, [DecisionAnswer::Color(Color::White)]);
    let voice = cast(&mut g, catalog::voice_of_all(), &[]);
    settle(&mut g);
    assert!(has(&g, voice, Keyword::Protection(Color::White)));
    assert!(flying(&g, shape), "it is a Voice too");
    assert!(may_cast(&g, 1, catalog::swords_to_plowshares(), &[perm(shape)]));
    assert!(!may_cast(&g, 1, catalog::swords_to_plowshares(), &[perm(voice)]));
}

/// CR 731.2f, 708 — a pile turned face down is a 2/2, and up again is all its cards.
#[test]
fn cr_731_2f_a_pile_face_down() {
    let mut g = with(2, &[catalog::craw_wurm], &[]);
    let beast = of_name(&g, "Craw Wurm")[0];
    let id = hand(&mut g, 0, catalog::gemrazer());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastMutate { card_id: id, target: beast, on_top: true, x_value: None }).unwrap();
    drain_stack(&mut g);
    settle(&mut g);
    resolve(&mut g, &Effect::TurnFaceDown { what: Selector::This }, beast, 0);
    assert_eq!((pt(&g, beast), has(&g, beast, Keyword::Trample)), ((2, 2), false));
    resolve(&mut g, &Effect::TurnFaceUpFree { what: Selector::This, if_cant: None }, beast, 0);
    assert_eq!((pt(&g, beast), name(&g, beast), has(&g, beast, Keyword::Trample)), ((4, 4), "Gemrazer", true));
    destroy(&mut g, beast);
    let mut dead: Vec<_> = g.players[0].graveyard.iter().map(|c| c.definition.name).collect();
    dead.sort_unstable();
    assert_eq!(dead, ["Craw Wurm", "Gemrazer"]);
}
