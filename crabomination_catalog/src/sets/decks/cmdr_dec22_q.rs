//! EDHREC-ranked Commander cards no list had yet (ranks 24,420-25,130).
//! Tests in `tests/recent_b/cmdr_dec22_q.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, AdditionalCastCost, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType,
    DynamicPt, EnchantmentSubtype, EquipBonus, EventKind, EventScope, EventSpec, ExileReturnZone, Keyword, LandType,
    LevelBand, MayPlayDuration, PlaneswalkerSubtype, SelectionRequirement as R, Selector, StaticAbility, Subtypes,
    TokenDefinition, TriggeredAbility, WardCost, Zone,
};
use crate::effect::shortcut::{
    backup, blocks, etb, exploit, fabricate, mentor, on_attack, on_dies, on_target_opponent, spell_mastery_gate,
    target_any, target_filtered,
};
use crate::effect::{
    Duration, Effect, LookPick, ManaPayload, PlayerRef, Predicate, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, phyrexian, r, u, w};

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

fn back(name: &'static str, colors: Vec<Color>, types: Vec<CreatureType>, p: i32, t: i32) -> CardDefinition {
    CardDefinition {
        color_indicator: colors,
        ..creature(name, ManaCost::default(), types, p, t)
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

fn target_controller() -> PlayerRef {
    PlayerRef::ControllerOf(Arc::new(Selector::Target(0)))
}

fn equipment(name: &'static str, mana: ManaCost, equip: ManaCost, bonus: EquipBonus) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes {
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::Equip(equip)],
        equipped_bonus: Some(bonus),
        ..permanent(name, mana, CardType::Artifact)
    }
}

fn hits_player(effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::DealsCombatDamageToPlayer, EventScope::SelfSource),
        effect,
    }
}

fn creature_of(t: CreatureType) -> R {
    R::HasCreatureType(t)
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

fn level_up(mana: ManaCost) -> ActivatedAbility {
    ActivatedAbility {
        sorcery_speed: true,
        ..act(
            mana,
            Effect::AddCounter {
                what: Selector::This,
                kind: CounterType::Level,
                amount: Value::ONE,
            },
        )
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

fn may(description: &str, body: Effect) -> Effect {
    Effect::MayDo { description: description.into(), body: Box::new(body) }
}

fn filtered(mut t: TriggeredAbility, cond: Predicate) -> TriggeredAbility {
    t.event = t.event.with_filter(cond);
    t
}

fn cast_trigger(filter: R, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::SpellCast, EventScope::YourControl)
            .with_filter(Predicate::CastSpellMatches(filter)),
        effect,
    }
}

fn instant_or_sorcery() -> R {
    R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery))
}

fn creature_or_walker() -> R {
    R::Creature.or(R::Planeswalker)
}

fn pumps(mana: ManaCost, power: i32, toughness: i32) -> ActivatedAbility {
    act(mana, pump(Selector::This, power, toughness))
}

fn grow_enters(filter: R, effect: Effect) -> TriggeredAbility {
    filtered(
        TriggeredAbility { event: EventSpec::new(EventKind::EntersBattlefield, EventScope::YourControl), effect },
        Predicate::EntityMatches { what: Selector::TriggerSource, filter },
    )
}

fn library_or_graveyard(name: &'static str) -> Effect {
    crate::sets::search_library_and_or_graveyard(R::HasName(name.into()))
}

fn blocks_too(attack: Effect) -> Vec<TriggeredAbility> {
    vec![on_attack(attack.clone()), blocks(attack)]
}

fn discard_your_hand() -> Effect {
    Effect::Discard { who: Selector::You, amount: Value::HandSizeOf(PlayerRef::You), random: false }
}

/// Essence Feed — {5}{B} sorcery. Target player loses 3, you gain 3 and make three Eldrazi Spawn.
pub fn essence_feed() -> CardDefinition {
    card(
        "Essence Feed",
        cost(&[generic(5), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::LoseLife { who: target_filtered(R::Player), amount: Value::Const(3) },
            gain(3),
            mint(Value::Const(3), crabomination_base::tokens::eldrazi_spawn_token()),
        ]),
    )
}

/// Thought Gorger — {2}{B}{B} 2/2 trample. ETB: a counter per card in hand, then discard it. Leaves: draw per counter.
pub fn thought_gorger() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![
            etb(Effect::Seq(vec![
                Effect::AddCounter {
                    what: Selector::This,
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::HandSizeOf(PlayerRef::You),
                },
                // Gone, it takes no counters, and "if you do" fails.
                Effect::If {
                    cond: crate::effect::Predicate::SourceOnBattlefield,
                    then: Box::new(discard_your_hand()),
                    else_: Box::new(Effect::Noop),
                },
            ])),
            TriggeredAbility {
                event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::SelfSource),
                effect: Effect::Draw {
                    who: Selector::You,
                    amount: Value::CountersOn { what: Arc::new(Selector::This), kind: CounterType::PlusOnePlusOne },
                },
            },
        ],
        ..creature("Thought Gorger", cost(&[generic(2), b(), b()]), vec![CreatureType::Horror], 2, 2)
    }
}

/// Book Devourer — {5}{R} 4/5 trample. Combat damage to a player: you may discard your hand and draw that many.
pub fn book_devourer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![hits_player(when(
            Predicate::ValueAtLeast(Value::HandSizeOf(PlayerRef::You), Value::ONE),
            may("Discard your hand to draw that many?", Effect::DiscardHandDrawThatMany { who: Selector::You }),
        ))],
        ..creature("Book Devourer", cost(&[generic(5), r()]), vec![CreatureType::Beast], 4, 5)
    }
}

/// Vineshaper Mystic — {2}{G} 1/3. ETB: a +1/+1 counter on each of up to two target Merfolk you control.
pub fn vineshaper_mystic() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(up_to(
            2,
            yours(creature_of(CreatureType::Merfolk)),
            counters(Selector::Target(0), 1),
        ))],
        ..creature("Vineshaper Mystic", cost(&[generic(2), g()]), vec![CreatureType::Merfolk, CreatureType::Shaman], 1, 3)
    }
}

/// Vengeant Vampire — {4}{B}{B} 4/4 lifelink. Dies: destroy an opponent's creature and gain 4.
pub fn vengeant_vampire() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        triggered_abilities: vec![on_dies(Effect::Seq(vec![
            Effect::Destroy { what: opposing(R::Creature) },
            gain(4),
        ]))],
        ..creature("Vengeant Vampire", cost(&[generic(4), b(), b()]), vec![CreatureType::Vampire], 4, 4)
    }
}

/// Graceblade Artisan — {2}{W} 2/3, +2/+2 for each Aura attached to it.
pub fn graceblade_artisan() -> CardDefinition {
    CardDefinition {
        dynamic_pt: Some(DynamicPt::BasePlusPerAttachedAura { base_p: 2, base_t: 3, per: 2 }),
        ..creature("Graceblade Artisan", cost(&[generic(2), w()]), vec![CreatureType::Human, CreatureType::Monk], 2, 3)
    }
}

/// Stadium Vendors — {3}{R} 3/3. ETB: a player of your choice adds two mana of any one color.
pub fn stadium_vendors() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::AddMana {
            who: PlayerRef::PlayerOfYourChoice,
            pool: ManaPayload::AnyOneColor(Value::Const(2)),
        })],
        ..creature("Stadium Vendors", cost(&[generic(3), r()]), vec![CreatureType::Goblin], 3, 3)
    }
}

/// Crumbling Colossus — {5} 7/4 trample artifact creature; attacking, it's sacrificed at end of combat.
pub fn crumbling_colossus() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![on_attack(Effect::SacrificeAtEndOfCombat { what: Selector::This })],
        ..creature("Crumbling Colossus", cost(&[generic(5)]), vec![CreatureType::Golem], 7, 4)
    }
}

fn compleats(mana: ManaCost) -> ActivatedAbility {
    ActivatedAbility { sorcery_speed: true, ..act(mana, Effect::Transform { what: Selector::This }) }
}

/// Pyretic Prankster // Glistening Goremonger — {1}{R} 2/1. {3}{B/P}: transform into a 3/2 whose death costs each opponent.
pub fn pyretic_prankster() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![compleats(cost(&[generic(3), phyrexian(Color::Black)]))],
        back_face: Some(Box::new(CardDefinition {
            triggered_abilities: vec![on_dies(Effect::Sacrifice {
                who: opponents(),
                count: Value::ONE,
                filter: R::Artifact.or(R::Creature),
            })],
            ..back(
                "Glistening Goremonger",
                vec![Color::Black, Color::Red],
                vec![CreatureType::Phyrexian, CreatureType::Devil],
                3,
                2,
            )
        })),
        ..creature("Pyretic Prankster", cost(&[generic(1), r()]), vec![CreatureType::Devil], 2, 1)
    }
}

/// Nezumi Freewheeler // Hideous Fleshwheeler — {3}{B} 3/3 menace. ETB: each player mills three. {5}{W/P}: transform into a
/// 4/5 that puts a mana value 2 or less permanent card from a graveyard onto the battlefield.
pub fn nezumi_freewheeler() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![etb(Effect::Mill {
            who: Selector::Player(PlayerRef::EachPlayer),
            amount: Value::Const(3),
        })],
        activated_abilities: vec![compleats(cost(&[generic(5), phyrexian(Color::White)]))],
        back_face: Some(Box::new(CardDefinition {
            keywords: vec![Keyword::Menace],
            triggered_abilities: vec![TriggeredAbility {
                event: EventSpec::new(EventKind::Transformed, EventScope::SelfSource),
                effect: Effect::Move {
                    what: target_filtered(R::PermanentCard.and(R::ManaValueAtMost(2)).and(R::InGraveyard)),
                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                },
            }],
            ..back(
                "Hideous Fleshwheeler",
                vec![Color::White, Color::Black],
                vec![CreatureType::Phyrexian, CreatureType::Rat],
                4,
                5,
            )
        })),
        ..creature("Nezumi Freewheeler", cost(&[generic(3), b()]), vec![CreatureType::Rat, CreatureType::Samurai], 3, 3)
    }
}

/// Parhelion Patrol — {3}{W} 2/3 flying, vigilance, mentor.
pub fn parhelion_patrol() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Vigilance],
        triggered_abilities: vec![mentor()],
        ..creature("Parhelion Patrol", cost(&[generic(3), w()]), vec![CreatureType::Human, CreatureType::Knight], 2, 3)
    }
}

/// Crypt Lurker — {3}{B} 3/4. ETB: you may sacrifice a creature or discard a creature card to draw.
pub fn crypt_lurker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(crate::effect::shortcut::your_choice_of([
            ("Sacrifice a creature", Effect::MaySacrifice {
                description: "Sacrifice a creature to draw a card?".into(),
                filter: R::Creature,
                count: Value::ONE,
                then: Box::new(draw(1)),
                else_: None,
            }),
            ("Discard a creature card", Effect::MayDiscardMatching {
                description: "Discard a creature card to draw a card?".into(),
                count: Value::ONE,
                filter: R::Creature,
                then: Box::new(draw(1)),
                else_: None,
            }),
        ]))],
        ..creature("Crypt Lurker", cost(&[generic(3), b()]), vec![CreatureType::Horror], 3, 4)
    }
}

/// The Bloodsky Massacre — {1}{B}{R} Saga. I: a 2/3 menace Berserker. II: attacking Berserkers draw for 1 life. III: kept {R} per Berserker.
pub fn the_bloodsky_massacre() -> CardDefinition {
    let berserker = || creature_of(CreatureType::Berserker);
    CardDefinition {
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Saga], ..Default::default() },
        saga_chapters: vec![
            (
                1,
                mint(
                    Value::ONE,
                    TokenDefinition {
                        keywords: vec![Keyword::Menace],
                        ..token("Demon Berserker", 2, 3, vec![Color::Red], vec![CreatureType::Demon, CreatureType::Berserker])
                    },
                ),
            ),
            (
                2,
                Effect::OnMatchingAttacksThisTurn {
                    filter: berserker(),
                    body: Box::new(Effect::Seq(vec![draw(1), Effect::LoseLife { who: Selector::You, amount: Value::ONE }])),
                },
            ),
            (
                3,
                Effect::AddManaKeptThisTurnCount {
                    who: PlayerRef::You,
                    color: Color::Red,
                    amount: Value::count(each(yours(berserker()))),
                },
            ),
        ],
        ..permanent("The Bloodsky Massacre", cost(&[generic(1), b(), r()]), CardType::Enchantment)
    }
}

/// Consuming Aetherborn — {3}{B} 2/2 lifelink, backup 1.
pub fn consuming_aetherborn() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        triggered_abilities: vec![backup(1, vec![Keyword::Lifelink])],
        ..creature(
            "Consuming Aetherborn",
            cost(&[generic(3), b()]),
            vec![CreatureType::Aetherborn, CreatureType::Vampire],
            2,
            2,
        )
    }
}

/// Time to Reflect — {W} instant. Exile target creature that blocked or was blocked by a Zombie this turn.
pub fn time_to_reflect() -> CardDefinition {
    card(
        "Time to Reflect",
        cost(&[w()]),
        CardType::Instant,
        Effect::Exile {
            what: target_filtered(
                R::Creature.and(R::BlockedOrWasBlockedByThisTurn(Arc::new(creature_of(CreatureType::Zombie)))),
            ),
        },
    )
}

/// Karsus Depthguard — {2}{R} 4/3 defender that attacks anyway at power 5 or greater.
pub fn karsus_depthguard() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        static_abilities: ab(
            "As long as this creature's power is 5 or greater, it can attack as though it didn't have defender.",
            StaticEffect::CanAttackIgnoringDefenderWhile {
                condition: Predicate::EntityMatches { what: Selector::This, filter: R::PowerAtLeast(5) },
            },
        ),
        ..creature("Karsus Depthguard", cost(&[generic(2), r()]), vec![CreatureType::Lizard, CreatureType::Warrior], 4, 3)
    }
}

/// Despoiler of Souls — {B}{B} 3/1 that can't block. {B}{B}, exile two other creature cards: return it from your graveyard.
pub fn despoiler_of_souls() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBlock],
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            exile_other_filter: Some((R::Creature, 2)),
            ..act(
                cost(&[b(), b()]),
                Effect::Move {
                    what: Selector::This,
                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                },
            )
        }],
        ..creature("Despoiler of Souls", cost(&[b(), b()]), vec![CreatureType::Horror], 3, 1)
    }
}

/// Scholar of Combustion — {3}{R} 3/2. ETB: exile up to one instant or sorcery from your graveyard, castable until your next turn ends.
pub fn scholar_of_combustion() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(up_to(
            1,
            instant_or_sorcery().from_your_graveyard(),
            Effect::Seq(vec![
                Effect::Exile { what: Selector::Target(0) },
                Effect::GrantMayPlay {
                    what: Selector::Target(0),
                    duration: MayPlayDuration::EndOfControllersNextTurn,
                    to_owner: false,
                    exile_after: false,
                    pay_own_cost: true,
                    any_color: false,
                },
            ]),
        ))],
        ..creature("Scholar of Combustion", cost(&[generic(3), r()]), vec![CreatureType::Human, CreatureType::Wizard], 3, 2)
    }
}

/// Canopy Stalker — {3}{G} 4/2, must be blocked if able. Dies: gain 1 per creature that died this turn.
pub fn canopy_stalker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::MustBeBlocked],
        triggered_abilities: vec![on_dies(Effect::GainLife { who: Selector::You, amount: Value::CreaturesDiedThisTurnTotal })],
        ..creature("Canopy Stalker", cost(&[generic(3), g()]), vec![CreatureType::Cat], 4, 2)
    }
}

/// Wandermare — {1}{G}{W} 3/3. Casting a creature with an Adventure: +1/+1 counter.
pub fn wandermare() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![cast_trigger(R::Creature.and(R::HasAdventure), counters(Selector::This, 1))],
        ..creature("Wandermare", cost(&[generic(1), g(), w()]), vec![CreatureType::Horse], 3, 3)
    }
}

/// Redcap Raiders — {2}{R} 3/2. Attacks: you may tap an untapped non-Human creature for +1/+1 and trample.
pub fn redcap_raiders() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::MayTap {
            description: "Tap a non-Human creature: +1/+1 and trample?".into(),
            filter: R::Creature.and(creature_of(CreatureType::Human).negate()),
            count: Value::ONE,
            then: Box::new(Effect::Seq(vec![pump(Selector::This, 1, 1), grant_eot(Selector::This, Keyword::Trample)])),
            else_: None,
        })],
        ..creature("Redcap Raiders", cost(&[generic(2), r()]), vec![CreatureType::Goblin, CreatureType::Warrior], 3, 2)
    }
}

/// Phyrexian Totem — {3} artifact. {T}: {B}. {2}{B}: a 5/5 trampling Horror this turn; damaged as a creature, it costs that many permanents.
pub fn phyrexian_totem() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            crate::sets::tap_add(Color::Black),
            act(
                cost(&[generic(2), b()]),
                Effect::Seq(vec![
                    Effect::BecomeCreature {
                        what: Selector::This,
                        power: Value::Const(5),
                        toughness: Value::Const(5),
                        creature_types: vec![CreatureType::Phyrexian, CreatureType::Horror],
                        keywords: vec![Keyword::Trample],
                        duration: Duration::EndOfTurn,
                    },
                    Effect::BecomeColor {
                        what: Selector::This,
                        colors: vec![Color::Black],
                        duration: Duration::EndOfTurn,
                        additive: false,
                    },
                ]),
            ),
        ],
        triggered_abilities: vec![crate::effect::shortcut::recheck_if(filtered(
            TriggeredAbility {
                event: EventSpec::new(EventKind::DealtDamage, EventScope::SelfSource),
                effect: Effect::Sacrifice { who: Selector::You, count: Value::TriggerEventAmount, filter: R::Any },
            },
            Predicate::SourceIsCreature,
        ))],
        ..permanent("Phyrexian Totem", cost(&[generic(3)]), CardType::Artifact)
    }
}

/// Gruesome Scourger — {3}{B}{B} 3/3. ETB: damage to target opponent or planeswalker equal to your creatures.
pub fn gruesome_scourger() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(deal(
            target_filtered(R::OpponentPlayer.or(R::Planeswalker)),
            Value::count(each(yours(R::Creature))),
        ))],
        ..creature("Gruesome Scourger", cost(&[generic(3), b(), b()]), vec![CreatureType::Orc, CreatureType::Warrior], 3, 3)
    }
}

/// Syndicate Trafficker — {1}{B} 3/1. {1}, sacrifice an artifact: +1/+1 counter and indestructible this turn.
pub fn syndicate_trafficker() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sac_other_may_be_source: true,
            sac_other_filter: Some((R::Artifact, 1)),
            ..act(
                cost(&[generic(1)]),
                Effect::Seq(vec![counters(Selector::This, 1), grant_eot(Selector::This, Keyword::Indestructible)]),
            )
        }],
        ..creature("Syndicate Trafficker", cost(&[generic(1), b()]), vec![CreatureType::Aetherborn, CreatureType::Rogue], 3, 1)
    }
}

/// Relentless Raptor — {R}{W} 3/3 vigilance that attacks or blocks each combat if able.
pub fn relentless_raptor() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance, Keyword::MustAttack, Keyword::MustBlock],
        ..creature("Relentless Raptor", cost(&[r(), w()]), vec![CreatureType::Dinosaur], 3, 3)
    }
}

fn leveler(name: &'static str, mana: ManaCost, level: ManaCost, types: Vec<CreatureType>, pt: (i32, i32), bands: Vec<LevelBand>) -> CardDefinition {
    CardDefinition {
        level_bands: bands,
        activated_abilities: vec![level_up(level)],
        ..creature(name, mana, types, pt.0, pt.1)
    }
}

/// Beastbreaker of Bala Ged — {1}{G} 2/2, level up {2}{G}. 1-3: 4/4. 4+: 6/6 trample.
pub fn beastbreaker_of_bala_ged() -> CardDefinition {
    leveler(
        "Beastbreaker of Bala Ged",
        cost(&[generic(1), g()]),
        cost(&[generic(2), g()]),
        vec![CreatureType::Human, CreatureType::Warrior],
        (2, 2),
        vec![
            LevelBand { min: 1, max: Some(3), power: 4, toughness: 4, keywords: vec![] },
            LevelBand { min: 4, max: None, power: 6, toughness: 6, keywords: vec![Keyword::Trample] },
        ],
    )
}

/// Skywatcher Adept — {U} 1/1, level up {3}. 1-2: 2/2 flying. 3+: 4/2 flying.
pub fn skywatcher_adept() -> CardDefinition {
    leveler(
        "Skywatcher Adept",
        cost(&[u()]),
        cost(&[generic(3)]),
        vec![CreatureType::Merfolk, CreatureType::Wizard],
        (1, 1),
        vec![
            LevelBand { min: 1, max: Some(2), power: 2, toughness: 2, keywords: vec![Keyword::Flying] },
            LevelBand { min: 3, max: None, power: 4, toughness: 2, keywords: vec![Keyword::Flying] },
        ],
    )
}

/// Capenna Express — {3}{G} 6/6 Vehicle, crew 3. Sacrifice a Treasure: it's a creature this turn.
pub fn capenna_express() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        power: 6,
        toughness: 6,
        keywords: vec![Keyword::Crew(3)],
        activated_abilities: vec![ActivatedAbility {
            sac_other_may_be_source: true,
            sac_other_filter: Some((R::HasArtifactSubtype(ArtifactSubtype::Treasure), 1)),
            ..act(ManaCost::default(), Effect::AnimateAsCreature { what: Selector::This, duration: Duration::EndOfTurn })
        }],
        ..permanent("Capenna Express", cost(&[generic(3), g()]), CardType::Artifact)
    }
}

/// Etherwrought Page — {1}{W}{U}{B} artifact. Your upkeep: gain 2, surveil 1, or each opponent loses 1.
pub fn etherwrought_page() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![step(
            TurnStep::Upkeep,
            EventScope::YourControl,
            Effect::ChooseMode(vec![
                gain(2),
                Effect::Surveil { who: PlayerRef::You, amount: Value::ONE },
                Effect::LoseLife { who: opponents(), amount: Value::ONE },
            ]),
        )],
        ..permanent("Etherwrought Page", cost(&[generic(1), w(), u(), b()]), CardType::Artifact)
    }
}

/// Steelclaw Lance — {B}{R} Equipment: +2/+2. Equip Knight {1}, equip {3}.
pub fn steelclaw_lance() -> CardDefinition {
    CardDefinition {
        equip_filtered_cost: Some((creature_of(CreatureType::Knight), cost(&[generic(1)]))),
        ..equipment(
            "Steelclaw Lance",
            cost(&[b(), r()]),
            cost(&[generic(3)]),
            EquipBonus { power: 2, toughness: 2, ..Default::default() },
        )
    }
}

/// Pine Walker — {3}{G}{G} 5/5, morph {4}{G}. A creature you control turned face up untaps.
pub fn pine_walker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Morph(cost(&[generic(4), g()]))],
        triggered_abilities: vec![filtered(
            TriggeredAbility {
                event: EventSpec::new(EventKind::TurnedFaceUp, EventScope::YourControl),
                effect: Effect::Untap { what: Selector::TriggerSource, up_to: None },
            },
            Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::Creature },
        )],
        ..creature("Pine Walker", cost(&[generic(3), g(), g()]), vec![CreatureType::Elemental], 5, 5)
    }
}

/// Supreme Exemplar — {6}{U} 10/10 flier, champion an Elemental.
pub fn supreme_exemplar() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::Champion { filter: creature_of(CreatureType::Elemental) })],
        ..creature("Supreme Exemplar", cost(&[generic(6), u()]), vec![CreatureType::Elemental], 10, 10)
    }
}

/// Ecstatic Electromancer — {1}{U/R}{U/R} 2/3 prowess. Enters or attacks: you may loot.
pub fn ecstatic_electromancer() -> CardDefinition {
    let loot = || Effect::MayDiscard {
        description: "Discard a card to draw a card?".into(),
        count: Value::ONE,
        then: Box::new(draw(1)),
        else_: None,
    };
    CardDefinition {
        keywords: vec![Keyword::Prowess],
        triggered_abilities: vec![etb(loot()), on_attack(loot())],
        ..creature(
            "Ecstatic Electromancer",
            cost(&[generic(1), hybrid(Color::Blue, Color::Red), hybrid(Color::Blue, Color::Red)]),
            vec![CreatureType::Goblin, CreatureType::Wizard],
            2,
            3,
        )
    }
}

fn drain_target(n: i32) -> Effect {
    Effect::Seq(vec![
        Effect::LoseLife { who: target_filtered(R::OpponentPlayer), amount: Value::Const(n) },
        gain(n),
    ])
}

/// Qarsi Sadist — {1}{B} 1/3 exploit: target opponent loses 2 and you gain 2.
pub fn qarsi_sadist() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![exploit(drain_target(2))],
        ..creature("Qarsi Sadist", cost(&[generic(1), b()]), vec![CreatureType::Human, CreatureType::Cleric], 1, 3)
    }
}

fn bounce_yours(filter: R, count: i32, up_to: bool) -> Effect {
    Effect::MoveChosen {
        from: each(yours(filter)),
        filter: None,
        count: Value::Const(count),
        up_to,
        to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
    }
}

/// Storm Sculptor — {3}{U} 3/2 unblockable. ETB: return a creature you control to hand.
pub fn storm_sculptor() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Unblockable],
        triggered_abilities: vec![etb(bounce_yours(R::Creature, 1, false))],
        ..creature("Storm Sculptor", cost(&[generic(3), u()]), vec![CreatureType::Merfolk, CreatureType::Wizard], 3, 2)
    }
}

/// Salvage Scuttler — {4}{U} 4/4. Attacks: return an artifact you control to hand.
pub fn salvage_scuttler() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(bounce_yours(R::Artifact, 1, false))],
        ..creature("Salvage Scuttler", cost(&[generic(4), u()]), vec![CreatureType::Crab], 4, 4)
    }
}

/// Kazandu Stomper — {5}{G} 6/5 trample. ETB: return up to two lands you control to hand.
pub fn kazandu_stomper() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![etb(bounce_yours(R::Land, 2, true))],
        ..creature("Kazandu Stomper", cost(&[generic(5), g()]), vec![CreatureType::Beast], 6, 5)
    }
}

/// Wicker Warcrawler — {5} 6/6 artifact creature. Attacks or blocks: a -1/-1 counter on it at end of combat.
pub fn wicker_warcrawler() -> CardDefinition {
    let wear = Effect::AtEndOfCombat {
        body: Box::new(Effect::AddCounter { what: Selector::This, kind: CounterType::MinusOneMinusOne, amount: Value::ONE }),
    };
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: blocks_too(wear),
        ..creature("Wicker Warcrawler", cost(&[generic(5)]), vec![CreatureType::Scarecrow], 6, 6)
    }
}

/// Hardened Berserker — {2}{R} 3/2. Attacks: the next spell you cast this turn costs {1} less.
pub fn hardened_berserker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::GrantNextSpellDiscountThisTurn { amount: Value::ONE })],
        ..creature("Hardened Berserker", cost(&[generic(2), r()]), vec![CreatureType::Human, CreatureType::Berserker], 3, 2)
    }
}

fn host_tapped(effect: Effect) -> TriggeredAbility {
    TriggeredAbility { event: EventSpec::new(EventKind::Tapped, EventScope::EnchantedBySource), effect }
}

fn host_controller() -> PlayerRef {
    PlayerRef::ControllerOf(Arc::new(enchanted()))
}

/// Seizures — {1}{B} Aura. The creature becoming tapped deals its controller 3 unless they pay {3}.
pub fn seizures() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![host_tapped(Effect::UnlessPlayerPays {
            who: host_controller(),
            cost: WardCost::Mana(cost(&[generic(3)])),
            then: Box::new(deal(Selector::Player(host_controller()), Value::Const(3))),
            if_paid: None,
        })],
        ..aura("Seizures", cost(&[generic(1), b()]), R::Creature, EquipBonus::default())
    }
}

/// Psychic Venom — {1}{U} Aura on a land; it becoming tapped deals 2 to its controller.
pub fn psychic_venom() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![host_tapped(deal(Selector::Player(host_controller()), Value::Const(2)))],
        ..aura("Psychic Venom", cost(&[generic(1), u()]), R::Land, EquipBonus::default())
    }
}

/// Djinn of the Fountain — {4}{U}{U} 4/4 flier. Casting an instant or sorcery: +1/+1, blink until the end step, or scry 1.
pub fn djinn_of_the_fountain() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![cast_trigger(
            instant_or_sorcery(),
            Effect::ChooseMode(vec![
                pump(Selector::This, 1, 1),
                Effect::ExileReturnToOwnerNextEndStep { what: Selector::This, tapped: false },
                Effect::Scry { who: PlayerRef::You, amount: Value::ONE },
            ]),
        )],
        ..creature("Djinn of the Fountain", cost(&[generic(4), u(), u()]), vec![CreatureType::Djinn], 4, 4)
    }
}

/// Wall of Forgotten Pharaohs — {2} 0/4 defender. {T}: 1 damage to target player or walker, with a Desert in play or graveyard.
pub fn wall_of_forgotten_pharaohs() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            condition: Some(Predicate::Any(vec![
                Predicate::SelectorExists(each(yours(R::HasLandType(LandType::Desert)))),
                Predicate::SelectorExists(Selector::CardsInZone {
                    who: PlayerRef::You,
                    zone: Zone::Graveyard,
                    filter: R::HasLandType(LandType::Desert),
                }),
            ])),
            ..act(ManaCost::default(), deal(target_filtered(R::Player.or(R::Planeswalker)), Value::ONE))
        }],
        ..creature("Wall of Forgotten Pharaohs", cost(&[generic(2)]), vec![CreatureType::Wall], 0, 4)
    }
}

/// Wildwood Escort — {4}{G} 3/3. ETB: return a creature or battle card from your graveyard to hand. Exiled if it would die.
pub fn wildwood_escort() -> CardDefinition {
    CardDefinition {
        dies_to_exile: true,
        triggered_abilities: vec![etb(to_hand(target_filtered(
            R::Creature.or(R::HasCardType(CardType::Battle)).from_your_graveyard(),
        )))],
        ..creature("Wildwood Escort", cost(&[generic(4), g()]), vec![CreatureType::Elf, CreatureType::Warrior], 3, 3)
    }
}

/// Blightspeaker — {1}{B} 1/1 Rebel. {T}: target player loses 1. {4}, {T}: recruit a Rebel of mana value 3 or less.
pub fn blightspeaker() -> CardDefinition {
    let tapping = |mana, effect| ActivatedAbility { tap_cost: true, ..act(mana, effect) };
    CardDefinition {
        activated_abilities: vec![
            tapping(ManaCost::default(), Effect::LoseLife { who: target_filtered(R::Player), amount: Value::ONE }),
            tapping(
                cost(&[generic(4)]),
                Effect::Search {
                    who: PlayerRef::You,
                    filter: R::PermanentCard.and(creature_of(CreatureType::Rebel)).and(R::ManaValueAtMost(3)),
                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                },
            ),
        ],
        ..creature(
            "Blightspeaker",
            cost(&[generic(1), b()]),
            vec![CreatureType::Human, CreatureType::Rebel, CreatureType::Cleric],
            1,
            1,
        )
    }
}

/// Soul Parry — {1}{W} instant. Prevent all damage one or two target creatures would deal this turn.
pub fn soul_parry() -> CardDefinition {
    card(
        "Soul Parry",
        cost(&[generic(1), w()]),
        CardType::Instant,
        Effect::ApplyToTargets {
            max_targets: 2,
            min_targets: 1,
            filter: R::Creature,
            effect: Box::new(Effect::PreventAllDamageByTargetThisTurn { target: Selector::Target(0) }),
        },
    )
}

/// Guardians of Oboro — {2}{U} 3/4 defender. Modified creatures you control attack as though they didn't have defender.
pub fn guardians_of_oboro() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender],
        static_abilities: ab(
            "Modified creatures you control can attack as though they didn't have defender.",
            StaticEffect::GrantStaticAbility {
                filter: yours(R::Creature.and(R::IsModified)),
                ability: Box::new(static_ab(
                    "This creature can attack as though it didn't have defender.",
                    StaticEffect::CanAttackIgnoringDefenderWhile { condition: Predicate::True },
                )),
            },
        ),
        ..creature("Guardians of Oboro", cost(&[generic(2), u()]), vec![CreatureType::Moonfolk, CreatureType::Samurai], 3, 4)
    }
}

/// Iron League Steed — {4} 2/2 haste artifact creature, fabricate 1.
pub fn iron_league_steed() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![fabricate(1)],
        ..creature("Iron League Steed", cost(&[generic(4)]), vec![CreatureType::Construct], 2, 2)
    }
}

/// Unholy Hunger — {3}{B}{B} instant. Destroy target creature. Spell mastery — gain 2.
pub fn unholy_hunger() -> CardDefinition {
    card(
        "Unholy Hunger",
        cost(&[generic(3), b(), b()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Destroy { what: target_filtered(R::Creature) },
            when(spell_mastery_gate(), gain(2)),
        ]),
    )
}

/// Legion Guildmage — {R}{W} 2/2. {5}{R}, {T}: 3 damage to each opponent. {2}{W}, {T}: tap another target creature.
pub fn legion_guildmage() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility { tap_cost: true, ..act(cost(&[generic(5), r()]), deal(opponents(), Value::Const(3))) },
            ActivatedAbility {
                tap_cost: true,
                ..act(
                    cost(&[generic(2), w()]),
                    Effect::Tap { what: target_filtered(R::Creature.and(R::OtherThanSource)) },
                )
            },
        ],
        ..creature("Legion Guildmage", cost(&[r(), w()]), vec![CreatureType::Human, CreatureType::Wizard], 2, 2)
    }
}

/// Vraska's Stoneglare — {4}{B}{G} sorcery. Destroy target creature, gain its toughness; you may fetch Vraska, Regal Gorgon.
pub fn vraskas_stoneglare() -> CardDefinition {
    card(
        "Vraska's Stoneglare",
        cost(&[generic(4), b(), g()]),
        CardType::Sorcery,
        // Life first: it reads the toughness of a creature that is still there; the order is unobservable (CR 608.2).
        Effect::Seq(vec![
            Effect::GainLife {
                who: Selector::You,
                amount: Value::ToughnessOf(Arc::new(target_filtered(R::Creature))),
            },
            Effect::Destroy { what: Selector::Target(0) },
            may("Search for Vraska, Regal Gorgon?", library_or_graveyard("Vraska, Regal Gorgon")),
        ]),
    )
}

/// Grasping Current — {4}{U} sorcery. Return up to two target creatures to hand; fetch Jace, Ingenious Mind-Mage.
pub fn grasping_current() -> CardDefinition {
    card(
        "Grasping Current",
        cost(&[generic(4), u()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            up_to(2, R::Creature, to_hand(Selector::Target(0))),
            library_or_graveyard("Jace, Ingenious Mind-Mage"),
        ]),
    )
}

/// Sadistic Skymarcher — {2}{B} 2/2 flying, lifelink; reveal a Vampire card or pay {1} to cast it.
pub fn sadistic_skymarcher() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::RevealFromHandOrPay {
            filter: creature_of(CreatureType::Vampire),
            pay: 1,
        }],
        keywords: vec![Keyword::Flying, Keyword::Lifelink],
        ..creature("Sadistic Skymarcher", cost(&[generic(2), b()]), vec![CreatureType::Vampire, CreatureType::Soldier], 2, 2)
    }
}

/// Pride of Conquerors — {1}{W} instant, ascend. Your creatures get +1/+1, or +2/+2 with the city's blessing.
pub fn pride_of_conquerors() -> CardDefinition {
    let team = |n| pump(each(yours(R::Creature)), n, n);
    card(
        "Pride of Conquerors",
        cost(&[generic(1), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            Effect::Ascend { who: PlayerRef::You },
            Effect::If {
                cond: Predicate::HasCityBlessing { who: PlayerRef::You },
                then: Box::new(team(2)),
                else_: Box::new(team(1)),
            },
        ]),
    )
}

/// Ixalan's Binding — {3}{W} enchantment. Exile an opponent's nonland permanent until this leaves; opponents can't cast its name.
pub fn ixalans_binding() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ExileUntilSourceLeaves {
            what: opposing(R::Permanent.and(R::Nonland)),
            return_to: ExileReturnZone::Battlefield,
        })],
        static_abilities: ab(
            "Your opponents can't cast spells with the same name as the exiled card.",
            StaticEffect::OpponentsCantCastNamesExiledWithSource,
        ),
        ..permanent("Ixalan's Binding", cost(&[generic(3), w()]), CardType::Enchantment)
    }
}

/// Hecatomb — {1}{B}{B} enchantment. ETB: sacrificed unless you sacrifice four creatures. Tap a Swamp: 1 damage to any target.
pub fn hecatomb() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::SacrificeSourceUnlessSacrifice { filter: R::Creature, count: 4 })],
        activated_abilities: vec![ActivatedAbility {
            tap_other_filter: Some(R::Land.and(R::HasLandType(LandType::Swamp))),
            ..act(ManaCost::default(), deal(target_any(), Value::ONE))
        }],
        ..permanent("Hecatomb", cost(&[generic(1), b(), b()]), CardType::Enchantment)
    }
}

/// Marshaling Cry — {1}{W}{W} sorcery, cycling {2}, flashback {3}{W}. Your creatures get +1/+1 and vigilance.
pub fn marshaling_cry() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2)])), Keyword::Flashback(cost(&[generic(3), w()]))],
        ..card(
            "Marshaling Cry",
            cost(&[generic(1), w(), w()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                pump(each(yours(R::Creature)), 1, 1),
                grant_eot(each(yours(R::Creature)), Keyword::Vigilance),
            ]),
        )
    }
}

/// Faceless Devourer — {2}{B} 2/1 shadow. ETB: exile another target creature with shadow. Leaves: return it.
pub fn faceless_devourer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Shadow],
        static_abilities: ab(
            "The exiled card returns by this permanent's own leave trigger.",
            StaticEffect::ExileReturnIsLeaveTrigger,
        ),
        triggered_abilities: vec![etb(Effect::ExileUntilSourceLeaves {
            what: target_filtered(R::Creature.and(R::HasKeyword(Keyword::Shadow)).and(R::OtherThanSource)),
            return_to: ExileReturnZone::Battlefield,
        })],
        ..creature(
            "Faceless Devourer",
            cost(&[generic(2), b()]),
            vec![CreatureType::Nightmare, CreatureType::Horror],
            2,
            1,
        )
    }
}

/// Rampaging Monument — {4} 0/0 trampling artifact creature with three +1/+1 counters; multicolored spells add one.
pub fn rampaging_monument() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Trample],
        enters_with_counters: enters_with(CounterType::PlusOnePlusOne, Value::Const(3)),
        triggered_abilities: vec![cast_trigger(R::Multicolored, counters(Selector::This, 1))],
        ..creature("Rampaging Monument", cost(&[generic(4)]), vec![CreatureType::Cleric], 0, 0)
    }
}

/// Rain of Daggers — {4}{B}{B} sorcery. Destroy target opponent's creatures; lose 2 life for each.
pub fn rain_of_daggers() -> CardDefinition {
    card(
        "Rain of Daggers",
        cost(&[generic(4), b(), b()]),
        CardType::Sorcery,
        on_target_opponent(Effect::Seq(vec![
            Effect::Destroy { what: Selector::ControlledBy { who: PlayerRef::Target(0), filter: R::Creature } },
            Effect::LoseLife {
                who: Selector::You,
                amount: Value::Times(
                    Arc::new(Value::CreaturesDestroyedThisResolutionControlledBy(PlayerRef::Target(0))),
                    Arc::new(Value::Const(2)),
                ),
            },
        ])),
    )
}

/// Liliana's Defeat — {B} sorcery. Destroy target black creature or planeswalker; a Liliana costs her controller 3 life.
pub fn lilianas_defeat() -> CardDefinition {
    card(
        "Liliana's Defeat",
        cost(&[b()]),
        CardType::Sorcery,
        // The life first: "that permanent" and "her controller" are read while she is still there.
        Effect::Seq(vec![
            when(
                Predicate::EntityMatches {
                    what: Selector::Target(0),
                    filter: R::HasPlaneswalkerType(PlaneswalkerSubtype::Liliana),
                },
                Effect::LoseLife { who: Selector::Player(target_controller()), amount: Value::Const(3) },
            ),
            Effect::Destroy { what: target_filtered(creature_or_walker().and(R::HasColor(Color::Black))) },
        ]),
    )
}

/// Elvish Scout — {G} 1/1. {G}, {T}: untap your target attacker; no combat damage to or by it this turn.
pub fn elvish_scout() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[g()]),
                Effect::Seq(vec![
                    Effect::Untap { what: target_filtered(yours(R::Creature.and(R::IsAttacking))), up_to: None },
                    Effect::PreventAllCombatDamageInvolving { target: Selector::Target(0), this_combat: false },
                ]),
            )
        }],
        ..creature("Elvish Scout", cost(&[g()]), vec![CreatureType::Elf, CreatureType::Scout], 1, 1)
    }
}

/// Sumala Woodshaper — {2}{G}{W} 2/1. ETB: of your top four, a creature or enchantment card to hand.
pub fn sumala_woodshaper() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::LookPickToHand(Box::new(LookPick {
            who: PlayerRef::You,
            count: Value::Const(4),
            pick_filter: Some(R::Creature.or(R::Enchantment)),
            optional: true,
            rest_bottom_random: true,
            ..Default::default()
        })))],
        ..creature("Sumala Woodshaper", cost(&[generic(2), g(), w()]), vec![CreatureType::Elf, CreatureType::Druid], 2, 1)
    }
}

/// Heroic Charge — {2}{W}{W} instant, kicker {1}{R}. Your creatures get +2/+1, and trample if kicked.
pub fn heroic_charge() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(1), r()]))],
        ..card(
            "Heroic Charge",
            cost(&[generic(2), w(), w()]),
            CardType::Instant,
            Effect::Seq(vec![
                pump(each(yours(R::Creature)), 2, 1),
                when(Predicate::SpellWasKicked, grant_eot(each(yours(R::Creature)), Keyword::Trample)),
            ]),
        )
    }
}

/// Unraveling Mummy — {1}{W}{B} 2/3. Target attacking Zombie gains lifelink ({1}{W}) or deathtouch ({1}{B}).
pub fn unraveling_mummy() -> CardDefinition {
    let wrap = |mana, keyword| {
        act(mana, grant_eot(target_filtered(creature_of(CreatureType::Zombie).and(R::IsAttacking)), keyword))
    };
    CardDefinition {
        activated_abilities: vec![
            wrap(cost(&[generic(1), w()]), Keyword::Lifelink),
            wrap(cost(&[generic(1), b()]), Keyword::Deathtouch),
        ],
        ..creature("Unraveling Mummy", cost(&[generic(1), w(), b()]), vec![CreatureType::Zombie], 2, 3)
    }
}

/// Fendeep Summoner — {4}{B} 3/5. {T}: up to two target Swamps are also 3/5 Treefolk Warriors this turn.
pub fn fendeep_summoner() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                ManaCost::default(),
                up_to(
                    2,
                    R::Land.and(R::HasLandType(LandType::Swamp)),
                    Effect::BecomeCreature {
                        what: Selector::Target(0),
                        power: Value::Const(3),
                        toughness: Value::Const(5),
                        creature_types: vec![CreatureType::Treefolk, CreatureType::Warrior],
                        keywords: vec![],
                        duration: Duration::EndOfTurn,
                    },
                ),
            )
        }],
        ..creature("Fendeep Summoner", cost(&[generic(4), b()]), vec![CreatureType::Treefolk, CreatureType::Shaman], 3, 5)
    }
}

/// Zhalfirin Lancer — {2}{W} 3/3. Another Knight you control entering: +1/+1 and vigilance this turn.
pub fn zhalfirin_lancer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![grow_enters(
            creature_of(CreatureType::Knight).and(R::OtherThanSource),
            Effect::Seq(vec![pump(Selector::This, 1, 1), grant_eot(Selector::This, Keyword::Vigilance)]),
        )],
        ..creature("Zhalfirin Lancer", cost(&[generic(2), w()]), vec![CreatureType::Human, CreatureType::Knight], 3, 3)
    }
}

/// Crackleburr — {1}{U/R}{U/R} 2/2. Tap two red creatures: 3 damage to any target. Untap two blue ones: bounce a creature.
pub fn crackleburr() -> CardDefinition {
    let ur = || hybrid(Color::Blue, Color::Red);
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                tap_others_cost: Some((R::Creature.and(R::HasColor(Color::Red)), 2)),
                ..act(cost(&[ur(), ur()]), deal(target_any(), Value::Const(3)))
            },
            ActivatedAbility {
                untap_self_cost: true,
                untap_others_cost: Some((R::Creature.and(R::HasColor(Color::Blue)), 2)),
                ..act(cost(&[ur(), ur()]), to_hand(target_filtered(R::Creature)))
            },
        ],
        ..creature("Crackleburr", cost(&[generic(1), ur(), ur()]), vec![CreatureType::Elemental], 2, 2)
    }
}

/// Strength of the Coalition — {G} instant, kicker {2}{W}. +2/+2 to your target creature; kicked, a counter on each of yours.
pub fn strength_of_the_coalition() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(2), w()]))],
        ..card(
            "Strength of the Coalition",
            cost(&[g()]),
            CardType::Instant,
            Effect::Seq(vec![
                pump(target_filtered(yours(R::Creature)), 2, 2),
                when(Predicate::SpellWasKicked, counters(each(yours(R::Creature)), 1)),
            ]),
        )
    }
}

/// Caligo Skin-Witch — {1}{B} 1/3, kicker {3}{B}. Kicked ETB: each opponent discards two.
pub fn caligo_skin_witch() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(3), b()]))],
        triggered_abilities: vec![filtered(
            etb(Effect::Discard { who: opponents(), amount: Value::Const(2), random: false }),
            Predicate::SpellWasKicked,
        )],
        ..creature("Caligo Skin-Witch", cost(&[generic(1), b()]), vec![CreatureType::Human, CreatureType::Wizard], 1, 3)
    }
}

/// Bant Sureblade — {G/U}{W} 2/1; +1/+1 and first strike beside another multicolored permanent.
pub fn bant_sureblade() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "As long as you control another multicolored permanent, this creature gets +1/+1 and has first strike.",
            StaticEffect::PumpSelfIf {
                condition: Predicate::SelectorExists(each(yours(R::Multicolored.and(R::OtherThanSource)))),
                power: 1,
                toughness: 1,
                keywords: vec![Keyword::FirstStrike],
            },
        ),
        ..creature(
            "Bant Sureblade",
            cost(&[hybrid(Color::Green, Color::Blue), w()]),
            vec![CreatureType::Human, CreatureType::Soldier],
            2,
            1,
        )
    }
}

/// Aetherflame Wall — {1}{R} 0/4 defender that blocks shadow. {R}: +1/+0.
pub fn aetherflame_wall() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Defender, Keyword::CanBlockShadow],
        activated_abilities: vec![pumps(cost(&[r()]), 1, 0)],
        ..creature("Aetherflame Wall", cost(&[generic(1), r()]), vec![CreatureType::Wall], 0, 4)
    }
}

/// Woodland Guidance — {3}{G} sorcery. Regrow a card; clash, and a win untaps your Forests. Exile this.
pub fn woodland_guidance() -> CardDefinition {
    CardDefinition {
        exile_on_resolve: true,
        ..card(
            "Woodland Guidance",
            cost(&[generic(3), g()]),
            CardType::Sorcery,
            Effect::Seq(vec![
                to_hand(target_filtered(R::Any.from_your_graveyard())),
                Effect::ClashWithOpponent {
                    on_win: Box::new(Effect::Untap {
                        what: each(yours(R::Land.and(R::HasLandType(LandType::Forest)))),
                        up_to: None,
                    }),
                    on_lose: None,
                    with: None,
                },
            ]),
        )
    }
}

/// Lay Bare — {2}{U}{U} instant. Counter target spell; look at its controller's hand.
pub fn lay_bare() -> CardDefinition {
    card(
        "Lay Bare",
        cost(&[generic(2), u(), u()]),
        CardType::Instant,
        // Looked at first: the spell still has a controller to name.
        Effect::Seq(vec![
            Effect::LookAtHand { who: Selector::Player(target_controller()) },
            Effect::CounterSpell { what: target_filtered(R::IsSpellOnStack) },
        ]),
    )
}

/// Extricator of Sin // Extricator of Flesh — {2}{W} 0/3. ETB: sacrifice a permanent for a 3/2 Eldrazi Horror. Delirium: transform.
pub fn extricator_of_sin() -> CardDefinition {
    let horror = || {
        mint(
            Value::ONE,
            token("Eldrazi Horror", 3, 2, vec![], vec![CreatureType::Eldrazi, CreatureType::Horror]),
        )
    };
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::MaySacrifice {
                description: "Sacrifice another permanent for a 3/2 Eldrazi Horror?".into(),
                filter: R::OtherThanSource,
                count: Value::ONE,
                then: Box::new(horror()),
                else_: None,
            }),
            filtered(
                step(TurnStep::Upkeep, EventScope::YourControl, Effect::Transform { what: Selector::This }),
                Predicate::DeliriumActive { who: PlayerRef::You },
            ),
        ],
        back_face: Some(Box::new(CardDefinition {
            static_abilities: ab(
                "Eldrazi you control have vigilance.",
                StaticEffect::GrantKeyword {
                    applies_to: each(yours(creature_of(CreatureType::Eldrazi))),
                    keyword: Keyword::Vigilance,
                },
            ),
            activated_abilities: vec![ActivatedAbility {
                tap_cost: true,
                sac_other_filter: Some((R::Creature.and(creature_of(CreatureType::Eldrazi).negate()), 1)),
                ..act(cost(&[generic(2)]), horror())
            }],
            ..back("Extricator of Flesh", vec![], vec![CreatureType::Eldrazi, CreatureType::Horror], 3, 5)
        })),
        ..creature("Extricator of Sin", cost(&[generic(2), w()]), vec![CreatureType::Human, CreatureType::Cleric], 0, 3)
    }
}
