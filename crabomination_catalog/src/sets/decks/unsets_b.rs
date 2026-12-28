//! Un-set cards the ordinary rules carry with a line of their own. Tests in `tests/recent_b/unsets_b.rs`.

use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType as C, EventKind, EventScope, Keyword, Predicate,
    SelectionRequirement as R,
};
use crate::effect::shortcut::{etb, on_attack, unless_paid_before};
use crate::effect::{DelayedTriggerKind, Effect, PlayerRef, Selector, StaticEffect, Value, VoteOption, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{ManaCost, b, cost, generic, r, w};

/// Infinity Elemental — {4}{R}{R}{R} ∞/5. A million stands for its infinite power.
pub fn infinity_elemental() -> CardDefinition {
    creature("Infinity Elemental", cost(&[generic(4), r(), r(), r()]), vec![C::Elemental], 1_000_000, 5)
}

/// Staff of the Letter Magus — {3}. A letter, as it enters. A spell: a life for each time its name has it.
pub fn staff_of_the_letter_magus() -> CardDefinition {
    CardDefinition {
        as_enters_effect: Some(Effect::ChooseLetterForSource),
        triggered_abilities: vec![on(
            EventKind::SpellCast,
            EventScope::AnyPlayer,
            gain_by(Value::ChosenLetterInNameOf(arc(Selector::TriggerSource))),
        )],
        ..card("Staff of the Letter Magus", cost(&[generic(3)]), CardType::Artifact, Effect::Noop)
    }
}

/// Togglodyte — {3} 4/4, turned on (a charge counter is its switch). A spell flips it; off, it can't fight and deals nothing.
pub fn togglodyte() -> CardDefinition {
    let switch = CounterType::Charge;
    let on_now = || Predicate::SourceHasCountersAtLeast { counter: switch, n: 1 };
    let flip = Effect::If {
        cond: on_now(),
        then: Box::new(shed(Selector::This, switch, 1)),
        else_: Box::new(put(Selector::This, switch, 1)),
    };
    let off = [Keyword::CantAttack, Keyword::CantBlock, Keyword::DealsNoDamage].map(|keyword| {
        stat(
            "As long as this is turned off, it can't attack or block, and prevent all damage it would deal.",
            StaticEffect::SelfHasKeywordWhilePredicate { keyword, condition: not(on_now()) },
        )
    });
    also(
        CardType::Artifact,
        CardDefinition {
            enters_with_counters: Some((switch, n(1))),
            triggered_abilities: vec![on(EventKind::SpellCast, EventScope::AnyPlayer, flip)],
            static_abilities: off.into(),
            ..creature("Togglodyte", cost(&[generic(3)]), vec![C::Golem], 4, 4)
        },
    )
}

/// The Fallen Apart — {2}{B}{B} 4/4 with two arms and two legs. Damage takes one of them; no legs, no attack; no arms, no block.
pub fn the_fallen_apart() -> CardDefinition {
    let (arm, leg) = (CounterType::Arm, CounterType::Leg);
    let lacks = |limb, keyword, text| {
        let condition = not(Predicate::SourceHasCountersAtLeast { counter: limb, n: 1 });
        stat(text, StaticEffect::SelfHasKeywordWhilePredicate { keyword, condition })
    };
    let has = |limb| Predicate::SourceHasCountersAtLeast { counter: limb, n: 1 };
    let either = choose_among(vec![("A leg", shed(Selector::This, leg, 1)), ("An arm", shed(Selector::This, arm, 1))]);
    let loses = Effect::If {
        cond: both(has(arm), has(leg)),
        then: Box::new(either),
        else_: Box::new(seq(vec![shed(Selector::This, leg, 1), shed(Selector::This, arm, 1)])),
    };
    CardDefinition {
        enters_with_counters: Some((arm, n(2))),
        as_enters_effect: Some(put(Selector::This, leg, 2)),
        triggered_abilities: vec![on_self(EventKind::DealtDamage, loses)],
        static_abilities: vec![
            lacks(leg, Keyword::CantAttack, "This creature can't attack if it has no legs."),
            lacks(arm, Keyword::CantBlock, "This creature can't block if it has no arms."),
        ],
        ..creature("The Fallen Apart", cost(&[generic(2), b(), b()]), vec![C::Zombie], 4, 4)
    }
}

/// Sly Spy — {2}{B} 2/2, the one of its six printings with a die. Connects: that player loses what a d6 shows.
pub fn sly_spy() -> CardDefinition {
    let victim = || player(PlayerRef::Target(0));
    let roll = Effect::RollDie {
        sides: 6,
        count: n(1),
        modifier: n(0),
        reroll_at_most: 0,
        ignore_lowest: 0,
        results: vec![(0, u8::MAX, Effect::LoseLife { who: victim(), amount: Value::LastDieRoll })],
        on_doubles: None,
    };
    CardDefinition {
        triggered_abilities: vec![on_self(EventKind::DealsCombatDamageToPlayer, roll)],
        ..creature("Sly Spy", cost(&[generic(2), b()]), vec![C::Human, C::Spy], 2, 2)
    }
}

/// Buzzing Whack-a-Doodle — {4}. You and an opponent secretly choose Whack or Doodle; agreed, it is that, and Buzz otherwise.
pub fn buzzing_whack_a_doodle() -> CardDefinition {
    // The mark says which: one charge counter is Whack, two Doodle, none Buzz.
    let mark = CounterType::Charge;
    let marks = |k: u32| {
        let at_least = |n| Predicate::SourceHasCountersAtLeast { counter: mark, n };
        if k == 0 { not(at_least(1)) } else { both(at_least(k), not(at_least(k + 1))) }
    };
    let guess = |mine: i32| Effect::PlayerChoosesOne {
        who: PlayerRef::ChosenPlayerOfSource,
        options: vec![
            VoteOption::new("Whack", if mine == 1 { put(Selector::This, mark, 1) } else { Effect::Noop }),
            VoteOption::new("Doodle", if mine == 2 { put(Selector::This, mark, 2) } else { Effect::Noop }),
        ],
    };
    CardDefinition {
        triggered_abilities: vec![etb(an_opponent(choose_among(vec![("Whack", guess(1)), ("Doodle", guess(2))])))],
        activated_abilities: vec![
            only_if(marks(1), tap_act(ManaCost::default(), target_player(R::Player, lose(player(PlayerRef::Target(0)), 2)))),
            only_if(marks(2), tap_act(ManaCost::default(), gain(3))),
            only_if(marks(0), tap_act(cost(&[generic(2)]), draw(1))),
        ],
        ..card("Buzzing Whack-a-Doodle", cost(&[generic(4)]), CardType::Artifact, Effect::Noop)
    }
}

/// Rocket-Powered Turbo Slug — {3}{R} 3/1 with super haste: out of your hand tapped and attacking as you declare attackers,
/// and its mana cost paid on your next turn, or that turn's end step loses you the game.
pub fn rocket_powered_turbo_slug() -> CardDefinition {
    let price = || cost(&[generic(3), r()]);
    let bill = unless_paid_before(PlayerRef::You, price(), Effect::LoseGame { who: PlayerRef::You });
    let launch = seq(vec![
        Effect::Move { what: Selector::This, to: onto_yours(true) },
        Effect::JoinCombatAttacking { what: Selector::This },
        Effect::DelayUntil {
            kind: DelayedTriggerKind::YourNextUpkeep,
            body: Box::new(Effect::DelayUntil { kind: DelayedTriggerKind::YourNextEndStep, body: Box::new(bill) }),
        },
    ]);
    CardDefinition {
        activated_abilities: vec![only_if(
            both(your_turn(), Predicate::CurrentStepIs(TurnStep::DeclareAttackers)),
            ActivatedAbility { from_hand: true, ..act(ManaCost::default(), launch) },
        )],
        ..creature("Rocket-Powered Turbo Slug", price(), vec![C::Slug], 3, 1)
    }
}

/// Do-It-Yourself Seraph — {4}{W}{W} 4/4 flying. Attacks: you may exile an artifact card out of your library; it has what they have.
pub fn do_it_yourself_seraph() -> CardDefinition {
    let part = seq(vec![
        tutor(R::Artifact, ZoneDest::ExileWithSourceStamp),
        Effect::GainTextBoxOf { what: Selector::This, of: Selector::LastMoved },
    ]);
    also(
        CardType::Artifact,
        CardDefinition {
            keywords: vec![Keyword::Flying],
            triggered_abilities: vec![on_attack(may("Search your library for an artifact card to exile?", part))],
            ..creature("Do-It-Yourself Seraph", cost(&[generic(4), w(), w()]), vec![C::Cyborg, C::Angel], 4, 4)
        },
    )
}
