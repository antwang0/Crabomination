//! Un-set and playtest cards, the second hundred: dice, guild-of-three devotion, and more double legends. Tests in
//! `tests/recent_b/playtest_b.rs`.

use super::alchemy_kit::{begin_combat, enters_yours, instant_or_sorcery, legend, on_combat_damage, once_per_batch};
use super::cmdr_kit::{
    act, arc, aura, card, creature, destroy, dmg, each, end_step, equipment, filtered, gain, gain_by, grant_eot,
    grow, how_many, kind, lose, mana_of, may, mint, n, named, not, on, on_self, player, pump, pump_by, put, sac_act, seq,
    shed, stat, subject, tap_act, target_player, tgt, theirs, to_hand, token, upkeep, when, you_cast, yours,
};
use super::playtest_a::banana;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C,
    DynamicPt, EquipBonus, EventKind, EventScope, Keyword, LandType, MayPlayDuration, Predicate,
    SelectionRequirement as R, StateTriggeredAbility, Subtypes, Supertype, TokenDefinition, TriggeredAbility, WardCost,
};
use crate::effect::shortcut::{
    choose_one_then, chosen_one, devour, etb, mentor, mobilize_value, on_attack, on_dies, prowess, target_any,
};
use crate::effect::{
    Duration, Effect, KeywordAct, ManaPayload, PlayerRef, PlayerStaticTarget, RulebreakerCards, Selector,
    StaticEffect, Value,
};
use crate::mana::{Color, ManaCost, SpendRestriction, b, colorless, cost, g, generic, hybrid, phyrexian, r, u, w, x};
use crate::sets::{enters_tapped, tap_add};
use crabomination_base::tokens::{food_token, treasure_token};

fn enchantment(name: &'static str, mana: ManaCost) -> CardDefinition {
    card(name, mana, CardType::Enchantment, Effect::Noop)
}

fn artifact(name: &'static str, mana: ManaCost) -> CardDefinition {
    card(name, mana, CardType::Artifact, Effect::Noop)
}

fn land(name: &'static str) -> CardDefinition {
    card(name, cost(&[]), CardType::Land, Effect::Noop)
}

fn with_keywords(t: TokenDefinition, keywords: &[Keyword]) -> TokenDefinition {
    TokenDefinition { keywords: keywords.to_vec(), ..t }
}

fn robot(t: TokenDefinition) -> TokenDefinition {
    TokenDefinition { card_types: vec![CardType::Artifact, CardType::Creature], ..t }
}

/// "roll a [sides]-sided die", with what each result does.
fn roll(sides: u8, results: Vec<(u8, u8, Effect)>) -> Effect {
    Effect::RollDie {
        sides,
        count: n(1),
        modifier: n(0),
        reroll_at_most: 0,
        ignore_lowest: 0,
        results,
        on_doubles: None,
    }
}

/// "Roll a six-sided die. [then]", by `Value::LastDieRoll`.
fn d6(then: Effect) -> Effect {
    roll(6, vec![(1, 6, then)])
}

/// "Whenever you roll a [least] or higher on a die, …"
fn on_high_roll(least: u8, effect: Effect) -> TriggeredAbility {
    filtered(
        on(EventKind::Performed(KeywordAct::DieResult), EventScope::YourControl, effect),
        Predicate::DieResultAtLeast(least),
    )
}

/// The Khans' "devotion to [clan]": pips of any of its colors.
fn devotion(colors: &[Color]) -> Value {
    Value::DevotionTo(colors.to_vec())
}

// ── Lands and rocks ──────────────────────────────────────────────────────────

/// Noxious Bayou — {T}: {B} or {G}, and a poison counter.
pub fn noxious_bayou() -> CardDefinition {
    let brew = |c| {
        tap_act(cost(&[]), seq(vec![mana_of(vec![c]), Effect::AddPoison { who: Selector::You, amount: n(1) }]))
    };
    CardDefinition { activated_abilities: vec![brew(Color::Black), brew(Color::Green)], ..land("Noxious Bayou") }
}

/// Enchanted Prairie — tapped enchantment land. {T}: {W} or {U}.
pub fn enchanted_prairie() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![enters_tapped()],
        activated_abilities: vec![tap_add(Color::White), tap_add(Color::Blue)],
        ..also(CardType::Enchantment, land("Enchanted Prairie"))
    }
}

/// Aggressive Crag — {T}: {R} or {W}. Your combat taps it.
pub fn aggressive_crag() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![begin_combat(Effect::Tap { what: Selector::This })],
        activated_abilities: vec![tap_add(Color::Red), tap_add(Color::White)],
        ..land("Aggressive Crag")
    }
}

/// Mana Screw — {1}. {1}: flip a coin, {C}{C} on a win.
pub fn mana_screw() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(1)]),
            Effect::FlipCoin {
                count: n(1),
                on_heads: Box::new(add(ManaPayload::Colorless(n(2)))),
                on_tails: Box::new(Effect::Noop),
            },
        )],
        ..artifact("Mana Screw", cost(&[generic(1)]))
    }
}

/// Jack-in-the-Mox — {0}. {T}: roll a d6. 1: sacrifice it and lose 5 life; 2 to 6: a mana, {W} through {G}.
pub fn jack_in_the_mox() -> CardDefinition {
    let mut faces = vec![(1, 1, seq(vec![Effect::SacrificeSource, lose(Selector::You, 5)]))];
    faces.extend(Color::ALL.into_iter().zip(2..).map(|(c, k)| (k, k, mana_of(vec![c]))));
    CardDefinition {
        activated_abilities: vec![tap_act(cost(&[]), roll(6, faces))],
        ..artifact("Jack-in-the-Mox", cost(&[generic(0)]))
    }
}

// ── Dice ─────────────────────────────────────────────────────────────────────

/// Growth Spurt — {1}{G} Instant. Roll a d6: target creature gets +X/+X.
pub fn growth_spurt() -> CardDefinition {
    instant(
        "Growth Spurt",
        cost(&[generic(1), g()]),
        d6(pump_by(tgt(R::Creature), Value::LastDieRoll, Value::LastDieRoll)),
    )
}

/// Box of Free-Range Goblins — {4}{R}{R} Sorcery. Roll a d6: that many 1/1 Goblins.
pub fn box_of_free_range_goblins() -> CardDefinition {
    sorcery(
        "Box of Free-Range Goblins",
        cost(&[generic(4), r(), r()]),
        d6(mint(Value::LastDieRoll, token("Goblin", 1, 1, vec![Color::Red], vec![C::Goblin]))),
    )
}

/// Chittering Doom — {3}{G}. You roll a 4 or higher: a 1/1 Squirrel.
pub fn chittering_doom() -> CardDefinition {
    let squirrel = token("Squirrel", 1, 1, vec![Color::Green], vec![C::Squirrel]);
    CardDefinition {
        triggered_abilities: vec![on_high_roll(4, mint(n(1), squirrel))],
        ..enchantment("Chittering Doom", cost(&[generic(3), g()]))
    }
}

/// Willing Test Subject — {2}{G} 2/2 reach. You roll a 4 or higher: a +1/+1 counter. {6}: roll a d6.
pub fn willing_test_subject() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        triggered_abilities: vec![on_high_roll(4, grow(Selector::This, 1))],
        activated_abilities: vec![act(cost(&[generic(6)]), roll(6, vec![]))],
        ..creature(
            "Willing Test Subject",
            cost(&[generic(2), g()]),
            vec![C::Spider, C::Monkey, C::Scientist],
            2,
            2,
        )
    }
}

/// Steel Squirrel — {2} 1/1. You roll a 5 or higher: +X/+X, the result. {6}: roll a d6.
pub fn steel_squirrel() -> CardDefinition {
    let swell = pump_by(Selector::This, Value::TriggerEventAmount, Value::TriggerEventAmount);
    CardDefinition {
        triggered_abilities: vec![on_high_roll(5, swell)],
        activated_abilities: vec![act(cost(&[generic(6)]), roll(6, vec![]))],
        ..also(CardType::Artifact, creature("Steel Squirrel", cost(&[generic(2)]), vec![C::Squirrel], 1, 1))
    }
}

/// Painiac — {2}{R} 0/3. Your upkeep: roll a d6 for +X/+0.
pub fn painiac() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(d6(pump_by(Selector::This, Value::LastDieRoll, n(0))))],
        ..creature("Painiac", cost(&[generic(2), r()]), vec![C::Brainiac], 0, 3)
    }
}

/// Inhumaniac — {1}{B} 1/1. Your upkeep, a d6: 1 sheds its +1/+1 counters, 3 or 4 adds one, 5 or 6 two.
pub fn inhumaniac() -> CardDefinition {
    let shed_all = Effect::RemoveCounter {
        what: Selector::This,
        kind: CounterType::PlusOnePlusOne,
        amount: super::cmdr_kit::counters_on(Selector::This, CounterType::PlusOnePlusOne),
    };
    CardDefinition {
        triggered_abilities: vec![upkeep(roll(
            6,
            vec![(1, 1, shed_all), (3, 4, grow(Selector::This, 1)), (5, 6, grow(Selector::This, 2))],
        ))],
        ..creature("Inhumaniac", cost(&[generic(1), b()]), vec![C::Brainiac], 1, 1)
    }
}

/// Chicken Egg — {1}{R} 0/1. Your upkeep, a d6: on a 6, trade it for a 4/4 red Giant Bird.
pub fn chicken_egg() -> CardDefinition {
    let hatch = seq(vec![
        Effect::SacrificeSource,
        mint(n(1), token("Giant Bird", 4, 4, vec![Color::Red], vec![C::Giant, C::Bird])),
    ]);
    CardDefinition {
        triggered_abilities: vec![upkeep(roll(6, vec![(6, 6, hatch)]))],
        ..creature("Chicken Egg", cost(&[generic(1), r()]), vec![C::Egg], 0, 1)
    }
}

/// Krazy Kow — {3}{R} 3/3. Your upkeep, a d6: on a 1, sacrifice it for 3 damage to each creature and each player.
pub fn krazy_kow() -> CardDefinition {
    let boom = seq(vec![
        Effect::SacrificeSource,
        dmg(each(R::Creature), n(3)),
        dmg(player(PlayerRef::EachPlayer), n(3)),
    ]);
    CardDefinition {
        triggered_abilities: vec![upkeep(roll(6, vec![(1, 1, boom)]))],
        ..creature("Krazy Kow", cost(&[generic(3), r()]), vec![C::Cow], 3, 3)
    }
}

/// Time Out — {4}{U} Instant. Roll a d6: target nonland permanent goes that deep in its owner's library.
pub fn time_out() -> CardDefinition {
    instant(
        "Time Out",
        cost(&[generic(4), u()]),
        d6(Effect::PutIntoLibraryBeneathTop {
            what: tgt(R::Permanent.and(R::Nonland)),
            count: Value::LastDieRoll,
        }),
    )
}

/// Poultrygeist — {2}{B} 1/1 flier. A creature dies: you may roll a d6; a 1 sacrifices it, the rest are +1/+1 counters.
pub fn poultrygeist() -> CardDefinition {
    let gamble = roll(6, vec![(1, 1, Effect::SacrificeSource), (2, 6, grow(Selector::This, 1))]);
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on(
            EventKind::CreatureDied,
            EventScope::AnyPlayer,
            may("Roll a six-sided die for Poultrygeist?", gamble),
        )],
        ..creature("Poultrygeist", cost(&[generic(2), b()]), vec![C::Bird, C::Spirit], 1, 1)
    }
}

/// Hammer Helper — {3}{R} Sorcery. Threaten target creature, untapped and hasty, with a d6 of extra power.
pub fn hammer_helper() -> CardDefinition {
    let it = || Selector::Target(0);
    sorcery(
        "Hammer Helper",
        cost(&[generic(3), r()]),
        seq(vec![
            Effect::GainControl { what: tgt(R::Creature), to: None, duration: Duration::EndOfTurn },
            super::cmdr_kit::untap(it()),
            d6(seq(vec![grant_eot(it(), Keyword::Haste), pump_by(it(), Value::LastDieRoll, n(0))])),
        ]),
    )
}

/// Lobe Lobber — {2}. Equipped creature taps to deal 1 damage to target player or planeswalker, and untaps on a 5 or 6.
/// Equip {2}.
pub fn lobe_lobber() -> CardDefinition {
    let lob = tap_act(
        cost(&[]),
        seq(vec![
            dmg(tgt(R::Player.or(R::Planeswalker)), n(1)),
            roll(6, vec![(5, 6, super::cmdr_kit::untap(Selector::This))]),
        ]),
    );
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        ..equipment(
            "Lobe Lobber",
            cost(&[generic(2)]),
            EquipBonus { activated_abilities: vec![lob], ..Default::default() },
        )
    }
}

/// As Luck Would Have It — {G}, hexproof. You roll a die: that many luck counters; at 100, you win.
pub fn as_luck_would_have_it() -> CardDefinition {
    let luck = seq(vec![
        Effect::AddCounter { what: Selector::This, kind: CounterType::Luck, amount: Value::TriggerEventAmount },
        when(
            Predicate::SourceHasCountersAtLeast { counter: CounterType::Luck, n: 100 },
            Effect::WinGame { who: PlayerRef::You },
        ),
    ]);
    CardDefinition {
        keywords: vec![Keyword::Hexproof],
        triggered_abilities: vec![on(
            EventKind::Performed(KeywordAct::DieResult),
            EventScope::YourControl,
            luck,
        )],
        ..enchantment("As Luck Would Have It", cost(&[g()]))
    }
}

/// Goblin Tutor — {R} Instant. Roll a d6 for what you may search up: another of these, an enchantment, an artifact, a
/// creature, or an instant or sorcery.
pub fn goblin_tutor() -> CardDefinition {
    instant(
        "Goblin Tutor",
        cost(&[r()]),
        roll(
            6,
            vec![
                (2, 2, tutor_to_hand(named("Goblin Tutor"))),
                (3, 3, tutor_to_hand(R::Enchantment)),
                (4, 4, tutor_to_hand(R::Artifact)),
                (5, 5, tutor_to_hand(R::Creature)),
                (6, 6, tutor_to_hand(instant_or_sorcery())),
            ],
        ),
    )
}

/// Sword of Dungeons & Dragons — {3}. +2/+2, protection from Rogues and Clerics. Connects: a 4/4 gold flying Dragon and a
/// d20; a 20 repeats it. Equip {2}.
pub fn sword_of_dungeons_and_dragons() -> CardDefinition {
    let gold = Color::ALL.to_vec();
    let dragon = with_keywords(token("Dragon", 4, 4, gold, vec![C::Dragon]), &[Keyword::Flying]);
    let quest = Effect::RepeatWhile {
        body: Box::new(seq(vec![mint(n(1), dragon), roll(20, vec![(1, 20, Effect::Noop)])])),
        again: Predicate::ValueAtLeast(Value::LastDieRoll, n(20)),
        max: 20,
    };
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        ..equipment(
            "Sword of Dungeons & Dragons",
            cost(&[generic(3)]),
            EquipBonus {
                power: 2,
                toughness: 2,
                keywords: vec![
                    Keyword::ProtectionFromCreatureType(C::Rogue),
                    Keyword::ProtectionFromCreatureType(C::Cleric),
                ],
                triggered_abilities: vec![on_combat_damage(quest)],
                triggers_on_equipment: true,
                ..Default::default()
            },
        )
    }
}

/// Elvish Impersonators — {3}{G}, its power and toughness each a d6 as it enters.
pub fn elvish_impersonators() -> CardDefinition {
    CardDefinition {
        as_enters_effect: Some(Effect::RollDiceSetBasePt { sides: 6 }),
        ..creature("Elvish Impersonators", cost(&[generic(3), g()]), vec![C::Elf], 0, 0)
    }
}

// ── Coins and chance ─────────────────────────────────────────────────────────

/// Flock of Rabid Sheep — {X}{G}{G} Sorcery. Flip X coins: a 2/2 Rabid Sheep for each win.
pub fn flock_of_rabid_sheep() -> CardDefinition {
    let sheep = token("Rabid Sheep", 2, 2, vec![Color::Green], vec![C::Sheep]);
    sorcery(
        "Flock of Rabid Sheep",
        cost(&[x(), g(), g()]),
        Effect::FlipCoin {
            count: Value::XFromCost,
            on_heads: Box::new(mint(n(1), sheep)),
            on_tails: Box::new(Effect::Noop),
        },
    )
}

/// Hapato's Might — {2}{B} Instant. Target creature gets +X/+0, X from 0 to 6 at random.
pub fn hapatos_might() -> CardDefinition {
    let mights = (0..=6).map(|k| pump(Selector::Target(0), k, 0)).collect();
    instant(
        "Hapato's Might",
        cost(&[generic(2), b()]),
        Effect::WithTargets { what: tgt(R::Creature), body: Box::new(Effect::ChooseModeAtRandom(mights)) },
    )
}

/// Toothy and Zndrsplt — {3}{U} 2/2. You win a coin flip: a +1/+1 counter. Your combat: flip until you lose. Leaves: a card
/// for each +1/+1 counter.
pub fn toothy_and_zndrsplt() -> CardDefinition {
    let counters = super::cmdr_kit::counters_on(Selector::This, CounterType::PlusOnePlusOne);
    CardDefinition {
        triggered_abilities: vec![
            on(EventKind::WonContest { clash: false }, EventScope::YourControl, grow(Selector::This, 1)),
            begin_combat(Effect::FlipUntilLoss { per_win: Box::new(Effect::Noop) }),
            on_self(EventKind::PermanentLeavesBattlefield, draw_by(counters)),
        ],
        ..legend(creature(
            "Toothy and Zndrsplt",
            cost(&[generic(3), u()]),
            vec![C::Homunculus, C::Illusion],
            2,
            2,
        ))
    }
}

/// Goblin Secret Agent — {2}{R} 2/2 first strike. Your upkeep: reveal a card from your hand at random.
pub fn goblin_secret_agent() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        triggered_abilities: vec![upkeep(Effect::RevealRandomFromHand { who: Selector::You })],
        ..creature("Goblin Secret Agent", cost(&[generic(2), r()]), vec![C::Goblin, C::Rogue], 2, 2)
    }
}

// ── Charms ───────────────────────────────────────────────────────────────────

/// Growth Charm — {1}{G}{G} Instant. Rampant Growth, Giant Growth, or Regrowth.
pub fn growth_charm() -> CardDefinition {
    instant(
        "Growth Charm",
        cost(&[generic(1), g(), g()]),
        Effect::ChooseMode(vec![
            tutor(R::IsBasicLand, onto_yours(true)),
            pump(tgt(R::Creature), 3, 3),
            to_hand(tgt(R::InYourGraveyard)),
        ]),
    )
}

/// HONK! — {G} Instant. Destroy target artifact or enchantment, a Food for its controller; or a +1/+1 counter and a Food for
/// you.
pub fn honk() -> CardDefinition {
    instant(
        "HONK!",
        cost(&[g()]),
        Effect::ChooseMode(vec![
            seq(vec![
                destroy(tgt(R::Artifact.or(R::Enchantment))),
                Effect::CreateToken {
                    who: PlayerRef::ControllerOf(arc(Selector::Target(0))),
                    count: n(1),
                    definition: arc(food_token()),
                },
            ]),
            seq(vec![grow(tgt(R::Creature), 1), mint(n(1), food_token())]),
        ]),
    )
}

/// Common Black Removal — {2}{B}{B} Instant. Destroy target creature, then a Food, a Treasure, a menace counter, or a mill for
/// its power.
pub fn common_black_removal() -> CardDefinition {
    let then = |rider| seq(vec![destroy(tgt(R::Creature)), rider]);
    let menace = choose_one_then(
        each(yours(R::Creature)),
        PlayerRef::You,
        Effect::AddKeywordCounter { what: chosen_one(), keyword: Keyword::Menace, amount: n(1) },
    );
    instant(
        "Common Black Removal",
        cost(&[generic(2), b(), b()]),
        Effect::ChooseMode(vec![
            then(mint(n(1), food_token())),
            then(mint(n(1), treasure_token())),
            then(menace),
            then(Effect::Mill {
                who: player(PlayerRef::ControllerOf(arc(Selector::Target(0)))),
                amount: Value::PowerOf(arc(Selector::Target(0))),
            }),
        ]),
    )
}

/// Evil Boros Charm — {B/R}{W/B} Instant. 2 damage and 2 life; unblocked attackers get +1/+0; or a 1/1 Spirit, lifelink and
/// haste.
pub fn evil_boros_charm() -> CardDefinition {
    let spirit = with_keywords(token("Spirit", 1, 1, vec![], vec![C::Spirit]), &[Keyword::Lifelink, Keyword::Haste]);
    instant(
        "Evil Boros Charm",
        cost(&[hybrid(Color::Black, Color::Red), hybrid(Color::White, Color::Black)]),
        Effect::ChooseMode(vec![
            seq(vec![dmg(target_any(), n(2)), gain(2)]),
            pump(each(R::Creature.and(R::IsAttacking).and(R::IsUnblocked)), 1, 0),
            mint(n(1), spirit),
        ]),
    )
}

/// Innistrad Charm — {1}{B} Sorcery. Cemetery Recruitment, Duress, or Human Frailty.
pub fn innistrad_charm() -> CardDefinition {
    let recruit = seq(vec![
        to_hand(tgt(R::Creature.and(R::InYourGraveyard))),
        when(Predicate::EntityMatches { what: Selector::Target(0), filter: kind(C::Zombie) }, draw(1)),
    ]);
    sorcery(
        "Innistrad Charm",
        cost(&[generic(1), b()]),
        Effect::ChooseMode(vec![
            recruit,
            Effect::DiscardChosen { from: tgt(R::OpponentPlayer), count: n(1), filter: R::Nonland.and(R::Noncreature) },
            destroy(tgt(R::Creature.and(kind(C::Human)))),
        ]),
    )
}

// ── Spells ───────────────────────────────────────────────────────────────────

/// Delve too Deep — {X}{B} Sorcery, delve. Target creature gets -X/-X; at X = 7, a 7/7 black and red Demon.
pub fn delve_too_deep() -> CardDefinition {
    let less = || Value::Negate(arc(Value::XFromCost));
    let demon = token("Demon", 7, 7, vec![Color::Black, Color::Red], vec![C::Demon]);
    CardDefinition {
        keywords: vec![Keyword::Delve],
        ..sorcery(
            "Delve too Deep",
            cost(&[x(), b()]),
            seq(vec![
                pump_by(tgt(R::Creature), less(), less()),
                when(Predicate::ValueAtLeast(Value::XFromCost, n(7)), mint(n(1), demon)),
            ]),
        )
    }
}

/// Windmill Slam — {7} Sorcery, miracle {0}. A 4/4 defending Windmill, which deals its power to any target.
pub fn windmill_slam() -> CardDefinition {
    let windmill = robot(with_keywords(token("Windmill", 4, 4, vec![], vec![]), &[Keyword::Defender]));
    CardDefinition {
        miracle: Some(cost(&[generic(0)])),
        ..sorcery(
            "Windmill Slam",
            cost(&[generic(7)]),
            seq(vec![
                mint(n(1), windmill),
                Effect::ReflexiveTrigger {
                    body: Box::new(Effect::DealDamageEqualToPower {
                        source: Selector::LastCreatedToken,
                        target: target_any(),
                    }),
                },
            ]),
        )
    }
}

/// Diabolical Salvation — {2}{R}{R}{R}{R} Instant, split second. Four hasty 4/4 Devils that leave Treasures, gone at the next
/// end step.
pub fn diabolical_salvation() -> CardDefinition {
    let devil = TokenDefinition {
        triggered_abilities: vec![on_dies(mint(n(1), treasure_token()))],
        ..with_keywords(token("Devil", 4, 4, vec![Color::Red], vec![C::Devil]), &[Keyword::Haste])
    };
    CardDefinition {
        keywords: vec![Keyword::SplitSecond],
        ..instant(
            "Diabolical Salvation",
            cost(&[generic(2), r(), r(), r(), r()]),
            seq(vec![mint(n(4), devil), Effect::SacrificeLastCreatedTokensAtNextEndStep]),
        )
    }
}

/// Once More with Feeling — {W}{W}{W}{W} Sorcery. Exile the board and every graveyard; hands reshuffle for seven cards, life
/// totals become 10, and it exiles itself.
pub fn once_more_with_feeling() -> CardDefinition {
    let every = || player(PlayerRef::EachPlayer);
    CardDefinition {
        exile_on_resolve: true,
        ..sorcery(
            "Once More with Feeling",
            cost(&[w(), w(), w(), w()]),
            seq(vec![
                Effect::Exile { what: each(R::Permanent) },
                Effect::ExileAllGraveyards { filter: None, opponents_only: false },
                Effect::EachPlayerDoes {
                    who: PlayerRef::EachPlayer,
                    body: Box::new(Effect::Move {
                        what: super::alchemy_kit::in_hand(R::Any),
                        to: super::alchemy_kit::into_library(crate::effect::LibraryPosition::Shuffled),
                    }),
                },
                Effect::Draw { who: every(), amount: n(7) },
                Effect::SetLifeTotal { who: every(), amount: n(10) },
            ]),
        )
    }
}

/// Incoming! — {4}{G}{G}{G}{G} Sorcery. Each player puts any number of artifacts, creatures, enchantments and lands from their
/// library onto the battlefield.
pub fn incoming() -> CardDefinition {
    sorcery(
        "Incoming!",
        cost(&[generic(4), g(), g(), g(), g()]),
        Effect::EachPlayerDoes {
            who: PlayerRef::EachPlayer,
            body: Box::new(Effect::SearchAnyNumber {
                who: PlayerRef::You,
                filter: R::Artifact.or(R::Creature).or(R::Enchantment).or(R::Land),
                to: onto_yours(false),
            }),
        },
    )
}

/// Organ Harvest — {B} Sorcery. Your team may sacrifice any number of creatures: you add {B}{B} for each.
pub fn organ_harvest() -> CardDefinition {
    sorcery(
        "Organ Harvest",
        cost(&[b()]),
        Effect::Seq(
            [PlayerRef::You, PlayerRef::EachTeammate]
                .map(|who| Effect::SacrificeAnyNumber {
                    who,
                    filter: R::Creature,
                    per_each: Box::new(mana_of(vec![Color::Black; 2])),
                })
                .into(),
        ),
    )
}

/// Throw Shade — {1}{B} Sorcery. A hasty 1/1 Shade that pumps for {B}; your next end step sacrifices it, for its power to a
/// creature an opponent controls.
pub fn throw_shade() -> CardDefinition {
    let shade = TokenDefinition {
        activated_abilities: vec![act(cost(&[b()]), pump(Selector::This, 1, 1))],
        ..with_keywords(token("Shade", 1, 1, vec![Color::Black, Color::Red], vec![C::Shade]), &[Keyword::Haste])
    };
    let throw = Effect::SacrificePermanent { what: Selector::Target(0) };
    let hit = Effect::If {
        cond: crate::effect::Predicate::PlayerSacrificedThisResolution(crate::effect::PlayerRef::You),
        then: Box::new(Effect::ReflexiveTrigger {
            body: Box::new(Effect::DealDamageFrom {
                source: Selector::SacrificedCard,
                to: tgt(theirs(R::Creature)),
                amount: Value::SacrificedPower,
            }),
        }),
        else_: Box::new(Effect::Noop),
    };
    sorcery(
        "Throw Shade",
        cost(&[generic(1), b()]),
        seq(vec![
            mint(n(1), shade),
            Effect::DelayUntilWithCapture {
                kind: crate::effect::DelayedTriggerKind::YourNextEndStep,
                capture: Selector::LastCreatedToken,
                body: Box::new(seq(vec![throw, hit])),
            },
        ]),
    )
}

// ── Enchantments and Equipment ───────────────────────────────────────────────

/// Fowl Play — {2}{U} Aura. Enchanted creature loses all abilities and is a 1/1 Bird.
pub fn fowl_play() -> CardDefinition {
    aura(
        "Fowl Play",
        cost(&[generic(2), u()]),
        R::Creature,
        EquipBonus {
            set_base_pt: Some((1, 1)),
            set_creature_types: Some(vec![C::Bird]),
            remove_abilities: true,
            ..Default::default()
        },
    )
}

/// CGI Fight Sequence — {R}. Your upkeep: sacrifice it unless you sacrifice a Treasure token. You attack: an attacker of yours
/// fights a creature defending player controls.
pub fn cgi_fight_sequence() -> CardDefinition {
    let toll = Effect::SacrificeSourceUnlessSacrifice {
        filter: R::IsToken.and(R::HasArtifactSubtype(ArtifactSubtype::Treasure)),
        count: 1,
    };
    let fight = Effect::Fight {
        attacker: tgt(yours(R::Creature.and(R::IsAttacking))),
        defender: Selector::TargetFiltered { slot: 1, filter: R::Creature.and(R::ControlledByDefendingPlayer) },
    };
    CardDefinition {
        triggered_abilities: vec![upkeep(toll), on(EventKind::YouAttack, EventScope::YourControl, fight)],
        ..enchantment("CGI Fight Sequence", cost(&[r()]))
    }
}

/// One Does Not — {1}{U} Aura. Enchanted creature doesn't untap, and has nonbasic landwalk.
pub fn one_does_not() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Enchanted creature doesn't untap during its controller's untap step.",
            StaticEffect::PreventUntap { applies_to: Selector::AttachedTo(arc(Selector::This)) },
        )],
        ..aura(
            "One Does Not",
            cost(&[generic(1), u()]),
            R::Creature,
            EquipBonus {
                keywords: vec![Keyword::LandwalkFiltered(arc(R::IsNonbasicLand))],
                ..Default::default()
            },
        )
    }
}

/// Primetime Suspect — {1}{G} Aura. Enchanted creature attacks: you may fetch a tapped land, two if it's suspected.
pub fn primetime_suspect() -> CardDefinition {
    let lands = Value::IfPred {
        pred: Box::new(Predicate::EntityMatches { what: Selector::AttachedTo(arc(Selector::This)), filter: R::IsSuspected }),
        then: arc(n(2)),
        else_: arc(n(1)),
    };
    aura(
        "Primetime Suspect",
        cost(&[generic(1), g()]),
        R::Creature,
        EquipBonus {
            triggered_abilities: vec![on_attack(may(
                "Search for land cards?",
                Effect::SearchUpToN { who: PlayerRef::You, filter: R::Land, to: onto_yours(true), count: lands },
            ))],
            triggers_on_equipment: true,
            ..Default::default()
        },
    )
}

/// The Cheese Stands Alone — {4}{W}{W}. When it's your only permanent and your hand is empty, you win.
pub fn the_cheese_stands_alone() -> CardDefinition {
    let alone = Predicate::All(vec![
        not(Predicate::SelectorExists(each(yours(R::Permanent).and(R::OtherThanSource)))),
        Predicate::ValueAtMost(Value::HandSizeOf(PlayerRef::You), n(0)),
    ]);
    CardDefinition {
        state_trigger: Some(StateTriggeredAbility {
            condition: alone,
            effect: Effect::WinGame { who: PlayerRef::You },
        }),
        ..enchantment("The Cheese Stands Alone", cost(&[generic(4), w(), w()]))
    }
}

/// Simic Slaw — {2} Food Clue. Creatures die: a charge counter. {2}, sacrifice it: X cards and X life for its counters.
pub fn simic_slaw() -> CardDefinition {
    let served = || super::cmdr_kit::counters_on(Selector::This, CounterType::Charge);
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Food, ArtifactSubtype::Clue],
            ..Default::default()
        },
        triggered_abilities: vec![once_per_batch(on(
            EventKind::CreatureDied,
            EventScope::AnyPlayer,
            put(Selector::This, CounterType::Charge, 1),
        ))],
        activated_abilities: vec![sac_act(cost(&[generic(2)]), seq(vec![draw_by(served()), gain_by(served())]))],
        ..artifact("Simic Slaw", cost(&[generic(2)]))
    }
}

/// Bob the Claymore — {3} legendary. Equipped creature is blocked: its blockers get -5/-5. It connects: you may search for a
/// Praetor. Equip {3}.
pub fn bob_the_claymore() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        keywords: vec![Keyword::Equip(cost(&[generic(3)]))],
        ..equipment(
            "Bob the Claymore",
            cost(&[generic(3)]),
            EquipBonus {
                triggered_abilities: vec![
                    on_self(
                        EventKind::BecomesBlocked,
                        pump(Selector::CreaturesBlockingTriggerSource, -5, -5),
                    ),
                    on_combat_damage(may("Search for a Praetor?", tutor_to_hand(kind(C::Praetor)))),
                ],
                triggers_on_equipment: true,
                ..Default::default()
            },
        )
    }
}

/// Kibo's Bananamobile — {5} 6/6 legendary Vehicle, crew 1. Enters: three Bananas. You sacrifice a Banana: you may have it deal
/// 2 damage to target attacking creature.
pub fn kibos_bananamobile() -> CardDefinition {
    let splat = may(
        "Have the Banana deal 2 damage?",
        Effect::DealDamageFrom {
            source: Selector::TriggerSource,
            to: tgt(R::Creature.and(R::IsAttacking)),
            amount: n(2),
        },
    );
    CardDefinition {
        power: 6,
        toughness: 6,
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        keywords: vec![Keyword::Crew(1)],
        triggered_abilities: vec![
            etb(mint(n(3), banana())),
            filtered(on(EventKind::PermanentSacrificed, EventScope::YourControl, splat), subject(named("Banana"))),
        ],
        ..legend(artifact("Kibo's Bananamobile", cost(&[generic(5)])))
    }
}

// ── Creatures ────────────────────────────────────────────────────────────────

/// Target Minotaur — {1}{R} 2/1 prowess.
pub fn target_minotaur() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Prowess],
        triggered_abilities: vec![prowess()],
        ..creature("Target Minotaur", cost(&[generic(1), r()]), vec![C::Minotaur, C::Warrior], 2, 1)
    }
}

/// Literal Delver of Secrets — {5}{U} 3/2 flier with delve.
pub fn literal_delver_of_secrets() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Delve, Keyword::Flying],
        ..creature("Literal Delver of Secrets", cost(&[generic(5), u()]), vec![C::Human, C::Insect], 3, 2)
    }
}

/// Old Fogey — {G}{G} 7/7: phasing, cumulative upkeep {1}, echo {G}{G}, fading 3, bands with other Dinosaurs, protection from
/// Homarids, snow-covered plainswalk, flanking, rampage 2.
pub fn old_fogey() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Phasing,
            Keyword::CumulativeUpkeep(crate::card::CumulativeUpkeepCost::Mana(cost(&[generic(1)]))),
            Keyword::Echo(cost(&[g(), g()])),
            Keyword::Fading(3),
            Keyword::BandsWithOther(arc(kind(C::Dinosaur))),
            Keyword::ProtectionFromCreatureType(C::Homarid),
            Keyword::LandwalkFiltered(arc(R::HasLandType(LandType::Plains).and(R::IsSnow))),
            Keyword::Flanking,
            Keyword::Rampage(2),
        ],
        ..creature("Old Fogey", cost(&[g(), g()]), vec![C::Dinosaur], 7, 7)
    }
}

/// Fruitcake Elemental — {1}{G}{G} 7/7 indestructible. Your end step: 7 damage to you. {3}: target player gains control of it.
pub fn fruitcake_elemental() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Indestructible],
        triggered_abilities: vec![end_step(dmg(Selector::You, n(7)))],
        activated_abilities: vec![act(
            cost(&[generic(3)]),
            target_player(
                R::Player,
                Effect::GainControl {
                    what: Selector::This,
                    to: Some(PlayerRef::Target(0)),
                    duration: Duration::Permanent,
                },
            ),
        )],
        ..creature("Fruitcake Elemental", cost(&[generic(1), g(), g()]), vec![C::Elemental], 7, 7)
    }
}

/// Robot Chicken — {4} 2/2. You cast a spell: a 0/1 Egg. An Egg of yours dies: destroy target artifact or creature.
pub fn robot_chicken() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            you_cast(R::Any, mint(n(1), robot(token("Egg", 0, 1, vec![], vec![C::Egg])))),
            filtered(
                on(EventKind::PermanentDied, EventScope::YourControl, destroy(tgt(R::Artifact.or(R::Creature)))),
                subject(kind(C::Egg)),
            ),
        ],
        ..also(CardType::Artifact, creature("Robot Chicken", cost(&[generic(4)]), vec![C::Chicken, C::Construct], 2, 2))
    }
}

/// Nim Mongoose — {B} 2/1 shroud, enters tapped. Threshold: +1/+0 for each artifact you control.
pub fn nim_mongoose() -> CardDefinition {
    let bite = Value::IfPred {
        pred: Box::new(Predicate::ThresholdActive { who: PlayerRef::You }),
        then: arc(how_many(yours(R::Artifact))),
        else_: arc(n(0)),
    };
    CardDefinition {
        keywords: vec![Keyword::Shroud],
        static_abilities: vec![
            enters_tapped(),
            stat(
                "Threshold — it gets +1/+0 for each artifact you control as long as seven or more cards are in your graveyard.",
                StaticEffect::PumpSelfByValue { amount: bite, per_power: 1, per_toughness: 0 },
            ),
        ],
        ..creature("Nim Mongoose", cost(&[b()]), vec![C::Zombie, C::Mongoose], 2, 1)
    }
}

/// Control Win Condition — {4}{U}{U} uncounterable, shroud, as large as the number of turns you've taken.
pub fn control_win_condition() -> CardDefinition {
    let turns = || Value::TurnsBegunBy(PlayerRef::You);
    CardDefinition {
        keywords: vec![Keyword::CantBeCountered, Keyword::Shroud],
        static_abilities: vec![stat(
            "Its power and toughness are each equal to the number of turns you've taken this game.",
            StaticEffect::SelfBasePtFromValue { power: turns(), toughness: turns() },
        )],
        ..creature("Control Win Condition", cost(&[generic(4), u(), u()]), vec![C::Whale], 0, 0)
    }
}

/// Devoted Abzan — {B} 1/1. {5}, {T}: draw a card and lose 1 life, less your devotion to white, black and green.
pub fn devoted_abzan() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            cost_reduction_value: Some(devotion(&[Color::White, Color::Black, Color::Green])),
            ..tap_act(cost(&[generic(5)]), seq(vec![draw(1), lose(Selector::You, 1)]))
        }],
        ..creature("Devoted Abzan", cost(&[b()]), vec![C::Dog, C::Cleric], 1, 1)
    }
}

/// Devoted Mardu — {4}{W} 5/3 vigilance, mobilize your devotion to red, white and black.
pub fn devoted_mardu() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![mobilize_value(devotion(&[Color::Red, Color::White, Color::Black]))],
        ..creature("Devoted Mardu", cost(&[generic(4), w()]), vec![C::Human, C::Warrior], 5, 3)
    }
}

/// Devoted Temur — {2}{R} 2/2 haste. Enters: target creature gets +X/+X, your devotion to green, blue and red.
pub fn devoted_temur() -> CardDefinition {
    let clan = || devotion(&[Color::Green, Color::Blue, Color::Red]);
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![etb(pump_by(tgt(R::Creature), clan(), clan()))],
        ..creature("Devoted Temur", cost(&[generic(2), r()]), vec![C::Orc, C::Ranger], 2, 2)
    }
}

/// The Bringer of the Red Beard — {1}{R} 1/1. Enters: a Red Beard Equipment that dyes its bearer red. Your red creatures get
/// +1/+0, your equipped ones another.
pub fn the_bringer_of_the_red_beard() -> CardDefinition {
    let beard = TokenDefinition {
        name: "Red Beard".into(),
        colors: vec![Color::Red],
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Equipment], ..Default::default() },
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        equipped_bonus: Some(EquipBonus { set_colors: Some(vec![Color::Red]), ..Default::default() }),
        ..Default::default()
    };
    let bold = |filter| StaticEffect::PumpPT { applies_to: each(yours(filter)), power: 1, toughness: 0 };
    CardDefinition {
        triggered_abilities: vec![etb(mint(n(1), beard))],
        static_abilities: vec![
            stat("Red creatures you control get +1/+0.", bold(R::Creature.and(R::HasColor(Color::Red)))),
            stat("Equipped creatures you control get +1/+0.", bold(R::Creature.and(R::IsEquipped))),
        ],
        ..legend(creature(
            "The Bringer of the Red Beard",
            cost(&[generic(1), r()]),
            vec![C::Human, C::Warrior],
            1,
            1,
        ))
    }
}

/// Efteekay, Flame of the Kav — {4}{R}{G} 4/2. Eminence: your other Kavu spells cost {1} less. It or another Kavu of yours
/// enters: it deals its power to target creature.
pub fn efteekay_flame_of_the_kav() -> CardDefinition {
    CardDefinition {
        statics_in_command_zone: true,
        static_abilities: vec![stat(
            "Eminence — other Kavu spells you cast cost {1} less to cast.",
            StaticEffect::CostReduction { filter: kind(C::Kavu).and(R::OtherThanSource), amount: 1 },
        )],
        triggered_abilities: vec![enters_yours(
            R::IsSource.or(kind(C::Kavu)),
            Effect::DealDamageEqualToPower { source: Selector::TriggerSource, target: tgt(R::Creature) },
        )],
        ..legend(creature(
            "Efteekay, Flame of the Kav",
            cost(&[generic(4), r(), g()]),
            vec![C::Kavu, C::Soldier],
            4,
            2,
        ))
    }
}

/// The Bird Champion — {2}{G}{G}{U}{U} 9/9 defender, flying. Your upkeep: a 1/1 Bird for each Bird you control. With twelve
/// Birds, you can't lose and your opponents can't win.
pub fn the_bird_champion() -> CardDefinition {
    let birds = || yours(kind(C::Bird));
    let chick = with_keywords(
        token("Bird", 1, 1, vec![Color::Green, Color::Blue], vec![C::Bird]),
        &[Keyword::Flying],
    );
    CardDefinition {
        keywords: vec![Keyword::Defender, Keyword::Flying],
        triggered_abilities: vec![upkeep(mint(how_many(birds()), chick))],
        static_abilities: vec![stat(
            "With twelve or more Birds, you can't lose the game and your opponents can't win the game.",
            StaticEffect::WhileCondition {
                condition: super::cmdr_kit::control_n(kind(C::Bird), 12),
                inner: Box::new(StaticEffect::ControllerCantLoseGame),
            },
        )],
        ..legend(creature(
            "The Bird Champion",
            cost(&[generic(2), g(), g(), u(), u()]),
            vec![C::Bird, C::Wizard],
            9,
            9,
        ))
    }
}

/// The Cookout Creator — {W}{B}{G} 3/3. Enters: a Food. Your upkeep: a 1/1 Human for each Food. Tap four untapped Humans you
/// control: a card and a Treasure.
pub fn the_cookout_creator() -> CardDefinition {
    let foods = yours(R::HasArtifactSubtype(ArtifactSubtype::Food));
    CardDefinition {
        triggered_abilities: vec![
            etb(mint(n(1), food_token())),
            upkeep(mint(how_many(foods), token("Human", 1, 1, vec![], vec![C::Human]))),
        ],
        activated_abilities: vec![ActivatedAbility {
            tap_n_filter: Some((kind(C::Human), 4)),
            ..act(cost(&[]), seq(vec![draw(1), mint(n(1), treasure_token())]))
        }],
        ..legend(creature("The Cookout Creator", cost(&[w(), b(), g()]), vec![C::Human, C::Gamer], 3, 3))
    }
}

/// Tragda, the Burner — {4}{R}{R}{R} 6/6 flier. A land card goes to a graveyard: two +1/+1 counters. Attacks: destroy target
/// land, or 4 damage to target creature.
pub fn tragda_the_burner() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            on(EventKind::LandPutIntoGraveyard, EventScope::AnyPlayer, grow(Selector::This, 2)),
            on_attack(Effect::ChooseMode(vec![destroy(tgt(R::Land)), dmg(tgt(R::Creature), n(4))])),
        ],
        ..legend(creature(
            "Tragda, the Burner",
            cost(&[generic(4), r(), r(), r()]),
            vec![C::Dragon, C::Human],
            6,
            6,
        ))
    }
}

/// Riku and Riku — {2}{R/G}{U} 2/2 double strike. Once each: {U}{R}: copy target instant or sorcery spell you control; {G}{U}:
/// copy target creature spell you control.
pub fn riku_and_riku() -> CardDefinition {
    let mirror = |mana, filter: R| ActivatedAbility {
        activate_once: true,
        ..act(
            mana,
            Effect::CopySpell { what: tgt(R::IsSpellOnStack.and(filter).and(R::ControlledByYou)), count: n(1) },
        )
    };
    CardDefinition {
        keywords: vec![Keyword::DoubleStrike],
        activated_abilities: vec![
            mirror(cost(&[u(), r()]), instant_or_sorcery()),
            mirror(cost(&[g(), u()]), R::Creature),
        ],
        ..legend(creature(
            "Riku and Riku",
            cost(&[generic(2), hybrid(Color::Red, Color::Green), u()]),
            vec![C::Human, C::Wizard],
            2,
            2,
        ))
    }
}

/// Sawtooth Avenger — {5} 0/0 with two +1/+1 counters for each color of mana spent. Remove three: deathtouch, lifelink or
/// menace this turn.
pub fn sawtooth_avenger() -> CardDefinition {
    let gains = |k| grant_eot(Selector::This, k);
    CardDefinition {
        enters_with_counters: Some((
            CounterType::PlusOnePlusOne,
            Value::Times(arc(n(2)), arc(Value::ConvergedValue)),
        )),
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::PlusOnePlusOne, 3)),
            ..act(
                cost(&[]),
                choose_among(vec![
                    ("Lifelink", gains(Keyword::Lifelink)),
                    ("Deathtouch", gains(Keyword::Deathtouch)),
                    ("Menace", gains(Keyword::Menace)),
                ]),
            )
        }],
        ..also(CardType::Artifact, creature("Sawtooth Avenger", cost(&[generic(5)]), vec![C::Golem, C::Construct], 0, 0))
    }
}

/// The Crafter — {3}{R} 3/4, affinity for artifacts. Enters: two Scraps. {T}, sacrifice an artifact: a Bling Equipment, +1/+0
/// and equip {1}.
pub fn the_crafter() -> CardDefinition {
    let scrap = TokenDefinition { name: "Scrap".into(), card_types: vec![CardType::Artifact], ..Default::default() };
    let bling = TokenDefinition {
        name: "Bling".into(),
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Equipment], ..Default::default() },
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        equipped_bonus: Some(EquipBonus { power: 1, ..Default::default() }),
        ..Default::default()
    };
    CardDefinition {
        affinity_filter: Some(yours(R::Artifact)),
        triggered_abilities: vec![etb(mint(n(2), scrap))],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Artifact, 1)),
            sac_other_may_be_source: true,
            ..tap_act(cost(&[]), mint(n(1), bling))
        }],
        ..legend(also(CardType::Artifact, creature("The Crafter", cost(&[generic(3), r()]), vec![C::Human], 3, 4)))
    }
}

/// Emrakul and Chatterfang — {8}{G}{G}{G} 15/15 devoid, flying, trample, forestwalk, protection from non-Squirrels. Cast: 15
/// Eldrazi Squirrel Scions.
pub fn emrakul_and_chatterfang() -> CardDefinition {
    let scion = TokenDefinition {
        activated_abilities: vec![sac_act(
            cost(&[]),
            add(ManaPayload::OfColors(vec![Color::Green, Color::Black], n(1))),
        )],
        ..token("Eldrazi Squirrel Scion", 1, 1, vec![Color::Green], vec![C::Eldrazi, C::Squirrel, C::Scion])
    };
    CardDefinition {
        keywords: vec![
            Keyword::Devoid,
            Keyword::Flying,
            Keyword::Trample,
            Keyword::Landwalk(LandType::Forest),
            Keyword::ProtectionFromMatching(arc(kind(C::Squirrel).negate())),
        ],
        triggered_abilities: vec![crate::effect::shortcut::on_cast(mint(n(15), scion))],
        ..legend(creature(
            "Emrakul and Chatterfang",
            cost(&[generic(8), g(), g(), g()]),
            vec![C::Eldrazi, C::Squirrel],
            15,
            15,
        ))
    }
}

/// "Rulebreaker — If this is your commander, you may include [cards] of any color in your deck."
fn rulebreaker(cards: RulebreakerCards) -> crate::card::StaticAbility {
    stat(
        "Rulebreaker — as your commander, it lets such cards of any color into your deck.",
        StaticEffect::RulebreakerAnyColorIdentity { cards },
    )
}

/// Daxiver, Izzet Electromancer — {1}{U}{R} 2/4, rulebreaker: instants and sorceries. {T}: one mana of any color for them.
pub fn daxiver_izzet_electromancer() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![rulebreaker(RulebreakerCards::InstantsAndSorceries)],
        activated_abilities: vec![tap_act(
            cost(&[]),
            add(ManaPayload::Restricted(
                Box::new(ManaPayload::AnyOneColor(n(1))),
                SpendRestriction::InstantSorceryOnly,
            )),
        )],
        ..legend(creature(
            "Daxiver, Izzet Electromancer",
            cost(&[generic(1), u(), r()]),
            vec![C::Goblin, C::Wizard],
            2,
            4,
        ))
    }
}

/// Hadran, Naya Sunseeder — {1}{R}{G} 2/2, rulebreaker: creatures of power 4 or more. {T}: one mana of any color. One of yours
/// enters: draw a card.
pub fn hadran_naya_sunseeder() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![rulebreaker(RulebreakerCards::CreaturesWithPowerAtLeast(4))],
        activated_abilities: vec![crate::sets::tap_add_any_color()],
        triggered_abilities: vec![enters_yours(R::Creature.and(R::PowerAtLeast(4)), draw(1))],
        ..legend(creature(
            "Hadran, Naya Sunseeder",
            cost(&[generic(1), r(), g()]),
            vec![C::Cat, C::Warrior],
            2,
            2,
        ))
    }
}

/// Arvad of the Weatherlight — {2}{W}{B} 3/4, rulebreaker: legendary permanents. Connects: you may put a legendary permanent
/// card from your hand onto the battlefield.
pub fn arvad_of_the_weatherlight() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![rulebreaker(RulebreakerCards::LegendaryPermanents)],
        triggered_abilities: vec![on_combat_damage(Effect::PutFromHandOntoBattlefield {
            who: PlayerRef::You,
            filter: R::PermanentCard.and(R::HasSupertype(Supertype::Legendary)),
            count: n(1),
            tapped: false,
            haste: false,
            sacrifice_eot: false,
            return_eot: false,
            then: None,
        })],
        ..legend(creature(
            "Arvad of the Weatherlight",
            cost(&[generic(2), w(), b()]),
            vec![C::Human, C::Knight],
            3,
            4,
        ))
    }
}

/// Slivdrazi Monstrosity — {C}{W}{U}{B}{R}{G} 8/8. Your Eldrazi are Slivers; your Slivers are colorless with annihilator 1.
/// {3}: a 1/1 Eldrazi Sliver that sacrifices for {C}.
pub fn slivdrazi_monstrosity() -> CardDefinition {
    let slivers = || each(yours(kind(C::Sliver)));
    let brood = TokenDefinition {
        activated_abilities: vec![sac_act(cost(&[]), add(ManaPayload::Colorless(n(1))))],
        ..token("Eldrazi Sliver", 1, 1, vec![], vec![C::Eldrazi, C::Sliver])
    };
    CardDefinition {
        static_abilities: vec![
            stat(
                "Eldrazi you control are Slivers in addition to their other types.",
                StaticEffect::AddCreatureTypeToMatching {
                    applies_to: each(yours(kind(C::Eldrazi))),
                    creature_type: C::Sliver,
                },
            ),
            stat("Slivers you control have devoid.", StaticEffect::GrantColorless { applies_to: slivers() }),
            stat(
                "Slivers you control have annihilator 1.",
                StaticEffect::GrantKeyword { applies_to: slivers(), keyword: Keyword::Annihilator(1) },
            ),
        ],
        activated_abilities: vec![act(cost(&[generic(3)]), mint(n(1), brood))],
        ..legend(creature(
            "Slivdrazi Monstrosity",
            cost(&[colorless(1), w(), u(), b(), r(), g()]),
            vec![C::Sliver, C::Eldrazi],
            8,
            8,
        ))
    }
}

/// The Powerful Dragon — {3}{R}{R} 3/5 flier, mentor. +1/+1 counters go on a creature of yours: exile your top card, playable
/// this turn.
pub fn the_powerful_dragon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            mentor(),
            filtered(
                on(
                    EventKind::CounterAdded(CounterType::PlusOnePlusOne),
                    EventScope::YourControl,
                    impulse(false),
                ),
                subject(R::Creature),
            ),
        ],
        ..legend(creature("The Powerful Dragon", cost(&[generic(3), r(), r()]), vec![C::Dragon], 3, 5))
    }
}

/// "Exile the top card of your library. You may play it this turn[, free]."
fn impulse(free: bool) -> Effect {
    Effect::ExileTopAndGrantMayPlay {
        who: PlayerRef::You,
        count: n(1),
        duration: MayPlayDuration::EndOfThisTurn,
        pay_any_color: false,
        max_mana_value: None,
        pay_own_cost: !free,
        uncast_penalty: None,
    }
}

/// The Great Juggernaut — {3}{R} 5/3. Your upkeep: sacrifice it unless you discard a card. Attacks: shuffle, exile your top
/// card, and play it free this turn.
pub fn the_great_juggernaut() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            upkeep(Effect::SacrificeSourceUnlessCost { cost: WardCost::Discard(1) }),
            on_attack(seq(vec![Effect::ShuffleLibrary { who: PlayerRef::You }, impulse(true)])),
        ],
        ..legend(also(
            CardType::Artifact,
            creature("The Great Juggernaut", cost(&[generic(3), r()]), vec![C::Juggernaut], 5, 3),
        ))
    }
}

/// Kevin, Questing Dragon — {4}{R}{R}{R}{R} 8/8: uncounterable, devour 2, flying, mountainwalk, rampage 2, bushido 2, trample
/// over planeswalkers. No prevention, no life gain. Connects: take and untap a land of that player's.
pub fn kevin_questing_dragon() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::CantBeCountered,
            Keyword::Flying,
            Keyword::Landwalk(LandType::Mountain),
            Keyword::Rampage(2),
            Keyword::Bushido(2),
            Keyword::Trample,
            Keyword::TrampleOverPlaneswalkers,
        ],
        as_enters_effect: Some(devour(2)),
        static_abilities: vec![
            stat("Damage can't be prevented.", StaticEffect::DamageCantBePrevented),
            stat(
                "Players can't gain life.",
                StaticEffect::PlayerCannotGainLife { target: PlayerStaticTarget::EachPlayer },
            ),
        ],
        triggered_abilities: vec![on_combat_damage(seq(vec![
            Effect::GainControl {
                what: tgt(R::Land.and(R::ControlledByTriggerPlayer)),
                to: None,
                duration: Duration::Permanent,
            },
            super::cmdr_kit::untap(Selector::Target(0)),
        ]))],
        ..legend(creature(
            "Kevin, Questing Dragon",
            cost(&[generic(4), r(), r(), r(), r()]),
            vec![C::Dragon],
            8,
            8,
        ))
    }
}

/// Euroakus — {4}{G}{G} 6/6. Enters: a 1/1 blue Human Wizard for each differently named land you control. {4}{G}{U}: a card
/// for each Wizard, which each get +1/+1 for each card in your hand.
pub fn euroakus() -> CardDefinition {
    let wizards = || yours(kind(C::Wizard));
    let hand = || Value::HandSizeOf(PlayerRef::You);
    CardDefinition {
        triggered_abilities: vec![etb(mint(
            Value::DistinctNamesControlledMatching(R::Land),
            token("Human Wizard", 1, 1, vec![Color::Blue], vec![C::Human, C::Wizard]),
        ))],
        activated_abilities: vec![act(
            cost(&[generic(4), g(), u()]),
            seq(vec![draw_by(how_many(wizards())), pump_by(each(wizards()), hand(), hand())]),
        )],
        ..legend(creature("Euroakus", cost(&[generic(4), g(), g()]), vec![C::Treefolk, C::Wizard], 6, 6))
    }
}

/// Chimney Goyf — {4}{B} flying */*+1 for the card types in all graveyards. Dies: target opponent puts a card from their hand
/// on top of their library.
pub fn chimney_goyf() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        dynamic_pt: Some(DynamicPt::DistinctTypesInAllGraveyards),
        triggered_abilities: vec![on_dies(target_player(R::OpponentPlayer, tops_from_hand(1)))],
        ..creature("Chimney Goyf", cost(&[generic(4), b()]), vec![C::Lhurgoyf, C::Imp], 0, 1)
    }
}

/// That player "puts [count] cards from their hand on top of their library".
fn tops_from_hand(count: i32) -> Effect {
    Effect::PutOnLibraryFromHand { who: PlayerRef::Target(0), count: n(count) }
}

/// Phyrexian Chimney Imp — {4}{B/P} 2/3 flier. Dies: target opponent puts two cards from their hand on top of their library.
pub fn phyrexian_chimney_imp() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_dies(target_player(R::OpponentPlayer, tops_from_hand(2)))],
        ..creature(
            "Phyrexian Chimney Imp",
            cost(&[generic(4), phyrexian(Color::Black)]),
            vec![C::Phyrexian, C::Imp],
            2,
            3,
        )
    }
}

/// Soul of Mirrodin — {6} 6/6 trample. {5}, from play or exiling it from your graveyard: a tapped artifact of mana value 5 or
/// less from your library.
pub fn soul_of_mirrodin() -> CardDefinition {
    let forge = || act(cost(&[generic(5)]), tutor(R::Artifact.and(R::ManaValueAtMost(5)), onto_yours(true)));
    CardDefinition {
        keywords: vec![Keyword::Trample],
        activated_abilities: vec![
            forge(),
            ActivatedAbility { from_graveyard: true, exile_self_cost: true, ..forge() },
        ],
        ..also(CardType::Artifact, creature("Soul of Mirrodin", cost(&[generic(6)]), vec![C::Spirit], 6, 6))
    }
}

/// Seer of the Bright Side — {1}{B} 4/4 with two cage counters, held back by them. Your upkeep removes one; the last destroys
/// target creature an opponent controls.
pub fn seer_of_the_bright_side() -> CardDefinition {
    let caged = |keyword| StaticEffect::SelfHasKeywordWhileCountersAtLeast { kind: CounterType::Cage, n: 1, keyword };
    let bars = || Predicate::SourceHasCountersAtLeast { counter: CounterType::Cage, n: 1 };
    let freed = when(not(bars()), Effect::ReflexiveTrigger { body: Box::new(destroy(tgt(theirs(R::Creature)))) });
    CardDefinition {
        enters_with_counters: Some((CounterType::Cage, n(2))),
        static_abilities: vec![
            stat("It can't attack as long as it has a cage counter on it.", caged(Keyword::CantAttack)),
            stat("It can't block as long as it has a cage counter on it.", caged(Keyword::CantBlock)),
        ],
        triggered_abilities: vec![upkeep(when(bars(), seq(vec![shed(Selector::This, CounterType::Cage, 1), freed])))],
        ..creature("Seer of the Bright Side", cost(&[generic(1), b()]), vec![C::Human, C::Assassin], 4, 4)
    }
}

/// "Ready to run (You can have two commanders if both have ready to run.)"
fn ready_to_run() -> Keyword {
    Keyword::PartnerLabel("Ready to run".into())
}

/// The Milling Runner — {U/B}{U/B}{U/B} 1/2 islandwalk, swampwalk, ready to run. Connects: target player mills three.
pub fn the_milling_runner() -> CardDefinition {
    let pip = || hybrid(Color::Blue, Color::Black);
    CardDefinition {
        keywords: vec![Keyword::Landwalk(LandType::Island), Keyword::Landwalk(LandType::Swamp), ready_to_run()],
        triggered_abilities: vec![on_combat_damage(Effect::Mill { who: tgt(R::Player), amount: n(3) })],
        ..legend(creature("The Milling Runner", cost(&[pip(), pip(), pip()]), vec![C::Cat, C::Gamer], 1, 2))
    }
}

/// The Bear Force Pilot Runner — {1}{G} 2/2, ready to run. Enters: the Pilot's 0/0 flying Vehicle.
pub fn the_bear_force_pilot_runner() -> CardDefinition {
    CardDefinition {
        name: "The Bear Force Pilot Runner",
        keywords: vec![ready_to_run()],
        subtypes: Subtypes { creature_types: vec![C::Bear, C::Pilot, C::Gamer], ..Default::default() },
        ..super::playtest_a::the_bear_force_pilot()
    }
}
