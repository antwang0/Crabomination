//! Card-building helpers shared across every set module — the mana
//! abilities, land cycles and enters-tapped shapes. Compiled by the core part
//! and re-exported as `sets::*`, so `crate::sets::tap_add` and
//! `super::super::tap_add` resolve from any part.

//! One submodule per Magic set, named by the set's three-letter code.
//! Helpers shared across all set modules live here.

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, EventKind, EventScope, EventSpec, LandType,
    SelectionRequirement, Selector, Subtypes, TriggeredAbility, Value,
};
use crate::effect::{Effect, ManaPayload, PlayerRef, Predicate, StaticAbility, StaticEffect};
use crate::mana::{Color, cost, generic, hybrid};

pub fn tap_add(color: Color) -> ActivatedAbility {
    ActivatedAbility {
        energy_cost: 0,
        discard_cost: None,
        tap_cost: true,
        effect: Effect::AddMana {
            who: PlayerRef::You,
            pool: ManaPayload::Colors(vec![color]),
        },
        ..Default::default()
    }
}

/// Mana ability shorthand: `{T}: Add one mana of any color.` — rainbow
/// rocks (Mana Tower Crystal, Manalith). Player chooses the color at
/// activation time via the `ManaPayload::AnyOneColor(1)` payload.
pub fn tap_add_any_color() -> ActivatedAbility {
    ActivatedAbility {
        energy_cost: 0,
        discard_cost: None,
        tap_cost: true,
        effect: Effect::AddMana {
            who: PlayerRef::You,
            pool: ManaPayload::AnyOneColor(Value::Const(1)),
        },
        ..Default::default()
    }
}

/// CR 903.4 mana shorthand: `{T}: Add one mana of any color in your
/// commander's color identity.` — Command Tower, Arcane Signet, Commander's
/// Sphere, Path of Ancestry. Outside a Commander game the controller has no
/// commander and the ability behaves as plain "any color"; see
/// `ManaPayload::AnyColorInCommanderIdentity`.
pub fn tap_add_commander_identity() -> ActivatedAbility {
    ActivatedAbility {
        tap_cost: true,
        effect: Effect::AddMana {
            who: PlayerRef::You,
            pool: ManaPayload::AnyColorInCommanderIdentity,
        },
        ..Default::default()
    }
}

/// Mana ability shorthand: `{T}: Add {C}.` (one true colorless pip, not
/// generic). Used by colorless-only lands (Wastes, Petrified Hamlet) and
/// Eldrazi-aligned utility lands.
pub fn tap_add_colorless() -> ActivatedAbility {
    ActivatedAbility {
        energy_cost: 0,
        discard_cost: None,
        tap_cost: true,
        effect: Effect::AddMana {
            who: PlayerRef::You,
            pool: ManaPayload::Colorless(Value::Const(1)),
        },
        ..Default::default()
    }
}

pub fn no_abilities() -> Vec<ActivatedAbility> {
    vec![]
}

/// Painland (the allied/enemy "Wastes/Reef/Forge" cycle): `{T}: Add {C}` plus
/// two `{T}: Add {color}, this land deals 1 damage to you` abilities. No basic
/// land types; enters untapped. Adarkar Wastes, Underground River, etc.
pub fn painland(name: &'static str, color_a: Color, color_b: Color) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add_colorless(), pain_tap(color_a), pain_tap(color_b)],
        ..Default::default()
    }
}

/// `{T}: Add {color}. This land deals 1 damage to you.` — the painland pip.
pub fn pain_tap(color: Color) -> ActivatedAbility {
    ActivatedAbility {
        tap_cost: true,
        effect: Effect::Seq(vec![
            Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::Colors(vec![color]) },
            Effect::DealDamage { to: Selector::You, amount: Value::Const(1) },
        ]),
        ..Default::default()
    }
}

/// The Time Spiral two-color storage lands (Saltcrusted Steppe, Dreadship
/// Reef, …): `{T}: Add {C}.`, `{1}, {T}: Put a storage counter on this land.`,
/// `{1}, Remove X storage counters: Add X mana in any combination of {A}
/// and/or {B}.`
pub fn storage_land(name: &'static str, a: Color, b: Color) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            tap_add_colorless(),
            ActivatedAbility {
                mana_cost: cost(&[generic(1)]),
                tap_cost: true,
                effect: Effect::AddCounter {
                    what: Selector::This,
                    kind: crate::card::CounterType::Storage,
                    amount: Value::ONE,
                },
                ..Default::default()
            },
            ActivatedAbility {
                mana_cost: cost(&[generic(1)]),
                remove_counter_x: Some(crate::card::CounterType::Storage),
                effect: Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::OfColors(vec![a, b], Value::XFromCost),
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Hybrid filter land (the Shadowmoor allied / Eventide enemy cycle, ten
/// cards): `{T}: Add {C}.` plus `{A/B}, {T}: Add {A}{A}, {A}{B}, or {B}{B}.`
///
/// "Hybrid" in the name because [`pay_one_filter_land`] is the *other* cycle
/// that goes by "filter land" — two cycles, one nickname, and one of them had
/// already taken the bare name as a module-private helper.
///
/// **One** activated ability for the filter, not three. The printed card is a
/// single mana ability whose payout is chosen as it resolves, and
/// `ManaPayload::OfColors` is exactly that — two pips, each chosen from the
/// pair, whose three outcomes are the three printed options. Modelling it as
/// three abilities (one per payout) gives the same *set* of outcomes but a
/// land with four activated abilities instead of two, and forces the choice at
/// activation time rather than at resolution. No basic land types; enters
/// untapped.
pub fn hybrid_filter_land(name: &'static str, a: Color, b: Color) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            tap_add_colorless(),
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[hybrid(a, b)]),
                effect: Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::OfColors(vec![a, b], Value::Const(2)),
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Reveal-or-tapped land: "As this land enters, you may reveal a [X] card
/// from your hand. If you don't, this land enters tapped." plus
/// `{T}: Add {A} or {B}.`
///
/// Fifteen cards over three cycles that differ only in what `reveal` looks
/// for — the Shadows over Innistrad five and the Strixhaven "Snarl" five name
/// two **land types**, the Lorwyn five name a **creature type**. None of them
/// carries the land type it asks about as a subtype: the card is a plain
/// "Land", and the type is the reveal's filter, not its own.
///
/// ⚠ **A replacement, not a trigger.** "As this land enters …" is CR 614.12:
/// the effect modifies *how* the permanent enters, so the land is never on
/// the battlefield untapped. Thirteen of the fifteen shipped as an
/// `EntersBattlefield` trigger that tapped the land afterwards — which lets
/// its controller hold priority with the trigger on the stack and tap the
/// land for mana it should never have produced. The condition is "a matching
/// card is in your hand", which is what the engine's `IfRevealFromHand` also
/// resolved to: it peeks and always accepts, since declining only buys the
/// printed downside.
pub fn reveal_or_tapped_land(
    name: &'static str,
    description: &'static str,
    reveal: SelectionRequirement,
    color_a: Color,
    color_b: Color,
) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add(color_a), tap_add(color_b)],
        static_abilities: vec![crate::effect::StaticAbility {
            description,
            effect: crate::effect::StaticEffect::EntersTappedUnless {
                applies_to: Selector::This,
                condition: Predicate::SelectorExists(Selector::CardsInZone {
                    who: PlayerRef::You,
                    zone: crate::card::Zone::Hand,
                    filter: reveal,
                }),
            },
        }],
        ..Default::default()
    }
}

/// [`reveal_or_tapped_land`] over the two land types the SOI / Snarl ten ask
/// for ("reveal a Plains **or** Island card").
pub fn land_type_reveal_land(
    name: &'static str,
    description: &'static str,
    type_a: LandType,
    type_b: LandType,
    color_a: Color,
    color_b: Color,
) -> CardDefinition {
    reveal_or_tapped_land(
        name,
        description,
        SelectionRequirement::HasLandType(type_a).or(SelectionRequirement::HasLandType(type_b)),
        color_a,
        color_b,
    )
}

/// Pay-one filter land (the Odyssey allied / modern enemy cycle, ten cards):
/// a single `{1}, {T}: Add {A}{B}.` and nothing else. The other cycle that
/// goes by "filter land"; see [`hybrid_filter_land`] for the Shadowmoor one.
///
/// Two fixed pips, so `ManaPayload::Colors` — no choice is made, and nobody
/// is asked. The five allied ones shipped as a `Seq` of two
/// `OfColors(vec![one_color], 1)` adds, which routes a *choice* through
/// `chosen_mana_color` over a one-element palette: the same two pips, but a
/// decision where the card offers none.
pub fn pay_one_filter_land(name: &'static str, a: Color, b: Color) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(1)]),
            tap_cost: true,
            effect: Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Colors(vec![a, b]),
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Mana ability shorthand: `{T}, Pay N life: Add {color}.` — the horizon-land
/// / painland cost line. The life is paid up front during activation.
pub fn tap_pay_life_add(color: Color, life: u32) -> ActivatedAbility {
    ActivatedAbility {
        energy_cost: 0,
        discard_cost: None,
        tap_cost: true,
        life_cost: life,
        effect: Effect::AddMana {
            who: PlayerRef::You,
            pool: ManaPayload::Colors(vec![color]),
        },
        ..Default::default()
    }
}

/// Horizon land (Future Sight / Modern Horizons cycle): two
/// `{T}, Pay 1 life: Add {color}` abilities plus
/// `{1}, {T}, Sacrifice this: Draw a card`. No basic land types.
pub fn horizon_land(name: &'static str, color_a: Color, color_b: Color) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![
            tap_pay_life_add(color_a, 1),
            tap_pay_life_add(color_b, 1),
            ActivatedAbility {
                energy_cost: 0,
                discard_cost: None,
                tap_cost: true,
                sac_cost: true,
                mana_cost: crate::mana::cost(&[crate::mana::generic(1)]),
                effect: Effect::Draw {
                    who: Selector::You,
                    amount: Value::Const(1),
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// Verge land (Foundations / Duskmourn): `{T}: Add {uncond}` unconditionally,
/// and `{T}: Add {cond}` only while you control a `type_a` or `type_b` land.
pub fn verge_land(
    name: &'static str,
    uncond: Color,
    cond: Color,
    type_a: LandType,
    type_b: LandType,
) -> CardDefinition {
    let gated = ActivatedAbility {
        energy_cost: 0,
        discard_cost: None,
        tap_cost: true,
        effect: Effect::AddMana {
            who: PlayerRef::You,
            pool: ManaPayload::Colors(vec![cond]),
        },
        condition: Some(Predicate::SelectorCountAtLeast {
            sel: Selector::EachPermanent(
                SelectionRequirement::HasLandType(type_a)
                    .or(SelectionRequirement::HasLandType(type_b))
                    .and(SelectionRequirement::ControlledByYou),
            ),
            n: Value::Const(1),
        }),
        ..Default::default()
    };
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add(uncond), gated],
        ..Default::default()
    }
}

// ── Land helpers shared across set modules ───────────────────────────────────

/// Triggered ability: when this permanent enters the battlefield, tap it.
/// CR 614.1c — "This land enters tapped" as the **replacement** it is.
///
/// Not an ETB trigger tapping the permanent (`Tap { what: This }`): an
/// `EntersBattlefield` trigger puts the land on the battlefield untapped,
/// puts the trigger on the stack and hands its controller priority: it can
/// tap the land for mana it should never have made, and its opponents see an
/// untapped land while deciding whether to respond.
/// `GameState::apply_enters_tapped_replacement` runs this inside the
/// battlefield hop instead, so the land is never on the battlefield untapped.
///
/// `scripts/audit_enters_tapped.py` is the census over the cards still on the
/// trigger (ENGINE_BACKLOG's forty-ninth find).
/// CR 702.131b — Ascend on a permanent (a static ability, checked on every
/// permanent entry by the engine).
pub fn ascend() -> StaticAbility {
    StaticAbility {
        description: "Ascend (If you control ten or more permanents, you get the city's blessing for the rest of the game.)",
        effect: StaticEffect::Ascend,
    }
}

pub fn enters_tapped() -> StaticAbility {
    StaticAbility {
        description: "This land enters tapped.",
        effect: StaticEffect::EntersTapped { applies_to: Selector::This },
    }
}

/// "This land enters tapped unless you control a [land type]" (the Eldraine
/// castles) — the CR 614.12 replacement, like [`enters_tapped`], not an ETB
/// trigger that taps the land after it could already have made mana.
pub fn enters_tapped_unless_you_control(land: crate::card::LandType) -> StaticAbility {
    StaticAbility {
        description: "This land enters tapped unless you control the named land type.",
        effect: StaticEffect::EntersTappedUnless {
            applies_to: Selector::This,
            condition: Predicate::SelectorExists(Selector::EachPermanent(
                SelectionRequirement::HasLandType(land).and(SelectionRequirement::ControlledByYou),
            )),
        },
    }
}

/// Triggered ability: when this permanent enters, tap it AND surveil 1.
/// A tapland with no basic land types: the CR 614.1c "enters tapped"
/// replacement plus one ETB trigger for whatever the card does on arrival
/// (the Theros scrylands' scry 1, the Khans gainlands' 1 life).
///
/// ⚠ The printed card reads "This land enters tapped. When this land enters,
/// scry 1", which is **two** abilities: a replacement and a trigger. It used
/// to ship as one trigger whose body was `Seq[Tap(This), Scry(1)]`, which put
/// the land on the battlefield untapped and tapped it on resolution — see
/// [`enters_tapped`] and ENGINE_BACKLOG's forty-ninth find.
pub fn tapland_untyped(
    name: &'static str,
    color_a: Color,
    color_b: Color,
    on_enter: TriggeredAbility,
) -> CardDefinition {
    let mut d = dual_land_untyped(name, color_a, color_b, vec![on_enter]);
    d.static_abilities.push(enters_tapped());
    d
}

/// [`tapland_untyped`] for a **typed** dual (the surveil lands print their two
/// basic land types).
pub fn tapland_typed(
    name: &'static str,
    type_a: LandType,
    type_b: LandType,
    color_a: Color,
    color_b: Color,
    on_enter: TriggeredAbility,
) -> CardDefinition {
    let mut d = dual_land_with(name, type_a, type_b, color_a, color_b, vec![on_enter]);
    d.static_abilities.push(enters_tapped());
    d
}

pub fn etb_surveil_one() -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource),
        effect: Effect::Surveil {
            who: PlayerRef::You,
            amount: Value::Const(1),
        },
    }
}

/// Triggered ability: when this permanent enters, tap it AND scry 1
/// (the Theros "scry tapland" cycle — Temple of Abandon et al.).
pub fn etb_scry_one() -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource),
        effect: Effect::Scry {
            who: PlayerRef::You,
            amount: Value::Const(1),
        },
    }
}

/// Triggered ability: when this permanent enters, tap it AND gain 1 life
/// (the Khans "life-gain tapland" cycle — Tranquil Cove et al.).
pub fn etb_gain_one() -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource),
        effect: Effect::GainLife {
            who: Selector::You,
            amount: Value::Const(1),
        },
    }
}

/// Fastland ETB trigger: "ETB tapped unless you control two or fewer other
/// lands." Counted against the post-ETB battlefield (which already contains
/// this land), so the threshold is "≥ 4 lands you control".
/// Fastland, as the CR 614.1c **replacement** it is: "This land enters tapped
/// unless you control two or fewer other lands."
///
/// The condition is the printed one, counting **other** lands, so it does not
/// depend on whether `apply_enters_tapped_replacement` has already put the
/// entrant on the battlefield when it counts. See [`enters_tapped`] and
/// ENGINE_BACKLOG's forty-ninth find for why the trigger form below is wrong.
/// "If you control two or more other lands, this land enters tapped" (the AFR
/// creature lands — Den of the Bugbear, Lair of the Hydra).
pub fn two_other_lands_enters_tapped() -> StaticAbility {
    StaticAbility {
        description: "If you control two or more other lands, this land enters tapped.",
        effect: StaticEffect::EntersTappedUnless {
            applies_to: Selector::This,
            condition: Predicate::Not(Box::new(Predicate::SelectorCountAtLeast {
                sel: Selector::EachPermanent(
                    SelectionRequirement::Land
                        .and(SelectionRequirement::ControlledByYou)
                        .and(SelectionRequirement::OtherThanSource),
                ),
                n: Value::Const(2),
            })),
        },
    }
}

pub fn fastland_enters_tapped() -> StaticAbility {
    StaticAbility {
        description: "This land enters tapped unless you control two or fewer other lands.",
        effect: StaticEffect::EntersTappedUnless {
            applies_to: Selector::This,
            condition: Predicate::Not(Box::new(Predicate::SelectorCountAtLeast {
                sel: Selector::EachPermanent(
                    SelectionRequirement::Land
                        .and(SelectionRequirement::ControlledByYou)
                        .and(SelectionRequirement::OtherThanSource),
                ),
                n: Value::Const(3),
            })),
        },
    }
}

/// "As this land enters, you may pay N life. If you don't, it enters tapped."
/// — CR 614.12, a **replacement**, so it goes in `as_enters_effect` and not
/// in `triggered_abilities`.
///
/// As a trigger the land sat on the battlefield **untapped** with the choice
/// still on the stack, and its controller could hold priority and tap it for
/// mana it should never have made. `Effect::AsEntersPayLifeOrTapped` carries
/// the whole clause -- the CR 119.4 affordability gate, the two-mode ask, and
/// the `SourceEntersTapped` decline branch that sets the flag rather than
/// tapping, because a permanent that *enters* tapped never *becomes* tapped.
pub fn pay_life_or_enters_tapped(life: i32) -> Effect {
    // CR 119.4 gates the offer: a seat that cannot pay the life is not asked,
    // and the land simply enters tapped.
    Effect::If {
        cond: Predicate::PlayerLifeAtLeast { who: PlayerRef::You, life },
        then: Box::new(Effect::AsEntersChooseMode(vec![
            // Mode 0: pay the life (CR 119.4 — paying life is losing it).
            Effect::LoseLife { who: Selector::You, amount: Value::Const(life) },
            // Mode 1: enter tapped.
            Effect::SourceEntersTapped,
        ])),
        else_: Box::new(Effect::SourceEntersTapped),
    }
}

/// The ten shocklands' spelling of [`pay_life_or_enters_tapped`].
pub fn shockland_pay_two_or_tap() -> Effect {
    pay_life_or_enters_tapped(2)
}

/// A shockland: [`dual_land_with`] carrying no trigger and the CR 614.12
/// pay-2-life-or-enter-tapped **replacement**.
pub fn shockland(
    name: &'static str,
    type_a: LandType,
    type_b: LandType,
    color_a: Color,
    color_b: Color,
) -> CardDefinition {
    CardDefinition {
        as_enters_effect: Some(shockland_pay_two_or_tap()),
        ..dual_land_with(name, type_a, type_b, color_a, color_b, vec![])
    }
}

/// Skeleton for a non-basic land with two color-producing mana abilities and
/// optionally an ETB-tapped trigger and the corresponding `LandType`s.
pub fn dual_land_with(
    name: &'static str,
    type_a: LandType,
    type_b: LandType,
    color_a: Color,
    color_b: Color,
    triggers: Vec<TriggeredAbility>,
) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        subtypes: Subtypes {
            land_types: vec![type_a, type_b],
            ..Default::default()
        },
        activated_abilities: vec![tap_add(color_a), tap_add(color_b)],
        triggered_abilities: triggers,
        ..Default::default()
    }
}

/// A two-color land that taps for both colors and prints **no** basic land
/// types — the fastland / gainland / scryland shape. Same body as
/// [`dual_land_with`] without the subtypes.
///
/// ⚠ These twenty-five lands carried `land_types` until 2026-09-01, which
/// made a Temple of Epiphany fetchable by "search for an Island card", live
/// to islandwalk and counted for domain. Only a land whose printed type line
/// has the basic types (shocklands, true duals, surveil lands) uses
/// [`dual_land_with`].
pub fn dual_land_untyped(
    name: &'static str,
    color_a: Color,
    color_b: Color,
    triggers: Vec<TriggeredAbility>,
) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add(color_a), tap_add(color_b)],
        triggered_abilities: triggers,
        ..Default::default()
    }
}

/// Enters-tapped tri-land that taps for any of three colors (the Khans
/// "wedge" cycle — Sandsteppe Citadel et al.). Untyped (matching the print).
pub fn tri_land(name: &'static str, a: Color, b: Color, c: Color) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Land],
        activated_abilities: vec![tap_add(a), tap_add(b), tap_add(c)],
        static_abilities: vec![enters_tapped()],
        ..Default::default()
    }
}

/// CR 100.2a / 903.5b — "A deck can have any number of cards named ~"
/// (`None`) or "up to N" (`Some(N)`).
pub fn deck_may_have_copies(n: Option<u32>) -> StaticAbility {
    StaticAbility {
        description: match n {
            None => "A deck can have any number of cards with this name.",
            Some(_) => "A deck can have up to the printed number of cards with this name.",
        },
        effect: StaticEffect::DeckMayHaveCopies(n),
    }
}

/// "Exile the top `n` cards of your library. Choose one of them. Until
/// `duration`, you may play that card." — the pick is made on resolution
/// (CR 608.2d) and the others stay exiled with no permission (Tectonic Giant,
/// Riverwheel Sweep, Mishra's Research Desk, Jaya, Fiery Negotiator).
pub fn impulse_choose_one(n: i32, duration: crate::card::MayPlayDuration) -> Effect {
    Effect::Seq(vec![
        Effect::Move {
            what: Selector::TopOfLibrary { who: PlayerRef::You, count: Value::Const(n) },
            to: crate::effect::ZoneDest::Exile,
        },
        Effect::ChooseOneAmong {
            what: Selector::ExiledThisResolution { filter: SelectionRequirement::Any },
            chooser: PlayerRef::You,
            chosen: Box::new(Effect::GrantMayPlay {
                what: Selector::SeparatedPile { chosen: true },
                duration,
                to_owner: false,
                exile_after: false,
                pay_own_cost: true,
                any_color: false,
            }),
            other: Box::new(Effect::Noop),
        },
    ])
}

/// "You may search your library and/or graveyard for a [filter] card, reveal
/// it, and put it into your hand. If you search your library this way,
/// shuffle" (the planeswalker-deck tutors: Elspeth's Devotee, Dovin's
/// Dismissal, Niambi). The searcher chooses the zones (`library_optional`).
pub fn search_library_and_or_graveyard(filter: SelectionRequirement) -> Effect {
    Effect::SearchZones {
        who: PlayerRef::You,
        zones: vec![crate::card::Zone::Library, crate::card::Zone::Graveyard],
        library_optional: true,
        filter,
        to: crate::effect::ZoneDest::Hand(PlayerRef::You),
    }
}

/// CR 614.1c — "if this was kicked, it enters with `n` +1/+1 counters" as the
/// `enters_with_counters` replacement (not an ETB trigger).
pub fn kicked_counters(n: i32) -> Option<(crate::card::CounterType, Value)> {
    Some((crate::card::CounterType::PlusOnePlusOne, kicked_value(Predicate::SpellWasKicked, n)))
}

/// `n` if `kicked` holds while the permanent enters, else 0 (a "kicked with
/// {A}" half of a Volver reads `Predicate::SpellWasKickedWith`).
pub fn kicked_value(kicked: Predicate, n: i32) -> Value {
    Value::Times(std::sync::Arc::new(Value::Const(n)), std::sync::Arc::new(Value::OneIf(Box::new(kicked))))
}

/// An enchantment token that cashes itself in for a scry-and-draw.
pub fn shard_token() -> crate::card::TokenDefinition {
    crate::card::TokenDefinition {
        name: "Shard".into(),
        card_types: vec![CardType::Enchantment],
        activated_abilities: vec![ActivatedAbility {
            mana_cost: cost(&[generic(2)]),
            sac_cost: true,
            effect: Effect::Seq(vec![
                Effect::Scry { who: PlayerRef::You, amount: Value::ONE },
                Effect::Draw { who: Selector::You, amount: Value::ONE },
            ]),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// "Target player shuffles up to `max` target cards from their graveyard into their library."
pub fn shuffle_back(max: u8) -> Effect {
    use crate::effect::{LibraryPosition, Selector, ZoneDest};
    Effect::Seq(vec![
        Effect::SlotGroups(vec![
            Effect::TargetPlayerThen { filter: SelectionRequirement::Player, then: Box::new(Effect::Noop) },
            Effect::ApplyToTargets {
                max_targets: max,
                min_targets: 0,
                filter: SelectionRequirement::InGraveyard.and(SelectionRequirement::SameGraveyardAsTargetSlot(0)),
                effect: Box::new(Effect::Move {
                    what: Selector::Target(0),
                    to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Shuffled },
                }),
            },
        ]),
        Effect::ShuffleLibrary { who: PlayerRef::Target(0) },
    ])
}

/// "… your team controls": yours and your teammates' (CR 102.3, 810.1).
pub fn your_teams() -> crate::card::SelectionRequirement {
    crate::card::SelectionRequirement::ControlledByOpponent.negate()
}

/// `steps` of the turn's first combat phase, or of the phases before it (CR 506.8d).
fn before_first_combat_reaches(steps: &[crate::game::types::TurnStep]) -> Predicate {
    Predicate::All(vec![Predicate::IsFirstCombatPhaseThisTurn, crate::effect::shortcut::cast_in_steps(steps)])
}

/// "… only before attackers are declared": before the turn's first declare attackers step begins (CR 506.8a).
pub fn before_attackers() -> Predicate {
    use crate::game::types::TurnStep::*;
    before_first_combat_reaches(&[Untap, Upkeep, Draw, PreCombatMain, BeginCombat])
}

/// "… only during your turn, before attackers are declared."
pub fn your_turn_before_attackers() -> Predicate {
    Predicate::All(vec![Predicate::IsTurnOf(PlayerRef::You), before_attackers()])
}

/// "… only before blockers are declared" (CR 506.8b).
pub fn before_blockers() -> Predicate {
    use crate::game::types::TurnStep::*;
    before_first_combat_reaches(&[Untap, Upkeep, Draw, PreCombatMain, BeginCombat, DeclareAttackers])
}

/// "… only before the combat damage step", a first-strike one included (CR 510.4).
pub fn before_combat_damage() -> Predicate {
    use crate::game::types::TurnStep::*;
    before_first_combat_reaches(&[Untap, Upkeep, Draw, PreCombatMain, BeginCombat, DeclareAttackers, DeclareBlockers])
}
