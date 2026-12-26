//! The best EDHREC-ranked Commander cards still missing (ranks 9,668-19,700),
//! second batch: spells, Auras and utility permanents. Tests in
//! `tests/recent_b/cmdr_dec22_g.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, AdditionalCastCost, CardDefinition, CardType, CounterType, CreatureType, EnchantmentSubtype,
    EquipBonus, EventKind, EventScope, EventSpec, Keyword, SelectionRequirement as R, Selector, SplitCard, SplitHalf,
    StaticAbility, Subtypes, Supertype, TokenDefinition, TriggeredAbility, WardCost, Zone,
};
use crate::effect::shortcut::{
    backup_with, etb, extort, graveyard_targets_to_top_any_order, intervening_if, on_attack, on_dies,
    spell_mastery_gate, target_any, target_filtered,
};
use crate::effect::{
    Duration, Effect, LibraryPosition, LookPick, ManaPayload, PlayerRef, Predicate, StaticEffect, Value, ZoneDest,
    ZoneRef,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, snow_mana, u, w, x};

fn creature(name: &'static str, mana: ManaCost, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![CardType::Creature],
        subtypes: Subtypes {
            creature_types: types,
            ..Default::default()
        },
        power: p,
        toughness: t,
        ..Default::default()
    }
}

fn card(name: &'static str, mana: ManaCost, kind: CardType, effect: Effect) -> CardDefinition {
    CardDefinition {
        name,
        cost: mana,
        card_types: vec![kind],
        effect,
        ..Default::default()
    }
}

fn permanent(name: &'static str, mana: ManaCost, kind: CardType) -> CardDefinition {
    card(name, mana, kind, Effect::Noop)
}

fn token(name: &str, p: i32, t: i32, colors: Vec<Color>, types: Vec<CreatureType>) -> TokenDefinition {
    TokenDefinition {
        name: name.into(),
        power: p,
        toughness: t,
        card_types: vec![CardType::Creature],
        colors,
        subtypes: Subtypes {
            creature_types: types,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn mint(count: Value, definition: TokenDefinition) -> Effect {
    Effect::CreateToken {
        who: PlayerRef::You,
        count,
        definition: Arc::new(definition),
    }
}

fn yours(f: R) -> R {
    f.and(R::ControlledByYou)
}

fn each(f: R) -> Selector {
    Selector::EachPermanent(f)
}

fn draw(n: i32) -> Effect {
    Effect::Draw {
        who: Selector::You,
        amount: Value::Const(n),
    }
}

fn gain(n: i32) -> Effect {
    Effect::GainLife {
        who: Selector::You,
        amount: Value::Const(n),
    }
}

fn pump(what: Selector, power: i32, toughness: i32) -> Effect {
    Effect::PumpPT {
        what,
        power: Value::Const(power),
        toughness: Value::Const(toughness),
        duration: Duration::EndOfTurn,
    }
}

fn grant_eot(what: Selector, keyword: Keyword) -> Effect {
    Effect::GrantKeyword {
        what,
        keyword,
        duration: Duration::EndOfTurn,
    }
}

fn counters(what: Selector, n: i32) -> Effect {
    Effect::AddCounter {
        what,
        kind: CounterType::PlusOnePlusOne,
        amount: Value::Const(n),
    }
}

fn step(step: TurnStep, scope: EventScope, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::StepBegins(step), scope),
        effect,
    }
}

fn act(mana: ManaCost, effect: Effect) -> ActivatedAbility {
    ActivatedAbility {
        mana_cost: mana,
        effect,
        ..Default::default()
    }
}

fn up_to(max: u8, filter: R, effect: Effect) -> Effect {
    Effect::ApplyToTargets {
        max_targets: max,
        min_targets: 0,
        filter,
        effect: Box::new(effect),
    }
}

fn to_hand(what: Selector) -> Effect {
    Effect::Move {
        what,
        to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
    }
}

fn onto_battlefield(what: Selector) -> Effect {
    Effect::Move {
        what,
        to: ZoneDest::Battlefield {
            controller: PlayerRef::You,
            tapped: false,
        },
    }
}

fn when(cond: Predicate, then: Effect) -> Effect {
    Effect::If {
        cond,
        then: Box::new(then),
        else_: Box::new(Effect::Noop),
    }
}

fn static_ab(description: &'static str, effect: StaticEffect) -> StaticAbility {
    StaticAbility { description, effect }
}

fn aura(name: &'static str, mana: ManaCost, enchant: R, bonus: EquipBonus) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            enchantment_subtypes: vec![EnchantmentSubtype::Aura],
            ..Default::default()
        },
        equipped_bonus: Some(bonus),
        ..card(
            name,
            mana,
            CardType::Enchantment,
            Effect::Attach {
                what: Selector::This,
                to: target_filtered(enchant),
            },
        )
    }
}

fn target_controller() -> PlayerRef {
    PlayerRef::ControllerOf(Arc::new(Selector::Target(0)))
}

fn deal(to: Selector, amount: Value) -> Effect {
    Effect::DealDamage { to, amount }
}

fn next_upkeep_draw(n: i32) -> Effect {
    Effect::AtNextTurnsUpkeep {
        body: Box::new(draw(n)),
    }
}

/// "Target player shuffles up to `max` target cards from their graveyard into
/// their library."
fn shuffle_back(max: u8) -> Effect {
    Effect::Seq(vec![
        Effect::SlotGroups(vec![
            Effect::TargetPlayerThen { filter: R::Player, then: Box::new(Effect::Noop) },
            up_to(
                max,
                R::InGraveyard.and(R::SameGraveyardAsTargetSlot(0)),
                Effect::Move {
                    what: Selector::Target(0),
                    to: ZoneDest::Library {
                        who: PlayerRef::OwnerOfMoved,
                        pos: LibraryPosition::Shuffled,
                    },
                },
            ),
        ]),
        Effect::ShuffleLibrary { who: PlayerRef::Target(0) },
    ])
}

/// Power Sink — {X}{U}. Counter target spell unless its controller pays {X}; if they don't, their lands
/// with mana abilities tap and their mana empties.
pub fn power_sink() -> CardDefinition {
    card(
        "Power Sink",
        cost(&[x(), u()]),
        CardType::Instant,
        Effect::UnlessPlayerPays {
            who: target_controller(),
            cost: WardCost::GenericXFromCost,
            then: Box::new(Effect::Seq(vec![
                Effect::Tap {
                    what: Selector::ControlledBy {
                        who: target_controller(),
                        filter: R::Land.and(R::HasManaAbility),
                    },
                },
                Effect::LoseUnspentMana {
                    who: target_controller(),
                },
                Effect::CounterSpell {
                    what: target_filtered(R::IsSpellOnStack),
                },
            ])),
            if_paid: None,
        },
    )
}

/// Mindswipe — {X}{U}{R}. Counter target spell unless its controller pays {X}; X damage to them.
pub fn mindswipe() -> CardDefinition {
    card(
        "Mindswipe",
        cost(&[x(), u(), r()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::CounterUnlessPaid {
                what: target_filtered(R::IsSpellOnStack),
                mana_cost: ManaCost::default(),
                exile: false,
                extra_generic: Some(Value::XFromCost),
                if_paid: None,
            },
            deal(Selector::Player(target_controller()), Value::XFromCost),
        ]),
    )
}

/// Mishra's Command — {X}{R}. Choose two: a player rummages up to X; X damage to a creature; X damage
/// to a planeswalker; +X/+0 and haste.
pub fn mishras_command() -> CardDefinition {
    card(
        "Mishra's Command",
        cost(&[x(), r()]),
        CardType::Sorcery,
        Effect::ChooseModesCast {
            modes: vec![
                Effect::TargetPlayerThen {
                    filter: R::Player,
                    then: Box::new(Effect::EachPlayerDoes {
                        who: PlayerRef::Target(0),
                        body: Box::new(Effect::Seq(vec![
                            Effect::DiscardAnyNumber {
                                who: Selector::You,
                                filter: R::Any,
                                max: Some(Value::XFromCost),
                            },
                            Effect::Draw {
                                who: Selector::You,
                                amount: Value::CardsDiscardedThisEffect,
                            },
                        ])),
                    }),
                },
                deal(target_filtered(R::Creature), Value::XFromCost),
                deal(target_filtered(R::Planeswalker), Value::XFromCost),
                Effect::Seq(vec![
                    Effect::PumpPT {
                        what: target_filtered(R::Creature),
                        power: Value::XFromCost,
                        toughness: Value::ZERO,
                        duration: Duration::EndOfTurn,
                    },
                    grant_eot(Selector::Target(0), Keyword::Haste),
                ]),
            ],
            min: 2,
            max: 2,
            allow_repeats: false,
        },
    )
}

/// Katara's Reversal — {2}{U}{U}. Counter up to four spells and/or abilities; untap up to four
/// artifacts and/or creatures.
pub fn kataras_reversal() -> CardDefinition {
    card(
        "Katara's Reversal",
        cost(&[generic(2), u(), u()]),
        CardType::Instant,
        Effect::SlotGroups(vec![
            up_to(
                4,
                R::IsSpellOnStack.or(R::HasAbilityOnStack),
                Effect::CounterSpellOrAbility {
                    what: Selector::Target(0),
                },
            ),
            up_to(
                4,
                R::Artifact.or(R::Creature),
                Effect::Untap {
                    what: Selector::Target(0),
                    up_to: None,
                },
            ),
        ]),
    )
}

/// Moment of Truth — {1}{U}. Of your top three cards: one to hand, one to the graveyard, one to the
/// bottom.
pub fn moment_of_truth() -> CardDefinition {
    card(
        "Moment of Truth",
        cost(&[generic(1), u()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: Value::Const(3),
                rest_on_top: true,
                ..Default::default()
            })),
            // In order (ruling): of two cards left, one is binned and one goes
            // under; a lone second card is binned.
            Effect::ChooseOneAmong {
                what: Selector::TopOfLibrary { who: PlayerRef::You, count: Value::Const(2) },
                chooser: PlayerRef::You,
                chosen: Box::new(Effect::Move { what: Selector::SeparatedPile { chosen: true }, to: ZoneDest::Graveyard }),
                other: Box::new(Effect::Move {
                    what: Selector::SeparatedPile { chosen: false },
                    to: ZoneDest::Library { who: PlayerRef::You, pos: LibraryPosition::Bottom },
                }),
            },
        ]),
    )
}

/// Spiteful Repossession — {4}{R}. Each opponent with more lands than you takes the difference; make a
/// Treasure per damage dealt.
pub fn spiteful_repossession() -> CardDefinition {
    let lands = || Value::PermanentCountControlledByMatching(PlayerRef::You, R::Land);
    card(
        "Spiteful Repossession",
        cost(&[generic(4), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::WithX {
                x: lands(),
                body: Box::new(Effect::EachPlayerDoes {
                    who: PlayerRef::EachOpponent,
                    body: Box::new(deal(
                        Selector::You,
                        Value::NonNeg(Arc::new(Value::Diff(Arc::new(lands()), Arc::new(Value::XFromCost)))),
                    )),
                }),
            },
            mint(Value::DamageDealtThisResolution, crabomination_base::tokens::treasure_token()),
        ]),
    )
}

/// Pyromancer's Swath — {2}{R}. Your instants and sorceries deal 2 more; discard your hand each end
/// step.
pub fn pyromancers_swath() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "If an instant or sorcery source you control would deal damage to a permanent or player, it deals that \
             much damage plus 2 to that permanent or player instead.",
            StaticEffect::YourInstantSorceryDamageBonus { amount: 2 },
        )],
        triggered_abilities: vec![step(
            TurnStep::End,
            EventScope::AnyPlayer,
            Effect::Discard {
                who: Selector::You,
                amount: Value::HandSizeOf(PlayerRef::You),
                random: false,
            },
        )],
        ..permanent("Pyromancer's Swath", cost(&[generic(2), r()]), CardType::Enchantment)
    }
}

/// Morgul-Knife Wound — {1}{B} Aura. −3/−0 and "At the beginning of your upkeep, exile this creature
/// unless you pay 2 life."
pub fn morgul_knife_wound() -> CardDefinition {
    aura(
        "Morgul-Knife Wound",
        cost(&[generic(1), b()]),
        R::Creature,
        EquipBonus {
            power: -3,
            triggered_abilities: vec![step(
                TurnStep::Upkeep,
                EventScope::YourControl,
                Effect::UnlessPlayerPays {
                    who: PlayerRef::You,
                    cost: WardCost::Life(2),
                    then: Box::new(Effect::Exile { what: Selector::This }),
                    if_paid: None,
                },
            )],
            ..Default::default()
        },
    )
}

/// Fog of War — {2}{G}. Gain 1 per creature; prevent combat damage by creatures with power 3 or less.
pub fn fog_of_war() -> CardDefinition {
    card(
        "Fog of War",
        cost(&[generic(2), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::GainLife {
                who: Selector::You,
                amount: Value::CountOf(Arc::new(each(R::Creature))),
            },
            Effect::PreventAllCombatDamageByMatchingThisTurn {
                filter: R::PowerAtMost(3),
            },
        ]),
    )
}

/// Memory's Journey — {1}{U}. A player shuffles up to three graveyard cards away. Flashback {G}.
pub fn memorys_journey() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[g()]))],
        ..card("Memory's Journey", cost(&[generic(1), u()]), CardType::Instant, shuffle_back(3))
    }
}

/// Witness the Future — {2}{U}. A player shuffles up to four graveyard cards away; keep one of your
/// top four, the rest go to the bottom at random.
pub fn witness_the_future() -> CardDefinition {
    card(
        "Witness the Future",
        cost(&[generic(2), u()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            shuffle_back(4),
            Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: Value::Const(4),
                rest_bottom_random: true,
                ..Default::default()
            })),
        ]),
    )
}

/// Misinformation — {B}. Put up to three cards from an opponent's graveyard on top of their library.
pub fn misinformation() -> CardDefinition {
    card(
        "Misinformation",
        cost(&[b()]),
        CardType::Instant,
        graveyard_targets_to_top_any_order(3, R::OwnedByYou.negate()),
    )
}

/// Cabaretti Ascendancy — {R}{G}{W}. Your upkeep: look at the top card; a creature or planeswalker may
/// go to hand, anything left may go to the bottom.
pub fn cabaretti_ascendancy() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: Value::ONE,
                pick_filter: Some(R::Creature.or(R::Planeswalker)),
                optional: true,
                rest_on_top: true,
                then_if_not_picked: Some(Box::new(Effect::LookTopMayBottomAllElse {
                    who: None,
                    count: Value::ONE,
                    then: Box::new(Effect::Noop),
                    else_: Box::new(Effect::Noop),
                })),
                ..Default::default()
            })),
        )],
        ..permanent("Cabaretti Ascendancy", cost(&[r(), g(), w()]), CardType::Enchantment)
    }
}

/// Muck Drubb — {3}{B}{B} 3/3 flash, madness {2}{B}. ETB: change the target of a spell that targets
/// only a single creature to this creature.
pub fn muck_drubb() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Madness(cost(&[generic(2), b()]))],
        triggered_abilities: vec![etb(Effect::RedirectSpellTargetToSelf {
            what: target_filtered(R::IsSpellOnStack.and(R::SpellWithSingleTarget).and(R::SpellTargetsCreature)),
        })],
        ..creature("Muck Drubb", cost(&[generic(3), b(), b()]), vec![CreatureType::Beast], 3, 3)
    }
}

/// Rags // Riches — {2}{B}{B} // {5}{U}{U} aftermath. −2/−2 to everything; each opponent chooses a
/// creature they control for you to take.
pub fn rags_riches() -> CardDefinition {
    CardDefinition {
        split: Some(Box::new(SplitCard {
            right: SplitHalf {
                cost: cost(&[generic(5), u(), u()]),
                card_types: vec![CardType::Sorcery],
                effect: Effect::ForEachOpponent {
                    body: Box::new(crate::effect::shortcut::choose_one_then(
                        Selector::ControlledBy {
                            who: PlayerRef::Triggerer,
                            filter: R::Creature,
                        },
                        PlayerRef::Triggerer,
                        Effect::GainControl {
                            what: crate::effect::shortcut::chosen_one(),
                            to: None,
                            duration: Duration::Permanent,
                        },
                    )),
                },
            },
            fuse: false,
            aftermath: true,
        })),
        ..card(
            "Rags // Riches",
            cost(&[generic(2), b(), b()]),
            CardType::Sorcery,
            pump(each(R::Creature), -2, -2),
        )
    }
}

/// Leave // Chance — {1}{W} // {3}{R} aftermath. Return any number of permanents you own to hand;
/// discard any number of cards and draw that many.
pub fn leave_chance() -> CardDefinition {
    CardDefinition {
        split: Some(Box::new(SplitCard {
            right: SplitHalf {
                cost: cost(&[generic(3), r()]),
                card_types: vec![CardType::Sorcery],
                effect: Effect::Seq(vec![
                    Effect::DiscardAnyNumber {
                        who: Selector::You,
                        filter: R::Any,
                        max: None,
                    },
                    Effect::Draw {
                        who: Selector::You,
                        amount: Value::CardsDiscardedThisEffect,
                    },
                ]),
            },
            fuse: false,
            aftermath: true,
        })),
        ..card(
            "Leave // Chance",
            cost(&[generic(1), w()]),
            CardType::Instant,
            up_to(20, R::Permanent.and(R::OwnedByYou), to_hand(Selector::Target(0))),
        )
    }
}

/// Status // Statue — {B/G} // {2}{B}{G}. +1/+1 and deathtouch; destroy an artifact, creature or
/// enchantment.
pub fn status_statue() -> CardDefinition {
    CardDefinition {
        split: Some(Box::new(SplitCard {
            right: SplitHalf {
                cost: cost(&[generic(2), b(), g()]),
                card_types: vec![CardType::Instant],
                effect: Effect::Destroy {
                    what: target_filtered(R::Artifact.or(R::Creature).or(R::Enchantment)),
                },
            },
            fuse: false,
            aftermath: false,
        })),
        ..card(
            "Status // Statue",
            cost(&[hybrid(Color::Black, Color::Green)]),
            CardType::Instant,
            Effect::Seq(vec![
                pump(target_filtered(R::Creature), 1, 1),
                grant_eot(Selector::Target(0), Keyword::Deathtouch),
            ]),
        )
    }
}

/// Gibbering Descent — {4}{B}{B}. Each upkeep that player loses 1 and discards. Hellbent — skip your
/// upkeep. Madness {2}{B}{B}.
pub fn gibbering_descent() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Madness(cost(&[generic(2), b(), b()]))],
        static_abilities: vec![static_ab(
            "Hellbent — Skip your upkeep step if you have no cards in hand.",
            StaticEffect::WhileCondition {
                condition: Predicate::HellbentActive { who: PlayerRef::You },
                inner: Box::new(StaticEffect::SkipStep {
                    step: TurnStep::Upkeep,
                    all_players: false,
                }),
            },
        )],
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::AnyPlayer,
            Effect::Seq(vec![
                Effect::LoseLife {
                    who: Selector::Player(PlayerRef::ActivePlayer),
                    amount: Value::ONE,
                },
                Effect::Discard {
                    who: Selector::Player(PlayerRef::ActivePlayer),
                    amount: Value::ONE,
                    random: false,
                },
            ]),
        )],
        ..permanent("Gibbering Descent", cost(&[generic(4), b(), b()]), CardType::Enchantment)
    }
}

/// Lat-Nam's Legacy — {1}{U}. Shuffle a card from your hand away; if you do, draw two at the next
/// turn's upkeep.
pub fn lat_nams_legacy() -> CardDefinition {
    card(
        "Lat-Nam's Legacy",
        cost(&[generic(1), u()]),
        CardType::Instant,
        when(
            Predicate::ValueAtLeast(Value::HandSizeOf(PlayerRef::You), Value::ONE),
            Effect::Seq(vec![
                Effect::PutOnLibraryFromHand {
                    who: PlayerRef::You,
                    count: Value::ONE,
                },
                Effect::ShuffleLibrary { who: PlayerRef::You },
                next_upkeep_draw(2),
            ]),
        ),
    )
}

/// Panic — {R}. Only during combat before blockers. Target creature can't block; draw next upkeep.
pub fn panic() -> CardDefinition {
    CardDefinition {
        cast_only_before_blockers: true,
        ..card(
            "Panic",
            cost(&[r()]),
            CardType::Instant,
            Effect::Seq(vec![
                grant_eot(target_filtered(R::Creature), Keyword::CantBlock),
                next_upkeep_draw(1),
            ]),
        )
    }
}

/// Covetous Elegy — {4}{W}{B}. Each player keeps up to two creatures; make a tapped Treasure per
/// creature your opponents control.
pub fn covetous_elegy() -> CardDefinition {
    card(
        "Covetous Elegy",
        cost(&[generic(4), w(), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::SacrificeAllButN {
                who: Selector::Player(PlayerRef::EachPlayer),
                keep: Value::Const(2),
                filter: R::Creature,
            },
            mint(
                Value::CountOf(Arc::new(each(R::Creature.and(R::ControlledByOpponent)))),
                TokenDefinition {
                    tapped: true,
                    ..crabomination_base::tokens::treasure_token()
                },
            ),
        ]),
    )
}

/// Banishment — {3}{W} flash. ETB: exile target opposing nonland permanent and every other opposing
/// nonland permanent with its name until this leaves.
pub fn banishment() -> CardDefinition {
    use crate::card::ExileReturnZone;
    let theirs = || R::Nonland.and(R::ControlledByOpponent);
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(Effect::ExileUntilSourceLeaves {
            what: Selector::Both(
                Arc::new(target_filtered(theirs())),
                Arc::new(Selector::MatchingAmong {
                    inner: Arc::new(Selector::SharingNameWith(Arc::new(Selector::Target(0)))),
                    filter: theirs(),
                }),
            ),
            return_to: ExileReturnZone::Battlefield,
        })],
        ..permanent("Banishment", cost(&[generic(3), w()]), CardType::Enchantment)
    }
}

/// Icehide Troll — {2}{G} snow 2/3. {S}{S}: +2/+0 and indestructible; tap it.
pub fn icehide_troll() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Snow],
        activated_abilities: vec![act(
            cost(&[snow_mana(), snow_mana()]),
            Effect::Seq(vec![
                pump(Selector::This, 2, 0),
                grant_eot(Selector::This, Keyword::Indestructible),
                Effect::Tap { what: Selector::This },
            ]),
        )],
        ..creature(
            "Icehide Troll",
            cost(&[generic(2), g()]),
            vec![CreatureType::Troll, CreatureType::Warrior],
            2,
            3,
        )
    }
}

/// Perfect Intimidation — {3}{B}. One or both: target opponent exiles two cards from hand; remove all
/// counters from target creature.
pub fn perfect_intimidation() -> CardDefinition {
    card(
        "Perfect Intimidation",
        cost(&[generic(3), b()]),
        CardType::Sorcery,
        Effect::ChooseModesCast {
            modes: vec![
                Effect::ExileFromHand {
                    who: target_filtered(R::OpponentPlayer),
                    amount: Value::Const(2),
                },
                Effect::RemoveAllCounters {
                    what: target_filtered(R::Creature),
                },
            ],
            min: 1,
            max: 2,
            allow_repeats: false,
        },
    )
}

/// Intercessor's Arrest — {2}{W} Aura on a permanent: can't attack, block or crew; only mana abilities.
pub fn intercessors_arrest() -> CardDefinition {
    aura(
        "Intercessor's Arrest",
        cost(&[generic(2), w()]),
        R::Permanent,
        EquipBonus {
            keywords: vec![Keyword::CantAttack, Keyword::CantBlock, Keyword::CantActivateNonManaAbilities],
            ..Default::default()
        },
    )
}

/// Trapped in the Tower — {1}{W} Aura on a nonflier: can't attack, block or activate abilities.
pub fn trapped_in_the_tower() -> CardDefinition {
    aura(
        "Trapped in the Tower",
        cost(&[generic(1), w()]),
        R::Creature.and(R::HasKeyword(Keyword::Flying).negate()),
        EquipBonus {
            keywords: vec![Keyword::CantAttack, Keyword::CantBlock, Keyword::CantActivateAbilities],
            ..Default::default()
        },
    )
}

/// Detainment Spell — {W} Aura. Its creature's abilities can't be activated. {1}{W}: move it.
pub fn detainment_spell() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(
            cost(&[generic(1), w()]),
            Effect::Attach {
                what: Selector::This,
                to: target_filtered(R::Creature),
            },
        )],
        ..aura(
            "Detainment Spell",
            cost(&[w()]),
            R::Creature,
            EquipBonus {
                keywords: vec![Keyword::CantActivateAbilities],
                ..Default::default()
            },
        )
    }
}

/// Errantry — {1}{R} Aura. +3/+0 and can only attack alone.
pub fn errantry() -> CardDefinition {
    aura(
        "Errantry",
        cost(&[generic(1), r()]),
        R::Creature,
        EquipBonus {
            power: 3,
            keywords: vec![Keyword::AttacksAlone],
            ..Default::default()
        },
    )
}

/// Military Discipline — {W} flash Aura. +1/+0; ETB: first strike until end of turn.
pub fn military_discipline() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(grant_eot(
            Selector::attached_to(Selector::This),
            Keyword::FirstStrike,
        ))],
        ..aura(
            "Military Discipline",
            cost(&[w()]),
            R::Creature,
            EquipBonus {
                power: 1,
                ..Default::default()
            },
        )
    }
}

/// Abzan Runemark — {2}{W} Aura. +2/+2, and vigilance while you control a black or green permanent.
pub fn abzan_runemark() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "Enchanted creature has vigilance as long as you control a black or green permanent.",
            StaticEffect::WhileCondition {
                condition: Predicate::SelectorExists(each(yours(
                    R::HasColor(Color::Black).or(R::HasColor(Color::Green)),
                ))),
                inner: Box::new(StaticEffect::GrantKeyword {
                    applies_to: Selector::attached_to(Selector::This),
                    keyword: Keyword::Vigilance,
                }),
            },
        )],
        ..aura(
            "Abzan Runemark",
            cost(&[generic(2), w()]),
            R::Creature,
            EquipBonus {
                power: 2,
                toughness: 2,
                ..Default::default()
            },
        )
    }
}

/// Scourge of the Nobilis — {2}{R/W} Aura. While red: +1/+1 and "{R/W}: +1/+0". While white: +1/+1 and
/// lifelink.
pub fn scourge_of_the_nobilis() -> CardDefinition {
    let rw = || hybrid(Color::Red, Color::White);
    let host = || Selector::attached_to(Selector::This);
    let is = |color| Predicate::EntityMatches {
        what: host(),
        filter: R::HasColor(color),
    };
    let bigger = |description, color| {
        static_ab(
            description,
            StaticEffect::WhileCondition {
                condition: is(color),
                inner: Box::new(StaticEffect::PumpPT {
                    applies_to: host(),
                    power: 1,
                    toughness: 1,
                }),
            },
        )
    };
    CardDefinition {
        static_abilities: vec![
            bigger("As long as enchanted creature is red, it gets +1/+1.", Color::Red),
            static_ab(
                "As long as enchanted creature is red, it has \"{R/W}: This creature gets +1/+0 until end of turn.\"",
                StaticEffect::GrantActivatedAbility {
                    applies_to: host(),
                    condition: Some(is(Color::Red)),
                    ability: act(cost(&[rw()]), pump(Selector::This, 1, 0)),
                },
            ),
            bigger("As long as enchanted creature is white, it gets +1/+1.", Color::White),
            static_ab(
                "As long as enchanted creature is white, it has lifelink.",
                StaticEffect::WhileCondition {
                    condition: is(Color::White),
                    inner: Box::new(StaticEffect::GrantKeyword {
                        applies_to: host(),
                        keyword: Keyword::Lifelink,
                    }),
                },
            ),
        ],
        ..aura(
            "Scourge of the Nobilis",
            cost(&[generic(2), rw()]),
            R::Creature,
            EquipBonus::default(),
        )
    }
}

fn names_a_card() -> Option<Effect> {
    Some(Effect::NameCard {
        what: Selector::This,
        restrict_to: None,
    })
}

/// Declaration of Naught — {U}{U}. Choose a card name as it enters. {U}: counter target spell with it.
pub fn declaration_of_naught() -> CardDefinition {
    CardDefinition {
        as_enters_effect: names_a_card(),
        activated_abilities: vec![act(
            cost(&[u()]),
            Effect::CounterSpell {
                what: target_filtered(R::IsSpellOnStack.and(R::NamedBySource)),
            },
        )],
        ..permanent("Declaration of Naught", cost(&[u(), u()]), CardType::Enchantment)
    }
}

/// Runed Halo — {W}{W}. Choose a card name as it enters; you have protection from it.
pub fn runed_halo() -> CardDefinition {
    CardDefinition {
        as_enters_effect: names_a_card(),
        static_abilities: vec![static_ab(
            "You have protection from the chosen card name.",
            StaticEffect::ControllerProtectionFromMatching {
                filter: R::NamedBySource,
            },
        )],
        ..permanent("Runed Halo", cost(&[w(), w()]), CardType::Enchantment)
    }
}

/// Mindlock Orb — {3}{U}. Players can't search libraries.
pub fn mindlock_orb() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "Players can't search libraries.",
            StaticEffect::PlayersCantSearchLibraries,
        )],
        ..permanent("Mindlock Orb", cost(&[generic(3), u()]), CardType::Artifact)
    }
}

/// Silent Gravestone — {1}. Graveyard cards can't be targeted. {4}, {T}: exile this and all graveyards;
/// draw a card.
pub fn silent_gravestone() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "Cards in graveyards can't be the targets of spells or abilities.",
            StaticEffect::GraveyardCardsUntargetable,
        )],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[generic(4)]),
                Effect::Seq(vec![
                    Effect::Exile {
                        what: Selector::Both(
                            Arc::new(Selector::This),
                            Arc::new(Selector::EachMatching {
                                zone: ZoneRef::Graveyard(PlayerRef::EachPlayer),
                                filter: R::Any,
                            }),
                        ),
                    },
                    draw(1),
                ]),
            )
        }],
        ..permanent("Silent Gravestone", cost(&[generic(1)]), CardType::Artifact)
    }
}

/// Stronghold Arena — {1}{B}. Kicker {G} and/or {W}: 3 life per kick. Your creatures connecting: you
/// may take your top card and lose its mana value.
pub fn stronghold_arena() -> CardDefinition {
    let kicked = |n| Value::OneIf(Box::new(Predicate::SpellWasKickedWith(n)));
    CardDefinition {
        kicker_options: vec![cost(&[g()]), cost(&[w()])],
        triggered_abilities: vec![
            etb(Effect::GainLife {
                who: Selector::You,
                amount: Value::Times(
                    Arc::new(Value::Const(3)),
                    Arc::new(Value::Sum(vec![kicked(0), kicked(1)])),
                ),
            }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::YourControl).once_per_batch(),
                effect: Effect::MayDo {
                    description: "Reveal your top card, take it and lose its mana value in life?".into(),
                    body: Box::new(Effect::RevealTopToHandLoseMv {
                        who: PlayerRef::You,
                        you_gain: false,
                    }),
                },
            },
        ],
        ..permanent("Stronghold Arena", cost(&[generic(1), b()]), CardType::Enchantment)
    }
}

/// Thallid Omnivore — {3}{B} 3/3. {1}, sacrifice another creature: +2/+2; a Saproling also gains 2.
pub fn thallid_omnivore() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Creature, 1)),
            ..act(
                cost(&[generic(1)]),
                Effect::Seq(vec![
                    pump(Selector::This, 2, 2),
                    when(
                        Predicate::EntityMatches {
                            what: Selector::SacrificedCard,
                            filter: R::HasCreatureType(CreatureType::Saproling),
                        },
                        gain(2),
                    ),
                ]),
            )
        }],
        ..creature("Thallid Omnivore", cost(&[generic(3), b()]), vec![CreatureType::Fungus], 3, 3)
    }
}

/// Necromantic Summons — {4}{B}. Reanimate from any graveyard; spell mastery — with two more +1/+1
/// counters.
pub fn necromantic_summons() -> CardDefinition {
    card(
        "Necromantic Summons",
        cost(&[generic(4), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            onto_battlefield(target_filtered(R::Creature.from_any_graveyard())),
            when(spell_mastery_gate(), counters(Selector::Target(0), 2)),
        ]),
    )
}

/// Treacherous Pit-Dweller — {B}{B} 4/3 undying. Enters from a graveyard: target opponent gains control
/// of it.
pub fn treacherous_pit_dweller() -> CardDefinition {
    let mut turncoat = etb(Effect::TargetPlayerThen {
        filter: R::OpponentPlayer,
        then: Box::new(Effect::GainControl {
            what: Selector::This,
            to: Some(PlayerRef::Target(0)),
            duration: Duration::Permanent,
        }),
    });
    turncoat.event = turncoat.event.with_filter(Predicate::TriggerSourceEnteredStraightFromGraveyard);
    CardDefinition {
        keywords: vec![Keyword::Undying],
        triggered_abilities: vec![turncoat],
        ..creature("Treacherous Pit-Dweller", cost(&[b(), b()]), vec![CreatureType::Demon], 4, 3)
    }
}

/// Deadly Allure — {B}. Target creature gains deathtouch and must be blocked this turn. Flashback {G}.
pub fn deadly_allure() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[g()]))],
        ..card(
            "Deadly Allure",
            cost(&[b()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                grant_eot(target_filtered(R::Creature), Keyword::Deathtouch),
                grant_eot(Selector::Target(0), Keyword::MustBeBlocked),
            ]),
        )
    }
}

/// Enduring Bondwarden — {W} 0/1, backup 1. Dies: put its counters on target creature you control.
pub fn enduring_bondwarden() -> CardDefinition {
    let legacy = || {
        on_dies(Effect::MoveAllCounters {
            from: Selector::This,
            to: target_filtered(yours(R::Creature)),
        })
    };
    CardDefinition {
        triggered_abilities: vec![backup_with(1, vec![], vec![legacy()]), legacy()],
        ..creature(
            "Enduring Bondwarden",
            cost(&[w()]),
            vec![CreatureType::Human, CreatureType::Scout],
            0,
            1,
        )
    }
}

/// Voldaren Thrillseeker — {2}{R} 1/1, backup 2. {1}, sacrifice this creature: it deals damage equal to
/// its power to any target.
pub fn voldaren_thrillseeker() -> CardDefinition {
    let fling = || ActivatedAbility {
        sac_cost: true,
        ..act(cost(&[generic(1)]), deal(target_any(), Value::PowerOf(Arc::new(Selector::This))))
    };
    let mut backup = backup_with(2, vec![], vec![]);
    backup.effect = Effect::Seq(vec![
        backup.effect,
        when(
            Predicate::EntityMatches {
                what: Selector::Target(0),
                filter: R::OtherThanSource,
            },
            Effect::GainActivatedAbility {
                what: Selector::Target(0),
                ability: Box::new(fling()),
                duration: Duration::EndOfTurn,
            },
        ),
    ]);
    CardDefinition {
        triggered_abilities: vec![backup],
        activated_abilities: vec![fling()],
        ..creature(
            "Voldaren Thrillseeker",
            cost(&[generic(2), r()]),
            vec![CreatureType::Vampire, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Gutsplitter Gang — {3}{B} 6/6. Your first main phase: blight 2 or lose 3 life.
pub fn gutsplitter_gang() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::PreCombatMain,
            EventScope::YourControl,
            Effect::UnlessPlayerPays {
                who: PlayerRef::You,
                cost: WardCost::Blight(2),
                then: Box::new(Effect::LoseLife {
                    who: Selector::You,
                    amount: Value::Const(3),
                }),
                if_paid: None,
            },
        )],
        ..creature(
            "Gutsplitter Gang",
            cost(&[generic(3), b()]),
            vec![CreatureType::Goblin, CreatureType::Berserker],
            6,
            6,
        )
    }
}

/// Necrotic Wound — {B}. Undergrowth — −X/−X, X your graveyard's creature cards; it's exiled if it
/// would die this turn.
pub fn necrotic_wound() -> CardDefinition {
    let x = || {
        Value::Negate(Arc::new(Value::CardsInGraveyardMatching {
            who: PlayerRef::You,
            filter: R::Creature,
        }))
    };
    card(
        "Necrotic Wound",
        cost(&[b()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::PumpPT {
                what: target_filtered(R::Creature),
                power: x(),
                toughness: x(),
                duration: Duration::EndOfTurn,
            },
            Effect::ExileIfWouldDieThisTurn {
                what: Selector::Target(0),
            },
        ]),
    )
}

/// Portal of Sanctuary — {2}{U}. {1}, {T}, your turn: return your creature and its Auras to hand.
pub fn portal_of_sanctuary() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            condition: Some(Predicate::IsTurnOf(PlayerRef::You)),
            ..act(
                cost(&[generic(1)]),
                to_hand(Selector::Both(
                    Arc::new(target_filtered(yours(R::Creature))),
                    Arc::new(Selector::MatchingAmong {
                        inner: Arc::new(Selector::AttachedToMe(Arc::new(Selector::Target(0)))),
                        filter: R::HasEnchantmentSubtype(EnchantmentSubtype::Aura),
                    }),
                )),
            )
        }],
        ..permanent("Portal of Sanctuary", cost(&[generic(2), u()]), CardType::Artifact)
    }
}

/// Sibling Rivalry — {3}{R}. Borrow an artifact or creature with haste; make a tapped Powerstone.
pub fn sibling_rivalry() -> CardDefinition {
    card(
        "Sibling Rivalry",
        cost(&[generic(3), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::GainControl {
                what: target_filtered(R::Artifact.or(R::Creature)),
                to: None,
                duration: Duration::EndOfTurn,
            },
            Effect::Untap {
                what: Selector::Target(0),
                up_to: None,
            },
            grant_eot(Selector::Target(0), Keyword::Haste),
            mint(
                Value::ONE,
                TokenDefinition {
                    tapped: true,
                    ..crabomination_base::tokens::powerstone_token()
                },
            ),
        ]),
    )
}

/// Decimator Beetle — {3}{B}{G} 4/5. ETB: a −1/−1 counter on your creature. Attacks: take one off your
/// creature and put one on up to one of the defending player's.
pub fn decimator_beetle() -> CardDefinition {
    let shrink = |what| Effect::AddCounter {
        what,
        kind: CounterType::MinusOneMinusOne,
        amount: Value::ONE,
    };
    CardDefinition {
        triggered_abilities: vec![
            etb(shrink(target_filtered(yours(R::Creature)))),
            on_attack(Effect::OptionalTargets {
                min: 1,
                body: Box::new(Effect::Seq(vec![
                    Effect::RemoveCounter {
                        what: target_filtered(yours(R::Creature)),
                        kind: CounterType::MinusOneMinusOne,
                        amount: Value::ONE,
                    },
                    shrink(Selector::TargetFiltered {
                        slot: 1,
                        filter: R::Creature.and(R::ControlledByDefendingPlayer),
                    }),
                ])),
            }),
        ],
        ..creature(
            "Decimator Beetle",
            cost(&[generic(3), b(), g()]),
            vec![CreatureType::Insect],
            4,
            5,
        )
    }
}

/// Luminescent Rain — {2}{G}. Choose a creature type; gain 2 life per permanent you control of it.
pub fn luminescent_rain() -> CardDefinition {
    card(
        "Luminescent Rain",
        cost(&[generic(2), g()]),
        CardType::Instant,
        Effect::ChooseCreatureTypeThen {
            who: PlayerRef::You,
            then: Box::new(Effect::GainLife {
                who: Selector::You,
                amount: Value::Times(
                    Arc::new(Value::Const(2)),
                    Arc::new(Value::PermanentCountControlledByMatching(
                        PlayerRef::You,
                        R::IsSourceChosenCreatureType,
                    )),
                ),
            }),
        },
    )
}

/// Spoils of Evil — {2}{B}. For each artifact or creature card in target opponent's graveyard, add {C}
/// and gain 1 life.
pub fn spoils_of_evil() -> CardDefinition {
    let spoils = || Value::CardsInGraveyardMatching {
        who: PlayerRef::Target(0),
        filter: R::Artifact.or(R::Creature),
    };
    card(
        "Spoils of Evil",
        cost(&[generic(2), b()]),
        CardType::Instant,
        Effect::TargetPlayerThen {
            filter: R::OpponentPlayer,
            then: Box::new(Effect::Seq(vec![
                Effect::AddMana {
                    who: PlayerRef::You,
                    pool: ManaPayload::Colorless(spoils()),
                },
                Effect::GainLife {
                    who: Selector::You,
                    amount: spoils(),
                },
            ])),
        },
    )
}

/// Leech Bonder — {2}{U} 3/3 with two −1/−1 counters. {U}, {Q}: move a counter from one creature onto
/// another.
pub fn leech_bonder() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((CounterType::MinusOneMinusOne, Value::Const(2))),
        activated_abilities: vec![ActivatedAbility {
            untap_self_cost: true,
            ..act(
                cost(&[u()]),
                Effect::MoveOneCounter {
                    from: target_filtered(R::Creature),
                    to: Selector::TargetFiltered {
                        slot: 1,
                        filter: R::Creature.and(R::OtherThanTargetSlot(0)),
                    },
                },
            )
        }],
        ..creature(
            "Leech Bonder",
            cost(&[generic(2), u()]),
            vec![CreatureType::Merfolk, CreatureType::Soldier],
            3,
            3,
        )
    }
}

/// Clinging Mists — {2}{G}. Fog. Fateful hour — tap all attackers; they skip their next untap.
pub fn clinging_mists() -> CardDefinition {
    let attackers = || each(R::Creature.and(R::IsAttacking));
    card(
        "Clinging Mists",
        cost(&[generic(2), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::PreventAllCombatDamageThisTurn,
            when(
                Predicate::PlayerLifeAtMost {
                    who: PlayerRef::You,
                    life: 5,
                },
                Effect::Seq(vec![
                    Effect::Tap { what: attackers() },
                    Effect::SkipNextUntap { what: attackers() },
                ]),
            ),
        ]),
    )
}

/// Ajani's Influence — {2}{W}{W}. Two +1/+1 counters on target creature; take a white card from your
/// top five.
pub fn ajanis_influence() -> CardDefinition {
    card(
        "Ajani's Influence",
        cost(&[generic(2), w(), w()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            counters(target_filtered(R::Creature), 2),
            Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: Value::Const(5),
                pick_filter: Some(R::HasColor(Color::White)),
                optional: true,
                rest_bottom_random: true,
                ..Default::default()
            })),
        ]),
    )
}

/// Sokenzan Smelter — {1}{R} 2/2. Your combat: pay {1} and sacrifice an artifact for a hasty 3/1
/// Construct.
pub fn sokenzan_smelter() -> CardDefinition {
    let construct = TokenDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Haste],
        ..token("Construct", 3, 1, vec![Color::Red], vec![CreatureType::Construct])
    };
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::BeginCombat,
            EventScope::YourControl,
            when(
                Predicate::SelectorExists(each(yours(R::Artifact))),
                Effect::MayPay {
                    description: "Pay {1} and sacrifice an artifact for a 3/1 haste Construct?".into(),
                    mana_cost: cost(&[generic(1)]),
                    body: Box::new(Effect::Seq(vec![
                        Effect::Sacrifice {
                            who: Selector::You,
                            count: Value::ONE,
                            filter: R::Artifact,
                        },
                        mint(Value::ONE, construct),
                    ])),
                    else_: None,
                },
            ),
        )],
        ..creature(
            "Sokenzan Smelter",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin, CreatureType::Artificer],
            2,
            2,
        )
    }
}

/// Liliana's Indignation — {X}{B}. Mill X; target player loses 2 life per creature card milled.
pub fn lilianas_indignation() -> CardDefinition {
    card(
        "Liliana's Indignation",
        cost(&[x(), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::Mill {
                who: Selector::You,
                amount: Value::XFromCost,
            },
            Effect::LoseLife {
                who: target_filtered(R::Player),
                amount: Value::Times(
                    Arc::new(Value::Const(2)),
                    Arc::new(Value::CreatureCardsMilledThisEffect),
                ),
            },
        ]),
    )
}

/// Unleash the Inferno — {1}{B}{R}{G}. 7 damage to a creature or planeswalker; on excess damage,
/// destroy an opposing artifact or enchantment with mana value at most the excess.
pub fn unleash_the_inferno() -> CardDefinition {
    card(
        "Unleash the Inferno",
        cost(&[generic(1), b(), r(), g()]),
        CardType::Instant,
        Effect::Seq(vec![
            deal(target_filtered(R::Creature.or(R::Planeswalker)), Value::Const(7)),
            when(
                Predicate::ValueAtLeast(Value::ExcessDamageDealtThisResolution, Value::ONE),
                Effect::WithX {
                    x: Value::ExcessDamageDealtThisResolution,
                    body: Box::new(Effect::ReflexiveTrigger {
                        body: Box::new(Effect::Destroy {
                            what: target_filtered(
                                R::Artifact
                                    .or(R::Enchantment)
                                    .and(R::ControlledByOpponent)
                                    .and(R::ManaValueAtMostXFromCost),
                            ),
                        }),
                    }),
                },
            ),
        ]),
    )
}

/// Shared Discovery — {U}. Additional cost: tap four untapped creatures you control. Draw three.
pub fn shared_discovery() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::TapPermanents {
            filter: R::Creature,
            count: 4,
        }],
        ..card("Shared Discovery", cost(&[u()]), CardType::Sorcery, draw(3))
    }
}

/// Hero of the Dunes — {3}{W}{B} 3/2. ETB: reanimate an artifact or creature with mana value 3 or less.
/// Your creatures with mana value 3 or less get +1/+0.
pub fn hero_of_the_dunes() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(onto_battlefield(target_filtered(
            R::Artifact
                .or(R::Creature)
                .and(R::ManaValueAtMost(3))
                .and(R::InYourGraveyard),
        )))],
        static_abilities: vec![static_ab(
            "Creatures you control with mana value 3 or less get +1/+0.",
            StaticEffect::PumpPT {
                applies_to: each(yours(R::Creature.and(R::ManaValueAtMost(3)))),
                power: 1,
                toughness: 0,
            },
        )],
        ..creature(
            "Hero of the Dunes",
            cost(&[generic(3), w(), b()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            3,
            2,
        )
    }
}

/// Priest of the Wakening Sun — {W} 1/1. Your upkeep: may reveal a Dinosaur card for 2 life. {3}{W}{W},
/// sacrifice: tutor a Dinosaur.
pub fn priest_of_the_wakening_sun() -> CardDefinition {
    let dinosaur = || R::HasCreatureType(CreatureType::Dinosaur);
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            when(
                Predicate::SelectorExists(Selector::CardsInZone {
                    who: PlayerRef::You,
                    zone: Zone::Hand,
                    filter: dinosaur(),
                }),
                Effect::MayDo {
                    description: "Reveal a Dinosaur card to gain 2 life?".into(),
                    body: Box::new(gain(2)),
                },
            ),
        )],
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            ..act(
                cost(&[generic(3), w(), w()]),
                Effect::Search {
                    who: PlayerRef::You,
                    filter: dinosaur(),
                    to: ZoneDest::Hand(PlayerRef::You),
                },
            )
        }],
        ..creature(
            "Priest of the Wakening Sun",
            cost(&[w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            1,
            1,
        )
    }
}

/// Syndicate Heavy — {2}{W/B}{W/B} 4/4 extort. Each end step, if you gained 4 or more life this turn,
/// investigate.
pub fn syndicate_heavy() -> CardDefinition {
    let wb = || hybrid(Color::White, Color::Black);
    let mut tally = step(
        TurnStep::End,
        EventScope::AnyPlayer,
        crate::effect::shortcut::investigate(1),
    );
    tally.event = tally.event.with_filter(Predicate::LifeGainedThisTurnAtLeast {
        who: PlayerRef::You,
        at_least: Value::Const(4),
    });
    CardDefinition {
        triggered_abilities: vec![extort(), intervening_if(tally)],
        ..creature(
            "Syndicate Heavy",
            cost(&[generic(2), wb(), wb()]),
            vec![CreatureType::Giant, CreatureType::Rogue],
            4,
            4,
        )
    }
}

/// Food Fight — {1}{R}. Your artifacts have "{2}, Sacrifice this artifact: It deals 1 damage plus one
/// per Food Fight you control to any target."
pub fn food_fight() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![static_ab(
            "Artifacts you control have \"{2}, Sacrifice this artifact: It deals damage to any target equal to 1 plus \
             the number of permanents named Food Fight you control.\"",
            StaticEffect::GrantActivatedAbility {
                applies_to: each(yours(R::Artifact)),
                condition: None,
                ability: ActivatedAbility {
                    sac_cost: true,
                    ..act(
                        cost(&[generic(2)]),
                        deal(
                            target_any(),
                            Value::Sum(vec![
                                Value::ONE,
                                Value::PermanentCountControlledByMatching(
                                    PlayerRef::You,
                                    R::HasName("Food Fight".into()),
                                ),
                            ]),
                        ),
                    )
                },
            },
        )],
        ..permanent("Food Fight", cost(&[generic(1), r()]), CardType::Enchantment)
    }
}

/// River Serpent — {5}{U} 5/5. Can't attack with fewer than five cards in your graveyard. Cycling {U}.
pub fn river_serpent() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[u()]))],
        static_abilities: vec![static_ab(
            "This creature can't attack unless there are five or more cards in your graveyard.",
            StaticEffect::SelfHasKeywordIf {
                keyword: Keyword::CantAttack,
                condition: Predicate::ValueAtMost(Value::GraveyardSizeOf(PlayerRef::You), Value::Const(4)),
            },
        )],
        ..creature("River Serpent", cost(&[generic(5), u()]), vec![CreatureType::Serpent], 5, 5)
    }
}

/// Shapers of Nature — {1}{G}{U} 3/3. {3}{G}: a +1/+1 counter. {2}{U}, remove one from your creature:
/// draw a card.
pub fn shapers_of_nature() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            act(cost(&[generic(3), g()]), counters(target_filtered(R::Creature), 1)),
            ActivatedAbility {
                remove_counter_among_filter: Some((Some(CounterType::PlusOnePlusOne), 1, yours(R::Creature))),
                ..act(cost(&[generic(2), u()]), draw(1))
            },
        ],
        ..creature(
            "Shapers of Nature",
            cost(&[generic(1), g(), u()]),
            vec![CreatureType::Merfolk, CreatureType::Shaman],
            3,
            3,
        )
    }
}

/// Molten Vortex — {R}. {R}, discard a land card: 2 damage to any target.
pub fn molten_vortex() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Land, 1)),
            ..act(cost(&[r()]), deal(target_any(), Value::Const(2)))
        }],
        ..permanent("Molten Vortex", cost(&[r()]), CardType::Enchantment)
    }
}

/// Cathedral Sanctifier — {W} 1/1. ETB: gain 3 life.
pub fn cathedral_sanctifier() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(gain(3))],
        ..creature(
            "Cathedral Sanctifier",
            cost(&[w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            1,
            1,
        )
    }
}

/// Alpha Brawl — {6}{R}{R}. An opponent's creature deals its power to each other creature that player
/// controls, then each of them deals its power to it.
pub fn alpha_brawl() -> CardDefinition {
    let others = |of| Selector::OtherCreaturesControlledByControllerOf(Arc::new(of));
    let bite = |source, target| Effect::DealDamageEqualToPower { source, target };
    card(
        "Alpha Brawl",
        cost(&[generic(6), r(), r()]),
        CardType::Sorcery,
        // One exchange at a time: the packmates are chosen before the first
        // dies, and a dead one still hits back (last-known power, CR 608.2h).
        Effect::ForEach {
            selector: others(target_filtered(R::Creature.and(R::ControlledByOpponent))),
            body: Box::new(Effect::Seq(vec![
                bite(Selector::Target(0), Selector::TriggerSource),
                bite(Selector::TriggerSource, Selector::Target(0)),
            ])),
        },
    )
}
