//! The Unknown Event's playtest spells, artifacts, enchantments and lands. Tests in `tests/recent_b/unknown_event.rs`.

use super::alchemy_kit::{legend, saga};
use super::cmdr_kit::{
    act, arc, card, control, destroy, dmg, each, equipment, gain, grant_eot, grow, kind, may, mint, n, named, on,
    on_self, put, seq, subject, tap_act, tgt, theirs, token, up_to, upkeep, when, yours,
};
use super::playtest_kit::*;
use super::unknown_event_a::{enters_or_attacks, random_token};
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EquipBonus, EventKind, EventScope, Keyword,
    LandType, Predicate, SelectionRequirement as R, SplitCard, SplitHalf, Subtypes, Supertype, 
};
use crate::effect::shortcut::{self, etb};
use crate::effect::{DelayedTriggerKind, Effect, LibraryPosition, ManaPayload, PlayerRef, Selector, Value, ZoneDest};
use crate::mana::{Color, ManaCost, ManaSymbol, b, cost, g, generic, r, u, w};
use crate::sets::{enters_tapped, tap_add};
use crabomination_base::tokens::{food_token};

fn enchantment(name: &'static str, mana: ManaCost) -> CardDefinition {
    card(name, mana, CardType::Enchantment, Effect::Noop)
}

fn artifact(name: &'static str, mana: ManaCost) -> CardDefinition {
    card(name, mana, CardType::Artifact, Effect::Noop)
}

fn vehicle(name: &'static str, mana: ManaCost, power: i32, toughness: i32, crew: u32) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        keywords: vec![Keyword::Crew(crew)],
        power,
        toughness,
        ..artifact(name, mana)
    }
}

/// The ten color pairs, in guild order.
const GUILDS: [(&str, Color, Color); 10] = [
    ("Azorius", Color::White, Color::Blue),
    ("Dimir", Color::Blue, Color::Black),
    ("Rakdos", Color::Black, Color::Red),
    ("Gruul", Color::Red, Color::Green),
    ("Selesnya", Color::Green, Color::White),
    ("Orzhov", Color::White, Color::Black),
    ("Izzet", Color::Blue, Color::Red),
    ("Golgari", Color::Black, Color::Green),
    ("Boros", Color::Red, Color::White),
    ("Simic", Color::Green, Color::Blue),
];

/// Fear // Loathing — {B} Sorcery: a creature gains fear, draw. {1}{B} Sorcery: each player loses 2, draw. Fuse.
pub fn fear_loathing() -> CardDefinition {
    let loathing = seq(vec![super::cmdr_kit::lose(super::cmdr_kit::player(PlayerRef::EachPlayer), 2), draw(1)]);
    CardDefinition {
        split: Some(Box::new(SplitCard {
            right: SplitHalf { cost: cost(&[generic(1), b()]), card_types: vec![CardType::Sorcery], effect: loathing },
            fuse: true,
            aftermath: false,
        })),
        ..sorcery("Fear (split card) // Loathing", cost(&[b()]), seq(vec![grant_eot(tgt(R::Creature), Keyword::Fear), draw(1)]))
    }
}

/// Chic // Ago — {1}{U}: a +1/+1 counter and hexproof, and a card if the name is sophisticated (fifteen letters). {3}{U}: a creature on
/// top of its library. Fuse.
pub fn chic_ago() -> CardDefinition {
    let chic = seq(vec![
        grow(tgt(R::Creature), 1),
        grant_eot(Selector::Target(0), Keyword::Hexproof),
        when(Predicate::EntityMatches { what: Selector::Target(0), filter: R::NameLettersAtLeast(15) }, draw(1)),
    ]);
    let ago = Effect::Move {
        what: tgt(R::Creature),
        to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Top },
    };
    CardDefinition {
        split: Some(Box::new(SplitCard {
            right: SplitHalf { cost: cost(&[generic(3), u()]), card_types: vec![CardType::Instant], effect: ago },
            fuse: true,
            aftermath: false,
        })),
        ..instant("Chic // Ago", cost(&[generic(1), u()]), chic)
    }
}

/// Investi-Gate — {3}{G} Sorcery. Copies of two guilds' Guildgates, and a Clue.
pub fn investi_gate() -> CardDefinition {
    let gate = |k: usize| random_token(&[&format!("{} Guildgate", GUILDS[k].0)]);
    let others = |k: usize| (0..GUILDS.len()).filter(|&j| j != k).map(|j| (GUILDS[j].0, gate(j))).collect();
    let pair = choose_among((0..GUILDS.len()).map(|k| (GUILDS[k].0, seq(vec![gate(k), choose_among(others(k))]))).collect());
    sorcery("Investi-Gate", cost(&[generic(3), g()]), seq(vec![pair, shortcut::investigate(1)]))
}

/// Guild Pact — {0} Instant. One mana of each of two colors now; the same again next upkeep, or you lose the game.
pub fn guild_pact() -> CardDefinition {
    let pact = |a: Color, c: Color| {
        let due = Effect::PayOrLoseGame { mana_cost: cost(&[ManaSymbol::Colored(a), ManaSymbol::Colored(c)]), life_cost: 0 };
        seq(vec![
            super::cmdr_kit::mana_of(vec![a, c]),
            Effect::DelayUntil { kind: DelayedTriggerKind::YourNextUpkeep, body: Box::new(due) },
        ])
    };
    instant("Guild Pact", cost(&[]), choose_among(GUILDS.iter().map(|&(guild, a, c)| (guild, pact(a, c))).collect()))
}

/// Brutal Command — {2}{R}{R} Instant. Two of: a Gingerbrute, a Brute Suit, The Brute on a creature of yours, a free Brute Strength.
pub fn brutal_command() -> CardDefinition {
    let the_brute = seq(vec![
        random_token(&["The Brute"]),
        shortcut::choose_one_then(
            each(yours(R::Creature)),
            PlayerRef::You,
            Effect::Attach { what: Selector::LastCreatedToken, to: shortcut::chosen_one() },
        ),
    ]);
    instant(
        "Brutal Command",
        cost(&[generic(2), r(), r()]),
        Effect::ChooseModesCast {
            modes: vec![
                random_token(&["Gingerbrute"]),
                random_token(&["Brute Suit"]),
                the_brute,
                Effect::CastRandomCopyFree { filter: named("Brute Strength") },
            ],
            min: 2,
            max: 2,
            allow_repeats: false,
        },
    )
}

/// Drive to Work — {W} Instant. Flicker a creature or Vehicle until the next end step; a story about it is worth 3 life.
pub fn drive_to_work() -> CardDefinition {
    let commuter = R::Creature.or(R::HasArtifactSubtype(ArtifactSubtype::Vehicle));
    let back = Effect::ExileReturnToOwnerNextEndStep { what: tgt(commuter), tapped: false };
    instant("Drive to Work", cost(&[w()]), seq(vec![back, may("Share a story about that card to gain 3 life?", gain(3))]))
}

/// At Least It's a Dry Heat — {3}{R} Instant. 1,000,000 unpreventable damage to target creature.
pub fn at_least_its_a_dry_heat() -> CardDefinition {
    instant(
        "At Least It's a Dry Heat",
        cost(&[generic(3), r()]),
        Effect::DamageCantBePrevented { body: Box::new(dmg(tgt(R::Creature), n(1_000_000))) },
    )
}

/// Would You Have Done the Same? — {B} Instant, with a creature of your own out. Destroy a creature; its controller may put an Arrest on
/// one of yours.
pub fn would_you_have_done_the_same() -> CardDefinition {
    let them = || PlayerRef::ControllerOf(arc(Selector::Target(0)));
    let arrest = seq(vec![
        random_token(&["Arrest"]),
        shortcut::choose_one_then(
            each(theirs(R::Creature)),
            PlayerRef::You,
            Effect::Attach { what: Selector::LastCreatedToken, to: shortcut::chosen_one() },
        ),
    ]);
    CardDefinition {
        cast_condition: Some(control(R::Creature)),
        ..instant(
            "Would You Have Done the Same?",
            cost(&[b()]),
            seq(vec![
                destroy(tgt(R::Creature)),
                Effect::MayDoBy {
                    who: them(),
                    description: "Create an Arrest token attached to a creature that player controls?".into(),
                    body: Box::new(Effect::AsPlayer { who: them(), body: Box::new(arrest) }),
                },
            ]),
        )
    }
}

/// Mysterious Confluence — {5} Instant. A free copy of one of the ten Confluences at random.
pub fn mysterious_confluence() -> CardDefinition {
    let names = [
        "Righteous Confluence",
        "Mystic Confluence",
        "Wretched Confluence",
        "Fiery Confluence",
        "Verdant Confluence",
        "Brokers Confluence",
        "Cabaretti Confluence",
        "Maestros Confluence",
        "Obscura Confluence",
        "Riveteers Confluence",
    ];
    instant("Mysterious Confluence", cost(&[generic(5)]), Effect::CastRandomCopyFree { filter: one_of(&names) })
}

/// That's No Moonmist — {1}{G} Instant. Artifacts and Phyrexian creatures turn to their backs; only Phyrexians deal combat damage.
pub fn thats_no_moonmist() -> CardDefinition {
    let turns = R::Artifact.or(R::Creature.and(kind(C::Phyrexian))).and(R::HasBackFace).and(R::IsTransformed.negate());
    instant(
        "That's No Moonmist",
        cost(&[generic(1), g()]),
        seq(vec![
            Effect::Transform { what: each(turns) },
            Effect::PreventAllCombatDamageByMatchingThisTurn { filter: R::Creature.and(kind(C::Phyrexian).negate()) },
        ]),
    )
}

/// 17-Year Cicadas — {7}{W} Sorcery. Ten 1/1 flying Insects, then exile it with seventeen time counters. Suspend 17—{0}; each spell you
/// cast takes a counter off it.
pub fn seventeen_year_cicadas() -> CardDefinition {
    let mut insect = token("Insect", 1, 1, vec![Color::White], vec![C::Insect]);
    insect.keywords = vec![Keyword::Flying];
    let mut buzz = on(EventKind::SpellCast, EventScope::YourControl, Effect::RemoveTimeCounterFromSuspendedSource);
    buzz.event = buzz.event.while_suspended();
    CardDefinition {
        keywords: vec![Keyword::Suspend(17, cost(&[]))],
        triggered_abilities: vec![buzz],
        ..sorcery("17-Year Cicadas", cost(&[generic(7), w()]), seq(vec![mint(n(10), insect), Effect::ExileSelfSuspended]))
    }
}

/// Another Night in Vegas — {2}{B}{B}. Each upkeep a new one: a creature card back to hand; a tutor to the top; 2 life a spell this turn;
/// or two Foods at dawn, and out.
pub fn another_night_in_vegas() -> CardDefinition {
    let wake = Effect::Move { what: tgt(R::Creature.and(R::InGraveyard)), to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) };
    let line = Effect::Search {
        who: PlayerRef::You,
        filter: R::Any,
        to: ZoneDest::Library { who: PlayerRef::You, pos: LibraryPosition::Top },
    };
    CardDefinition {
        triggered_abilities: vec![upkeep(Effect::ChooseUnchosenMode {
            modes: vec![
                wake,
                line,
                Effect::OnEachSpellCastThisTurn { body: Box::new(gain(2)) },
                seq(vec![mint(n(2), food_token()), Effect::SacrificeSource]),
            ],
        })],
        ..enchantment("Another Night in Vegas", cost(&[generic(2), b(), b()]))
    }
}

/// Out of Town — {W}. Exile an opponent's creature until this leaves; a Town of its owner's brings it home.
pub fn out_of_town() -> CardDefinition {
    let mut home = on(EventKind::EntersBattlefield, EventScope::AnyPlayer, Effect::SacrificeSource);
    home.event = home.event.with_filter(both(
        subject(R::HasLandType(LandType::Town)),
        Predicate::SamePlayer(
            PlayerRef::ControllerOf(arc(Selector::TriggerSource)),
            PlayerRef::OwnerOf(arc(Selector::CardExiledWithSource)),
        ),
    ));
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::ExileUntilSourceLeaves {
                what: tgt(theirs(R::Creature)),
                return_to: crate::card::ExileReturnZone::Battlefield,
            }),
            home,
        ],
        ..enchantment("Out of Town", cost(&[w()]))
    }
}

/// Zimone's Homework — {G}{U}. Each end step your life total is graded: a pizza-slicer's number is a Food, a Fibonacci number a growing
/// Fractal family, a square three counters on each of your square creatures.
pub fn zimones_homework() -> CardDefinition {
    /// Life totals past this are out of the exercise.
    const LAST: i32 = 5_000;
    let life = || Value::LifeOf(PlayerRef::You);
    let one_of_them =
        |terms: Vec<i32>| Predicate::Any(terms.into_iter().map(|k| Predicate::ValueEquals(life(), n(k))).collect());
    let slices = (0..).map(|k| (k * k + k + 2) / 2).take_while(|&k| k <= LAST).collect();
    let squares = (0..).map(|k| k * k).take_while(|&k| k <= LAST).collect();
    let fibonacci = std::iter::successors(Some((0, 1)), |&(a, c)| Some((c, a + c))).map(|(a, _)| a).take_while(|&k| k <= LAST).collect();
    let mut fractal = token("Fractal", 0, 0, vec![Color::Green, Color::Blue], vec![C::Fractal]);
    fractal.keywords.clear();
    CardDefinition {
        triggered_abilities: vec![super::cmdr_kit::end_step(seq(vec![
            when(one_of_them(slices), mint(n(1), food_token())),
            when(one_of_them(fibonacci), seq(vec![mint(n(1), fractal), grow(each(yours(kind(C::Fractal))), 1)])),
            when(one_of_them(squares), grow(each(yours(R::Creature).and(R::PowerToughnessUnequal.negate())), 3)),
        ]))],
        ..enchantment("Zimone's Homework", cost(&[g(), u()]))
    }
}

/// Joraga Peach — {G} Food. Landfall ripens it. {2}, {T}, sacrifice as a sorcery: 1 life a counter, and up to one creature takes the
/// +1/+1s.
pub fn joraga_peach() -> CardDefinition {
    let ripe = || super::cmdr_kit::counters_on(Selector::This, CounterType::PlusOnePlusOne);
    let bite = seq(vec![
        super::cmdr_kit::gain_by(Value::TotalCountersOn { what: arc(Selector::This) }),
        up_to(
            1,
            R::Creature,
            Effect::AddCounter { what: Selector::Target(0), kind: CounterType::PlusOnePlusOne, amount: ripe() },
        ),
    ]);
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Food], ..Default::default() },
        triggered_abilities: vec![shortcut::landfall(grow(Selector::This, 1))],
        activated_abilities: vec![ActivatedAbility { sorcery_speed: true, ..eat(cost(&[generic(2)]), bite) }],
        ..artifact("Joraga Peach", cost(&[g()]))
    }
}

/// Davvol's Birthdaymobile — {2}{B} 4/4 crew 2, {2} less if an Elf died or a Soldier entered this turn. It hands an opponent a Carnival
/// of Souls.
pub fn davvols_birthdaymobile() -> CardDefinition {
    let party = Predicate::Any(vec![
        Predicate::CreatureDiedThisTurnMatching { filter: kind(C::Elf) },
        Predicate::SelectorExists(each(kind(C::Soldier).and(R::EnteredThisTurn))),
    ]);
    let gift = seq(vec![
        shortcut::declare_target_opponent(),
        Effect::AsPlayer { who: PlayerRef::Target(0), body: Box::new(random_token(&["Carnival of Souls"])) },
    ]);
    CardDefinition {
        self_cost_reduction_if: Some((party, 2)),
        triggered_abilities: enters_or_attacks(gift),
        ..vehicle("Davvol's Birthdaymobile", cost(&[generic(2), b()]), 4, 4, 2)
    }
}

/// Famous Museum — {3}. Each creature of yours that dies hangs in it. {T}: {C}, and {C} more a piece.
pub fn famous_museum() -> CardDefinition {
    let wing = Value::Sum(vec![n(1), super::cmdr_kit::counters_on(Selector::This, CounterType::Art)]);
    CardDefinition {
        triggered_abilities: vec![on(EventKind::CreatureDied, EventScope::YourControl, put(Selector::This, CounterType::Art, 1))],
        activated_abilities: vec![tap_act(cost(&[]), add(ManaPayload::Colorless(wing)))],
        ..artifact("Famous Museum", cost(&[generic(3)]))
    }
}

/// Sword of Fire and Ice and War and Peace — {6} Equipment, equip {4}: +4/+4, protection from white, blue and red. A hit: 2 damage to any
/// target and a card, then their hand's size in damage to them and yours in life.
pub fn sword_of_fire_and_ice_and_war_and_peace() -> CardDefinition {
    let them = || PlayerRef::TriggerEventPlayer;
    let hit = seq(vec![
        dmg(shortcut::target_any(), n(2)),
        draw(1),
        dmg(Selector::Player(them()), Value::HandSizeOf(them())),
        super::cmdr_kit::gain_by(Value::HandSizeOf(PlayerRef::You)),
    ]);
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(4)]))],
        ..equipment(
            "Sword of Fire and Ice and War and Peace",
            cost(&[generic(6)]),
            EquipBonus {
                power: 4,
                toughness: 4,
                keywords: [Color::White, Color::Blue, Color::Red].map(Keyword::Protection).to_vec(),
                triggered_abilities: vec![on_self(EventKind::DealsCombatDamageToPlayer, hit)],
                triggers_on_equipment: true,
                ..Default::default()
            },
        )
    }
}

/// Jitte and Divining Top — {2} Equipment, equip {1}. Combat damage is two charges; one is 2 life, a look at three, or a card and the Top
/// on top.
pub fn jitte_and_divining_top() -> CardDefinition {
    let spin = when(
        Predicate::EntityMatches { what: Selector::This, filter: R::Untapped },
        seq(vec![
            Effect::Tap { what: Selector::This },
            draw(1),
            Effect::Move {
                what: Selector::This,
                to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Top },
            },
        ]),
    );
    let mut charge = on_self(EventKind::DealsCombatDamage, put(Selector::This, CounterType::Charge, 2));
    charge.event.once_per_batch = true;
    legend(CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::Charge, 1)),
            ..act(
                cost(&[]),
                Effect::ChooseMode(vec![gain(2), Effect::RearrangeTop { who: PlayerRef::You, amount: n(3) }, spin]),
            )
        }],
        ..equipment(
            "Jitte and Divining Top",
            cost(&[generic(2)]),
            EquipBonus { triggered_abilities: vec![charge], triggers_on_equipment: true, ..Default::default() },
        )
    })
}

/// The Belligerent and Useless Island — a tapped 2/2 Island Vehicle, crew 2. A hit on a player or battle loots.
pub fn the_belligerent_and_useless_island() -> CardDefinition {
    let mut loot = on_self(
        EventKind::DealsCombatDamageToPlayer,
        seq(vec![draw(1), super::cmdr_kit::discards(Selector::You, 1, false)]),
    );
    loot.event.or_battle = true;
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Artifact, CardType::Land],
        subtypes: Subtypes {
            land_types: vec![LandType::Island],
            artifact_subtypes: vec![ArtifactSubtype::Vehicle],
            ..Default::default()
        },
        static_abilities: vec![enters_tapped()],
        activated_abilities: vec![tap_add(Color::Blue)],
        triggered_abilities: vec![loot],
        ..vehicle("The Belligerent and Useless Island", cost(&[]), 2, 2, 2)
    }
}

/// The Battle of Dragon Brothers — {7} Siege, defense 6. Bolas destroys all creatures, Ugin manifests three. Defeated it is Fate Reforged:
/// discard or manifest and seven cards, an Elder Dragon of Legends, and round again.
pub fn the_battle_of_dragon_brothers() -> CardDefinition {
    let elders = ["Arcades Sabboth", "Chromium", "Nicol Bolas", "Palladia-Mors", "Vaevictis Asmadi"];
    let manifest_hand = Effect::ManifestFromHand { who: Selector::You, count: Value::HandSizeOf(PlayerRef::You), controller_draws: false };
    let reforged = CardDefinition {
        no_mana_cost: true,
        ..saga(
            "Fate Reforged",
            cost(&[]),
            vec![
                (
                    1,
                    choose_among(vec![
                        ("Bolas", seq(vec![Effect::Discard { who: opponents(), amount: n(99), random: false }, draw(7)])),
                        ("Ugin", seq(vec![manifest_hand, draw(7)])),
                    ]),
                ),
                (2, choose_among(elders.iter().map(|&k| (k, random_token(&[k]))).collect())),
                (3, Effect::ExileSelfReturnFrontFace),
            ],
        )
    };
    CardDefinition {
        subtypes: Subtypes { battle_subtypes: vec![crate::card::BattleSubtype::Siege], ..Default::default() },
        defense: 6,
        triggered_abilities: vec![etb(choose_among(vec![
            ("Bolas", destroy(each(R::Creature))),
            ("Ugin", Effect::Manifest { who: PlayerRef::You, amount: n(3) }),
        ]))],
        back_face: Some(Box::new(reforged)),
        ..card("The Battle of Dragon Brothers", cost(&[generic(7)]), CardType::Battle, Effect::Noop)
    }
}
