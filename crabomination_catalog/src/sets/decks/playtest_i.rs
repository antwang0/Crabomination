//! More "Unknown Event" and convention cards, one small rule each at most. Tests in `tests/recent_b/playtest_i.rs`.

use super::alchemy_kit::legend;
use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EnchantmentSubtype, EntersAsCopy, EquipBonus, Keyword,
    Predicate, SelectionRequirement as R, Subtypes, Supertype, TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{self, choose_one_then, chosen_one, etb, on_attack};
use crate::effect::{Effect, ManaPayload, EventKind, EventScope, EventSpec, LookPick, PlayerRef, Selector, StaticEffect, Value, ZoneRef};
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w};
use crabomination_base::tokens::food_token;

/// Ormacar, Relic Wraith — {1}{U}{B} 1/1 vigilance, menace, lifelink. A legendary noncreature artifact may lead beside it; +X/+X while
/// you control that one, X its mana value.
pub fn ormacar_relic_wraith() -> CardDefinition {
    let precious = R::HasSupertype(Supertype::Legendary).and(R::Artifact).and(R::Noncreature);
    let worn = each(yours(R::IsCommander.and(R::OwnedByYou).and(R::Artifact).and(R::OtherThanSource)));
    let x = || Value::ManaValueOf(arc(worn.clone()));
    CardDefinition {
        keywords: vec![Keyword::Vigilance, Keyword::Menace, Keyword::Lifelink, Keyword::AlsoCommander(arc(precious))],
        static_abilities: vec![stat(
            "As long as you control your Precious, Ormacar gets +X/+X, where X is the mana value of your Precious.",
            StaticEffect::PumpSelfByValue { amount: x(), per_power: 1, per_toughness: 1 },
        )],
        ..legend(creature("Ormacar, Relic Wraith", cost(&[generic(1), u(), b()]), vec![C::Elf, C::Wraith], 1, 1))
    }
}

/// Critter, Behind the Camera — {G}{U}{R} 2/2. Enters wearing Camera (equip {1}; the wearer's attacks surveil 1). An equipped creature
/// of yours connects: film a card out of that graveyard. {T}, sacrifice an Equipment: a filmed card, free.
pub fn critter_behind_the_camera() -> CardDefinition {
    let camera = TokenDefinition {
        name: "Camera".into(),
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Equipment], ..Default::default() },
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        equipped_bonus: Some(EquipBonus {
            triggers_on_equipment: true,
            triggered_abilities: vec![on_attack(Effect::Surveil { who: PlayerRef::You, amount: n(1) })],
            ..Default::default()
        }),
        ..Default::default()
    };
    let film = seq(vec![
        Effect::Exile { what: tgt(R::Any.and(R::InGraveyard).and(R::ControlledByTriggerPlayer)) },
        put(Selector::Target(0), CounterType::Recording, 1),
    ]);
    let filmed = Selector::EachMatching { zone: ZoneRef::Exile, filter: R::WithCounter(CounterType::Recording) };
    let screening = choose_one_then(filmed, PlayerRef::You, Effect::CastExiledFree { what: chosen_one() });
    CardDefinition {
        triggered_abilities: vec![
            etb(seq(vec![
                mint(n(1), camera),
                Effect::Attach { what: Selector::LastCreatedToken, to: Selector::This },
            ])),
            TriggeredAbility {
                event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::YourControl)
                    .dealt_by(R::Creature.and(R::IsEquipped)),
                effect: film,
            },
        ],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::HasArtifactSubtype(ArtifactSubtype::Equipment), 1)),
            ..tap_act(ManaCost::default(), screening)
        }],
        ..legend(creature("Critter, Behind the Camera", cost(&[g(), u(), r()]), vec![C::Critter], 2, 2))
    }
}

/// The Majestic Duo — {2}{G}{U} 2/2. Enters alone: a second one, not legendary, that draws a card when it connects and does nothing
/// else. This one connecting: you and that player may each put a permanent card from hand onto the battlefield.
pub fn the_majestic_duo() -> CardDefinition {
    let mut twin = token_of(creature("The Majestic Duo", cost(&[generic(2), g(), u()]), vec![C::Human, C::Wizard], 2, 2));
    twin.triggered_abilities = vec![on_self(EventKind::DealsCombatDamageToPlayer, draw(1))];
    let offer = || Effect::PutFromHandOntoBattlefield {
        who: PlayerRef::You,
        filter: R::PermanentCard,
        count: n(1),
        tapped: false,
        haste: false,
        sacrifice_eot: false,
        return_eot: false,
        then: None,
    };
    let alone = not(control(named("The Majestic Duo").and(R::OtherThanSource)));
    CardDefinition {
        triggered_abilities: vec![
            etb_if(alone, mint(n(1), twin)),
            on_self(
                EventKind::DealsCombatDamageToPlayer,
                seq(vec![offer(), Effect::AsPlayer { who: PlayerRef::Triggerer, body: Box::new(offer()) }]),
            ),
        ],
        ..legend(creature("The Majestic Duo", cost(&[generic(2), g(), u()]), vec![C::Human, C::Wizard], 2, 2))
    }
}

/// Catch-Up Mechanic — {4}{W} 4/4. Enters: two +1/+1 counters on another creature or Vehicle; an artifact card back from the graveyard; or
/// an artifact card among your top five. Any number of them if an opponent has 5 or more life than you.
pub fn catch_up_mechanic() -> CardDefinition {
    let tuned = R::Creature.or(R::HasArtifactSubtype(ArtifactSubtype::Vehicle)).and(R::OtherThanSource);
    let services = || {
        vec![
            grow(tgt(tuned.clone()), 2),
            to_hand(tgt(R::Artifact.from_your_graveyard())),
            Effect::LookPickToHand(Box::new(LookPick {
                count: n(5),
                pick_filter: Some(R::Artifact),
                optional: true,
                rest_bottom_random: true,
                ..Default::default()
            })),
        ]
    };
    let behind = || Predicate::ValueAtLeast(
        Value::Diff(arc(Value::LifeOf(PlayerRef::HighestLifeOpponent)), arc(Value::LifeOf(PlayerRef::You))),
        n(5),
    );
    CardDefinition {
        triggered_abilities: vec![
            filtered(etb(Effect::ChooseMode(services())), not(behind())),
            filtered(etb(Effect::ChooseN { picks: vec![0, 1, 2], modes: services(), up_to: Some(arc(n(3))) }), behind()),
        ],
        ..creature("Catch-Up Mechanic", cost(&[generic(4), w()]), vec![C::Human, C::Artificer], 4, 4)
    }
}

/// The Zassacre Zirl — {5}{B}{B} 4/4. Cast: destroy a commander of an opponent's, which is one no more if its owner has two. Another
/// commander dies: a card.
pub fn the_zassacre_zirl() -> CardDefinition {
    let strike = seq(vec![destroy(tgt(theirs(R::IsCommander))), Effect::StripCommander { what: Selector::Target(0) }]);
    CardDefinition {
        triggered_abilities: vec![
            etb_if(Predicate::EntityMatches { what: Selector::This, filter: R::EnteredByCast }, strike),
            filtered(on(EventKind::PermanentDied, EventScope::AnyPlayer, draw(1)), subject(R::IsCommander.and(R::OtherThanSource))),
        ],
        ..legend(creature("The Zassacre Zirl", cost(&[generic(5), b(), b()]), vec![C::Human, C::Assassin], 4, 4))
    }
}

/// Grek the Ogre — {3}{G}{G} 4/4, +1/+1 for each differently named token of yours. Attacks: a Donkey, a Cat, an Ogre Noble, a Swamp, a
/// Food or a Gold, at random among those you lack.
pub fn grek_the_ogre() -> CardDefinition {
    let kinds = || Value::DistinctNamesControlledMatching(R::IsToken);
    let mut swamp = token_of(crate::sets::lea::swamp());
    swamp.name = "Swamp".into();
    let swampland = vec![
        token("Donkey", 1, 1, vec![Color::Green], vec![C::Horse]),
        token("Cat", 2, 2, vec![Color::White], vec![C::Cat]),
        token("Ogre Noble", 3, 3, vec![Color::Green], vec![C::Ogre, C::Noble]),
        swamp,
        food_token(),
        super::unknown_event_a::gold_token(),
    ];
    CardDefinition {
        static_abilities: vec![stat(
            "Grek gets +1/+1 for each differently named token among permanents you control.",
            StaticEffect::PumpSelfByValue { amount: kinds(), per_power: 1, per_toughness: 1 },
        )],
        triggered_abilities: vec![on_attack(Effect::RandomMissingToken { options: swampland })],
        ..legend(creature("Grek the Ogre", cost(&[generic(3), g(), g()]), vec![C::Ogre], 4, 4))
    }
}

/// Gomif, Fast Racer — {U}{R} */2. Start your engines! Power equal to your speed, which goes past 4. Your end step, an opponent having
/// lost life: you may draw that many cards, then discard two.
pub fn gomif_fast_racer() -> CardDefinition {
    let lap = may(
        "Draw cards equal to your speed, then discard two?",
        seq(vec![draw_by(Value::PlayerSpeed(PlayerRef::You)), discards(Selector::You, 2, false)]),
    );
    let trailing = Predicate::ValueAtLeast(Value::OpponentsWhoLostLifeThisTurn, n(1));
    CardDefinition {
        keywords: vec![Keyword::StartYourEngines],
        static_abilities: vec![
            stat(
                "Gomif's power is equal to your speed.",
                StaticEffect::SelfBasePtFromValue { power: Value::PlayerSpeed(PlayerRef::You), toughness: n(2) },
            ),
            stat("Your speed can increase beyond 4.", StaticEffect::SpeedUncapped),
        ],
        triggered_abilities: vec![shortcut::intervening_if(end_step(when(trailing, lap)))],
        ..legend(creature("Gomif, Fast Racer", cost(&[u(), r()]), vec![C::Human, C::Pilot], 0, 2))
    }
}

/// Maeve, Wearer of Many Hats — {1}{G}{W} 1/1. Keeps every Role put on it; +1/+1 for each, and a card for each you attach.
pub fn maeve_wearer_of_many_hats() -> CardDefinition {
    let hats = || Value::AttachmentsOn {
        what: arc(Selector::This),
        filter: R::HasEnchantmentSubtype(EnchantmentSubtype::Role),
    };
    let donned = TriggeredAbility {
        event: EventSpec::new(EventKind::AuraAttachedToAny, EventScope::YourControl).with_filter(Predicate::All(vec![
            subject(R::HasEnchantmentSubtype(EnchantmentSubtype::Role)),
            subject(R::AttachedToThisSource),
        ])),
        effect: draw(1),
    };
    CardDefinition {
        static_abilities: vec![
            stat("Any number of Role enchantments can be attached to Maeve.", StaticEffect::KeepsEveryRole),
            stat("Maeve gets +1/+1 for each Role attached to it.", StaticEffect::PumpSelfByValue { amount: hats(), per_power: 1, per_toughness: 1 }),
        ],
        triggered_abilities: vec![donned],
        ..legend(creature("Maeve, Wearer of Many Hats", cost(&[generic(1), g(), w()]), vec![C::Human, C::Peasant], 1, 1))
    }
}

/// The Misty Stepper — {4}{U} 2/2. May enter as a copy of your creature, its own name and abilities kept; unblockable; your spells have
/// split second.
pub fn the_misty_stepper() -> CardDefinition {
    let hush = || stat("Spells you cast have split second.", StaticEffect::YourSpellsHaveSplitSecond);
    CardDefinition {
        keywords: vec![Keyword::Unblockable],
        static_abilities: vec![hush()],
        enters_as_copy: Some(EntersAsCopy {
            filter: yours(R::Creature),
            keep_name: true,
            extra_keywords: vec![Keyword::Unblockable],
            extra_static: vec![hush()],
            ..Default::default()
        }),
        ..legend(creature("The Misty Stepper", cost(&[generic(4), u()]), vec![C::Human, C::Wizard], 2, 2))
    }
}

/// The Lorwyn Lizard — {2}{G} 2/2. A creature spell of a Lorwyn type you don't control yet draws a card. {T}: one mana of any one color
/// per Lorwyn type among your non-changelings; all eight add {W}{W}{U}{U}{B}{B}{R}{R}{G}{G}.
pub fn the_lorwyn_lizard() -> CardDefinition {
    const TRIBES: [C; 8] = [C::Elemental, C::Elf, C::Faerie, C::Giant, C::Goblin, C::Kithkin, C::Merfolk, C::Treefolk];
    let new_face = TRIBES.map(|t| both(Predicate::CastSpellMatches(R::Creature.and(kind(t))), not(control(R::Creature.and(kind(t))))));
    let settled = |t: C| control(R::Creature.and(kind(t)).and(R::HasKeyword(Keyword::Changeling).negate()));
    let x = Value::Sum(
        TRIBES
            .map(|t| Value::IfPred { pred: Box::new(settled(t)), then: arc(Value::ONE), else_: arc(Value::ZERO) })
            .to_vec(),
    );
    let bounty = Color::ALL.into_iter().flat_map(|c| [c, c]).collect();
    CardDefinition {
        triggered_abilities: vec![filtered(you_cast(R::Any, draw(1)), Predicate::Any(new_face.to_vec()))],
        activated_abilities: vec![tap_act(
            ManaCost::default(),
            seq(vec![add(ManaPayload::AnyOneColor(x)), when(Predicate::All(TRIBES.map(settled).to_vec()), mana_of(bounty))]),
        )],
        ..legend(creature("The Lorwyn Lizard", cost(&[generic(2), g()]), vec![C::Kithkin, C::Lizard, C::Druid], 2, 2))
    }
}
