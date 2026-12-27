//! Unknown Event playtest cards, eighth file: the ones that ask which of the event's two teams you're on
//! (`Predicate::OnEventTeam`), and a few others. Tests in `tests/recent_b/unknown_event_b.rs`.

use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    AlternativeCost, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, Keyword, Predicate,
    SelectionRequirement as R,
};
use crate::effect::shortcut::etb;
use crate::effect::{Effect, ManaPayload, PlayerRef, Selector, StaticEffect, Value};
use crate::mana::{Color, ManaCost, b, cost, g, generic, phyrexian, r, u, w};

/// "If you're on the Mirran team" / "Team Cloudspire".
fn first_team() -> Predicate {
    Predicate::OnEventTeam { who: PlayerRef::You, second: false }
}

/// "If you're on the Phyrexian team" / "Team Speed Demons".
fn second_team() -> Predicate {
    Predicate::OnEventTeam { who: PlayerRef::You, second: true }
}

/// "Team A — [first]. Team B — [second]."
fn by_team(first: Effect, second: Effect) -> Effect {
    Effect::If { cond: first_team(), then: Box::new(first), else_: Box::new(second) }
}

fn has_while(description: &'static str, condition: Predicate, keyword: Keyword) -> crate::effect::StaticAbility {
    stat(description, StaticEffect::SelfHasKeywordWhilePredicate { keyword, condition })
}

/// Team Acceleration — {1}{G} sorcery. Two 1/1 white Warriors, or a basic land onto the battlefield tapped.
pub fn team_acceleration() -> CardDefinition {
    let warriors = mint(n(2), token("Warrior", 1, 1, vec![Color::White], vec![C::Warrior]));
    sorcery("Team Acceleration", cost(&[generic(1), g()]), by_team(warriors, tutor(R::Land.and(R::IsBasicLand), onto_yours(true))))
}

/// Draw Team Lines — {2}{W}{W} sorcery. Destroys every creature of power 4 or more, or returns your buried ones of power 3 or less.
pub fn draw_team_lines() -> CardDefinition {
    let wrath = destroy(each(R::Creature.and(R::PowerAtLeast(4))));
    let rise = Effect::ReturnAllMatchingFromGraveyardToBattlefield {
        who: PlayerRef::You,
        filter: R::Creature.and(R::PowerAtMost(3)),
        sacrifice_eot: false,
    };
    sorcery("Draw Team Lines", cost(&[generic(2), w(), w()]), by_team(wrath, rise))
}

/// Team Mage — {2}{U} 2/2. Enters: tutors an artifact of mana value 4 or more, or 3 or less.
pub fn team_mage() -> CardDefinition {
    let find = |mv| tutor_to_hand(R::Artifact.and(mv));
    CardDefinition {
        triggered_abilities: vec![etb(by_team(find(R::ManaValueAtLeast(4)), find(R::ManaValueAtMost(3))))],
        ..creature("Team Mage", cost(&[generic(2), u()]), vec![C::Human, C::Wizard], 2, 2)
    }
}

/// Tricky Mage — {2}{U} 2/2. Enters: tutors an artifact of mana value 2 or less, or 6 or more.
pub fn tricky_mage() -> CardDefinition {
    let find = |mv| tutor_to_hand(R::Artifact.and(mv));
    CardDefinition {
        triggered_abilities: vec![etb(by_team(find(R::ManaValueAtMost(2)), find(R::ManaValueAtLeast(6))))],
        ..creature("Tricky Mage", cost(&[generic(2), u()]), vec![C::Human, C::Wizard], 2, 2)
    }
}

/// Unclaimed Tanadon — {5}{G}{G} 8/6. {1} less for one team; its green is Phyrexian mana for the other.
pub fn unclaimed_tanadon() -> CardDefinition {
    also(
        CardType::Artifact,
        CardDefinition {
            self_cost_reduction_if: Some((first_team(), 1)),
            alternative_cost: Some(AlternativeCost {
                mana_cost: cost(&[generic(5), phyrexian(Color::Green), phyrexian(Color::Green)]),
                condition: Some(second_team()),
                ..Default::default()
            }),
            ..creature("Unclaimed Tanadon", cost(&[generic(5), g(), g()]), vec![C::Beast], 8, 6)
        },
    )
}

/// Unclaimed Cat — {2}{W} 3/3. Lifelink, or toxic 1.
pub fn unclaimed_cat() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![
            has_while("If you're on the Mirran team, Unclaimed Cat has lifelink.", first_team(), Keyword::Lifelink),
            has_while("If you're on the Phyrexian team, Unclaimed Cat has toxic 1.", second_team(), Keyword::Toxic(1)),
        ],
        ..creature("Unclaimed Cat", cost(&[generic(2), w()]), vec![C::Cat], 3, 3)
    }
}

/// Unclaimed Blessing — {B} instant. A +1/+1 counter and lifelink, or a -1/-1 counter and deathtouch.
pub fn unclaimed_blessing() -> CardDefinition {
    let it = || Selector::Target(0);
    let give = |kind, keyword| seq(vec![put(it(), kind, 1), grant_eot(it(), keyword)]);
    let bless = by_team(give(CounterType::PlusOnePlusOne, Keyword::Lifelink), give(CounterType::MinusOneMinusOne, Keyword::Deathtouch));
    instant("Unclaimed Blessing", cost(&[b()]), targets(1, 1, R::Creature, bless))
}

/// Good Knight — {W}{W} 2/2 first strike. Not for a Phyrexian to cast. (Its point is the event's.)
pub fn good_knight() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        cast_condition: Some(first_team()),
        ..creature("Good Knight", cost(&[w(), w()]), vec![C::Cat, C::Knight], 2, 2)
    }
}

/// Bad Knight — {B}{B} 2/2 first strike. Not for a Mirran to cast. (Its point is the event's.)
pub fn bad_knight() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        cast_condition: Some(second_team()),
        ..creature("Bad Knight", cost(&[b(), b()]), vec![C::Phyrexian, C::Knight], 2, 2)
    }
}

/// Furnace Oriflamme — {2}{R} enchantment. Your creatures get +1/+0, and haste or trample.
pub fn furnace_oriflamme() -> CardDefinition {
    let team = || each(yours(R::Creature));
    let gives = |line, condition, keyword| {
        let inner = Box::new(StaticEffect::GrantKeyword { applies_to: team(), keyword });
        stat(line, StaticEffect::WhileCondition { condition, inner })
    };
    CardDefinition {
        static_abilities: vec![
            stat("Creatures you control get +1/+0.", StaticEffect::PumpPT { applies_to: team(), power: 1, toughness: 0 }),
            gives("If you're on the Mirran team, creatures you control have haste.", first_team(), Keyword::Haste),
            gives("If you're on the Phyrexian team, creatures you control have trample.", second_team(), Keyword::Trample),
        ],
        ..card("Furnace Oriflamme", cost(&[generic(2), r()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Unknown Event Shores — the color it was circled for is chosen as it enters. {T}: that color. {1}, {T}: any color.
pub fn unknown_event_shores() -> CardDefinition {
    CardDefinition {
        as_enters_effect: Some(Effect::ChooseColorForSelf),
        activated_abilities: vec![
            tap_act(ManaCost::default(), add(ManaPayload::ChosenColorOfSource)),
            tap_act(cost(&[generic(1)]), add(ManaPayload::AnyOneColor(n(1)))),
        ],
        ..card("Unknown Event Shores", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// Power Level Analyzer — {3} 0/0. You and an opponent each name a number up to 10: a +1/+1 counter for each between them, seven for a match.
pub fn power_level_analyzer() -> CardDefinition {
    let counters = |amount| Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount };
    also(
        CardType::Artifact,
        CardDefinition {
            as_enters_effect: Some(Effect::SecretNumbersMatch {
                opponent: PlayerRef::HostileOpponent,
                max: 10,
                on_match: Box::new(counters(n(7))),
                on_miss: Box::new(counters(Value::XFromCost)),
                fresh: false,
            }),
            ..creature("Power Level Analyzer", cost(&[generic(3)]), vec![C::Construct], 0, 0)
        },
    )
}

/// Bin Chicken — {3}{B}{B} 3/2. Your Foods are Junk and your Junk is Food. Enters: a Food, or amass Birds by your Foods. Comes back for {3}{B}{B}
/// and an artifact card.
pub fn bin_chicken() -> CardDefinition {
    let treat = |have: ArtifactSubtype, ability| StaticEffect::GrantActivatedAbility {
        applies_to: each(yours(R::IsToken.and(R::HasArtifactSubtype(have)))),
        ability,
        condition: None,
    };
    let line = "You may treat Food tokens as though they were Junk tokens and vice versa.";
    let of = |t: crate::card::TokenDefinition| t.activated_abilities[0].clone();
    let foods = Value::count(each(yours(R::HasArtifactSubtype(ArtifactSubtype::Food).or(R::HasArtifactSubtype(ArtifactSubtype::Junk)))));
    let army = Effect::Amass { who: PlayerRef::You, count: foods, extra_type: Some(C::Bird) };
    CardDefinition {
        static_abilities: vec![
            stat(line, treat(ArtifactSubtype::Food, of(crabomination_base::tokens::junk_token()))),
            stat(line, treat(ArtifactSubtype::Junk, of(crabomination_base::tokens::food_token()))),
        ],
        triggered_abilities: vec![etb(Effect::ChooseMode(vec![mint(n(1), crabomination_base::tokens::food_token()), army]))],
        activated_abilities: vec![crate::card::ActivatedAbility {
            from_graveyard: true,
            exile_other_filter: Some((R::Artifact, 1)),
            ..act(cost(&[generic(3), b(), b()]), Effect::Move { what: Selector::This, to: onto_yours(false) })
        }],
        ..creature("Bin Chicken", cost(&[generic(3), b(), b()]), vec![C::Bird, C::Pest], 3, 2)
    }
}
