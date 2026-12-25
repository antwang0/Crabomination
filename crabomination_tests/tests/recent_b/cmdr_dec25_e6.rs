//! Seated cards against their own rulings (two-hundred-twenty-eighth), part 6.

use crabomination::card::{CardId, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::GameEvent;
use crabomination::game::{GameAction, GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

/// `effect` resolves for `seat` and its triggers go on the stack, unresolved.
fn step(g: &mut GameState, effect: &Effect, source: CardId, seat: usize) {
    let ev = g.resolve_effect(effect, &EffectContext::for_ability(source, seat, None)).unwrap();
    g.dispatch_triggers_for_events(&ev);
}

/// Karmic Justice answers the opponent who did the destroying, not another one.
#[test]
fn karmic_justice_answers_the_destroyer() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::karmic_justice());
    let stone = ready(&mut g, 0, catalog::catalyst_stone());
    let bystander = ready(&mut g, 1, catalog::serra_angel());
    let theirs = ready(&mut g, 2, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    step(&mut g, &Effect::Destroy { what: Selector::This }, stone, 2);
    drain_stack(&mut g);
    assert!(on_board(&g, bystander));
    assert!(!on_board(&g, theirs));
}

/// Aurelia's Vindicator exiles *up to* X: a surplus X doesn't reach its controller's own creatures.
#[test]
fn aurelias_vindicator_exiles_up_to_x() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::aurelias_vindicator());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::hill_giant());
    g.battlefield_find_mut(angel).unwrap().cast_x_value = 3;
    g.dispatch_triggers_for_events(&[GameEvent::TurnedFaceUp { card_id: angel }]);
    drain_stack(&mut g);
    assert!(exiled(&g, theirs));
    assert!(on_board(&g, mine));
}

/// Kinzu of the Bleak Coven: with the dead card gone from the graveyard there is nothing to exile,
/// so no life is paid and no copy is made.
#[test]
fn kinzu_needs_the_card_to_exile() {
    for gone in [false, true] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::kinzu_of_the_bleak_coven());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        script(&mut g, [yes()]);
        step(&mut g, &Effect::Destroy { what: Selector::This }, bear, 0);
        if gone {
            step(&mut g, &Effect::Exile { what: Selector::This }, bear, 1);
        }
        let before = life(&g, 0);
        drain_stack(&mut g);
        assert_eq!((before - life(&g, 0), tokens(&g, 0).len()), if gone { (0, 0) } else { (2, 1) });
    }
}

/// CR 702.11d — Odric, Blood-Cursed counts hexproof from black as hexproof, beside first strike.
#[test]
fn odric_counts_hexproof_from_a_color() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::knight_of_grace());
    enters(&mut g, 0, catalog::odric_blood_cursed());
    assert_eq!(named(&g, "Blood"), 2);
}

/// Animist's Might is cheaper for a legendary creature you control, not for an opponent's.
#[test]
fn animists_might_discount_is_for_your_legend() {
    for yours in [true, false] {
        let mut g = pod(2);
        let (a, b) = if yours {
            (catalog::isamaru_hound_of_konda(), catalog::grizzly_bears())
        } else {
            (catalog::grizzly_bears(), catalog::isamaru_hound_of_konda())
        };
        let mine = ready(&mut g, 0, a);
        let theirs = ready(&mut g, 1, b);
        let spell = hand(&mut g, 0, catalog::animists_might());
        g.players[0].mana_pool.add(Color::Green, 1);
        let cast = g.perform_action(GameAction::CastSpell {
            card_id: spell,
            target: Some(perm(mine)),
            additional_targets: vec![perm(theirs)],
            mode: None,
            x_value: None,
        });
        assert_eq!(cast.is_ok(), yours);
    }
}

/// CR 104.4a — Triskaidekaphobia with everyone at 13: all lose at once, a draw.
#[test]
fn triskaidekaphobia_over_a_table_at_thirteen_is_a_draw() {
    let mut g = pod(3);
    ready(&mut g, 0, catalog::triskaidekaphobia());
    for p in &mut g.players {
        p.life = 13;
    }
    upkeep(&mut g, 0);
    assert_eq!(g.game_over, Some(None));
}

/// Rashka the Slayer: one black creature among those it blocks is enough, and it swells once.
#[test]
fn rashka_blocking_two_needs_one_black() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::brave_the_sands());
    let rashka = ready(&mut g, 1, catalog::rashka_the_slayer());
    let white = ready(&mut g, 0, catalog::savannah_lions());
    let black = ready(&mut g, 0, catalog::walking_corpse());
    assert!(attack_all(&mut g, &[(white, 1), (black, 1)]));
    assert!(block(&mut g, &[(rashka, white), (rashka, black)]));
    assert_eq!(pt(&g, rashka), (4, 5));
}

/// CR 701.17b — "you may mill two cards" isn't offered over a library of one.
#[test]
fn an_optional_mill_needs_the_cards() {
    for left in [1, 2] {
        let mut g = pod(2);
        g.players[0].library.clear();
        for _ in 0..left {
            g.add_card_to_library(0, catalog::island());
        }
        script(&mut g, [yes()]);
        enters(&mut g, 0, catalog::daggerfang_duo());
        assert_eq!(g.players[0].library.len(), if left == 1 { 1 } else { 0 });
    }
}

/// Ballroom Brawlers: first strike or lifelink is chosen as the ability resolves, and both gain it.
#[test]
fn ballroom_brawlers_choose_on_resolution() {
    let mut g = pod(2);
    let brawlers = ready(&mut g, 0, catalog::ballroom_brawlers());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Amount(1)]);
    assert!(attack(&mut g, brawlers, 1));
    for id in [brawlers, bear] {
        assert!(has(&g, id, Keyword::Lifelink));
        assert!(!has(&g, id, Keyword::FirstStrike));
    }
}
