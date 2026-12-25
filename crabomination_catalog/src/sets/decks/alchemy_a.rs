//! Magic: The Gathering Arena's own cards: the plain ones, "the starting
//! player", and seek. Tests in `tests/recent_b/alchemy_a.rs`.

use super::alchemy_kit::*;
use super::cmdr_kit::{
    act, arc, aura, buried, card, control, control_n, creature, destroy, discards, dmg, each, equipment, etb_if,
    filtered, gain, gain_by, grant_eot, grow, how_many, kind, lose, may, mint, n, not, on, on_self, pump, sac_act, seq,
    stat, subject, tap_act, tgt, theirs, token, untap, up_to, upkeep, when, you_cast, yours,
};
use crate::card::{
    ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EntersAsCopy, EquipBonus, EventKind,
    EventScope, Keyword, LandType, Predicate, SelectionRequirement as R, Subtypes, Supertype, TriggeredAbility,
};
use crate::effect::shortcut::{etb, investigate, landfall, on_attack, on_dies, warp};
use crate::effect::{
    ActivatedAbility, DelayedTriggerKind, Duration, Effect, EventSpec, KeywordAct, ManaPayload, PlayerRef, Selector,
    StaticEffect, Value,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, SpendRestriction, b, cost, g, generic, r, u, w, x};
use crate::sets::{enters_tapped, tap_add};

fn second_main(cond: Predicate, effect: Effect) -> TriggeredAbility {
    crate::effect::shortcut::intervening_if(on(
        EventKind::StepBegins(TurnStep::PostCombatMain),
        EventScope::YourControl,
        when(cond, effect),
    ))
}

// ── Plain ───────────────────────────────────────────────────────────────────

/// Hallowed Priest — {1}{W} 1/1. Whenever you gain life, a +1/+1 counter on it.
pub fn hallowed_priest() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(EventKind::LifeGained, EventScope::YourControl, grow(Selector::This, 1))],
        ..creature("Hallowed Priest", cost(&[generic(1), w()]), vec![C::Human, C::Cleric], 1, 1)
    }
}

/// River's Favor — {U} Aura. +1/+1.
pub fn rivers_favor() -> CardDefinition {
    aura("River's Favor", cost(&[u()]), R::Creature, EquipBonus { power: 1, toughness: 1, ..Default::default() })
}

/// Angelic Reward — {3}{W}{W} Aura. +3/+3 and flying.
pub fn angelic_reward() -> CardDefinition {
    aura(
        "Angelic Reward",
        cost(&[generic(3), w(), w()]),
        R::Creature,
        EquipBonus { power: 3, toughness: 3, keywords: vec![Keyword::Flying], ..Default::default() },
    )
}

/// Zephyr Gull — {U} 1/1 flier.
pub fn zephyr_gull() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        ..creature("Zephyr Gull", cost(&[u()]), vec![C::Bird], 1, 1)
    }
}

/// Treetop Warden — {1}{G} 2/2.
pub fn treetop_warden() -> CardDefinition {
    creature("Treetop Warden", cost(&[generic(1), g()]), vec![C::Elf, C::Warrior], 2, 2)
}

/// Shrine Keeper — {W}{W} 2/2.
pub fn shrine_keeper() -> CardDefinition {
    creature("Shrine Keeper", cost(&[w(), w()]), vec![C::Human, C::Cleric], 2, 2)
}

/// Nimble Pilferer — {1}{B} 2/1 with flash.
pub fn nimble_pilferer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        ..creature("Nimble Pilferer", cost(&[generic(1), b()]), vec![C::Human, C::Rogue], 2, 1)
    }
}

/// Feral Roar — {1}{G} Sorcery. Target creature gets +4/+4.
pub fn feral_roar() -> CardDefinition {
    card("Feral Roar", cost(&[generic(1), g()]), CardType::Sorcery, pump(tgt(R::Creature), 4, 4))
}

/// Cruel Cut — {1}{B} Instant. Destroy target creature with power 2 or less.
pub fn cruel_cut() -> CardDefinition {
    card(
        "Cruel Cut",
        cost(&[generic(1), b()]),
        CardType::Instant,
        destroy(tgt(R::Creature.and(R::PowerAtMost(2)))),
    )
}

/// Tactical Advantage — {W} Instant. A blocking or blocked creature you control gets +2/+2.
pub fn tactical_advantage() -> CardDefinition {
    card(
        "Tactical Advantage",
        cost(&[w()]),
        CardType::Instant,
        pump(tgt(yours(R::Creature.and(R::IsBlocking.or(R::IsBlocked)))), 2, 2),
    )
}

/// Inspiring Commander — {4}{W}{W} 1/4. Another power-2-or-less creature of yours enters: gain 1 life, draw a card.
pub fn inspiring_commander() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(EventKind::EntersBattlefield, EventScope::AnotherOfYours, seq(vec![gain(1), draw_n(1)])),
            subject(R::Creature.and(R::PowerAtMost(2))),
        )],
        ..creature("Inspiring Commander", cost(&[generic(4), w(), w()]), vec![C::Human, C::Soldier], 1, 4)
    }
}

/// Baloth Packhunter — {3}{G} 3/3 trampler. Enters: two +1/+1 counters on each other Baloth Packhunter of yours.
pub fn baloth_packhunter() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![etb(grow(
            each(yours(R::Creature.and(R::HasName("Baloth Packhunter".into())).and(R::OtherThanSource))),
            2,
        ))],
        ..creature("Baloth Packhunter", cost(&[generic(3), g()]), vec![C::Beast], 3, 3)
    }
}

/// Tin Street Cadet — {R} 1/1. Becomes blocked: a 1/1 red Goblin.
pub fn tin_street_cadet() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_self(
            EventKind::BecomesBlocked,
            mint(n(1), token("Goblin", 1, 1, vec![Color::Red], vec![C::Goblin])),
        )],
        ..creature("Tin Street Cadet", cost(&[r()]), vec![C::Goblin], 1, 1)
    }
}

/// Confront the Assault — {4}{W} Instant. Only while a creature is attacking you: three 1/1 white Spirit fliers.
pub fn confront_the_assault() -> CardDefinition {
    CardDefinition {
        cast_condition: Some(Predicate::SelectorExists(each(R::Creature.and(R::IsAttackingYou)))),
        ..card(
            "Confront the Assault",
            cost(&[generic(4), w()]),
            CardType::Instant,
            mint(
                n(3),
                crate::card::TokenDefinition {
                    keywords: vec![Keyword::Flying],
                    ..token("Spirit", 1, 1, vec![Color::White], vec![C::Spirit])
                },
            ),
        )
    }
}

/// Yuan-Ti Scaleshield — {2}{G} Instant. Your permanents gain hexproof and indestructible; seek a creature card if an
/// opponent has cast a spell with mana value 3 or less this turn.
pub fn yuan_ti_scaleshield() -> CardDefinition {
    card(
        "Yuan-Ti Scaleshield",
        cost(&[generic(2), g()]),
        CardType::Instant,
        seq(vec![
            grant_eot(each(R::ControlledByYou), Keyword::Hexproof),
            grant_eot(each(R::ControlledByYou), Keyword::Indestructible),
            when(
                Predicate::CastMatchingSpellThisTurn {
                    who: PlayerRef::EachOpponent,
                    filter: R::ManaValueAtMost(3),
                },
                seek(R::Creature),
            ),
        ]),
    )
}

/// Compound Fracture — {B} Instant. -1/-1, and an additional -1/-1 for each Compound Fracture in your graveyard.
pub fn compound_fracture() -> CardDefinition {
    let size = || {
        Value::Diff(
            arc(n(-1)),
            arc(Value::CardsInGraveyardMatching {
                who: PlayerRef::You,
                filter: R::HasName("Compound Fracture".into()),
            }),
        )
    };
    card(
        "Compound Fracture",
        cost(&[b()]),
        CardType::Instant,
        Effect::PumpPT {
            what: tgt(R::Creature),
            power: size(),
            toughness: size(),
            duration: Duration::EndOfTurn,
        },
    )
}

/// Asymmetry Sage — {U} 0/2 flier. Magecraft: target creature you control has base power 3.
pub fn asymmetry_sage() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![crate::effect::shortcut::with_copies(crate::effect::shortcut::magecraft(Effect::SetBasePower {
            what: tgt(yours(R::Creature)),
            power: n(3),
            duration: Duration::EndOfTurn,
        }))],
        ..creature("Asymmetry Sage", cost(&[u()]), vec![C::Human, C::Wizard], 0, 2)
    }
}

/// Avoided Stairwurm — {B} 5/5 menace. -1/-1 for each creature card in your library.
pub fn avoided_stairwurm() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Menace],
        static_abilities: vec![stat(
            "This creature gets -1/-1 for each creature card in your library.",
            StaticEffect::PumpSelfByValue {
                amount: Value::CountOf(arc(in_library(R::Creature))),
                per_power: -1,
                per_toughness: -1,
            },
        )],
        ..creature("Avoided Stairwurm", cost(&[b()]), vec![C::Wurm], 5, 5)
    }
}

/// Magmatic Scorchwing — {3}{R}{R} 4/4 flier. Enters: 3 to any target if your library has no nonbasic land card.
pub fn magmatic_scorchwing() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb_if(
            not(Predicate::SelectorExists(in_library(R::IsNonbasicLand))),
            dmg(crate::effect::shortcut::target_any(), n(3)),
        )],
        ..creature("Magmatic Scorchwing", cost(&[generic(3), r(), r()]), vec![C::Dragon], 4, 4)
    }
}

/// Forceful Cultivator — {2}{G}{G} 2/3. {2} less with no land card in hand. Enters: a basic onto the battlefield tapped.
pub fn forceful_cultivator() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "This spell costs {2} less to cast if there are no land cards in your hand.",
            StaticEffect::SelfCostReducedIfPredicate {
                amount: 2,
                condition: not(Predicate::SelectorExists(in_hand(R::Land))),
            },
        )],
        triggered_abilities: vec![etb(Effect::Search {
            who: PlayerRef::You,
            filter: R::IsBasicLand,
            to: onto_battlefield(true),
        })],
        ..creature("Forceful Cultivator", cost(&[generic(2), g(), g()]), vec![C::Snake, C::Shaman], 2, 3)
    }
}

/// Saiba Syphoner — {2}{U}{U} 2/2 flash. {2} less with no instant or sorcery card in hand. Enters: one back from your
/// graveyard. Would die: into its owner's library instead.
pub fn saiba_syphoner() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        static_abilities: vec![stat(
            "This spell costs {2} less to cast if there are no instant or sorcery cards in your hand.",
            StaticEffect::SelfCostReducedIfPredicate {
                amount: 2,
                condition: not(Predicate::SelectorExists(in_hand(instant_or_sorcery()))),
            },
        ), stat(
            "If this creature would die, shuffle it into its owner's library instead.",
            StaticEffect::SelfDiesShuffledIntoLibrary,
        )],
        triggered_abilities: vec![
            etb(Effect::Move { what: tgt(instant_or_sorcery().and(R::InYourGraveyard)), to: to_your_hand() }),
        ],
        ..creature("Saiba Syphoner", cost(&[generic(2), u(), u()]), vec![C::Human, C::Ninja], 2, 2)
    }
}

/// Wish Good Luck — {R}{G} Sorcery. A Food, a tapped Treasure, and a 3/2 Vehicle with crew 1.
pub fn wish_good_luck() -> CardDefinition {
    let vehicle = crate::card::TokenDefinition {
        card_types: vec![CardType::Artifact],
        keywords: vec![Keyword::Crew(1)],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        ..token("Vehicle", 3, 2, vec![], vec![])
    };
    card(
        "Wish Good Luck",
        cost(&[r(), g()]),
        CardType::Sorcery,
        seq(vec![
            mint(n(1), crate::game::effects::food_token()),
            crate::effect::shortcut::mint_tapped_treasures(1),
            mint(n(1), vehicle),
        ]),
    )
}

/// Dedicated Dollmaker — {1}{W} 2/2. Enters: exile up to one other nonland nontoken permanent; its controller gets a
/// token copy that's a nonlegendary artifact too. {1}{W}, once: your tokens gain indestructible.
pub fn dedicated_dollmaker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(up_to(
            1,
            R::Nonland.and(R::Permanent).and(R::NotToken).and(R::OtherThanSource),
            seq(vec![
                Effect::Exile { what: Selector::Target(0) },
                Effect::CreateTokenCopyOf {
                    who: PlayerRef::ControllerOf(arc(Selector::Target(0))),
                    count: n(1),
                    source: Selector::Target(0),
                    extra_creature_types: vec![],
                    extra_card_types: vec![CardType::Artifact],
                    extra_keywords: vec![],
                    legendary: false,
                    no_mana_cost: false,
                    enters_with_counters: None,
                    remove_keywords: vec![],
                    override_pt: None,
                    override_colors: None,
                    enters_tapped: false,
                    non_legendary: true,
                },
            ]),
        ))],
        activated_abilities: vec![ActivatedAbility {
            activate_once: true,
            ..act(cost(&[generic(1), w()]), grant_eot(each(yours(R::IsToken)), Keyword::Indestructible))
        }],
        ..creature("Dedicated Dollmaker", cost(&[generic(1), w()]), vec![C::Dwarf, C::Artificer], 2, 2)
    }
}

/// First Little Pig — {1}{G/W} 2/2. {1}{G/W}, once: exile target artifact or enchantment.
pub fn first_little_pig() -> CardDefinition {
    let gw = || crate::mana::hybrid(Color::Green, Color::White);
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            activate_once: true,
            ..act(cost(&[generic(1), gw()]), Effect::Exile { what: tgt(R::Artifact.or(R::Enchantment)) })
        }],
        ..creature("First Little Pig", cost(&[generic(1), gw()]), vec![C::Boar], 2, 2)
    }
}

/// Vinesoul Spider — {1}{G} 3/2 reach. Your end step: a random land card from your library into your graveyard.
pub fn vinesoul_spider() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        triggered_abilities: vec![super::cmdr_kit::end_step(Effect::Move {
            what: random_of(in_library(R::Land)),
            to: crate::effect::ZoneDest::Graveyard,
        })],
        ..creature("Vinesoul Spider", cost(&[generic(1), g()]), vec![C::Elemental, C::Spider], 3, 2)
    }
}

/// Geist of Regret — {4}{U} 5/5 flier. Enters: a random instant, then a random sorcery card, library to graveyard.
/// Whenever you cast an instant or sorcery spell from your graveyard, copy it.
pub fn geist_of_regret() -> CardDefinition {
    let bin = |t| Effect::Move {
        what: random_of(in_library(R::HasCardType(t))),
        to: crate::effect::ZoneDest::Graveyard,
    };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            etb(seq(vec![bin(CardType::Instant), bin(CardType::Sorcery)])),
            filtered(
                on(
                    EventKind::SpellCast,
                    EventScope::YourControl,
                    Effect::CopySpellMayChooseTargets { what: Selector::TriggerSource, count: n(1) },
                ),
                Predicate::All(vec![
                    Predicate::CastSpellFromGraveyard,
                    Predicate::CastSpellMatches(instant_or_sorcery()),
                ]),
            ),
        ],
        ..creature("Geist of Regret", cost(&[generic(4), u()]), vec![C::Spirit], 5, 5)
    }
}

/// Welcome the Darkness — {X}{B} Instant, X nonzero. Draw X, an X/X black Demon flier, your life total becomes X, and
/// you can't gain life for the rest of the game.
pub fn welcome_the_darkness() -> CardDefinition {
    let demon = crate::card::TokenDefinition {
        keywords: vec![Keyword::Flying],
        dynamic_pt: Some((Value::XFromCost, Value::XFromCost)),
        ..token("Demon", 0, 0, vec![Color::Black], vec![C::Demon])
    };
    CardDefinition {
        x_nonzero: true,
        ..card(
            "Welcome the Darkness",
            cost(&[x(), b()]),
            CardType::Instant,
            seq(vec![
                Effect::Draw { who: Selector::You, amount: Value::XFromCost },
                mint(n(1), demon),
                Effect::SetLifeTotal { who: Selector::You, amount: Value::XFromCost },
                Effect::LifeGainLockGame { who: Selector::You },
            ]),
        )
    }
}

/// Sarkhan's Scorn — {2}{R} Instant. Damage equal to the turns you have begun to a creature or planeswalker.
pub fn sarkhans_scorn() -> CardDefinition {
    card(
        "Sarkhan's Scorn",
        cost(&[generic(2), r()]),
        CardType::Instant,
        dmg(tgt(R::Creature.or(R::Planeswalker)), Value::TurnsBegunBy(PlayerRef::You)),
    )
}

/// Impose Hierarchy — {1}{B} Instant. Destroy target creature with mana value 4 or less; 1 life for each creature card
/// in its controller's hand.
pub fn impose_hierarchy() -> CardDefinition {
    card(
        "Impose Hierarchy",
        cost(&[generic(1), b()]),
        CardType::Instant,
        seq(vec![
            destroy(tgt(R::Creature.and(R::ManaValueAtMost(4)))),
            gain_by(Value::CardsInHandMatching {
                who: PlayerRef::ControllerOf(arc(Selector::Target(0))),
                filter: R::Creature,
            }),
        ]),
    )
}

// ── "The starting player" ───────────────────────────────────────────────────

/// Radiant Smite — {1}{W} Instant. Destroy a power-4-or-greater creature; on the draw, gain 4 life. Cycling {W}, and
/// on the draw 2 life with it.
pub fn radiant_smite() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[w()]))],
        triggered_abilities: vec![super::cmdr_kit::cycled(when(on_the_draw(), gain(2)))],
        ..card(
            "Radiant Smite",
            cost(&[generic(1), w()]),
            CardType::Instant,
            seq(vec![destroy(tgt(R::Creature.and(R::PowerAtLeast(4)))), when(on_the_draw(), gain(4))]),
        )
    }
}

/// Lonely End — {1}{B} Instant. -3/-3, or three loyalty counters off a planeswalker; on the draw, gain 3 life.
pub fn lonely_end() -> CardDefinition {
    let then = |e| seq(vec![e, when(on_the_draw(), gain(3))]);
    card(
        "Lonely End",
        cost(&[generic(1), b()]),
        CardType::Instant,
        Effect::ChooseMode(vec![
            then(pump(tgt(R::Creature), -3, -3)),
            then(super::cmdr_kit::shed(tgt(R::Planeswalker), CounterType::Loyalty, 3)),
        ]),
    )
}

/// Cindercone Smite — {R} Sorcery. 2 to a creature, then a Treasure on the draw.
pub fn cindercone_smite() -> CardDefinition {
    card(
        "Cindercone Smite",
        cost(&[r()]),
        CardType::Sorcery,
        seq(vec![
            dmg(tgt(R::Creature), n(2)),
            when(on_the_draw(), crate::effect::shortcut::mint_treasures(1)),
        ]),
    )
}

/// Sylvan Smite — {1}{G} Instant. On the draw a +1/+1 counter on your creature; it then bites one you don't control.
pub fn sylvan_smite() -> CardDefinition {
    card(
        "Sylvan Smite",
        cost(&[generic(1), g()]),
        CardType::Instant,
        seq(vec![
            when(on_the_draw(), grow(Selector::Target(0), 1)),
            Effect::DealDamageEqualToPower {
                source: Selector::TargetFiltered { slot: 0, filter: yours(R::Creature) },
                target: Selector::TargetFiltered { slot: 1, filter: R::Creature.and(R::ControlledByYou.negate()) },
            },
        ]),
    )
}

/// Unforgiving Overtake — {2}{B} Sorcery, {1} less on the draw. Destroy a creature or Vehicle; its controller loses 2.
pub fn unforgiving_overtake() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![cheaper_on_the_draw()],
        ..card(
            "Unforgiving Overtake",
            cost(&[generic(2), b()]),
            CardType::Sorcery,
            seq(vec![
                destroy(tgt(R::Creature.or(R::HasArtifactSubtype(ArtifactSubtype::Vehicle)))),
                lose(Selector::Player(PlayerRef::ControllerOf(arc(Selector::Target(0)))), 2),
            ]),
        )
    }
}

/// Shove Aside — {R} Sorcery, flash on the draw. 3 to a creature or planeswalker.
pub fn shove_aside() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "If you aren't the starting player, you may cast this spell as though it had flash.",
            StaticEffect::SelfFlashIf { condition: on_the_draw() },
        )],
        ..card("Shove Aside", cost(&[r()]), CardType::Sorcery, dmg(tgt(R::Creature.or(R::Planeswalker)), n(3)))
    }
}

/// Unnatural Summons — {1}{G}{U} Sorcery, {1} less on the draw. Manifest dread. Rebound.
pub fn unnatural_summons() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![cheaper_on_the_draw()],
        keywords: vec![Keyword::Rebound],
        ..card(
            "Unnatural Summons",
            cost(&[generic(1), g(), u()]),
            CardType::Sorcery,
            Effect::ManifestDread { who: PlayerRef::You },
        )
    }
}

/// Surgical Metamorph — {3}{U} 0/0, {1} less on the draw. You may have it enter as a copy of any permanent, and an
/// artifact too.
pub fn surgical_metamorph() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        static_abilities: vec![cheaper_on_the_draw()],
        enters_as_copy: Some(EntersAsCopy {
            filter: R::Permanent,
            extra_card_types: vec![CardType::Artifact],
            ..Default::default()
        }),
        ..creature("Surgical Metamorph", cost(&[generic(3), u()]), vec![C::Phyrexian, C::Shapeshifter], 0, 0)
    }
}

/// Potential Horizon — Land, tapped for the starting player. {T}, sacrifice: a land card with a basic land type onto
/// the battlefield.
pub fn potential_horizon() -> CardDefinition {
    let typed = [LandType::Plains, LandType::Island, LandType::Swamp, LandType::Mountain, LandType::Forest]
        .into_iter()
        .map(R::HasLandType)
        .reduce(|a, c| a.or(c))
        .expect("five types");
    CardDefinition {
        static_abilities: vec![stat(
            "If you were the starting player, this land enters tapped.",
            StaticEffect::EntersTappedUnless { applies_to: Selector::This, condition: on_the_draw() },
        )],
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            ..tap_act(
                ManaCost::default(),
                Effect::Search { who: PlayerRef::You, filter: R::Land.and(typed), to: onto_battlefield(false) },
            )
        }],
        ..card("Potential Horizon", ManaCost::default(), CardType::Land, Effect::Noop)
    }
}

// ── Seek ────────────────────────────────────────────────────────────────────

/// Forgotten Realms' Gates: enters tapped, taps for its color, and once {3}{color}, {T}: seek a nonland card.
fn gate(name: &'static str, land: LandType, color: Color) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { land_types: vec![land, LandType::Gate], ..Default::default() },
        static_abilities: vec![enters_tapped()],
        activated_abilities: vec![
            tap_add(color),
            ActivatedAbility {
                activate_once: true,
                ..tap_act(cost(&[generic(3), crate::mana::ManaSymbol::Colored(color)]), seek(R::Nonland))
            },
        ],
        ..card(name, ManaCost::default(), CardType::Land, Effect::Noop)
    }
}

/// Gate to the Citadel — Plains Gate.
pub fn gate_to_the_citadel() -> CardDefinition {
    gate("Gate to the Citadel", LandType::Plains, Color::White)
}

/// Gate to Seatower — Island Gate.
pub fn gate_to_seatower() -> CardDefinition {
    gate("Gate to Seatower", LandType::Island, Color::Blue)
}

/// Gate of the Black Dragon — Swamp Gate.
pub fn gate_of_the_black_dragon() -> CardDefinition {
    gate("Gate of the Black Dragon", LandType::Swamp, Color::Black)
}

/// Gate to Tumbledown — Mountain Gate.
pub fn gate_to_tumbledown() -> CardDefinition {
    gate("Gate to Tumbledown", LandType::Mountain, Color::Red)
}

/// Gate to Manorborn — Forest Gate.
pub fn gate_to_manorborn() -> CardDefinition {
    gate("Gate to Manorborn", LandType::Forest, Color::Green)
}

/// Interdisciplinary Studies — {2}{U} Instant. Seek a multicolored card. Learn.
pub fn interdisciplinary_studies() -> CardDefinition {
    card(
        "Interdisciplinary Studies",
        cost(&[generic(2), u()]),
        CardType::Instant,
        seq(vec![seek(R::Multicolored), Effect::Learn { who: PlayerRef::You }]),
    )
}

/// Seek New Knowledge — {1}{U} Instant. Seek two nonland cards, then a card from your hand to the bottom.
pub fn seek_new_knowledge() -> CardDefinition {
    card(
        "Seek New Knowledge",
        cost(&[generic(1), u()]),
        CardType::Instant,
        seq(vec![
            seek_n(R::Nonland, 2),
            Effect::PutCardsFromHandOnBottom { who: Selector::You, count: n(1) },
        ]),
    )
}

/// Settle the Wilds — {2}{G} Sorcery. Seek a basic onto the battlefield tapped, then a permanent card with mana value
/// equal to your lands.
pub fn settle_the_wilds() -> CardDefinition {
    card(
        "Settle the Wilds",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        seq(vec![
            seek_to(R::IsBasicLand, n(1), onto_battlefield(true)),
            seek_mv(R::PermanentCard, how_many(yours(R::Land))),
        ]),
    )
}

/// Skyshroud Lookout — {1}{G} 1/1 reach. Enters: seek an Elf card.
pub fn skyshroud_lookout() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        triggered_abilities: vec![etb(seek(kind(C::Elf)))],
        ..creature("Skyshroud Lookout", cost(&[generic(1), g()]), vec![C::Elf, C::Archer], 1, 1)
    }
}

/// Worldweave — {2}{G} Enchantment. Whenever you cast a creature spell, seek a land onto the battlefield tapped.
pub fn worldweave() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![you_cast(R::Creature, seek_to(R::Land, n(1), onto_battlefield(true)))],
        ..card("Worldweave", cost(&[generic(2), g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Cabaretti Revels — {1}{R}{G} Enchantment. Whenever you cast a creature spell, seek a creature card with lesser mana
/// value onto the battlefield.
pub fn cabaretti_revels() -> CardDefinition {
    let mv = || Value::ManaValueOf(arc(Selector::TriggerSource));
    CardDefinition {
        triggered_abilities: vec![you_cast(
            R::Creature,
            when(
                Predicate::ValueAtLeast(mv(), n(1)),
                Effect::WithX {
                    x: Value::Diff(arc(mv()), arc(n(1))),
                    body: Box::new(seek_to(
                        R::Creature.and(R::ManaValueAtMostXFromCost),
                        n(1),
                        onto_battlefield(false),
                    )),
                },
            ),
        )],
        ..card("Cabaretti Revels", cost(&[generic(1), r(), g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Geistpack Alpha — {3}{G} 5/4 trampler. Dies: seek a permanent card with mana value equal to your lands.
pub fn geistpack_alpha() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![on_dies(seek_mv(R::PermanentCard, how_many(yours(R::Land))))],
        ..creature("Geistpack Alpha", cost(&[generic(3), g()]), vec![C::Wolf], 5, 4)
    }
}

/// Manor Guardian — {2}{B} 4/3. Dies: each player seeks a nonland card with mana value 2 or less.
pub fn manor_guardian() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(Effect::EachPlayerDoes {
            who: PlayerRef::EachPlayer,
            body: Box::new(seek(R::Nonland.and(R::ManaValueAtMost(2)))),
        })],
        ..creature("Manor Guardian", cost(&[generic(2), b()]), vec![C::Demon], 4, 3)
    }
}

/// Cathartic Operation — {3}{U}{B} Instant. Up to two creature cards back to hand, then seek two noncreature nonlands.
pub fn cathartic_operation() -> CardDefinition {
    card(
        "Cathartic Operation",
        cost(&[generic(3), u(), b()]),
        CardType::Instant,
        seq(vec![
            crate::effect::shortcut::return_up_to_targets_to_hand(2, R::Creature.and(R::InYourGraveyard)),
            seek_n(R::Noncreature.and(R::Nonland), 2),
        ]),
    )
}

/// Spirited Simulacrum — {4} 2/1. Enters: seek a land onto the battlefield tapped. Leaves: seek a nonland. Warp {4}.
pub fn spirited_simulacrum() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        alternative_cost: Some(warp(cost(&[generic(4)]))),
        triggered_abilities: vec![
            etb(seek_to(R::Land, n(1), onto_battlefield(true))),
            on_self(EventKind::PermanentLeavesBattlefield, seek(R::Nonland)),
        ],
        ..creature("Spirited Simulacrum", cost(&[generic(4)]), vec![C::Robot], 2, 1)
    }
}

/// Back-Alley Gardener — {R}{G}{W} 3/4. Alliance, once each turn: seek a land onto the battlefield tapped.
pub fn back_alley_gardener() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![once_each_turn(filtered(
            on(
                EventKind::EntersBattlefield,
                EventScope::AnotherOfYours,
                seek_to(R::Land, n(1), onto_battlefield(true)),
            ),
            subject(R::Creature),
        ))],
        ..creature("Back-Alley Gardener", cost(&[r(), g(), w()]), vec![C::Elf, C::Druid], 3, 4)
    }
}

/// Innovative Metatect — {W}{U} 1/3. One or more artifact creatures of yours connect: seek a nonland card with mana
/// value 2 or less.
pub fn innovative_metatect() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![once_per_batch(filtered(
            on(
                EventKind::DealsCombatDamageToPlayer,
                EventScope::YourControl,
                seek(R::Nonland.and(R::ManaValueAtMost(2))),
            ),
            subject(R::Artifact.and(R::Creature)),
        ))],
        ..creature("Innovative Metatect", cost(&[w(), u()]), vec![C::Phyrexian, C::Artificer], 1, 3)
    }
}

/// Arius, Flyby Trawler — {U}{R} 1/1 flying trampler. Attacks: seek a non-Shark card, discarded at the next end step.
/// One or more discards: a +1/+1 counter.
pub fn arius_flyby_trawler() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Trample],
        triggered_abilities: vec![
            on_attack(seq(vec![seek(kind(C::Shark).negate()), discard_later(DelayedTriggerKind::NextEndStep)])),
            on(EventKind::DiscardedOneOrMore, EventScope::YourControl, grow(Selector::This, 1)),
        ],
        ..legend(creature("Arius, Flyby Trawler", cost(&[u(), r()]), vec![C::Shark, C::Pirate], 1, 1))
    }
}

/// Obsessive Collector — {3}{U} 4/4 flier, ward {2}. Connects: seek a card with mana value equal to your hand size.
pub fn obsessive_collector() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Ward(crate::card::WardCost::generic(2))],
        triggered_abilities: vec![on_combat_damage(seek_mv(R::Any, Value::HandSizeOf(PlayerRef::You)))],
        ..creature("Obsessive Collector", cost(&[generic(3), u()]), vec![C::Spirit], 4, 4)
    }
}

/// Soulstealer Axe — {1} Equipment. Trample; the wearer connects: seek a card with mana value equal to the damage.
pub fn soulstealer_axe() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        triggered_abilities: vec![filtered(
            on(
                EventKind::DealsCombatDamageToPlayer,
                EventScope::AnyPlayer,
                seek_mv(R::Any, Value::TriggerEventAmount),
            ),
            Predicate::TriggerSourceIsSourceHost,
        )],
        ..equipment(
            "Soulstealer Axe",
            cost(&[generic(1)]),
            EquipBonus { keywords: vec![Keyword::Trample], ..Default::default() },
        )
    }
}

/// Bounty of the Deep — {2}{U} Sorcery. No land in hand: seek a land and a nonland. Otherwise two nonlands.
pub fn bounty_of_the_deep() -> CardDefinition {
    card(
        "Bounty of the Deep",
        cost(&[generic(2), u()]),
        CardType::Sorcery,
        Effect::If {
            cond: Predicate::SelectorExists(in_hand(R::Land)),
            then: Box::new(seek_n(R::Nonland, 2)),
            else_: Box::new(seq(vec![seek(R::Land), seek(R::Nonland)])),
        },
    )
}

/// Vexyr, Ich-Tekik's Heir — {G}{W}{U} 3/4. Whenever you seek, a 3/3 Phyrexian Golem. Your Golems have vigilance.
pub fn vexyr_ich_tekiks_heir() -> CardDefinition {
    let golem = crate::card::TokenDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..token("Phyrexian Golem", 3, 3, vec![], vec![C::Phyrexian, C::Golem])
    };
    CardDefinition {
        triggered_abilities: vec![on(EventKind::Performed(KeywordAct::Sought), EventScope::YourControl, mint(n(1), golem))],
        static_abilities: vec![stat(
            "Golems you control have vigilance.",
            StaticEffect::GrantKeyword { applies_to: each(yours(kind(C::Golem))), keyword: Keyword::Vigilance },
        )],
        ..legend(creature("Vexyr, Ich-Tekik's Heir", cost(&[g(), w(), u()]), vec![C::Phyrexian, C::Artificer], 3, 4))
    }
}

/// Spawning Pod — {2}{G} Artifact. {1}, {T}, sacrifice a creature, sorcery speed: seek a creature card one mana value
/// up onto the battlefield; it's a Phyrexian too.
pub fn spawning_pod() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            sac_other_filter: Some((R::Creature, 1)),
            ..tap_act(
                cost(&[generic(1)]),
                seq(vec![
                    Effect::WithX {
                        x: Value::Sum(vec![Value::SacrificedManaValue, n(1)]),
                        body: Box::new(seek_to(
                            R::Creature.and(R::ManaValueExactlyXFromCost),
                            n(1),
                            onto_battlefield(false),
                        )),
                    },
                    Effect::AddCreatureTypes {
                        what: Selector::LastMoved,
                        creature_types: vec![C::Phyrexian],
                        duration: Duration::Permanent,
                    },
                ]),
            )
        }],
        ..card("Spawning Pod", cost(&[generic(2), g()]), CardType::Artifact, Effect::Noop)
    }
}

/// Kindred Denial — {2}{U}{U} Instant. Counter target spell; seek a card with the same mana value.
pub fn kindred_denial() -> CardDefinition {
    card(
        "Kindred Denial",
        cost(&[generic(2), u(), u()]),
        CardType::Instant,
        Effect::WithX {
            x: Value::ManaValueOf(arc(Selector::Target(0))),
            body: Box::new(seq(vec![
                Effect::CounterSpell { what: tgt(R::IsSpellOnStack) },
                seek(R::ManaValueExactlyXFromCost),
            ])),
        },
    )
}

/// Norn's Disassembly — {W} Enchantment. {1}{W}, sacrifice a historic permanent: seek a historic card.
pub fn norns_disassembly() -> CardDefinition {
    let historic = || {
        R::Artifact
            .or(R::HasSupertype(Supertype::Legendary))
            .or(R::HasEnchantmentSubtype(crate::card::EnchantmentSubtype::Saga))
    };
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((historic(), 1)),
            ..act(cost(&[generic(1), w()]), seek(historic()))
        }],
        ..card("Norn's Disassembly", cost(&[w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Perilous Iteration — {R}{G} Sorcery. Seek a card with mana value 2 or less and one with 3 or greater, discarded at
/// your next turn's end step.
pub fn perilous_iteration() -> CardDefinition {
    card(
        "Perilous Iteration",
        cost(&[r(), g()]),
        CardType::Sorcery,
        seq(vec![
            seek(R::ManaValueAtMost(2)),
            seek(R::ManaValueAtLeast(3)),
            discard_later(DelayedTriggerKind::YourNextTurnsEndStep),
        ]),
    )
}

/// Solitary Defiance — {2}{U} Enchantment. Your only creature has vigilance and ward {2}. A creature of yours attacks
/// alone: seek two nonlands, then discard a card.
pub fn solitary_defiance() -> CardDefinition {
    let only = || Predicate::All(vec![control(R::Creature), not(control_n(R::Creature, 2))]);
    let has = |keyword| {
        stat(
            "As long as you control exactly one creature, that creature has vigilance and ward {2}.",
            StaticEffect::WhileCondition {
                condition: only(),
                inner: Box::new(StaticEffect::GrantKeyword { applies_to: each(yours(R::Creature)), keyword }),
            },
        )
    };
    CardDefinition {
        static_abilities: vec![has(Keyword::Vigilance), has(Keyword::Ward(crate::card::WardCost::generic(2)))],
        triggered_abilities: vec![filtered(
            on(
                EventKind::Attacks,
                EventScope::YourControl,
                seq(vec![seek_n(R::Nonland, 2), discards(Selector::You, 1, false)]),
            ),
            Predicate::AttackingAlone,
        )],
        ..card("Solitary Defiance", cost(&[generic(2), u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Archaeomancer's Spade — {1}{R}{W} Artifact. Enters: seek two cards with flashback into your graveyard. {T}: {R}{W},
/// not for spells from your hand.
pub fn archaeomancers_spade() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(seek_to(R::HasFlashback, n(2), crate::effect::ZoneDest::Graveyard))],
        activated_abilities: vec![tap_act(
            ManaCost::default(),
            Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Restricted(
                    Box::new(ManaPayload::Colors(vec![Color::Red, Color::White])),
                    SpendRestriction::NotSpellsFromHand,
                ),
            },
        )],
        ..card("Archaeomancer's Spade", cost(&[generic(1), r(), w()]), CardType::Artifact, Effect::Noop)
    }
}

/// Excogitator Sphinx — {2}{U}{U} 4/4 flier. Your creatures connect: investigate. {1}, sacrifice a Clue: seek an
/// instant or sorcery card.
pub fn excogitator_sphinx() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![once_per_batch(filtered(
            on(EventKind::DealsCombatDamageToPlayer, EventScope::YourControl, investigate(1)),
            subject(R::Creature),
        ))],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::HasArtifactSubtype(ArtifactSubtype::Clue), 1)),
            ..act(cost(&[generic(1)]), seek(instant_or_sorcery()))
        }],
        ..creature("Excogitator Sphinx", cost(&[generic(2), u(), u()]), vec![C::Sphinx, C::Detective], 4, 4)
    }
}

/// Phyrexian Harvester — {R}{R}{R}{R} 5/5 menace. Dealt damage: seek that many nonland cards, discarded at your next
/// end step.
pub fn phyrexian_harvester() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![on_self(
            EventKind::DealtDamage,
            seq(vec![
                seek_to(R::Nonland, Value::TriggerEventAmount, to_your_hand()),
                discard_later(DelayedTriggerKind::YourNextEndStep),
            ]),
        )],
        ..creature("Phyrexian Harvester", cost(&[r(), r(), r(), r()]), vec![C::Phyrexian, C::Horror], 5, 5)
    }
}

/// Glistening Extractor — {2}{U}{B} Artifact, four oil counters. Upkeep: seek a card with mana value equal to them,
/// then remove one.
pub fn glistening_extractor() -> CardDefinition {
    let oil = || super::cmdr_kit::counters_on(Selector::This, CounterType::Oil);
    CardDefinition {
        enters_with_counters: Some((CounterType::Oil, n(4))),
        triggered_abilities: vec![upkeep(when(
            Predicate::ValueAtLeast(oil(), n(1)),
            seq(vec![seek_mv(R::Any, oil()), super::cmdr_kit::shed(Selector::This, CounterType::Oil, 1)]),
        ))],
        ..card("Glistening Extractor", cost(&[generic(2), u(), b()]), CardType::Artifact, Effect::Noop)
    }
}

/// Crucias, Titan of the Waves — {1}{B}{R} 3/1. Your end step: you may discard a card for a Treasure and a card of
/// greater or lesser mana value, sought.
pub fn crucias_titan_of_the_waves() -> CardDefinition {
    let mv = || Value::LastDiscardedManaValue;
    let lesser = when(
        Predicate::ValueAtLeast(mv(), n(1)),
        seek_up_to_mv(R::Any, Value::Diff(arc(mv()), arc(n(1)))),
    );
    CardDefinition {
        triggered_abilities: vec![super::cmdr_kit::end_step(Effect::MayDiscard {
            description: "Discard a card?".into(),
            count: n(1),
            then: Box::new(seq(vec![
                crate::effect::shortcut::mint_treasures(1),
                Effect::MayDoElse {
                    description: "Seek a card of greater mana value (otherwise lesser)?".into(),
                    body: Box::new(Effect::WithX {
                        x: mv(),
                        body: Box::new(seek(R::ManaValueAtMostXFromCost.negate())),
                    }),
                    else_: Box::new(lesser),
                },
            ])),
            else_: None,
        })],
        ..legend(creature(
            "Crucias, Titan of the Waves",
            cost(&[generic(1), b(), r()]),
            vec![C::Human, C::Pirate],
            3,
            1,
        ))
    }
}

/// Artillery Enthusiast — {R} 1/2. Your modified creatures have menace. Enters: you may discard a card to seek one of
/// the same mana value.
pub fn artillery_enthusiast() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Modified creatures you control have menace.",
            StaticEffect::GrantKeyword {
                applies_to: each(yours(R::Creature.and(R::IsModified))),
                keyword: Keyword::Menace,
            },
        )],
        triggered_abilities: vec![etb(Effect::MayDiscard {
            description: "Discard a card to seek one with the same mana value?".into(),
            count: n(1),
            then: Box::new(seek_mv(R::Any, Value::LastDiscardedManaValue)),
            else_: None,
        })],
        ..creature("Artillery Enthusiast", cost(&[r()]), vec![C::Goblin, C::Artificer], 1, 2)
    }
}

/// Frenzied Geistblaster — {1}{R} 2/2 prowess. Enters with twenty instants and sorceries among graveyard, hand and
/// library: you may discard a card to seek one.
pub fn frenzied_geistblaster() -> CardDefinition {
    let count = |s| Value::CountOf(arc(s));
    CardDefinition {
        keywords: vec![Keyword::Prowess],
        triggered_abilities: vec![
            etb_if(
                Predicate::ValueAtLeast(
                    Value::Sum(vec![
                        count(in_graveyard(instant_or_sorcery())),
                        count(in_hand(instant_or_sorcery())),
                        count(in_library(instant_or_sorcery())),
                    ]),
                    n(20),
                ),
                Effect::MayDiscard {
                    description: "Discard a card to seek an instant or sorcery card?".into(),
                    count: n(1),
                    then: Box::new(seek(instant_or_sorcery())),
                    else_: None,
                },
            ),
        ],
        ..creature("Frenzied Geistblaster", cost(&[generic(1), r()]), vec![C::Human, C::Wizard], 2, 2)
    }
}

/// Pirate's Landing — {R} Sorcery. Draw a card, or with Treasure mana spent seek a Pirate card instead.
pub fn pirates_landing() -> CardDefinition {
    card(
        "Pirate's Landing",
        cost(&[r()]),
        CardType::Sorcery,
        Effect::If {
            cond: Predicate::ValueAtLeast(Value::TreasureManaSpentToCastSource, n(1)),
            then: Box::new(seek(kind(C::Pirate))),
            else_: Box::new(draw_n(1)),
        },
    )
}

/// Dusk's Landing — {B} Sorcery. Draw a card; if an opponent lost life and you gained life this turn, seek two Vampire
/// cards instead.
pub fn dusks_landing() -> CardDefinition {
    card(
        "Dusk's Landing",
        cost(&[b()]),
        CardType::Sorcery,
        Effect::If {
            cond: Predicate::All(vec![
                Predicate::PlayerLostLifeThisTurn { who: PlayerRef::EachOpponent },
                Predicate::PlayerGainedLifeThisTurn { who: PlayerRef::You },
            ]),
            then: Box::new(seek_n(kind(C::Vampire), 2)),
            else_: Box::new(draw_n(1)),
        },
    )
}

/// Buxton, Decorated Host — {3}{G}{G}{W} 4/4 convoke. Your end step with a tapped creature: seek a nonland permanent
/// card with mana value at most your tapped creatures, onto the battlefield.
pub fn buxton_decorated_host() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Convoke],
        triggered_abilities: vec![crate::effect::shortcut::intervening_if(super::cmdr_kit::end_step(when(
            control(R::Creature.and(R::Tapped)),
            Effect::WithX {
                x: how_many(yours(R::Creature.and(R::Tapped))),
                body: Box::new(seek_to(
                    R::Nonland.and(R::PermanentCard).and(R::ManaValueAtMostXFromCost),
                    n(1),
                    onto_battlefield(false),
                )),
            },
        )))],
        ..legend(creature(
            "Buxton, Decorated Host",
            cost(&[generic(3), g(), g(), w()]),
            vec![C::Rabbit, C::Noble],
            4,
            4,
        ))
    }
}

/// Killian, Spotlight Chaser — {B}{R} 2/2. A source of yours deals noncombat damage to an opponent: seek a card with
/// mana value equal to it, discarded at the next end step.
pub fn killian_spotlight_chaser() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::PlayerDealtNoncombatDamage,
            EventScope::YourSourceDamagedOpponent,
            seq(vec![
                seek_mv(R::Any, Value::TriggerEventAmount),
                discard_later(DelayedTriggerKind::NextEndStep),
            ]),
        )],
        ..legend(creature("Killian, Spotlight Chaser", cost(&[b(), r()]), vec![C::Human, C::Bard], 2, 2))
    }
}

/// Routeway Moose — {1}{G} 3/3 Mount. Attacks while saddled: seek a land onto the battlefield tapped. Saddle 2.
pub fn routeway_moose() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Saddle(2)],
        triggered_abilities: vec![crate::effect::shortcut::attacks_while_saddled(seek_to(
            R::Land,
            n(1),
            onto_battlefield(true),
        ))],
        ..creature("Routeway Moose", cost(&[generic(1), g()]), vec![C::Elk, C::Mount], 3, 3)
    }
}

/// Obscura Polymorphist — {1}{W}{U} 2/2. Enters: exile up to one target creature; its controller seeks a creature card.
pub fn obscura_polymorphist() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(up_to(
            1,
            R::Creature,
            seq(vec![
                Effect::Exile { what: Selector::Target(0) },
                Effect::EachPlayerDoes {
                    who: PlayerRef::ControllerOf(arc(Selector::Target(0))),
                    body: Box::new(seek(R::Creature)),
                },
            ]),
        ))],
        ..creature("Obscura Polymorphist", cost(&[generic(1), w(), u()]), vec![C::Octopus, C::Wizard], 2, 2)
    }
}

/// Blightwing Whelp — {2}{B} 2/2 flier, toxic 1. {B}: haste. Connects: seek a card with mana value equal to that
/// player's poison counters.
pub fn blightwing_whelp() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Toxic(1)],
        activated_abilities: vec![act(cost(&[b()]), grant_eot(Selector::This, Keyword::Haste))],
        triggered_abilities: vec![on_combat_damage(seek_mv(
            R::Any,
            Value::PoisonCountersOf(PlayerRef::TriggerEventPlayer),
        ))],
        ..creature("Blightwing Whelp", cost(&[generic(2), b()]), vec![C::Phyrexian, C::Imp], 2, 2)
    }
}

/// Hollowhenge Wrangler — {3}{G}{G} 6/6. Enters: seek a land card. Discard a land card, from the battlefield or your
/// graveyard: conjure a Hollowhenge Beast into your hand.
pub fn hollowhenge_wrangler() -> CardDefinition {
    let beast = |from_graveyard| ActivatedAbility {
        discard_cost: Some((R::Land, 1)),
        from_graveyard,
        ..act(ManaCost::default(), conjure("Hollowhenge Beast", to_your_hand()))
    };
    CardDefinition {
        triggered_abilities: vec![etb(seek(R::Land))],
        activated_abilities: vec![beast(false), beast(true)],
        ..creature("Hollowhenge Wrangler", cost(&[generic(3), g(), g()]), vec![C::Elemental], 6, 6)
    }
}

/// Cerise, Slayer of Fear — {3}{W}{W} 5/5 first strike, lifelink. Second main phase, having gained life: seek the
/// dearest card with mana value at most the life you gained.
pub fn cerise_slayer_of_fear() -> CardDefinition {
    let gained = || Value::LifeGainedThisTurn(PlayerRef::You);
    CardDefinition {
        keywords: vec![Keyword::FirstStrike, Keyword::Lifelink],
        triggered_abilities: vec![second_main(
            Predicate::ValueAtLeast(gained(), n(1)),
            seek_dearest(gained()),
        )],
        ..legend(creature(
            "Cerise, Slayer of Fear",
            cost(&[generic(3), w(), w()]),
            vec![C::Human, C::Cleric, C::Knight],
            5,
            5,
        ))
    }
}

/// Spectacle of Destruction — {1}{B} Enchantment. One or more creatures die: a wreck counter. Upkeep: remove one to
/// seek a nonland card.
pub fn spectacle_of_destruction() -> CardDefinition {
    let wreck = CounterType::Wreck;
    CardDefinition {
        triggered_abilities: vec![
            once_per_batch(on(
                EventKind::CreatureDied,
                EventScope::AnyPlayer,
                super::cmdr_kit::put(Selector::This, wreck, 1),
            )),
            crate::effect::shortcut::intervening_if(upkeep(when(
                Predicate::ValueAtLeast(super::cmdr_kit::counters_on(Selector::This, wreck), n(1)),
                seq(vec![super::cmdr_kit::shed(Selector::This, wreck, 1), seek(R::Nonland)]),
            ))),
        ],
        ..card("Spectacle of Destruction", cost(&[generic(1), b()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Anguished Recollection — {1}{R} Sorcery. Discard a card; if you do, seek two cards that share no card type with it.
pub fn anguished_recollection() -> CardDefinition {
    card(
        "Anguished Recollection",
        cost(&[generic(1), r()]),
        CardType::Sorcery,
        seq(vec![
            discards(Selector::You, 1, false),
            when(
                Predicate::DiscardedThisEffect { who: PlayerRef::You },
                Effect::SeekByCardType {
                    with: Selector::DiscardedThisResolution { filter: R::Any },
                    count: n(2),
                    shares: false,
                },
            ),
        ]),
    )
}

/// Runecarved Obelisk — {4} Artifact. {T}: {C}{C} and two charge counters. {T}, sacrifice: seek the dearest card with
/// mana value at most its charge counters.
pub fn runecarved_obelisk() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            tap_act(
                ManaCost::default(),
                seq(vec![
                    Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::Colorless(n(2)) },
                    super::cmdr_kit::put(Selector::This, CounterType::Charge, 2),
                ]),
            ),
            ActivatedAbility {
                tap_cost: true,
                ..sac_act(
                    ManaCost::default(),
                    seek_dearest(super::cmdr_kit::counters_on(Selector::This, CounterType::Charge)),
                )
            },
        ],
        ..card("Runecarved Obelisk", cost(&[generic(4)]), CardType::Artifact, Effect::Noop)
    }
}

/// Assemble the Team — {B}{G} Sorcery. Search the top third of your library, rounded up, for a card.
pub fn assemble_the_team() -> CardDefinition {
    let third = Value::DivDown(arc(Value::Sum(vec![Value::LibrarySizeOf(PlayerRef::You), n(2)])), 3);
    card(
        "Assemble the Team",
        cost(&[b(), g()]),
        CardType::Sorcery,
        seq(vec![
            crate::effect::shortcut::choose_one_then(
                Selector::TopOfLibrary { who: PlayerRef::You, count: third },
                PlayerRef::You,
                Effect::Move { what: crate::effect::shortcut::chosen_one(), to: to_your_hand() },
            ),
            Effect::ShuffleLibrary { who: PlayerRef::You },
        ]),
    )
}

/// Wandering Treefolk — {1}{G} 2/3 vigilance. Domain — {7}{G}, {1} less for each basic land type: seek a creature card.
pub fn wandering_treefolk() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        activated_abilities: vec![ActivatedAbility {
            cost_reduction_value: Some(Value::DomainCount(PlayerRef::You)),
            ..act(cost(&[generic(7), g()]), seek(R::Creature))
        }],
        ..creature("Wandering Treefolk", cost(&[generic(1), g()]), vec![C::Treefolk], 2, 3)
    }
}

/// Val, Marooned Surveyor — {2}{R}{G/W} 3/3 vigilance. Whenever you discover, investigate, scry, surveil, or seek, 2
/// damage to each opponent and 2 life for you.
pub fn val_marooned_surveyor() -> CardDefinition {
    let ping = || {
        seq(vec![
            dmg(Selector::Player(PlayerRef::EachOpponent), n(2)),
            gain(2),
        ])
    };
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: [
            EventKind::Discovered,
            EventKind::Performed(KeywordAct::Investigated { first_only: false }),
            EventKind::ScriedOrSurveiled,
            EventKind::Performed(KeywordAct::Sought),
        ]
        .into_iter()
        .map(|k| on(k, EventScope::YourControl, ping()))
        .collect(),
        ..legend(creature(
            "Val, Marooned Surveyor",
            cost(&[generic(2), r(), crate::mana::hybrid(Color::Green, Color::White)]),
            vec![C::Human, C::Scout],
            3,
            3,
        ))
    }
}

/// Choice of Fortunes — {2}{U} Sorcery. Seek two cards; you may shuffle them in to seek two
/// more. No maximum hand size for the rest of the game.
pub fn choice_of_fortunes() -> CardDefinition {
    card(
        "Choice of Fortunes",
        cost(&[generic(2), u()]),
        CardType::Sorcery,
        seq(vec![
            seek_n(R::Any, 2),
            may(
                "Shuffle those cards into your library to seek two more?",
                seq(vec![
                    Effect::Move {
                        what: Selector::LastMoved,
                        to: into_library(crate::effect::LibraryPosition::Shuffled),
                    },
                    seek_n(R::Any, 2),
                ]),
            ),
            Effect::SetNoMaxHandSize { who: Selector::You },
        ]),
    )
}

/// Hamza, Might of the Yathan — {2}{W}{B}{G} 5/6. Your creature is turned face up: it endures its toughness. Landfall —
/// seek a creature card and manifest it.
pub fn hamza_might_of_the_yathan() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            filtered(
                on(
                    EventKind::TurnedFaceUp,
                    EventScope::YourControl,
                    Effect::Endure {
                        target: Selector::TriggerSource,
                        n: Value::ToughnessOf(arc(Selector::TriggerSource)),
                    },
                ),
                subject(R::Creature),
            ),
            landfall(seq(vec![
                Effect::ClearLastMoved,
                seek_to(R::Creature, n(1), into_library(crate::effect::LibraryPosition::Top)),
                Effect::If {
                    cond: crate::effect::Predicate::SelectorExists(Selector::LastMoved),
                    then: Box::new(Effect::Manifest { who: PlayerRef::You, amount: n(1) }),
                    else_: Box::new(Effect::Noop),
                },
            ])),
        ],
        ..legend(creature(
            "Hamza, Might of the Yathan",
            cost(&[generic(2), w(), b(), g()]),
            vec![C::Elephant, C::Warrior],
            5,
            6,
        ))
    }
}

/// Song of Seasons — {1}{R}{G} Sorcery. Seek a Mountain, a Forest, and another land card. One onto the battlefield, one
/// into your graveyard.
pub fn song_of_seasons() -> CardDefinition {
    let mountain = || R::HasLandType(LandType::Mountain);
    let forest = || R::HasLandType(LandType::Forest);
    let left = || Selector::MatchingAmong { inner: arc(Selector::LastMoved), filter: R::Land };
    card(
        "Song of Seasons",
        cost(&[generic(1), r(), g()]),
        CardType::Sorcery,
        seq(vec![
            seek(mountain()),
            seek(forest()),
            seek(R::Land.and(mountain().negate()).and(forest().negate())),
            Effect::ChooseOneAmong {
                what: left(),
                chooser: PlayerRef::You,
                chosen: Box::new(Effect::Move {
                    what: crate::effect::shortcut::chosen_one(),
                    to: onto_battlefield(false),
                }),
                other: Box::new(crate::effect::shortcut::choose_one_then(
                    Selector::SeparatedPile { chosen: false },
                    PlayerRef::You,
                    Effect::Move {
                        what: crate::effect::shortcut::chosen_one(),
                        to: crate::effect::ZoneDest::Graveyard,
                    },
                )),
            },
        ]),
    )
}

/// Diviner of Fates — {W}{U}{B} 2/3. Enters: connives. One or more discards, once each turn: seek a card that shares a
/// card type with one of them.
pub fn diviner_of_fates() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(crate::effect::shortcut::connive(1)),
            once_each_turn(on(
                EventKind::CardDiscarded,
                EventScope::YourControl,
                Effect::SeekByCardType { with: Selector::TriggerSource, count: n(1), shares: true },
            )),
        ],
        ..creature("Diviner of Fates", cost(&[w(), u(), b()]), vec![C::Octopus, C::Wizard], 2, 3)
    }
}

/// Darkstar Banisher — {1}{W}{B} 2/2 flier. Enters: exile an opponent's nonland permanent with mana value 4 or less.
/// Leaves: its owner seeks a card that shares a card type with it.
pub fn darkstar_banisher() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            etb(Effect::ExileLinked {
                what: tgt(theirs(R::Nonland.and(R::Permanent).and(R::ManaValueAtMost(4)))),
            }),
            on_self(
                EventKind::PermanentLeavesBattlefield,
                Effect::SeekByCardType { with: Selector::CardExiledWithSource, count: n(1), shares: true },
            ),
        ],
        ..creature("Darkstar Banisher", cost(&[generic(1), w(), b()]), vec![C::Bat, C::Cleric], 2, 2)
    }
}

/// Effie, Fast Learner — {1}{G}{W} 3/3 enlist. Survival: a +1/+1 counter on each tapped creature
/// you control, then seek a Survivor card with mana value at most that many.
pub fn effie_fast_learner() -> CardDefinition {
    let tapped = || yours(R::Creature.and(R::Tapped));
    CardDefinition {
        triggered_abilities: vec![
            crate::effect::shortcut::enlist(),
            second_main(
                Predicate::EntityMatches { what: Selector::This, filter: R::Tapped },
                seq(vec![grow(each(tapped()), 1), seek_up_to_mv(kind(C::Survivor), how_many(tapped()))]),
            ),
        ],
        ..legend(creature(
            "Effie, Fast Learner",
            cost(&[generic(1), g(), w()]),
            vec![C::Human, C::Survivor],
            3,
            3,
        ))
    }
}

/// Oasis of Renewal — {B}{G}{U} legendary Enchantment. Enters, or a land card leaves your graveyard, once each turn:
/// seek a land card. The same for nonland cards.
pub fn oasis_of_renewal() -> CardDefinition {
    let half = |filter: R| {
        let mut t = once_each_turn(filtered(
            on(EventKind::CardLeftGraveyard, EventScope::YourControl, seek(filter.clone())),
            // One ability with the enters half: entering spends the turn's use.
            Predicate::All(vec![
                subject(filter.clone()),
                Predicate::Not(Box::new(Predicate::EntityMatches { what: Selector::This, filter: R::EnteredThisTurn })),
            ]),
        ));
        t.event = EventSpec { once_per_batch: true, ..t.event };
        [etb(seek(filter)), t]
    };
    CardDefinition {
        triggered_abilities: half(R::Land).into_iter().chain(half(R::Nonland)).collect(),
        ..legend(card("Oasis of Renewal", cost(&[b(), g(), u()]), CardType::Enchantment, Effect::Noop))
    }
}

/// Inquisitor Captain — {3}{W} 3/3 vigilance. Cast, with twenty creature cards of mana value 3 or less among graveyard,
/// hand and library: seek two; one onto the battlefield, the other into your library.
pub fn inquisitor_captain() -> CardDefinition {
    let small = || R::Creature.and(R::ManaValueAtMost(3));
    let count = |s| Value::CountOf(arc(s));
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![etb_if(
            Predicate::All(vec![
                Predicate::SourceWasCast,
                Predicate::ValueAtLeast(
                    Value::Sum(vec![
                        count(in_graveyard(small())),
                        count(in_hand(small())),
                        count(in_library(small())),
                    ]),
                    n(20),
                ),
            ]),
            seq(vec![
                seek_n(small(), 2),
                Effect::ChooseOneAmong {
                    what: Selector::LastMoved,
                    chooser: PlayerRef::You,
                    chosen: Box::new(Effect::Move {
                        what: crate::effect::shortcut::chosen_one(),
                        to: onto_battlefield(false),
                    }),
                    other: Box::new(Effect::Move {
                        what: Selector::SeparatedPile { chosen: false },
                        to: into_library(crate::effect::LibraryPosition::Shuffled),
                    }),
                },
            ]),
        )],
        ..creature("Inquisitor Captain", cost(&[generic(3), w()]), vec![C::Human, C::Cleric], 3, 3)
    }
}

/// Audacious Knuckleblade — {G}{U}{R} 4/4. Exhaust — {2}{G}: seek another onto the
/// battlefield tapped. Exhaust — {1}{U}: surveil 2, untap it. Exhaust — {R}: your creatures gain haste.
pub fn audacious_knuckleblade() -> CardDefinition {
    let exhaust = |c, e| ActivatedAbility { exhaust: true, ..act(c, e) };
    CardDefinition {
        activated_abilities: vec![
            exhaust(
                cost(&[generic(2), g()]),
                seek_to(R::HasName("Audacious Knuckleblade".into()), n(1), onto_battlefield(true)),
            ),
            exhaust(
                cost(&[generic(1), u()]),
                seq(vec![
                    Effect::Surveil { who: PlayerRef::You, amount: n(2) },
                    untap(Selector::This),
                ]),
            ),
            exhaust(cost(&[r()]), grant_eot(each(yours(R::Creature)), Keyword::Haste)),
        ],
        ..creature(
            "Audacious Knuckleblade",
            cost(&[g(), u(), r()]),
            vec![C::Ogre, C::Warrior, C::Wizard],
            4,
            4,
        )
    }
}

/// Silent Extraction — {G}{U} Instant. Counter target spell unless its controller pays {2}.
/// Threshold: seek a creature card with the same mana value.
pub fn silent_extraction() -> CardDefinition {
    card(
        "Silent Extraction",
        cost(&[g(), u()]),
        CardType::Instant,
        Effect::WithX {
            x: Value::ManaValueOf(arc(Selector::Target(0))),
            body: Box::new(seq(vec![
                Effect::CounterUnlessPaid {
                    what: tgt(R::IsSpellOnStack),
                    mana_cost: cost(&[generic(2)]),
                    exile: false,
                    extra_generic: None,
                    if_paid: None,
                },
                when(buried(R::Any, 7), seek(R::Creature.and(R::ManaValueExactlyXFromCost))),
            ])),
        },
    )
}

/// Ureni's Counsel — {6}{U} Sorcery, {1} less for each Dragon card in your library. Seek a Dragon card. Harmonize
/// {8}{R}{R}.
pub fn urenis_counsel() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Harmonize(cost(&[generic(8), r(), r()]))],
        static_abilities: vec![stat(
            "This spell costs {1} less to cast for each Dragon card in your library.",
            StaticEffect::SelfCostReducedByValue { amount: Value::CountOf(arc(in_library(kind(C::Dragon)))) },
        )],
        ..card("Ureni's Counsel", cost(&[generic(6), u()]), CardType::Sorcery, seek(kind(C::Dragon)))
    }
}

/// Vodalian Tide Mage — {1}{G}{U} 3/3. One or more other nontoken creatures of yours connect:
/// choose one of them and conjure a duplicate of it into your hand.
pub fn vodalian_tide_mage() -> CardDefinition {
    let mut t = once_per_batch(filtered(
        on(
            EventKind::DealsCombatDamageToPlayer,
            EventScope::YourControl,
            Effect::OverTriggerBatch {
                body: Box::new(crate::effect::shortcut::choose_one_then(
                    Selector::AllTargets,
                    PlayerRef::You,
                    duplicate(crate::effect::shortcut::chosen_one(), to_your_hand()),
                )),
                ids: vec![],
            },
        ),
        subject(R::Creature.and(R::NotToken).and(R::OtherThanSource)),
    ));
    t.event.once_per_batch = true;
    CardDefinition {
        triggered_abilities: vec![t],
        ..creature("Vodalian Tide Mage", cost(&[generic(1), g(), u()]), vec![C::Merfolk, C::Wizard], 3, 3)
    }
}

/// Jukai Liberator — {2}{G} 3/3, ninjutsu {1}{G}. Connects: seek a land or a nonland permanent card, your choice.
pub fn jukai_liberator() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Ninjutsu(cost(&[generic(1), g()]))],
        triggered_abilities: vec![on_combat_damage(Effect::ChooseMode(vec![
            seek(R::Nonland.and(R::PermanentCard)),
            seek(R::Land),
        ]))],
        ..creature("Jukai Liberator", cost(&[generic(2), g()]), vec![C::Snake, C::Ninja], 3, 3)
    }
}

/// Tempest Trapper — {2}{U} 2/4. {T}: two mana in any combination, for instants and
/// sorceries. Your third spell each turn: a random card from your library, exiled and free to play this turn.
pub fn tempest_trapper() -> CardDefinition {
    CardDefinition {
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
        triggered_abilities: vec![filtered(
            on(
                EventKind::SpellCast,
                EventScope::YourControl,
                seq(vec![
                    Effect::Move {
                        what: random_of(in_library(R::Any)),
                        to: crate::effect::ZoneDest::Exile,
                    },
                    Effect::GrantMayPlay {
                        what: Selector::LastMoved,
                        duration: crate::card::MayPlayDuration::EndOfThisTurn,
                        to_owner: false,
                        exile_after: false,
                        pay_own_cost: false,
                        any_color: false,
                    },
                ]),
            ),
            Predicate::SpellsCastThisTurnEquals { who: PlayerRef::You, count: n(3) },
        )],
        ..creature("Tempest Trapper", cost(&[generic(2), u()]), vec![C::Otter, C::Wizard], 2, 4)
    }
}

/// Uthgardt Fury — {1}{R}{R} Enchantment. Enters: 4 to any target. Damage stays on your opponents' creatures.
pub fn uthgardt_fury() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(dmg(crate::effect::shortcut::target_any(), n(4)))],
        static_abilities: vec![damage_stays_on_theirs()],
        ..card("Uthgardt Fury", cost(&[generic(1), r(), r()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Patient Zero — {1}{B} 2/2 lifelink. Damage stays on your opponents' creatures.
pub fn patient_zero() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        static_abilities: vec![damage_stays_on_theirs()],
        ..creature("Patient Zero", cost(&[generic(1), b()]), vec![C::Zombie], 2, 2)
    }
}

fn damage_stays_on_theirs() -> crate::card::StaticAbility {
    stat(
        "Damage isn't removed from creatures your opponents control during cleanup steps.",
        StaticEffect::GrantStaticAbility {
            filter: theirs(R::Creature),
            ability: Box::new(stat(
                "Damage isn't removed from this creature during cleanup steps.",
                StaticEffect::KeepsDamageThroughCleanup,
            )),
        },
    )
}

/// Chomping Mastasaur — {4}{R}{R} 6/6. Enters or attacks: discard a card, then seek a nonland card.
/// When you discard this way, damage equal to the discarded card's mana value to any target.
pub fn chomping_mastasaur() -> CardDefinition {
    let chomp = || {
        seq(vec![
            discards(Selector::You, 1, false),
            when(
                Predicate::DiscardedThisEffect { who: PlayerRef::You },
                Effect::WithX {
                    x: Value::LastDiscardedManaValue,
                    body: Box::new(Effect::ReflexiveTrigger {
                        body: Box::new(dmg(crate::effect::shortcut::target_any(), Value::XFromCost)),
                    }),
                },
            ),
            seek(R::Nonland),
        ])
    };
    CardDefinition {
        triggered_abilities: vec![etb(chomp()), on_attack(chomp())],
        ..creature("Chomping Mastasaur", cost(&[generic(4), r(), r()]), vec![C::Dinosaur], 6, 6)
    }
}

/// Eager Flameguide — {2}{R} 3/3. Enters: {C}{C}{C} for creature spells.
/// Dies: exile your top two; until your next turn ends you may cast creature spells from among them.
pub fn eager_flameguide() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Enchantment, CardType::Creature],
        triggered_abilities: vec![
            etb(Effect::AddMana {
                who: PlayerRef::You,
                pool: ManaPayload::Restricted(
                    Box::new(ManaPayload::Colorless(n(3))),
                    SpendRestriction::CreatureOnly,
                ),
            }),
            on_dies(seq(vec![
                Effect::ExileTopOfLibrary { who: Selector::You, amount: n(2), link_to_source: false, face_down: false },
                Effect::GrantMayPlay {
                    what: Selector::MatchingAmong { inner: arc(Selector::LastMoved), filter: R::Creature },
                    duration: crate::card::MayPlayDuration::EndOfControllersNextTurn,
                    to_owner: false,
                    exile_after: false,
                    pay_own_cost: true,
                    any_color: false,
                },
            ])),
        ],
        ..creature("Eager Flameguide", cost(&[generic(2), r()]), vec![C::Raccoon, C::Glimmer], 3, 3)
    }
}
