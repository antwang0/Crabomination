//! Comprehensive Rules subrules no test had named, each with a card that shows it.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, PlayerRef, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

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

fn face(n: usize) -> Target {
    Target::Player(n)
}

/// CR 113.6a — a characteristic-defining ability functions in every zone: a Nightmare in a library has as much power as its owner has Swamps.
#[test]
fn cr_113_6a_a_nightmare_in_the_library() {
    for (swamps, found) in [(2, true), (3, false)] {
        let mut g = with(2, &vec![catalog::swamp as Card; swamps], &[]);
        let horse = on_top(&mut g, 0, catalog::nightmare());
        script(&mut g, [DecisionAnswer::Search(Some(horse))]);
        enters(&mut g, 0, catalog::imperial_recruiter());
        assert_eq!(in_hand(&g, 0, horse), found, "{swamps} Swamps");
    }
}

/// CR 303.4j — an Aura moved by an effect to what it can't enchant stays where it is.
#[test]
fn cr_303_4j_a_graft_with_nowhere_to_go() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let peace = cast_by(&mut g, 0, catalog::pacifism(), &[perm(bear)]);
    ready(&mut g, 1, catalog::forest());
    cast(&mut g, catalog::aura_graft(), &[perm(peace)]);
    settle(&mut g);
    assert_eq!(g.battlefield_find(peace).unwrap().attached_to, Some(bear));
    let foe = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::aura_graft(), &[perm(peace)]);
    settle(&mut g);
    assert_eq!(g.battlefield_find(peace).unwrap().attached_to, Some(foe));
}

/// CR 601.3c — "as though it had flash if you pay {2} more" is an offer for the dearer spell alone.
#[test]
fn cr_601_3c_a_rout_at_instant_speed() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    assert!(!may_cast(&g, 0, catalog::rout(), &[]));
    let id = hand(&mut g, 0, catalog::rout());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellAlternative { card_id: id, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(!on_board(&g, bear));
}

/// CR 603.10f — a trigger on a player losing the game looks back at the table that player was at.
#[test]
fn cr_603_10f_a_tyrant_hears_a_player_lose() {
    let mut g = with(3, &[catalog::blood_tyrant], &[]);
    let lord = of_name(&g, "Blood Tyrant")[0];
    g.players[1].life = 1;
    cast(&mut g, catalog::shock(), &[face(1)]);
    settle(&mut g);
    assert_eq!(count(&g, lord, PLUS), 5);
}

/// CR 614.11b — "draw a card and reveal it; if it isn't a land, discard it": what a dredge brought instead isn't discarded.
#[test]
fn cr_614_11b_a_dredge_for_a_sindbad() {
    let mut g = with(2, &[catalog::sindbad], &[]);
    let man = of_name(&g, "Sindbad")[0];
    let imp = bury(&mut g, 0, catalog::stinkweed_imp());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![imp])]);
    assert!(activate(&mut g, man, 0, &[]));
    assert!(in_hand(&g, 0, imp));
    // Without one, a spell goes.
    let mut g = with(2, &[catalog::sindbad], &[]);
    let man = of_name(&g, "Sindbad")[0];
    let shock = on_top(&mut g, 0, catalog::shock());
    assert!(activate(&mut g, man, 0, &[]));
    assert!(in_graveyard(&g, 0, shock));
}

/// CR 701.10c, 107.1b — a power below nothing, doubled, is further below; "+X/+0, where X is its power" is +0 then.
#[test]
fn cr_701_10c_nothing_doubled() {
    for (spell, want) in [(catalog::unleash_fury as Card, -2), (catalog::berserk, -1)] {
        let mut g = pod(2);
        let wall = ready(&mut g, 0, catalog::ornithopter());
        let less = Effect::PumpPT { what: Selector::This, power: Value::Const(-1), toughness: Value::ZERO, duration: Duration::EndOfTurn };
        resolve(&mut g, &less, wall, 0);
        assert_eq!(pt(&g, wall).0, -1);
        cast(&mut g, spell(), &[perm(wall)]);
        assert_eq!(pt(&g, wall).0, want, "{}", spell().name);
    }
}

/// CR 702.22i — an effect that blocks one of a band blocks them all.
#[test]
fn cr_702_22i_a_band_dazzled() {
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, catalog::benalish_hero()), ready(&mut g, 0, catalog::craw_wurm()));
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 0;
    let attack = |attacker| crabomination::game::types::Attack { attacker, target: crabomination::game::types::AttackTarget::Player(1) };
    let banded = GameAction::DeclareAttackersBanded { attacks: vec![attack(a), attack(b)], bands: vec![vec![a, b]] };
    g.perform_action(banded).unwrap();
    drain_stack(&mut g);
    until(&mut g, 0, TurnStep::DeclareBlockers);
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![])).unwrap();
    announce(&mut g, 0, catalog::curtain_of_light(), &[perm(b)]);
    drain_stack(&mut g);
    combat(&mut g);
    assert_eq!(life(&g, 1), 20);
}

/// CR 702.165c-d — what backup grants is what is printed on the card, settled as the ability is put on the stack.
#[test]
fn cr_702_165d_a_backup_that_lost_its_hexproof() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    let id = hand(&mut g, 0, catalog::saiba_cryptomancer());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    while !on_board(&g, id) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.stack.len(), 1);
    resolve_only(&mut g, &Effect::LoseAllAbilities { what: Selector::This, duration: Duration::EndOfTurn }, id);
    drain_stack(&mut g);
    assert_eq!((pt(&g, bear), has(&g, bear, Keyword::Hexproof), has(&g, id, Keyword::Hexproof)), ((3, 3), true, false));
}

/// An effect applied at once, the stack left as it is.
fn resolve_only(g: &mut GameState, effect: &Effect, source: crabomination::card::CardId) {
    g.resolve_effect(effect, &crabomination::game::effects::EffectContext::for_ability(source, 1, None)).unwrap();
}

/// CR 701.24f, 701.23h — a library searched twice before it is shuffled is shuffled once.
#[test]
fn cr_701_23h_one_search_one_shuffle() {
    let mut g = with(2, &[], &[catalog::cosis_trickster]);
    let fish = of_name(&g, "Cosi's Trickster")[0];
    announce(&mut g, 0, catalog::cultivate(), &[]);
    while g.stack.len() == 1 && g.stack.iter().any(|i| !matches!(i, crabomination::game::types::StackItem::Trigger { .. })) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.stack.len(), 1, "one shuffle, one trigger");
    script(&mut g, [yes()]);
    drain_stack(&mut g);
    assert_eq!(count(&g, fish, PLUS), 1);
}

/// CR 115.7f — new targets for a spell that divides: each new one takes the old one's share.
#[test]
fn cr_115_7f_a_divided_spell_redirected() {
    let mut g = pod(3);
    let (a, b) = (ready(&mut g, 1, catalog::craw_wurm()), ready(&mut g, 1, catalog::craw_wurm()));
    let (c, d) = (ready(&mut g, 2, catalog::craw_wurm()), ready(&mut g, 2, catalog::craw_wurm()));
    let bolt = announce(&mut g, 0, catalog::forked_bolt(), &[perm(a), perm(b)]);
    script(&mut g, [DecisionAnswer::Target(perm(c)), DecisionAnswer::Target(perm(d))]);
    announce(&mut g, 1, catalog::redirect(), &[Target::Permanent(bolt)]);
    drain_stack(&mut g);
    let hurt = [a, b, c, d].map(|i| g.battlefield_find(i).unwrap().damage);
    assert_eq!(hurt.iter().sum::<u32>(), 2, "{hurt:?}");
    assert!(hurt.iter().all(|&h| h < 2), "{hurt:?}");
}

/// CR 115.9a — "a single target" counts how often something was chosen, not what is still there.
#[test]
fn cr_115_9a_a_swerve_for_one_target() {
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 1, catalog::craw_wurm()), ready(&mut g, 1, catalog::craw_wurm()));
    let bolt = announce(&mut g, 0, catalog::forked_bolt(), &[perm(a), perm(b)]);
    assert!(!may_cast(&g, 1, catalog::swerve(), &[Target::Permanent(bolt)]));
    let mut one = g.clone();
    destroy_only(&mut one, b);
    assert!(!may_cast(&one, 1, catalog::swerve(), &[Target::Permanent(bolt)]), "two were chosen");
}

fn destroy_only(g: &mut GameState, id: crabomination::card::CardId) {
    resolve_only(g, &Effect::Destroy { what: Selector::This }, id);
}

/// CR 702.15d — lifelink works from wherever its source is: a Ballista that spent its last counter.
#[test]
fn cr_702_15d_a_link_from_the_graveyard() {
    let mut g = pod(2);
    let ball = ready(&mut g, 0, catalog::walking_ballista());
    put(&mut g, ball, PLUS, 2);
    let link = Effect::GrantKeyword { what: Selector::This, keyword: Keyword::Lifelink, duration: Duration::EndOfTurn };
    resolve(&mut g, &link, ball, 0);
    // The last counter: it is dead before the ability resolves.
    let shoot = |g: &mut GameState| activate(g, ball, 0, &[face(1)]);
    assert!(shoot(&mut g));
    settle(&mut g);
    assert!(shoot(&mut g));
    settle(&mut g);
    assert!(!on_board(&g, ball));
    assert_eq!((life(&g, 0), life(&g, 1)), (22, 18));
}

/// CR 611.2f — "the next creature spell you cast this turn": the first after it, and no other.
#[test]
fn cr_611_2f_the_next_spell() {
    let mut g = pod(2);
    cast(&mut g, catalog::savage_summoning(), &[]);
    g.active_player_idx = 1;
    let one = cast_by(&mut g, 0, catalog::grizzly_bears(), &[]);
    settle(&mut g);
    assert_eq!(count(&g, one, PLUS), 1);
    assert!(!may_cast(&g, 0, catalog::grizzly_bears(), &[]));
}

/// CR 121.3a, 701.23g — a search may be chosen though what follows can't be done; an empty library may be drawn from.
#[test]
fn cr_121_3a_a_draw_from_an_empty_library_may_be_chosen() {
    let mut g = pod(2);
    g.players[0].library.clear();
    script(&mut g, [yes()]);
    let may = Effect::MayDo { description: "draw".into(), body: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }) };
    resolve(&mut g, &may, crabomination::card::CardId(0), 0);
    settle(&mut g);
    assert!(g.is_game_over());
}

/// CR 104.4a — everyone at no life at once is a draw, whoever did it.
#[test]
fn cr_104_4a_a_table_drained() {
    let mut g = pod(3);
    let win = Effect::Seq(vec![
        Effect::LoseLife { who: Selector::Player(PlayerRef::You), amount: Value::Const(99) },
        Effect::LoseLife { who: Selector::Player(PlayerRef::EachOpponent), amount: Value::Const(99) },
    ]);
    resolve(&mut g, &win, crabomination::card::CardId(0), 0);
    settle(&mut g);
    assert_eq!(g.game_over, Some(None), "a draw");
}
