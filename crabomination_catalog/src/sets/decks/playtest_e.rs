//! Mystery Booster 2's playtest cards that needed one small rule each. Tests in `tests/recent_b/playtest_e.rs`.

use super::alchemy_kit::{book, choose_in_hand, conjures, enters_yours, exiled_with_this, legend, on_combat_damage, once_per_batch, saga, to_your_hand};
use super::cmdr_kit::{
    act, arc, aura, card, color, control, creature, destroy, dmg, each, equipment, grant_eot, how_many,
    kind, lose, mana_of, mint, n, named, on, only_if, pump, pump_by, put, 
    seq, stat, subject, tap_act, target_player, tgt, theirs, token, turned_up, up_to, upkeep, when,
    yours,
};
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, Adventure, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EnchantmentSubtype,
    EquipBonus,
    EventKind, EventScope, Keyword, LandType, LoyaltyAbility, PlaneswalkerSubtype, Predicate, SelectionRequirement as R,
    SpellSubtype, Subtypes, Supertype, TokenDefinition, WardCost, Zone,
};
use crate::effect::shortcut::{
    self, chosen_one, declare_target_opponent, etb, heroic, on_attack, token_copy_of, your_choice_of,
};
use crate::effect::{
    Conjured, Duration, Effect, LibraryPosition, ManaPayload, PlayerRef, Selector, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, colorless, cost, g, generic, r, snow_mana, u, w};
use crate::sets::{ascend, enters_tapped, tap_add, tap_add_colorless, tri_land};

fn enchantment(name: &'static str, mana: ManaCost) -> CardDefinition {
    card(name, mana, CardType::Enchantment, Effect::Noop)
}

fn land(name: &'static str) -> CardDefinition {
    card(name, cost(&[]), CardType::Land, Effect::Noop)
}

fn free() -> ManaCost {
    cost(&[])
}

fn lesson(d: CardDefinition) -> CardDefinition {
    CardDefinition { subtypes: Subtypes { spell_subtypes: vec![SpellSubtype::Lesson], ..Default::default() }, ..d }
}

fn loyalty(loyalty_cost: i32, effect: Effect) -> LoyaltyAbility {
    LoyaltyAbility { loyalty_cost, effect, x_cost: false, condition: None }
}

fn keep(keyword: Keyword) -> Effect {
    Effect::GrantKeyword { what: Selector::This, keyword, duration: Duration::Permanent }
}

/// There — {U} Instant, Lesson. Flicker your creature.
pub fn there() -> CardDefinition {
    lesson(instant(
        "There",
        cost(&[u()]),
        seq(vec![
            Effect::Exile { what: tgt(yours(R::Creature)) },
            Effect::Move {
                what: Selector::Target(0),
                to: ZoneDest::Battlefield { controller: PlayerRef::OwnerOfMoved, tapped: false },
            },
        ]),
    ))
}

/// They're — {1}{U} Instant, Lesson. Up to three target creatures can't be blocked this turn.
pub fn theyre() -> CardDefinition {
    lesson(instant("They're", cost(&[generic(1), u()]), up_to(3, R::Creature, grant_eot(Selector::Target(0), Keyword::Unblockable))))
}

/// Their — {2}{U} Instant, Lesson. Target opponent gains control of target creature you control.
pub fn their() -> CardDefinition {
    lesson(instant(
        "Their",
        cost(&[generic(2), u()]),
        seq(vec![
            declare_target_opponent(),
            Effect::GainControl {
                what: Selector::TargetFiltered { slot: 1, filter: yours(R::Creature) },
                to: Some(PlayerRef::Target(0)),
                duration: Duration::Permanent,
            },
        ]),
    ))
}

/// Value Town // Take a Trip to... — a tapped {U}/{R} Town; {4}{U}{R} Sorcery: draw two, 2 damage to each opponent.
pub fn value_town() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { land_types: vec![LandType::Town], ..Default::default() },
        static_abilities: vec![enters_tapped()],
        activated_abilities: vec![tap_add(Color::Blue), tap_add(Color::Red)],
        adventure: Some(Box::new(Adventure {
            name: "Take a Trip to...",
            cost: cost(&[generic(4), u(), r()]),
            card_types: vec![CardType::Sorcery],
            effect: seq(vec![draw(2), dmg(opponents(), n(2))]),
        })),
        ..land("Value Town")
    }
}

/// Temur Elevator — ascend. {G}, {U} or {R}, for 1 life without the city's blessing.
pub fn temur_elevator() -> CardDefinition {
    let tap = |c| {
        let toll = Effect::If {
            cond: Predicate::HasCityBlessing { who: PlayerRef::You },
            then: Box::new(Effect::Noop),
            else_: Box::new(lose(Selector::You, 1)),
        };
        tap_act(free(), seq(vec![mana_of(vec![c]), toll]))
    };
    CardDefinition {
        static_abilities: vec![ascend()],
        activated_abilities: [Color::Green, Color::Blue, Color::Red].map(tap).to_vec(),
        ..land("Temur Elevator")
    }
}

/// Slumbering Waterways — a tapped {G}/{U} land with flying, vigilance and trample, should it ever wake.
pub fn slumbering_waterways() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Vigilance, Keyword::Trample],
        static_abilities: vec![enters_tapped()],
        activated_abilities: vec![tap_add(Color::Green), tap_add(Color::Blue)],
        ..land("Slumbering Waterways")
    }
}

/// Under-Construction Skyscraper — level up {1}. {C}; from level 1 {W}, {B} or {G} too; from level 8 a scry with each.
pub fn under_construction_skyscraper() -> CardDefinition {
    let level = |k| Predicate::SourceHasCountersAtLeast { counter: CounterType::Level, n: k };
    let below_eight = || Predicate::All(vec![level(1), Predicate::Not(Box::new(level(8)))]);
    let mana = [Some(Color::White), Some(Color::Black), Some(Color::Green), None];
    let make = |c: Option<Color>| match c {
        Some(c) => mana_of(vec![c]),
        None => add(ManaPayload::Colorless(n(1))),
    };
    let mut abilities = vec![
        tap_add_colorless(),
        ActivatedAbility { sorcery_speed: true, ..act(cost(&[generic(1)]), put(Selector::This, CounterType::Level, 1)) },
    ];
    abilities.extend(mana[..3].iter().map(|&c| only_if(below_eight(), tap_act(free(), make(c)))));
    let scry = || Effect::Scry { who: PlayerRef::You, amount: n(1) };
    abilities.extend(mana.iter().map(|&c| only_if(level(8), tap_act(free(), seq(vec![make(c), scry()])))));
    CardDefinition { activated_abilities: abilities, ..land("Under-Construction Skyscraper") }
}

/// Fetching Garden — Forest Plains, tapped if it was played from your hand.
pub fn fetching_garden() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { land_types: vec![LandType::Forest, LandType::Plains], ..Default::default() },
        static_abilities: vec![stat(
            "Fetching Garden enters the battlefield tapped if it was played from your hand.",
            StaticEffect::EntersTappedUnless {
                applies_to: Selector::This,
                condition: Predicate::Not(Box::new(Predicate::EntityMatches {
                    what: Selector::This,
                    filter: R::EnteredFromHandThisTurn,
                })),
            },
        )],
        activated_abilities: vec![tap_add(Color::Green), tap_add(Color::White)],
        ..land("Fetching Garden")
    }
}

/// Gobland — a 2/1 Mountain Goblin that is a land drop. It can't block.
pub fn gobland() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Land, CardType::Creature],
        subtypes: Subtypes { land_types: vec![LandType::Mountain], creature_types: vec![C::Goblin], ..Default::default() },
        keywords: vec![Keyword::CantBlock],
        activated_abilities: vec![tap_add(Color::Red)],
        power: 2,
        toughness: 1,
        color_indicator: vec![Color::Red],
        ..land("Gobland")
    }
}

/// Maestros' Totally Safe Hideout — a tapped {U}/{B}/{R} land with land casualty 2.
pub fn maestros_totally_safe_hideout() -> CardDefinition {
    let paid = Effect::SacrificeAndRemember { who: PlayerRef::You, filter: R::Creature.and(R::PowerAtLeast(2)) };
    let casualty = Effect::MayDo {
        description: "Sacrifice a creature with power 2 or greater for a copy of this land?".into(),
        body: Box::new(when(
            control(R::Creature.and(R::PowerAtLeast(2))),
            seq(vec![paid, token_copy_of(PlayerRef::You, n(1), Selector::This)]),
        )),
    };
    CardDefinition {
        as_enters_effect: Some(casualty),
        ..tri_land("Maestros' Totally Safe Hideout", Color::Blue, Color::Black, Color::Red)
    }
}

/// Processing Plant — tapped {W}/{U}/{B}/{C}. Enters: put an opponent's exiled card into their graveyard to untap it, or
/// exile the top card of each opponent's library.
pub fn processing_plant() -> CardDefinition {
    let theirs_in_exile = || Selector::CardsInZone { who: PlayerRef::EachOpponent, zone: Zone::Exile, filter: R::Any };
    let process = shortcut::choose_some_then(
        theirs_in_exile(),
        PlayerRef::You,
        n(1),
        true,
        Effect::Move { what: chosen_one(), to: ZoneDest::Graveyard },
    );
    let more = Effect::ExileTopOfLibrary { who: opponents(), amount: n(1), link_to_source: false, face_down: false };
    CardDefinition {
        subtypes: Subtypes { land_types: vec![LandType::PowerPlant], ..Default::default() },
        static_abilities: vec![enters_tapped()],
        triggered_abilities: vec![etb(seq(vec![
            Effect::ClearLastMoved,
            process,
            Effect::If {
                cond: Predicate::SelectorExists(Selector::LastMoved),
                then: Box::new(Effect::Untap { what: Selector::This, up_to: None }),
                else_: Box::new(more),
            },
        ]))],
        activated_abilities: vec![tap_add(Color::White), tap_add(Color::Blue), tap_add(Color::Black), tap_add_colorless()],
        ..land("Processing Plant")
    }
}

/// The Heron Moon — {C}; {1}, {T} exiles the bottom card of an opponent's library. Opponents' cards exiled count up to
/// thirteen, and then Emrakul comes.
pub fn the_heron_moon() -> CardDefinition {
    let release = || Predicate::SourceHasCountersAtLeast { counter: CounterType::Lore, n: 13 };
    let mut rise = on(
        EventKind::CardExiled,
        EventScope::AnyPlayer,
        seq(vec![
            put(Selector::This, CounterType::Lore, 1),
            when(
                release(),
                seq(vec![
                    Effect::SacrificePermanent { what: Selector::This },
                    Effect::CastRandomCopyFree { filter: named("Emrakul, the Promised End") },
                ]),
            ),
        ]),
    );
    rise.event = rise.event.with_filter(subject(R::OwnedByYou.negate()));
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        triggered_abilities: vec![once_per_batch(rise)],
        activated_abilities: vec![
            tap_add_colorless(),
            tap_act(
                cost(&[generic(1)]),
                target_player(
                    R::OpponentPlayer,
                    Effect::Exile { what: Selector::BottomOfLibrary { who: PlayerRef::Target(0), count: n(1) } },
                ),
            ),
        ],
        ..land("The Heron Moon")
    }
}

/// Wrenn and One — a land planeswalker, loyalty 1. +1: it taps for {G} until your next turn. −1: a Squirrel.
/// −4: an emblem that adds {G} for each creature you control as your precombat main phase begins.
pub fn wrenn_and_one() -> CardDefinition {
    let bloom = on(
        EventKind::StepBegins(TurnStep::PreCombatMain),
        EventScope::YourControl,
        add(ManaPayload::OfColor(Color::Green, how_many(yours(R::Creature)))),
    );
    CardDefinition {
        card_types: vec![CardType::Land, CardType::Planeswalker],
        subtypes: Subtypes { planeswalker_subtypes: vec![PlaneswalkerSubtype::Wrenn], ..Default::default() },
        base_loyalty: 1,
        loyalty_abilities: vec![
            loyalty(
                1,
                Effect::GainActivatedAbility {
                    what: Selector::This,
                    ability: Box::new(tap_add(Color::Green)),
                    duration: Duration::UntilNextTurn,
                },
            ),
            loyalty(-1, mint(n(1), token("Squirrel", 1, 1, vec![Color::Green], vec![C::Squirrel]))),
            loyalty(
                -4,
                Effect::CreateEmblem { who: PlayerRef::You, name: "Wrenn and One".into(), triggered: vec![bloom], statics: vec![] },
            ),
        ],
        color_indicator: vec![Color::Green],
        ..land("Wrenn and One")
    }
}

/// Wowzer, the Aspirational — {C}{W}{U}{B}{R}{G}{S} 10/10. Attacks with everything there is: you win.
pub fn wowzer_the_aspirational() -> CardDefinition {
    use ArtifactSubtype as A;
    let mut all: Vec<Predicate> = [A::Blood, A::Clue, A::Food, A::Map, A::Powerstone, A::Treasure]
        .into_iter()
        .map(|a| control(R::HasArtifactSubtype(a)))
        .collect();
    let you = || PlayerRef::You;
    all.extend([
        Predicate::ValueAtLeast(Value::EnergyOf(you()), n(1)),
        Predicate::IsMonarch { who: you() },
        Predicate::HasCityBlessing { who: you() },
        Predicate::HasInitiative { who: you() },
    ]);
    let mut wins = on_attack(Effect::WinGame { who: you() });
    wins.event = wins.event.with_filter(Predicate::All(all));
    CardDefinition {
        supertypes: vec![Supertype::Legendary, Supertype::Snow],
        triggered_abilities: vec![shortcut::recheck_filter(wins)],
        ..creature(
            "Wowzer, the Aspirational",
            cost(&[colorless(1), w(), u(), b(), r(), g(), snow_mana()]),
            vec![C::Wurm],
            10,
            10,
        )
    }
}

/// Wisedrafter's Will — {U}. Opponents' hands are revealed. Sacrifice it: {U} draws, {U}{U} counters target spell.
pub fn wisedrafters_will() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat("Your opponents play with their hands revealed.", StaticEffect::OpponentsPlayWithHandsRevealed)],
        activated_abilities: vec![
            ActivatedAbility { sac_cost: true, ..act(cost(&[u()]), draw(1)) },
            ActivatedAbility { sac_cost: true, ..act(cost(&[u(), u()]), Effect::CounterSpell { what: tgt(R::IsSpellOnStack) }) },
        ],
        ..enchantment("Wisedrafter's Will", cost(&[u()]))
    }
}

/// Terry Pin, Turboturtle — {2}{U}{R} 4/3 flash, haste. "Activate only as a sorcery" doesn't bind you.
pub fn terry_pin_turboturtle() -> CardDefinition {
    legend(CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Haste],
        static_abilities: vec![stat(
            "You may ignore the words \"Activate only as a sorcery\" while activating abilities.",
            StaticEffect::IgnoreActivateOnlyAsSorcery,
        )],
        ..creature("Terry Pin, Turboturtle", cost(&[generic(2), u(), r()]), vec![C::Turtle, C::Athlete], 4, 3)
    })
}

/// Subgoyf — {1}{U}. As big as the noncreature subtypes in all graveyards, and one tougher.
pub fn subgoyf() -> CardDefinition {
    let types = || Value::NoncreatureSubtypesInAllGraveyards;
    also(
        CardType::Artifact,
        CardDefinition {
            static_abilities: vec![stat(
                "Its power is the number of different subtypes other than creature types among cards in all graveyards and its toughness is that number plus 1.",
                StaticEffect::SelfBasePtFromValue { power: types(), toughness: Value::Sum(vec![types(), n(1)]) },
            )],
            ..creature("Subgoyf", cost(&[generic(1), u()]), vec![C::Lhurgoyf], 0, 1)
        },
    )
}

/// Sliver of Hope — {3}{W} 3/3. Your attacking Slivers can't be hurt.
pub fn sliver_of_hope() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Slivers you control have hope. (Prevent all damage that would be dealt to attacking creatures with hope.)",
            StaticEffect::GrantKeyword {
                applies_to: each(yours(kind(C::Sliver)).and(R::IsAttacking)),
                keyword: Keyword::PreventDamageFromMatching(arc(R::Any)),
            },
        )],
        ..creature("Sliver of Hope", cost(&[generic(3), w()]), vec![C::Sliver], 3, 3)
    }
}

/// Pinchy McStingbutt — {2}{B} 1/3 deathtouch. Its combat damage to a player conjures a random sting into your hand.
pub fn pinchy_mcstingbutt() -> CardDefinition {
    let stings = book(&["Death of a Thousand Stings", "Lethal Sting", "Stinging Shot"]);
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![on_combat_damage(conjures(Conjured::RandomFrom(stings), n(1), to_your_hand()))],
        ..creature("Pinchy McStingbutt", cost(&[generic(2), b()]), vec![C::Scorpion], 1, 3)
    }
}

/// Penumbra Umbra — {1}{G} Aura, umbra armor. When it goes to a graveyard, a black copy of what it enchanted.
pub fn penumbra_umbra() -> CardDefinition {
    let copy = Effect::CreateTokenCopyOf {
        who: PlayerRef::You,
        count: n(1),
        source: Selector::AttachedTo(arc(Selector::This)),
        extra_creature_types: vec![],
        extra_card_types: vec![],
        override_pt: None,
        override_colors: Some(vec![Color::Black]),
        enters_tapped: false,
        non_legendary: false,
        legendary: false,
        extra_keywords: vec![],
        no_mana_cost: false,
        enters_with_counters: None,
        remove_keywords: vec![],
    };
    CardDefinition {
        keywords: vec![Keyword::UmbraArmor],
        triggered_abilities: vec![on(EventKind::PermanentDied, EventScope::SelfSource, copy)],
        ..aura("Penumbra Umbra", cost(&[generic(1), g()]), yours(R::Creature), EquipBonus::default())
    }
}

/// New Master of Arms — {2}{W} 2/2 first strike. Tapped blockers deal no combat damage; {1}{W} taps one of its own.
pub fn new_master_of_arms() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        static_abilities: vec![stat(
            "Prevent all combat damage that would be dealt by blocking creatures that are tapped.",
            StaticEffect::GrantKeyword {
                applies_to: each(R::Creature.and(R::IsBlocking).and(R::Tapped)),
                keyword: Keyword::CombatDamageItDealsPrevented,
            },
        )],
        activated_abilities: vec![act(
            cost(&[generic(1), w()]),
            Effect::Tap { what: tgt(R::Creature.and(R::BlockingOrBlockedBySource).and(R::IsBlocking)) },
        )],
        ..creature("New Master of Arms", cost(&[generic(2), w()]), vec![C::Human, C::Soldier], 2, 2)
    }
}

/// Magus of the Chains — {1}{B} 2/2, Chains of Mephistopheles on legs.
pub fn magus_of_the_chains() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "A draw other than the first of a player's own draw step is a discard, then a draw; with nothing to discard, a mill.",
            StaticEffect::ChainsOfMephistopheles,
        )],
        ..creature("Magus of the Chains", cost(&[generic(1), b()]), vec![C::Human, C::Wizard], 2, 2)
    }
}

/// Luxior, Ignited — {4} Equipment planeswalker, loyalty 1. +1/+1 for each counter on it. +1: attach it to up to one of
/// your creatures. −2: its bearer gets +2/+2 and double strike.
pub fn luxior_ignited() -> CardDefinition {
    let bearer = || Selector::AttachedTo(arc(Selector::This));
    legend(CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Planeswalker],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Equipment], ..Default::default() },
        base_loyalty: 1,
        equipped_bonus: Some(EquipBonus {
            scale: Some(crate::card::EquipScale {
                per_power: 1,
                per_toughness: 1,
                count_self_counters: Some(CounterType::Loyalty),
                ..Default::default()
            }),
            ..Default::default()
        }),
        loyalty_abilities: vec![
            loyalty(1, up_to(1, yours(R::Creature), Effect::Attach { what: Selector::This, to: Selector::Target(0) })),
            loyalty(-2, seq(vec![pump(bearer(), 2, 2), grant_eot(bearer(), Keyword::DoubleStrike)])),
        ],
        ..card("Luxior, Ignited", cost(&[generic(4)]), CardType::Artifact, Effect::Noop)
    })
}

/// Jund 'Em Out — {B}{R}{G} Sorcery, retrace. A free copy of one of six Jund cards at random.
pub fn jund_em_out() -> CardDefinition {
    let cards = ["Abrupt Decay", "Blightning", "Bloodbraid Elf", "Lightning Bolt", "Liliana of the Veil", "Tarmogoyf"];
    CardDefinition {
        keywords: vec![Keyword::Retrace],
        ..sorcery("Jund 'Em Out", cost(&[b(), r(), g()]), Effect::CastRandomCopyFree { filter: one_of(&cards) })
    }
}

/// Who's That Praetor? — {6} Sorcery. A token of one of six praetors at random.
pub fn whos_that_praetor() -> CardDefinition {
    let praetors = [
        "Elesh Norn, Mother of Machines",
        "Jin-Gitaxias, Progress Tyrant",
        "Sheoldred, the Apocalypse",
        "Urabrask, Heretic Praetor",
        "Vorinclex, Monstrous Raider",
        "Ebon Praetor",
    ];
    sorcery("Who's That Praetor?", cost(&[generic(6)]), Effect::TokenOfRandomCard { filter: one_of(&praetors) })
}

/// Indicate — {0} Sorcery. Target permanent. That is all.
pub fn indicate() -> CardDefinition {
    sorcery("Indicate", free(), pump(tgt(R::Permanent), 0, 0))
}

/// Can't Quite Recall — {U} Instant. Target player draws three cards. (It can't start in a deck; no format has it.)
pub fn cant_quite_recall() -> CardDefinition {
    instant("Can't Quite Recall", cost(&[u()]), Effect::Draw { who: tgt(R::Player), amount: n(3) })
}

/// Halving Season — {4}{B}. Opponents' tokens and counters are halved, rounded down.
pub fn halving_season() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Opponents create half as many tokens and put half as many counters, rounded down.",
            StaticEffect::OpponentsTokensAndCountersHalved,
        )],
        ..enchantment("Halving Season", cost(&[generic(4), b()]))
    }
}

/// Gunk — a colorless sorcery with no mana cost and cycling {4}, which Fludge shuffles into libraries.
pub fn gunk() -> CardDefinition {
    CardDefinition {
        no_mana_cost: true,
        keywords: vec![Keyword::Cycling(cost(&[generic(4)]))],
        ..sorcery("Gunk", free(), Effect::Noop)
    }
}

/// Fludge, Gunk Guardian — {3}{B}{G} 5/5. It or another Slug, Ooze, Fungus or Mutant enters under your control: each
/// opponent shuffles in three Gunk.
pub fn fludge_gunk_guardian() -> CardDefinition {
    let sludge = kind(C::Slug).or(kind(C::Ooze)).or(kind(C::Fungus)).or(kind(C::Mutant));
    let gunk = Effect::Conjure(Box::new(crate::effect::Conjure {
        who: PlayerRef::EachOpponent,
        what: Conjured::Named(book(&["Gunk"])),
        count: n(3),
        to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Shuffled },
    }));
    legend(CardDefinition {
        triggered_abilities: vec![enters_yours(R::IsSource.or(sludge), gunk)],
        ..creature("Fludge, Gunk Guardian", cost(&[generic(3), b(), g()]), vec![C::Slug, C::Ooze], 5, 5)
    })
}

/// Flavor Disaster — {4}{G} 4/3 reach. Enters or turned up: target creature gets +X/+X, X its power. Negamorph {1}{G}.
pub fn flavor_disaster() -> CardDefinition {
    let power = || Value::PowerOf(arc(Selector::This));
    let roar = || pump_by(tgt(R::Creature), power(), power());
    also(
        CardType::Enchantment,
        CardDefinition {
            keywords: vec![Keyword::Reach, Keyword::Morph(cost(&[generic(1), g()]))],
            turned_face_up_counters: Some((CounterType::MinusOneMinusOne, 1)),
            triggered_abilities: vec![etb(roar()), turned_up(roar())],
            ..creature("Flavor Disaster", cost(&[generic(4), g()]), vec![C::Elemental, C::Pirate], 4, 3)
        },
    )
}

/// Chea, Friend to Maybe Too Many — {1}{W}{B}{G} 2/4. Familiars have flash; {T}: {G} for each, and that much life lost.
pub fn chea_friend_to_maybe_too_many() -> CardDefinition {
    let familiar = || {
        use C::*;
        [Bat, Bird, Cat, Dragon, Faerie, Fox, Frog, Imp, Lizard, Spider]
            .into_iter()
            .map(kind)
            .fold(R::Creature.and(R::NameContains("Familiar".into())), R::or)
    };
    let friends = || how_many(yours(familiar()));
    legend(CardDefinition {
        static_abilities: vec![stat("Familiar spells you cast have flash.", StaticEffect::ControllerSpellsHaveFlash { filter: familiar() })],
        activated_abilities: vec![tap_act(
            free(),
            seq(vec![
                add(ManaPayload::OfColor(Color::Green, friends())),
                Effect::LoseLife { who: opponents(), amount: friends() },
            ]),
        )],
        ..creature("Chea, Friend to Maybe Too Many", cost(&[generic(1), w(), b(), g()]), vec![C::Human, C::Wizard], 2, 4)
    })
}

/// Catch of the Day — {5}{U}. As it enters choose a keyword, an attack trigger and a size.
pub fn catch_of_the_day() -> CardDefinition {
    let trigger = |effect| Effect::GrantTriggeredAbility {
        what: Selector::This,
        trigger: Box::new(on_attack(effect)),
        duration: Duration::Permanent,
    };
    let size = |p, t| Effect::SetBasePT { what: Selector::This, power: n(p), toughness: n(t), duration: Duration::Permanent };
    let prey = || tgt(theirs(R::Creature));
    CardDefinition {
        as_enters_effect: Some(seq(vec![
            your_choice_of([
                ("Vigilance", keep(Keyword::Vigilance)),
                ("Ward {3}", keep(Keyword::Ward(WardCost::Mana(cost(&[generic(3)]))))),
                ("Islandwalk", keep(Keyword::Landwalk(LandType::Island))),
            ]),
            your_choice_of([
                ("Tap target creature an opponent controls", trigger(Effect::Tap { what: prey() })),
                ("Goad target creature an opponent controls", trigger(Effect::Goad { what: prey() })),
                ("Scry 2", trigger(Effect::Scry { who: PlayerRef::You, amount: n(2) })),
            ]),
            your_choice_of([("6/2", size(6, 2)), ("4/4", size(4, 4)), ("2/6", size(2, 6))]),
        ])),
        ..creature("Catch of the Day", cost(&[generic(5), u()]), vec![C::Serpent], 0, 0)
    }
}

/// Bolshack Dragon — {5}{R} 6/6 double strike. Attacking, +1/+0 for each red card in your graveyard.
pub fn bolshack_dragon() -> CardDefinition {
    let embers = Value::count(Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: color(Color::Red) });
    CardDefinition {
        keywords: vec![Keyword::DoubleStrike],
        static_abilities: vec![stat(
            "While attacking, this creature gets +1/+0 for each red card in your graveyard.",
            StaticEffect::WhileCondition {
                condition: Predicate::EntityMatches { what: Selector::This, filter: R::IsAttacking },
                inner: Box::new(StaticEffect::PumpSelfByValue { amount: embers, per_power: 1, per_toughness: 0 }),
            },
        )],
        ..creature("Bolshack Dragon", cost(&[generic(5), r()]), vec![C::Dragon], 6, 6)
    }
}

/// Avacyn's Collar, the Symbol of Her Church — {1}{W}. Its bearer can't attack, block, transform or be activated.
/// Shackle {3}: attach it to a creature you don't control.
pub fn avacyns_collar_the_symbol_of_her_church() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Equipped creature can't transform.",
            StaticEffect::CantTransform { filter: R::Creature.and(R::IsHostOfSource) },
        )],
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            ..act(
                cost(&[generic(3)]),
                Effect::Attach { what: Selector::This, to: tgt(R::Creature.and(R::ControlledByYou.negate())) },
            )
        }],
        ..equipment(
            "Avacyn's Collar, the Symbol of Her Church",
            cost(&[generic(1), w()]),
            EquipBonus {
                keywords: vec![Keyword::CantAttack, Keyword::CantBlock, Keyword::CantActivateAbilities],
                ..Default::default()
            },
        )
    }
}

/// Anax and Cymede & Kynaios and Tiro — {1}{R}{G}{W}{U} 3/8 first strike, vigilance. Heroic: a card; everyone may drop a
/// land, and each opponent who doesn't draws.
pub fn anax_and_cymede_and_kynaios_and_tiro() -> CardDefinition {
    let drop = || Effect::PutFromHandOntoBattlefield {
        who: PlayerRef::You,
        filter: R::Land,
        count: n(1),
        tapped: false,
        haste: false,
        sacrifice_eot: false,
        return_eot: false,
        then: None,
    };
    let theirs = seq(vec![
        Effect::ClearLastMoved,
        drop(),
        Effect::If {
            cond: Predicate::SelectorExists(Selector::LastMoved),
            then: Box::new(Effect::Noop),
            else_: Box::new(draw(1)),
        },
    ]);
    legend(CardDefinition {
        keywords: vec![Keyword::FirstStrike, Keyword::Vigilance],
        triggered_abilities: vec![heroic(seq(vec![
            draw(1),
            drop(),
            Effect::EachPlayerDoes { who: PlayerRef::EachOpponent, body: Box::new(theirs) },
        ]))],
        ..creature(
            "Anax and Cymede & Kynaios and Tiro",
            cost(&[generic(1), r(), g(), w(), u()]),
            vec![C::Human, C::Soldier],
            3,
            8,
        )
    })
}

/// Hish of the Snake Cult — {2}{B}{G}{U} 2/5. Your Nagas and Serpents are Snakes; your Snakes have daunt, deathtouch and
/// poisonous 2.
pub fn hish_of_the_snake_cult() -> CardDefinition {
    let snakes = [Keyword::CantBeBlockedByPowerAtMost(2), Keyword::Deathtouch, Keyword::Poisonous(2)];
    let mut statics = vec![stat(
        "Nagas and Serpents you control are Snakes.",
        StaticEffect::AddCreatureTypeToMatching {
            applies_to: each(yours(kind(C::Naga).or(kind(C::Serpent)))),
            creature_type: C::Snake,
        },
    )];
    statics.extend(snakes.map(|keyword| {
        stat(
            "Snakes you control have daunt, deathtouch, and poisonous 2.",
            StaticEffect::GrantKeyword { applies_to: each(yours(kind(C::Snake))), keyword },
        )
    }));
    legend(CardDefinition {
        static_abilities: statics,
        ..creature("Hish of the Snake Cult", cost(&[generic(2), b(), g(), u()]), vec![C::Snake], 2, 5)
    })
}

/// Mothers Yamazaki — {2}{R}{W} 2/2, partner with itself. While you control exactly two of them the legend rule spares
/// them, and your Samurai get +2/+2 and vigilance and haste.
pub fn mothers_yamazaki() -> CardDefinition {
    let me = || named("Mothers Yamazaki");
    let both = || Predicate::ValueEquals(how_many(yours(me())), n(2));
    let while_two = |description, inner| stat(description, StaticEffect::WhileCondition { condition: both(), inner: Box::new(inner) });
    let samurai = || each(yours(kind(C::Samurai)));
    legend(CardDefinition {
        keywords: vec![Keyword::PartnerWith("Mothers Yamazaki".into())],
        triggered_abilities: vec![shortcut::partner_with_search("Mothers Yamazaki")],
        static_abilities: vec![
            while_two("The legend rule doesn't apply to the two of them.", StaticEffect::LegendRuleDoesntApplyToYourMatching(me())),
            while_two(
                "Samurai you control get +2/+2.",
                StaticEffect::PumpPT { applies_to: samurai(), power: 2, toughness: 2 },
            ),
            while_two(
                "Samurai you control have vigilance.",
                StaticEffect::GrantKeyword { applies_to: samurai(), keyword: Keyword::Vigilance },
            ),
            while_two(
                "Samurai you control have haste.",
                StaticEffect::GrantKeyword { applies_to: samurai(), keyword: Keyword::Haste },
            ),
        ],
        ..creature("Mothers Yamazaki", cost(&[generic(2), r(), w()]), vec![C::Human, C::Samurai], 2, 2)
    })
}

/// Questing Cosplayer — {1}{G} 1/1. Enters: a Questing Role on target creature, with everything Questing Beast has.
pub fn questing_cosplayer() -> CardDefinition {
    let mut bite = on_combat_damage(Effect::DealDamage {
        to: tgt(R::Planeswalker.and(R::ControlledByTriggerPlayer)),
        amount: Value::TriggerEventAmount,
    });
    bite.event = bite.event.with_filter(Predicate::PlayerIsOpponent { who: PlayerRef::TriggerEventPlayer });
    let role = TokenDefinition {
        name: "Questing".into(),
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Aura, EnchantmentSubtype::Role], ..Default::default() },
        equipped_bonus: Some(EquipBonus {
            keywords: vec![Keyword::Vigilance, Keyword::Deathtouch, Keyword::Haste, Keyword::CantBeBlockedByPowerAtMost(2)],
            triggered_abilities: vec![bite],
            ..Default::default()
        }),
        static_abilities: vec![stat(
            "Combat damage that would be dealt by creatures you control can't be prevented.",
            StaticEffect::ControllerCreaturesCombatDamageCantBePrevented,
        )],
        ..Default::default()
    };
    CardDefinition {
        triggered_abilities: vec![etb(Effect::CreateTokenAttachedTo { target: tgt(R::Creature), definition: arc(role) })],
        ..creature("Questing Cosplayer", cost(&[generic(1), g()]), vec![C::Human, C::Bard], 1, 1)
    }
}

/// Alberix, the Trade Planet — {2}{U}{U} World Enchantment. Five resources from your library; each of your precombat
/// mains, a card for two of them, or one more.
pub fn alberix_the_trade_planet() -> CardDefinition {
    let resource = |k| Effect::ExileTopOfLibrary { who: Selector::You, amount: n(k), link_to_source: true, face_down: false };
    let take = shortcut::choose_some_then(
        exiled_with_this(R::Any),
        PlayerRef::You,
        n(2),
        false,
        Effect::Move { what: chosen_one(), to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) },
    );
    let trade = when(
        Predicate::ValueAtLeast(Value::HandSizeOf(PlayerRef::You), n(1)),
        seq(vec![Effect::Discard { who: Selector::You, amount: n(1), random: false }, take]),
    );
    CardDefinition {
        supertypes: vec![Supertype::World],
        triggered_abilities: vec![
            etb(resource(5)),
            on(
                EventKind::StepBegins(TurnStep::PreCombatMain),
                EventScope::YourControl,
                Effect::ChooseMode(vec![trade, resource(1)]),
            ),
        ],
        ..enchantment("Alberix, the Trade Planet", cost(&[generic(2), u(), u()]))
    }
}

/// Liliana's Other Contract // Liliana's Undead Minion — {4}{B}. Enters: draw three, lose 3. A lost game turns it over
/// instead: a planeswalker (5) under which you can't lose. +1: each opponent loses 1. −4: destroy target creature.
pub fn lilianas_other_contract() -> CardDefinition {
    let minion = legend(CardDefinition {
        card_types: vec![CardType::Planeswalker],
        base_loyalty: 5,
        static_abilities: vec![stat("You can't lose the game.", StaticEffect::ControllerCantLose)],
        loyalty_abilities: vec![loyalty(1, lose(opponents(), 1)), loyalty(-4, destroy(tgt(R::Creature)))],
        ..card("Liliana's Undead Minion", free(), CardType::Planeswalker, Effect::Noop)
    });
    CardDefinition {
        static_abilities: vec![stat(
            "If you would lose the game, instead exile this, then return it transformed.",
            StaticEffect::ReplaceControllerLossWithTransformSelf,
        )],
        triggered_abilities: vec![etb(seq(vec![draw(3), lose(Selector::You, 3)]))],
        back_face: Some(Box::new(minion)),
        ..enchantment("Liliana's Other Contract", cost(&[generic(4), b()]))
    }
}

/// Plain Walker — {2}{W} 2/3 plainswalk and planeswalkerwalk. Its combat damage to a player or planeswalker planeswalks.
pub fn plain_walker() -> CardDefinition {
    let away = || Effect::Planeswalk { who: PlayerRef::You };
    CardDefinition {
        keywords: vec![
            Keyword::Landwalk(LandType::Plains),
            Keyword::CantBeBlockedIfDefenderControls(arc(R::Planeswalker)),
        ],
        triggered_abilities: vec![
            on_combat_damage(away()),
            on(EventKind::DealsCombatDamageToPlaneswalker, EventScope::SelfSource, away()),
        ],
        ..creature("Plain Walker", cost(&[generic(2), w()]), vec![C::Kithkin, C::Rogue], 2, 3)
    }
}

/// Arcanum Things — {1}{W} Equipment: flying. Equip {2}. Equipment swap {2}{W}: trade places with an Equipment card in
/// your hand, which takes over its creature.
pub fn arcanum_things() -> CardDefinition {
    let bearer = || Selector::AttachedTo(arc(Selector::This));
    let swap = choose_in_hand(R::HasArtifactSubtype(ArtifactSubtype::Equipment), |it| {
        seq(vec![
            Effect::Move { what: it.clone(), to: onto_yours(false) },
            Effect::Attach { what: it, to: bearer() },
            Effect::Move { what: Selector::This, to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) },
        ])
    });
    let here = Predicate::EntityMatches { what: Selector::This, filter: R::OnBattlefield.and(R::OwnedByYou) };
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        // CR 701.12a: all of the exchange or none of it.
        activated_abilities: vec![act(cost(&[generic(2), w()]), when(here, swap))],
        ..equipment(
            "Arcanum Things",
            cost(&[generic(1), w()]),
            EquipBonus { keywords: vec![Keyword::Flying], ..Default::default() },
        )
    }
}

/// Night of the Flying Merfolk — {2}{U} Saga told at bedtime: its lore counters come at your end step. I: two 1/1 blue
/// Merfolk. II: a flying counter on each tapped creature of yours. III: a card for each that hit a player this turn.
pub fn night_of_the_flying_merfolk() -> CardDefinition {
    let hitters = yours(R::Creature.and(R::CombatDamagedAPlayerThisTurn));
    let fly = Effect::AddKeywordCounter { what: each(yours(R::Creature).and(R::Tapped)), keyword: Keyword::Flying, amount: n(1) };
    CardDefinition {
        keywords: vec![Keyword::BedtimeStory],
        ..saga(
            "Night of the Flying Merfolk",
            cost(&[generic(2), u()]),
            vec![
                (1, mint(n(2), token("Merfolk", 1, 1, vec![Color::Blue], vec![C::Merfolk]))),
                (2, fly),
                (3, draw_by(how_many(hitters))),
            ],
        )
    }
}

/// A Girl and Her Dogs — {4}{W} 3/3. Enters and at your upkeep: a 1/1 white legendary Dog, named for you. Attacking, +1/+1
/// for each legendary creature you control.
pub fn a_girl_and_her_dogs() -> CardDefinition {
    let puppy = |name: &&str| {
        let mut dog = token(name, 1, 1, vec![Color::White], vec![C::Dog]);
        dog.supertypes = vec![Supertype::Legendary];
        mint(n(1), dog)
    };
    let names = ["Biscuit", "Bramble", "Clover", "Domino", "Juniper", "Maple", "Pepper", "Pickle", "Rufus", "Sprocket", "Waffles", "Ziggy"];
    let adopt = || Effect::ChooseModeAtRandom(names.iter().map(puppy).collect());
    let pack = || how_many(yours(R::Creature.and(R::HasSupertype(Supertype::Legendary))));
    CardDefinition {
        triggered_abilities: vec![etb(adopt()), upkeep(adopt()), on_attack(pump_by(Selector::This, pack(), pack()))],
        ..creature("A Girl and Her Dogs", cost(&[generic(4), w()]), vec![C::Human], 3, 3)
    }
}
