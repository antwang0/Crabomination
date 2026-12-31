//! EDHREC-ranked Commander cards no list had yet (ranks 9,800-23,950, the ones a first pass had skipped).
//! Tests in `tests/recent_b/cmdr_dec22_r.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, Adventure, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType,
    EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, Keyword, LandType, LoyaltyAbility,
    PlaneswalkerSubtype, SelectionRequirement as R, Selector, StaticAbility, StationBand, Subtypes, Supertype,
    TokenDefinition, TriggeredAbility, Zone,
};
use crate::effect::shortcut::{adapt, choose_one_then, chosen_one, etb, on_attack, on_target_opponent, target_filtered};
use crate::effect::{
    Duration, Effect, LibraryPosition, PlayerRef, Predicate, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w, x};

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

fn deal(to: Selector, amount: Value) -> Effect {
    Effect::DealDamage { to, amount }
}

fn enchanted() -> Selector {
    Selector::attached_to(Selector::This)
}

fn step(step: TurnStep, scope: EventScope, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::StepBegins(step), scope),
        effect,
    }
}

fn opposing(f: R) -> Selector {
    target_filtered(f.and(R::ControlledByOpponent))
}

fn enters_with(counter: CounterType, n: Value) -> Option<(CounterType, Value)> {
    Some((counter, n))
}

fn ab(description: &'static str, effect: StaticEffect) -> Vec<StaticAbility> {
    vec![static_ab(description, effect)]
}

fn opponents() -> Selector {
    Selector::Player(PlayerRef::EachOpponent)
}

fn kicked(then: Effect, otherwise: Effect) -> Effect {
    Effect::If { cond: Predicate::SpellWasKicked, then: Box::new(then), else_: Box::new(otherwise) }
}

fn may_pay(description: &str, mana_cost: ManaCost, body: Effect) -> Effect {
    Effect::MayPay { description: description.into(), mana_cost, body: Box::new(body), else_: None }
}

fn filtered(mut t: TriggeredAbility, cond: Predicate) -> TriggeredAbility {
    t.event = t.event.with_filter(cond);
    t
}

fn instant_or_sorcery() -> R {
    R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery))
}

fn deals_damage(kind: EventKind, effect: Effect) -> TriggeredAbility {
    TriggeredAbility { event: EventSpec::new(kind, EventScope::SelfSource), effect }
}

fn from_graveyard(kind: EventKind, cond: Predicate, effect: Effect) -> TriggeredAbility {
    TriggeredAbility { event: EventSpec::new(kind, EventScope::FromYourGraveyard).with_filter(cond), effect }
}

/// Angel of Deliverance — {6}{W}{W} 6/6 flier. Delirium — dealing damage exiles an opponent's creature.
pub fn angel_of_deliverance() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![crate::effect::shortcut::recheck_if(filtered(
            deals_damage(EventKind::DealsDamage, Effect::Exile { what: opposing(R::Creature) }),
            Predicate::DeliriumActive { who: PlayerRef::You },
        ))],
        ..creature("Angel of Deliverance", cost(&[generic(6), w(), w()]), vec![CreatureType::Angel], 6, 6)
    }
}

/// Deus of Calamity — {R/G}×5 6/6 trample. Dealing 6 or more to an opponent destroys a land that player controls.
pub fn deus_of_calamity() -> CardDefinition {
    let rg = || hybrid(Color::Red, Color::Green);
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![filtered(
            deals_damage(
                EventKind::DealsDamageToPlayer,
                Effect::Destroy { what: target_filtered(R::Land.and(R::ControlledByTriggerPlayer)) },
            ),
            Predicate::All(vec![
                Predicate::ValueAtLeast(Value::TriggerEventAmount, Value::Const(6)),
                Predicate::PlayerIsOpponent { who: PlayerRef::TriggerEventPlayer },
            ]),
        )],
        ..creature(
            "Deus of Calamity",
            cost(&[rg(), rg(), rg(), rg(), rg()]),
            vec![CreatureType::Spirit, CreatureType::Avatar],
            6,
            6,
        )
    }
}

/// Gravelgill Scoundrel — {1}{U} 1/3 vigilance. Attacks: tap another creature to be unblockable this turn.
pub fn gravelgill_scoundrel() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![on_attack(Effect::MayTap {
            description: "Tap another creature: unblockable?".into(),
            filter: R::Creature.and(R::OtherThanSource),
            count: Value::ONE,
            then: Box::new(grant_eot(Selector::This, Keyword::Unblockable)),
            else_: None,
        })],
        ..creature("Gravelgill Scoundrel", cost(&[generic(1), u()]), vec![CreatureType::Merfolk, CreatureType::Rogue], 1, 3)
    }
}

/// League Guildmage — {U}{R} 2/2. {3}{U}, {T}: draw. {X}{R}, {T}: copy your instant or sorcery with mana value X.
pub fn league_guildmage() -> CardDefinition {
    let tapping = |mana, effect| ActivatedAbility { tap_cost: true, ..act(mana, effect) };
    CardDefinition {
        activated_abilities: vec![
            tapping(cost(&[generic(3), u()]), draw(1)),
            tapping(
                cost(&[x(), r()]),
                Effect::CopySpellMayChooseTargets {
                    what: target_filtered(
                        R::IsSpellOnStack.and(R::ControlledByYou).and(instant_or_sorcery()).and(R::ManaValueExactlyXFromCost),
                    ),
                    count: Value::ONE,
                },
            ),
        ],
        ..creature("League Guildmage", cost(&[u(), r()]), vec![CreatureType::Human, CreatureType::Wizard], 2, 2)
    }
}

/// Dreams of Steel and Oil — {B} sorcery. Exile an artifact or creature card from target opponent's hand, and one from their graveyard.
pub fn dreams_of_steel_and_oil() -> CardDefinition {
    let kind = || R::Artifact.or(R::Creature);
    card(
        "Dreams of Steel and Oil",
        cost(&[b()]),
        CardType::Sorcery,
        on_target_opponent(Effect::Seq(vec![
            Effect::ExileChosenFromHand {
                from: Selector::Player(PlayerRef::Target(0)),
                count: Value::ONE,
                filter: kind(),
                link_to_source: false,
                face_down: false,
            },
            choose_one_then(
                Selector::CardsInZone { who: PlayerRef::Target(0), zone: Zone::Graveyard, filter: kind() },
                PlayerRef::You,
                Effect::Exile { what: chosen_one() },
            ),
        ])),
    )
}

/// Cellar Door — {2} artifact. {3}, {T}: target player's bottom card goes to their graveyard; a creature card makes a Zombie.
pub fn cellar_door() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[generic(3)]),
                Effect::TargetPlayerThen {
                    filter: R::Player,
                    then: Box::new(Effect::Seq(vec![
                        Effect::Move {
                            what: Selector::BottomOfLibrary { who: PlayerRef::Target(0), count: Value::ONE },
                            to: ZoneDest::Graveyard,
                        },
                        when(
                            Predicate::EntityMatches { what: Selector::LastMoved, filter: R::Creature },
                            mint(Value::ONE, token("Zombie", 2, 2, vec![Color::Black], vec![CreatureType::Zombie])),
                        ),
                    ])),
                },
            )
        }],
        ..permanent("Cellar Door", cost(&[generic(2)]), CardType::Artifact)
    }
}

/// Séance — {2}{W}{W} enchantment. Each upkeep: you may exile a creature card from your graveyard for a Spirit token copy,
/// exiled at the next end step.
pub fn seance() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::AnyPlayer,
            Effect::MayDo {
                description: "Exile the creature card for a Spirit copy of it?".into(),
                body: Box::new(Effect::Seq(vec![
                    Effect::Exile { what: crate::effect::shortcut::target_filtered(R::Creature.from_your_graveyard()) },
                    Effect::CreateTokenCopyOf {
                        who: PlayerRef::You,
                        count: Value::ONE,
                        source: Selector::Target(0),
                        extra_creature_types: vec![CreatureType::Spirit],
                        extra_card_types: vec![],
                        override_pt: None,
                        override_colors: None,
                        enters_tapped: false,
                        non_legendary: false,
                        legendary: false,
                        extra_keywords: vec![],
                        no_mana_cost: false,
                        enters_with_counters: None,
                        remove_keywords: vec![],
                    },
                    Effect::ExileLastCreatedTokensAtNextEndStep,
                ])),
            },
        )],
        ..permanent("Séance", cost(&[generic(2), w(), w()]), CardType::Enchantment)
    }
}

/// U.S.S. Voyager, Lone Wanderer — {3}{G} Spacecraft. ETB: the next two lands enter tapped. 8+: a 3/3 with flying, vigilance.
pub fn uss_voyager_lone_wanderer() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Spacecraft], ..Default::default() },
        triggered_abilities: vec![etb(Effect::RevealUntilLandsToBattlefield { count: Value::Const(2), tapped: true })],
        activated_abilities: vec![crate::effect::shortcut::station()],
        station: vec![StationBand {
            min: 8,
            keywords: vec![Keyword::Flying, Keyword::Vigilance],
            pt: Some((3, 3)),
            ..Default::default()
        }],
        ..permanent("U.S.S. Voyager, Lone Wanderer", cost(&[generic(3), g()]), CardType::Artifact)
    }
}

/// Tangle Angler — {3}{G} 1/5 infect. {G}: target creature blocks this creature this turn if able.
pub fn tangle_angler() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Infect],
        activated_abilities: vec![act(
            cost(&[g()]),
            Effect::MustBlockSource { what: target_filtered(R::Creature), chooser: None },
        )],
        ..creature("Tangle Angler", cost(&[generic(3), g()]), vec![CreatureType::Phyrexian, CreatureType::Horror], 1, 5)
    }
}

/// Silverflame Squire // On Alert — {1}{W} 2/1; adventure {2}{W} instant: +2/+2 and untap.
pub fn silverflame_squire() -> CardDefinition {
    CardDefinition {
        adventure: Some(Box::new(Adventure {
            name: "On Alert",
            cost: cost(&[generic(2), w()]),
            card_types: vec![CardType::Instant],
            effect: Effect::Seq(vec![
                pump(target_filtered(R::Creature), 2, 2),
                Effect::Untap { what: Selector::Target(0), up_to: None },
            ]),
        })),
        ..creature("Silverflame Squire", cost(&[generic(1), w()]), vec![CreatureType::Human, CreatureType::Soldier], 2, 1)
    }
}

/// Forge Boss — {2}{B}{R} 3/4. Sacrificing other creatures: 2 damage to each opponent, once each turn.
pub fn forge_boss() -> CardDefinition {
    let mut sacrificed = filtered(
        TriggeredAbility {
            event: EventSpec::new(EventKind::PermanentSacrificed, EventScope::AnotherOfYours),
            effect: deal(opponents(), Value::Const(2)),
        },
        Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Creature },
    );
    sacrificed.event.once_per_turn = true;
    CardDefinition {
        triggered_abilities: vec![sacrificed],
        ..creature("Forge Boss", cost(&[generic(2), b(), r()]), vec![CreatureType::Human, CreatureType::Warrior], 3, 4)
    }
}

/// Martyr of Frost — {U} 1/1. {2}, reveal X blue cards, sacrifice: counter target spell unless its controller pays {X}.
pub fn martyr_of_frost() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            ..act(
                cost(&[generic(2)]),
                Effect::CounterUnlessPaid {
                    what: target_filtered(R::IsSpellOnStack),
                    mana_cost: ManaCost::default(),
                    exile: false,
                    // Revealing them all is always the best X.
                    extra_generic: Some(Value::CardsInHandMatching {
                        who: PlayerRef::You,
                        filter: R::HasColor(Color::Blue),
                    }),
                    if_paid: None,
                },
            )
        }],
        ..creature("Martyr of Frost", cost(&[u()]), vec![CreatureType::Human, CreatureType::Wizard], 1, 1)
    }
}

/// Fight with Fire — {2}{R} sorcery, kicker {5}{R}. 5 damage to target creature, or 10 divided among any targets.
pub fn fight_with_fire() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(5), r()]))],
        ..card(
            "Fight with Fire",
            cost(&[generic(2), r()]),
            CardType::Sorcery,
            kicked(
                Effect::DealDamageDivided {
                    total: Value::Const(10),
                    filter: R::any_target(),
                    max_targets: 10,
                    retaliate_to_source: false,
                },
                deal(target_filtered(R::Creature), Value::Const(5)),
            ),
        )
    }
}

/// Burn Away — {4}{R} instant. 6 damage to target creature; if it dies this turn, exile its controller's graveyard.
pub fn burn_away() -> CardDefinition {
    card(
        "Burn Away",
        cost(&[generic(4), r()]),
        CardType::Instant,
        // The watch first: the damage may already have killed it.
        Effect::Seq(vec![
            Effect::WhenTargetDiesThisTurn {
                body: Box::new(Effect::ExilePlayerGraveyard {
                    // The watch binds the dead creature's controller to slot 0.
                    who: PlayerRef::Target(0),
                    filter: None,
                }),
                slot: 0,
                filter: None,
            },
            deal(target_filtered(R::Creature), Value::Const(6)),
        ]),
    )
}

/// Disturbing Conversion — {1}{U} Aura, flash. ETB: each player mills two. -X/-0, X the cards in its controller's graveyard.
pub fn disturbing_conversion() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(Effect::Mill {
            who: Selector::Player(PlayerRef::EachPlayer),
            amount: Value::Const(2),
        })],
        static_abilities: ab(
            "Enchanted creature gets -X/-0, where X is the number of cards in its controller's graveyard.",
            StaticEffect::PumpPTByValue {
                applies_to: enchanted(),
                power: Value::Negate(Arc::new(Value::GraveyardSizeOf(PlayerRef::ControllerOf(Arc::new(enchanted()))))),
                toughness: Value::ZERO,
            },
        ),
        ..aura("Disturbing Conversion", cost(&[generic(1), u()]), R::Creature, EquipBonus::default())
    }
}

/// Nissa's Zendikon — {3}{G} Aura. The land is a 4/4 Elemental with reach and haste; when it dies, it returns to hand.
pub fn nissas_zendikon() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![TriggeredAbility {
            event: EventSpec::new(EventKind::PermanentDied, EventScope::EnchantedBySource),
            effect: Effect::Move {
                what: Selector::TriggerSource,
                to: ZoneDest::Hand(PlayerRef::OwnerOf(Arc::new(Selector::TriggerSource))),
            },
        }],
        ..aura(
            "Nissa's Zendikon",
            cost(&[generic(3), g()]),
            R::Land,
            EquipBonus {
                set_base_pt: Some((4, 4)),
                add_card_types: vec![CardType::Creature],
                add_creature_types: vec![CreatureType::Elemental],
                keywords: vec![Keyword::Reach, Keyword::Haste],
                ..Default::default()
            },
        )
    }
}

/// Unruly Krasis — {1}{G}{U} 4/4 trample. Attacks: another target creature of yours may become X/X, X its power. {3}{G}{U}: adapt 3.
pub fn unruly_krasis() -> CardDefinition {
    let power = || Value::PowerOf(Arc::new(Selector::This));
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![on_attack(Effect::MayDo {
            description: "Give the creature base power and toughness equal to this one's power?".into(),
            body: Box::new(Effect::SetBasePT {
                what: crate::effect::shortcut::target_filtered(yours(R::Creature.and(R::OtherThanSource))),
                power: power(),
                toughness: power(),
                duration: Duration::EndOfTurn,
            }),
        })],
        activated_abilities: vec![act(cost(&[generic(3), g(), u()]), adapt(3))],
        ..creature(
            "Unruly Krasis",
            cost(&[generic(1), g(), u()]),
            vec![CreatureType::Shark, CreatureType::Octopus, CreatureType::Lizard],
            4,
            4,
        )
    }
}

/// Hunted Nightmare — {1}{B}{B} 4/5 menace. ETB: target opponent puts a deathtouch counter on a creature they control.
pub fn hunted_nightmare() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![etb(on_target_opponent(choose_one_then(
            Selector::ControlledBy { who: PlayerRef::Target(0), filter: R::Creature },
            PlayerRef::Target(0),
            Effect::AddKeywordCounter { what: chosen_one(), keyword: Keyword::Deathtouch, amount: Value::ONE },
        )))],
        ..creature("Hunted Nightmare", cost(&[generic(1), b(), b()]), vec![CreatureType::Nightmare], 4, 5)
    }
}

/// Momentum Rumbler — {3}{R} 3/3. Attacks: a first strike counter if it lacks first strike, double strike if it has it.
pub fn momentum_rumbler() -> CardDefinition {
    let strikes = || Predicate::EntityMatches { what: Selector::This, filter: R::HasKeyword(Keyword::FirstStrike) };
    CardDefinition {
        triggered_abilities: vec![
            filtered(
                on_attack(when(
                    Predicate::Not(Box::new(strikes())),
                    Effect::AddKeywordCounter { what: Selector::This, keyword: Keyword::FirstStrike, amount: Value::ONE },
                )),
                Predicate::Not(Box::new(strikes())),
            ),
            filtered(on_attack(when(strikes(), grant_eot(Selector::This, Keyword::DoubleStrike))), strikes()),
        ],
        ..creature("Momentum Rumbler", cost(&[generic(3), r()]), vec![CreatureType::Dinosaur], 3, 3)
    }
}

/// Krovikan Sorcerer — {2}{U} 1/1. {T}, discard a nonblack card: draw. {T}, discard a black card: draw two, discard one of them.
pub fn krovikan_sorcerer() -> CardDefinition {
    let pitch = |filter, effect| ActivatedAbility {
        tap_cost: true,
        discard_cost: Some((filter, 1)),
        ..act(ManaCost::default(), effect)
    };
    CardDefinition {
        activated_abilities: vec![
            pitch(R::HasColor(Color::Black).negate(), draw(1)),
            pitch(R::HasColor(Color::Black), Effect::Seq(vec![draw(2), Effect::DiscardOneOfDrawn { count: Value::ONE }])),
        ],
        ..creature(
            "Krovikan Sorcerer",
            cost(&[generic(2), u()]),
            vec![CreatureType::Human, CreatureType::Wizard, CreatureType::Sorcerer],
            1,
            1,
        )
    }
}

/// Skirk Ridge Exhumer — {1}{B} 1/1 Spellshaper. {B}, {T}, discard a card: a Festering Goblin token.
pub fn skirk_ridge_exhumer() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            discard_cost: Some((R::Any, 1)),
            ..act(
                cost(&[b()]),
                mint(
                    Value::ONE,
                    TokenDefinition {
                        triggered_abilities: vec![crate::effect::shortcut::on_dies(pump(target_filtered(R::Creature), -1, -1))],
                        ..token("Festering Goblin", 1, 1, vec![Color::Black], vec![CreatureType::Zombie, CreatureType::Goblin])
                    },
                ),
            )
        }],
        ..creature("Skirk Ridge Exhumer", cost(&[generic(1), b()]), vec![CreatureType::Zombie, CreatureType::Spellshaper], 1, 1)
    }
}

/// Honeymoon Hearse — {2}{R} 5/5 trampling Vehicle. Tap two creatures: it's a creature this turn.
pub fn honeymoon_hearse() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        power: 5,
        toughness: 5,
        keywords: vec![Keyword::Trample],
        activated_abilities: vec![ActivatedAbility {
            tap_n_filter: Some((R::Creature, 2)),
            ..act(ManaCost::default(), Effect::AnimateAsCreature { what: Selector::This, duration: Duration::EndOfTurn })
        }],
        ..permanent("Honeymoon Hearse", cost(&[generic(2), r()]), CardType::Artifact)
    }
}

/// Swiftgear Drake — {5} 2/4 flying, haste artifact creature. ETB: up to one graveyard card to the bottom of its owner's library.
pub fn swiftgear_drake() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Flying, Keyword::Haste],
        triggered_abilities: vec![etb(up_to(
            1,
            R::InGraveyard,
            Effect::Move {
                what: Selector::Target(0),
                to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Bottom },
            },
        ))],
        ..creature("Swiftgear Drake", cost(&[generic(5)]), vec![CreatureType::Drake], 2, 4)
    }
}

/// Mu Yanling, Celestial Wind — {4}{U}{U} planeswalker, loyalty 5. +1: up to one creature gets -5/-0. −3: bounce up to two.
/// −7: your fliers get +5/+5.
pub fn mu_yanling_celestial_wind() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes { planeswalker_subtypes: vec![PlaneswalkerSubtype::Yanling], ..Default::default() },
        base_loyalty: 5,
        loyalty_abilities: vec![
            LoyaltyAbility {
                loyalty_cost: 1,
                effect: up_to(
                    1,
                    R::Creature,
                    Effect::PumpPT {
                        what: Selector::Target(0),
                        power: Value::Const(-5),
                        toughness: Value::ZERO,
                        duration: Duration::UntilNextTurn,
                    },
                ),
                ..Default::default()
            },
            LoyaltyAbility {
                loyalty_cost: -3,
                effect: up_to(2, R::Creature, to_hand(Selector::Target(0))),
                ..Default::default()
            },
            LoyaltyAbility {
                loyalty_cost: -7,
                effect: pump(each(yours(R::Creature.and(R::HasKeyword(Keyword::Flying)))), 5, 5),
                ..Default::default()
            },
        ],
        ..permanent("Mu Yanling, Celestial Wind", cost(&[generic(4), u(), u()]), CardType::Planeswalker)
    }
}

/// Sanctum Plowbeast — {4}{W}{U} 3/6 defender artifact creature; plainscycling {2}, islandcycling {2}.
pub fn sanctum_plowbeast() -> CardDefinition {
    let landcycling = |t| Keyword::Typecycling(Box::new((cost(&[generic(2)]), R::HasLandType(t))));
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Defender, landcycling(LandType::Plains), landcycling(LandType::Island)],
        ..creature("Sanctum Plowbeast", cost(&[generic(4), w(), u()]), vec![CreatureType::Beast], 3, 6)
    }
}

/// Non-Human Cannonball — {2}{R} 4/3 artifact creature. Dies: roll a d6; 4 or less deals that much to you.
pub fn non_human_cannonball() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![crate::effect::shortcut::on_dies(Effect::RollDie {
            sides: 6,
            count: Value::ONE,
            modifier: Value::ZERO,
            reroll_at_most: 0,
            ignore_lowest: 0,
            results: vec![(1, 4, deal(Selector::You, Value::LastDieRoll))],
            on_doubles: None,
        })],
        ..creature("Non-Human Cannonball", cost(&[generic(2), r()]), vec![CreatureType::Clown, CreatureType::Robot], 4, 3)
    }
}

/// Deathless Knight — {B/G}×4 4/2 haste. The first life you gain each turn returns it from your graveyard to hand.
pub fn deathless_knight() -> CardDefinition {
    let bg = || hybrid(Color::Black, Color::Green);
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![from_graveyard(
            EventKind::LifeGained,
            Predicate::FirstLifeGainThisTurn { who: PlayerRef::You },
            Effect::Move { what: Selector::This, to: ZoneDest::Hand(PlayerRef::You) },
        )],
        ..creature(
            "Deathless Knight",
            cost(&[bg(), bg(), bg(), bg()]),
            vec![CreatureType::Skeleton, CreatureType::Knight],
            4,
            2,
        )
    }
}

/// Wolfbat — {2}{B} 2/2 flier. Your second draw each turn: pay {B} to return it from your graveyard with a finality counter.
pub fn wolfbat() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![from_graveyard(
            EventKind::NthCardDrawnThisTurn(2),
            Predicate::True,
            may_pay(
                "Pay {B} to return Wolfbat?",
                cost(&[b()]),
                Effect::Seq(vec![
                    Effect::SpellEntersWithCounters { what: Selector::This, kind: CounterType::Finality, amount: Value::ONE },
                    Effect::Move {
                        what: Selector::This,
                        to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                    },
                ]),
            ),
        )],
        ..creature("Wolfbat", cost(&[generic(2), b()]), vec![CreatureType::Wolf, CreatureType::Bat], 2, 2)
    }
}

/// Ravaging Riftwurm — {1}{G}{G} 6/6, kicker {4}, vanishing 2; kicked, three more time counters.
pub fn ravaging_riftwurm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(4)])), Keyword::Vanishing(2)],
        enters_with_counters: enters_with(
            CounterType::Time,
            crate::sets::kicked_value(Predicate::SpellWasKicked, 3),
        ),
        ..creature("Ravaging Riftwurm", cost(&[generic(1), g(), g()]), vec![CreatureType::Wurm], 6, 6)
    }
}
