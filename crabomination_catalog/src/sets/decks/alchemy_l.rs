//! Magic: The Gathering Arena's own cards, the last of them, H to S. Tests in
//! `tests/recent_b/alchemy_l.rs`.

use super::alchemy_books as books;
use super::alchemy_kit::*;
use super::cmdr_kit::{
    act, arc, card, control_n, creature, dmg, each, enchanted, end_step, etb_if, filtered, gain, gain_by,
    grant_eot, kind, lose, may, mint, n, named, not, on, on_self, player, pump, pump_by, put, seq, stat,
    subject, tap_act, target_player, tgt, theirs, token, upkeep, when, you_cast, yours,
};
use crate::card::{
    ActivatedAbility, AdditionalCastCost, Adventure, ArtifactSubtype, CardDefinition, CardType, CounterType,
    CreatureType as C, EnchantmentSubtype, EquipBonus, EventKind, EventScope, ExileReturnZone, Keyword, MayPlayDuration,
    Predicate, SelectionRequirement as R, StationBand, Subtypes, TokenDefinition, WardCost, Zone,
};
use crate::effect::shortcut::{
    battle_cry, choose_one_then, chosen_one, etb, on_attack, on_cast, station, target_any,
};
use crate::effect::{
    Conjure, Conjured, DelayedTriggerKind, Duration, Effect, ManaPayload, Perpetual, PlayerRef, Selector, StaticEffect,
    Value, VoteOption, ZoneDest,
};
use crate::mana::{Color, b, cost, g, generic, r, u, w, x};

fn opponents() -> Selector {
    player(PlayerRef::EachOpponent)
}

fn onto_yours() -> ZoneDest {
    onto_battlefield(false)
}

fn sorcery_only(a: ActivatedAbility) -> ActivatedAbility {
    ActivatedAbility { sorcery_speed: true, ..a }
}

fn once(a: ActivatedAbility) -> ActivatedAbility {
    ActivatedAbility { activate_once: true, ..a }
}

fn add(pool: ManaPayload) -> Effect {
    Effect::AddMana { who: PlayerRef::You, pool }
}

fn at_max_speed() -> Predicate {
    Predicate::SpeedAtLeast { who: PlayerRef::You, speed: 4 }
}

/// The Equipment half of a reconfiguring creature.
fn equipment_creature(d: CardDefinition) -> CardDefinition {
    let mut d = d;
    d.card_types = vec![CardType::Artifact, CardType::Creature];
    d.subtypes.artifact_subtypes = vec![ArtifactSubtype::Equipment];
    d
}

fn spacecraft(name: &'static str, mana: crate::mana::ManaCost) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Spacecraft], ..Default::default() },
        activated_abilities: vec![station()],
        ..card(name, mana, CardType::Artifact, Effect::Noop)
    }
}

/// "becomes crewed", of the Vehicle itself.
fn becomes_crewed(effect: Effect) -> crate::card::TriggeredAbility {
    filtered(
        on(EventKind::CrewsOrSaddles { main_phase_only: false }, EventScope::YourControl, effect),
        subject(R::IsSource),
    )
}

/// Inchblade Companion — {W} 1/1 Equipment creature, reconfigure {2}; the wearer gets +1/+1. Attached, once each turn: a
/// token copy without this ability.
pub fn inchblade_companion() -> CardDefinition {
    let again = seq(vec![
        crate::effect::shortcut::token_copy_of(PlayerRef::You, n(1), Selector::This),
        perpetually(
            Selector::LastCreatedToken,
            Perpetual { loses_trigger: Some(EventKind::BecameAttached), ..Default::default() },
        ),
    ]);
    CardDefinition {
        keywords: vec![Keyword::Reconfigure(cost(&[generic(2)]))],
        equipped_bonus: Some(EquipBonus { power: 1, toughness: 1, ..Default::default() }),
        triggered_abilities: vec![once_each_turn(on_self(EventKind::BecameAttached, again))],
        ..equipment_creature(creature("Inchblade Companion", cost(&[w()]), vec![C::Insect], 1, 1))
    }
}

/// Jace's Saga — Enchantment Land — Saga. I: it taps for {U}. II: {U}, {T} for a Jace's Sentinel. III: empower Jace 3.
pub fn jaces_saga() -> CardDefinition {
    let gains = |ability| Effect::GainActivatedAbility {
        what: Selector::This,
        ability: Box::new(ability),
        duration: Duration::Permanent,
    };
    CardDefinition {
        card_types: vec![CardType::Enchantment, CardType::Land],
        ..saga(
            "Jace's Saga",
            cost(&[]),
            vec![
                (1, gains(tap_act(cost(&[]), add(ManaPayload::Colors(vec![Color::Blue]))))),
                (2, gains(tap_act(cost(&[u()]), conjure("Jace's Sentinel", onto_yours())))),
                (3, Effect::EmpowerJace { who: PlayerRef::You, count: n(3) }),
            ],
        )
    }
}

/// Jarsyl, Dark Age Scion — {1}{R}{G} 3/3, intensity 1. Your combat: cast a spell of mana value equal to its intensity from
/// your graveyard for free, and it intensifies.
pub fn jarsyl_dark_age_scion() -> CardDefinition {
    let reprise = Effect::WithX {
        x: Value::SourceIntensity,
        body: Box::new(seq(vec![
            Effect::CastAnyOrderWithoutPaying {
                what: in_graveyard(R::Nonland.and(R::ManaValueExactlyXFromCost)),
                source_zone: Zone::Graveyard,
                filter: None,
                cap: Some(n(1)),
                total_mana_value: None,
                exile_after: false,
            },
            when(Predicate::CastImmediatelyThisResolution, intensify(Selector::This, n(1))),
        ])),
    };
    CardDefinition {
        intensity: 1,
        triggered_abilities: vec![begin_combat(reprise)],
        ..legend(creature(
            "Jarsyl, Dark Age Scion",
            cost(&[generic(1), r(), g()]),
            vec![C::Human, C::Wizard],
            3,
            3,
        ))
    }
}

/// Kami of Mourning — {2}{B} 3/2. Enters: a creature of yours or a creature card in your graveyard perpetually gains "A
/// creature you control of greater mana value dies: this returns from your graveyard tapped."
pub fn kami_of_mourning() -> CardDefinition {
    let dearer = Predicate::ValueAtLeast(
        Value::ManaValueOf(arc(Selector::TriggerSource)),
        Value::Sum(vec![Value::ManaValueOf(arc(Selector::This)), n(1)]),
    );
    let mourn = filtered(
        on(EventKind::CreatureDied, EventScope::FromYourGraveyard, Effect::ReturnSelfTapped),
        Predicate::All(vec![subject(yours(R::Creature)), dearer]),
    );
    let whom = yours(R::Creature).or(R::Creature.and(R::InYourGraveyard));
    CardDefinition {
        triggered_abilities: vec![etb(perpetual_trigger(tgt(whom), mourn))],
        ..creature("Kami of Mourning", cost(&[generic(2), b()]), vec![C::Spirit], 3, 2)
    }
}

/// Kemba's Outfitter — {W} 2/1. Enters: an Equipment card in your hand, or an Equipment you control, perpetually gains equip
/// {1}.
pub fn kembas_outfitter() -> CardDefinition {
    let light = || perpetual_keywords_of(Keyword::Equip(cost(&[generic(1)])));
    let gear = || R::HasArtifactSubtype(ArtifactSubtype::Equipment);
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ChooseMode(vec![
            choose_in_hand(gear(), |it| perpetually(it, light())),
            perpetually(tgt(yours(gear())), light()),
        ]))],
        ..creature("Kemba's Outfitter", cost(&[w()]), vec![C::Cat, C::Artificer], 2, 1)
    }
}

fn perpetual_keywords_of(k: Keyword) -> Perpetual {
    Perpetual { keywords: vec![k], ..Default::default() }
}

/// Liara of the Flaming Fist — {R}{W} 2/2. Each combat your namesakes, in play or in your graveyard, get +1/+1.
/// {1}{R}{W}, once: another nontoken creature gains first strike and double team this turn.
pub fn liara_of_the_flaming_fist() -> CardDefinition {
    let namesakes =
        yours(R::Creature).and(R::SharesNameWithAnotherPermanentYouControl.or(R::SharesNameWithControllerGraveyardCard));
    let drill = seq(vec![
        grant_eot(tgt(yours(R::Creature).and(R::NotToken).and(R::OtherThanSource)), Keyword::FirstStrike),
        Effect::GrantTriggeredAbility {
            what: Selector::Target(0),
            trigger: Box::new(on_attack(Effect::DoubleTeam)),
            duration: Duration::EndOfTurn,
        },
    ]);
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::StepBegins(crate::game::types::TurnStep::BeginCombat),
            EventScope::AnyPlayer,
            pump(each(namesakes), 1, 1),
        )],
        activated_abilities: vec![once(sorcery_only(act(cost(&[generic(1), r(), w()]), drill)))],
        ..legend(creature("Liara of the Flaming Fist", cost(&[r(), w()]), vec![C::Human, C::Soldier], 2, 2))
    }
}

/// Limitless Rekindling — {3}{R}{R} Kindred Sorcery — Elemental, storm. A random instant or sorcery of Lorwyn Eclipsed into
/// exile, free to cast this turn.
pub fn limitless_rekindling() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Kindred, CardType::Sorcery],
        subtypes: Subtypes { creature_types: vec![C::Elemental], ..Default::default() },
        keywords: vec![Keyword::Storm],
        ..card(
            "Limitless Rekindling",
            cost(&[generic(3), r(), r()]),
            CardType::Sorcery,
            seq(vec![
                conjures(Conjured::RandomFrom(book(books::LORWYN_ECLIPSED_SPELLS)), n(1), ZoneDest::Exile),
                playable(MayPlayDuration::EndOfThisTurn, true),
            ]),
        )
    }
}

/// Loose in the Park — {1}{G} Aura on a land. Enters: draw, and draft a creature from its spellbook into exile. {3}: the
/// land is a copy of it this turn, still a land, with haste.
pub fn loose_in_the_park() -> CardDefinition {
    let run_wild = seq(vec![
        Effect::BecomeCopyOfFor {
            what: enchanted(),
            source: Selector::CardExiledWithSource,
            duration: Duration::EndOfTurn,
            non_legendary: false,
        },
        Effect::AmendCopy {
            what: enchanted(),
            keep_activated: vec![],
            keep_triggered: vec![],
            pt: None,
            keep_name: false,
            legendary: false,
            keywords: vec![Keyword::Haste],
            card_types: vec![CardType::Land],
            creature_types: vec![],
        },
    ]);
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![
            draw_n(1),
            draft(books::LOOSE_IN_THE_PARK, ZoneDest::ExileWithSourceStamp),
        ]))],
        activated_abilities: vec![act(cost(&[generic(3)]), run_wild)],
        ..super::cmdr_kit::aura("Loose in the Park", cost(&[generic(1), g()]), R::Land, EquipBonus::default())
    }
}

/// Managorger Phoenix — {R}{R} 2/2 flier that can't block. In your graveyard: a flame counter for each {R} in a spell you
/// cast; at five, it returns, perpetually +1/+1.
pub fn managorger_phoenix() -> CardDefinition {
    let ablaze = Predicate::SourceHasCountersAtLeast { counter: CounterType::Flame, n: 5 };
    let feed = seq(vec![
        Effect::AddCounterToBuriedSource {
            kind: CounterType::Flame,
            amount: Value::CastSpellPipsOf(Color::Red),
        },
        when(ablaze, seq(vec![Effect::ReturnSelf, perpetual_pump(Selector::This, 1, 1)])),
    ]);
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::CantBlock],
        triggered_abilities: vec![on(EventKind::SpellCast, EventScope::FromYourGraveyard, feed)],
        ..creature("Managorger Phoenix", cost(&[r(), r()]), vec![C::Phoenix], 2, 2)
    }
}

/// Monoist Gravliner — {1}{B} Spacecraft. What stations it perpetually gains deathtouch and lifelink. 6+: a 2/3 with
/// flying, deathtouch and lifelink.
pub fn monoist_gravliner() -> CardDefinition {
    let gifts = || vec![Keyword::Deathtouch, Keyword::Lifelink];
    let base = station();
    let crew = ActivatedAbility {
        remembers_tapped: true,
        effect: seq(vec![
            base.effect.clone(),
            perpetual_keywords(Selector::TappedToPayForSourceThisTurn, gifts()),
        ]),
        ..base
    };
    CardDefinition {
        activated_abilities: vec![crew],
        station: vec![StationBand {
            min: 6,
            keywords: vec![Keyword::Flying, Keyword::Deathtouch, Keyword::Lifelink],
            pt: Some((2, 3)),
            ..Default::default()
        }],
        ..spacecraft("Monoist Gravliner", cost(&[generic(1), b()]))
    }
}

/// Squadron Carrier — {2}{W} Spacecraft. Your Spacecraft have "Exhaust — {W}: a Starfighter Pilot." 10+: a 4/4, and your
/// creatures fly.
pub fn squadron_carrier() -> CardDefinition {
    let launch =
        ActivatedAbility { exhaust: true, ..act(cost(&[w()]), conjure("Starfighter Pilot", onto_yours())) };
    CardDefinition {
        static_abilities: vec![stat(
            "Spacecraft you control have \"Exhaust — {W}: Conjure a card named Starfighter Pilot onto the battlefield.\"",
            StaticEffect::GrantActivatedAbility {
                applies_to: each(yours(R::HasArtifactSubtype(ArtifactSubtype::Spacecraft))),
                ability: launch,
                condition: None,
            },
        )],
        station: vec![StationBand {
            min: 10,
            pt: Some((4, 4)),
            statics: vec![StaticEffect::GrantKeyword {
                applies_to: each(yours(R::Creature)),
                keyword: Keyword::Flying,
            }],
            ..Default::default()
        }],
        ..spacecraft("Squadron Carrier", cost(&[generic(2), w()]))
    }
}

/// Oglor, Devoted Assistant — {1}{U} 1/1. Your upkeep: one of your top two cards into your graveyard. A creature card there
/// from your hand or library perpetually leaves a tapped 2/2 Zombie when it leaves your graveyard.
pub fn oglor_devoted_assistant() -> CardDefinition {
    let top = Selector::TopOfLibrary { who: PlayerRef::You, count: n(2) };
    let zombie = TokenDefinition { tapped: true, ..token("Zombie", 2, 2, vec![Color::Black], vec![C::Zombie]) };
    let stitched = perpetual_trigger(
        Selector::TriggerSource,
        on_self(EventKind::CardLeftGraveyard, mint(n(1), zombie)),
    );
    let arrives = |k| filtered(on(k, EventScope::YourControl, stitched.clone()), subject(R::Creature));
    CardDefinition {
        triggered_abilities: vec![
            upkeep(choose_one_then(
                top,
                PlayerRef::You,
                Effect::Move { what: chosen_one(), to: ZoneDest::Graveyard },
            )),
            arrives(EventKind::CardMilled),
            arrives(EventKind::PutIntoGraveyardFromHand),
        ],
        ..legend(creature("Oglor, Devoted Assistant", cost(&[generic(1), u()]), vec![C::Homunculus], 1, 1))
    }
}

/// Ominous Lockbox — {1}{U} Clue. A secret number from 1 to 20: an opponent's spell of that mana value springs it for a copy.
pub fn ominous_lockbox() -> CardDefinition {
    let match_it = Predicate::ValueEquals(
        Value::ManaValueOf(arc(Selector::TriggerSource)),
        Value::ChosenNumberOfSource,
    );
    let spring = seq(vec![
        Effect::SacrificeSource,
        when(
            Predicate::PlayerSacrificedThisResolution(PlayerRef::You),
            Effect::CopySpellMayChooseTargets { what: Selector::TriggerSource, count: n(1) },
        ),
    ]);
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Clue], ..Default::default() },
        as_enters_effect: Some(Effect::ChooseNumberForSource {
            max: 20,
            pays_life: false,
            min: 1,
            own_creature_pt: false,
        }),
        triggered_abilities: vec![filtered(
            on(EventKind::SpellCast, EventScope::OpponentControl, spring),
            match_it,
        )],
        activated_abilities: vec![super::cmdr_kit::sac_act(cost(&[generic(2)]), draw_n(1))],
        ..card("Ominous Lockbox", cost(&[generic(1), u()]), CardType::Artifact, Effect::Noop)
    }
}

/// Pass the Torch — {1}{R} Instant. 2 damage to any target. A creature card in your hand perpetually may cast a Pass the
/// Torch from your graveyard for free when it connects, once.
pub fn pass_the_torch() -> CardDefinition {
    let relay = on_combat_damage(seq(vec![
        Effect::CastWithoutPayingImmediate {
            what: tgt(named("Pass the Torch").and(R::InYourGraveyard)),
            source_zone: Zone::Graveyard,
            exile_after: false,
            copy: false,
            reduce_generic: 0,
            pay_own_cost: false,
        },
        when(
            Predicate::CastImmediatelyThisResolution,
            perpetually(
                Selector::This,
                Perpetual { loses_trigger: Some(EventKind::DealsCombatDamageToPlayer), ..Default::default() },
            ),
        ),
    ]));
    card(
        "Pass the Torch",
        cost(&[generic(1), r()]),
        CardType::Instant,
        seq(vec![
            dmg(target_any(), n(2)),
            choose_in_hand(R::Creature, |it| perpetual_trigger(it, relay)),
        ]),
    )
}

/// Plunderer's Prize — {X}{U} Sorcery. Seek a nonland artifact of mana value X or less onto the battlefield; if it's less
/// than X, this perpetually costs {1} more and returns to hand.
pub fn plunderers_prize() -> CardDefinition {
    let spare = Predicate::ValueAtLeast(
        Value::Diff(arc(Value::XFromCost), arc(Value::ManaValueOf(arc(Selector::LastMoved)))),
        n(1),
    );
    card(
        "Plunderer's Prize",
        cost(&[x(), u()]),
        CardType::Sorcery,
        if_moved(
            seek_to(R::Artifact.and(R::Nonland).and(R::ManaValueAtMostXFromCost), n(1), onto_yours()),
            when(spare, seq(vec![perpetual_discount(Selector::This, -1), Effect::ReturnResolvingSpellToHand])),
        ),
    )
}

/// Predatory Sludge — {2}{B} 3/3 menace. As it enters, choose a permanent you don't control; when that one dies, another
/// Predatory Sludge to hand.
pub fn predatory_sludge() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        as_enters_effect: Some(Effect::ChoosePermanentForSource { filter: R::ControlledByYou.negate() }),
        triggered_abilities: vec![filtered(
            on(EventKind::PermanentDied, EventScope::AnyPlayer, conjure("Predatory Sludge", to_your_hand())),
            Predicate::TriggerSourceIsSourcesChosenPermanent,
        )],
        ..creature("Predatory Sludge", cost(&[generic(2), b()]), vec![C::Ooze], 3, 3)
    }
}

/// Priest of Possibility — {1}{W} 2/2. Enters: it perpetually gains the evergreen keywords found among your top seven cards,
/// then shuffle.
pub fn priest_of_possibility() -> CardDefinition {
    let seven = || arc(Selector::TopOfLibrary { who: PlayerRef::You, count: n(7) });
    let shared = [
        Keyword::Flying,
        Keyword::FirstStrike,
        Keyword::DoubleStrike,
        Keyword::Deathtouch,
        Keyword::Haste,
        Keyword::Hexproof,
        Keyword::Indestructible,
        Keyword::Lifelink,
        Keyword::Menace,
        Keyword::Reach,
        Keyword::Trample,
        Keyword::Vigilance,
    ];
    let guards = Color::ALL.iter().map(|&c| Keyword::Protection(c));
    let mut steps: Vec<Effect> = shared
        .into_iter()
        .chain(guards)
        .map(|k| {
            when(
                Predicate::SelectorExists(Selector::MatchingAmong {
                    inner: seven(),
                    filter: R::HasKeyword(k.clone()),
                }),
                perpetual_keywords(Selector::This, vec![k]),
            )
        })
        .collect();
    steps.push(Effect::ShuffleLibrary { who: PlayerRef::You });
    CardDefinition {
        triggered_abilities: vec![etb(seq(steps))],
        ..creature("Priest of Possibility", cost(&[generic(1), w()]), vec![C::Kor, C::Cleric], 2, 2)
    }
}

/// Protean War Engine — {R}{W} 0/4 Vehicle, crew 3. As it enters, a creature drafted from its spellbook is exiled; crewed, it
/// is that creature this turn, and a Vehicle artifact.
pub fn protean_war_engine() -> CardDefinition {
    let shift = seq(vec![
        Effect::BecomeCopyOfFor {
            what: Selector::This,
            source: Selector::CardExiledWithSource,
            duration: Duration::EndOfTurn,
            non_legendary: false,
        },
        Effect::AmendCopy {
            what: Selector::This,
            keep_activated: vec![],
            keep_triggered: vec![],
            pt: None,
            keep_name: false,
            legendary: false,
            keywords: vec![],
            card_types: vec![CardType::Artifact],
            creature_types: vec![],
        },
        // Layer 4; indefinite is harmless, it's a Vehicle anyway.
        Effect::SetArtifactSubtypes { what: Selector::This, subtypes: vec![ArtifactSubtype::Vehicle] },
    ]);
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        power: 0,
        toughness: 4,
        keywords: vec![Keyword::Crew(3)],
        as_enters_effect: Some(draft(books::PROTEAN_WAR_ENGINE, ZoneDest::ExileWithSourceStamp)),
        triggered_abilities: vec![becomes_crewed(shift)],
        ..card("Protean War Engine", cost(&[r(), w()]), CardType::Artifact, Effect::Noop)
    }
}

/// Smogbelcher Chariot — {2}{B} 3/3 Vehicle with menace, deathtouch and lifelink, crew 3. Attacks: a creature that crewed it
/// this turn perpetually gains one of them.
pub fn smogbelcher_chariot() -> CardDefinition {
    let fumes = [Keyword::Menace, Keyword::Deathtouch, Keyword::Lifelink];
    let pick = Effect::PlayerChoosesOne {
        who: PlayerRef::You,
        options: fumes
            .iter()
            .zip(["Menace", "Deathtouch", "Lifelink"])
            .map(|(k, label)| VoteOption::new(label, perpetual_keywords(Selector::Target(0), vec![k.clone()])))
            .collect(),
    };
    let crew = R::Creature.and(R::CrewedSourceThisTurn);
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        power: 3,
        toughness: 3,
        keywords: fumes.iter().cloned().chain([Keyword::Crew(3)]).collect(),
        triggered_abilities: vec![on_attack(super::cmdr_kit::targets(1, 1, crew, pick))],
        ..card("Smogbelcher Chariot", cost(&[generic(2), b()]), CardType::Artifact, Effect::Noop)
    }
}

/// Prototype X-8 — {8}{U}{B} 8/8, {2} less for each creature card in your graveyard. Another creature you cast enters: trade
/// it for a duplicate that is perpetually a Robot artifact too.
pub fn prototype_x_8() -> CardDefinition {
    let robot = Perpetual {
        card_types: vec![CardType::Artifact],
        creature_types: vec![C::Robot],
        ..Default::default()
    };
    let rebuild = seq(vec![
        Effect::SacrificePermanent { what: Selector::TriggerSource },
        when(
            Predicate::PlayerSacrificedThisResolution(PlayerRef::You),
            seq(vec![
                Effect::ClearLastMoved,
                duplicate(Selector::TriggerSource, onto_yours()),
                perpetually(Selector::LastMoved, robot),
            ]),
        ),
    ]);
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        static_abilities: vec![stat(
            "This spell costs {2} less to cast for each creature card in your graveyard.",
            StaticEffect::SelfCostReducedPerGraveyardCardMatching { filter: R::Creature, per: 2 },
        )],
        triggered_abilities: vec![filtered(
            on(EventKind::EntersBattlefield, EventScope::AnotherOfYours, rebuild),
            Predicate::All(vec![subject(R::Creature), Predicate::TriggerSourceEnteredByCast]),
        )],
        ..legend(creature(
            "Prototype X-8",
            cost(&[generic(8), u(), b()]),
            vec![C::Robot, C::Octopus],
            8,
            8,
        ))
    }
}

/// Razor Demon — {1}{B}{B} 7/7 flier, ward—discard a card. Cast: target opponent drafts a card from its spellbook and may
/// cast it for free.
pub fn razor_demon() -> CardDefinition {
    let bargain = seq(vec![
        Effect::Conjure(Box::new(Conjure {
            who: PlayerRef::Target(0),
            what: Conjured::Draft(book(books::RAZOR_DEMON)),
            count: n(1),
            to: to_your_hand(),
        })),
        Effect::AsPlayer {
            who: PlayerRef::Target(0),
            body: Box::new(Effect::CastWithoutPayingImmediate {
                what: Selector::LastMoved,
                source_zone: Zone::Hand,
                exile_after: false,
                copy: false,
                reduce_generic: 0,
                pay_own_cost: false,
            }),
        },
    ]);
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Ward(WardCost::Discard(1))],
        triggered_abilities: vec![on_cast(target_player(R::OpponentPlayer, bargain))],
        ..creature("Razor Demon", cost(&[generic(1), b(), b()]), vec![C::Demon], 7, 7)
    }
}

/// Reflection Net — {1}{W}{U} Artifact, flash. Enters: exile a creature while it's here. {2}, once: a creature of yours
/// becomes a copy of it.
pub fn reflection_net() -> CardDefinition {
    let caught = Selector::MatchingAmong { inner: arc(Selector::CardExiledWithSource), filter: R::Creature };
    let mirror = Effect::BecomeCopyOf {
        what: tgt(yours(R::Creature)),
        source: caught,
        extra_creature_types: vec![],
        keep_own_triggered: false,
        keep_own_activated: false,
        keep_name: false,
    };
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(Effect::ExileUntilSourceLeaves {
            what: tgt(R::Creature),
            return_to: ExileReturnZone::Battlefield,
        })],
        activated_abilities: vec![once(sorcery_only(act(cost(&[generic(2)]), mirror)))],
        ..card("Reflection Net", cost(&[generic(1), w(), u()]), CardType::Artifact, Effect::Noop)
    }
}

/// Resourceful Collector — {1}{R}{G} 3/3 haste. Your end step: a random non-Food permanent card in your graveyard
/// perpetually becomes a Food artifact too, and you may play it from there.
pub fn resourceful_collector() -> CardDefinition {
    let food = || R::HasArtifactSubtype(ArtifactSubtype::Food);
    let snack = Perpetual {
        card_types: vec![CardType::Artifact],
        artifact_subtypes: vec![ArtifactSubtype::Food],
        activated: vec![ActivatedAbility { exile_self_cost: true, ..act(cost(&[generic(2)]), gain(3)) }],
        ..Default::default()
    };
    let forage = Effect::ChooseOneAtRandomAmong {
        what: in_graveyard(R::PermanentCard.and(food().negate())),
        chosen: Box::new(seq(vec![
            perpetually(chosen_one(), snack),
            Effect::GrantMayPlay {
                what: chosen_one(),
                duration: MayPlayDuration::WhileExiled,
                to_owner: false,
                exile_after: false,
                pay_own_cost: true,
                any_color: false,
            },
        ])),
        other: Box::new(Effect::Noop),
    };
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![end_step(forage)],
        ..creature("Resourceful Collector", cost(&[generic(1), r(), g()]), vec![C::Raccoon, C::Druid], 3, 3)
    }
}

/// Rising Chicane — Artifact Land, tapped if you were the starting player; start your engines. {T}: {C}. Max speed: a 2/2
/// Construct creature in your combats.
pub fn rising_chicane() -> CardDefinition {
    let rev = Effect::BecomeCreature {
        what: Selector::This,
        power: n(2),
        toughness: n(2),
        creature_types: vec![C::Construct],
        keywords: vec![],
        duration: Duration::EndOfTurn,
    };
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Land],
        keywords: vec![Keyword::StartYourEngines],
        static_abilities: vec![stat(
            "If you were the starting player, this land enters tapped.",
            StaticEffect::EntersTappedUnless { applies_to: Selector::This, condition: on_the_draw() },
        )],
        activated_abilities: vec![tap_act(cost(&[]), add(ManaPayload::Colorless(n(1))))],
        triggered_abilities: vec![filtered(begin_combat(rev), at_max_speed())],
        ..card("Rising Chicane", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// Scalesoul Gnome — {3}{R}{W} 3/5 trample, haste. Connects: discover that much. You play a card from exile: a duplicate of it
/// to hand.
pub fn scalesoul_gnome() -> CardDefinition {
    let again = || duplicate(Selector::TriggerSource, to_your_hand());
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Trample, Keyword::Haste],
        triggered_abilities: vec![
            on_combat_damage(Effect::Discover { n: Value::TriggerEventAmount, filter: None }),
            filtered(
                on(EventKind::SpellCast, EventScope::YourControl, again()),
                Predicate::CastSpellFromExile,
            ),
            filtered(
                on(EventKind::LandPlayed, EventScope::YourControl, again()),
                subject(R::EnteredFromExileThisTurn),
            ),
        ],
        ..creature("Scalesoul Gnome", cost(&[generic(3), r(), w()]), vec![C::Gnome], 3, 5)
    }
}

/// Signature Spells — {4}{U}{U} Enchantment. Enters: seek two instant or sorcery cards of mana value 3 into exile. Your
/// upkeep: you may copy one and cast the copy for free.
pub fn signature_spells() -> CardDefinition {
    let sign = Effect::ChooseSomeAmong {
        what: exiled_with_this(R::Any),
        chooser: PlayerRef::You,
        count: n(1),
        up_to: true,
        chosen: Box::new(Effect::CopyCardAndCastFree { what: chosen_one() }),
        other: Box::new(Effect::Noop),
    };
    CardDefinition {
        triggered_abilities: vec![
            etb(seek_to(
                instant_or_sorcery().and(R::ManaValueExactly(3)),
                n(2),
                ZoneDest::ExileWithSourceStamp,
            )),
            upkeep(sign),
        ],
        ..card("Signature Spells", cost(&[generic(4), u(), u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Skyshroud Ambush — {1}{G} Instant. A creature of yours fights one you don't control; if yours wins, draw a card.
pub fn skyshroud_ambush() -> CardDefinition {
    let foe = R::Creature.and(R::ControlledByYou.negate());
    card(
        "Skyshroud Ambush",
        cost(&[generic(1), g()]),
        CardType::Instant,
        seq(vec![
            Effect::Fight {
                attacker: Selector::TargetFiltered { slot: 0, filter: yours(R::Creature) },
                defender: Selector::TargetFiltered { slot: 1, filter: foe },
            },
            Effect::WhenWinsFight {
                winner: Selector::Target(0),
                loser: Selector::Target(1),
                body: Box::new(draw_n(1)),
            },
        ]),
    )
}

/// Sleuth Instructor — {1}{W} 3/2, disguise {1}{W}. It or another of your permanents is turned face up, once ever: seek a
/// non-Elephant creature card of mana value 3 or less and cloak it.
pub fn sleuth_instructor() -> CardDefinition {
    let lead = seq(vec![
        Effect::MarkTriggeredOnce,
        if_moved(
            seek(R::Creature.and(kind(C::Elephant).negate()).and(R::ManaValueAtMost(3))),
            Effect::CloakPileWithTop { what: Selector::LastMoved, count: n(0), tapped: false },
        ),
    ]);
    CardDefinition {
        keywords: vec![Keyword::Disguise(cost(&[generic(1), w()]))],
        triggered_abilities: vec![filtered(
            on(EventKind::TurnedFaceUp, EventScope::YourControl, lead),
            not(Predicate::SourceTriggeredOnce),
        )],
        ..creature("Sleuth Instructor", cost(&[generic(1), w()]), vec![C::Elephant, C::Detective], 3, 2)
    }
}

/// Smog Smasher — {4}{R} 4/4 menace, start your engines. Your creatures connect: a duplicate of a nontoken creature into
/// exile. Max speed, your combat: those cards enter with haste, sacrificed at the next end step.
pub fn smog_smasher() -> CardDefinition {
    let mut trophy = filtered(
        on(
            EventKind::DealsCombatDamageToPlayer,
            EventScope::YourControl,
            duplicate(tgt(R::Creature.and(R::NotToken)), ZoneDest::ExileWithSourceStamp),
        ),
        subject(R::Creature),
    );
    trophy.event = trophy.event.once_per_batch_per_player();
    let rush = if_moved(
        Effect::Move { what: Selector::CardExiledWithSource, to: onto_yours() },
        seq(vec![
            Effect::GrantKeyword {
                what: Selector::LastMoved,
                keyword: Keyword::Haste,
                duration: Duration::Permanent,
            },
            Effect::SacrificeAtNextEndStep { what: Selector::LastMoved },
        ]),
    );
    CardDefinition {
        keywords: vec![Keyword::Menace, Keyword::StartYourEngines],
        triggered_abilities: vec![trophy, filtered(begin_combat(rush), at_max_speed())],
        ..creature("Smog Smasher", cost(&[generic(4), r()]), vec![C::Mutant, C::Berserker], 4, 4)
    }
}

/// Spellchain Scatter — {R} Instant, kicker {U}. Your next instant or sorcery this turn: a duplicate of it to hand; unkicked,
/// it's discarded at your next end step.
pub fn spellchain_scatter() -> CardDefinition {
    let echo = || seq(vec![Effect::ClearLastMoved, duplicate(Selector::TriggerSource, to_your_hand())]);
    let next = |body| Effect::OnYourNextInstantSorceryThisTurn { body: Box::new(body) };
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[u()]))],
        ..card(
            "Spellchain Scatter",
            cost(&[r()]),
            CardType::Instant,
            Effect::If {
                cond: Predicate::SpellWasKicked,
                then: Box::new(next(echo())),
                else_: Box::new(next(seq(vec![echo(), discard_later(DelayedTriggerKind::YourNextEndStep)]))),
            },
        )
    }
}

/// Spotlight Falcon — {2}{W}{W} 4/3 flier. You may collect evidence 5 as you cast it: another to hand.
pub fn spotlight_falcon() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Flying],
        additional_cast_cost: vec![AdditionalCastCost::CollectEvidence { amount: 5, optional: true }],
        triggered_abilities: vec![etb_if(
            Predicate::SpellCollectedEvidence,
            conjure("Spotlight Falcon", to_your_hand()),
        )],
        ..creature("Spotlight Falcon", cost(&[generic(2), w(), w()]), vec![C::Bird], 4, 3)
    }
}

/// Stormforged Armor — {1}{R}{R} Equipment. The wearer's attacks bring a Ball Lightning, tapped and attacking. Equip—pay 3
/// life.
pub fn stormforged_armor() -> CardDefinition {
    let bolt = on_attack(seq(vec![
        conjure("Ball Lightning", onto_battlefield(true)),
        Effect::JoinCombatAttackingChosen { what: Selector::LastMoved, cleanup: Default::default() },
    ]));
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[]))],
        equip_life_cost: 3,
        ..legend(super::cmdr_kit::equipment(
            "Stormforged Armor",
            cost(&[generic(1), r(), r()]),
            EquipBonus { triggered_abilities: vec![bolt], ..Default::default() },
        ))
    }
}

/// Stormkeld Curator // Giant Secrets — {4}{W}{W} 6/6. Enters: Auras from your graveyard and hand attach to it. {X}{U}{U}
/// Instant — Adventure: X random Auras from its spellbook.
pub fn stormkeld_curator() -> CardDefinition {
    let gallery = Effect::PutOntoBattlefieldAttached {
        zones: vec![Zone::Graveyard, Zone::Hand],
        filter: R::HasEnchantmentSubtype(EnchantmentSubtype::Aura),
        host: Some(Selector::This),
        max: None,
        creatures_only: false,
        equipment_unattached: false,
    };
    CardDefinition {
        triggered_abilities: vec![etb(may("Put Auras from your graveyard and hand onto it?", gallery))],
        adventure: Some(Box::new(Adventure {
            name: "Giant Secrets",
            cost: cost(&[x(), u(), u()]),
            card_types: vec![CardType::Instant],
            effect: conjures(Conjured::RandomFrom(book(books::GIANT_SECRETS)), Value::XFromCost, to_your_hand()),
        })),
        ..creature("Stormkeld Curator", cost(&[generic(4), w(), w()]), vec![C::Giant], 6, 6)
    }
}

/// Stroke of Luck — {1}{B} Sorcery. Of your top four cards, a chosen one and its namesakes to hand for 1 life each; the rest
/// to the bottom at random.
pub fn stroke_of_luck() -> CardDefinition {
    let top = |count| Selector::TopOfLibrary { who: PlayerRef::You, count };
    let alike = Selector::MatchingAmong { inner: arc(top(n(4))), filter: R::SameNameAsTarget };
    let taken = || Value::CountOf(arc(Selector::LastMoved));
    let split = seq(vec![
        Effect::ClearLastMoved,
        Effect::Move { what: alike, to: to_your_hand() },
        Effect::LoseLife { who: Selector::You, amount: taken() },
        Effect::BottomInRandomOrder { what: top(Value::Diff(arc(n(4)), arc(taken()))) },
    ]);
    card(
        "Stroke of Luck",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        choose_one_then(
            top(n(4)),
            PlayerRef::You,
            Effect::WithTargets { what: chosen_one(), body: Box::new(split) },
        ),
    )
}

/// Subversive Acolyte — {1}{B} 2/3. {2}, pay 2 life, once: a Human Cleric with +1/+1 and lifelink, or a Phyrexian with +3/+2,
/// trample and "Dealt damage: sacrifice that many permanents."
pub fn subversive_acolyte() -> CardDefinition {
    let duration = Duration::Permanent;
    let becomes = |types, (p, t), keyword| {
        vec![
            Effect::BecomeCreatureType { what: Selector::This, creature_types: types, duration },
            Effect::PumpPT { what: Selector::This, power: n(p), toughness: n(t), duration },
            Effect::GrantKeyword { what: Selector::This, keyword, duration },
        ]
    };
    let faithful = becomes(vec![C::Human, C::Cleric], (1, 1), Keyword::Lifelink);
    let mut compleat = becomes(vec![C::Phyrexian], (3, 2), Keyword::Trample);
    compleat.push(Effect::GrantTriggeredAbility {
        what: Selector::This,
        trigger: Box::new(on_self(
            EventKind::DealtDamage,
            Effect::Sacrifice { who: Selector::You, count: Value::TriggerEventAmount, filter: R::Permanent },
        )),
        duration,
    });
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            life_cost: 2,
            ..once(act(cost(&[generic(2)]), Effect::ChooseMode(vec![seq(faithful), seq(compleat)])))
        }],
        ..creature("Subversive Acolyte", cost(&[generic(1), b()]), vec![C::Human], 2, 3)
    }
}

/// Sundering Sentinel — {2}{R}{R}{W}{W} 6/7, intensity 2. Enters: that much damage and life, then it intensifies. Your end
/// step: exiled until your next upkeep, back with haste.
pub fn sundering_sentinel() -> CardDefinition {
    let there = Predicate::EntityMatches { what: Selector::Target(0), filter: R::InExile };
    let back = when(
        there,
        seq(vec![
            Effect::Move {
                what: Selector::Target(0),
                to: ZoneDest::Battlefield { controller: PlayerRef::OwnerOfMoved, tapped: false },
            },
            Effect::GrantKeyword {
                what: Selector::Target(0),
                keyword: Keyword::Haste,
                duration: Duration::Permanent,
            },
        ]),
    );
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        intensity: 2,
        triggered_abilities: vec![
            etb(seq(vec![
                dmg(target_any(), Value::SourceIntensity),
                gain_by(Value::SourceIntensity),
                intensify(Selector::This, n(1)),
            ])),
            end_step(seq(vec![
                Effect::Exile { what: Selector::This },
                Effect::DelayUntilWithCapture {
                    kind: DelayedTriggerKind::YourNextUpkeep,
                    capture: Selector::This,
                    body: Box::new(back),
                },
            ])),
        ],
        ..creature(
            "Sundering Sentinel",
            cost(&[generic(2), r(), r(), w(), w()]),
            vec![C::Construct],
            6,
            7,
        )
    }
}

/// Syr Joshua and Syr Saxon — {G}{W} 2/3 double team. Exactly two of them share the board, and each other one has battle cry.
pub fn syr_joshua_and_syr_saxon() -> CardDefinition {
    let us = || named("Syr Joshua and Syr Saxon");
    let legends = || us().and(R::HasSupertype(crate::card::Supertype::Legendary));
    let pair = Predicate::All(vec![control_n(legends(), 2), not(control_n(legends(), 3))]);
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::DoubleTeam)],
        static_abilities: vec![
            stat(
                "If you control exactly two legendary permanents named Syr Joshua and Syr Saxon, the \"legend rule\" \
                 doesn't apply to them.",
                StaticEffect::WhileCondition {
                    condition: pair,
                    inner: Box::new(StaticEffect::LegendRuleDoesntApplyToYourMatching(us())),
                },
            ),
            stat(
                "Each other creature you control named Syr Joshua and Syr Saxon has battle cry.",
                StaticEffect::GrantTriggeredAbility {
                    filter: yours(R::Creature).and(us()).and(R::OtherThanSource),
                    ability: Box::new(battle_cry(1)),
                },
            ),
        ],
        ..legend(creature("Syr Joshua and Syr Saxon", cost(&[g(), w()]), vec![C::Human, C::Knight], 2, 3))
    }
}

/// Snarlfang Vermin — {B} 2/1. Combat damage to a creature that lives: it's suspected and perpetually gains this ability. In
/// your graveyard: an opponent's suspected creature dies, and they lose 1 life.
pub fn snarlfang_vermin() -> CardDefinition {
    let alive = Predicate::EntityMatches { what: Selector::Target(0), filter: R::OnBattlefield };
    let infect = when(
        alive,
        seq(vec![
            Effect::Suspect { what: Selector::Target(0) },
            perpetually(Selector::Target(0), Perpetual { this_ability: true, ..Default::default() }),
        ]),
    );
    CardDefinition {
        triggered_abilities: vec![
            on_self(EventKind::DealsCombatDamageToCreature, infect),
            filtered(
                on(
                    EventKind::CreatureDied,
                    EventScope::FromYourGraveyardAnyPlayer,
                    lose(player(PlayerRef::ControllerOf(arc(Selector::TriggerSource))), 1),
                ),
                subject(theirs(R::Creature).and(R::IsSuspected)),
            ),
        ],
        ..creature("Snarlfang Vermin", cost(&[b()]), vec![C::Rat], 2, 1)
    }
}

/// Sibsig's Artisan — {1}{B} 3/2. Renew — {1}{B}{B}, exile it from your graveyard: three +1/+1 counters on a creature of
/// yours, which perpetually gains this ability.
pub fn sibsigs_artisan() -> CardDefinition {
    let renew = seq(vec![
        put(tgt(yours(R::Creature)), CounterType::PlusOnePlusOne, 3),
        perpetually(Selector::Target(0), Perpetual { this_ability: true, ..Default::default() }),
    ]);
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            exile_self_cost: true,
            sorcery_speed: true,
            ..act(cost(&[generic(1), b(), b()]), renew)
        }],
        ..creature("Sibsig's Artisan", cost(&[generic(1), b()]), vec![C::Human, C::Artificer], 3, 2)
    }
}

/// Herald's Reveille — {U} Sorcery. Draw a card; if a permanent of yours explored this turn, seek a Merfolk card instead.
pub fn heralds_reveille() -> CardDefinition {
    card(
        "Herald's Reveille",
        cost(&[u()]),
        CardType::Sorcery,
        Effect::If {
            cond: Predicate::ExploredThisTurn { who: PlayerRef::You },
            then: Box::new(seek(kind(C::Merfolk))),
            else_: Box::new(draw_n(1)),
        },
    )
}

/// Loch Larent — Land, enters tapped. {T}: {U}. {1}{U}, {T}, your turn, once: scry 3, and target opponent's next creature
/// spell enters tapped and stunned.
pub fn loch_larent() -> CardDefinition {
    let sink = seq(vec![
        Effect::SpellEntersWithCounters { what: Selector::TriggerSource, kind: CounterType::Stun, amount: n(1) },
        Effect::SpellEntersTapped { what: Selector::TriggerSource },
    ]);
    let dip = seq(vec![
        Effect::Scry { who: PlayerRef::You, amount: n(3) },
        target_player(
            R::OpponentPlayer,
            Effect::AsPlayer {
                who: PlayerRef::Target(0),
                body: Box::new(boon(you_cast(R::Creature, sink))),
            },
        ),
    ]);
    CardDefinition {
        static_abilities: vec![stat(
            "This land enters tapped.",
            StaticEffect::EntersTapped { applies_to: Selector::This },
        )],
        activated_abilities: vec![
            tap_act(cost(&[]), add(ManaPayload::Colors(vec![Color::Blue]))),
            once(ActivatedAbility {
                condition: Some(super::cmdr_kit::your_turn()),
                ..tap_act(cost(&[generic(1), u()]), dip)
            }),
        ],
        ..card("Loch Larent", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// Underbridge Warlock — {3}{B}{B} 5/4 deathtouch. Enters: a boon, each opponent loses 5 and you gain 5 at your end step if
/// three creatures died. Your end step, holding a boon: mill three, draw, lose 2.
pub fn underbridge_warlock() -> CardDefinition {
    let toll = Predicate::ValueAtLeast(Value::CreaturesDiedThisTurnTotal, n(3));
    let due = filtered(end_step(seq(vec![lose(opponents(), 5), gain(5)])), toll);
    let dig = seq(vec![Effect::Mill { who: Selector::You, amount: n(3) }, draw_n(1), lose(Selector::You, 2)]);
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![
            etb(boon(due)),
            filtered(end_step(dig), Predicate::HasBoon { who: PlayerRef::You }),
        ],
        ..creature("Underbridge Warlock", cost(&[generic(3), b(), b()]), vec![C::Ogre, C::Warlock], 5, 4)
    }
}

/// Spara's Bodyguard — {G}{W}{U} 3/3. Enters: a creature card in your hand perpetually enters with a shield counter, or this
/// takes one. Each combat it gets +1/+1 for each shield counter among your other creatures.
pub fn sparas_bodyguard() -> CardDefinition {
    let guarded = || Perpetual { enters_with: Some((CounterType::Shield, 1)), ..Default::default() };
    let shields = || Value::CountersOn {
        what: arc(each(yours(R::Creature).and(R::OtherThanSource))),
        kind: CounterType::Shield,
    };
    let keep = put(Selector::This, CounterType::Shield, 1);
    let detail = Effect::If {
        cond: Predicate::SelectorExists(in_hand(R::Creature)),
        then: Box::new(Effect::MayDoElse {
            description: "Give a creature card in your hand a shield counter to enter with?".into(),
            body: Box::new(choose_in_hand(R::Creature, |it| perpetually(it, guarded()))),
            else_: Box::new(keep.clone()),
        }),
        else_: Box::new(keep),
    };
    CardDefinition {
        triggered_abilities: vec![
            etb(detail),
            on(
                EventKind::StepBegins(crate::game::types::TurnStep::BeginCombat),
                EventScope::AnyPlayer,
                pump_by(Selector::This, shields(), shields()),
            ),
        ],
        ..creature("Spara's Bodyguard", cost(&[g(), w(), u()]), vec![C::Rhino, C::Warrior], 3, 3)
    }
}

/// Ichor Aberration — {1}{U}{B} 3/3 flying, defender; at power 7 it can attack. You proliferate, it in play or in your
/// graveyard: perpetually +1/+1, and castable from your graveyard this turn.
pub fn ichor_aberration() -> CardDefinition {
    let swell = || {
        seq(vec![
            perpetual_pump(Selector::This, 1, 1),
            when(
                Predicate::EntityMatches { what: Selector::This, filter: R::InGraveyard },
                Effect::GrantMayPlay {
                    what: Selector::This,
                    duration: MayPlayDuration::EndOfThisTurn,
                    to_owner: false,
                    exile_after: false,
                    pay_own_cost: true,
                    any_color: false,
                },
            ),
        ])
    };
    let huge = Predicate::EntityMatches { what: Selector::This, filter: R::PowerAtLeast(7) };
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Defender],
        static_abilities: vec![stat(
            "As long as this creature's power is 7 or greater, it can attack as though it didn't have defender.",
            StaticEffect::CanAttackIgnoringDefenderWhile { condition: huge },
        )],
        triggered_abilities: vec![
            on(EventKind::Proliferated, EventScope::YourControl, swell()),
            on(EventKind::Proliferated, EventScope::FromYourGraveyard, swell()),
        ],
        ..creature("Ichor Aberration", cost(&[generic(1), u(), b()]), vec![C::Phyrexian, C::Horror], 3, 3)
    }
}

/// Hex, Kellan's Companion — {1}{G} 1/1 haste. An Adventure spell of yours perpetually grows it, in exile too, and exiles it
/// with a fetch counter. A spell cast from exile fetches it back.
pub fn hex_kellans_companion() -> CardDefinition {
    let there = || Predicate::EntityMatches { what: Selector::This, filter: R::OnBattlefield };
    let venture = seq(vec![
        perpetual_pump(Selector::This, 1, 1),
        when(
            there(),
            seq(vec![
                Effect::Exile { what: Selector::This },
                put(Selector::This, CounterType::Fetch, 1),
            ]),
        ),
    ]);
    let fetched = || Predicate::SourceHasCountersAtLeast { counter: CounterType::Fetch, n: 1 };
    let quest = filtered(
        on(EventKind::SpellCast, EventScope::YourControl, venture),
        Predicate::CastSpellIsAdventure,
    );
    let mut abilities = in_exile_too(quest);
    abilities.push(while_exiled(filtered(
        on(
            EventKind::SpellCast,
            EventScope::YourControl,
            when(fetched(), Effect::Move { what: Selector::This, to: onto_yours() }),
        ),
        Predicate::All(vec![Predicate::CastSpellFromExile, fetched()]),
    )));
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: abilities,
        ..legend(creature("Hex, Kellan's Companion", cost(&[generic(1), g()]), vec![C::Dog], 1, 1))
    }
}

/// High Fae Prankster — {2}{U}{B} 1/4 flying, deathtouch. Enters, up to one: two creatures perpetually trade base power; or
/// it is perpetually a 4/1.
pub fn high_fae_prankster() -> CardDefinition {
    let trade = Effect::ExchangeBasePowerPerpetually {
        a: Selector::TargetFiltered { slot: 0, filter: R::Creature },
        b: Selector::TargetFiltered { slot: 1, filter: R::Creature.and(R::OtherThanTargetSlot(0)) },
    };
    let stretch =
        perpetually(Selector::This, Perpetual { base_pt: Some((n(4), n(1))), ..Default::default() });
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Deathtouch],
        triggered_abilities: vec![etb(Effect::ChooseMode(vec![trade, stretch, Effect::Noop]))],
        ..creature("High Fae Prankster", cost(&[generic(2), u(), b()]), vec![C::Faerie, C::Rogue], 1, 4)
    }
}

/// Rampaging Ursaguana — {4}{G}{G} 4/4 trample, ward {2}, haste, disguise {2}{G}{G}; +2/+2 for each time it has attacked this
/// game.
pub fn rampaging_ursaguana() -> CardDefinition {
    CardDefinition {
        keywords: vec![
            Keyword::Trample,
            Keyword::Ward(WardCost::generic(2)),
            Keyword::Haste,
            Keyword::Disguise(cost(&[generic(2), g(), g()])),
        ],
        static_abilities: vec![stat(
            "This creature gets +2/+2 for each time this creature attacked this game.",
            StaticEffect::PumpSelfByValue {
                amount: Value::TimesSourceAttackedThisGame,
                per_power: 2,
                per_toughness: 2,
            },
        )],
        ..creature("Rampaging Ursaguana", cost(&[generic(4), g(), g()]), vec![C::Bear, C::Lizard, C::Mutant], 4, 4)
    }
}

/// Opulent Clomper — {1}{G}, its size the colors among your permanents. Your upkeep: it becomes one more color, at random.
pub fn opulent_clomper() -> CardDefinition {
    let hues = || Value::DistinctColorsAmong(arc(each(yours(R::Permanent))));
    let missing = R::AllColors.negate();
    CardDefinition {
        static_abilities: vec![stat(
            "This creature's power and toughness are each equal to the number of colors among permanents you control.",
            StaticEffect::SelfBasePtFromValue { power: hues(), toughness: hues() },
        )],
        triggered_abilities: vec![upkeep(when(
            Predicate::EntityMatches { what: Selector::This, filter: missing },
            Effect::GainRandomMissingColor { what: Selector::This },
        ))],
        ..creature("Opulent Clomper", cost(&[generic(1), g()]), vec![C::Ouphe], 0, 0)
    }
}

/// Menagerie Curator — {1}{G} 1/3. {T}: any color, for a creature spell. A creature spell that shares no type with a creature
/// card in your library draws a card.
pub fn menagerie_curator() -> CardDefinition {
    let kin = Predicate::AnySharesCreatureTypeWithTriggerSource(in_library(R::Creature));
    let pool = ManaPayload::Restricted(
        Box::new(ManaPayload::AnyOneColor(n(1))),
        crate::mana::SpendRestriction::CreatureOnly,
    );
    CardDefinition {
        activated_abilities: vec![tap_act(cost(&[]), add(pool))],
        triggered_abilities: vec![filtered(
            on(EventKind::SpellCast, EventScope::YourControl, draw_n(1)),
            Predicate::All(vec![
                Predicate::CastSpellMatches(R::Creature),
                not(kin),
            ]),
        )],
        ..creature("Menagerie Curator", cost(&[generic(1), g()]), vec![C::Human, C::Citizen], 1, 3)
    }
}

/// Oyaminartok, Polar Werebear — {2}{G}{G} 4/5, hexproof until it has dealt damage. Connects: a Food. {U}, sacrifice a Food:
/// draft from its spellbook, then {U}{U}{U} for blue creature spells.
pub fn oyaminartok_polar_werebear() -> CardDefinition {
    let tide = ManaPayload::Restricted(
        Box::new(ManaPayload::OfColor(Color::Blue, n(3))),
        crate::mana::SpendRestriction::CreatureSpellOfColor(Color::Blue),
    );
    let fish = seq(vec![
        draft_to_hand(books::OYAMINARTOK),
        Effect::ReflexiveTrigger { body: Box::new(add(tide)) },
    ]);
    CardDefinition {
        static_abilities: vec![stat(
            "Oyaminartok has hexproof as long as it hasn't dealt damage yet.",
            StaticEffect::SelfHasKeywordIf {
                keyword: Keyword::Hexproof,
                condition: not(Predicate::SourceHasDealtDamage),
            },
        )],
        triggered_abilities: vec![on_combat_damage(mint(n(1), crabomination_base::tokens::food_token()))],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::HasArtifactSubtype(ArtifactSubtype::Food), 1)),
            ..act(cost(&[u()]), fish)
        }],
        ..legend(creature(
            "Oyaminartok, Polar Werebear",
            cost(&[generic(2), g(), g()]),
            vec![C::Giant, C::Bear],
            4,
            5,
        ))
    }
}

/// Outfitted Jouster — {2}{B}{R} 2/2. Enters wearing a Steelclaw Lance and a Brawler's Plate. While equipped, damage to it is
/// prevented for an Equipment on it.
pub fn outfitted_jouster() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![
            conjures(Conjured::Named(book(&["Steelclaw Lance", "Brawler's Plate"])), n(1), onto_yours()),
            Effect::Attach { what: Selector::LastMoved, to: Selector::This },
        ]))],
        static_abilities: vec![stat(
            "If damage would be dealt to this creature while it's equipped, prevent that damage. When damage is prevented \
             this way, sacrifice an Equipment attached to this creature.",
            StaticEffect::PreventDamageToSelfSacrificingEquipment,
        )],
        ..creature("Outfitted Jouster", cost(&[generic(2), b(), r()]), vec![C::Human, C::Knight], 2, 2)
    }
}

/// Providence of Night — {W/U}{U/B}{B/R}{R/G}{G/W} 5/5, protection from monocolored. A spell of yours with hybrid mana in its
/// cost is copied.
pub fn providence_of_night() -> CardDefinition {
    use Color::{Black, Blue, Green, Red, White};
    let pair = crate::mana::hybrid;
    CardDefinition {
        keywords: vec![Keyword::ProtectionFromMonocolored],
        triggered_abilities: vec![you_cast(
            R::HasHybridManaInCost,
            Effect::CopySpellMayChooseTargets { what: Selector::TriggerSource, count: n(1) },
        )],
        ..legend(creature(
            "Providence of Night",
            cost(&[pair(White, Blue), pair(Blue, Black), pair(Black, Red), pair(Red, Green), pair(Green, White)]),
            vec![C::Spirit, C::Avatar],
            5,
            5,
        ))
    }
}

/// Sala, Deck Boss — {1}{U}{R} 3/3. Your creatures with exhaust abilities have haste, and an exhaust ability that makes no
/// mana is copied.
pub fn sala_deck_boss() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Each creature you control with an exhaust ability has haste.",
            StaticEffect::GrantKeyword {
                applies_to: each(yours(R::Creature).and(R::HasExhaustAbility)),
                keyword: Keyword::Haste,
            },
        )],
        triggered_abilities: vec![on(
            EventKind::AbilityActivatedWith(crate::effect::ActivationTrait::Exhaust),
            EventScope::YourControl,
            Effect::CopyActivatedAbilityMayChooseTargets,
        )],
        ..legend(creature("Sala, Deck Boss", cost(&[generic(1), u(), r()]), vec![C::Squid, C::Pirate], 3, 3))
    }
}

/// Nylea's Oracle — {G}{G} 3/1. Enters: as many more into your library as your devotion to green; with more cards there than
/// you started with, your creatures get +X/+X and haste.
pub fn nyleas_oracle() -> CardDefinition {
    let all = || each(yours(R::Creature));
    let grove = Effect::WithX {
        x: Value::DevotionTo(vec![Color::Green]),
        body: Box::new(seq(vec![
            conjures(
                Conjured::Named(book(&["Nylea's Oracle"])),
                Value::XFromCost,
                into_library(crate::effect::LibraryPosition::Shuffled),
            ),
            when(
                Predicate::ValueAtLeast(
                    Value::LibrarySizeOf(PlayerRef::You),
                    Value::Sum(vec![Value::StartingDeckSizeOf(PlayerRef::You), n(1)]),
                ),
                seq(vec![
                    pump_by(all(), Value::XFromCost, Value::XFromCost),
                    grant_eot(all(), Keyword::Haste),
                ]),
            ),
        ])),
    };
    CardDefinition {
        triggered_abilities: vec![etb(grove)],
        ..creature("Nylea's Oracle", cost(&[g(), g()]), vec![C::Centaur, C::Druid], 3, 1)
    }
}

/// Harrowing Swarm — {1}{G} Sorcery. Manifest dread; your face-down creatures cost {2} less to turn up and get a +1/+1
/// counter when they are.
pub fn harrowing_swarm() -> CardDefinition {
    let bigger = on_self(
        EventKind::TurnedFaceUp,
        when(
            Predicate::EntityMatches { what: Selector::This, filter: R::Creature },
            put(Selector::This, CounterType::PlusOnePlusOne, 1),
        ),
    );
    card(
        "Harrowing Swarm",
        cost(&[generic(1), g()]),
        CardType::Sorcery,
        seq(vec![
            Effect::ManifestDread { who: PlayerRef::You },
            Effect::FaceUpCostsLess { what: each(yours(R::Creature.and(R::FaceDown))), amount: 2 },
            Effect::GrantTriggeredAbility {
                what: each(yours(R::Creature.and(R::FaceDown))),
                trigger: Box::new(bigger),
                duration: Duration::Permanent,
            },
        ]),
    )
}
