//! Magic: The Gathering Arena's own cards: conjure, spellbooks and
//! intensity. Tests in `tests/recent_b/alchemy_b.rs`.

use super::alchemy_books as books;
use super::alchemy_kit::*;
use super::cmdr_kit::{
    act, arc, aura, card, control, control_n, creature, discards, dmg, each, end_step, filtered, gain,
    grant_eot, grow, kind, lose, may, mint, n, named, not, on, on_self, pump, put, sac_act, seq, stat,
    subject, tap_act, tgt, token, up_to, upkeep, when, you_cast, your_turn, yours,
};
use crate::card::{
    CardDefinition, CardType, CounterType, CreatureType as C, DynamicPt, EquipBonus, EventKind,
    EventScope, Keyword, LandType, MayPlayDuration, PlaneswalkerSubtype, Predicate, SelectionRequirement as R,
    Subtypes, Supertype, TriggeredAbility, WardCost,
};
use crate::effect::shortcut::{
    choose_one_then, chosen_one, etb, on_attack, on_dies, repartee, unearth, warp,
};
use crate::effect::{
    ActivatedAbility, Conjured, DelayedTriggerKind, Effect, KeywordAct, LibraryPosition, LoyaltyAbility,
    ManaPayload, Perpetual, PlayerRef, Selector, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, SpendRestriction, b, cost, g, generic, hybrid, r, u, w, x};
use crate::sets::enters_tapped;

fn legend(d: CardDefinition) -> CardDefinition {
    CardDefinition { supertypes: vec![Supertype::Legendary], ..d }
}

fn once_each_turn(mut t: TriggeredAbility) -> TriggeredAbility {
    t.event.once_per_turn = true;
    t
}

fn once_per_batch(mut t: TriggeredAbility) -> TriggeredAbility {
    t.event.once_per_batch = true;
    t
}

/// "This ability triggers only once."
fn only_once(mut t: TriggeredAbility) -> TriggeredAbility {
    let fresh = || not(Predicate::SourceTriggeredOnce);
    t.event.filter = Some(match t.event.filter.take() {
        Some(f) => Predicate::All(vec![fresh(), f]),
        None => fresh(),
    });
    t.effect = when(fresh(), seq(vec![Effect::MarkTriggeredOnce, t.effect]));
    t
}

fn enters_yours(filter: R, effect: Effect) -> TriggeredAbility {
    filtered(on(EventKind::EntersBattlefield, EventScope::YourControl, effect), subject(filter))
}

fn second_main(cond: Predicate, effect: Effect) -> TriggeredAbility {
    on(EventKind::StepBegins(TurnStep::PostCombatMain), EventScope::YourControl, when(cond, effect))
}

fn begin_combat(effect: Effect) -> TriggeredAbility {
    on(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::YourControl, effect)
}

fn draft(names: &[&str], to: ZoneDest) -> Effect {
    conjures(Conjured::Draft(book(names)), n(1), to)
}

fn draft_to_hand(names: &[&str]) -> Effect {
    draft(names, to_your_hand())
}

/// "Until end of turn, you may [cast / play] that card", at its cost.
fn playable(duration: MayPlayDuration, free: bool) -> Effect {
    Effect::GrantMayPlay {
        what: Selector::LastMoved,
        duration,
        to_owner: false,
        exile_after: false,
        pay_own_cost: !free,
        any_color: false,
    }
}

fn crews_better() -> crate::card::StaticAbility {
    stat(
        "This creature crews Vehicles as though its power were 2 greater.",
        StaticEffect::CrewPowerBonus { applies_to: Selector::This, amount: 2 },
    )
}

/// "Conjure a card named [name] into your hand" as this enters.
fn brings(name: &str) -> TriggeredAbility {
    etb(conjure(name, to_your_hand()))
}

// ── Conjure ─────────────────────────────────────────────────────────────────

/// Corpseweaver Prodigy — {2}{B} 2/4 deathtouch. Your opponents' dying creatures are exiled. Infusion: a Bridge from
/// Below into your graveyard at your second main phase if you gained life.
pub fn corpseweaver_prodigy() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        static_abilities: vec![stat(
            "If a creature an opponent controls would die, exile it instead.",
            StaticEffect::ExileDyingOpponentCreatures { when_you_do: None, tokens_too: true },
        )],
        triggered_abilities: vec![second_main(
            Predicate::PlayerGainedLifeThisTurn { who: PlayerRef::You },
            conjure("Bridge from Below", ZoneDest::Graveyard),
        )],
        ..creature("Corpseweaver Prodigy", cost(&[generic(2), b()]), vec![C::Treefolk, C::Warlock], 2, 4)
    }
}

/// Motivated Muralist — {1}{R} 2/1 improvise. Enters: an Inspiring Statuary into your hand.
pub fn motivated_muralist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Improvise],
        triggered_abilities: vec![brings("Inspiring Statuary")],
        ..creature("Motivated Muralist", cost(&[generic(1), r()]), vec![C::Dwarf, C::Bard], 2, 1)
    }
}

/// Jet Collector — {1}{G} 2/2. Second main phase with four cards in your graveyard, once: a Mox Jet. {X}{B}, sorcery
/// speed: a creature card with mana value X back to the battlefield with a finality counter.
pub fn jet_collector() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![only_once(filtered(
            on(
                EventKind::StepBegins(TurnStep::PostCombatMain),
                EventScope::YourControl,
                conjure("Mox Jet", to_your_hand()),
            ),
            super::cmdr_kit::buried(R::Any, 4),
        ))],
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            ..act(
                cost(&[x(), b()]),
                seq(vec![
                    Effect::Move {
                        what: tgt(R::Creature.and(R::InYourGraveyard).and(R::ManaValueExactlyXFromCost)),
                        to: onto_battlefield(false),
                    },
                    put(Selector::Target(0), CounterType::Finality, 1),
                ]),
            )
        }],
        ..creature("Jet Collector", cost(&[generic(1), g()]), vec![C::Merfolk, C::Scout], 2, 2)
    }
}

/// Foundry Groundbreaker — {3}{G} 3/4. Enters: sacrifice a land, then two Mishra's Foundries onto the battlefield
/// tapped.
pub fn foundry_groundbreaker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![
            Effect::Sacrifice { who: Selector::You, count: n(1), filter: R::Land },
            conjure_n("Mishra's Foundry", 2, onto_battlefield(true)),
        ]))],
        ..creature("Foundry Groundbreaker", cost(&[generic(3), g()]), vec![C::Human, C::Artificer], 3, 4)
    }
}

/// Dragonfly Pilot — {W} 1/1. Enters: a Dragonfly Suit into your hand. Crews as though its power were 2 greater.
pub fn dragonfly_pilot() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![brings("Dragonfly Suit")],
        static_abilities: vec![crews_better()],
        ..creature("Dragonfly Pilot", cost(&[w()]), vec![C::Fox, C::Pilot], 1, 1)
    }
}

/// Paradigm Shifter — {1}{U}{R} 2/2. Enters: a Paradigm of your choice into your hand. {T}: two mana in any
/// combination, for instants and sorceries.
pub fn paradigm_shifter() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(conjures(
            Conjured::ChosenFrom(book(books::PARADIGM_SHIFTER)),
            n(1),
            to_your_hand(),
        ))],
        activated_abilities: vec![tap_act(
            ManaCost::default(),
            Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Restricted(
                    Box::new(ManaPayload::AnyColors(n(2))),
                    SpendRestriction::InstantSorceryOnly,
                ),
            },
        )],
        ..creature("Paradigm Shifter", cost(&[generic(1), u(), r()]), vec![C::Human, C::Wizard], 2, 2)
    }
}

/// Boneyard Aberration — {4}{B} 3/3. Dies: exile it for three Reassembling Skeletons in your graveyard.
pub fn boneyard_aberration() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(when(
            Predicate::EntityMatches { what: Selector::This, filter: R::InGraveyard },
            seq(vec![
                Effect::Exile { what: Selector::This },
                conjure_n("Reassembling Skeleton", 3, ZoneDest::Graveyard),
            ]),
        ))],
        ..creature("Boneyard Aberration", cost(&[generic(4), b()]), vec![C::Skeleton, C::Dog], 3, 3)
    }
}

/// Current Curriculum — {1}{W} Enchantment. Your end step with two tapped creatures: a Stonybrook Schoolmaster onto the
/// battlefield tapped. Your first Merfolk spell each turn has convoke.
pub fn current_curriculum() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "The first Merfolk spell you cast each turn has convoke.",
            StaticEffect::WhileCondition {
                condition: not(Predicate::CastMatchingSpellThisTurn {
                    who: PlayerRef::You,
                    filter: kind(C::Merfolk),
                }),
                inner: Box::new(StaticEffect::GrantConvokeToSpells { filter: kind(C::Merfolk) }),
            },
        )],
        triggered_abilities: vec![end_step(when(
            control_n(R::Creature.and(R::Tapped), 2),
            conjure("Stonybrook Schoolmaster", onto_battlefield(true)),
        ))],
        ..card("Current Curriculum", cost(&[generic(1), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Overcooked — {2}{R} Enchantment. No one gains life. Your end step: a Food, or with celebration a Food Fight.
pub fn overcooked() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Players can't gain life.",
            StaticEffect::PlayerCannotGainLife { target: crate::effect::PlayerStaticTarget::EachPlayer },
        )],
        triggered_abilities: vec![end_step(Effect::If {
            cond: Predicate::CelebrationActive { who: PlayerRef::You },
            then: Box::new(conjure("Food Fight", onto_battlefield(false))),
            else_: Box::new(mint(n(1), crate::game::effects::food_token())),
        })],
        ..card("Overcooked", cost(&[generic(2), r()]), CardType::Enchantment, Effect::Noop)
    }
}

/// "For each number between 1 and X, conjure a random [kind] card with that mana value onto the battlefield."
fn imitations(name: &'static str, mana: ManaCost, of: R) -> CardDefinition {
    CardDefinition {
        x_nonzero: true,
        ..card(
            name,
            mana,
            CardType::Sorcery,
            conjures(Conjured::RandomPerManaValueUpToX(of), n(1), onto_battlefield(false)),
        )
    }
}

/// Ornate Imitations — {X}{G}{U} Sorcery. A random creature card of each mana value from 1 to X.
pub fn ornate_imitations() -> CardDefinition {
    imitations("Ornate Imitations", cost(&[x(), g(), u()]), R::Creature)
}

/// Salvaged Imitations — {X}{R}{G} Sorcery. A random artifact card of each mana value from 1 to X.
pub fn salvaged_imitations() -> CardDefinition {
    imitations("Salvaged Imitations", cost(&[x(), r(), g()]), R::Artifact)
}

/// Expansive Reapplication — {X}{G}{U} Instant. Counter target spell; a random creature card with mana value X onto
/// the battlefield.
pub fn expansive_reapplication() -> CardDefinition {
    CardDefinition {
        x_nonzero: true,
        ..card(
            "Expansive Reapplication",
            cost(&[x(), g(), u()]),
            CardType::Instant,
            seq(vec![
                Effect::CounterSpell { what: tgt(R::IsSpellOnStack) },
                conjures(
                    Conjured::RandomMatching(R::Creature.and(R::ManaValueExactlyXFromCost)),
                    n(1),
                    onto_battlefield(false),
                ),
            ]),
        )
    }
}

/// Anina, Natural Parallelist — {1}{G}{U} 1/3. You cast a spell with {X}: a random creature card with mana value X onto
/// the battlefield. {T}: {G}{U} for such spells.
pub fn anina_natural_parallelist() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::SpellCast,
                EventScope::YourControl,
                conjures(
                    Conjured::RandomMatching(R::Creature.and(R::ManaValueExactlyXFromCost)),
                    n(1),
                    onto_battlefield(false),
                ),
            ),
            Predicate::CastSpellHasX,
        )],
        activated_abilities: vec![tap_act(
            ManaCost::default(),
            Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Restricted(
                    Box::new(ManaPayload::Colors(vec![Color::Green, Color::Blue])),
                    SpendRestriction::XCostsOnly,
                ),
            },
        )],
        ..legend(creature(
            "Anina, Natural Parallelist",
            cost(&[generic(1), g(), u()]),
            vec![C::Human, C::Wizard],
            1,
            3,
        ))
    }
}

/// Shoreline Scout — {U} 1/1. Enters: you may exile a Merfolk or land card from your hand for a Tropical Island. +1/+0
/// while another Merfolk or an Island entered under your control this turn.
pub fn shoreline_scout() -> CardDefinition {
    let fuel = || kind(C::Merfolk).or(R::Land);
    CardDefinition {
        triggered_abilities: vec![etb(when(
            Predicate::SelectorExists(in_hand(fuel())),
            may(
                "Exile a Merfolk or land card from your hand for a Tropical Island?",
                seq(vec![
                    choose_in_hand(fuel(), |it| Effect::Exile { what: it }),
                    conjure("Tropical Island", to_your_hand()),
                ]),
            ),
        ))],
        static_abilities: vec![stat(
            "As long as another Merfolk or an Island entered under your control this turn, this gets +1/+0.",
            super::cmdr_kit::self_if(
                control(
                    R::EnteredThisTurn.and(
                        kind(C::Merfolk).and(R::OtherThanSource).or(R::HasLandType(LandType::Island)),
                    ),
                ),
                1,
                0,
                vec![],
            ),
        )],
        ..creature("Shoreline Scout", cost(&[u()]), vec![C::Merfolk, C::Scout], 1, 1)
    }
}

/// Swarm Saboteur — {1}{B} 2/2 deathtouch, ninjutsu {B}. Connects: a Virus Beetle into your hand.
pub fn swarm_saboteur() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Ninjutsu(cost(&[b()])), Keyword::Deathtouch],
        triggered_abilities: vec![on_combat_damage(conjure("Virus Beetle", to_your_hand()))],
        ..creature("Swarm Saboteur", cost(&[generic(1), b()]), vec![C::Human, C::Ninja], 2, 2)
    }
}

/// Mothlight Processionist — {1}{W} 2/2. Your enchantment spells have convoke. Eerie: another Processionist into your
/// hand, discarded at the next end step.
pub fn mothlight_processionist() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Enchantment spells you cast have convoke.",
            StaticEffect::GrantConvokeToSpells { filter: R::Enchantment },
        )],
        triggered_abilities: crate::effect::shortcut::eerie(seq(vec![
            conjure("Mothlight Processionist", to_your_hand()),
            discard_later(DelayedTriggerKind::NextEndStep),
        ])),
        ..creature("Mothlight Processionist", cost(&[generic(1), w()]), vec![C::Human, C::Cleric], 2, 2)
    }
}

/// Landlore Navigator — {1}{U} 2/1. Attacks: a Map. Your end step with two artifacts entered this turn: a Thieving
/// Magpie onto the battlefield.
pub fn landlore_navigator() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            on_attack(mint(n(1), crabomination_base::tokens::map_token())),
            end_step(when(
                Predicate::ValueAtLeast(Value::ArtifactsEnteredThisTurn(PlayerRef::You), n(2)),
                conjure("Thieving Magpie", onto_battlefield(false)),
            )),
        ],
        ..creature("Landlore Navigator", cost(&[generic(1), u()]), vec![C::Orc, C::Pirate], 2, 1)
    }
}

/// Toralf's Disciple — {2}{R} 3/3 haste. Attacks: four Lightning Bolts into your library, then shuffle.
pub fn toralfs_disciple() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![on_attack(conjure_n("Lightning Bolt", 4, into_library(LibraryPosition::Shuffled)))],
        ..creature("Toralf's Disciple", cost(&[generic(2), r()]), vec![C::Human, C::Warrior], 3, 3)
    }
}

/// Expedition Supplier — {2}{W} 2/2. One or more Humans or Warriors of yours enter, once each turn: a Utility Knife
/// onto the battlefield.
pub fn expedition_supplier() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![once_each_turn(enters_yours(
            kind(C::Human).or(kind(C::Warrior)),
            conjure("Utility Knife", onto_battlefield(false)),
        ))],
        ..creature("Expedition Supplier", cost(&[generic(2), w()]), vec![C::Human, C::Warrior], 2, 2)
    }
}

/// Mitotic Ultimus — {7}{G}{G} 8/8 trampler, cheaper by your greatest power. Dies: two Mitotic Slimes onto the
/// battlefield.
pub fn mitotic_ultimus() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        static_abilities: vec![stat(
            "This spell costs {X} less to cast, where X is the greatest power among creatures you control.",
            StaticEffect::SelfCostReducedByGreatestPower,
        )],
        triggered_abilities: vec![on_dies(conjure_n("Mitotic Slime", 2, onto_battlefield(false)))],
        ..legend(creature("Mitotic Ultimus", cost(&[generic(7), g(), g()]), vec![C::Ooze, C::Giant], 8, 8))
    }
}

/// Sapphire Collector — {2}{R} 3/3 prowess. Your second noncreature spell in a turn, once: a Mox Sapphire. {2}{U}: an
/// instant or sorcery card in your graveyard gains flashback.
pub fn sapphire_collector() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Prowess],
        triggered_abilities: vec![
            only_once(filtered(
                on(EventKind::SpellCast, EventScope::YourControl, conjure("Mox Sapphire", to_your_hand())),
                Predicate::All(vec![
                    Predicate::CastSpellMatches(R::Noncreature),
                    Predicate::ValueEquals(Value::NoncreatureSpellsCastThisTurn(PlayerRef::You), n(2)),
                ]),
            )),
        ],
        activated_abilities: vec![act(
            cost(&[generic(2), u()]),
            Effect::GrantFlashbackThisTurn { what: tgt(instant_or_sorcery().and(R::InYourGraveyard)) },
        )],
        ..creature("Sapphire Collector", cost(&[generic(2), r()]), vec![C::Human, C::Mercenary], 3, 3)
    }
}

/// Seatower Imprisonment — {2}{W}{W} Aura on a creature or planeswalker you don't control. Enters: Soldiers of the
/// Watch onto the battlefield. The host can't attack, block, or activate abilities.
pub fn seatower_imprisonment() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(conjure("Soldiers of the Watch", onto_battlefield(false)))],
        ..aura(
            "Seatower Imprisonment",
            cost(&[generic(2), w(), w()]),
            R::Creature.or(R::Planeswalker).and(R::ControlledByYou.negate()),
            EquipBonus {
                keywords: vec![Keyword::CantAttack, Keyword::CantBlock, Keyword::CantActivateAbilities],
                ..Default::default()
            },
        )
    }
}

/// Lam, Storm Crane Elder — {2}{W}{W} 3/3 prowess. You cast a noncreature spell: a Monastery Mentor onto the
/// battlefield.
pub fn lam_storm_crane_elder() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Prowess],
        triggered_abilities: vec![
            you_cast(R::Noncreature, conjure("Monastery Mentor", onto_battlefield(false))),
        ],
        ..legend(creature(
            "Lam, Storm Crane Elder",
            cost(&[generic(2), w(), w()]),
            vec![C::Human, C::Monk],
            3,
            3,
        ))
    }
}

/// Izzet Polarizer — {U}{R} 2/1. Dies: an Ionize or an Electrolyze into your hand.
pub fn izzet_polarizer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(conjures(
            Conjured::ChosenFrom(book(&["Ionize", "Electrolyze"])),
            n(1),
            to_your_hand(),
        ))],
        ..creature("Izzet Polarizer", cost(&[u(), r()]), vec![C::Lizard, C::Wizard], 2, 1)
    }
}

/// Glorifying Verse — {W/B} Enchantment. Exalted. Repartee: another Glorifying Verse into your hand.
pub fn glorifying_verse() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            crate::effect::shortcut::exalted(),
            repartee(conjure("Glorifying Verse", to_your_hand())),
        ],
        ..card(
            "Glorifying Verse",
            cost(&[hybrid(Color::White, Color::Black)]),
            CardType::Enchantment,
            Effect::Noop,
        )
    }
}

/// Voidcalled Devotee — {1}{B}{B} 3/3 haste. Attacks: a Cantor of the Refrain into your graveyard. Warp {1}{B}.
pub fn voidcalled_devotee() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        alternative_cost: Some(warp(cost(&[generic(1), b()]))),
        triggered_abilities: vec![on_attack(conjure("Cantor of the Refrain", ZoneDest::Graveyard))],
        ..creature("Voidcalled Devotee", cost(&[generic(1), b(), b()]), vec![C::Human, C::Soldier], 3, 3)
    }
}

/// Cantor of the Refrain — {B} 2/1, can't block. You cast a spell for its warp cost: back from your graveyard, and it
/// perpetually gets +1/+0.
pub fn cantor_of_the_refrain() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBlock],
        triggered_abilities: vec![filtered(
            on(
                EventKind::SpellCast,
                EventScope::FromYourGraveyard,
                seq(vec![
                    Effect::Move { what: Selector::This, to: onto_battlefield(false) },
                    perpetual_pump(Selector::This, 1, 0),
                ]),
            ),
            Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Warped },
        )],
        ..creature("Cantor of the Refrain", cost(&[b()]), vec![C::Human, C::Pilot], 2, 1)
    }
}

/// Shellfish Scholar — {1}{U} 2/2. This or another Rat of yours enters: a Think Twice into your graveyard. Threshold
/// — {T}: spells from your graveyard cost {2} less this turn.
pub fn shellfish_scholar() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![enters_yours(
            kind(C::Rat).or(R::IsSource),
            conjure("Think Twice", ZoneDest::Graveyard),
        )],
        activated_abilities: vec![ActivatedAbility {
            condition: Some(Predicate::ThresholdActive { who: PlayerRef::You }),
            ..tap_act(
                ManaCost::default(),
                Effect::StaticsThisTurn {
                    statics: vec![stat(
                        "Spells you cast from your graveyard this turn cost {2} less to cast.",
                        StaticEffect::GraveyardCastCostReduction { amount: 2 },
                    )],
                },
            )
        }],
        ..creature("Shellfish Scholar", cost(&[generic(1), u()]), vec![C::Rat, C::Wizard], 2, 2)
    }
}

/// Darksteel Hydra — {X}{W}{B}{G}, indestructible, X oil counters, P/T twice them. Enters: a Darksteel Ingot and a
/// Darksteel Plate into your hand.
pub fn darksteel_hydra() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Indestructible],
        enters_with_counters: Some((CounterType::Oil, Value::XFromCost)),
        static_abilities: vec![stat(
            "This creature's power and toughness are each equal to twice the number of oil counters on it.",
            StaticEffect::SelfBasePtFromValue {
                power: Value::Times(arc(n(2)), arc(super::cmdr_kit::counters_on(Selector::This, CounterType::Oil))),
                toughness: Value::Times(
                    arc(n(2)),
                    arc(super::cmdr_kit::counters_on(Selector::This, CounterType::Oil)),
                ),
            },
        )],
        triggered_abilities: vec![etb(conjures(
            Conjured::Named(book(&["Darksteel Ingot", "Darksteel Plate"])),
            n(1),
            to_your_hand(),
        ))],
        ..creature("Darksteel Hydra", cost(&[x(), w(), b(), g()]), vec![C::Phyrexian, C::Hydra], 0, 0)
    }
}

/// Preponderant Pearl — {U} Kindred Artifact, Merfolk. Enters: a Ponder into your hand. Your Merfolk connect: sacrifice
/// it for a Flooded Strand.
pub fn preponderant_pearl() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Kindred, CardType::Artifact],
        subtypes: Subtypes { creature_types: vec![C::Merfolk], ..Default::default() },
        triggered_abilities: vec![
            brings("Ponder"),
            once_per_batch(filtered(
                on(
                    EventKind::DealsCombatDamageToPlayer,
                    EventScope::YourControl,
                    when(
                        Predicate::SourceOnBattlefield,
                        seq(vec![Effect::SacrificeSource, conjure("Flooded Strand", to_your_hand())]),
                    ),
                ),
                subject(kind(C::Merfolk)),
            )),
        ],
        ..card("Preponderant Pearl", cost(&[u()]), CardType::Artifact, Effect::Noop)
    }
}

/// Emporium Thopterist — {1}{U} 1/1. Your Thopters get +2/+0. Upkeep: an Ornithopter into your hand.
pub fn emporium_thopterist() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Thopters you control get +2/+0.",
            StaticEffect::PumpPT { applies_to: each(yours(kind(C::Thopter))), power: 2, toughness: 0 },
        )],
        triggered_abilities: vec![upkeep(conjure("Ornithopter", to_your_hand()))],
        ..creature("Emporium Thopterist", cost(&[generic(1), u()]), vec![C::Vedalken, C::Artificer], 1, 1)
    }
}

/// Sigardian Evangel — {1}{W} 3/1. Enters: another Evangel into your hand, discarded at the next end step. Enters: tap a
/// permanent you don't control.
pub fn sigardian_evangel() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(seq(vec![
                conjure("Sigardian Evangel", to_your_hand()),
                discard_later(DelayedTriggerKind::NextEndStep),
            ])),
            etb(Effect::Tap { what: tgt(R::Permanent.and(R::ControlledByYou.negate())) }),
        ],
        ..creature("Sigardian Evangel", cost(&[generic(1), w()]), vec![C::Human, C::Cleric], 3, 1)
    }
}

/// Hexgold Sledge — {2}{R} Equipment. For Mirrodin! Enters: a Goblin Gaveleer onto the battlefield. +1/+0. Equip {1}.
pub fn hexgold_sledge() -> CardDefinition {
    let mut d = crate::sets::one::for_mirrodin(
        "Hexgold Sledge",
        cost(&[generic(2), r()]),
        cost(&[generic(1)]),
        EquipBonus { power: 1, ..Default::default() },
    );
    d.triggered_abilities.push(etb(conjure("Goblin Gaveleer", onto_battlefield(false))));
    d
}

/// Wingsteed Trainer — {3}{W} 2/3. Enters or attacks: a Stormfront Pegasus into your hand.
pub fn wingsteed_trainer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![brings("Stormfront Pegasus"), on_attack(conjure("Stormfront Pegasus", to_your_hand()))],
        ..creature("Wingsteed Trainer", cost(&[generic(3), w()]), vec![C::Human], 2, 3)
    }
}

/// Oracle of the Alpha — {2}{U} 2/3 flier. Enters: the Power Nine into your library, then shuffle. Attacks: scry 1.
pub fn oracle_of_the_alpha() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            etb(conjures(
                Conjured::Named(book(books::ORACLE_OF_THE_ALPHA)),
                n(1),
                into_library(LibraryPosition::Shuffled),
            )),
            on_attack(Effect::Scry { who: PlayerRef::You, amount: n(1) }),
        ],
        ..creature("Oracle of the Alpha", cost(&[generic(2), u()]), vec![C::Bird, C::Wizard], 2, 3)
    }
}

/// Propagator Primordium — {1}{G} 3/3. Enters: two more into your graveyard. Upkeep: a spore counter; three return a
/// Fungus creature card from your graveyard to the battlefield.
pub fn propagator_primordium() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(conjure_n("Propagator Primordium", 2, ZoneDest::Graveyard)),
            upkeep(put(Selector::This, CounterType::Spore, 1)),
        ],
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::Spore, 3)),
            ..act(
                ManaCost::default(),
                Effect::Move {
                    what: tgt(R::Creature.and(kind(C::Fungus)).and(R::InYourGraveyard)),
                    to: onto_battlefield(false),
                },
            )
        }],
        ..creature("Propagator Primordium", cost(&[generic(1), g()]), vec![C::Fungus], 3, 3)
    }
}

/// Ghalma the Shaper — {1}{W}{W} 3/3 vigilance. Attacks: a Tempered Steel into your hand and a 1/1 Myr.
pub fn ghalma_the_shaper() -> CardDefinition {
    let myr = crate::card::TokenDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..token("Myr", 1, 1, vec![], vec![C::Myr])
    };
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![on_attack(seq(vec![
            conjure("Tempered Steel", to_your_hand()),
            mint(n(1), myr),
        ]))],
        ..legend(creature(
            "Ghalma the Shaper",
            cost(&[generic(1), w(), w()]),
            vec![C::Elephant, C::Artificer],
            3,
            3,
        ))
    }
}

/// Furgul, Quag Nurturer — {2}{B}{G} 2/4. Your end step: a Slimy Dualleech onto the battlefield if you control no
/// Leech, else a +1/+1 counter on each. {T}, sacrifice a creature: {G} equal to its power.
pub fn furgul_quag_nurturer() -> CardDefinition {
    let leech = || kind(C::Leech);
    CardDefinition {
        triggered_abilities: vec![end_step(Effect::If {
            cond: control(leech()),
            then: Box::new(grow(each(yours(leech())), 1)),
            else_: Box::new(conjure("Slimy Dualleech", onto_battlefield(false))),
        })],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Creature, 1)),
            sac_other_may_be_source: true,
            ..tap_act(
                ManaCost::default(),
                Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::OfColor(Color::Green, Value::SacrificedPower),
                },
            )
        }],
        ..legend(creature(
            "Furgul, Quag Nurturer",
            cost(&[generic(2), b(), g()]),
            vec![C::Elf, C::Shaman],
            2,
            4,
        ))
    }
}

/// Ruby Collector — {W} 1/1. You attack with three creatures, once: a Mox Ruby. {1}{R}: your creatures get +1/+0.
pub fn ruby_collector() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![only_once(crate::effect::shortcut::you_attack_with_three_or_more(conjure(
            "Mox Ruby",
            to_your_hand(),
        )))],
        activated_abilities: vec![act(cost(&[generic(1), r()]), pump(each(yours(R::Creature)), 1, 0))],
        ..creature("Ruby Collector", cost(&[w()]), vec![C::Human, C::Detective], 1, 1)
    }
}

/// Emerald Collector — {1}{U} 1/2. Connects: draw a card. Your third card in a turn, once: a Mox Emerald. {2}{G}: base
/// 4/4 until end of turn.
pub fn emerald_collector() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            on_combat_damage(draw_n(1)),
            only_once(on(
                EventKind::NthCardDrawnThisTurn(3),
                EventScope::YourControl,
                conjure("Mox Emerald", to_your_hand()),
            )),
        ],
        activated_abilities: vec![act(
            cost(&[generic(2), g()]),
            super::cmdr_kit::base_pt(Selector::This, 4, 4),
        )],
        ..creature("Emerald Collector", cost(&[generic(1), u()]), vec![C::Human, C::Pirate], 1, 2)
    }
}

/// Pearl Collector — {2}{B} 3/3 deathtouch, lifelink. Second main phase, 4 life gained this turn, once: a Mox Pearl.
/// {2}{W}: another creature perpetually gains lifelink.
pub fn pearl_collector() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch, Keyword::Lifelink],
        triggered_abilities: vec![only_once(filtered(
            on(
                EventKind::StepBegins(TurnStep::PostCombatMain),
                EventScope::YourControl,
                conjure("Mox Pearl", to_your_hand()),
            ),
            Predicate::ValueAtLeast(Value::LifeGainedThisTurn(PlayerRef::You), n(4)),
        ))],
        activated_abilities: vec![act(
            cost(&[generic(2), w()]),
            perpetual_keywords(tgt(R::Creature.and(R::OtherThanSource)), vec![Keyword::Lifelink]),
        )],
        ..creature("Pearl Collector", cost(&[generic(2), b()]), vec![C::Human, C::Warlock], 3, 3)
    }
}

/// Rusko, Clockmaker — {2}{U}{B} 3/3. Enters: a Midnight Clock onto the battlefield. You cast a noncreature spell: an
/// hour counter on each Midnight Clock of yours, and drain 1.
pub fn rusko_clockmaker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(conjure("Midnight Clock", onto_battlefield(false))),
            you_cast(
                R::Noncreature,
                seq(vec![
                    put(each(yours(named("Midnight Clock"))), CounterType::Hour, 1),
                    lose(Selector::Player(PlayerRef::EachOpponent), 1),
                    gain(1),
                ]),
            ),
        ],
        ..legend(creature(
            "Rusko, Clockmaker",
            cost(&[generic(2), u(), b()]),
            vec![C::Human, C::Artificer],
            3,
            3,
        ))
    }
}

/// Kari Zev, Crew of Two — {2}{R}{R} 3/3 menace, haste. Attacks without a legendary Monkey: Ragavan, tapped and
/// attacking, back to hand at the next end step.
pub fn kari_zev_crew_of_two() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace, Keyword::Haste],
        triggered_abilities: vec![filtered(
            on_attack(seq(vec![
                conjure("Ragavan, Nimble Pilferer", onto_battlefield(true)),
                Effect::JoinCombatAttacking { what: Selector::LastMoved },
                Effect::ReturnToOwnersHandAtNextEndStep { what: Selector::LastMoved },
            ])),
            not(control(kind(C::Monkey).and(R::HasSupertype(Supertype::Legendary)))),
        )],
        ..legend(creature(
            "Kari Zev, Crew of Two",
            cost(&[generic(2), r(), r()]),
            vec![C::Human, C::Pirate],
            3,
            3,
        ))
    }
}

/// Mythweaver Poq — {3}{G}, P/T your lands. One or more nontoken lands of yours enter, once each turn: a duplicate of
/// each onto the battlefield.
pub fn mythweaver_poq() -> CardDefinition {
    let mut t = once_each_turn(enters_yours(
        R::Land.and(R::NotToken),
        Effect::WithTriggerBatch {
            body: Box::new(duplicate(Selector::BoundTriggerBatch, onto_battlefield(false))),
            ids: vec![],
        },
    ));
    t.event.once_per_batch = true;
    CardDefinition {
        dynamic_pt: Some(DynamicPt::LandsControlled { base: 0 }),
        triggered_abilities: vec![t],
        ..legend(creature("Mythweaver Poq", cost(&[generic(3), g()]), vec![C::Cat, C::Shaman], 0, 0))
    }
}

/// Sanguine Brushstroke — {1}{B}{B} Enchantment. Enters: a Blood token and a Blood Artist onto the battlefield. You
/// sacrifice a Blood token: drain 1.
pub fn sanguine_brushstroke() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(seq(vec![
                mint(n(1), crate::game::effects::blood_token()),
                conjure("Blood Artist", onto_battlefield(false)),
            ])),
            filtered(
                on(
                    EventKind::PermanentSacrificed,
                    EventScope::YourControl,
                    seq(vec![lose(Selector::Player(PlayerRef::EachOpponent), 1), gain(1)]),
                ),
                subject(R::IsToken.and(R::HasArtifactSubtype(crate::card::ArtifactSubtype::Blood))),
            ),
        ],
        ..card("Sanguine Brushstroke", cost(&[generic(1), b(), b()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Brave Meadowguard — {1}{R} 1/1. Enters: a Might of the Meek into your hand. Valiant: a +1/+1 counter.
pub fn brave_meadowguard() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            brings("Might of the Meek"),
            crate::effect::shortcut::valiant(grow(Selector::This, 1)),
        ],
        ..creature("Brave Meadowguard", cost(&[generic(1), r()]), vec![C::Mouse, C::Soldier], 1, 1)
    }
}

/// Sheoldred's Assimilator — {1}{B} 3/1 menace. Enters or attacks: exile up to one card from a graveyard; you may
/// conjure a duplicate of it into the top five of your library.
pub fn sheoldreds_assimilator() -> CardDefinition {
    let eat = || {
        up_to(
            1,
            R::InGraveyard,
            seq(vec![
                Effect::Exile { what: Selector::Target(0) },
                may(
                    "Conjure a duplicate of it into your library's top five?",
                    duplicate(Selector::Target(0), into_library(LibraryPosition::WithinTop(5))),
                ),
            ]),
        )
    };
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![etb(eat()), on_attack(eat())],
        ..creature("Sheoldred's Assimilator", cost(&[generic(1), b()]), vec![C::Phyrexian, C::Horror], 3, 1)
    }
}

/// Syndicate Recruiter — {2}{U}{B} 4/5 flier, ward {1}. Enters: mill four, then with five mana values among cards in
/// your graveyard a Dig Up the Body into your hand.
pub fn syndicate_recruiter() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Ward(WardCost::generic(1))],
        triggered_abilities: vec![etb(seq(vec![
            Effect::Mill { who: Selector::You, amount: n(4) },
            when(
                Predicate::ValueAtLeast(Value::DistinctManaValuesInGraveyard(PlayerRef::You), n(5)),
                conjure("Dig Up the Body", to_your_hand()),
            ),
        ]))],
        ..creature("Syndicate Recruiter", cost(&[generic(2), u(), b()]), vec![C::Vampire, C::Rogue], 4, 5)
    }
}

/// Infestation — {3}{B}{B} 6/5 wither. Enters: a Blowfly Infestation onto the battlefield, then a -1/-1 counter on each
/// creature. Evoke {1}{B}{B} and 3 life.
pub fn infestation() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Wither],
        alternative_cost: Some(crate::card::AlternativeCost {
            life_cost: 3,
            ..crate::effect::shortcut::evoke(cost(&[generic(1), b(), b()]))
        }),
        triggered_abilities: vec![etb(seq(vec![
            conjure("Blowfly Infestation", onto_battlefield(false)),
            put(each(R::Creature), CounterType::MinusOneMinusOne, 1),
        ]))],
        ..creature("Infestation", cost(&[generic(3), b(), b()]), vec![C::Elemental, C::Incarnation], 6, 5)
    }
}

/// Quicksilver Lapidary — {U}{R} 1/1. Enters: a Mox Opal into your hand.
pub fn quicksilver_lapidary() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![brings("Mox Opal")],
        ..creature("Quicksilver Lapidary", cost(&[u(), r()]), vec![C::Phyrexian, C::Artificer], 1, 1)
    }
}

/// Sandcloud Harbinger — {2}{W} 2/4. Enters: three Sunscorched Deserts into the top ten of each player's library. A
/// player plays a Desert: they draw a card and you gain 3 life.
pub fn sandcloud_harbinger() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::Conjure(Box::new(crate::effect::Conjure {
                who: PlayerRef::EachPlayer,
                what: Conjured::Named(book(&["Sunscorched Desert"])),
                count: n(3),
                to: into_library(LibraryPosition::WithinTop(10)),
            }))),
            filtered(
                on(
                    EventKind::LandPlayed,
                    EventScope::AnyPlayer,
                    seq(vec![
                        Effect::Draw { who: Selector::Player(PlayerRef::Triggerer), amount: n(1) },
                        gain(3),
                    ]),
                ),
                Predicate::All(vec![
                    crate::effect::shortcut::land_was_played(),
                    subject(R::HasLandType(LandType::Desert)),
                ]),
            ),
        ],
        ..creature("Sandcloud Harbinger", cost(&[generic(2), w()]), vec![C::Elemental, C::Horse], 2, 4)
    }
}

/// Cosmic Sovereign — {3}{R}{R} 3/4 flying, haste. {R}: +1/+0. Your combat: a random creature card with mana value its
/// power onto the battlefield, hasty, exiled at the next end step.
pub fn cosmic_sovereign() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Haste],
        activated_abilities: vec![act(cost(&[r()]), pump(Selector::This, 1, 0))],
        triggered_abilities: vec![begin_combat(Effect::WithX {
            x: Value::PowerOf(arc(Selector::This)),
            body: Box::new(seq(vec![
                conjures(
                    Conjured::RandomMatching(R::Creature.and(R::ManaValueExactlyXFromCost)),
                    n(1),
                    onto_battlefield(false),
                ),
                grant_eot(Selector::LastMoved, Keyword::Haste),
                Effect::ExileAtNextEndStep { what: Selector::LastMoved },
            ])),
        })],
        ..creature("Cosmic Sovereign", cost(&[generic(3), r(), r()]), vec![C::Dragon], 3, 4)
    }
}

/// Searing Soloist — {2}{R}{R} 3/3. Enters: an Aria of Flame onto the battlefield. Your red sources deal 1 more.
pub fn searing_soloist() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(conjure("Aria of Flame", onto_battlefield(false)))],
        static_abilities: vec![stat(
            "If a red source you control would deal damage to a permanent or player, it deals that much plus 1.",
            StaticEffect::ColorSpellsAndPlaneswalkersYouControlDealExtraDamage { color: Color::Red, amount: 1 },
        )],
        ..creature("Searing Soloist", cost(&[generic(2), r(), r()]), vec![C::Orc, C::Bard], 3, 3)
    }
}

/// Trackhand Trainer — {U} 1/2. {3}{U}{U}: draw a card. Exhaust — {U}: a Training Grounds onto the battlefield.
pub fn trackhand_trainer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            act(cost(&[generic(3), u(), u()]), draw_n(1)),
            ActivatedAbility {
                exhaust: true,
                ..act(cost(&[u()]), conjure("Training Grounds", onto_battlefield(false)))
            },
        ],
        ..creature("Trackhand Trainer", cost(&[u()]), vec![C::Merfolk], 1, 2)
    }
}

/// Selfless Germinator — {G} 2/1. Exhaust — {1}: a Seed of Hope into your hand.
pub fn selfless_germinator() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            exhaust: true,
            ..act(cost(&[generic(1)]), conjure("Seed of Hope", to_your_hand()))
        }],
        ..creature("Selfless Germinator", cost(&[g()]), vec![C::Treefolk, C::Druid], 2, 1)
    }
}

/// Wingbane Vantasaur — {2}{G}{G} 4/5 reach. Enters: a Savage Stomp or a Naturalize into your hand.
pub fn wingbane_vantasaur() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        triggered_abilities: vec![etb(Effect::ChooseMode(vec![
            conjure("Savage Stomp", to_your_hand()),
            conjure("Naturalize", to_your_hand()),
        ]))],
        ..creature("Wingbane Vantasaur", cost(&[generic(2), g(), g()]), vec![C::Dinosaur], 4, 5)
    }
}

/// You Line Up the Shot — {G} Instant. A Plummet, or a Naturalize, into your hand, or draw a card.
pub fn you_line_up_the_shot() -> CardDefinition {
    card(
        "You Line Up the Shot",
        cost(&[g()]),
        CardType::Instant,
        Effect::ChooseMode(vec![
            draw_n(1),
            conjure("Plummet", to_your_hand()),
            conjure("Naturalize", to_your_hand()),
        ]),
    )
}

/// Kami of Bamboo Groves — {G} 1/1. Enters: you may put a land card from your hand onto the battlefield tapped. Channel
/// — {2}{G}: two Forests into your hand.
pub fn kami_of_bamboo_groves() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Enchantment, CardType::Creature],
        triggered_abilities: vec![etb(when(
            Predicate::SelectorExists(in_hand(R::Land)),
            may(
                "Put a land card from your hand onto the battlefield tapped?",
                choose_in_hand(R::Land, |it| Effect::Move { what: it, to: onto_battlefield(true) }),
            ),
        ))],
        activated_abilities: vec![ActivatedAbility {
            from_hand: true,
            discard_self_cost: true,
            ..act(cost(&[generic(2), g()]), conjure_n("Forest", 2, to_your_hand()))
        }],
        ..creature("Kami of Bamboo Groves", cost(&[g()]), vec![C::Spirit], 1, 1)
    }
}

/// Gilt-Leaf Alchemist — {G} 1/1 deathtouch. {T}, with two Elf cards in your graveyard: a Forest onto the battlefield.
pub fn gilt_leaf_alchemist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        activated_abilities: vec![super::cmdr_kit::only_if(
            super::cmdr_kit::buried(kind(C::Elf), 2),
            tap_act(ManaCost::default(), conjure("Forest", onto_battlefield(false))),
        )],
        ..creature("Gilt-Leaf Alchemist", cost(&[g()]), vec![C::Elf, C::Druid], 1, 1)
    }
}

/// Phyrexian Scrapyard — Land. {T}: {C}. {1}, {T}, discard a card: another into your hand. {2}, {T}, sacrifice three of
/// them, sorcery speed: a Soul of New Phyrexia onto the battlefield.
pub fn phyrexian_scrapyard() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            crate::sets::tap_add_colorless(),
            ActivatedAbility {
                discard_cost: Some((R::Any, 1)),
                ..tap_act(cost(&[generic(1)]), conjure("Phyrexian Scrapyard", to_your_hand()))
            },
            ActivatedAbility {
                sorcery_speed: true,
                sac_other_filter: Some((named("Phyrexian Scrapyard"), 3)),
                sac_other_may_be_source: true,
                ..tap_act(cost(&[generic(2)]), conjure("Soul of New Phyrexia", onto_battlefield(false)))
            },
        ],
        ..card("Phyrexian Scrapyard", ManaCost::default(), CardType::Land, Effect::Noop)
    }
}

/// Verdant Dread — {1}{G} Enchantment. This or another Verdant Dread of yours enters: manifest dread. {3}{G}{G}, sorcery
/// speed: another onto the battlefield.
pub fn verdant_dread() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![enters_yours(
            named("Verdant Dread").or(R::IsSource),
            Effect::ManifestDread { who: PlayerRef::You },
        )],
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            ..act(cost(&[generic(3), g(), g()]), conjure("Verdant Dread", onto_battlefield(false)))
        }],
        ..card("Verdant Dread", cost(&[generic(1), g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Song of Point Prime — {1}{B} Sorcery. Each opponent sacrifices a creature; a Cantor of the Refrain into your
/// graveyard.
pub fn song_of_point_prime() -> CardDefinition {
    card(
        "Song of Point Prime",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        seq(vec![
            Effect::Sacrifice { who: Selector::Player(PlayerRef::EachOpponent), count: n(1), filter: R::Creature },
            conjure("Cantor of the Refrain", ZoneDest::Graveyard),
        ]),
    )
}

/// Suntail Squadron — {2}{W}{W} Instant. A Suntail Hawk into your hand, again and again until you hold seven cards.
pub fn suntail_squadron() -> CardDefinition {
    let short = Value::NonNeg(arc(Value::Diff(arc(n(6)), arc(Value::HandSizeOf(PlayerRef::You)))));
    card(
        "Suntail Squadron",
        cost(&[generic(2), w(), w()]),
        CardType::Instant,
        conjures(
            Conjured::Named(book(&["Suntail Hawk"])),
            Value::Sum(vec![n(1), short]),
            to_your_hand(),
        ),
    )
}

/// Call the Crash — {3}{W}{B}{G} Sorcery. Two Siege Rhinos onto the battlefield. Suspend 2 — {1}{W}{B}{G}.
pub fn call_the_crash() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Suspend(2, cost(&[generic(1), w(), b(), g()]))],
        ..card(
            "Call the Crash",
            cost(&[generic(3), w(), b(), g()]),
            CardType::Sorcery,
            conjure_n("Siege Rhino", 2, onto_battlefield(false)),
        )
    }
}

/// Grave Studies — {B}{G} Instant. A Teacher's Pest onto the battlefield, then each player sacrifices a creature.
pub fn grave_studies() -> CardDefinition {
    card(
        "Grave Studies",
        cost(&[b(), g()]),
        CardType::Instant,
        seq(vec![
            conjure("Teacher's Pest", onto_battlefield(false)),
            Effect::Sacrifice { who: Selector::Player(PlayerRef::EachPlayer), count: n(1), filter: R::Creature },
        ]),
    )
}

/// Holographic Double — {U} 1/1. {U}, exile it from your hand: a duplicate of a creature card in your hand.
pub fn holographic_double() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            from_hand: true,
            exile_self_cost: true,
            ..act(
                cost(&[u()]),
                choose_in_hand(R::Creature.and(R::OtherThanSource), |it| duplicate(it, to_your_hand())),
            )
        }],
        ..creature("Holographic Double", cost(&[u()]), vec![C::Illusion], 1, 1)
    }
}

/// Sinister Reflections — {1}{U} Instant. A duplicate of each of up to two nontoken creatures you control.
pub fn sinister_reflections() -> CardDefinition {
    card(
        "Sinister Reflections",
        cost(&[generic(1), u()]),
        CardType::Instant,
        up_to(2, yours(R::Creature.and(R::NotToken)), duplicate(Selector::Target(0), to_your_hand())),
    )
}

/// Marwyn's Kindred — {X}{2}{G}{G} Sorcery. Marwyn, the Nurturer and X Llanowar Elves onto the battlefield.
pub fn marwyns_kindred() -> CardDefinition {
    card(
        "Marwyn's Kindred",
        cost(&[x(), generic(2), g(), g()]),
        CardType::Sorcery,
        seq(vec![
            conjure("Marwyn, the Nurturer", onto_battlefield(false)),
            conjures(Conjured::Named(book(&["Llanowar Elves"])), Value::XFromCost, onto_battlefield(false)),
        ]),
    )
}

/// Nettling Host — {2}{W} 3/3 toxic 2. Corrupted — Exile it from your graveyard: a Nettlecyst into your hand.
pub fn nettling_host() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Toxic(2)],
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            exile_self_cost: true,
            condition: Some(Predicate::CorruptedActive { who: PlayerRef::You }),
            ..act(ManaCost::default(), conjure("Nettlecyst", to_your_hand()))
        }],
        ..creature("Nettling Host", cost(&[generic(2), w()]), vec![C::Phyrexian, C::Horror], 3, 3)
    }
}

/// Salacinder and Soot, Rascals — {2}{U}{R} 3/3 prowess, trample. Enters, or you cast an Elemental spell: a Rite of
/// Flame or a Take Inventory into your hand.
pub fn salacinder_and_soot_rascals() -> CardDefinition {
    let either = || {
        Effect::ChooseMode(vec![
            conjure("Take Inventory", to_your_hand()),
            conjure("Rite of Flame", to_your_hand()),
        ])
    };
    CardDefinition {
        keywords: vec![Keyword::Prowess, Keyword::Trample],
        triggered_abilities: vec![etb(either()), you_cast(kind(C::Elemental), either())],
        ..legend(creature(
            "Salacinder and Soot, Rascals",
            cost(&[generic(2), u(), r()]),
            vec![C::Elemental],
            3,
            3,
        ))
    }
}

/// Chitinous Crawler — {2}{B}{B} 4/4. Your combat: a duplicate of a creature card in your graveyard, there too. Descend
/// 8 — Exile a permanent card from your graveyard: you may play it.
pub fn chitinous_crawler() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![begin_combat(duplicate(
            tgt(R::Creature.and(R::InYourGraveyard)),
            ZoneDest::Graveyard,
        ))],
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            condition: Some(Predicate::DescendActive { who: PlayerRef::You, count: 8 }),
            exile_other_filter: Some((R::PermanentCard, 1)),
            ..act(
                ManaCost::default(),
                Effect::GrantMayPlay {
                    what: Selector::CostExiledCards,
                    duration: MayPlayDuration::WhileExiled,
                    to_owner: false,
                    exile_after: false,
                    pay_own_cost: true,
                    any_color: false,
                },
            )
        }],
        ..creature("Chitinous Crawler", cost(&[generic(2), b(), b()]), vec![C::Insect, C::Horror], 4, 4)
    }
}

/// Kiora, the Tide's Fury — {3}{U}, loyalty 4. +1: a Kraken Hatchling into your hand. +1: untap a creature or land;
/// damage to and by it is prevented until your next turn. -3: you may sacrifice a Kraken for an 8/8.
pub fn kiora_the_tides_fury() -> CardDefinition {
    let kraken = token("Kraken", 8, 8, vec![Color::Blue], vec![C::Kraken]);
    CardDefinition {
        base_loyalty: 4,
        subtypes: Subtypes { planeswalker_subtypes: vec![PlaneswalkerSubtype::Kiora], ..Default::default() },
        loyalty_abilities: vec![
            LoyaltyAbility {
                loyalty_cost: 1,
                effect: conjure("Kraken Hatchling", to_your_hand()),
                ..Default::default()
            },
            LoyaltyAbility {
                loyalty_cost: 1,
                effect: seq(vec![
                    Effect::Untap { what: tgt(R::Creature.or(R::Land)), up_to: None },
                    Effect::PreventDamageToAndByUntilYourNextTurn { target: Selector::Target(0) },
                ]),
                ..Default::default()
            },
            LoyaltyAbility {
                loyalty_cost: -3,
                effect: Effect::MaySacrifice {
                    description: "Sacrifice a Kraken?".into(),
                    filter: kind(C::Kraken),
                    count: n(1),
                    then: Box::new(mint(n(1), kraken)),
                    else_: None,
                },
                ..Default::default()
            },
        ],
        ..legend(card(
            "Kiora, the Tide's Fury",
            cost(&[generic(3), u()]),
            CardType::Planeswalker,
            Effect::Noop,
        ))
    }
}

/// Third Little Pig — {1}{B/G} 2/2. You conjure one or more other cards: it perpetually gets +1/+1, from your graveyard
/// too.
pub fn third_little_pig() -> CardDefinition {
    let grows = |scope| {
        filtered(
            on(EventKind::Performed(KeywordAct::Conjured), scope, perpetual_pump(Selector::This, 1, 1)),
            not(Predicate::TriggerSourceIsSelf),
        )
    };
    CardDefinition {
        triggered_abilities: vec![grows(EventScope::YourControl), grows(EventScope::FromYourGraveyard)],
        ..creature(
            "Third Little Pig",
            cost(&[generic(1), hybrid(Color::Black, Color::Green)]),
            vec![C::Boar],
            2,
            2,
        )
    }
}

/// Thayan Evokers — {2}{U} 1/1 double team. Enters: a Lightning Bolt into your hand, then discard a card. You conjure: a
/// +1/+1 counter.
pub fn thayan_evokers() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            on_attack(Effect::DoubleTeam),
            etb(seq(vec![conjure("Lightning Bolt", to_your_hand()), discards(Selector::You, 1, false)])),
            on(EventKind::Performed(KeywordAct::Conjured), EventScope::YourControl, grow(Selector::This, 1)),
        ],
        ..creature("Thayan Evokers", cost(&[generic(2), u()]), vec![C::Human, C::Wizard], 1, 1)
    }
}

/// Lumbering Lightshield — {1}{W} 1/4. Enters: target opponent reveals a random nonland card from
/// hand; it perpetually costs {1} more.
pub fn lumbering_lightshield() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(super::cmdr_kit::target_player(
            R::OpponentPlayer,
            perpetual_discount(
                random_of(Selector::CardsInZone {
                    who: PlayerRef::Target(0),
                    zone: crate::card::Zone::Hand,
                    filter: R::Nonland,
                }),
                -1,
            ),
        ))],
        ..creature("Lumbering Lightshield", cost(&[generic(1), w()]), vec![C::Illusion], 1, 4)
    }
}

// ── Double team ─────────────────────────────────────────────────────────────

fn team(d: CardDefinition) -> CardDefinition {
    let mut d = d;
    d.triggered_abilities.insert(0, on_attack(Effect::DoubleTeam));
    d
}

/// Soldiers of the Watch — {1}{W} 2/1 double team.
pub fn soldiers_of_the_watch() -> CardDefinition {
    team(creature("Soldiers of the Watch", cost(&[generic(1), w()]), vec![C::Human, C::Soldier], 2, 1))
}

/// Giant Fire Beetles — {2}{R} 2/2 menace, double team.
pub fn giant_fire_beetles() -> CardDefinition {
    team(CardDefinition {
        keywords: vec![Keyword::Menace],
        ..creature("Giant Fire Beetles", cost(&[generic(2), r()]), vec![C::Insect], 2, 2)
    })
}

/// Ranger Squadron — {4}{W}{W} 3/4 flying, double team.
pub fn ranger_squadron() -> CardDefinition {
    team(CardDefinition {
        keywords: vec![Keyword::Flying],
        ..creature("Ranger Squadron", cost(&[generic(4), w(), w()]), vec![C::Cat, C::Ranger], 3, 4)
    })
}

/// Warriors of Tiamat — {4}{R} 4/2 haste, double team.
pub fn warriors_of_tiamat() -> CardDefinition {
    team(CardDefinition {
        keywords: vec![Keyword::Haste],
        ..creature("Warriors of Tiamat", cost(&[generic(4), r()]), vec![C::Dragon, C::Warrior], 4, 2)
    })
}

/// Lizardfolk Librarians — {3}{U} 2/4 double team. Enters: scry 2.
pub fn lizardfolk_librarians() -> CardDefinition {
    team(CardDefinition {
        triggered_abilities: vec![etb(Effect::Scry { who: PlayerRef::You, amount: n(2) })],
        ..creature("Lizardfolk Librarians", cost(&[generic(3), u()]), vec![C::Lizard], 2, 4)
    })
}

/// Genasi Rabble-Rouser — {1}{R} 1/3 double team. {1}{R}: your Genasi Rabble-Rousers get +1/+0.
pub fn genasi_rabble_rouser() -> CardDefinition {
    team(CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(1), r()]),
            pump(each(yours(R::Creature.and(named("Genasi Rabble-Rouser")))), 1, 0),
        )],
        ..creature("Genasi Rabble-Rouser", cost(&[generic(1), r()]), vec![C::Elemental, C::Shaman], 1, 3)
    })
}

/// Terrors of the Track — {1}{B} 2/1 flying, double team. A creature dies, once each turn: drain 1.
pub fn terrors_of_the_track() -> CardDefinition {
    team(CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![once_each_turn(on(
            EventKind::CreatureDied,
            EventScope::AnyPlayer,
            seq(vec![lose(Selector::Player(PlayerRef::EachOpponent), 1), gain(1)]),
        ))],
        ..creature("Terrors of the Track", cost(&[generic(1), b()]), vec![C::Dinosaur], 2, 1)
    })
}

/// Dragonblood Twins — {1}{R} 2/2 double team. Flurry: base 4/4 and flying until end of turn.
pub fn dragonblood_twins() -> CardDefinition {
    team(CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::flurry(seq(vec![
            super::cmdr_kit::base_pt(Selector::This, 4, 4),
            grant_eot(Selector::This, Keyword::Flying),
        ]))],
        ..creature("Dragonblood Twins", cost(&[generic(1), r()]), vec![C::Human, C::Monk], 2, 2)
    })
}

/// Thoughtsteal Sprites — {1}{U} 2/1 flying, double team. You cast a spell on an opponent's turn, once each turn: draft
/// a card from its spellbook, then discard a card.
pub fn thoughtsteal_sprites() -> CardDefinition {
    team(CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![once_each_turn(filtered(
            on(
                EventKind::SpellCast,
                EventScope::YourControl,
                seq(vec![draft_to_hand(books::THOUGHTSTEAL_SPRITES), discards(Selector::You, 1, false)]),
            ),
            not(your_turn()),
        ))],
        ..creature("Thoughtsteal Sprites", cost(&[generic(1), u()]), vec![C::Faerie, C::Rogue], 2, 1)
    })
}

// ── Spellbooks ──────────────────────────────────────────────────────────────

/// Relics of the Rubblebelt — {2}{G} Sorcery. Draft from its spellbook twice, then one of them onto the battlefield
/// tapped.
pub fn relics_of_the_rubblebelt() -> CardDefinition {
    card(
        "Relics of the Rubblebelt",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        seq(vec![
            conjures(Conjured::Draft(book(books::RELICS_OF_THE_RUBBLEBELT)), n(2), to_your_hand()),
            choose_one_then(
                Selector::LastMoved,
                PlayerRef::You,
                Effect::Move { what: chosen_one(), to: onto_battlefield(true) },
            ),
        ]),
    )
}

/// Key to the Archive — {4} Artifact, enters tapped. Enters: draft from its spellbook, then discard a card. {T}: two mana
/// in any combination of colors.
pub fn key_to_the_archive() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![enters_tapped()],
        triggered_abilities: vec![etb(seq(vec![
            draft_to_hand(books::KEY_TO_THE_ARCHIVE),
            discards(Selector::You, 1, false),
        ]))],
        activated_abilities: vec![tap_act(
            ManaCost::default(),
            Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyColors(n(2)) },
        )],
        ..card("Key to the Archive", cost(&[generic(4)]), CardType::Artifact, Effect::Noop)
    }
}

/// Emmara, Voice of the Conclave — {1}{G}{W} 2/3 convoke. Enters: draft from her spellbook.
pub fn emmara_voice_of_the_conclave() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Convoke],
        triggered_abilities: vec![etb(draft_to_hand(books::EMMARA))],
        ..legend(creature(
            "Emmara, Voice of the Conclave",
            cost(&[generic(1), g(), w()]),
            vec![C::Elf, C::Cleric],
            2,
            3,
        ))
    }
}

/// Raddic, Tal Zealot — {2}{W}{B} 4/4, hexproof from white and from black. Your Knights attack: draft from his
/// spellbook.
pub fn raddic_tal_zealot() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::HexproofFromColor(Color::White), Keyword::HexproofFromColor(Color::Black)],
        triggered_abilities: vec![once_per_batch(filtered(
            on(EventKind::Attacks, EventScope::YourControl, draft_to_hand(books::RADDIC)),
            subject(kind(C::Knight)),
        ))],
        ..legend(creature(
            "Raddic, Tal Zealot",
            cost(&[generic(2), w(), b()]),
            vec![C::Human, C::Knight],
            4,
            4,
        ))
    }
}

/// Cursebound Witch — {B} 1/2. Dies: draft from its spellbook.
pub fn cursebound_witch() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(draft_to_hand(books::CURSEBOUND_WITCH))],
        ..creature("Cursebound Witch", cost(&[b()]), vec![C::Human, C::Warlock], 1, 2)
    }
}

/// Faithful Disciple — {1}{W} 2/2 vigilance. Dies: draft from its spellbook.
pub fn faithful_disciple() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![on_dies(draft_to_hand(books::FAITHFUL_DISCIPLE))],
        ..creature("Faithful Disciple", cost(&[generic(1), w()]), vec![C::Human, C::Cleric], 2, 2)
    }
}

/// Boseiju Pathlighter — {2}{G} 3/2. Enters: draft from its spellbook.
pub fn boseiju_pathlighter() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(draft_to_hand(books::BOSEIJU_PATHLIGHTER))],
        ..creature("Boseiju Pathlighter", cost(&[generic(2), g()]), vec![C::Human, C::Rogue], 3, 2)
    }
}

/// Experimental Pilot — {U} 1/2, ward {2}. {U}, discard two cards: draft from its spellbook. Crews as though its power
/// were 2 greater.
pub fn experimental_pilot() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Ward(WardCost::generic(2))],
        static_abilities: vec![crews_better()],
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Any, 2)),
            ..act(cost(&[u()]), draft_to_hand(books::EXPERIMENTAL_PILOT))
        }],
        ..creature("Experimental Pilot", cost(&[u()]), vec![C::Human, C::Pilot], 1, 2)
    }
}

/// "When an Equipment enters this way, attach it to target creature you control."
fn outfit() -> Effect {
    when(
        Predicate::EntityMatches {
            what: Selector::LastMoved,
            filter: R::HasArtifactSubtype(crate::card::ArtifactSubtype::Equipment),
        },
        Effect::ReflexiveTrigger {
            body: Box::new(Effect::Attach { what: Selector::LastMoved, to: tgt(yours(R::Creature)) }),
        },
    )
}

/// Adaptive Armorer — {2}{W}{W} 4/3 vigilance. Enters: draft from its spellbook onto the battlefield; an Equipment is
/// then attached to a creature of yours.
pub fn adaptive_armorer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![etb(seq(vec![
            draft(books::ADAPTIVE_ARMORER, onto_battlefield(false)),
            outfit(),
        ]))],
        ..creature("Adaptive Armorer", cost(&[generic(2), w(), w()]), vec![C::Giant, C::Warrior], 4, 3)
    }
}

/// Masterpiece Vault — {3} Artifact. Goes to a graveyard from the battlefield: draft from its spellbook onto the
/// battlefield, an Equipment attached. {5}: sacrifice it.
pub fn masterpiece_vault() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_self(
            EventKind::PermanentDied,
            seq(vec![draft(books::MASTERPIECE_VAULT, onto_battlefield(false)), outfit()]),
        )],
        activated_abilities: vec![act(cost(&[generic(5)]), Effect::SacrificeSource)],
        ..card("Masterpiece Vault", cost(&[generic(3)]), CardType::Artifact, Effect::Noop)
    }
}

/// Celestial Vault — {1}{W} Artifact. {W}, {T}: draft from its spellbook into exile. {1}, sacrifice it: those cards into
/// your hand.
pub fn celestial_vault() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            tap_act(cost(&[w()]), draft(books::CELESTIAL_VAULT, ZoneDest::ExileWithSourceStamp)),
            sac_act(
                cost(&[generic(1)]),
                Effect::Move { what: Selector::CardExiledWithSource, to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) },
            ),
        ],
        ..card("Celestial Vault", cost(&[generic(1), w()]), CardType::Artifact, Effect::Noop)
    }
}

/// Bladehold Cleaver — {2}{R}{W} Equipment. For Mirrodin! +2/+2. The wearer dies: draft from its spellbook. Equip {3}.
pub fn bladehold_cleaver() -> CardDefinition {
    let mut d = crate::sets::one::for_mirrodin(
        "Bladehold Cleaver",
        cost(&[generic(2), r(), w()]),
        cost(&[generic(3)]),
        EquipBonus { power: 2, toughness: 2, ..Default::default() },
    );
    d.triggered_abilities.push(on(
        EventKind::CreatureDied,
        EventScope::EnchantedBySource,
        draft_to_hand(books::BLADEHOLD_CLEAVER),
    ));
    d
}

/// Recruit Instructor — {R}{W} 1/1. Attacks: draft from its spellbook. Valiant: a 1/1 white Mouse.
pub fn recruit_instructor() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            on_attack(draft_to_hand(books::RECRUIT_INSTRUCTOR)),
            crate::effect::shortcut::valiant(mint(
                n(1),
                token("Mouse", 1, 1, vec![Color::White], vec![C::Mouse]),
            )),
        ],
        ..creature("Recruit Instructor", cost(&[r(), w()]), vec![C::Mouse, C::Warrior], 1, 1)
    }
}

/// Slimefoot, Thallid Transplant — {B}{G} 2/2. A Swamp or Forest of yours enters: draft from its spellbook.
pub fn slimefoot_thallid_transplant() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![enters_yours(
            R::HasLandType(LandType::Swamp).or(R::HasLandType(LandType::Forest)),
            draft_to_hand(books::SLIMEFOOT),
        )],
        ..legend(creature("Slimefoot, Thallid Transplant", cost(&[b(), g()]), vec![C::Fungus], 2, 2))
    }
}

/// Tireless Angler — {2}{U} 2/4. An Island or Swamp of yours enters: draft from its spellbook.
pub fn tireless_angler() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![enters_yours(
            R::HasLandType(LandType::Island).or(R::HasLandType(LandType::Swamp)),
            draft_to_hand(books::TIRELESS_ANGLER),
        )],
        ..creature("Tireless Angler", cost(&[generic(2), u()]), vec![C::Human, C::Rogue], 2, 4)
    }
}

/// Kayla's Kindling — {3}{R}{R} Enchantment. Enters: 2 to any target. Upkeep: draft from its spellbook into exile, to
/// cast this turn.
pub fn kaylas_kindling() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(dmg(crate::effect::shortcut::target_any(), n(2))),
            upkeep(seq(vec![
                draft(books::KAYLAS_KINDLING, ZoneDest::Exile),
                playable(MayPlayDuration::EndOfThisTurn, false),
            ])),
        ],
        ..card("Kayla's Kindling", cost(&[generic(3), r(), r()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Arms Scavenger — {1}{R} 2/2. Upkeep: draft from its spellbook into exile, to play this turn. Your equips cost {1}
/// less.
pub fn arms_scavenger() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(seq(vec![
            draft(books::ARMS_SCAVENGER, ZoneDest::Exile),
            playable(MayPlayDuration::EndOfThisTurn, false),
        ]))],
        static_abilities: vec![stat(
            "Equip abilities you activate cost {1} less to activate.",
            StaticEffect::EquipCostReduction { amount: 1 },
        )],
        ..creature("Arms Scavenger", cost(&[generic(1), r()]), vec![C::Human, C::Warrior], 2, 2)
    }
}

/// Big Spender — {1}{R} 2/1 haste. Your creatures become blocked: a Treasure. Sacrifice two artifacts: draft from its
/// spellbook.
pub fn big_spender() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![once_per_batch(on(
            EventKind::BecomesBlocked,
            EventScope::YourControl,
            crate::effect::shortcut::mint_treasures(1),
        ))],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Artifact, 2)),
            ..act(ManaCost::default(), draft_to_hand(books::BIG_SPENDER))
        }],
        ..creature("Big Spender", cost(&[generic(1), r()]), vec![C::Devil, C::Citizen], 2, 1)
    }
}

/// Eumidian Lifeseed — {G} Artifact. Enters: draft from its spellbook. {T}: one mana of any color for land abilities.
pub fn eumidian_lifeseed() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(draft_to_hand(books::EUMIDIAN_LIFESEED))],
        activated_abilities: vec![tap_act(
            ManaCost::default(),
            Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Restricted(
                    Box::new(ManaPayload::AnyOneColor(n(1))),
                    SpendRestriction::LandAbilitiesOnly,
                ),
            },
        )],
        ..card("Eumidian Lifeseed", cost(&[g()]), CardType::Artifact, Effect::Noop)
    }
}

/// Xander's Wake — {1}{B} Enchantment. Your creatures die, once each turn: draft from its spellbook.
pub fn xanders_wake() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![once_each_turn(on(
            EventKind::CreatureDied,
            EventScope::YourControl,
            draft_to_hand(books::XANDERS_WAKE),
        ))],
        ..card("Xander's Wake", cost(&[generic(1), b()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Imperial Blademaster — {1}{R}{W} 2/3 double strike. A Samurai or Warrior of yours attacks alone: draft from its
/// spellbook.
pub fn imperial_blademaster() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::DoubleStrike],
        triggered_abilities: vec![filtered(
            on(EventKind::Attacks, EventScope::YourControl, draft_to_hand(books::IMPERIAL_BLADEMASTER)),
            Predicate::All(vec![
                Predicate::AttackingAlone,
                subject(kind(C::Samurai).or(kind(C::Warrior))),
            ]),
        )],
        ..creature("Imperial Blademaster", cost(&[generic(1), r(), w()]), vec![C::Human, C::Samurai], 2, 3)
    }
}

/// Ishkanah, Broodmother — {3}{G} 3/5 reach. Other Spiders of yours get +1/+2. {1}{B/G}, exile two cards from your
/// graveyard: draft from her spellbook.
pub fn ishkanah_broodmother() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        static_abilities: vec![stat(
            "Other Spiders you control get +1/+2.",
            StaticEffect::PumpPT {
                applies_to: each(yours(kind(C::Spider).and(R::OtherThanSource))),
                power: 1,
                toughness: 2,
            },
        )],
        activated_abilities: vec![ActivatedAbility {
            exile_other_filter: Some((R::Any, 2)),
            ..act(
                cost(&[generic(1), hybrid(Color::Black, Color::Green)]),
                draft_to_hand(books::ISHKANAH),
            )
        }],
        ..legend(creature("Ishkanah, Broodmother", cost(&[generic(3), g()]), vec![C::Spider], 3, 5))
    }
}

/// Contagion Dispenser — {2}{G}{U} Artifact. Enters: proliferate. You proliferate on your turn, once each turn: draft
/// from its spellbook.
pub fn contagion_dispenser() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::Proliferate),
            once_each_turn(filtered(
                on(EventKind::Proliferated, EventScope::YourControl, draft_to_hand(books::CONTAGION_DISPENSER)),
                your_turn(),
            )),
        ],
        ..card("Contagion Dispenser", cost(&[generic(2), g(), u()]), CardType::Artifact, Effect::Noop)
    }
}

/// Dragon Typhoon — {4}{R}{R} Kindred Enchantment, Dragon. You cast a Dragon or noncreature spell: draft from its
/// spellbook onto the battlefield. Channel — {2}{R}{R}: a 4/4 Dragon flier.
pub fn dragon_typhoon() -> CardDefinition {
    let dragon = crate::card::TokenDefinition {
        keywords: vec![Keyword::Flying],
        ..token("Dragon", 4, 4, vec![Color::Red], vec![C::Dragon])
    };
    CardDefinition {
        card_types: vec![CardType::Kindred, CardType::Enchantment],
        subtypes: Subtypes { creature_types: vec![C::Dragon], ..Default::default() },
        triggered_abilities: vec![you_cast(
            kind(C::Dragon).or(R::Noncreature),
            draft(books::DRAGON_TYPHOON, onto_battlefield(false)),
        )],
        activated_abilities: vec![ActivatedAbility {
            from_hand: true,
            discard_self_cost: true,
            ..act(cost(&[generic(2), r(), r()]), mint(n(1), dragon))
        }],
        ..card("Dragon Typhoon", cost(&[generic(4), r(), r()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Scalespeaker Shepherd — {2}{G} 2/1. Enters: draft from its spellbook. Your Dinosaur spells cost {1} less.
pub fn scalespeaker_shepherd() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(draft_to_hand(books::SCALESPEAKER_SHEPHERD))],
        static_abilities: vec![stat(
            "Dinosaur spells you cast cost {1} less to cast.",
            StaticEffect::CostReduction { filter: kind(C::Dinosaur), amount: 1 },
        )],
        ..creature("Scalespeaker Shepherd", cost(&[generic(2), g()]), vec![C::Human, C::Druid], 2, 1)
    }
}

/// Follow the Tracks — {2}{G} Sorcery. A Gate of your choice from its spellbook onto the battlefield.
pub fn follow_the_tracks() -> CardDefinition {
    card(
        "Follow the Tracks",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        conjures(Conjured::ChosenFrom(book(books::FOLLOW_THE_TRACKS)), n(1), onto_battlefield(false)),
    )
}

/// Goblin Influx Array — {3}{R} Enchantment. Your Goblin spells cost {R} less. Your end step: a random card from its
/// spellbook into your hand.
pub fn goblin_influx_array() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Goblin spells you cast cost {R} less to cast.",
            StaticEffect::ColoredOnlyCostReduction { filter: kind(C::Goblin), less: cost(&[r()]) },
        )],
        triggered_abilities: vec![end_step(conjures(
            Conjured::RandomFrom(book(books::GOBLIN_INFLUX_ARRAY)),
            n(1),
            to_your_hand(),
        ))],
        ..card("Goblin Influx Array", cost(&[generic(3), r()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Charged Conjuration — {2}{R} Enchantment. Upkeep: instants and sorceries in your hand perpetually cost {1} less.
/// Sacrifice it, sorcery speed: a card of your choice from its spellbook.
pub fn charged_conjuration() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(perpetual_discount(in_hand(instant_or_sorcery()), 1))],
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            ..sac_act(
                ManaCost::default(),
                conjures(Conjured::ChosenFrom(book(books::CHARGED_CONJURATION)), n(1), to_your_hand()),
            )
        }],
        ..card("Charged Conjuration", cost(&[generic(2), r()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Glimmer Hoarder — {1}{B} 2/2. Survival: lose 1 life and draft from its spellbook; that card is perpetually an
/// enchantment too.
pub fn glimmer_hoarder() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![second_main(
            Predicate::EntityMatches { what: Selector::This, filter: R::Tapped },
            seq(vec![
                lose(Selector::You, 1),
                draft_to_hand(books::GLIMMER_HOARDER),
                perpetually(
                    Selector::LastMoved,
                    Perpetual { card_types: vec![CardType::Enchantment], ..Default::default() },
                ),
            ]),
        )],
        ..creature("Glimmer Hoarder", cost(&[generic(1), b()]), vec![C::Human, C::Survivor], 2, 2)
    }
}

/// Hinterland Chef — {2}{G} 3/4. Enters: draft from its spellbook; that card is perpetually a Food too, with "{2}, {T},
/// Sacrifice this creature: You gain 3 life."
pub fn hinterland_chef() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![
            draft_to_hand(books::HINTERLAND_CHEF),
            perpetually(
                Selector::LastMoved,
                Perpetual {
                    card_types: vec![CardType::Artifact],
                    artifact_subtypes: vec![crate::card::ArtifactSubtype::Food],
                    activated: vec![ActivatedAbility {
                        tap_cost: true,
                        ..sac_act(cost(&[generic(2)]), gain(3))
                    }],
                    ..Default::default()
                },
            ),
        ]))],
        ..creature("Hinterland Chef", cost(&[generic(2), g()]), vec![C::Human, C::Scout], 3, 4)
    }
}

/// March Toward Perfection — {B} Sorcery. A one-time boon: your next Phyrexian creature enters with a +1/+1 and a
/// deathtouch counter. Draft from its spellbook.
pub fn march_toward_perfection() -> CardDefinition {
    card(
        "March Toward Perfection",
        cost(&[b()]),
        CardType::Sorcery,
        seq(vec![
            boon(you_cast(
                R::Creature.and(kind(C::Phyrexian)),
                enters_with(&[Keyword::Deathtouch]),
            )),
            draft_to_hand(books::MARCH_TOWARD_PERFECTION),
        ]),
    )
}

/// "You get a one-time boon with [trigger]."
fn boon(trigger: TriggeredAbility) -> Effect {
    boons(1, trigger)
}

fn boons(uses: u32, trigger: TriggeredAbility) -> Effect {
    Effect::GetBoon { uses, trigger: Box::new(trigger) }
}

/// "that creature enters with an additional +1/+1 counter[, and these] on it", of the spell just cast.
fn enters_with(keywords: &[Keyword]) -> Effect {
    let what = || Selector::TriggerSource;
    let plus = Effect::SpellEntersWithCounters { what: what(), kind: CounterType::PlusOnePlusOne, amount: n(1) };
    let keyworded = keywords
        .iter()
        .map(|k| Effect::SpellEntersWithKeywordCounter { what: what(), keyword: k.clone() });
    seq(std::iter::once(plus).chain(keyworded).collect())
}

/// Tenacious Pup — {G} 1/2. Enters: gain 1 life, and a one-time boon: your next creature enters with a +1/+1, a trample
/// and a vigilance counter.
pub fn tenacious_pup() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![
            gain(1),
            boon(you_cast(
                R::Creature,
                enters_with(&[Keyword::Trample, Keyword::Vigilance]),
            )),
        ]))],
        ..creature("Tenacious Pup", cost(&[g()]), vec![C::Wolf], 1, 2)
    }
}

/// Reflective Rimekin — {2}{U} 3/2. Enters: a one-time boon: copy your next instant or sorcery of mana value 3 or less.
pub fn reflective_rimekin() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(boon(you_cast(
            instant_or_sorcery().and(R::ManaValueAtMost(3)),
            Effect::CopySpellMayChooseTargets { what: Selector::TriggerSource, count: n(1) },
        )))],
        ..creature("Reflective Rimekin", cost(&[generic(2), u()]), vec![C::Elemental, C::Wizard], 3, 2)
    }
}

/// Illuminating Lash — {U}{R} Sorcery. 3 to any target. A one-time boon: your next noncreature spell draws a card.
pub fn illuminating_lash() -> CardDefinition {
    card(
        "Illuminating Lash",
        cost(&[u(), r()]),
        CardType::Sorcery,
        seq(vec![
            dmg(crate::effect::shortcut::target_any(), n(3)),
            boon(you_cast(R::Noncreature, draw_n(1))),
        ]),
    )
}

/// Swiftspear's Teachings — {R} Sorcery. A one-time boon: your next creature gains prowess or haste. Draw a card.
pub fn swiftspears_teachings() -> CardDefinition {
    let gains = |keyword| Effect::SpellGainsKeyword { what: Selector::TriggerSource, keyword };
    card(
        "Swiftspear's Teachings",
        cost(&[r()]),
        CardType::Sorcery,
        seq(vec![
            boon(you_cast(
                R::Creature,
                Effect::ChooseMode(vec![gains(Keyword::Haste), gains(Keyword::Prowess)]),
            )),
            draw_n(1),
        ]),
    )
}

/// Arcane Archery — {2}{G} Instant. +3/+3, reach and trample. A one-time boon: your next creature enters with a +1/+1, a
/// reach and a trample counter.
pub fn arcane_archery() -> CardDefinition {
    card(
        "Arcane Archery",
        cost(&[generic(2), g()]),
        CardType::Instant,
        seq(vec![
            pump(tgt(R::Creature), 3, 3),
            grant_eot(Selector::Target(0), Keyword::Reach),
            grant_eot(Selector::Target(0), Keyword::Trample),
            boon(you_cast(
                R::Creature,
                enters_with(&[Keyword::Reach, Keyword::Trample]),
            )),
        ]),
    )
}

/// Patchplate Resolute — {3} 3/3. Enters or leaves: a one-time boon: your next creature enters with a +1/+1 counter.
/// Unearth {1}{W}.
pub fn patchplate_resolute() -> CardDefinition {
    let gift = || boon(you_cast(R::Creature, enters_with(&[])));
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![etb(gift()), on_self(EventKind::PermanentLeavesBattlefield, gift())],
        activated_abilities: vec![unearth(cost(&[generic(1), w()]))],
        ..creature("Patchplate Resolute", cost(&[generic(3)]), vec![C::Soldier], 3, 3)
    }
}

/// Flaming Fist Duskguard — {1}{W} 3/1. Enters: a one-time boon: your next creature spell perpetually gets +1/+0.
pub fn flaming_fist_duskguard() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(boon(you_cast(
            R::Creature,
            perpetual_pump(Selector::TriggerSource, 1, 0),
        )))],
        ..creature("Flaming Fist Duskguard", cost(&[generic(1), w()]), vec![C::Dwarf, C::Soldier], 3, 1)
    }
}

/// Tasteful Offering — {1}{B} Sorcery. A two-time boon: you sacrifice permanents, seek a nonland card. A Food token.
pub fn tasteful_offering() -> CardDefinition {
    card(
        "Tasteful Offering",
        cost(&[generic(1), b()]),
        CardType::Sorcery,
        seq(vec![
            boons(
                2,
                once_per_batch(on(EventKind::PermanentSacrificed, EventScope::YourControl, seek(R::Nonland))),
            ),
            mint(n(1), crate::game::effects::food_token()),
        ]),
    )
}

/// Rothga, Bonded Engulfer — {2}{G}{G} 4/4 trampler. Enters: a one-time boon: your next creature spell perpetually gets
/// +X/+X, X its power.
pub fn rothga_bonded_engulfer() -> CardDefinition {
    let power = || Value::PowerOf(arc(Selector::TriggerSource));
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![etb(boon(you_cast(
            R::Creature,
            perpetual_pump_by(Selector::TriggerSource, power(), power()),
        )))],
        ..legend(creature(
            "Rothga, Bonded Engulfer",
            cost(&[generic(2), g(), g()]),
            vec![C::Phyrexian, C::Beast],
            4,
            4,
        ))
    }
}

// ── Intensity ───────────────────────────────────────────────────────────────

fn intensify(what: Selector, by: Value) -> Effect {
    perpetually(what, Perpetual { intensify: Some(by), ..Default::default() })
}

/// A Chorus: its effect, then "all Chorus cards you own intensify".
fn chorus(name: &'static str, mana: ManaCost, kind: CardType, starting: u32, effect: Effect) -> CardDefinition {
    let all = R::HasSpellSubtype(crate::card::SpellSubtype::Chorus);
    CardDefinition {
        intensity: starting,
        subtypes: Subtypes { spell_subtypes: vec![crate::card::SpellSubtype::Chorus], ..Default::default() },
        ..card(name, mana, kind, seq(vec![effect, intensify(Selector::CardsYouOwn(all), n(1))]))
    }
}

/// Hymn to the Ages — {1}{U} Instant, Chorus. Starting intensity 1. Draw that many cards.
pub fn hymn_to_the_ages() -> CardDefinition {
    chorus(
        "Hymn to the Ages",
        cost(&[generic(1), u()]),
        CardType::Instant,
        1,
        Effect::Draw { who: Selector::You, amount: Value::SourceIntensity },
    )
}

/// Ribald Shanty — {R} Instant, Chorus. Starting intensity 2. That much to a creature or planeswalker.
pub fn ribald_shanty() -> CardDefinition {
    chorus(
        "Ribald Shanty",
        cost(&[r()]),
        CardType::Instant,
        2,
        dmg(tgt(R::Creature.or(R::Planeswalker)), Value::SourceIntensity),
    )
}

/// Colossal Chorus — {6}{G}{G} Sorcery, Chorus. Starting intensity 2. That many Colossal Dreadmaws onto the battlefield.
pub fn colossal_chorus() -> CardDefinition {
    chorus(
        "Colossal Chorus",
        cost(&[generic(6), g(), g()]),
        CardType::Sorcery,
        2,
        conjures(Conjured::Named(book(&["Colossal Dreadmaw"])), Value::SourceIntensity, onto_battlefield(false)),
    )
}

/// Mycelic Ballad — {3}{B} Sorcery, Chorus. Starting intensity 2. Each player sacrifices that many creatures and you
/// gain that much life.
pub fn mycelic_ballad() -> CardDefinition {
    chorus(
        "Mycelic Ballad",
        cost(&[generic(3), b()]),
        CardType::Sorcery,
        2,
        seq(vec![
            Effect::Sacrifice {
                who: Selector::Player(PlayerRef::EachPlayer),
                count: Value::SourceIntensity,
                filter: R::Creature,
            },
            super::cmdr_kit::gain_by(Value::SourceIntensity),
        ]),
    )
}

/// Static Discharge — {1}{R} Sorcery. Starting intensity 3. That much to any target; your Static Discharges intensify.
pub fn static_discharge() -> CardDefinition {
    CardDefinition {
        intensity: 3,
        ..card(
            "Static Discharge",
            cost(&[generic(1), r()]),
            CardType::Sorcery,
            seq(vec![
                dmg(crate::effect::shortcut::target_any(), Value::SourceIntensity),
                intensify(Selector::CardsYouOwn(named("Static Discharge")), n(1)),
            ]),
        )
    }
}

/// Piece It Together — {U} Sorcery. Starting intensity 1. Draw a card, or an extra turn at intensity 4. Your copies
/// intensify.
pub fn piece_it_together() -> CardDefinition {
    CardDefinition {
        intensity: 1,
        ..card(
            "Piece It Together",
            cost(&[u()]),
            CardType::Sorcery,
            seq(vec![
                Effect::If {
                    cond: Predicate::ValueEquals(Value::SourceIntensity, n(4)),
                    then: Box::new(Effect::TakeExtraTurn { who: PlayerRef::You, count: n(1) }),
                    else_: Box::new(draw_n(1)),
                },
                intensify(Selector::CardsYouOwn(named("Piece It Together")), n(1)),
            ]),
        )
    }
}

/// Bellowsbreath Ogre — {2}{R} 3/3. Starting intensity 1. Attacks: its intensity in damage to any target, then it
/// intensifies.
pub fn bellowsbreath_ogre() -> CardDefinition {
    CardDefinition {
        intensity: 1,
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![on_attack(seq(vec![
            dmg(crate::effect::shortcut::target_any(), Value::SourceIntensity),
            intensify(Selector::This, n(1)),
        ]))],
        ..creature("Bellowsbreath Ogre", cost(&[generic(2), r()]), vec![C::Ogre, C::Shaman], 3, 3)
    }
}

/// Drix Interlacer — {1} Artifact. Another artifact of yours enters: it intensifies. {T}, sacrifice, sorcery speed: draw
/// half its intensity.
pub fn drix_interlacer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![enters_yours(
            R::Artifact.and(R::OtherThanSource),
            intensify(Selector::This, n(1)),
        )],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            sorcery_speed: true,
            ..sac_act(
                ManaCost::default(),
                Effect::Draw { who: Selector::You, amount: Value::HalvedRoundDown(arc(Value::SourceIntensity)) },
            )
        }],
        ..card("Drix Interlacer", cost(&[generic(1)]), CardType::Artifact, Effect::Noop)
    }
}

/// Arek, False Goldwarden — {W}{B} 2/2. Another creature of yours enters: your Areks intensify. {3}{W}{B}, {T},
/// sacrifice him: target opponent loses his intensity and you gain it.
pub fn arek_false_goldwarden() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![enters_yours(
            R::Creature.and(R::OtherThanSource),
            intensify(Selector::CardsYouOwn(named("Arek, False Goldwarden")), n(1)),
        )],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..sac_act(
                cost(&[generic(3), w(), b()]),
                super::cmdr_kit::target_player(
                    R::OpponentPlayer,
                    seq(vec![
                        Effect::LoseLife {
                            who: Selector::Player(PlayerRef::Target(0)),
                            amount: Value::SourceIntensity,
                        },
                        super::cmdr_kit::gain_by(Value::SourceIntensity),
                    ]),
                ),
            )
        }],
        ..legend(creature("Arek, False Goldwarden", cost(&[w(), b()]), vec![C::Human, C::Cleric], 2, 2))
    }
}

/// Quickbeast Amulet — {G}{W} Equipment. A creature of yours enters: it intensifies by its power. The wearer gets that
/// much. Equip {2}.
pub fn quickbeast_amulet() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        triggered_abilities: vec![enters_yours(
            R::Creature,
            intensify(Selector::This, Value::PowerOf(arc(Selector::TriggerSource))),
        )],
        static_abilities: vec![stat(
            "Equipped creature gets +X/+X, where X is this Equipment's intensity.",
            StaticEffect::PumpPTByValue {
                applies_to: Selector::attached_to(Selector::This),
                power: Value::SourceIntensity,
                toughness: Value::SourceIntensity,
            },
        )],
        ..super::cmdr_kit::equipment("Quickbeast Amulet", cost(&[g(), w()]), EquipBonus::default())
    }
}
