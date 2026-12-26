//! Lands used by the BRG and Goryo's demo decks.
//!
//! Conditional ETB-tapped behaviors (shocklands, fastlands, pathways with
//! face choice) are stubbed in their simplest form: they enter untapped and
//! produce both colors via two separate mana abilities. This keeps the
//! decks playable while the engine grows the necessary primitives. Surveil
//! lands and tap lands enter tapped via a self-targeting `Tap` trigger.

use super::super::{
    dual_land_untyped, enters_tapped, etb_gain_one, etb_surveil_one,
    tapland_typed, tapland_untyped,
    fastland_enters_tapped, two_other_lands_enters_tapped, hybrid_filter_land, land_type_reveal_land, painland,
    pay_one_filter_land, reveal_or_tapped_land, shockland, tap_add,
    tap_add_colorless, tri_land,
};
use crate::card::{
    CardDefinition, CardType, CounterType, Effect, EventKind, EventScope, EventSpec, LandType,
    SelectionRequirement, Selector, Subtypes, TriggeredAbility, Value,
};
use crate::effect::shortcut::target_filtered;
use crate::effect::{ActivatedAbility, ManaPayload, PlayerRef, Predicate, ZoneDest};
use crate::mana::{Color, ManaCost, cost, g, generic, r, u, w};

// ── Fastlands ────────────────────────────────────────────────────────────────
//
// Real Oracle: "ENTERS tapped unless you control two or fewer other lands."
// `fastland_enters_tapped` is the CR 614.1c replacement: if you already
// control three or more other lands, it enters tapped.

pub fn blackcleave_cliffs() -> CardDefinition {
    {
        let mut d = dual_land_untyped("Blackcleave Cliffs", Color::Black, Color::Red, vec![]);
        d.static_abilities.push(fastland_enters_tapped());
        d
    }
}

pub fn blooming_marsh() -> CardDefinition {
    {
        let mut d = dual_land_untyped("Blooming Marsh", Color::Black, Color::Green, vec![]);
        d.static_abilities.push(fastland_enters_tapped());
        d
    }
}

pub fn copperline_gorge() -> CardDefinition {
    {
        let mut d = dual_land_untyped("Copperline Gorge", Color::Red, Color::Green, vec![]);
        d.static_abilities.push(fastland_enters_tapped());
        d
    }
}

// ── Pathways ─────────────────────────────────────────────────────────────────
//
// Real Oracle: a Modal-Double-Faced-Card with a single-color land on each
// face — the player picks a face when playing the card from hand. We model
// this with `CardDefinition.back_face`: each pathway's *front* definition
// lists the front face's land type / mana ability and stamps the back face's
// definition into `back_face`. The default `GameAction::PlayLand(id)` plays
// the front face; `GameAction::PlayLandBack(id)` plays the back face (the
// engine swaps the `CardInstance.definition` to the back face's definition
// before placing on battlefield).

/// Single-color land face: `{T}: Add <color>`, no ETB-tap and no triggers.
///
/// ⚠ **A pathway face has NO basic land type.** Every one of the ten printed
/// "Land" with a plain `{T}: Add {C}` and nothing else, and giving the face the
/// matching basic type made it a Swamp / Island / … to everything that reads
/// one: a fetch searching for a Swamp, landwalk evasion, Domain. The mana was
/// never the reason for it — `tap_add` prints the ability outright, and
/// `intrinsic_land_mana_abilities_with` only adds one for a COMPUTED type the
/// card does not print, so dropping it leaves the mana exactly where it was.
fn pathway_face(name: &'static str, color: Color) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add(color)],
        ..Default::default()
    }
}

/// Build an MDFC pathway from front-face and back-face descriptors.
fn pathway(
    front_name: &'static str,
    front_color: Color,
    back_name: &'static str,
    back_color: Color,
) -> CardDefinition {
    let mut front = pathway_face(front_name, front_color);
    front.back_face = Some(Box::new(pathway_face(back_name, back_color)));
    front
}

/// Blightstep Pathway // Searstep Pathway — B/R MDFC. Front taps for {B};
/// back face (Searstep Pathway) taps for {R}. Neither prints a land subtype.
/// Played via `PlayLand(id)` (front) or `PlayLandBack(id)` (back).
pub fn blightstep_pathway() -> CardDefinition {
    pathway("Blightstep Pathway", Color::Black, "Searstep Pathway", Color::Red)
}

/// Darkbore Pathway // Slitherbore Pathway — B/G MDFC. Front taps for {B};
/// back (Slitherbore Pathway) taps for {G}.
pub fn darkbore_pathway() -> CardDefinition {
    pathway("Darkbore Pathway", Color::Black, "Slitherbore Pathway", Color::Green)
}

/// Branchloft Pathway // Boulderloft Pathway — G/W MDFC.
pub fn branchloft_pathway() -> CardDefinition {
    pathway("Branchloft Pathway", Color::Green, "Boulderloft Pathway", Color::White)
}

/// Clearwater Pathway // Murkwater Pathway — U/B MDFC.
pub fn clearwater_pathway() -> CardDefinition {
    pathway("Clearwater Pathway", Color::Blue, "Murkwater Pathway", Color::Black)
}

/// Cragcrown Pathway // Timbercrown Pathway — R/G MDFC.
pub fn cragcrown_pathway() -> CardDefinition {
    pathway("Cragcrown Pathway", Color::Red, "Timbercrown Pathway", Color::Green)
}

// ── Shocklands ───────────────────────────────────────────────────────────────
//
// Real Oracle: "As this enters the battlefield, you may pay 2 life. If you
// don't, it enters tapped." Modeled as a self-source ETB `ChooseMode` trigger
// (mode 0 pays 2 life, mode 1 taps the land). The engine's `ChooseMode`
// picks mode 0 by default for non-UI players, matching typical play.

pub fn godless_shrine() -> CardDefinition {
    shockland(
        "Godless Shrine",
        LandType::Plains,
        LandType::Swamp,
        Color::White,
        Color::Black,
    )
}

pub fn hallowed_fountain() -> CardDefinition {
    shockland(
        "Hallowed Fountain",
        LandType::Plains,
        LandType::Island,
        Color::White,
        Color::Blue,
    )
}

pub fn watery_grave() -> CardDefinition {
    shockland(
        "Watery Grave",
        LandType::Island,
        LandType::Swamp,
        Color::Blue,
        Color::Black,
    )
}

pub fn overgrown_tomb() -> CardDefinition {
    shockland(
        "Overgrown Tomb",
        LandType::Swamp,
        LandType::Forest,
        Color::Black,
        Color::Green,
    )
}

// ── Surveil lands (Murders at Karlov Manor) ─────────────────────────────────
//
// All surveil lands enter tapped and surveil 1 on ETB.

pub fn meticulous_archive() -> CardDefinition {
    tapland_typed(
        "Meticulous Archive",
        LandType::Plains,
        LandType::Island,
        Color::White,
        Color::Blue,
        etb_surveil_one(),
    )
}

pub fn shadowy_backstreet() -> CardDefinition {
    tapland_typed(
        "Shadowy Backstreet",
        LandType::Plains,
        LandType::Swamp,
        Color::White,
        Color::Black,
        etb_surveil_one(),
    )
}

pub fn undercity_sewers() -> CardDefinition {
    tapland_typed(
        "Undercity Sewers",
        LandType::Island,
        LandType::Swamp,
        Color::Blue,
        Color::Black,
        etb_surveil_one(),
    )
}

// ── Special lands ────────────────────────────────────────────────────────────

/// Gemstone Mine — Land. "Gemstone Mine enters with three mining counters
/// on it. {T}, Remove a mining counter from Gemstone Mine: Add one mana of
/// any color. If there are no mining counters on Gemstone Mine, sacrifice
/// it."
///
/// Modeled with a self-source ETB trigger that adds 3 charge counters
/// (engine has no `Mining` counter, so `Charge` stands in — gameplay-
/// equivalent for any non-proliferate interactions). The activated ability
/// folds the "remove a counter" cost into the resolved effect: remove → add
/// mana of any color → if no counters left, sacrifice. With the natural
/// progression (3 → 2 → 1 → 0 + sac), this taps the land for three mana
/// total before it dies.
pub fn gemstone_mine() -> CardDefinition {
    use crate::card::CounterType;
    CardDefinition {
        name: "Gemstone Mine",
        card_types: vec![CardType::Land],
        activated_abilities: vec![ActivatedAbility {
            energy_cost: 0,
            discard_cost: None,
            tap_cost: true,
            mana_cost: ManaCost::default(),
            // "{T}, Remove a mining counter": a cost, so no counter, no mana.
            remove_counter_cost: Some((CounterType::Charge, 1)),
            effect: Effect::Seq(vec![
                Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::AnyOneColor(Value::Const(1)),
                },
                Effect::If {
                    cond: Predicate::ValueAtMost(
                        Value::CountersOn {
                            what: std::sync::Arc::new(Selector::This),
                            kind: CounterType::Charge,
                        },
                        Value::Const(0),
                    ),
                    then: Box::new(Effect::SacrificeSource),
                    else_: Box::new(Effect::Noop),
                },
            ]),
            once_per_turn: false,
            sorcery_speed: false,
            sac_cost: false,
            condition: None,
            life_cost: 0,
            from_graveyard: false,
            exile_self_cost: false,
            exile_other_filter: None,
            self_counter_cost_reduction: None,
            sac_other_filter: None,
            tap_other_filter: None,
            from_hand: false,
            ..Default::default()
        }],
        // CR 614.1c — "enters with three mining counters".
        enters_with_counters: Some((CounterType::Charge, Value::Const(3))),
        ..Default::default()
    }
}

/// Gemstone Caverns — Legendary Land. "If Gemstone Caverns is in your
/// opening hand and you're not the starting player, you may begin the game
/// with Gemstone Caverns on the battlefield with a luck counter on it. If
/// you do, exile a card from your hand. {T}: Add {C}. If Gemstone Caverns has
/// a luck counter on it, instead add one mana of any color."
///
/// Wired:
///   * `opening_hand: Some(StartInPlay { tapped: false, extra: AddCounter Luck })`
///     — `apply_opening_hand_effects` puts the land in play untapped with a
///     luck counter for **any** player who has it in their opening hand
///     (the starting-player restriction and the "exile a card" cost are
///     skipped — acceptable for the demo).
///   * Two activated abilities: `{T}: Add {C}` and `{T}: Add 1 of any
///     color` gated on the (never removed) luck counter.
pub fn gemstone_caverns() -> CardDefinition {
    use crate::card::{CounterType, Supertype};
    use crate::effect::OpeningHandEffect;
    CardDefinition {
        name: "Gemstone Caverns",
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            // {T}: Add {C}.
            ActivatedAbility {
                energy_cost: 0,
                discard_cost: None,
                tap_cost: true,
                mana_cost: ManaCost::default(),
                effect: Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::Colorless(Value::Const(1)),
                },
                once_per_turn: false,
                sorcery_speed: false,
                sac_cost: false,
                condition: None,
                life_cost: 0,
                from_graveyard: false,
                exile_self_cost: false,
                exile_other_filter: None,
                self_counter_cost_reduction: None,
                sac_other_filter: None,
                tap_other_filter: None,
                from_hand: false,
                ..Default::default()
            },
            // {T}: with a luck counter, add one mana of any color instead.
            ActivatedAbility {
                energy_cost: 0,
                discard_cost: None,
                tap_cost: true,
                mana_cost: ManaCost::default(),
                effect: Effect::If {
                    cond: Predicate::ValueAtLeast(
                        Value::CountersOn {
                            what: std::sync::Arc::new(Selector::This),
                            kind: CounterType::Charge,
                        },
                        Value::Const(1),
                    ),
                    // Oracle: the luck counter stays — every tap is any color.
                    then: Box::new(Effect::AddMana {
                        who: PlayerRef::You,
                        pool: ManaPayload::AnyOneColor(Value::Const(1)),
                    }),
                    else_: Box::new(Effect::Noop),
                },
                once_per_turn: false,
                sorcery_speed: false,
                sac_cost: false,
                condition: None,
                life_cost: 0,
                from_graveyard: false,
                exile_self_cost: false,
                exile_other_filter: None,
                self_counter_cost_reduction: None,
                sac_other_filter: None,
                tap_other_filter: None,
                from_hand: false,
                ..Default::default()
            },
        ],
        opening_hand: Some(OpeningHandEffect::StartInPlay {
            tapped: false,
            // The engine has no dedicated `Luck` counter type, so we reuse
            // `Charge` — gameplay-equivalent here since only the
            // luck-removal ability reads it.
            extra: Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::Charge,
                amount: Value::Const(1),
            },
        }),
        ..Default::default()
    }
}

/// Cavern of Souls — Land. As this enters, choose a creature type.
/// {T}: Add {C}. {T}: Add one mana of any color; spend it only to cast a
/// creature spell of the chosen type, and that spell can't be countered
/// (mana provenance via `ManaPayload::RestrictedToChosenType`).
pub fn cavern_of_souls() -> CardDefinition {
    CardDefinition {
        name: "Cavern of Souls",
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                effect: Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::Colorless(Value::Const(1)),
                },
                ..Default::default()
            },
            ActivatedAbility {
                tap_cost: true,
                effect: Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::RestrictedToChosenType(Box::new(ManaPayload::AnyOneColor(
                        Value::Const(1),
                    ))),
                },
                ..Default::default()
            },
        ],
        as_enters_effect: Some(Effect::NameCreatureType {
            what: Selector::This,
        }),
        ..Default::default()
    }
}

/// Cephalid Coliseum — Land. "{T}: Add {U}. This land deals 1 damage to you.
/// Threshold — {U}, {T}, Sacrifice this land: Target player draws three
/// cards, then discards three cards. Activate only if there are seven or
/// more cards in your graveyard."
///
/// It does **not** enter tapped, and the second ability costs {U}, not
/// {2}{U} — both were invented here (`audit_invented_rider.py`, `etb_tap()`
/// row).
pub fn cephalid_coliseum() -> CardDefinition {
    CardDefinition {
        name: "Cephalid Coliseum",
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            // "{T}: Add {U}. This land deals 1 damage to you." The pain half
            // was missing (`audit_oracle_verbs.py`, `damage` class); it is
            // damage from the land, spelled the way `painland` spells it.
            ActivatedAbility {
                tap_cost: true,
                effect: Effect::Seq(vec![
                    Effect::AddMana {
                        who: PlayerRef::You,
                        pool: ManaPayload::Colors(vec![Color::Blue]),
                    },
                    Effect::DealDamage { to: Selector::You, amount: Value::Const(1) },
                ]),
                ..Default::default()
            },
            ActivatedAbility {
                energy_cost: 0,
                discard_cost: None,
                tap_cost: true,
                mana_cost: cost(&[u()]),
                effect: Effect::Seq(vec![
                    Effect::Draw {
                        who: target_filtered(crate::card::SelectionRequirement::Player),
                        amount: Value::Const(3),
                    },
                    Effect::Discard {
                        who: target_filtered(crate::card::SelectionRequirement::Player),
                        amount: Value::Const(3),
                        random: false,
                    },
                ]),
                once_per_turn: false,
                sorcery_speed: false,
                sac_cost: true,
                // "Threshold — … Activate only if there are seven or more
                // cards in your graveyard." Threshold is an ability word
                // with no rules meaning (CR 207.2c); the printed sentence is
                // the activation restriction (CR 602.5b). The gate was
                // missing, and the doc used to call shipping the ungated
                // version a deliberate simplification.
                condition: Some(Predicate::ThresholdActive {
                    who: PlayerRef::You,
                }),
                life_cost: 0,
                from_graveyard: false,
                exile_self_cost: false,
                exile_other_filter: None,
                self_counter_cost_reduction: None,
                sac_other_filter: None,
                tap_other_filter: None,
                from_hand: false,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Shelldock Isle — Legendary Land. Enters tapped. Hideaway 4 (CR 702.76). `{T}:
/// Add {U}.` `{U}, {T}: You may play the exiled card without paying its mana
/// cost if a library has twenty or fewer cards in it.`
pub fn shelldock_isle() -> CardDefinition {
    CardDefinition {
        name: "Shelldock Isle",
        supertypes: vec![],
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            tap_add(Color::Blue),
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[u()]),
                // "if a library has twenty or fewer cards in it" — any player's.
                condition: Some(Predicate::ForAnyPlayer {
                    who: PlayerRef::EachPlayer,
                    pred: Box::new(Predicate::ValueAtLeast(
                        Value::Const(20),
                        Value::LibrarySizeOf(PlayerRef::Triggerer),
                    )),
                }),
                // "Play": a hidden land is played (CR 305.3), a spell cast.
                effect: Effect::Seq(vec![
                    Effect::PlayLandAmongNow { what: Selector::CardExiledWithSource },
                    Effect::CastWithoutPayingImmediate {
                        reduce_generic: 0,
                        pay_own_cost: false,
                        what: Selector::CardExiledWithSource,
                        source_zone: crate::card::Zone::Exile,
                        exile_after: false,
                        copy: false,
                    },
                ]),
                ..Default::default()
            },
        ],
        // Enters tapped (CR 614.1c, a replacement) + Hideaway 4 on ETB.
        static_abilities: vec![enters_tapped()],
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource),
                effect: Effect::Hideaway {
                    count: Value::Const(4),
                },
            },
        ],
        ..Default::default()
    }
}

/// Shared body for the Lorwyn hideaway lands: enters tapped, Hideaway 4,
/// `{T}: Add {color}` + `{color}, {T}: play the hidden card free if `gate`.
fn lorwyn_hideaway_land(
    name: &'static str,
    color: Color,
    pip: crate::mana::ManaSymbol,
    gate: Predicate,
) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            tap_add(color),
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[pip]),
                condition: Some(gate),
                // "You may PLAY the exiled card": a hidden land is played
                // (your turn, a land play left — CR 305.3); a spell is cast.
                effect: Effect::Seq(vec![
                    Effect::PlayLandAmongNow { what: Selector::CardExiledWithSource },
                    Effect::CastWithoutPayingImmediate {
                        reduce_generic: 0,
                        pay_own_cost: false,
                        what: Selector::CardExiledWithSource,
                        source_zone: crate::card::Zone::Exile,
                        exile_after: false,
                        copy: false,
                    },
                ]),
                ..Default::default()
            },
        ],
        static_abilities: vec![enters_tapped()],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource),
            effect: Effect::Hideaway {
                count: Value::Const(4),
            },
        }],
        ..Default::default()
    }
}

/// Mosswort Bridge — hideaway land; plays the hidden card if creatures you
/// control have total power 10 or greater.
pub fn mosswort_bridge() -> CardDefinition {
    lorwyn_hideaway_land(
        "Mosswort Bridge",
        Color::Green,
        g(),
        Predicate::ValueAtLeast(
            Value::PowerOf(std::sync::Arc::new(Selector::EachPermanent(
                SelectionRequirement::Creature.and(SelectionRequirement::ControlledByYou),
            ))),
            Value::Const(10),
        ),
    )
}

/// Spinerock Knoll — hideaway land; plays the hidden card if an opponent was
/// dealt 7 or more damage this turn (damage, not life loss: a drain doesn't
/// count, infect damage does).
pub fn spinerock_knoll() -> CardDefinition {
    lorwyn_hideaway_land(
        "Spinerock Knoll",
        Color::Red,
        r(),
        Predicate::ForAnyPlayer {
            who: PlayerRef::EachOpponent,
            pred: Box::new(Predicate::ValueAtLeast(
                Value::DamageTakenThisTurn(PlayerRef::Triggerer),
                Value::Const(7),
            )),
        },
    )
}

/// Windbrisk Heights — hideaway land; plays the hidden card if you attacked
/// with three or more creatures this turn.
pub fn windbrisk_heights() -> CardDefinition {
    lorwyn_hideaway_land(
        "Windbrisk Heights",
        Color::White,
        w(),
        Predicate::ValueAtLeast(
            Value::CreaturesAttackedWithThisTurn(PlayerRef::You),
            Value::Const(3),
        ),
    )
}

/// Vesuva — Land. Enters tapped as a copy of any land on the battlefield
/// (CR 707.2, the `enters_as_copy` hook).
pub fn vesuva() -> CardDefinition {
    CardDefinition {
        name: "Vesuva",
        card_types: vec![CardType::Land],
        // CR 707.2 / 614.1c — "enter tapped as a copy of any land": an
        // as-enters choice, not a target (a hexproof land is fair game).
        enters_as_copy: Some(crate::card::EntersAsCopy {
            filter: SelectionRequirement::Land,
            tapped: true,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Thespian's Stage — Land. `{T}: Add {C}`; `{2}, {T}`: becomes a copy of
/// target land, except it has this ability.
pub fn thespians_stage() -> CardDefinition {
    CardDefinition {
        name: "Thespian's Stage",
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            tap_add_colorless(),
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[generic(2)]),
                // "…except it has this ability" (it keeps its own activated
                // abilities through the copy).
                effect: Effect::BecomeCopyOf {
                    what: Selector::This,
                    source: target_filtered(
                        SelectionRequirement::Land.and(SelectionRequirement::OtherThanSource),
                    ),
                    extra_creature_types: vec![],
                    keep_own_triggered: false,
                    keep_own_activated: true,
                    keep_name: false,
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Shifting Woodland — Land. Enters tapped unless you control a Forest.
/// `{T}: Add {G}`. Delirium — {2}{G}{G}: becomes a copy of target permanent
/// card in your graveyard until end of turn.
pub fn shifting_woodland() -> CardDefinition {
    use crate::effect::Duration;
    let permanent_card = SelectionRequirement::Creature
        .or(SelectionRequirement::Artifact)
        .or(SelectionRequirement::Enchantment)
        .or(SelectionRequirement::Planeswalker)
        .or(SelectionRequirement::Land);
    CardDefinition {
        name: "Shifting Woodland",
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            tap_add(Color::Green),
            ActivatedAbility {
                mana_cost: cost(&[generic(2), g(), g()]),
                condition: Some(Predicate::DeliriumActive {
                    who: PlayerRef::You,
                }),
                effect: Effect::BecomeCopyOfFor {
                    what: Selector::This,
                    source: target_filtered(permanent_card.and(SelectionRequirement::InYourGraveyard)),
                    duration: Duration::EndOfTurn,
                    non_legendary: false,
                },
                ..Default::default()
            },
        ],
        static_abilities: vec![crate::effect::StaticAbility {
            description: "This land enters tapped unless you control a Forest.",
            effect: crate::effect::StaticEffect::EntersTappedUnless {
                applies_to: Selector::This,
                condition: Predicate::SelectorExists(Selector::EachPermanent(
                    SelectionRequirement::HasLandType(LandType::Forest)
                        .and(SelectionRequirement::ControlledByYou)
                        .and(SelectionRequirement::OtherThanSource),
                )),
            },
        }],
        ..Default::default()
    }
}

// ── Manlands (CR 702 — lands that animate into creatures) ───────────────────

/// Build a creature-land (manland): enters tapped, taps for each of two
/// colors, and has a mana-cost activated ability that animates it into a
/// creature until end of turn via `Effect::BecomeCreature`. The animated
/// body keeps the Land type (it becomes a "land creature").
#[allow(clippy::too_many_arguments)]
fn manland(
    name: &'static str,
    color_a: Color,
    color_b: Color,
    animate_cost: ManaCost,
    power: i32,
    toughness: i32,
    keywords: Vec<crate::card::Keyword>,
) -> CardDefinition {
    use crate::card::CreatureType;
    let animate = ActivatedAbility {
        energy_cost: 0,
        discard_cost: None,
        tap_cost: false,
        mana_cost: animate_cost,
        effect: crate::effect::shortcut::colored_animation(Effect::BecomeCreature {
            what: Selector::This,
            power: Value::Const(power),
            toughness: Value::Const(toughness),
            creature_types: vec![CreatureType::Elemental],
            keywords,
            duration: crate::effect::Duration::EndOfTurn,
        }, &[color_a, color_b]),
        ..Default::default()
    };
    // ⚠ **A creature-land prints "Land" and no basic land type.** All
    // eighteen carried two until 2026-09-01, which made them fetchable by
    // "search for a Forest card", live to landwalk and counted for domain.
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add(color_a), tap_add(color_b), animate],
        static_abilities: vec![enters_tapped()],
        ..Default::default()
    }
}

/// Celestial Colonnade — UW manland. Enters tapped, taps for {W}/{U}.
/// {3}{W}{U}: becomes a 4/4 white-blue Elemental with flying and vigilance
/// until end of turn (still a land).
pub fn celestial_colonnade() -> CardDefinition {
    use crate::card::Keyword;
    manland(
        "Celestial Colonnade",
        Color::White,
        Color::Blue,
        cost(&[generic(3), crate::mana::w(), u()]),
        4,
        4,
        vec![Keyword::Flying, Keyword::Vigilance],
    )
}

/// Creeping Tar Pit — UB manland. Enters tapped, taps for {U}/{B}.
/// {1}{U}{B}: becomes a 3/2 blue-black Elemental that can't be blocked
/// until end of turn (still a land).
pub fn creeping_tar_pit() -> CardDefinition {
    use crate::card::Keyword;
    manland(
        "Creeping Tar Pit",
        Color::Blue,
        Color::Black,
        cost(&[generic(1), u(), crate::mana::b()]),
        3,
        2,
        vec![Keyword::Unblockable],
    )
}

/// Hissing Quagmire — BG manland. Enters tapped, taps for {B}/{G}.
/// {1}{B}{G}: becomes a 2/2 black-green Elemental with deathtouch until end
/// of turn (still a land).
pub fn hissing_quagmire() -> CardDefinition {
    use crate::card::Keyword;
    manland(
        "Hissing Quagmire",
        Color::Black,
        Color::Green,
        cost(&[generic(1), crate::mana::b(), crate::mana::g()]),
        2,
        2,
        vec![Keyword::Deathtouch],
    )
}

/// Needle Spires — RW manland. Enters tapped, taps for {R}/{W}.
/// {2}{R}{W}: becomes a 2/1 red-white Elemental with double strike until end
/// of turn (still a land).
pub fn needle_spires() -> CardDefinition {
    use crate::card::Keyword;
    manland(
        "Needle Spires",
        Color::Red,
        Color::White,
        cost(&[generic(2), crate::mana::r(), crate::mana::w()]),
        2,
        1,
        vec![Keyword::DoubleStrike],
    )
}

// ── Colorless creature-lands ({T}: Add {C}; animate into a creature) ─────────

/// Build a colorless manland: enters untapped, `{T}: Add {C}`, and a
/// mana-cost ability that animates it into a creature until end of turn
/// (`artifact`: an artifact creature, Mishra's Factory and the Nexuses).
pub(crate) fn colorless_manland(
    name: &'static str,
    animate_cost: ManaCost,
    power: i32,
    toughness: i32,
    creature_types: Vec<crate::card::CreatureType>,
    keywords: Vec<crate::card::Keyword>,
    artifact: bool,
) -> CardDefinition {
    let become_ = Effect::BecomeCreature {
        what: Selector::This,
        power: Value::Const(power),
        toughness: Value::Const(toughness),
        creature_types,
        keywords,
        duration: crate::effect::Duration::EndOfTurn,
    };
    let animate = ActivatedAbility {
        mana_cost: animate_cost,
        // "becomes a … artifact creature" — the artifact type rides the turn.
        effect: if artifact {
            Effect::Seq(vec![
                become_,
                Effect::AddCardTypeIndefinitely { what: Selector::This, card_type: CardType::Artifact, until_eot: true },
            ])
        } else {
            become_
        },
        ..Default::default()
    };
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add_colorless(), animate],
        ..Default::default()
    }
}

/// "[cost], {T}: Target [attacking] `kind` creature gets +n/+n until end of
/// turn" — the colorless manlands' pump.
pub(crate) fn manland_pump(
    mana: ManaCost,
    kind: crate::card::CreatureType,
    attacking: bool,
    n: i32,
) -> ActivatedAbility {
    use SelectionRequirement as R;
    let mut filter = R::Creature.and(R::HasCreatureType(kind));
    if attacking {
        filter = filter.and(R::IsAttacking);
    }
    ActivatedAbility {
        mana_cost: mana,
        tap_cost: true,
        effect: Effect::PumpPT {
            what: target_filtered(filter),
            power: Value::Const(n),
            toughness: Value::Const(n),
            duration: crate::effect::Duration::EndOfTurn,
        },
        ..Default::default()
    }
}

/// Mutavault — `{T}: Add {C}`. `{1}`: becomes a 2/2 creature with all creature
/// types until end of turn (still a land; CR 205.3 — a layer-4 type).
pub fn mutavault() -> CardDefinition {
    let mut def = colorless_manland("Mutavault", cost(&[generic(1)]), 2, 2, vec![], vec![], false);
    with_all_creature_types(&mut def.activated_abilities[1]);
    def
}

/// "…a creature with all creature types until end of turn": the man-land's
/// animation also gains every creature type in layer 4 (CR 205.3, 613.6), not
/// as a granted changeling a layer-6 strip would take.
pub(crate) fn with_all_creature_types(animate: &mut ActivatedAbility) {
    let become_ = std::mem::replace(&mut animate.effect, Effect::Noop);
    animate.effect = Effect::Seq(vec![
        become_,
        Effect::GainAllCreatureTypes { what: Selector::This, duration: crate::effect::Duration::EndOfTurn },
    ]);
}

/// Mishra's Factory — `{T}: Add {C}`. `{1}`: becomes a 2/2 Assembly-Worker
/// artifact creature until end of turn (still a land). `{T}`: target
/// Assembly-Worker creature gets +1/+1 until end of turn.
pub fn mishras_factory() -> CardDefinition {
    use crate::card::CreatureType;
    let mut def = colorless_manland(
        "Mishra's Factory",
        cost(&[generic(1)]),
        2,
        2,
        vec![CreatureType::AssemblyWorker],
        vec![],
        true,
    );
    def.activated_abilities.push(manland_pump(cost(&[]), CreatureType::AssemblyWorker, false, 1));
    def
}

/// Inkmoth Nexus — `{T}: Add {C}`. `{1}`: becomes a 1/1 Phyrexian Blinkmoth
/// artifact creature with flying and infect until end of turn (still a land).
pub fn inkmoth_nexus() -> CardDefinition {
    use crate::card::{CreatureType, Keyword};
    colorless_manland(
        "Inkmoth Nexus",
        cost(&[generic(1)]),
        1,
        1,
        vec![CreatureType::Phyrexian, CreatureType::Blinkmoth],
        vec![Keyword::Flying, Keyword::Infect],
        true,
    )
}

/// Blinkmoth Nexus — `{T}: Add {C}`. `{1}`: becomes a 1/1 Blinkmoth artifact
/// creature with flying until end of turn (still a land). `{1}, {T}`: target
/// Blinkmoth creature gets +1/+1 until end of turn.
pub fn blinkmoth_nexus() -> CardDefinition {
    use crate::card::{CreatureType, Keyword};
    let mut def = colorless_manland(
        "Blinkmoth Nexus",
        cost(&[generic(1)]),
        1,
        1,
        vec![CreatureType::Blinkmoth],
        vec![Keyword::Flying],
        true,
    );
    def.activated_abilities.push(manland_pump(cost(&[generic(1)]), CreatureType::Blinkmoth, false, 1));
    def
}

/// Build a Restless creature-land (MOM/LCI cycle): enters tapped, taps for two
/// colors, animates into a specific creature for a cost, and has an on-attack
/// trigger. The lands carry no basic land types (typeless), unlike `manland`.
#[allow(clippy::too_many_arguments)]
fn restless_land(
    name: &'static str,
    color_a: Color,
    color_b: Color,
    animate_cost: ManaCost,
    power: i32,
    toughness: i32,
    creature_types: Vec<crate::card::CreatureType>,
    keywords: Vec<crate::card::Keyword>,
    attack_effect: Effect,
) -> CardDefinition {
    use crate::effect::Duration;
    let animate = ActivatedAbility {
        mana_cost: animate_cost,
        effect: crate::effect::shortcut::colored_animation(Effect::BecomeCreature {
            what: Selector::This,
            power: Value::Const(power),
            toughness: Value::Const(toughness),
            creature_types,
            keywords,
            duration: Duration::EndOfTurn,
        }, &[color_a, color_b]),
        ..Default::default()
    };
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add(color_a), tap_add(color_b), animate],
        static_abilities: vec![enters_tapped()],
        triggered_abilities: vec![crate::effect::shortcut::on_attack(attack_effect)],
        ..Default::default()
    }
}

/// Restless Reef — U/B. `{2}{U}{B}`: 4/4 deathtouch Shark. Whenever it
/// attacks, target player mills four.
pub fn restless_reef() -> CardDefinition {
    use crate::card::{CreatureType, Keyword};
    use crate::effect::shortcut::target_filtered;
    restless_land(
        "Restless Reef",
        Color::Blue,
        Color::Black,
        cost(&[generic(2), u(), crate::mana::b()]),
        4,
        4,
        vec![CreatureType::Shark],
        vec![Keyword::Deathtouch],
        Effect::Mill {
            who: target_filtered(crate::card::SelectionRequirement::Player),
            amount: Value::Const(4),
        },
    )
}

/// Restless Bivouac — R/W. `{1}{R}{W}`: 2/2 Ox. Whenever it attacks, put a
/// +1/+1 counter on target creature you control.
pub fn restless_bivouac() -> CardDefinition {
    use crate::card::{CreatureType, SelectionRequirement as R};
    use crate::effect::shortcut::target_filtered;
    restless_land(
        "Restless Bivouac",
        Color::Red,
        Color::White,
        cost(&[generic(1), crate::mana::r(), crate::mana::w()]),
        2,
        2,
        vec![CreatureType::Ox],
        vec![],
        Effect::AddCounter {
            what: target_filtered(R::Creature.and(R::ControlledByYou)),
            kind: crate::card::CounterType::PlusOnePlusOne,
            amount: Value::Const(1),
        },
    )
}

/// Restless Vinestalk — G/U. `{3}{G}{U}`: 5/5 trample Plant. Whenever it
/// attacks, up to one other target creature has base P/T 3/3 until EOT.
pub fn restless_vinestalk() -> CardDefinition {
    use crate::card::{CreatureType, Keyword, SelectionRequirement as R};
    use crate::effect::shortcut::target_filtered;
    restless_land(
        "Restless Vinestalk",
        Color::Green,
        Color::Blue,
        cost(&[generic(3), crate::mana::g(), u()]),
        5,
        5,
        vec![CreatureType::Plant],
        vec![Keyword::Trample],
        Effect::MayDo {
            description: "Up to one other target creature has base power and toughness 3/3".into(),
            body: Box::new(Effect::SetBasePT {
                what: target_filtered(R::Creature.and(R::OtherThanSource)),
                power: Value::Const(3),
                toughness: Value::Const(3),
                duration: crate::effect::Duration::EndOfTurn,
            }),
        },
    )
}

/// Restless Fortress — W/B. `{2}{W}{B}`: 1/4 Nightmare. Whenever it
/// attacks, defending player loses 2 life and you gain 2 life.
pub fn restless_fortress() -> CardDefinition {
    use crate::card::CreatureType;
    restless_land(
        "Restless Fortress",
        Color::White,
        Color::Black,
        cost(&[generic(2), crate::mana::w(), crate::mana::b()]),
        1,
        4,
        vec![CreatureType::Nightmare],
        vec![],
        Effect::Drain {
            from: Selector::Player(PlayerRef::DefendingPlayer),
            to: Selector::You,
            amount: Value::Const(2),
        },
    )
}

/// Restless Ridgeline — R/G. `{2}{R}{G}`: 3/4 Dinosaur. Whenever it
/// attacks, another target attacking creature gets +2/+0 and untaps.
pub fn restless_ridgeline() -> CardDefinition {
    use crate::card::{CreatureType, SelectionRequirement as R};
    use crate::effect::Duration;
    use crate::effect::shortcut::target_filtered;
    restless_land(
        "Restless Ridgeline",
        Color::Red,
        Color::Green,
        cost(&[generic(2), crate::mana::r(), crate::mana::g()]),
        3,
        4,
        vec![CreatureType::Dinosaur],
        vec![],
        Effect::Seq(vec![
            Effect::PumpPT {
                what: target_filtered(R::Creature.and(R::IsAttacking).and(R::OtherThanSource)),
                power: Value::Const(2),
                toughness: Value::Const(0),
                duration: Duration::EndOfTurn,
            },
            Effect::Untap {
                what: Selector::Target(0),
                up_to: None,
            },
        ]),
    )
}

/// Restless Cottage — B/G. `{2}{B}{G}`: 4/4 Horror. Whenever it attacks,
/// create a Food token and exile up to one target card from a graveyard.
pub fn restless_cottage() -> CardDefinition {
    use crate::card::CreatureType;
    restless_land(
        "Restless Cottage",
        Color::Black,
        Color::Green,
        cost(&[generic(2), crate::mana::b(), crate::mana::g()]),
        4,
        4,
        vec![CreatureType::Horror],
        vec![],
        Effect::Seq(vec![
            Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::Const(1),
                definition: std::sync::Arc::new(crabomination_base::tokens::food_token()),
            },
            Effect::OptionalTargets {
                min: 0,
                body: Box::new(Effect::Exile {
                    what: crate::effect::shortcut::target_filtered(SelectionRequirement::Any.from_any_graveyard()),
                }),
            },
        ]),
    )
}

/// Restless Spire — U/R creature-land. Enters tapped, `{T}: Add {U} or {R}`.
/// `{U}{R}`: becomes a 2/1 Elemental with first strike until end of turn (still
/// a land). Whenever it attacks, scry 1.
pub fn restless_spire() -> CardDefinition {
    use crate::card::{CreatureType, Keyword};
    use crate::effect::Duration;
    let animate = ActivatedAbility {
        mana_cost: cost(&[u(), crate::mana::r()]),
        effect: Effect::BecomeCreature {
            what: Selector::This,
            power: Value::Const(2),
            toughness: Value::Const(1),
            creature_types: vec![CreatureType::Elemental],
            keywords: vec![Keyword::FirstStrike],
            duration: Duration::EndOfTurn,
        },
        ..Default::default()
    };
    CardDefinition {
        name: "Restless Spire",
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add(Color::Blue), tap_add(Color::Red), animate],
        static_abilities: vec![enters_tapped()],
        triggered_abilities: vec![crate::effect::shortcut::on_attack(Effect::Scry {
            who: PlayerRef::You,
            amount: Value::Const(1),
        })],
        ..Default::default()
    }
}

// ── Channel lands (Kamigawa: Neon Dynasty legendary lands) ───────────────────

/// Build a Channel land: a legendary land that taps for one color and has a
/// from-hand "Channel — [cost], Discard this card: [effect]" ability (CR
/// 702.16, via `from_hand` + `discard_self_cost`). The "costs {1} less per
/// legendary creature you control" rider rides `cost_reduction_per`.
fn channel_land(
    name: &'static str,
    color: Color,
    channel_cost: ManaCost,
    channel_effect: Effect,
) -> CardDefinition {
    use crate::card::{SelectionRequirement, Supertype};
    // Every channel land prints "this ability costs {1} less to activate for
    // each legendary creature you control."
    let discount = Some(
        SelectionRequirement::Creature
            .and(SelectionRequirement::HasSupertype(Supertype::Legendary))
            .and(SelectionRequirement::ControlledByYou),
    );
    CardDefinition {
        name,
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            tap_add(color),
            ActivatedAbility {
                mana_cost: channel_cost,
                effect: channel_effect,
                from_hand: true,
                discard_self_cost: true,
                cost_reduction_per: discount,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Boseiju, Who Endures — `{T}: Add {G}`. Channel — {1}{G}: destroy target
/// artifact, enchantment, or nonbasic land an opponent controls; that player
/// may fetch an untapped land with a basic land type.
pub fn boseiju_who_endures() -> CardDefinition {
    use crate::card::{LandType, SelectionRequirement as R};
    use crate::effect::shortcut::target_filtered;
    let owner = PlayerRef::ControllerOf(std::sync::Arc::new(Selector::Target(0)));
    let has_basic_type = R::HasLandType(LandType::Plains)
        .or(R::HasLandType(LandType::Island))
        .or(R::HasLandType(LandType::Swamp))
        .or(R::HasLandType(LandType::Mountain))
        .or(R::HasLandType(LandType::Forest));
    channel_land(
        "Boseiju, Who Endures",
        Color::Green,
        cost(&[generic(1), crate::mana::g()]),
        Effect::Seq(vec![
            Effect::Destroy {
                what: target_filtered(
                    R::Artifact
                        .or(R::Enchantment)
                        .or(R::IsNonbasicLand)
                        .and(R::ControlledByOpponent),
                ),
            },
            Effect::Search {
                who: owner.clone(),
                filter: has_basic_type,
                to: crate::effect::ZoneDest::Battlefield {
                    controller: owner,
                    tapped: false,
                },
            },
        ]),
    )
}

/// Otawara, Soaring City — `{T}: Add {U}`. Channel — {3}{U}: return target
/// artifact, creature, enchantment, or planeswalker to its owner's hand.
pub fn otawara_soaring_city() -> CardDefinition {
    use crate::card::SelectionRequirement as R;
    use crate::effect::shortcut::target_filtered;
    channel_land(
        "Otawara, Soaring City",
        Color::Blue,
        cost(&[generic(3), u()]),
        Effect::Move {
            what: target_filtered(
                R::Artifact
                    .or(R::Creature)
                    .or(R::Enchantment)
                    .or(R::Planeswalker),
            ),
            to: crate::effect::ZoneDest::Hand(PlayerRef::OwnerOfMoved),
        },
    )
}

/// Eiganjo, Seat of the Empire — `{T}: Add {W}`. Channel — {2}{W}: deal 4
/// damage to target attacking or blocking creature.
pub fn eiganjo_seat_of_the_empire() -> CardDefinition {
    use crate::card::SelectionRequirement as R;
    use crate::effect::shortcut::target_filtered;
    channel_land(
        "Eiganjo, Seat of the Empire",
        Color::White,
        cost(&[generic(2), crate::mana::w()]),
        Effect::DealDamage {
            to: target_filtered(R::Creature.and(R::IsAttacking.or(R::IsBlocking))),
            amount: Value::Const(4),
        },
    )
}

/// Sokenzan, Crucible of Defiance — `{T}: Add {R}`. Channel — {3}{R}: create
/// two 1/1 colorless Spirit creature tokens; they gain haste until end of turn.
pub fn sokenzan_crucible_of_defiance() -> CardDefinition {
    let spirit = crate::card::TokenDefinition {
        name: "Spirit".into(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![crate::card::CreatureType::Spirit],
            ..Default::default()
        },
        ..Default::default()
    };
    channel_land(
        "Sokenzan, Crucible of Defiance",
        Color::Red,
        cost(&[generic(3), crate::mana::r()]),
        crate::effect::shortcut::tokens_gain_until_eot(
            Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::Const(2),
                definition: std::sync::Arc::new(spirit),
            },
            &[crate::card::Keyword::Haste],
        ),
    )
}

/// Takenuma, Abandoned Mire — `{T}: Add {B}`. Channel — {3}{B}: mill three,
/// then return a creature or planeswalker card from your graveyard to hand.
pub fn takenuma_abandoned_mire() -> CardDefinition {
    use crate::card::SelectionRequirement as R;
    channel_land(
        "Takenuma, Abandoned Mire",
        Color::Black,
        cost(&[generic(3), crate::mana::b()]),
        Effect::Seq(vec![
            Effect::Mill {
                who: Selector::You,
                amount: Value::Const(3),
            },
            // "Return a creature or planeswalker card" — your choice.
            Effect::MoveChosen {
                from: Selector::CardsInZone {
                    who: PlayerRef::You,
                    zone: crate::card::Zone::Graveyard,
                    filter: R::Creature.or(R::Planeswalker),
                },
                filter: None,
                count: Value::ONE,
                up_to: false,
                to: crate::effect::ZoneDest::Hand(PlayerRef::You),
            },
        ]),
    )
}

/// Kessig Wolf Run — `{T}: Add {C}`. `{X}{R}, {T}`: target creature gets
/// +X/+0 and gains trample until end of turn.
pub fn kessig_wolf_run() -> CardDefinition {
    use crate::card::Keyword;
    use crate::effect::Duration;
    use crate::effect::shortcut::target_filtered;
    let pump = ActivatedAbility {
        tap_cost: true,
        mana_cost: cost(&[crate::mana::x(), crate::mana::r(), crate::mana::g()]),
        effect: Effect::Seq(vec![
            Effect::PumpPT {
                what: target_filtered(crate::card::SelectionRequirement::Creature),
                power: Value::XFromCost,
                toughness: Value::Const(0),
                duration: Duration::EndOfTurn,
            },
            Effect::GrantKeyword {
                what: Selector::Target(0),
                keyword: Keyword::Trample,
                duration: Duration::EndOfTurn,
            },
        ]),
        ..Default::default()
    };
    CardDefinition {
        name: "Kessig Wolf Run",
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add_colorless(), pump],
        ..Default::default()
    }
}

/// Hengegate Pathway // Mistgate Pathway — W/U MDFC.
pub fn hengegate_pathway() -> CardDefinition {
    pathway("Hengegate Pathway", Color::White, "Mistgate Pathway", Color::Blue)
}

/// Riverglide Pathway // Lavaglide Pathway — U/R MDFC.
pub fn riverglide_pathway() -> CardDefinition {
    pathway("Riverglide Pathway", Color::Blue, "Lavaglide Pathway", Color::Red)
}

/// Barkchannel Pathway // Tidechannel Pathway — G/U MDFC.
pub fn barkchannel_pathway() -> CardDefinition {
    pathway("Barkchannel Pathway", Color::Green, "Tidechannel Pathway", Color::Blue)
}

/// Brightclimb Pathway // Grimclimb Pathway — W/B MDFC.
pub fn brightclimb_pathway() -> CardDefinition {
    pathway("Brightclimb Pathway", Color::White, "Grimclimb Pathway", Color::Black)
}

/// Needleverge Pathway // Pillarverge Pathway — R/W MDFC.
pub fn needleverge_pathway() -> CardDefinition {
    pathway("Needleverge Pathway", Color::Red, "Pillarverge Pathway", Color::White)
}

// ── Painlands (allied + enemy "Wastes/Reef/Forge" cycle) ─────────────────────
//
// `{T}: Add {C}` plus two `{T}: Add {color}, deals 1 damage to you` abilities;
// no basic land types, enters untapped. Built via `super::super::painland`.

pub fn adarkar_wastes() -> CardDefinition {
    painland("Adarkar Wastes", Color::White, Color::Blue)
}
pub fn underground_river() -> CardDefinition {
    painland("Underground River", Color::Blue, Color::Black)
}
pub fn sulfurous_springs() -> CardDefinition {
    painland("Sulfurous Springs", Color::Black, Color::Red)
}
pub fn karplusan_forest() -> CardDefinition {
    painland("Karplusan Forest", Color::Red, Color::Green)
}
pub fn brushland() -> CardDefinition {
    painland("Brushland", Color::Green, Color::White)
}
pub fn caves_of_koilos() -> CardDefinition {
    painland("Caves of Koilos", Color::White, Color::Black)
}
pub fn shivan_reef() -> CardDefinition {
    painland("Shivan Reef", Color::Blue, Color::Red)
}
pub fn llanowar_wastes() -> CardDefinition {
    painland("Llanowar Wastes", Color::Black, Color::Green)
}
pub fn yavimaya_coast() -> CardDefinition {
    painland("Yavimaya Coast", Color::Green, Color::Blue)
}
pub fn battlefield_forge() -> CardDefinition {
    painland("Battlefield Forge", Color::Red, Color::White)
}

// ── Rainbow lands ────────────────────────────────────────────────────────────

/// City of Brass — whenever this land becomes tapped, it deals 1 damage to
/// you (a trigger, so tapped any way it deals the damage, and it uses the
/// stack); {T}: add one mana of any color.
pub fn city_of_brass() -> CardDefinition {
    CardDefinition {
        name: "City of Brass",
        card_types: vec![CardType::Land],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::Tapped, EventScope::SelfSource),
            effect: Effect::DealDamage { to: Selector::You, amount: Value::Const(1) },
        }],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(Value::Const(1)) },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Mana Confluence — `{T}, Pay 1 life: Add one mana of any color.`
pub fn mana_confluence() -> CardDefinition {
    CardDefinition {
        name: "Mana Confluence",
        card_types: vec![CardType::Land],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            life_cost: 1,
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::AnyOneColor(Value::Const(1)),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Ghost Quarter — `{T}: Add {C}` plus `{T}, Sacrifice this land: Destroy
/// target land. Its controller may search their library for a basic land
/// card, put it onto the battlefield, then shuffle.` The search is the
/// destroyed land's controller's choice (`MayDoBy`), seated as "you" for
/// the search and the destination.
pub fn ghost_quarter() -> CardDefinition {
    use crate::card::SelectionRequirement;
    CardDefinition {
        name: "Ghost Quarter",
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            tap_add_colorless(),
            ActivatedAbility {
                tap_cost: true,
                sac_cost: true,
                effect: Effect::Seq(vec![
                    Effect::Destroy {
                        what: crate::effect::shortcut::target_filtered(SelectionRequirement::Land),
                    },
                    // "Its controller may search their library for a basic
                    // land card, put it onto the battlefield, then shuffle."
                    // The rider was omitted (`audit_oracle_verbs.py`,
                    // `search_library` class).
                    Effect::MayDoBy {
                        who: PlayerRef::ControllerOf(std::sync::Arc::new(Selector::Target(0))),
                        description: "Search for a basic land?".into(),
                        body: Box::new(Effect::Search {
                            who: PlayerRef::You,
                            filter: SelectionRequirement::IsBasicLand,
                            to: crate::effect::ZoneDest::Battlefield {
                                controller: PlayerRef::You,
                                tapped: false,
                            },
                        }),
                    },
                ]),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Field of Ruin — Land. "{T}: Add {C}." "{2}, {T}, Sacrifice this: Destroy
/// target nonbasic land an opponent controls. Each player searches their
/// library for a basic land card, puts it onto the battlefield, then
/// shuffles."
pub fn field_of_ruin() -> CardDefinition {
    use crate::card::SelectionRequirement;
    CardDefinition {
        name: "Field of Ruin",
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            tap_add_colorless(),
            ActivatedAbility {
                tap_cost: true,
                sac_cost: true,
                mana_cost: crate::mana::cost(&[crate::mana::generic(2)]),
                effect: Effect::Seq(vec![
                    Effect::Destroy {
                        what: crate::effect::shortcut::target_filtered(
                            SelectionRequirement::IsNonbasicLand
                                .and(SelectionRequirement::ControlledByOpponent),
                        ),
                    },
                    // "Each player searches their library for a basic land
                    // card, puts it onto the battlefield, then shuffles."
                    // Symmetric and not optional; the rider was omitted and
                    // the target filter was missing its opponent half
                    // (`audit_oracle_verbs.py`, `search_library` class).
                    // `EachPlayerDoes` rather than `Search { who: EachPlayer }`:
                    // the destination's `controller` is the *effect's*
                    // controller, so a bare symmetric search puts everyone's
                    // basic onto the activator's battlefield. `EachPlayerDoes`
                    // re-seats "you" per player, in APNAP order.
                    Effect::EachPlayerDoes {
                        who: PlayerRef::EachPlayer,
                        body: Box::new(Effect::Search {
                            who: PlayerRef::You,
                            filter: SelectionRequirement::IsBasicLand,
                            to: crate::effect::ZoneDest::Battlefield {
                                controller: PlayerRef::You,
                                tapped: false,
                            },
                        }),
                    },
                ]),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

// ── Khans life-gain taplands ───────────────────────────────────────────────
//
// "~ enters tapped. When ~ enters, you gain 1 life. {T}: Add {C1} or {C2}."
// `dual_land_with` supplies the two color mana abilities; the shared
// `enters_tapped` replacement taps it and the `etb_gain_one` trigger gains the life.

pub fn tranquil_cove() -> CardDefinition {
    tapland_untyped(
        "Tranquil Cove",
        Color::White,
        Color::Blue,
        etb_gain_one(),
    )
}

pub fn dismal_backwater() -> CardDefinition {
    tapland_untyped(
        "Dismal Backwater",
        Color::Blue,
        Color::Black,
        etb_gain_one(),
    )
}

pub fn bloodfell_caves() -> CardDefinition {
    tapland_untyped(
        "Bloodfell Caves",
        Color::Black,
        Color::Red,
        etb_gain_one(),
    )
}

pub fn rugged_highlands() -> CardDefinition {
    tapland_untyped(
        "Rugged Highlands",
        Color::Red,
        Color::Green,
        etb_gain_one(),
    )
}

pub fn blossoming_sands() -> CardDefinition {
    tapland_untyped(
        "Blossoming Sands",
        Color::Green,
        Color::White,
        etb_gain_one(),
    )
}

// IKO completes the enemy-pair half of the gain-tapland cycle.
pub fn jungle_hollow() -> CardDefinition {
    tapland_untyped(
        "Jungle Hollow",
        Color::Black,
        Color::Green,
        etb_gain_one(),
    )
}

pub fn scoured_barrens() -> CardDefinition {
    tapland_untyped(
        "Scoured Barrens",
        Color::White,
        Color::Black,
        etb_gain_one(),
    )
}

pub fn swiftwater_cliffs() -> CardDefinition {
    tapland_untyped(
        "Swiftwater Cliffs",
        Color::Blue,
        Color::Red,
        etb_gain_one(),
    )
}

pub fn thornwood_falls() -> CardDefinition {
    tapland_untyped(
        "Thornwood Falls",
        Color::Green,
        Color::Blue,
        etb_gain_one(),
    )
}

pub fn wind_scarred_crag() -> CardDefinition {
    tapland_untyped(
        "Wind-Scarred Crag",
        Color::Red,
        Color::White,
        etb_gain_one(),
    )
}

// ── Khans wedge tri-lands (enters tapped, taps for three colors) ────────────

pub fn sandsteppe_citadel() -> CardDefinition {
    tri_land(
        "Sandsteppe Citadel",
        Color::White,
        Color::Black,
        Color::Green,
    )
}

pub fn mystic_monastery() -> CardDefinition {
    tri_land("Mystic Monastery", Color::Blue, Color::Red, Color::White)
}

pub fn opulent_palace() -> CardDefinition {
    tri_land("Opulent Palace", Color::Black, Color::Green, Color::Blue)
}

pub fn nomad_outpost() -> CardDefinition {
    tri_land("Nomad Outpost", Color::Red, Color::White, Color::Black)
}

pub fn frontier_bivouac() -> CardDefinition {
    tri_land("Frontier Bivouac", Color::Green, Color::Blue, Color::Red)
}

// ── Shards shard tri-lands (enters tapped, taps for three colors) ───────────
//
// The other half of the same cycle as the Khans wedges above, and the same
// body: `{T}: Add {A}, {B}, or {C}` over an enters-tapped trigger. The colour
// order is the printed one.

pub fn arcane_sanctum() -> CardDefinition {
    tri_land("Arcane Sanctum", Color::White, Color::Blue, Color::Black)
}

pub fn crumbling_necropolis() -> CardDefinition {
    tri_land(
        "Crumbling Necropolis",
        Color::Blue,
        Color::Black,
        Color::Red,
    )
}

pub fn savage_lands() -> CardDefinition {
    tri_land("Savage Lands", Color::Black, Color::Red, Color::Green)
}

pub fn jungle_shrine() -> CardDefinition {
    tri_land("Jungle Shrine", Color::Red, Color::Green, Color::White)
}

pub fn seaside_citadel() -> CardDefinition {
    tri_land("Seaside Citadel", Color::Green, Color::White, Color::Blue)
}

// ── Filter lands, the seven the catalog was missing ─────────────────────────
//
// `{T}: Add {C}.` plus `{A/B}, {T}: Add {A}{A}, {A}{B}, or {B}{B}.` The other
// three of the ten (Sunken Ruins, Fetid Heath, Fire-Lit Thicket) live in the
// Commander deck files that first needed them and share this same body via
// `sets::hybrid_filter_land`.

pub fn mystic_gate() -> CardDefinition {
    hybrid_filter_land("Mystic Gate", Color::White, Color::Blue)
}

pub fn graven_cairns() -> CardDefinition {
    hybrid_filter_land("Graven Cairns", Color::Black, Color::Red)
}

pub fn wooded_bastion() -> CardDefinition {
    hybrid_filter_land("Wooded Bastion", Color::Green, Color::White)
}

pub fn cascade_bluffs() -> CardDefinition {
    hybrid_filter_land("Cascade Bluffs", Color::Blue, Color::Red)
}

pub fn twilight_mire() -> CardDefinition {
    hybrid_filter_land("Twilight Mire", Color::Black, Color::Green)
}

pub fn rugged_prairie() -> CardDefinition {
    hybrid_filter_land("Rugged Prairie", Color::Red, Color::White)
}

pub fn flooded_grove() -> CardDefinition {
    hybrid_filter_land("Flooded Grove", Color::Green, Color::Blue)
}

// ── Pay-one filter lands, the enemy five ────────────────────────────────────
//
// `{1}, {T}: Add {A}{B}.` and nothing else — the other cycle called "filter
// lands". The allied five (Odyssey: Skycloud Expanse, Darkwater Catacombs,
// Shadowblood Ridge, Mossfire Valley, Sungrass Prairie) are in `sets::ody`
// and share this body through `sets::pay_one_filter_land`.

pub fn desolate_mire() -> CardDefinition {
    pay_one_filter_land("Desolate Mire", Color::White, Color::Black)
}

pub fn ferrous_lake() -> CardDefinition {
    pay_one_filter_land("Ferrous Lake", Color::Blue, Color::Red)
}

pub fn viridescent_bog() -> CardDefinition {
    pay_one_filter_land("Viridescent Bog", Color::Black, Color::Green)
}

pub fn sunscorched_divide() -> CardDefinition {
    pay_one_filter_land("Sunscorched Divide", Color::Red, Color::White)
}

pub fn overflowing_basin() -> CardDefinition {
    pay_one_filter_land("Overflowing Basin", Color::Green, Color::Blue)
}

// ── Utility lands: `{T}: Add {C}` plus one activated ability ────────────────

/// Spire of Industry — Land. "{T}: Add {C}. {T}, Pay 1 life: Add one mana of
/// any color. Activate only if you control an artifact."
pub fn spire_of_industry() -> CardDefinition {
    CardDefinition {
        name: "Spire of Industry",
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            tap_add_colorless(),
            ActivatedAbility {
                tap_cost: true,
                life_cost: 1,
                condition: Some(Predicate::SelectorExists(Selector::EachPermanent(
                    SelectionRequirement::Artifact.and(SelectionRequirement::ControlledByYou),
                ))),
                effect: Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::AnyOneColor(Value::ONE),
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Cabal Stronghold — Land. "{T}: Add {C}. {3}, {T}: Add {B} for each basic
/// Swamp you control."
///
/// ⚠ **basic** Swamp: a Swamp dual (Vernal Fen, Witch's Cottage) has the land
/// type and not the supertype, so the filter carries `IsBasicLand` as well as
/// `HasLandType(Swamp)`.
pub fn cabal_stronghold() -> CardDefinition {
    CardDefinition {
        name: "Cabal Stronghold",
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            tap_add_colorless(),
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[generic(3)]),
                effect: Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::OfColor(
                        Color::Black,
                        Value::count(Selector::EachPermanent(
                            SelectionRequirement::IsBasicLand
                                .and(SelectionRequirement::HasLandType(LandType::Swamp))
                                .and(SelectionRequirement::ControlledByYou),
                        )),
                    ),
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Gavony Township — Land. "{T}: Add {C}. {2}{G}{W}, {T}: Put a +1/+1 counter
/// on each creature you control."
pub fn gavony_township() -> CardDefinition {
    CardDefinition {
        name: "Gavony Township",
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            tap_add_colorless(),
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[generic(2), g(), w()]),
                effect: Effect::AddCounter {
                    what: Selector::EachPermanent(
                        SelectionRequirement::Creature
                            .and(SelectionRequirement::ControlledByYou),
                    ),
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::ONE,
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Hall of Heliod's Generosity — Legendary Land. "{T}: Add {C}. {1}{W}, {T}:
/// Put target enchantment card from your graveyard on top of your library."
pub fn hall_of_heliods_generosity() -> CardDefinition {
    use crate::effect::LibraryPosition;
    CardDefinition {
        name: "Hall of Heliod's Generosity",
        card_types: vec![CardType::Land],
        supertypes: vec![crate::card::Supertype::Legendary],
        activated_abilities: vec![
            tap_add_colorless(),
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[generic(1), w()]),
                effect: Effect::Move {
                    what: target_filtered(
                        SelectionRequirement::Enchantment
                            .and(SelectionRequirement::InYourGraveyard),
                    ),
                    to: ZoneDest::Library {
                        who: PlayerRef::You,
                        pos: LibraryPosition::Top,
                    },
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

// ── Reveal-or-tapped lands, the five the catalog was missing ────────────────
//
// "As this land enters, you may reveal a [X] card from your hand. If you
// don't, this land enters tapped." Two name land types (Shadows over
// Innistrad), three name a creature type (Lorwyn). The other ten live in
// `sets::stx`, `sets::decks::modern`, `recent110` and the Commander deck
// files, and all fifteen share `sets::reveal_or_tapped_land`.

pub fn port_town() -> CardDefinition {
    land_type_reveal_land(
        "Port Town",
        "As this land enters, you may reveal a Plains or Island card from your hand. If you don't, this land enters tapped.",
        LandType::Plains,
        LandType::Island,
        Color::White,
        Color::Blue,
    )
}

pub fn fortified_village() -> CardDefinition {
    land_type_reveal_land(
        "Fortified Village",
        "As this land enters, you may reveal a Forest or Plains card from your hand. If you don't, this land enters tapped.",
        LandType::Forest,
        LandType::Plains,
        Color::Green,
        Color::White,
    )
}

pub fn ancient_amphitheater() -> CardDefinition {
    reveal_or_tapped_land(
        "Ancient Amphitheater",
        "As this land enters, you may reveal a Giant card from your hand. If you don't, this land enters tapped.",
        SelectionRequirement::HasCreatureType(crate::card::CreatureType::Giant),
        Color::Red,
        Color::White,
    )
}

pub fn aunties_hovel() -> CardDefinition {
    reveal_or_tapped_land(
        "Auntie's Hovel",
        "As this land enters, you may reveal a Goblin card from your hand. If you don't, this land enters tapped.",
        SelectionRequirement::HasCreatureType(crate::card::CreatureType::Goblin),
        Color::Black,
        Color::Red,
    )
}

pub fn gilt_leaf_palace() -> CardDefinition {
    reveal_or_tapped_land(
        "Gilt-Leaf Palace",
        "As this land enters, you may reveal an Elf card from your hand. If you don't, this land enters tapped.",
        SelectionRequirement::HasCreatureType(crate::card::CreatureType::Elf),
        Color::Black,
        Color::Green,
    )
}

/// Restless Anchorage — W/U. `{1}{W}{U}`: 2/3 flying Bird. Whenever it
/// attacks, create a Map token.
pub fn restless_anchorage() -> CardDefinition {
    use crate::card::{CreatureType, Keyword};
    restless_land(
        "Restless Anchorage",
        Color::White,
        Color::Blue,
        cost(&[generic(1), w(), u()]),
        2,
        3,
        vec![CreatureType::Bird],
        vec![Keyword::Flying],
        Effect::CreateToken {
            who: PlayerRef::You,
            count: Value::Const(1),
            definition: std::sync::Arc::new(crate::game::effects::map_token()),
        },
    )
}

/// Restless Prairie — G/W. `{2}{G}{W}`: 3/3 Llama. Whenever it attacks,
/// other creatures you control get +1/+1 until end of turn.
pub fn restless_prairie() -> CardDefinition {
    use crate::card::CreatureType;
    use crate::effect::Duration;
    restless_land(
        "Restless Prairie",
        Color::Green,
        Color::White,
        cost(&[generic(2), g(), w()]),
        3,
        3,
        vec![CreatureType::Llama],
        vec![],
        Effect::PumpPT {
            what: Selector::EachPermanent(
                SelectionRequirement::Creature
                    .and(SelectionRequirement::ControlledByYou)
                    .and(SelectionRequirement::OtherThanSource),
            ),
            power: Value::Const(1),
            toughness: Value::Const(1),
            duration: Duration::EndOfTurn,
        },
    )
}

/// Restless Vents — B/R. `{1}{B}{R}`: 2/3 menace Insect. Whenever it
/// attacks, you may discard a card; if you do, draw a card.
pub fn restless_vents() -> CardDefinition {
    use crate::card::{CreatureType, Keyword};
    restless_land(
        "Restless Vents",
        Color::Black,
        Color::Red,
        cost(&[generic(1), crate::mana::b(), crate::mana::r()]),
        2,
        3,
        vec![CreatureType::Insect],
        vec![Keyword::Menace],
        Effect::MayDo {
            description: "Discard a card. If you do, draw a card.".into(),
            body: Box::new(Effect::Seq(vec![
                Effect::Discard {
                    who: Selector::You,
                    amount: Value::Const(1),
                    random: false,
                },
                crate::effect::shortcut::if_discarded(Effect::Draw {
                    who: Selector::You,
                    amount: Value::Const(1),
                }),
            ])),
        },
    )
}

// ── Check-lands (M10/Innistrad duals) ────────────────────────────────────────

/// Check-land: "This land enters tapped unless you control a [type_a] or
/// [type_b]" — the CR 614.1c replacement, not an ETB trigger that taps the
/// land after it could already have made mana.
fn checkland_enters_tapped_unless(type_a: LandType, type_b: LandType) -> crate::effect::StaticAbility {
    crate::effect::StaticAbility {
        description: "This land enters tapped unless you control a land of either type.",
        effect: crate::effect::StaticEffect::EntersTappedUnless {
            applies_to: Selector::This,
            condition: Predicate::SelectorExists(Selector::EachPermanent(
                SelectionRequirement::HasLandType(type_a)
                    .or(SelectionRequirement::HasLandType(type_b))
                    .and(SelectionRequirement::ControlledByYou),
            )),
        },
    }
}

/// A check-land: `{T}: Add {a} or {b}`; enters tapped unless you control a
/// land of either corresponding basic type.
fn checkland(
    name: &'static str,
    type_a: LandType,
    type_b: LandType,
    a: Color,
    b: Color,
) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add(a), tap_add(b)],
        static_abilities: vec![checkland_enters_tapped_unless(type_a, type_b)],
        ..Default::default()
    }
}

pub fn glacial_fortress() -> CardDefinition {
    checkland(
        "Glacial Fortress",
        LandType::Plains,
        LandType::Island,
        Color::White,
        Color::Blue,
    )
}
pub fn drowned_catacomb() -> CardDefinition {
    checkland(
        "Drowned Catacomb",
        LandType::Island,
        LandType::Swamp,
        Color::Blue,
        Color::Black,
    )
}
pub fn dragonskull_summit() -> CardDefinition {
    checkland(
        "Dragonskull Summit",
        LandType::Swamp,
        LandType::Mountain,
        Color::Black,
        Color::Red,
    )
}
pub fn rootbound_crag() -> CardDefinition {
    checkland(
        "Rootbound Crag",
        LandType::Mountain,
        LandType::Forest,
        Color::Red,
        Color::Green,
    )
}
pub fn sunpetal_grove() -> CardDefinition {
    checkland(
        "Sunpetal Grove",
        LandType::Forest,
        LandType::Plains,
        Color::Green,
        Color::White,
    )
}
pub fn isolated_chapel() -> CardDefinition {
    checkland(
        "Isolated Chapel",
        LandType::Plains,
        LandType::Swamp,
        Color::White,
        Color::Black,
    )
}
pub fn sulfur_falls() -> CardDefinition {
    checkland(
        "Sulfur Falls",
        LandType::Island,
        LandType::Mountain,
        Color::Blue,
        Color::Red,
    )
}
pub fn woodland_cemetery() -> CardDefinition {
    checkland(
        "Woodland Cemetery",
        LandType::Swamp,
        LandType::Forest,
        Color::Black,
        Color::Green,
    )
}
pub fn clifftop_retreat() -> CardDefinition {
    checkland(
        "Clifftop Retreat",
        LandType::Mountain,
        LandType::Plains,
        Color::Red,
        Color::White,
    )
}
pub fn hinterland_harbor() -> CardDefinition {
    checkland(
        "Hinterland Harbor",
        LandType::Forest,
        LandType::Island,
        Color::Green,
        Color::Blue,
    )
}

// ── Worldwake / BFZ manlands (modern_decks-19) ───────────────────────────────

/// Raging Ravine — RG manland: 3/3 that grows a +1/+1 counter whenever it
/// attacks. Each activation grants its own instance of that ability.
pub fn raging_ravine() -> CardDefinition {
    use crate::card::{CounterType, EventKind, EventScope, EventSpec, TriggeredAbility};
    let mut d = manland(
        "Raging Ravine",
        Color::Red,
        Color::Green,
        cost(&[generic(2), crate::mana::r(), crate::mana::g()]),
        3,
        3,
        vec![],
    );
    let animate = &mut d.activated_abilities[2];
    let become_ = std::mem::replace(&mut animate.effect, Effect::Noop);
    animate.effect = Effect::Seq(vec![
        become_,
        Effect::GrantTriggeredAbility {
            what: Selector::This,
            trigger: Box::new(TriggeredAbility {
                event: EventSpec::new(EventKind::Attacks, EventScope::SelfSource),
                effect: Effect::AddCounter {
                    what: Selector::This,
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::ONE,
                },
            }),
            duration: crate::effect::Duration::EndOfTurn,
        },
    ]);
    d
}

/// Stirring Wildwood — GW manland: 3/4 reach.
pub fn stirring_wildwood() -> CardDefinition {
    use crate::card::Keyword;
    manland(
        "Stirring Wildwood",
        Color::Green,
        Color::White,
        cost(&[generic(1), crate::mana::g(), crate::mana::w()]),
        3,
        4,
        vec![Keyword::Reach],
    )
}

/// Shambling Vent — WB manland: 2/3 lifelink.
pub fn shambling_vent() -> CardDefinition {
    use crate::card::Keyword;
    manland(
        "Shambling Vent",
        Color::White,
        Color::Black,
        cost(&[generic(1), crate::mana::w(), crate::mana::b()]),
        2,
        3,
        vec![Keyword::Lifelink],
    )
}

/// Lavaclaw Reaches — BR manland: 2/2 with "{X}: This creature gets +X/+0
/// until end of turn" while animated.
pub fn lavaclaw_reaches() -> CardDefinition {
    let mut d = manland(
        "Lavaclaw Reaches",
        Color::Black,
        Color::Red,
        cost(&[generic(1), crate::mana::b(), crate::mana::r()]),
        2,
        2,
        vec![],
    );
    d.activated_abilities.push(ActivatedAbility {
        mana_cost: cost(&[crate::mana::ManaSymbol::X]),
        condition: Some(Predicate::SourceIsCreature),
        effect: Effect::PumpPT {
            what: Selector::This,
            power: Value::XFromCost,
            toughness: Value::ZERO,
            duration: crate::effect::Duration::EndOfTurn,
        },
        ..Default::default()
    });
    d
}

/// Lumbering Falls — GU manland: 3/3 hexproof.
pub fn lumbering_falls() -> CardDefinition {
    use crate::card::Keyword;
    manland(
        "Lumbering Falls",
        Color::Green,
        Color::Blue,
        cost(&[generic(2), crate::mana::g(), u()]),
        3,
        3,
        vec![Keyword::Hexproof],
    )
}

/// Wandering Fumarole — UR manland: 1/4 with "{0}: Switch this creature's
/// power and toughness until end of turn" while animated.
pub fn wandering_fumarole() -> CardDefinition {
    let mut d = manland(
        "Wandering Fumarole",
        Color::Blue,
        Color::Red,
        cost(&[generic(2), u(), crate::mana::r()]),
        1,
        4,
        vec![],
    );
    d.activated_abilities.push(ActivatedAbility {
        condition: Some(Predicate::SourceIsCreature),
        effect: Effect::SwitchPT {
            what: Selector::This,
            duration: crate::effect::Duration::EndOfTurn,
        },
        ..Default::default()
    });
    d
}

/// Slayers' Stronghold — Land. {T}: Add {C}; {R}{W}, {T}: target creature
/// gets +2/+0, vigilance, and haste until end of turn.
pub fn slayers_stronghold() -> CardDefinition {
    use crate::card::{ActivatedAbility, Keyword};
    use crate::effect::shortcut::target_filtered;
    CardDefinition {
        name: "Slayers' Stronghold",
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            crate::catalog::sets::tap_add_colorless(),
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[crate::mana::r(), crate::mana::w()]),
                effect: Effect::Seq(vec![
                    Effect::PumpPT {
                        what: target_filtered(SelectionRequirement::Creature),
                        power: Value::Const(2),
                        toughness: Value::Const(0),
                        duration: crate::effect::Duration::EndOfTurn,
                    },
                    Effect::GrantKeyword {
                        what: Selector::Target(0),
                        keyword: Keyword::Vigilance,
                        duration: crate::effect::Duration::EndOfTurn,
                    },
                    Effect::GrantKeyword {
                        what: Selector::Target(0),
                        keyword: Keyword::Haste,
                        duration: crate::effect::Duration::EndOfTurn,
                    },
                ]),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Grove of the Burnwillows — Land. {T}: Add {C}; {T}: Add {R} or {G} and
/// each opponent gains 1 life.
pub fn grove_of_the_burnwillows() -> CardDefinition {
    use crate::card::ActivatedAbility;
    use crate::effect::ManaPayload;
    let colored = |c: Color| ActivatedAbility {
        tap_cost: true,
        effect: Effect::Seq(vec![
            Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Colors(vec![c]),
            },
            Effect::GainLife {
                who: Selector::Player(PlayerRef::EachOpponent),
                amount: Value::ONE,
            },
        ]),
        ..Default::default()
    };
    CardDefinition {
        name: "Grove of the Burnwillows",
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            crate::catalog::sets::tap_add_colorless(),
            colored(Color::Red),
            colored(Color::Green),
        ],
        ..Default::default()
    }
}

/// Glimmervoid — Land. {T}: Add any color. Sacrificed at the end step if
/// you control no artifacts.
pub fn glimmervoid() -> CardDefinition {
    use crate::card::{
        ActivatedAbility, EventKind, EventScope, EventSpec, Predicate, TriggeredAbility,
    };
    use crate::effect::ManaPayload;
    use crate::game::types::TurnStep;
    CardDefinition {
        name: "Glimmervoid",
        card_types: vec![CardType::Land],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::AnyOneColor(Value::ONE),
            },
            ..Default::default()
        }],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::AnyPlayer)
                .with_filter(Predicate::Not(Box::new(Predicate::SelectorExists(
                    Selector::EachPermanent(
                        SelectionRequirement::Artifact.and(SelectionRequirement::ControlledByYou),
                    ),
                )))),
            effect: Effect::SacrificeSource,
        }],
        ..Default::default()
    }
}

// ── Amonkhet cycling duals (CR 702.29) ───────────────────────────────────────

/// Build an Amonkhet cycling dual: typed tapland with Cycling {2}.
fn cycling_dual(
    name: &'static str,
    type_a: LandType,
    type_b: LandType,
    color_a: Color,
    color_b: Color,
) -> CardDefinition {
    use super::super::dual_land_with;
    let mut d = dual_land_with(name, type_a, type_b, color_a, color_b, vec![]);
    d.static_abilities.push(enters_tapped());
    d.keywords
        .push(crate::card::Keyword::Cycling(cost(&[generic(2)])));
    d
}

pub fn irrigated_farmland() -> CardDefinition {
    cycling_dual(
        "Irrigated Farmland",
        LandType::Plains,
        LandType::Island,
        Color::White,
        Color::Blue,
    )
}
pub fn fetid_pools() -> CardDefinition {
    cycling_dual(
        "Fetid Pools",
        LandType::Island,
        LandType::Swamp,
        Color::Blue,
        Color::Black,
    )
}
pub fn canyon_slough() -> CardDefinition {
    cycling_dual(
        "Canyon Slough",
        LandType::Swamp,
        LandType::Mountain,
        Color::Black,
        Color::Red,
    )
}
pub fn sheltered_thicket() -> CardDefinition {
    cycling_dual(
        "Sheltered Thicket",
        LandType::Mountain,
        LandType::Forest,
        Color::Red,
        Color::Green,
    )
}
pub fn scattered_groves() -> CardDefinition {
    cycling_dual(
        "Scattered Groves",
        LandType::Forest,
        LandType::Plains,
        Color::Green,
        Color::White,
    )
}

// ── AFR creature lands ───────────────────────────────────────────────────────

/// Shared frame for the AFR mono creature-land cycle: taps for one color,
/// enters tapped with two or more other lands, animate ability + optional
/// printed attack trigger.
#[allow(clippy::too_many_arguments)]
fn afr_land(
    name: &'static str,
    color: Color,
    animate_cost: ManaCost,
    power: i32,
    toughness: i32,
    creature_types: Vec<crate::card::CreatureType>,
    keywords: Vec<crate::card::Keyword>,
    attack_effect: Option<Effect>,
) -> CardDefinition {
    use crate::effect::Duration;
    let animate = ActivatedAbility {
        mana_cost: animate_cost,
        effect: crate::effect::shortcut::colored_animation(Effect::BecomeCreature {
            what: Selector::This,
            power: Value::Const(power),
            toughness: Value::Const(toughness),
            creature_types,
            keywords,
            duration: Duration::EndOfTurn,
        }, &[color]),
        ..Default::default()
    };
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add(color), animate],
        static_abilities: vec![two_other_lands_enters_tapped()],
        triggered_abilities: attack_effect
            .map(crate::effect::shortcut::on_attack)
            .into_iter()
            .collect(),
        ..Default::default()
    }
}

/// Hall of Storm Giants — {5}{U}: 7/7 Giant with ward {3}.
pub fn hall_of_storm_giants() -> CardDefinition {
    use crate::card::{CreatureType, Keyword, WardCost};
    afr_land(
        "Hall of Storm Giants",
        Color::Blue,
        cost(&[generic(5), u()]),
        7,
        7,
        vec![CreatureType::Giant],
        vec![Keyword::Ward(WardCost::generic(3))],
        None,
    )
}

/// Cave of the Frost Dragon — {4}{W}: 3/4 Dragon with flying.
pub fn cave_of_the_frost_dragon() -> CardDefinition {
    use crate::card::{CreatureType, Keyword};
    afr_land(
        "Cave of the Frost Dragon",
        Color::White,
        cost(&[generic(4), crate::mana::w()]),
        3,
        4,
        vec![CreatureType::Dragon],
        vec![Keyword::Flying],
        None,
    )
}

/// Hive of the Eye Tyrant — {3}{B}: 3/3 menace; attacks → exile target card
/// from defending player's graveyard.
pub fn hive_of_the_eye_tyrant() -> CardDefinition {
    use crate::card::{CreatureType, Keyword, SelectionRequirement as R};
    use crate::effect::shortcut::target_filtered;
    let mut d = afr_land(
        "Hive of the Eye Tyrant",
        Color::Black,
        cost(&[generic(3), crate::mana::b()]),
        3,
        3,
        vec![CreatureType::Beholder],
        vec![Keyword::Menace],
        Some(Effect::Exile {
            what: target_filtered(R::InGraveyard.and(R::OwnedByDefendingPlayer)),
        }),
    );
    // The attack trigger is the animation's gift, once for each activation.
    let gift = d.triggered_abilities.remove(0);
    let animate = &mut d.activated_abilities[1];
    let become_ = std::mem::replace(&mut animate.effect, Effect::Noop);
    animate.effect = Effect::Seq(vec![
        become_,
        Effect::GrantTriggeredAbility {
            what: Selector::This,
            trigger: Box::new(gift),
            duration: crate::effect::Duration::EndOfTurn,
        },
    ]);
    d
}

/// Lair of the Hydra — {X}{G}: X/X Hydra.
pub fn lair_of_the_hydra() -> CardDefinition {
    use crate::card::CreatureType;
    use crate::effect::Duration;
    let animate = ActivatedAbility {
        mana_cost: cost(&[crate::mana::x(), crate::mana::g()]),
        // "X can't be 0."
        x_nonzero: true,
        effect: crate::effect::shortcut::colored_animation(Effect::BecomeCreature {
            what: Selector::This,
            power: Value::XFromCost,
            toughness: Value::XFromCost,
            creature_types: vec![CreatureType::Hydra],
            keywords: vec![],
            duration: Duration::EndOfTurn,
        }, &[crate::mana::Color::Green]),
        ..Default::default()
    };
    CardDefinition {
        name: "Lair of the Hydra",
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add(Color::Green), animate],
        static_abilities: vec![two_other_lands_enters_tapped()],
        ..Default::default()
    }
}

/// Fountainport — `{T}: Add {C}`. `{2}, {T}, Sacrifice a token: Draw a card.`
/// `{3}, {T}, Pay 1 life: Create a 1/1 blue Fish.` `{4}, {T}: Create a Treasure.`
pub fn fountainport() -> CardDefinition {
    let fish = crate::card::TokenDefinition {
        name: "Fish".into(),
        power: 1,
        toughness: 1,
        card_types: vec![CardType::Creature],
        colors: vec![Color::Blue],
        subtypes: Subtypes {
            creature_types: vec![crate::card::CreatureType::Fish],
            ..Default::default()
        },
        ..Default::default()
    };
    CardDefinition {
        name: "Fountainport",
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            super::super::tap_add_colorless(),
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[generic(2)]),
                sac_other_may_be_source: true,
                sac_other_filter: Some((SelectionRequirement::IsToken, 1)),
                effect: Effect::Draw {
                    who: Selector::You,
                    amount: Value::Const(1),
                },
                ..Default::default()
            },
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[generic(3)]),
                life_cost: 1,
                effect: Effect::CreateToken {
                    who: PlayerRef::You,
                    count: Value::Const(1),
                    definition: std::sync::Arc::new(fish),
                },
                ..Default::default()
            },
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[generic(4)]),
                effect: Effect::CreateToken {
                    who: PlayerRef::You,
                    count: Value::Const(1),
                    definition: std::sync::Arc::new(crabomination_base::tokens::treasure_token()),
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

// ── Duskmourn (DSK) "Gloomlake" painlands ────────────────────────────────────
//
// "This land enters tapped unless a player has 13 or less life." A CR 614.1c
// replacement (`EntersTappedUnless`), checked as the land enters.

/// A DSK painland: `{T}: Add {a} or {b}`; enters tapped unless a player has 13
/// or less life.
fn dsk_painland(name: &'static str, a: Color, b: Color) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add(a), tap_add(b)],
        static_abilities: vec![crate::card::StaticAbility {
            description: "This land enters tapped unless a player has 13 or less life.",
            effect: crate::effect::StaticEffect::EntersTappedUnless {
                applies_to: Selector::This,
                condition: Predicate::PlayerLifeAtMost { who: PlayerRef::EachPlayer, life: 13 },
            },
        }],
        ..Default::default()
    }
}

pub fn abandoned_campground() -> CardDefinition {
    dsk_painland("Abandoned Campground", Color::White, Color::Blue)
}
pub fn bleeding_woods() -> CardDefinition {
    dsk_painland("Bleeding Woods", Color::Red, Color::Green)
}
pub fn etched_cornfield() -> CardDefinition {
    dsk_painland("Etched Cornfield", Color::Green, Color::White)
}
pub fn lakeside_shack() -> CardDefinition {
    dsk_painland("Lakeside Shack", Color::Green, Color::Blue)
}
pub fn murky_sewer() -> CardDefinition {
    dsk_painland("Murky Sewer", Color::Blue, Color::Black)
}
pub fn neglected_manor() -> CardDefinition {
    dsk_painland("Neglected Manor", Color::White, Color::Black)
}
pub fn peculiar_lighthouse() -> CardDefinition {
    dsk_painland("Peculiar Lighthouse", Color::Blue, Color::Red)
}
pub fn raucous_carnival() -> CardDefinition {
    dsk_painland("Raucous Carnival", Color::Red, Color::White)
}
pub fn razortrap_gorge() -> CardDefinition {
    dsk_painland("Razortrap Gorge", Color::Black, Color::Red)
}
pub fn strangled_cemetery() -> CardDefinition {
    dsk_painland("Strangled Cemetery", Color::Black, Color::Green)
}

// ── MID/VOW slow lands (SOS reprints) ───────────────────────────────────────

/// Shared frame for the slow-land cycle: "This land enters tapped unless
/// you control two or more other lands. {T}: Add {A} or {B}." Counted
/// against the post-ETB battlefield (which already contains this land),
/// so the untapped threshold is "≥ 3 lands you control".
pub(crate) fn slow_land(name: &'static str, color_a: Color, color_b: Color) -> CardDefinition {
    use crate::effect::{Predicate, StaticAbility, StaticEffect};
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add(color_a), tap_add(color_b)],
        // ⚠ A REPLACEMENT, not a trigger (CR 614.1c). The cycle shipped as an
        // `EntersBattlefield` trigger, which puts the land on the battlefield
        // untapped with the trigger on the stack — its controller can hold
        // priority and tap it for mana it should never have made. Its
        // neighbour in this file family, `bfz::lands::battle_land`, had the
        // same clause and the right shape all along.
        //
        // `OtherThanSource` is the printed "two or more **other** lands", and
        // it says so without depending on whether the entrant is already in
        // `self.battlefield` when `apply_enters_tapped_replacement` counts.
        static_abilities: vec![StaticAbility {
            description: "This land enters tapped unless you control two or more other lands.",
            effect: StaticEffect::EntersTappedUnless {
                applies_to: Selector::This,
                condition: Predicate::SelectorCountAtLeast {
                    sel: Selector::EachPermanent(
                        SelectionRequirement::Land
                            .and(SelectionRequirement::ControlledByYou)
                            .and(SelectionRequirement::OtherThanSource),
                    ),
                    n: Value::Const(2),
                },
            },
        }],
        ..Default::default()
    }
}

pub fn deathcap_glade() -> CardDefinition {
    slow_land("Deathcap Glade", Color::Black, Color::Green)
}
pub fn dreamroot_cascade() -> CardDefinition {
    slow_land("Dreamroot Cascade", Color::Green, Color::Blue)
}
pub fn shattered_sanctum() -> CardDefinition {
    slow_land("Shattered Sanctum", Color::White, Color::Black)
}
pub fn stormcarved_coast() -> CardDefinition {
    slow_land("Stormcarved Coast", Color::Blue, Color::Red)
}
pub fn sundown_pass() -> CardDefinition {
    slow_land("Sundown Pass", Color::Red, Color::White)
}
pub fn deserted_beach() -> CardDefinition {
    slow_land("Deserted Beach", Color::White, Color::Blue)
}
pub fn overgrown_farmland() -> CardDefinition {
    slow_land("Overgrown Farmland", Color::Green, Color::White)
}
