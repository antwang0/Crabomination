//! The last cards the two-hundred-seventh run listed as missing, each with a
//! piece of its own: a river that parts the blockers, planeswalkers that are
//! only creatures, mana that is only white, a cost read off a host, a target
//! nobody chooses, combat remembered past the turn.
//! Tests in `tests/recent_b/cmdr_dec23_h.rs`.

use super::cmdr_kit::{
    act, aura, card, creature, destroy, enchanted, equipment, gain_by, grow, may, n, on, only_if, put, seq, shed,
    stat, subject, tgt, token, upkeep, when, yours,
};
use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType, EquipBonus, EventKind, EventScope, Keyword,
    LandType, SelectionRequirement as R,
};
use crate::effect::shortcut::{craft, etb, on_attack, on_dies, on_target_opponent, on_unblocked, on_you_attack};
use crate::effect::{Duration, Effect, PlayerRef, Predicate, Selector, StaticEffect, Value};
use crate::mana::{Color, b, cost, g, generic, hybrid, r, u, w};
use std::sync::Arc;

/// Celestial Dawn — {1}{W}{W}. Lands you control are Plains. / Nonland permanents you control are white. The same is
/// true for spells you control and nonland cards you own that aren't on the battlefield. / You may spend white mana as
/// though it were mana of any color. You may spend other mana only as though it were colorless mana.
pub fn celestial_dawn() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![
            stat(
                "Lands you control are Plains.",
                StaticEffect::LandTypeChanger {
                    applies_to: Selector::EachPermanent(yours(R::Land)),
                    land_type: LandType::Plains,
                    replace: true,
                },
            ),
            stat(
                "Nonland permanents you control are white.",
                StaticEffect::SetColorOfMatching {
                    applies_to: Selector::EachPermanent(yours(R::Nonland)),
                    color: Color::White,
                },
            ),
            stat(
                "Spells you control and nonland cards you own that aren't on the battlefield are white. You may spend \
                 white mana as though it were mana of any color. You may spend other mana only as though it were \
                 colorless mana.",
                StaticEffect::YourCardsAndManaAreColor { color: Color::White },
            ),
        ],
        ..card("Celestial Dawn", cost(&[generic(1), w(), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Paleontologist's Pick-Axe — {2}. Whenever equipped creature attacks, draw a card, then discard a card. / Equip {1} /
/// Craft with one or more creatures {5}. // Dinosaur Headdress — When this Equipment enters, attach it to target
/// creature you control. / As this Equipment becomes attached to a creature, choose an exiled creature card used to
/// craft this Equipment. / Equipped creature is a copy of the last chosen card. / Equip {2}
pub fn paleontologists_pick_axe() -> CardDefinition {
    let headdress = CardDefinition {
        triggered_abilities: vec![etb(Effect::Attach {
            what: Selector::This,
            to: tgt(yours(R::Creature)),
        })],
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        static_abilities: vec![stat(
            "As this Equipment becomes attached to a creature, choose an exiled creature card used to craft this \
             Equipment. Equipped creature is a copy of the last chosen card.",
            StaticEffect::AttachedIsCopyOfCraftCard,
        )],
        ..equipment("Dinosaur Headdress", cost(&[]), EquipBonus::default())
    };
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        activated_abilities: vec![craft(cost(&[generic(5)]), R::Creature, 0)],
        back_face: Some(Box::new(headdress)),
        ..equipment(
            "Paleontologist's Pick-Axe",
            cost(&[generic(2)]),
            EquipBonus {
                triggers_on_equipment: true,
                triggered_abilities: vec![on_attack(seq(vec![
                    Effect::Draw { who: Selector::You, amount: Value::ONE },
                    Effect::Discard { who: Selector::You, amount: Value::ONE, random: false },
                ]))],
                ..Default::default()
            },
        )
    }
}

/// Cherished Hatchling — {1}{G} 2/1. When this creature dies, you may cast Dinosaur spells this turn as though they had
/// flash, and whenever you cast a Dinosaur spell this turn, it gains "When this creature enters, you may have it fight
/// another target creature."
pub fn cherished_hatchling() -> CardDefinition {
    let dinosaur = || R::HasCreatureType(CreatureType::Dinosaur);
    let fight = etb(may(
        "Have it fight that creature?",
        Effect::Fight { attacker: Selector::This, defender: tgt(R::Creature.and(R::OtherThanSource)) },
    ));
    CardDefinition {
        triggered_abilities: vec![on_dies(seq(vec![
            Effect::GrantMatchingSpellsFlashThisTurn { filter: dinosaur() },
            Effect::OnEachSpellCastThisTurn {
                body: Box::new(when(
                    subject(dinosaur()),
                    Effect::GrantTriggeredAbility {
                        what: Selector::TriggerSource,
                        trigger: Box::new(fight),
                        duration: Duration::Permanent,
                    },
                )),
            },
        ]))],
        ..creature("Cherished Hatchling", cost(&[generic(1), g()]), vec![CreatureType::Dinosaur], 2, 1)
    }
}

/// Raging River — {R}{R}. Whenever one or more creatures you control attack, each defending player divides all creatures
/// without flying they control into a "left" pile and a "right" pile. Then, for each attacking creature you control,
/// choose "left" or "right." That creature can't be blocked this combat except by creatures with flying and creatures
/// in a pile with the chosen label.
pub fn raging_river() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_you_attack(Effect::RagingRiver)],
        ..card("Raging River", cost(&[r(), r()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Spark Rupture — {2}{W}. When this enchantment enters, draw a card. / Each planeswalker with one or more loyalty
/// counters on it loses all abilities and is a creature with power and toughness each equal to the number of loyalty
/// counters on it.
pub fn spark_rupture() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Draw { who: Selector::You, amount: Value::ONE })],
        static_abilities: vec![stat(
            "Each planeswalker with one or more loyalty counters on it loses all abilities and is a creature with \
             power and toughness each equal to the number of loyalty counters on it.",
            StaticEffect::LoyalPlaneswalkersAreCreatures,
        )],
        ..card("Spark Rupture", cost(&[generic(2), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Primitive Justice — {1}{R}. As an additional cost to cast this spell, you may pay {1}{R} and/or {1}{G} any number of
/// times. / Destroy target artifact. For each additional {1}{R} you paid, destroy another target artifact. For each
/// additional {1}{G} you paid, destroy another target artifact, and you gain 1 life. (One repeatable {1}{R/G}: a
/// payment made with green was a {1}{G}.)
pub fn primitive_justice() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Squad(cost(&[generic(1), hybrid(Color::Red, Color::Green)]))],
        ..card(
            "Primitive Justice",
            cost(&[generic(1), r()]),
            CardType::Sorcery,
            seq(vec![
                Effect::CapTargetsAt {
                    amount: Value::Sum(vec![n(1), Value::SquadCount]),
                    body: Box::new(Effect::ApplyToTargets {
                        max_targets: 20,
                        min_targets: 1,
                        filter: R::Artifact,
                        effect: Box::new(destroy(Selector::Target(0))),
                    }),
                },
                gain_by(Value::Min(
                    Arc::new(Value::SquadCount),
                    Arc::new(Value::SourceCastManaOfColor(Color::Green)),
                )),
            ]),
        )
    }
}

/// Merseine — {2}{U}{U}. Enchant creature / This Aura enters with three net counters on it. / Enchanted creature doesn't
/// untap during its controller's untap step if this Aura has a net counter on it. / Pay enchanted creature's mana cost:
/// Remove a net counter from this Aura. Only the controller of the enchanted creature may activate this ability.
pub fn merseine() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((CounterType::Net, n(3))),
        static_abilities: vec![stat(
            "Enchanted creature doesn't untap during its controller's untap step if this Aura has a net counter on it.",
            StaticEffect::WhileCountersAtLeast {
                kind: CounterType::Net,
                n: 1,
                inner: Box::new(StaticEffect::PreventUntap { applies_to: enchanted() }),
            },
        )],
        activated_abilities: vec![only_if(
            Predicate::SamePlayer(PlayerRef::You, PlayerRef::ControllerOf(Arc::new(enchanted()))),
            ActivatedAbility {
                any_player: true,
                host_mana_cost: true,
                ..act(cost(&[]), shed(Selector::This, CounterType::Net, 1))
            },
        )],
        ..aura("Merseine", cost(&[generic(2), u(), u()]), R::Creature, EquipBonus::default())
    }
}

/// Bat Colony — {2}{W}. When this enchantment enters, create a 1/1 black Bat creature token with flying for each mana
/// from a Cave spent to cast it. / Whenever a Cave you control enters, put a +1/+1 counter on target creature you
/// control.
pub fn bat_colony() -> CardDefinition {
    let mut bat = token("Bat", 1, 1, vec![Color::Black], vec![CreatureType::Bat]);
    bat.keywords = vec![Keyword::Flying];
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::CreateToken {
                who: PlayerRef::You,
                count: Value::CaveManaSpentToCastSource,
                definition: Arc::new(bat),
            }),
            super::cmdr_kit::filtered(
                on(
                    EventKind::EntersBattlefield,
                    EventScope::YourControl,
                    grow(tgt(yours(R::Creature)), 1),
                ),
                subject(R::HasLandType(LandType::Cave)),
            ),
        ],
        ..card("Bat Colony", cost(&[generic(2), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Soldevi Sentry — {1} 1/1. {1}: Choose target opponent. Regenerate this creature. When it regenerates this way, that
/// player may draw a card.
pub fn soldevi_sentry() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        activated_abilities: vec![act(
            cost(&[generic(1)]),
            on_target_opponent(Effect::RegenerateThenMayDraw { who: PlayerRef::Target(0) }),
        )],
        ..creature("Soldevi Sentry", cost(&[generic(1)]), vec![CreatureType::Soldier], 1, 1)
    }
}

/// Stromgald Spy — {3}{B} 2/4. Whenever this creature attacks and isn't blocked, you may have defending player play with
/// their hand revealed for as long as this creature remains on the battlefield. If you do, this creature assigns no
/// combat damage this turn.
pub fn stromgald_spy() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_unblocked(may(
            "Have defending player play with their hand revealed? This creature assigns no combat damage this turn.",
            seq(vec![
                Effect::RevealHandWhileSourceRemains { who: PlayerRef::DefendingPlayer },
                Effect::AssignsNoCombatDamageThisTurn { what: Selector::This },
            ]),
        ))],
        ..creature(
            "Stromgald Spy",
            cost(&[generic(3), b()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            2,
            4,
        )
    }
}

/// Cunning Giant — {5}{R} 4/4. If this creature is unblocked, you may have it assign its combat damage to a creature
/// defending player controls.
pub fn cunning_giant() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::AssignsUnblockedDamageToOneDefender],
        ..creature("Cunning Giant", cost(&[generic(5), r()]), vec![CreatureType::Giant], 4, 4)
    }
}

/// Wiitigo — {3}{G}{G}{G} 0/0. This creature enters with six +1/+1 counters on it. / At the beginning of your upkeep,
/// put a +1/+1 counter on this creature if it has blocked or been blocked since your last upkeep. Otherwise, remove a
/// +1/+1 counter from it.
pub fn wiitigo() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((CounterType::PlusOnePlusOne, n(6))),
        static_abilities: vec![stat("", StaticEffect::RemembersCombat)],
        triggered_abilities: vec![wax_or_wane(
            Selector::This,
            R::InCombatSinceYourLastUpkeep { attacked: false, blocked: true, was_blocked: true },
        )],
        ..creature("Wiitigo", cost(&[generic(3), g(), g(), g()]), vec![CreatureType::Yeti], 0, 0)
    }
}

/// Shape of the Wiitigo — {3}{G}{G}{G}. Enchant creature / When this Aura enters, put six +1/+1 counters on enchanted
/// creature. / At the beginning of your upkeep, put a +1/+1 counter on enchanted creature if it attacked or blocked
/// since your last upkeep. Otherwise, remove a +1/+1 counter from it.
pub fn shape_of_the_wiitigo() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat("", StaticEffect::RemembersCombat)],
        triggered_abilities: vec![
            etb(put(enchanted(), CounterType::PlusOnePlusOne, 6)),
            wax_or_wane(
                enchanted(),
                R::InCombatSinceYourLastUpkeep { attacked: true, blocked: true, was_blocked: false },
            ),
        ],
        ..aura(
            "Shape of the Wiitigo",
            cost(&[generic(3), g(), g(), g()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

fn wax_or_wane(what: Selector, fought: R) -> crate::card::TriggeredAbility {
    upkeep(Effect::If {
        cond: Predicate::EntityMatches { what: what.clone(), filter: fought },
        then: Box::new(grow(what.clone(), 1)),
        else_: Box::new(shed(what, CounterType::PlusOnePlusOne, 1)),
    })
}
