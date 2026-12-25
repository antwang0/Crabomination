//! Magic: The Gathering Arena's own cards: heist, prismatic, incorporate,
//! actualize and prevalent types. Tests in `tests/recent_b/alchemy_g.rs`.

use super::alchemy_books as books;
use super::alchemy_kit::*;
use super::cmdr_kit::{
    act, arc, card, creature, dmg, discards, each, end_step, etb_if, filtered, gain, grow, lose, mint, n, named, on,
    pump, pump_by, seq, stat, target_player, targets, tgt, theirs, to_hand, token, when, you_cast, yours,
};
use crate::card::{
    CardDefinition, CardType, CreatureType as C, EventKind, EventScope, Keyword, ModesWiden, Predicate,
    Prototype, SelectionRequirement as R, TriggeredAbility, WardCost, Zone,
};
use crate::effect::shortcut::{
    choose_one_then, chosen_one, etb, exile_up_to_targets, mint_tapped_treasures,
    on_attack, on_cast, warp,
};
use crate::effect::{
    ActivatedAbility, Conjured, Effect, ManaPayload, Perpetual, PlayerRef, Selector, StaticEffect, Value,
};
use crate::mana::{Color, ManaCost, SpendRestriction, b, cost, g, generic, hybrid, r, u, w, x};

fn opponents() -> Selector {
    Selector::Player(PlayerRef::EachOpponent)
}

/// "Heist target opponent's library [times]."
fn heist(times: usize) -> Effect {
    let one = Effect::Heist { who: PlayerRef::Target(0) };
    let body = if times == 1 { one } else { seq(vec![one; times]) };
    target_player(R::OpponentPlayer, body)
}

/// "Whenever you cast a spell you don't own, …"
fn borrowed(effect: Effect) -> TriggeredAbility {
    filtered(on(EventKind::SpellCast, EventScope::YourControl, effect), Predicate::CastSpellNotOwnedByYou)
}

/// "Actualize — Whenever you cast a spell that isn't from your starting deck, …"
fn actualize(effect: Effect) -> TriggeredAbility {
    filtered(on(EventKind::SpellCast, EventScope::YourControl, effect), Predicate::CastSpellNotFromStartingDeck)
}

fn from_outside() -> Value {
    Value::SpellsCastFromOutsideDeck(PlayerRef::You)
}

fn copy_it(what: Selector) -> Effect {
    Effect::CopySpellMayChooseTargets { what, count: n(1) }
}

fn colors_of_it() -> Value {
    Value::ColorCountOf(arc(Selector::TriggerSource))
}

/// "You may choose a [filter] card in your hand. If you do, [then]"
fn may_choose_in_hand(filter: R, then: impl FnOnce(Selector) -> Effect) -> Effect {
    Effect::ChooseSomeAmong {
        what: in_hand(filter),
        chooser: PlayerRef::You,
        count: n(1),
        up_to: true,
        chosen: Box::new(then(chosen_one())),
        other: Box::new(Effect::Noop),
    }
}

/// "[It] perpetually incorporates [mana] and gains 'When you cast this spell, [effect]'"
fn incorporates(what: Selector, mana: ManaCost, effect: Effect) -> Effect {
    perpetually(what, Perpetual { incorporate: Some(mana), triggered: vec![on_cast(effect)], ..Default::default() })
}

/// "{T}: Add one mana of any color[. Spend this mana only …]"
fn tap_for_any(only: Option<SpendRestriction>) -> ActivatedAbility {
    let any = ManaPayload::AnyOneColor(n(1));
    let pool = match only {
        Some(only) => ManaPayload::Restricted(Box::new(any), only),
        None => any,
    };
    super::cmdr_kit::tap_act(cost(&[]), Effect::AddMana { who: PlayerRef::You, pool })
}

// ── Heist ──────────────────────────────────────────────────

/// Axavar, Fate Thief — {2}{B}{R} 4/3, warp {B/R}. Void: your end step, discard a card, then heist an opponent's library.
pub fn axavar_fate_thief() -> CardDefinition {
    let robbery = target_player(
        R::OpponentPlayer,
        seq(vec![discards(Selector::You, 1, false), Effect::Heist { who: PlayerRef::Target(0) }]),
    );
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::intervening_if(end_step(when(
            Predicate::VoidActive { who: PlayerRef::You },
            robbery,
        )))],
        alternative_cost: Some(warp(cost(&[hybrid(Color::Black, Color::Red)]))),
        ..legend(creature(
            "Axavar, Fate Thief",
            cost(&[generic(2), b(), r()]),
            vec![C::Drix, C::Pirate],
            4,
            3,
        ))
    }
}

/// Crux of the Theory — {1}{U} Enchantment. Enters: heist an opponent's library. A spell from outside your deck empowers
/// Jace 2.
pub fn crux_of_the_theory() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(heist(1)),
            actualize(Effect::EmpowerJace { who: PlayerRef::You, count: n(2) }),
        ],
        ..card("Crux of the Theory", cost(&[generic(1), u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Grave Expectations — {B} Instant. Heist an opponent's library; or exile up to three cards from opponents' graveyards
/// and gain 3 life.
pub fn grave_expectations() -> CardDefinition {
    card(
        "Grave Expectations",
        cost(&[b()]),
        CardType::Instant,
        Effect::ChooseMode(vec![
            heist(1),
            seq(vec![exile_up_to_targets(3, R::InOpponentGraveyard), gain(3)]),
        ]),
    )
}

/// Impetuous Lootmonger — {1}{R} 2/2 first strike. Enters: discard a card, then heist an opponent's library. A spell you
/// don't own makes a tapped Treasure.
pub fn impetuous_lootmonger() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        triggered_abilities: vec![
            etb(target_player(
                R::OpponentPlayer,
                seq(vec![discards(Selector::You, 1, false), Effect::Heist { who: PlayerRef::Target(0) }]),
            )),
            borrowed(mint_tapped_treasures(1)),
        ],
        ..creature("Impetuous Lootmonger", cost(&[generic(1), r()]), vec![C::Human, C::Rogue], 2, 2)
    }
}

/// Polterheist — {1}{B}{R} 3/3, ward—3 life. Attacks: heist an opponent's library.
pub fn polterheist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Ward(WardCost::Life(3))],
        triggered_abilities: vec![on_attack(heist(1))],
        ..creature("Polterheist", cost(&[generic(1), b(), r()]), vec![C::Spirit], 3, 3)
    }
}

/// Thieving Aven — {2}{U} 1/4 flier. Connects: heist an opponent's library. A spell you don't own grows it.
pub fn thieving_aven() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_combat_damage(heist(1)), borrowed(grow(Selector::This, 1))],
        ..creature("Thieving Aven", cost(&[generic(2), u()]), vec![C::Bird, C::Rogue], 1, 4)
    }
}

/// Triumphant Getaway — {1}{U}{B}{R} Enchantment, flash. Enters: heist an opponent's library twice. A spell you don't own
/// drains 2.
pub fn triumphant_getaway() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(heist(2)), borrowed(seq(vec![lose(opponents(), 2), gain(2)]))],
        ..card("Triumphant Getaway", cost(&[generic(1), u(), b(), r()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Weave the Nightmare — {1}{U}{B} Instant. Heist an opponent's library; -5/-5; or counter a noncreature spell. Two if you
/// control a nonland permanent you don't own.
pub fn weave_the_nightmare() -> CardDefinition {
    let stolen = yours(R::Permanent.and(R::Nonland).and(R::OwnedByYou.negate()));
    CardDefinition {
        modes_widen: Some(ModesWiden::If(Predicate::SelectorExists(each(stolen)))),
        ..card(
            "Weave the Nightmare",
            cost(&[generic(1), u(), b()]),
            CardType::Instant,
            Effect::ChooseModesCast {
                modes: vec![
                    heist(1),
                    pump(tgt(R::Creature), -5, -5),
                    Effect::CounterSpell { what: tgt(R::IsSpellOnStack.and(R::Noncreature)) },
                ],
                min: 1,
                max: 1,
                allow_repeats: false,
            },
        )
    }
}

// ── Prismatic ──────────────────────────────────────────────

/// Agent of Raffine — {U} 1/2. {2}, {T}: a prismatic duplicate of the top card of an opponent's library, which they then
/// exile face down.
pub fn agent_of_raffine() -> CardDefinition {
    let spy = target_player(
        R::OpponentPlayer,
        seq(vec![
            prismatic_duplicate(Selector::TopOfLibrary { who: PlayerRef::Target(0), count: n(1) }),
            Effect::ExileTopOfLibrary {
                who: Selector::Player(PlayerRef::Target(0)),
                amount: n(1),
                link_to_source: false,
                face_down: true,
            },
        ]),
    );
    CardDefinition {
        activated_abilities: vec![super::cmdr_kit::tap_act(cost(&[generic(2)]), spy)],
        ..creature("Agent of Raffine", cost(&[u()]), vec![C::Human, C::Rogue], 1, 2)
    }
}

/// Bind to Secrecy — {U}{B} Instant. Counter a noncreature spell; or a prismatic duplicate of a creature card in an
/// opponent's graveyard. With five mana values in your graveyard, draft from its spellbook.
pub fn bind_to_secrecy() -> CardDefinition {
    let deep = || {
        when(
            Predicate::ValueAtLeast(Value::DistinctManaValuesInGraveyard(PlayerRef::You), n(5)),
            draft_to_hand(books::BIND_TO_SECRECY),
        )
    };
    let counter = Effect::CounterSpell { what: tgt(R::IsSpellOnStack.and(R::Noncreature)) };
    let raise = prismatic_duplicate(tgt(R::Creature.and(R::InOpponentGraveyard)));
    card(
        "Bind to Secrecy",
        cost(&[u(), b()]),
        CardType::Instant,
        Effect::ChooseMode(vec![seq(vec![counter, deep()]), seq(vec![raise, deep()])]),
    )
}

/// Change the Narrative — {1}{W}{U} Enchantment. Your planeswalker spells cost {1} less. Your upkeep: a random prismatic
/// planeswalker card.
pub fn change_the_narrative() -> CardDefinition {
    let plot = seq(vec![
        conjures(Conjured::RandomMatching(R::Planeswalker), n(1), to_your_hand()),
        prismatic(Selector::LastMoved),
    ]);
    CardDefinition {
        static_abilities: vec![stat(
            "Planeswalker spells you cast cost {1} less to cast.",
            StaticEffect::CostReduction { filter: R::Planeswalker, amount: 1 },
        )],
        triggered_abilities: vec![super::cmdr_kit::upkeep(plot)],
        ..card("Change the Narrative", cost(&[generic(1), w(), u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Clone Crafter — {1}{U} 1/2. Enters: a prismatic duplicate of a random creature card in an opponent's library.
pub fn clone_crafter() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(from_an_opponents_library(R::Creature))],
        ..creature("Clone Crafter", cost(&[generic(1), u()]), vec![C::Human, C::Wizard], 1, 2)
    }
}

/// Futurist Spellthief — {2}{U} 3/2 flash. Enters: a prismatic duplicate of a spell.
pub fn futurist_spellthief() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(prismatic_duplicate(tgt(R::IsSpellOnStack)))],
        ..creature("Futurist Spellthief", cost(&[generic(2), u()]), vec![C::Moonfolk, C::Wizard], 3, 2)
    }
}

fn sacrificed() -> Selector {
    Selector::SacrificedThisResolution { filter: R::Creature }
}

/// Grave Choice — {2}{B} Instant. An opponent sacrifices a nontoken creature; one of mana value 2 or less is yours in a
/// prismatic duplicate.
pub fn grave_choice() -> CardDefinition {
    let small = Predicate::EntityMatches { what: sacrificed(), filter: R::ManaValueAtMost(2) };
    card(
        "Grave Choice",
        cost(&[generic(2), b()]),
        CardType::Instant,
        target_player(
            R::OpponentPlayer,
            seq(vec![
                Effect::Sacrifice {
                    who: Selector::Player(PlayerRef::Target(0)),
                    count: n(1),
                    filter: R::Creature.and(R::NotToken),
                },
                when(small, prismatic_duplicate(sacrificed())),
            ]),
        ),
    )
}

/// Juggle the Performance — {1}{B}{R} Sorcery. Each player discards their hand, then gets prismatic duplicates of seven
/// random cards in the library to their right.
pub fn juggle_the_performance() -> CardDefinition {
    let library = Selector::CardsInZone { who: PlayerRef::PlayerToYourRight, zone: Zone::Library, filter: R::Any };
    let seven = Selector::TakeRandom { inner: arc(library), count: arc(n(7)) };
    card(
        "Juggle the Performance",
        cost(&[generic(1), b(), r()]),
        CardType::Sorcery,
        seq(vec![
            Effect::EachPlayerDoes {
                who: PlayerRef::EachPlayer,
                body: Box::new(Effect::Discard {
                    who: Selector::You,
                    amount: Value::HandSizeOf(PlayerRef::You),
                    random: false,
                }),
            },
            Effect::EachPlayerDoes {
                who: PlayerRef::EachPlayer,
                body: Box::new(seq(vec![Effect::ClearLastMoved, prismatic_duplicate(seven)])),
            },
        ]),
    )
}

/// Nantuko Slicer — {2}{G}{G} 3/2, kicker {B}. Enters: a card back from your graveyard; kicked, a prismatic duplicate of a
/// card in an opponent's too.
pub fn nantuko_slicer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[b()]))],
        triggered_abilities: vec![
            etb(to_hand(tgt(R::InYourGraveyard))),
            etb_if(Predicate::SpellWasKicked, prismatic_duplicate(tgt(R::InOpponentGraveyard))),
        ],
        ..creature("Nantuko Slicer", cost(&[generic(2), g(), g()]), vec![C::Insect], 3, 2)
    }
}

/// Ominous Traveler — {2} 1/1. Enters: draft from its spellbook, perpetually prismatic and sending a Traveler of yours home
/// when cast.
pub fn ominous_traveler() -> CardDefinition {
    let home = choose_one_then(
        each(yours(R::Creature.and(named("Ominous Traveler")))),
        PlayerRef::You,
        to_hand(chosen_one()),
    );
    let change =
        Perpetual { keywords: vec![Keyword::Prismatic], triggered: vec![on_cast(home)], ..Default::default() };
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![
            draft_to_hand(books::OMINOUS_TRAVELER),
            perpetually(Selector::LastMoved, change),
        ]))],
        ..creature("Ominous Traveler", cost(&[generic(2)]), vec![C::Human], 1, 1)
    }
}

/// Snowborn Simulacra — {X}{U}{U} Sorcery. Prismatic duplicates of X nontoken permanents; at X 5 or more, one may enter
/// from your hand.
pub fn snowborn_simulacra() -> CardDefinition {
    let copies = Effect::TargetsExactlyX {
        body: Box::new(targets(0, 20, R::Permanent.and(R::NotToken), prismatic_duplicate(Selector::Target(0)))),
    };
    let arrive = Effect::ChooseSomeAmong {
        what: Selector::LastMoved,
        chooser: PlayerRef::You,
        count: n(1),
        up_to: true,
        chosen: Box::new(Effect::Move { what: chosen_one(), to: onto_battlefield(false) }),
        other: Box::new(Effect::Noop),
    };
    card(
        "Snowborn Simulacra",
        cost(&[x(), u(), u()]),
        CardType::Sorcery,
        seq(vec![copies, when(Predicate::ValueAtLeast(Value::XFromCost, n(5)), arrive)]),
    )
}

/// Soul Servitude — {2}{B} Instant. A player sacrifices a nontoken creature; discard a card for a prismatic duplicate.
pub fn soul_servitude() -> CardDefinition {
    let service = Effect::MayDiscard {
        description: "Discard a card to conjure a duplicate?".into(),
        count: n(1),
        then: Box::new(prismatic_duplicate(sacrificed())),
        else_: None,
    };
    card(
        "Soul Servitude",
        cost(&[generic(2), b()]),
        CardType::Instant,
        target_player(
            R::Player,
            seq(vec![
                Effect::Sacrifice {
                    who: Selector::Player(PlayerRef::Target(0)),
                    count: n(1),
                    filter: R::Creature.and(R::NotToken),
                },
                when(Predicate::PlayerSacrificedThisResolution(PlayerRef::Target(0)), service),
            ]),
        ),
    )
}

/// Undercity Plunder — {1}{B} Sorcery. An opponent discards a card, then another or you get a prismatic duplicate of a
/// random card in their library.
pub fn undercity_plunder() -> CardDefinition {
    let them = || Selector::Player(PlayerRef::Target(0));
    let library = Selector::CardsInZone { who: PlayerRef::Target(0), zone: Zone::Library, filter: R::Any };
    let plunder = prismatic_duplicate(random_of(library));
    card(
        "Undercity Plunder",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        target_player(
            R::OpponentPlayer,
            seq(vec![
                discards(them(), 1, false),
                Effect::UnlessPlayerPays {
                    who: PlayerRef::Target(0),
                    cost: WardCost::Discard(1),
                    then: Box::new(plunder),
                    if_paid: None,
                },
            ]),
        ),
    )
}

/// Vesuvan Mist — {1}{U} Instant, kicker {1}{B}. Bounce a nontoken, nonland permanent; kicked, a prismatic duplicate of it.
pub fn vesuvan_mist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(1), b()]))],
        ..card(
            "Vesuvan Mist",
            cost(&[generic(1), u()]),
            CardType::Instant,
            seq(vec![
                to_hand(tgt(R::Permanent.and(R::Nonland).and(R::NotToken))),
                when(Predicate::SpellWasKicked, prismatic_duplicate(Selector::Target(0))),
            ]),
        )
    }
}

/// Vona de Iedo, the Antifex — {2}{W}{B}{B} 4/2 menace. Enters: destroy an opponent's nonland, nontoken permanent; discard
/// a card for a prismatic duplicate.
pub fn vona_de_iedo_the_antifex() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![etb(seq(vec![
            Effect::Destroy { what: tgt(theirs(R::Permanent.and(R::Nonland).and(R::NotToken))) },
            Effect::MayDiscard {
                description: "Discard a card to conjure a duplicate?".into(),
                count: n(1),
                then: Box::new(prismatic_duplicate(Selector::Target(0))),
                else_: None,
            },
        ]))],
        ..legend(creature(
            "Vona de Iedo, the Antifex",
            cost(&[generic(2), w(), b(), b()]),
            vec![C::Vampire, C::Cleric, C::Knight],
            4,
            2,
        ))
    }
}

/// Warzone Duplicator — {6} 6/6, prototype {3}{U} 3/3. Enters: bounce an opponent's creature of lesser power, with a
/// prismatic duplicate if it was no token.
pub fn warzone_duplicator() -> CardDefinition {
    let victim = || tgt(theirs(R::Creature.and(R::PowerLessThanSource)));
    let real = Predicate::EntityMatches { what: Selector::Target(0), filter: R::NotToken };
    let bounce = Effect::Move {
        what: victim(),
        to: crate::effect::ZoneDest::Hand(PlayerRef::OwnerOf(arc(Selector::Target(0)))),
    };
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        prototype: Some(Box::new(Prototype { cost: cost(&[generic(3), u()]), power: 3, toughness: 3 })),
        triggered_abilities: vec![etb(seq(vec![when(real, prismatic_duplicate(Selector::Target(0))), bounce]))],
        ..creature("Warzone Duplicator", cost(&[generic(6)]), vec![C::Construct], 6, 6)
    }
}

// ── Incorporate ────────────────────────────────────────────

/// Construction Arsonist — {1}{R} 2/2. Enters: an instant or sorcery card in your hand perpetually incorporates {R} and
/// burns each opponent for 2 when cast. Multicolored spells pump it by their colors.
pub fn construction_arsonist() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(may_choose_in_hand(instant_or_sorcery(), |it| {
                incorporates(it, cost(&[r()]), dmg(opponents(), n(2)))
            })),
            you_cast(R::Multicolored, pump_by(Selector::This, colors_of_it(), colors_of_it())),
        ],
        ..creature(
            "Construction Arsonist",
            cost(&[generic(1), r()]),
            vec![C::Goblin, C::Rogue, C::Wizard],
            2,
            2,
        )
    }
}

/// Guildpact Greenwalker — {2}{G} 4/4. Enters: a creature card in your hand perpetually incorporates {1}{G} and gets +4/+4.
/// Your multicolored creatures have ward {2}.
pub fn guildpact_greenwalker() -> CardDefinition {
    let growth = |it| {
        perpetually(
            it,
            Perpetual {
                incorporate: Some(cost(&[generic(1), g()])),
                pump: Some((n(4), n(4))),
                ..Default::default()
            },
        )
    };
    CardDefinition {
        triggered_abilities: vec![etb(may_choose_in_hand(R::Creature, growth))],
        static_abilities: vec![stat(
            "Multicolored creatures you control have ward {2}.",
            StaticEffect::GrantKeyword {
                applies_to: each(yours(R::Creature.and(R::Multicolored))),
                keyword: Keyword::Ward(WardCost::generic(2)),
            },
        )],
        ..creature("Guildpact Greenwalker", cost(&[generic(2), g()]), vec![C::Plant, C::Rhino], 4, 4)
    }
}

/// Inspiring Easel — {U}{R} Artifact. {T}: any color, for an instant or sorcery. {T}: one in your hand perpetually
/// incorporates {U}{R} and copies itself when cast.
pub fn inspiring_easel() -> CardDefinition {
    let paint = choose_in_hand(instant_or_sorcery(), |it| {
        incorporates(it, cost(&[u(), r()]), copy_it(Selector::This))
    });
    CardDefinition {
        activated_abilities: vec![
            tap_for_any(Some(SpendRestriction::InstantSorceryOnly)),
            ActivatedAbility { tap_cost: true, sorcery_speed: true, ..act(cost(&[]), paint) },
        ],
        ..card("Inspiring Easel", cost(&[u(), r()]), CardType::Artifact, Effect::Noop)
    }
}

/// Lurking Spinecrawler — {3}{B} 5/4. Enters: a nonland card in your hand perpetually incorporates {1}{B} and makes each
/// opponent sacrifice a creature, or discard, when cast. Multicolored spells drain 1 a color.
pub fn lurking_spinecrawler() -> CardDefinition {
    let edict = Effect::EachPlayerDoes {
        who: PlayerRef::EachOpponent,
        body: Box::new(Effect::If {
            cond: Predicate::SelectorExists(each(yours(R::Creature))),
            then: Box::new(Effect::Sacrifice { who: Selector::You, count: n(1), filter: R::Creature }),
            else_: Box::new(discards(Selector::You, 1, false)),
        }),
    };
    let drain = Effect::Repeat { count: colors_of_it(), body: Box::new(seq(vec![lose(opponents(), 1), gain(1)])) };
    CardDefinition {
        triggered_abilities: vec![
            etb(may_choose_in_hand(R::Nonland, |it| incorporates(it, cost(&[generic(1), b()]), edict))),
            you_cast(R::Multicolored, drain),
        ],
        ..creature("Lurking Spinecrawler", cost(&[generic(3), b()]), vec![C::Horror], 5, 4)
    }
}

/// Mapping the Maze — {1}{U} Instant. An instant or sorcery card in your hand or graveyard perpetually incorporates {U} and
/// draws a card when cast; then a multicolored one comes back from your graveyard.
pub fn mapping_the_maze() -> CardDefinition {
    let near = Selector::Both(arc(in_hand(instant_or_sorcery())), arc(in_graveyard(instant_or_sorcery())));
    card(
        "Mapping the Maze",
        cost(&[generic(1), u()]),
        CardType::Instant,
        seq(vec![
            choose_one_then(near, PlayerRef::You, incorporates(chosen_one(), cost(&[u()]), draw_n(1))),
            choose_one_then(
                in_graveyard(instant_or_sorcery().and(R::Multicolored)),
                PlayerRef::You,
                Effect::Move { what: chosen_one(), to: to_your_hand() },
            ),
        ]),
    )
}

/// Scrutiny of the Guildpact — {1}{W} Enchantment. Enters: a creature card in your hand perpetually incorporates {W} and
/// makes a Detective when cast. Your multicolored creatures get +1/+1.
pub fn scrutiny_of_the_guildpact() -> CardDefinition {
    let detective = token("Detective", 2, 2, vec![Color::White, Color::Blue], vec![C::Detective]);
    CardDefinition {
        triggered_abilities: vec![etb(may_choose_in_hand(R::Creature, |it| {
            incorporates(it, cost(&[w()]), mint(n(1), detective))
        }))],
        static_abilities: vec![stat(
            "Multicolored creatures you control get +1/+1.",
            StaticEffect::PumpPT {
                applies_to: each(yours(R::Creature.and(R::Multicolored))),
                power: 1,
                toughness: 1,
            },
        )],
        ..card("Scrutiny of the Guildpact", cost(&[generic(1), w()]), CardType::Enchantment, Effect::Noop)
    }
}

// ── Actualize ──────────────────────────────────────────────

/// Echogoyfs — {U} X/X+1 double team, X the spells you've cast this game from outside your starting deck.
pub fn echogoyfs() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::DoubleTeam)],
        static_abilities: vec![stat(
            "Echogoyfs's power is equal to the number of spells you've cast this game that weren't from your starting \
             deck and its toughness is equal to that number plus 1.",
            StaticEffect::SelfBasePtFromValue {
                power: from_outside(),
                toughness: Value::Sum(vec![from_outside(), n(1)]),
            },
        )],
        ..creature("Echogoyfs", cost(&[u()]), vec![C::Lhurgoyf], 0, 1)
    }
}

/// Etali, Primal Garden — {6}{G} 7/7 trample, {1} less for each spell you've cast from outside your starting deck. Enters
/// or attacks: a random Dinosaur card into exile, castable free this turn.
pub fn etali_primal_garden() -> CardDefinition {
    let hatch = || {
        seq(vec![
            conjures(
                Conjured::RandomMatching(super::cmdr_kit::kind(C::Dinosaur)),
                n(1),
                crate::effect::ZoneDest::Exile,
            ),
            playable(crate::card::MayPlayDuration::EndOfThisTurn, true),
        ])
    };
    CardDefinition {
        keywords: vec![Keyword::Trample],
        static_abilities: vec![stat(
            "This spell costs {1} less to cast for each spell you've cast this game that wasn't from your starting deck.",
            StaticEffect::SelfCostReducedByValue { amount: from_outside() },
        )],
        triggered_abilities: vec![etb(hatch()), on_attack(hatch())],
        ..legend(creature(
            "Etali, Primal Garden",
            cost(&[generic(6), g()]),
            vec![C::Elder, C::Dinosaur],
            7,
            7,
        ))
    }
}

/// Willbound Quill — {4} Artifact. {T}: any color. Spells from outside your starting deck are copied.
pub fn willbound_quill() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_for_any(None)],
        triggered_abilities: vec![actualize(copy_it(Selector::TriggerSource))],
        ..card("Willbound Quill", cost(&[generic(4)]), CardType::Artifact, Effect::Noop)
    }
}

// ── The most prevalent type, and the top ten ───────────────

/// Adherent's Heirloom — {3} Artifact. Enters: seek a creature card of your library's most prevalent type. {T}: any color,
/// for a creature spell.
pub fn adherents_heirloom() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::SeekPrevalentType)],
        activated_abilities: vec![tap_for_any(Some(SpendRestriction::CreatureOnly))],
        ..card("Adherent's Heirloom", cost(&[generic(3)]), CardType::Artifact, Effect::Noop)
    }
}

/// Faceless Agent — {3} 2/2 changeling. Enters: seek a creature card of your library's most prevalent type.
pub fn faceless_agent() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Changeling],
        triggered_abilities: vec![etb(Effect::SeekPrevalentType)],
        ..creature("Faceless Agent", cost(&[generic(3)]), vec![C::Shapeshifter], 2, 2)
    }
}

/// Banescale Serpent — {3}{U}{R} 5/5 vigilance, haste, protection from instants and from the most prevalent creature type
/// in each opponent's library as it entered.
pub fn banescale_serpent() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance, Keyword::Haste, Keyword::ProtectionFromCardType(CardType::Instant)],
        as_enters_effect: Some(Effect::NotePrevalentTypes { who: PlayerRef::EachOpponent, protect: true }),
        ..creature("Banescale Serpent", cost(&[generic(3), u(), r()]), vec![C::Serpent], 5, 5)
    }
}

/// Favored Enemy — {G} Enchantment. Notes the most prevalent creature type in an opponent's library. Enters: a creature of
/// yours may fight. An opponent's creature of that type dies: a +1/+1 counter on a creature of yours.
pub fn favored_enemy() -> CardDefinition {
    let study = Effect::NotePrevalentTypes { who: PlayerRef::ChosenPlayerOfSource, protect: false };
    let brawl = Effect::OptionalTargets {
        min: 1,
        body: Box::new(Effect::Fight {
            attacker: Selector::TargetFiltered { slot: 0, filter: yours(R::Creature) },
            defender: Selector::TargetFiltered { slot: 1, filter: R::Creature.and(R::ControlledByYou.negate()) },
        }),
    };
    CardDefinition {
        as_enters_effect: Some(Effect::ChooseOpponentThen { then: Box::new(study) }),
        triggered_abilities: vec![
            etb(brawl),
            filtered(
                on(EventKind::CreatureDied, EventScope::OpponentControl, grow(tgt(yours(R::Creature)), 1)),
                Predicate::TriggerObjectIsChosenType,
            ),
        ],
        ..card("Favored Enemy", cost(&[g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Grow Old Together — {1}{G}{U} Instant. Seek two creature cards among the top ten, then shuffle; creature cards in your
/// hand perpetually get +1/+1.
pub fn grow_old_together() -> CardDefinition {
    card(
        "Grow Old Together",
        cost(&[generic(1), g(), u()]),
        CardType::Instant,
        seq(vec![
            Effect::SeekAmongTop { filter: R::Creature, count: n(2), depth: 10 },
            perpetual_pump(in_hand(R::Creature), 1, 1),
        ]),
    )
}

/// Trove Mage — {2}{U} 2/2. Enters: seek an artifact card among the top ten, then shuffle.
pub fn trove_mage() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::SeekAmongTop { filter: R::Artifact, count: n(1), depth: 10 })],
        ..creature("Trove Mage", cost(&[generic(2), u()]), vec![C::Human, C::Wizard], 2, 2)
    }
}
