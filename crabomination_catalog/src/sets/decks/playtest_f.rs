//! Un-set cards, the "Unknown Event" playtest cards and promos whose text the ordinary rules carry.
//! Tests in `tests/recent_b/playtest_f.rs`.

use super::alchemy_kit::{legend};
use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EnchantmentSubtype, EquipBonus, EventKind,
    EventScope, Keyword, LandType, LoyaltyAbility, PlaneswalkerSubtype, Predicate, SelectionRequirement as R, SpellSubtype, SplitCard,
    SplitHalf, Subtypes, Supertype,
};
use crate::effect::shortcut::{etb, on_attack};
use crate::effect::{Effect, ManaPayload, PlayerRef, Selector, StaticEffect, Value, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, SpendRestriction, b, cost, g, generic, r, u, w, x};
use crate::sets::{enters_tapped, tap_add_colorless, tap_add_commander_identity};

fn enchantment(name: &'static str, mana: ManaCost) -> CardDefinition {
    card(name, mana, CardType::Enchantment, Effect::Noop)
}

fn artifact(name: &'static str, mana: ManaCost) -> CardDefinition {
    card(name, mana, CardType::Artifact, Effect::Noop)
}

fn land(name: &'static str) -> CardDefinition {
    card(name, ManaCost::default(), CardType::Land, Effect::Noop)
}

fn times(k: i32, v: Value) -> Value {
    Value::Times(arc(n(k)), arc(v))
}

fn any_color() -> Effect {
    add(ManaPayload::AnyOneColor(n(1)))
}

fn killbot(name: &'static str) -> CardDefinition {
    also(CardType::Artifact, creature(name, cost(&[generic(2)]), vec![C::Killbot], 2, 1))
}

/// Curious Killbot — {2} 2/1. (One card with three others: each has its own art, and nothing else.)
pub fn curious_killbot() -> CardDefinition {
    killbot("Curious Killbot")
}

/// Delighted Killbot — {2} 2/1.
pub fn delighted_killbot() -> CardDefinition {
    killbot("Delighted Killbot")
}

/// Despondent Killbot — {2} 2/1.
pub fn despondent_killbot() -> CardDefinition {
    killbot("Despondent Killbot")
}

/// Enraged Killbot — {2} 2/1.
pub fn enraged_killbot() -> CardDefinition {
    killbot("Enraged Killbot")
}

/// Beast in Show — {4}{G}{G} 6/4 trample.
pub fn beast_in_show() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::Trample], ..creature("Beast in Show", cost(&[generic(4), g(), g()]), vec![C::Beast], 6, 4) }
}

/// Jasconian Isle — a 3/4 Island Fish that enters tapped and stays tapped, but for {U}{U} at your upkeep.
pub fn jasconian_isle() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Land, CardType::Creature],
        subtypes: Subtypes { land_types: vec![LandType::Island], creature_types: vec![C::Fish], ..Default::default() },
        color_indicator: vec![Color::Blue],
        power: 3,
        toughness: 4,
        static_abilities: vec![enters_tapped(), stat("This doesn't untap during your untap step.", StaticEffect::PreventUntap { applies_to: Selector::This })],
        activated_abilities: vec![tap_act(ManaCost::default(), mana_of(vec![Color::Blue]))],
        triggered_abilities: vec![upkeep(may_pay("Pay {U}{U} to untap Jasconian Isle?", cost(&[u(), u()]), untap(Selector::This)))],
        ..land("Jasconian Isle")
    }
}

/// Zzzyxas's Abyss — {1}{B}{B}. Your upkeep: destroy every nonland permanent with the alphabetically first name.
pub fn zzzyxass_abyss() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(destroy(Selector::FirstNamedAlphabetically(arc(R::Permanent.and(R::Nonland)))))],
        ..enchantment("Zzzyxas's Abyss", cost(&[generic(1), b(), b()]))
    }
}

/// The Knight of Weeks — {W} 1/1 lifelink, vigilance, first strike. A day counter at your combat and for each other Knight
/// you bring; +7/+7 for every seven.
pub fn the_knight_of_weeks() -> CardDefinition {
    let day = || put(Selector::This, CounterType::Hour, 1);
    let weeks = Value::DivDown(arc(counters_on(Selector::This, CounterType::Hour)), 7);
    CardDefinition {
        keywords: vec![Keyword::Lifelink, Keyword::Vigilance, Keyword::FirstStrike],
        triggered_abilities: vec![
            on(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::YourControl, day()),
            filtered(on(EventKind::EntersBattlefield, EventScope::YourControl, day()), subject(kind(C::Knight).and(R::OtherThanSource))),
        ],
        static_abilities: vec![stat(
            "The Knight of Weeks gets +7/+7 for every seven day counters on it.",
            StaticEffect::PumpSelfByValue { amount: weeks, per_power: 7, per_toughness: 7 },
        )],
        ..legend(creature("The Knight of Weeks", cost(&[w()]), vec![C::Human, C::Knight], 1, 1))
    }
}

/// Aetherflux Car — {2} 3/2 flying Vehicle, crew 1. Four charge counters a point of each spell you cast; 121 are an extra turn.
pub fn aetherflux_car() -> CardDefinition {
    let fuel = times(4, Value::ManaValueOf(arc(Selector::TriggerSource)));
    CardDefinition {
        power: 3,
        toughness: 2,
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        keywords: vec![Keyword::Flying, Keyword::Crew(1)],
        triggered_abilities: vec![you_cast(R::Any, Effect::AddCounter { what: Selector::This, kind: CounterType::Charge, amount: fuel })],
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::Charge, 121)),
            ..act(ManaCost::default(), Effect::TakeExtraTurn { who: PlayerRef::You, count: n(1) })
        }],
        ..artifact("Aetherflux Car", cost(&[generic(2)]))
    }
}

fn identity_mana(count: usize) -> Effect {
    seq((0..count).map(|_| add(ManaPayload::AnyColorInCommanderIdentity)).collect())
}

/// {T}: one mana of your commander's identity, or two beside a Command Tower and `partner`.
fn command_land(name: &'static str, partner: &'static str) -> CardDefinition {
    let whole = both(control(named("Command Tower")), control(named(partner)));
    CardDefinition {
        activated_abilities: vec![tap_act(
            ManaCost::default(),
            Effect::If { cond: whole, then: Box::new(identity_mana(2)), else_: Box::new(identity_mana(1)) },
        )],
        ..land(name)
    }
}

/// Command Mine — {T}: one mana of your commander's identity; two beside a Command Tower and a Command Power Plant.
pub fn command_mine() -> CardDefinition {
    command_land("Command Mine", "Command Power Plant")
}

/// Command Power Plant — the same beside a Command Mine, and your Command Towers can then tap for three.
pub fn command_power_plant() -> CardDefinition {
    let whole = both(control(named("Command Mine")), control(named("Command Power Plant")));
    let tower = tap_act(ManaCost::default(), when(whole, identity_mana(3)));
    CardDefinition {
        static_abilities: vec![stat(
            "Command Towers you control have \"{T}: If you control a Command Mine and a Command Power Plant, add three mana.\"",
            StaticEffect::GrantActivatedAbility { applies_to: each(yours(named("Command Tower"))), ability: tower, condition: None },
        )],
        ..command_land("Command Power Plant", "Command Mine")
    }
}

/// Artifact Unknown Shores — an artifact land: {C}, or {1} for any color.
pub fn artifact_unknown_shores() -> CardDefinition {
    also(
        CardType::Artifact,
        CardDefinition {
            activated_abilities: vec![tap_add_colorless(), tap_act(cost(&[generic(1)]), any_color())],
            ..land("Artifact Unknown Shores")
        },
    )
}

/// Tarkir Omenpath — {C}; any color for Omen spells; {1} for any color.
pub fn tarkir_omenpath() -> CardDefinition {
    let omens = add(ManaPayload::Restricted(Box::new(ManaPayload::AnyOneColor(n(1))), SpendRestriction::OmenSpell));
    CardDefinition {
        activated_abilities: vec![tap_add_colorless(), tap_act(ManaCost::default(), omens), tap_act(cost(&[generic(1)]), any_color())],
        ..land("Tarkir Omenpath")
    }
}

/// Mindslaver Toolkit — {0}. {T}: a target opponent gets it. {X}, {T}: any number of losing X life, discarding X, sacrificing X.
pub fn mindslaver_toolkit() -> CardDefinition {
    let given = seq(vec![
        crate::effect::shortcut::declare_target_opponent(),
        Effect::GainControl { what: Selector::This, to: Some(PlayerRef::Target(0)), duration: crate::effect::Duration::Permanent },
    ]);
    let harm = Effect::ChooseUpToN {
        max: arc(n(3)),
        modes: vec![
            Effect::LoseLife { who: Selector::You, amount: Value::XFromCost },
            Effect::Discard { who: Selector::You, amount: Value::XFromCost, random: false },
            Effect::Sacrifice { who: Selector::You, count: Value::XFromCost, filter: R::Permanent },
        ],
    };
    CardDefinition {
        activated_abilities: vec![tap_act(ManaCost::default(), given), tap_act(cost(&[x()]), harm)],
        ..artifact("Mindslaver Toolkit", cost(&[generic(0)]))
    }
}

/// "Cast a copy of [a card] without paying its mana cost."
fn cast_copy_of(name: &str) -> Effect {
    Effect::CastRandomCopyFree { filter: named(name) }
}

fn cast_random_of(names: [&str; 3]) -> Effect {
    Effect::CastRandomCopyFree { filter: names.map(named).into_iter().reduce(R::or).unwrap_or(R::Any) }
}

/// The Duke of Midrange — {2}{B}{R}{G} */1+*, the card types in all graveyards. Enters: a free copy of Thoughtseize, Lightning
/// Bolt or Abrupt Decay, your choice.
pub fn the_duke_of_midrange() -> CardDefinition {
    let gift = choose_among(["Thoughtseize", "Lightning Bolt", "Abrupt Decay"].map(|k| (k, cast_copy_of(k))).to_vec());
    CardDefinition {
        dynamic_pt: Some(crate::card::DynamicPt::DistinctTypesInAllGraveyards),
        triggered_abilities: vec![etb(gift)],
        ..legend(creature("The Duke of Midrange", cost(&[generic(2), b(), r(), g()]), vec![C::Lhurgoyf, C::Wizard], 0, 1))
    }
}

/// Tibalt the Chaotic — {1}{R}{R}, loyalty 4. Three abilities, each a free copy of one of three red cards at random.
pub fn tibalt_the_chaotic() -> CardDefinition {
    let ability = |loyalty_cost, names| LoyaltyAbility { loyalty_cost, effect: cast_random_of(names), x_cost: false, condition: None };
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes { planeswalker_subtypes: vec![PlaneswalkerSubtype::Tibalt], ..Default::default() },
        base_loyalty: 4,
        loyalty_abilities: vec![
            ability(1, ["Ignorant Bliss", "Crack the Earth", "Blazing Volley"]),
            ability(-3, ["Seething Song", "Dance with Devils", "Flamebreak"]),
            ability(-6, ["Hellion Eruption", "Insurrection", "Warp World"]),
        ],
        ..card("Tibalt the Chaotic", cost(&[generic(1), r(), r()]), CardType::Planeswalker, Effect::Noop)
    }
}

/// Shichifukujin Dragon — {6}{R}{R}{R} 0/0 with seven +1/+1 counters. {R}{R}{R} and two of them, as a sorcery: three more at end of turn.
pub fn shichifukujin_dragon() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((CounterType::PlusOnePlusOne, n(7))),
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::PlusOnePlusOne, 2)),
            sorcery_speed: true,
            ..act(cost(&[r(), r(), r()]), Effect::AtNextEndStep { body: Box::new(grow(Selector::This, 3)) })
        }],
        ..creature("Shichifukujin Dragon", cost(&[generic(6), r(), r(), r()]), vec![C::Dragon], 0, 0)
    }
}

/// Baneslayer Aspirant — {1}{W} 2/2. With an emblem of yours, a 5/5 with flying, first strike and lifelink.
pub fn baneslayer_aspirant() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "+3/+3, flying, first strike and lifelink as long as you have one or more emblems.",
            self_if(Predicate::HasEmblem { who: PlayerRef::You }, 3, 3, vec![Keyword::Flying, Keyword::FirstStrike, Keyword::Lifelink]),
        )],
        ..creature("Baneslayer Aspirant", cost(&[generic(1), w()]), vec![C::Human, C::Soldier], 2, 2)
    }
}

/// Mad Science Fair Project — {3}. {T}: roll a d6; target player adds {C} on 3 or less, else a mana of a color they choose.
pub fn mad_science_fair_project() -> CardDefinition {
    let gives = |pool| Effect::AddMana { who: PlayerRef::Target(0), pool };
    CardDefinition {
        activated_abilities: vec![tap_act(
            ManaCost::default(),
            target_player(
                R::Player,
                Effect::RollDie {
                    sides: 6,
                    count: n(1),
                    modifier: n(0),
                    reroll_at_most: 0,
                    ignore_lowest: 0,
                    results: vec![(1, 3, gives(ManaPayload::Colorless(n(1)))), (4, 6, gives(ManaPayload::AnyOneColor(n(1))))],
                    on_doubles: None,
                },
            ),
        )],
        ..artifact("Mad Science Fair Project", cost(&[generic(3)]))
    }
}

/// Naughty // Nice — {1}{B}{B}: a card out of another target player's library to your hand. {1}{W}{W}: one of yours to theirs.
pub fn naughty_nice() -> CardDefinition {
    let them = || PlayerRef::Target(0);
    let taken = Effect::SearchPickedBy { who: them(), picker: PlayerRef::You, filter: R::Any, to: ZoneDest::Hand(PlayerRef::You) };
    let given = tutor(R::Any, ZoneDest::Hand(them()));
    CardDefinition {
        split: Some(Box::new(SplitCard {
            right: SplitHalf {
                cost: cost(&[generic(1), w(), w()]),
                card_types: vec![CardType::Sorcery],
                effect: target_player(R::OpponentPlayer, given),
            },
            ..Default::default()
        })),
        ..sorcery("Naughty // Nice", cost(&[generic(1), b(), b()]), target_player(R::OpponentPlayer, taken))
    }
}

/// The Grand Tour — {1}{U} Instant. A target permanent goes round every zone there is and back onto the battlefield.
pub fn the_grand_tour() -> CardDefinition {
    let it = || Selector::Target(0);
    let owner = || PlayerRef::OwnerOf(arc(it()));
    instant(
        "The Grand Tour",
        cost(&[generic(1), u()]),
        seq(vec![
            Effect::Exile { what: tgt(R::Permanent) },
            Effect::Move { what: it(), to: ZoneDest::Hand(owner()) },
            Effect::DiscardThese { what: it(), exile: false },
            Effect::Move { what: it(), to: ZoneDest::Library { who: owner(), pos: crate::effect::LibraryPosition::Top } },
            Effect::Move { what: it(), to: ZoneDest::Battlefield { controller: owner(), tapped: false } },
        ]),
    )
}

/// Khod, Etlan Shiis Envoy — {2}{U} 2/3. Every land is an Island too; your other Homarids, Camarids, Cephalids (Octopuses
/// since their errata), Nautiluses and Merfolk get +1/+1.
pub fn khod_etlan_shiis_envoy() -> CardDefinition {
    let school = [C::Homarid, C::Camarid, C::Octopus, C::Nautilus, C::Merfolk].map(kind).into_iter().reduce(R::or).unwrap_or(R::Any);
    CardDefinition {
        static_abilities: vec![
            stat(
                "All lands are Islands in addition to their other types.",
                StaticEffect::LandTypeChanger { applies_to: each(R::Land), land_type: LandType::Island, replace: false },
            ),
            stat(
                "Other Homarids, Camarids, Cephalids, Nautilids, and Merfolk you control get +1/+1.",
                StaticEffect::PumpPT { applies_to: each(yours(R::Creature.and(school).and(R::OtherThanSource))), power: 1, toughness: 1 },
            ),
        ],
        ..legend(creature("Khod, Etlan Shiis Envoy", cost(&[generic(2), u()]), vec![C::Homarid, C::Warrior], 2, 3))
    }
}

/// King Kynaios of Meletis — {2}{R}{W} 3/3 first strike. Your end step: you and a target opponent each draw.
/// (His partnership with Tiro is deck construction's, and no format has either.)
pub fn king_kynaios_of_meletis() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        triggered_abilities: vec![end_step(target_player(
            R::OpponentPlayer,
            seq(vec![draw(1), Effect::Draw { who: player(PlayerRef::Target(0)), amount: n(1) }]),
        ))],
        ..legend(creature("King Kynaios of Meletis", cost(&[generic(2), r(), w()]), vec![C::Human, C::Soldier], 3, 3))
    }
}

/// King Tiro of Meletis — {G}{U} 1/3 vigilance. Your end step: you and a target opponent each fetch a tapped basic land.
pub fn king_tiro_of_meletis() -> CardDefinition {
    let fetch = |who: PlayerRef| Effect::Search {
        who: who.clone(),
        filter: R::IsBasicLand,
        to: ZoneDest::Battlefield { controller: who, tapped: true },
    };
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![end_step(target_player(R::OpponentPlayer, seq(vec![fetch(PlayerRef::You), fetch(PlayerRef::Target(0))])))],
        ..legend(creature("King Tiro of Meletis", cost(&[g(), u()]), vec![C::Human, C::Soldier], 1, 3))
    }
}

/// The Sixth Seraph — {3}{W}{W} 3/6 flier. Your artifact spells have demonstrate.
pub fn the_sixth_seraph() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![you_cast(R::Artifact, Effect::Demonstrate)],
        ..legend(creature("The Sixth Seraph", cost(&[generic(3), w(), w()]), vec![C::Angel], 3, 6))
    }
}

/// Try-My-Deck Elemental — {3}{W} 4/3 flier. Your commander spells have demonstrate; your commanders answer to no legend rule.
pub fn try_my_deck_elemental() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![you_cast(R::IsCommander, Effect::Demonstrate)],
        static_abilities: vec![stat(
            "The \"legend rule\" doesn't apply to commanders you control.",
            StaticEffect::LegendRuleDoesntApplyToYourMatching(R::IsCommander),
        )],
        ..creature("Try-My-Deck Elemental", cost(&[generic(3), w()]), vec![C::Elemental], 4, 3)
    }
}

/// Phyrexian Incubator — {5}. {3}, {T}, sacrifice: exile any number of Phyrexian cards out of your library, and incubate 2 for each.
pub fn phyrexian_incubator() -> CardDefinition {
    let hatch = seq(vec![
        Effect::SearchAnyNumber { who: PlayerRef::You, filter: kind(C::Phyrexian), to: ZoneDest::Exile },
        Effect::Repeat {
            count: Value::CountOf(arc(Selector::ExiledThisResolution { filter: R::Any })),
            body: Box::new(Effect::Incubate { who: PlayerRef::You, amount: n(2) }),
        },
    ]);
    CardDefinition { activated_abilities: vec![eat(cost(&[generic(3)]), hatch)], ..artifact("Phyrexian Incubator", cost(&[generic(5)])) }
}

/// Bag of Stroopwafels — {3} Food with eight stroopwafel counters. {3}, {T}, one of them: gain 3 life and draw a card.
pub fn bag_of_stroopwafels() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Food], ..Default::default() },
        enters_with_counters: Some((CounterType::Feeding, n(8))),
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::Feeding, 1)),
            ..tap_act(cost(&[generic(3)]), seq(vec![gain(3), draw(1)]))
        }],
        ..artifact("Bag of Stroopwafels", cost(&[generic(3)]))
    }
}

/// Moth Herb Elixir — {2}. {T}: an acquired taste counter. {T}, sacrifice: draw two, lose 4, then gain 1 a counter.
pub fn moth_herb_elixir() -> CardDefinition {
    let taste = || CounterType::Elixir;
    CardDefinition {
        activated_abilities: vec![
            tap_act(ManaCost::default(), put(Selector::This, taste(), 1)),
            eat(ManaCost::default(), seq(vec![draw(2), lose(Selector::You, 4), gain_by(counters_on(Selector::This, taste()))])),
        ],
        ..artifact("Moth Herb Elixir", cost(&[generic(2)]))
    }
}

/// The Radioactive Gravymaker — {2}{B}{G} 3/2. Enters or attacks: gravy on up to one nonland permanent of each player, then
/// proliferate. What dies in gravy leaves its controller a rad counter for each.
pub fn the_radioactive_gravymaker() -> CardDefinition {
    let gravy = || CounterType::Ingredient;
    let pour = || {
        seq(vec![
            Effect::ForEachPlayerTarget { body: Box::new(targets(0, 8, R::Permanent.and(R::Nonland), put(Selector::Target(0), gravy(), 1))) },
            Effect::Proliferate,
        ])
    };
    let mut spill = on(
        EventKind::PermanentDied,
        EventScope::AnyPlayer,
        Effect::AddRadCounters {
            who: player(PlayerRef::ControllerOf(arc(Selector::TriggerSource))),
            amount: counters_on(Selector::TriggerSource, gravy()),
        },
    );
    spill.event = spill.event.with_filter(Predicate::ValueAtLeast(counters_on(Selector::TriggerSource, gravy()), n(1)));
    CardDefinition {
        triggered_abilities: vec![etb(pour()), on_attack(pour()), spill],
        ..legend(creature("The Radioactive Gravymaker", cost(&[generic(2), b(), g()]), vec![C::Human, C::Bard], 3, 2))
    }
}

/// Ensoul Ring — {1}{U} Aura. The enchanted nonland permanent is a Sol Ring.
pub fn ensoul_ring() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Aura], ..Default::default() },
        effect: Effect::Attach { what: Selector::This, to: tgt(R::Permanent.and(R::Nonland)) },
        equipped_bonus: Some(EquipBonus {
            set_card_types: Some(vec![CardType::Artifact]),
            set_colors: Some(vec![]),
            remove_abilities: true,
            activated_abilities: vec![tap_act(ManaCost::default(), add(ManaPayload::Colorless(n(2))))],
            ..Default::default()
        }),
        ..enchantment("Ensoul Ring", cost(&[generic(1), u()]))
    }
}

/// Twenty Lessons — {3} Sorcery. Cast a random Lesson for free, its X being 3.
pub fn twenty_lessons() -> CardDefinition {
    let lesson = Effect::CastRandomCopyFree { filter: R::HasSpellSubtype(SpellSubtype::Lesson) };
    sorcery("Twenty Lessons", cost(&[generic(3)]), Effect::WithX { x: n(3), body: Box::new(lesson) })
}
