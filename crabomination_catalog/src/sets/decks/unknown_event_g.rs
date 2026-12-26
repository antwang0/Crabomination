//! Unknown Event playtest cards, seventh file: heights, feelings, fossils, democracy and commander ninjutsu that is taxed. Tests in
//! `tests/recent_b/unknown_event_b.rs`.

use super::alchemy_kit::{begin_combat, legend};
use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EquipBonus, EventKind, EventScope, Keyword,
    LandType, Predicate, SelectionRequirement as R, WardCost,
};
use crate::effect::shortcut::{self, etb, on_attack};
use crate::effect::{Duration, Effect, ManaPayload, PlayerRef, Selector, StaticEffect, Value};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w};
use crabomination_base::tokens::blood_token;

/// The Judge of Height — {3}{R}{W} 0/6 trample. +1/+0 for each creature whose toughness plus mana value is below its own.
pub fn the_judge_of_height() -> CardDefinition {
    legend(CardDefinition {
        keywords: vec![Keyword::Trample],
        static_abilities: vec![stat(
            "The Judge of Height gets +1/+0 for each creature on the battlefield that it's taller than.",
            StaticEffect::PumpPTByValue { applies_to: Selector::This, power: Value::CreaturesShorterThanSource, toughness: n(0) },
        )],
        ..creature("The Judge of Height", cost(&[generic(3), r(), w()]), vec![C::Giant, C::Wizard], 0, 6)
    })
}

/// Bloodspatter Vampire — {1}{B} 2/1 flier. An opponent's Clue is a Blood instead.
pub fn bloodspatter_vampire() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![stat(
            "If an opponent would create a Clue, they create a Blood instead.",
            StaticEffect::OpponentsTokenNamedBecomes { name: "Clue".into(), into: blood_token() },
        )],
        ..creature("Bloodspatter Vampire", cost(&[generic(1), b()]), vec![C::Vampire], 2, 1)
    }
}

/// Dockbreacher — {2}{U} 2/3 flash. An opponent's second Treasure of a turn, and each after, is a card for you instead.
pub fn dockbreacher() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        static_abilities: vec![stat(
            "If an opponent would create a Treasure token beyond the first one they create each turn, instead you draw a card.",
            StaticEffect::OpponentsExtraTreasuresBecomeDraws,
        )],
        ..creature("Dockbreacher", cost(&[generic(2), u()]), vec![C::Merfolk, C::Pirate], 2, 3)
    }
}

/// Theopholos, Order Acolyte — {3}{W} 3/3 partner. Commander of a mono-white deck: 10 more life to start. Attacks above it: your team +1/+1.
pub fn theopholos_order_acolyte() -> CardDefinition {
    let ahead = Predicate::PlayerLifeAtLeastAboveStarting { who: PlayerRef::You, delta: 1 };
    legend(CardDefinition {
        keywords: vec![Keyword::Partner],
        life_modifier: 10,
        triggered_abilities: vec![on_attack(when(ahead, pump(each(yours(R::Creature)), 1, 1)))],
        ..creature("Theopholos, Order Acolyte", cost(&[generic(3), w()]), vec![C::Dwarf, C::Cleric], 3, 3)
    })
}

/// Lorthos, Tentacled Terror — {6}{U}{U} 8/8 partner. Commander of a mono-blue deck: a hand of eight. Attacks: taps all your opponents have.
pub fn lorthos_tentacled_terror() -> CardDefinition {
    legend(CardDefinition {
        keywords: vec![Keyword::Partner],
        hand_modifier: 1,
        triggered_abilities: vec![on_attack(Effect::Tap { what: each(theirs(R::Permanent)) })],
        ..creature("Lorthos, Tentacled Terror", cost(&[generic(6), u(), u()]), vec![C::Octopus], 8, 8)
    })
}

/// Life at Stake — {B} instant. You and a creature's controller each secretly name a number; the highest loses that much life, and yours,
/// highest or tied, exiles it.
pub fn life_at_stake() -> CardDefinition {
    let gone = Effect::Exile { what: Selector::Target(0) };
    let stake = Effect::StakeLife { against: PlayerRef::ControllerOf(arc(Selector::Target(0))), won: Box::new(gone) };
    let named = Effect::ApplyToTargets { max_targets: 1, min_targets: 1, filter: R::Creature, effect: Box::new(Effect::Noop) };
    instant("Life at Stake", cost(&[b()]), seq(vec![named, stake]))
}

/// Fioran Reformist — {2}{W} 3/3. Enters: the monarchy ends. While it stays, nobody is the monarch, and at each player's end step one with the
/// most creatures draws.
pub fn fioran_reformist() -> CardDefinition {
    let vote = Predicate::PlayerControlsMostOf { who: PlayerRef::ActivePlayer, filter: R::Creature };
    let card = Effect::Draw { who: player(PlayerRef::ActivePlayer), amount: n(1) };
    CardDefinition {
        static_abilities: vec![stat("Players can't become the monarch.", StaticEffect::NobodyBecomesMonarch)],
        triggered_abilities: vec![
            etb_if(Predicate::ThereIsAMonarch, Effect::EndMonarchy),
            on(EventKind::StepBegins(TurnStep::End), EventScope::AnyPlayer, when(vote, card)),
        ],
        ..creature("Fioran Reformist", cost(&[generic(2), w()]), vec![C::Human, C::Advisor], 3, 3)
    }
}

/// Sojourner's Enforcermite — {6} 6/6 with affinity for affinity, and affinitycycling {2}.
pub fn sojourners_enforcermite() -> CardDefinition {
    also(
        CardType::Artifact,
        CardDefinition {
            affinity_filter: Some(R::Permanent.and(R::HasAffinity).and(R::ControlledByYou)),
            keywords: vec![Keyword::Typecycling(Box::new((cost(&[generic(2)]), R::HasAffinity)))],
            ..creature("Sojourner's Enforcermite", cost(&[generic(6)]), vec![C::Frog, C::Myr, C::Salamander], 6, 6)
        },
    )
}

/// Just a Li'l Guy — {G} instant. Hexproof and indestructible, and 1/1 whatever happens, until end of turn.
pub fn just_a_lil_guy() -> CardDefinition {
    let small = Effect::GrantKeywords {
        what: tgt(R::Creature),
        keywords: vec![Keyword::Hexproof, Keyword::Indestructible, Keyword::StaysOneOne],
        duration: Duration::EndOfTurn,
    };
    instant("Just a Li'l Guy", cost(&[g()]), small)
}

/// Sue, Everlasting Dinosaur — {3}{R}{G}{W} 7/6 trample. Your buried creatures have fossilize at their cost less {2}; hers is {R}{G}{W}.
pub fn sue_everlasting_dinosaur() -> CardDefinition {
    legend(CardDefinition {
        keywords: vec![Keyword::Trample],
        static_abilities: vec![stat(
            "Each creature card in your graveyard has fossilize. Its fossilize cost is equal to its mana cost minus {2}.",
            StaticEffect::GraveyardCreaturesHaveFossilize { less: 2 },
        )],
        activated_abilities: vec![shortcut::fossilize(cost(&[r(), g(), w()]))],
        ..creature("Sue, Everlasting Dinosaur", cost(&[generic(3), r(), g(), w()]), vec![C::Dinosaur], 7, 6)
    })
}

/// Reflective Gate — Artifact Land, Gate Food. {T}: {C}. {T}: a color of any permanent. {2}, {T}, sacrifice: 3 life.
pub fn reflective_gate() -> CardDefinition {
    let mut d = CardDefinition {
        activated_abilities: vec![
            tap_act(ManaCost::default(), add(ManaPayload::Colorless(n(1)))),
            tap_act(ManaCost::default(), add(ManaPayload::AnyColorAmongPermanents)),
            eat(cost(&[generic(2)]), gain(3)),
        ],
        ..also(CardType::Artifact, card("Reflective Gate", cost(&[]), CardType::Land, Effect::Noop))
    };
    d.subtypes.land_types = vec![LandType::Gate];
    d.subtypes.artifact_subtypes = vec![ArtifactSubtype::Food];
    d
}

/// Mister Cheddar, Cheese Sliver — {4}{B} 5/5. Your Rats and Slivers are both, and only Cats and Rats can block them.
pub fn mister_cheddar_cheese_sliver() -> CardDefinition {
    let pack = || each(yours(R::Creature.and(kind(C::Rat).or(kind(C::Sliver)))));
    let too = |creature_type| StaticEffect::AddCreatureTypeToMatching { applies_to: pack(), creature_type };
    let line = "Rats and Slivers you control are Rat Slivers in addition to their other types and have ratmanship.";
    let sly = Keyword::CantBeBlockedExceptBy(arc(kind(C::Cat).or(kind(C::Rat))));
    legend(CardDefinition {
        static_abilities: vec![
            stat(line, too(C::Rat)),
            stat(line, too(C::Sliver)),
            stat(line, StaticEffect::GrantKeyword { applies_to: pack(), keyword: sly }),
        ],
        ..creature("Mister Cheddar, Cheese Sliver", cost(&[generic(4), b()]), vec![C::Rat, C::Sliver], 5, 5)
    })
}

/// Monet, Sensei of the Sewers — {5}{B}{G} 4/4. Commander ninjutsu {3}{B}{G}, taxed. Enters: four Turtles with training, attacking if she came
/// that way.
pub fn monet_sensei_of_the_sewers() -> CardDefinition {
    let turtle = || {
        let mut t = token("Turtle", 1, 1, vec![Color::Green], vec![C::Turtle]);
        t.triggered_abilities = vec![shortcut::training()];
        t
    };
    let charge = Effect::If {
        cond: Predicate::EntityMatches { what: Selector::This, filter: R::IsAttacking },
        then: Box::new(seq(vec![
            mint(n(4), crate::card::TokenDefinition { tapped: true, ..turtle() }),
            Effect::JoinCombatAttacking { what: Selector::LastCreatedTokens },
        ])),
        else_: Box::new(mint(n(4), turtle())),
    };
    legend(CardDefinition {
        keywords: vec![Keyword::CommanderNinjutsu(cost(&[generic(3), b(), g()])), Keyword::CommanderNinjutsuTaxed],
        triggered_abilities: vec![etb(charge)],
        ..creature("Monet, Sensei of the Sewers", cost(&[generic(5), b(), g()]), vec![C::Rat, C::Ninja, C::Mutant], 4, 4)
    })
}

/// The Zabulous Cosplayer — {2}{U}{R} 0/0. As it enters and each upkeep of yours, it is a copy of a random non-Aura permanent card, and still does this.
pub fn the_zabulous_cosplayer() -> CardDefinition {
    let dress = || Effect::BecomeCopyOfRandomCard {
        what: Selector::This,
        filter: R::PermanentCard
            .and(R::Nonland.or(R::Land))
            .and(R::HasEnchantmentSubtype(crate::card::EnchantmentSubtype::Aura).negate())
            .and(R::IsPlaytest.negate()),
    };
    legend(CardDefinition {
        as_enters_effect: Some(dress()),
        triggered_abilities: vec![upkeep(dress())],
        ..creature("The Zabulous Cosplayer", cost(&[generic(2), u(), r()]), vec![C::Human, C::Shapeshifter], 0, 0)
    })
}

/// Uh, Squen & Cragg Made a Card — {1}{B/G} enchantment. +1/+1 counters give -1/-1, and -1/-1 counters +1/+1.
pub fn uh_squen_and_cragg_made_a_card() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "+1/+1 counters give \u{2212}1/\u{2212}1 and \u{2212}1/\u{2212}1 counters give +1/+1.",
            StaticEffect::CountersWorkBackwards,
        )],
        ..card(
            "Uh, Squen & Cragg Made a Card",
            cost(&[generic(1), hybrid(Color::Black, Color::Green)]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// The Mysterious Sphere — {5} legendary artifact. {T}: exile your top card, 1 life. Your combat, three or more exiled: may bin them all and cast
/// copies free; a creature cast so has haste and goes at your end step.
pub fn the_mysterious_sphere() -> CardDefinition {
    let shown = || Selector::CardsInZone { who: PlayerRef::You, zone: crate::card::Zone::Exile, filter: R::ExiledWithSource };
    let tease = seq(vec![
        Effect::ExileTopOfLibrary { who: Selector::You, amount: n(1), link_to_source: true, face_down: false },
        gain(1),
    ]);
    let show = seq(vec![
        Effect::Move { what: shown(), to: crate::effect::ZoneDest::Graveyard },
        Effect::ForEach {
            selector: Selector::MatchingAmong { inner: arc(Selector::LastMoved), filter: R::Nonland },
            body: Box::new(seq(vec![
                Effect::CopyCardAndCastFree { what: Selector::TriggerSource },
                Effect::GrantCastSpellRiders { what: Selector::NewestCopyYouCast, haste: true, sacrifice_eot: true },
            ])),
        },
    ]);
    let full = Predicate::ValueAtLeast(Value::CardsExiledWithSourceCount, n(3));
    legend(CardDefinition {
        activated_abilities: vec![tap_act(ManaCost::default(), tease)],
        triggered_abilities: vec![filtered(begin_combat(may("Air the show?", show)), full)],
        ..card("The Mysterious Sphere", cost(&[generic(5)]), CardType::Artifact, Effect::Noop)
    })
}

/// The Sad Creaturez — {R}{G}{W} 3/4. Creatures that haven't shared their feelings neither attack nor block. Every creature: {2}, a +1/+1 counter,
/// 1 life and a feeling shared. {T}: two mana of one color.
pub fn the_sad_creaturez() -> CardDefinition {
    let shy = |keyword| {
        stat(
            "Creatures that haven't shared their feelings can't attack or block.",
            StaticEffect::GrantKeyword { applies_to: each(R::Creature.and(R::IsHarnessed.negate())), keyword },
        )
    };
    let share = seq(vec![put(Selector::This, CounterType::PlusOnePlusOne, 1), gain(1), Effect::Harness { what: Selector::This }]);
    legend(CardDefinition {
        static_abilities: vec![
            shy(Keyword::CantAttack),
            shy(Keyword::CantBlock),
            stat(
                "All creatures have \"{2}: Put a +1/+1 counter on this creature. You gain 1 life. This creature shares its feelings.\"",
                StaticEffect::GrantActivatedAbility {
                    applies_to: each(R::Creature),
                    ability: ActivatedAbility { sorcery_speed: true, ..act(cost(&[generic(2)]), share) },
                    condition: None,
                },
            ),
        ],
        activated_abilities: vec![tap_act(ManaCost::default(), add(ManaPayload::AnyOneColor(n(2))))],
        ..creature("The Sad Creaturez", cost(&[r(), g(), w()]), vec![C::Elemental], 3, 4)
    })
}

/// "Commander enchantment" (it stays on its commander through every face-up zone), "When you cast [this], draw a card", and what it gives.
fn taught_by(name: &'static str, mana: ManaCost, bonus: EquipBonus) -> CardDefinition {
    let commander = R::Creature.and(R::IsCommander).and(R::OnBattlefield.or(R::InCommandZone));
    CardDefinition {
        static_abilities: vec![stat(
            "Commander enchantment (This Aura enchants a commander creature, and remains attached to it as it moves between any face-up zones.)",
            StaticEffect::CommanderEnchantment,
        )],
        triggered_abilities: vec![shortcut::on_cast(draw(1))],
        ..aura(name, mana, commander, bonus)
    }
}

/// Taught by Vito — {2}{B}: +1/+1 and lifelink.
pub fn taught_by_vito() -> CardDefinition {
    let bonus = EquipBonus { power: 1, toughness: 1, keywords: vec![Keyword::Lifelink], ..Default::default() };
    taught_by("Taught by Vito", cost(&[generic(2), b()]), bonus)
}

/// Taught by Surrak — {4}{G}: +2/+2 and haste.
pub fn taught_by_surrak() -> CardDefinition {
    let bonus = EquipBonus { power: 2, toughness: 2, keywords: vec![Keyword::Haste], ..Default::default() };
    taught_by("Taught by Surrak", cost(&[generic(4), g()]), bonus)
}

/// Taught by Serra — {2}{W}: flying and vigilance.
pub fn taught_by_serra() -> CardDefinition {
    let bonus = EquipBonus { keywords: vec![Keyword::Flying, Keyword::Vigilance], ..Default::default() };
    taught_by("Taught by Serra", cost(&[generic(2), w()]), bonus)
}

/// Taught by Narset — {1}{U}: prowess and ward {2}.
pub fn taught_by_narset() -> CardDefinition {
    let bonus = EquipBonus {
        keywords: vec![Keyword::Ward(WardCost::Mana(cost(&[generic(2)])))],
        triggered_abilities: vec![shortcut::prowess()],
        ..Default::default()
    };
    taught_by("Taught by Narset", cost(&[generic(1), u()]), bonus)
}

/// Taught by Bruce Tarl — {3}{R}: double strike and protection from Oxen.
pub fn taught_by_bruce_tarl() -> CardDefinition {
    let bonus = EquipBonus {
        keywords: vec![Keyword::DoubleStrike, Keyword::ProtectionFromCreatureType(C::Ox)],
        ..Default::default()
    };
    taught_by("Taught by Bruce Tarl", cost(&[generic(3), r()]), bonus)
}

/// The Bird Pool — a legendary Island creature 0/1, played for {1}{U}. Flies. Tapped for mana with seven cards in hand, it draws. {U}{U}{U}, {T}: counter a spell;
/// its controller draws three.
pub fn the_bird_pool() -> CardDefinition {
    let spell = tgt(R::IsSpellOnStack);
    let answer = seq(vec![
        Effect::CounterSpell { what: spell },
        Effect::Draw { who: player(PlayerRef::ControllerOf(arc(Selector::Target(0)))), amount: n(3) },
    ]);
    let full = Predicate::ValueAtLeast(Value::HandSizeOf(PlayerRef::You), n(7));
    let mut d = legend(also(
        CardType::Land,
        CardDefinition {
            keywords: vec![Keyword::Flying],
            triggered_abilities: vec![shortcut::recheck_filter(filtered(on_self(EventKind::TappedForMana, draw(1)), full))],
            activated_abilities: vec![
                tap_act(ManaCost::default(), mana_of(vec![Color::Blue])),
                tap_act(cost(&[u(), u(), u()]), answer),
            ],
            ..creature("The Bird Pool", cost(&[generic(1), u()]), vec![C::Bird], 0, 1)
        },
    ));
    d.subtypes.land_types = vec![LandType::Island];
    d
}

/// Glade of the Pump Spells — a green land played for {2}{G}. Enters: +2/+2 and trample to up to one creature. {T}: {G}{G}.
pub fn glade_of_the_pump_spells() -> CardDefinition {
    let surge = up_to(
        1,
        R::Creature,
        seq(vec![pump(Selector::Target(0), 2, 2), grant_eot(Selector::Target(0), Keyword::Trample)]),
    );
    CardDefinition {
        triggered_abilities: vec![etb(surge)],
        activated_abilities: vec![tap_act(ManaCost::default(), mana_of(vec![Color::Green, Color::Green]))],
        ..card("Glade of the Pump Spells", cost(&[generic(2), g()]), CardType::Land, Effect::Noop)
    }
}
