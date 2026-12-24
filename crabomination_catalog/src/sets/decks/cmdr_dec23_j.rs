//! The last of the Commander-legal cards: names nobody may play, mana off other players' lands,
//! an ability copied as it is aimed.
//! Tests in `tests/recent_b/cmdr_dec23_j.rs`.

use super::cmdr_kit::{
    act, arc, card, creature, etb_if, filtered, n, next_upkeep, not, on, on_self, only_if, seq, stat, subject, theirs,
    up_to, your_turn,
};
use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType, EventKind, EventScope, Keyword, LandType,
    SelectionRequirement as R, Supertype,
};
use crate::effect::shortcut::target_filtered;
use crate::effect::{
    DelayedTriggerKind, Duration, Effect, ManaPayload, PlayerRef, Predicate, Selector, StaticEffect, Value, VoteOption,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, b, cost, g, generic, r, u, w, x};

/// Mirror-Shield Hoplite — {R}{W} 2/2. Vigilance / Whenever a creature you control becomes the target of a backup
/// ability, copy that ability. You may choose new targets for the copy. This ability triggers only once each turn.
pub fn mirror_shield_hoplite() -> CardDefinition {
    let mut mirror = on(
        EventKind::BecameTarget,
        EventScope::YourCreatureTargeted,
        Effect::CopyBackupAbilityOn { what: Selector::TriggerSource },
    );
    mirror.event.by_backup_ability = true;
    mirror.event.once_per_turn = true;
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![mirror],
        ..creature(
            "Mirror-Shield Hoplite",
            cost(&[r(), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            2,
        )
    }
}

/// "Name Sticker" Goblin — {2}{R} 2/2. When this creature enters from anywhere other than a graveyard or exile, if
/// it's on the battlefield and you control 9 or fewer creatures named "Name Sticker" Goblin, roll a 20-sided die. /
/// 1-6 | Add {R}{R}{R}{R}. / 7-14 | Add {R}{R}{R}{R}{R}. / 15-20 | Add {R}{R}{R}{R}{R}{R}.
pub fn name_sticker_goblin() -> CardDefinition {
    const NAME: &str = "\"Name Sticker\" Goblin";
    let reds = |k| Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::OfColor(Color::Red, n(k)) };
    let few = Predicate::Not(Box::new(Predicate::SelectorCountAtLeast {
        sel: Selector::EachPermanent(R::Creature.and(R::ControlledByYou).and(R::HasName(NAME.into()))),
        n: n(10),
    }));
    let here = Predicate::EntityMatches { what: Selector::This, filter: R::Permanent };
    let roll = Effect::RollDie {
        sides: 20,
        count: Value::ONE,
        modifier: Value::ZERO,
        reroll_at_most: 0,
        ignore_lowest: 0,
        results: vec![(1, 6, reds(4)), (7, 14, reds(5)), (15, 20, reds(6))],
        on_doubles: None,
    };
    CardDefinition {
        triggered_abilities: vec![filtered(
            etb_if(Predicate::All(vec![here, few]), roll),
            not(subject(R::EnteredFromGraveyardThisTurn.or(R::EnteredFromExileThisTurn))),
        )],
        ..creature(NAME, cost(&[generic(2), r()]), vec![CreatureType::Goblin, CreatureType::Guest], 2, 2)
    }
}

/// Suffocation — {1}{U}. Cast this spell only if you were dealt damage this turn by a red instant or sorcery spell. /
/// Suffocation deals 4 damage to the controller of the last red instant or sorcery spell that dealt damage to you this
/// turn. / Draw a card at the beginning of the next turn's upkeep.
pub fn suffocation() -> CardDefinition {
    CardDefinition {
        cast_condition: Some(Predicate::DamagedByRedSpellThisTurn),
        ..card(
            "Suffocation",
            cost(&[generic(1), u()]),
            CardType::Instant,
            seq(vec![
                Effect::DealDamage { to: Selector::Player(PlayerRef::LastRedSpellDamagerOfYou), amount: n(4) },
                next_upkeep(Effect::Draw { who: Selector::You, amount: Value::ONE }),
            ]),
        )
    }
}

/// Fatal Lore — {2}{B}{B}. An opponent chooses one — / • You draw three cards. / • You destroy up to two target
/// creatures that player controls. They can't be regenerated. That player draws up to three cards. (The opponent picks
/// as this resolves; the creatures are targeted right after, on a trigger of its own.)
pub fn fatal_lore() -> CardDefinition {
    let you = || PlayerRef::ControllerOf(arc(Selector::This));
    let chosen = || PlayerRef::ChosenPlayerOfSource;
    let draws = Effect::EachPlayerDoes {
        who: PlayerRef::TriggerEventPlayer,
        body: Box::new(seq(
            (0..3)
                .map(|_| Effect::MayDo {
                    description: "Draw a card?".into(),
                    body: Box::new(Effect::Draw { who: Selector::You, amount: Value::ONE }),
                })
                .collect(),
        )),
    };
    let kill = up_to(
        2,
        R::Creature.and(R::ControlledByTriggerPlayer),
        Effect::DestroyNoRegen { what: Selector::Target(0) },
    );
    let as_you = |body| Effect::AsPlayer { who: you(), body: Box::new(body) };
    card(
        "Fatal Lore",
        cost(&[generic(2), b(), b()]),
        CardType::Sorcery,
        Effect::ChooseOpponentLedBy {
            lead: PlayerRef::HostileOpponent,
            then: Box::new(Effect::PlayerChoosesOne {
                who: chosen(),
                options: vec![
                    VoteOption::new("They draw three cards", as_you(Effect::Draw { who: Selector::You, amount: n(3) })),
                    VoteOption::new(
                        "They destroy up to two of my creatures; I draw up to three cards",
                        as_you(Effect::ReflexiveTrigger { body: Box::new(seq(vec![kill, draws])) }),
                    ),
                ],
            }),
        },
    )
}

/// Null Chamber — {3}{W}. World. As this enchantment enters, you and an opponent each choose a card name other than a
/// basic land card name. / Spells with the chosen names can't be cast and lands with the chosen names can't be played.
pub fn null_chamber() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::World],
        as_enters_effect: Some(Effect::NameCardsWithAnOpponent),
        static_abilities: vec![stat(
            "Spells with the chosen names can't be cast and lands with the chosen names can't be played.",
            StaticEffect::ChosenNamesCantBePlayed,
        )],
        ..card("Null Chamber", cost(&[generic(3), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Cyclopean Tomb — {4}. {2}, {T}: Put a mire counter on target non-Swamp land. That land is a Swamp for as long as it
/// has a mire counter on it. Activate only during your upkeep. / When this artifact is put into a graveyard from the
/// battlefield, at the beginning of each of your upkeeps for the rest of the game, remove all mire counters from a land
/// that a mire counter was put onto with this artifact but that a mire counter has not been removed from with this
/// artifact.
pub fn cyclopean_tomb() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![only_if(
            Predicate::All(vec![your_turn(), Predicate::CurrentStepIs(TurnStep::Upkeep)]),
            ActivatedAbility {
                tap_cost: true,
                ..act(
                    cost(&[generic(2)]),
                    seq(vec![
                        Effect::AddCounter {
                            what: target_filtered(R::Land.and(R::Not(arc(R::HasLandType(LandType::Swamp))))),
                            kind: CounterType::Mire,
                            amount: Value::ONE,
                        },
                        Effect::BecomeBasicLand {
                            what: Selector::Target(0),
                            land_type: LandType::Swamp,
                            duration: Duration::WhileHasCounter(CounterType::Mire),
                        },
                    ]),
                )
            },
        )],
        triggered_abilities: vec![on_self(
            EventKind::PermanentDied,
            Effect::DelayUntil {
                kind: DelayedTriggerKind::YourNextUpkeep,
                body: Box::new(Effect::DrainMireCounters),
            },
        )],
        ..card("Cyclopean Tomb", cost(&[generic(4)]), CardType::Artifact, Effect::Noop)
    }
}

/// Benthic Explorers — {3}{U} 2/4. {T}, Untap a tapped land an opponent controls: Add one mana of any type that land
/// could produce.
pub fn benthic_explorers() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            untap_others_cost: Some((theirs(R::Land), 1)),
            ..act(
                cost(&[]),
                Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyTypeUntappedLandCouldProduce },
            )
        }],
        ..creature(
            "Benthic Explorers",
            cost(&[generic(3), u()]),
            vec![CreatureType::Merfolk, CreatureType::Scout],
            2,
            4,
        )
    }
}

/// Wish — {2}{R}. You may play a card you own from outside the game this turn. (Picked as this resolves; it waits in
/// exile, and stays there unplayed. A Commander deck has nothing outside the game: CR 903.11.)
pub fn wish() -> CardDefinition {
    card("Wish", cost(&[generic(2), r()]), CardType::Sorcery, Effect::PlayFromOutsideThisTurn)
}

/// Piracy — {U}{U}. Until end of turn, you may tap lands you don't control for mana. Spend this mana only to cast
/// spells.
pub fn piracy() -> CardDefinition {
    card("Piracy", cost(&[u(), u()]), CardType::Sorcery, Effect::TapAnyLandsThisTurn)
}

/// Camouflage — {G}. Cast this spell only during your declare attackers step. / This turn, instead of declaring
/// blockers, each defending player chooses any number of creatures they control and divides them into a number of piles
/// equal to the number of attacking creatures for whom that player is the defending player. Creatures those players
/// control that can block additional creatures may likewise be put into additional piles. Assign each pile to a
/// different one of those attacking creatures at random. Each creature in a pile that can block the creature that pile
/// is assigned to does so. (Piles can be empty.)
pub fn camouflage() -> CardDefinition {
    CardDefinition {
        cast_condition: Some(Predicate::All(vec![your_turn(), Predicate::CurrentStepIs(TurnStep::DeclareAttackers)])),
        ..card("Camouflage", cost(&[g()]), CardType::Instant, Effect::BlocksInRandomPiles)
    }
}

/// Ice Cauldron — {4}. {X}, {T}: You may exile a nonland card from your hand. You may cast that card for as long as it
/// remains exiled. Put a charge counter on this artifact and note the type and amount of mana spent to pay this
/// activation cost. Activate only if there are no charge counters on this artifact. / {T}, Remove a charge counter from
/// this artifact: Add this artifact's last noted type and amount of mana. Spend this mana only to cast the last card
/// exiled with this artifact.
pub fn ice_cauldron() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            only_if(
                not(Predicate::SourceHasCountersAtLeast { counter: CounterType::Charge, n: 1 }),
                ActivatedAbility { tap_cost: true, ..act(cost(&[x()]), Effect::IceASpell) },
            ),
            ActivatedAbility {
                tap_cost: true,
                remove_counter_cost: Some((CounterType::Charge, 1)),
                ..act(cost(&[]), Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::NotedForLastExiled })
            },
        ],
        ..card("Ice Cauldron", cost(&[generic(4)]), CardType::Artifact, Effect::Noop)
    }
}

/// Illusionary Mask — {2}. {X}: You may choose a creature card in your hand whose mana cost could be paid by some
/// amount of, or all of, the mana you spent on {X}. If you do, you may cast that card face down as a 2/2 creature spell
/// without paying its mana cost. If the creature that spell becomes as it resolves has not been turned face up and
/// would assign or deal damage, be dealt damage, or become tapped, instead it's turned face up and assigns or deals
/// damage, is dealt damage, or becomes tapped. Activate only as a sorcery.
pub fn illusionary_mask() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            ..act(cost(&[x()]), Effect::CastMaskedCreature)
        }],
        ..card("Illusionary Mask", cost(&[generic(2)]), CardType::Artifact, Effect::Noop)
    }
}

/// Word of Command — {B}{B}. Look at target opponent's hand and choose a card from it. You control that player until
/// Word of Command finishes resolving. The player plays that card if able. While doing so, the player can activate mana
/// abilities only if they're from lands that player controls and only if mana they produce is spent to activate other
/// mana abilities of lands the player controls and/or to play that card. If the chosen card is cast as a spell, you
/// control the player while that spell is resolving.
pub fn word_of_command() -> CardDefinition {
    card(
        "Word of Command",
        cost(&[b(), b()]),
        CardType::Instant,
        Effect::WordOfCommand { what: target_filtered(R::OpponentPlayer) },
    )
}

/// Ghostly Flame — {B}{R}. Black and/or red permanents and spells are colorless sources of damage.
pub fn ghostly_flame() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Black and/or red permanents and spells are colorless sources of damage.",
            StaticEffect::BlackAndRedDamageIsColorless,
        )],
        ..card("Ghostly Flame", cost(&[b(), r()]), CardType::Enchantment, Effect::Noop)
    }
}
