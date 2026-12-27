//! Cards previewed for sets not out yet (their printed text as of 2026-12-25).
//! Not here: Temple of Khonshu (as of 2026-12-27 nothing official says what kind of thing a Dimension is; don't guess).
//! Tests in `tests/recent_b/previews.rs`.

use super::cmdr_kit::{card, creature, grow, kind, mint, n, stat, tgt, token, up_to, yours};
use crate::card::{
    CardDefinition, CardType, CreatureType, EventKind, EventScope, EventSpec, SelectionRequirement as R, SpellSubtype, SplitCard,
    SplitHalf, Subtypes, Supertype, TriggeredAbility,
};
use crate::effect::shortcut::{draw, may_once_each_turn, valiant, your_choice_of};
use crate::effect::{Effect, PlayerRef, Predicate, Selector, StaticEffect, Value, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u};

fn legend(name: &'static str, mana: ManaCost, types: Vec<CreatureType>, power: i32, toughness: i32) -> CardDefinition {
    CardDefinition { supertypes: vec![Supertype::Legendary], ..creature(name, mana, types, power, toughness) }
}

/// Krakens, Leviathans, Octopuses, Serpents, and Whales.
fn sea_monster() -> R {
    [CreatureType::Leviathan, CreatureType::Octopus, CreatureType::Serpent, CreatureType::Whale]
        .into_iter()
        .fold(kind(CreatureType::Kraken), |any, t| any.or(kind(t)))
}

/// Beta Ray Bill — {2}{G/W} 2/3. Valiant: a +1/+1 counter on him and up to one target God of yours.
pub fn beta_ray_bill() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![valiant(Effect::Seq(vec![
            grow(Selector::This, 1),
            up_to(1, yours(kind(CreatureType::God)), grow(Selector::Target(0), 1)),
        ]))],
        ..legend(
            "Beta Ray Bill",
            cost(&[generic(2), hybrid(Color::Green, Color::White)]),
            vec![CreatureType::Alien, CreatureType::Warrior, CreatureType::Hero],
            2,
            3,
        )
    }
}

/// Hela, Mistress of Darkness — {4}{B}{B} 6/6. Life lost on your turn may become that many tapped Zombies, once a turn.
/// Dark Tutor, her Vengeance: {1}{B}{B} from the graveyard, a card to hand or graveyard and 3 life.
pub fn hela_mistress_of_darkness() -> CardDefinition {
    let zombies = Effect::CreateToken {
        who: PlayerRef::You,
        count: Value::TriggerEventAmount,
        definition: std::sync::Arc::new(crate::card::TokenDefinition {
            tapped: true,
            ..token("Zombie", 2, 2, vec![Color::Black], vec![CreatureType::Zombie])
        }),
    };
    let tutor = Effect::Seq(vec![
        Effect::Search { who: PlayerRef::You, filter: R::Any, to: ZoneDest::Hand(PlayerRef::You) },
        your_choice_of([
            ("Hand", Effect::Noop),
            ("Graveyard", Effect::Move { what: Selector::LastMoved, to: ZoneDest::Graveyard }),
        ]),
        Effect::LoseLife { who: Selector::You, amount: n(3) },
    ]);
    CardDefinition {
        triggered_abilities: vec![may_once_each_turn(
            EventSpec::new(EventKind::LifeLost, EventScope::AnyPlayer).with_filter(Predicate::IsTurnOf(PlayerRef::You)),
            "Create that many tapped Zombies?",
            zombies,
        )],
        split: Some(Box::new(SplitCard {
            right: SplitHalf {
                cost: cost(&[generic(1), b(), b()]),
                card_types: vec![CardType::Sorcery],
                effect: tutor,
            },
            fuse: false,
            aftermath: true,
        })),
        ..legend(
            "Hela, Mistress of Darkness",
            cost(&[generic(4), b(), b()]),
            vec![CreatureType::God, CreatureType::Sorcerer, CreatureType::Villain],
            6,
            6,
        )
    }
}

/// Rise from the Nether — {6}{R} Arcane: a 3/1 Mindless-One for each noncreature, nonland card in your graveyard.
pub fn rise_from_the_nether() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { spell_subtypes: vec![SpellSubtype::Arcane], ..Default::default() },
        ..card(
            "Rise from the Nether",
            cost(&[generic(6), r()]),
            CardType::Sorcery,
            mint(
                Value::CardsInGraveyardMatching { who: PlayerRef::You, filter: R::Noncreature.and(R::Nonland) },
                token("Mindless-One", 3, 1, vec![Color::Black], vec![CreatureType::MindlessOne]),
            ),
        )
    }
}

/// The Noble Serpent — {5}{B}{G}{U} 7/9. Mills four on your first upkeep from the command zone; each of your end steps
/// returns a sea monster.
pub fn the_noble_serpent() -> CardDefinition {
    let first = Predicate::All(vec![
        Predicate::ValueAtMost(Value::TurnsBegunBy(PlayerRef::You), Value::ONE),
        Predicate::IsFirstUpkeepThisTurn,
    ]);
    CardDefinition {
        triggered_abilities: vec![
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::Upkeep), EventScope::YourControl)
                    .with_filter(first)
                    .in_command_zone(),
                effect: Effect::Mill { who: Selector::You, amount: n(4) },
            },
            TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::YourControl),
                effect: Effect::Move {
                    what: tgt(R::Creature.and(sea_monster()).from_your_graveyard()),
                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                },
            },
        ],
        ..legend(
            "The Noble Serpent",
            cost(&[generic(5), b(), g(), u()]),
            vec![CreatureType::Serpent, CreatureType::Noble],
            7,
            9,
        )
    }
}

/// Xeketh, Revenist Faithful — {1}{B}{G}{U} 3/3. Your sea monsters have emerge; a creature that emerged loots two for one.
pub fn xeketh_revenist_faithful() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Each sea monster spell you cast has emerge. The emerge cost is equal to its mana cost.",
            StaticEffect::GrantEmergeToSpells { filter: sea_monster() },
        )],
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl).with_filter(Predicate::All(vec![
                Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Creature },
                Predicate::TriggerSourceEmerged,
            ])),
            effect: Effect::Seq(vec![draw(2), Effect::Discard { who: Selector::You, amount: Value::ONE, random: false }]),
        }],
        ..legend(
            "Xeketh, Revenist Faithful",
            cost(&[generic(1), b(), g(), u()]),
            vec![CreatureType::Squid, CreatureType::Warlock],
            3,
            3,
        )
    }
}
