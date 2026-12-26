//! EDHREC-ranked Commander cards no list had yet (ranks 25,600-27,900).
//! Tests in `tests/recent_b/cmdr_dec22_ya.rs`.

use std::sync::Arc;

use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType, EnchantmentSubtype, EquipBonus, EventKind,
    EventScope, EventSpec, Keyword, LevelBand, SelectionRequirement as R, Selector, StaticAbility, Subtypes,
    TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{
    blocked_by_each, boast, etb, exalted, on_dies, on_target_opponent, recheck_filter, renown, target_any,
    target_filtered,
};
use crate::effect::{
    Duration, Effect, LibraryPosition, LookPick, PlayerRef, Predicate, StaticEffect, Value, ZoneDest, ZoneRef,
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

fn ab(description: &'static str, effect: StaticEffect) -> Vec<StaticAbility> {
    vec![static_ab(description, effect)]
}

fn filtered(mut t: TriggeredAbility, cond: Predicate) -> TriggeredAbility {
    t.event = t.event.with_filter(cond);
    t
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

fn draw(n: i32) -> Effect {
    Effect::Draw {
        who: Selector::You,
        amount: Value::Const(n),
    }
}

fn discard(who: Selector, n: i32, random: bool) -> Effect {
    Effect::Discard {
        who,
        amount: Value::Const(n),
        random,
    }
}

fn counters(what: Selector, n: i32) -> Effect {
    Effect::AddCounter {
        what,
        kind: CounterType::PlusOnePlusOne,
        amount: Value::Const(n),
    }
}

fn may(description: &str, body: Effect) -> Effect {
    Effect::MayDo {
        description: description.into(),
        body: Box::new(body),
    }
}

fn transform() -> Effect {
    Effect::Transform { what: Selector::This }
}

fn tapping(effect: Effect) -> ActivatedAbility {
    ActivatedAbility {
        tap_cost: true,
        effect,
        ..Default::default()
    }
}

fn kind(t: CreatureType) -> R {
    R::HasCreatureType(t)
}

fn flier() -> R {
    R::Creature.and(R::HasKeyword(Keyword::Flying))
}

fn control(f: R) -> Predicate {
    Predicate::SelectorExists(each(yours(f)))
}

fn subject(filter: R) -> Predicate {
    Predicate::EntityMatches {
        what: Selector::TriggerSource,
        filter,
    }
}

fn on_event(event: EventKind, scope: EventScope, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(event, scope),
        effect,
    }
}

fn this_event(event: EventKind, effect: Effect) -> TriggeredAbility {
    on_event(event, EventScope::SelfSource, effect)
}

fn this_controllers(event: EventKind, effect: Effect) -> TriggeredAbility {
    on_event(event, EventScope::YourControl, effect)
}

fn host_event(event: EventKind, effect: Effect) -> TriggeredAbility {
    on_event(event, EventScope::EnchantedBySource, effect)
}

/// `event` on any permanent matching `filter`.
fn another(event: EventKind, filter: R, effect: Effect) -> TriggeredAbility {
    filtered(on_event(event, EventScope::AnyPlayer, effect), subject(filter))
}

fn band(min: u32, max: Option<u32>, power: i32, toughness: i32, keywords: Vec<Keyword>) -> LevelBand {
    LevelBand {
        min,
        max,
        power,
        toughness,
        keywords,
    }
}

fn pump_self_if(condition: Predicate, power: i32, toughness: i32, keywords: Vec<Keyword>) -> StaticEffect {
    StaticEffect::PumpSelfIf {
        condition,
        power,
        toughness,
        keywords,
    }
}

/// "Whenever you cast a kicked spell, …"
fn kicked_spell(effect: Effect) -> TriggeredAbility {
    filtered(
        this_controllers(EventKind::SpellCast, effect),
        Predicate::CastSpellWasKicked,
    )
}

/// Null Champion — {1}{B} 1/1. Level up {3} LEVEL 1-3 4/2 LEVEL 4+ 7/3 {B}: Regenerate it.
pub fn null_champion() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            level_up(cost(&[generic(3)])),
            // Printed inside the LEVEL 4+ band (CR 711.2).
            ActivatedAbility {
                condition: Some(Predicate::SourceHasCountersAtLeast { counter: CounterType::Level, n: 4 }),
                ..act(cost(&[b()]), Effect::Regenerate { what: Selector::This })
            },
        ],
        level_bands: vec![band(1, Some(3), 4, 2, vec![]), band(4, None, 7, 3, vec![])],
        ..creature(
            "Null Champion",
            cost(&[generic(1), b()]),
            vec![CreatureType::Zombie, CreatureType::Warrior],
            1,
            1,
        )
    }
}

/// Outrage Shaman — {3}{R}{R} 2/2. Chroma — When it enters, it deals damage to target creature equal to the number of
/// red mana symbols in the mana costs of permanents you control.
pub fn outrage_shaman() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(deal(
            target_filtered(R::Creature),
            Value::DevotionTo(vec![Color::Red]),
        ))],
        ..creature(
            "Outrage Shaman",
            cost(&[generic(3), r(), r()]),
            vec![CreatureType::Goblin, CreatureType::Shaman],
            2,
            2,
        )
    }
}

/// Sarkhan's Dragonfire — {3}{R}{R} sorcery. this deals 3 damage to any target. Look at the top five cards of your
/// library. You may reveal a red card from among them and put it into your hand. Put the rest on the bottom of …
pub fn sarkhans_dragonfire() -> CardDefinition {
    card(
        "Sarkhan's Dragonfire",
        cost(&[generic(3), r(), r()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            deal(target_any(), Value::Const(3)),
            Effect::LookPickToHand(Box::new(LookPick {
                rest_bottom_random: true,
                who: PlayerRef::You,
                count: Value::Const(5),
                pick_filter: Some(R::HasColor(Color::Red)),
                optional: true,
                ..Default::default()
            })),
        ]),
    )
}

/// Never Happened — {2}{B} sorcery. Target opponent reveals their hand. You choose a nonland card from that player's
/// graveyard or hand and exile it.
pub fn never_happened() -> CardDefinition {
    card(
        "Never Happened",
        cost(&[generic(2), b()]),
        CardType::Sorcery,
        on_target_opponent(Effect::ExileChosenFromHandOrGraveyard {
            who: PlayerRef::Target(0),
            filter: R::Nonland,
        }),
    )
}

/// Tooth Collector — {2}{B} 3/2. When it enters, target creature an opponent controls gets -1/-1 until end of turn.
/// Delirium — At the beginning of each opponent's upkeep, if there are four or more card types among cards in …
pub fn tooth_collector() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(pump(opposing(R::Creature), -1, -1)),
            recheck_filter(filtered(
                step(
                    TurnStep::Upkeep,
                    EventScope::OpponentControl,
                    pump(target_filtered(R::Creature.and(R::ControlledByActivePlayer)), -1, -1),
                ),
                Predicate::DeliriumActive { who: PlayerRef::You },
            )),
        ],
        ..creature(
            "Tooth Collector",
            cost(&[generic(2), b()]),
            vec![CreatureType::Human, CreatureType::Rogue],
            3,
            2,
        )
    }
}

/// Skyclave Aerialist — {1}{U} 2/1. Flying {4}{G/P}: Transform it. Activate only as a sorcery.
pub fn skyclave_aerialist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            ..act(cost(&[generic(4), phyrexian(Color::Green)]), transform())
        }],
        back_face: Some(Box::new(CardDefinition {
            color_indicator: vec![Color::Green, Color::Blue],
            keywords: vec![Keyword::Flying],
            triggered_abilities: vec![this_event(
                EventKind::Transformed,
                Effect::RevealTopLandToBattlefieldElseHand {
                    who: PlayerRef::You,
                    tapped: false,
                    nonland_stays: false, look: true,
                    may: true,
                },
            )],
            ..creature(
                "Skyclave Invader",
                cost(&[]),
                vec![CreatureType::Phyrexian, CreatureType::Merfolk, CreatureType::Scout],
                2,
                4,
            )
        })),
        ..creature(
            "Skyclave Aerialist",
            cost(&[generic(1), u()]),
            vec![CreatureType::Merfolk, CreatureType::Scout],
            2,
            1,
        )
    }
}

/// Moodmark Painter — {2}{B}{B} 2/3. Undergrowth — When it enters, target creature gains menace and gets +X/+0 until
/// end of turn, where X is the number of creature cards in your graveyard.
pub fn moodmark_painter() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::Seq(vec![
            grant_eot(target_filtered(R::Creature), Keyword::Menace),
            Effect::PumpPT {
                what: Selector::Target(0),
                power: Value::CardsInGraveyardMatching {
                    who: PlayerRef::You,
                    filter: R::Creature,
                },
                toughness: Value::ZERO,
                duration: Duration::EndOfTurn,
            },
        ]))],
        ..creature(
            "Moodmark Painter",
            cost(&[generic(2), b(), b()]),
            vec![CreatureType::Human, CreatureType::Shaman],
            2,
            3,
        )
    }
}

/// Expedition Diviner — {3}{U} 3/2. Flying As long as you control another Wizard, it has "When it dies, draw a card."
pub fn expedition_diviner() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![filtered(
            on_dies(draw(1)),
            Predicate::ControlledAsItLeft { filter: kind(CreatureType::Wizard) },
        )],
        ..creature(
            "Expedition Diviner",
            cost(&[generic(3), u()]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            3,
            2,
        )
    }
}

/// Arenson's Aura — {2}{W} enchantment. {W}, Sacrifice an enchantment: Destroy target enchantment. {3}{U}{U}: Counter
/// target enchantment spell.
pub fn arensons_aura() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                sac_other_may_be_source: true,
                sac_other_filter: Some((R::Enchantment, 1)),
                ..act(
                    cost(&[w()]),
                    Effect::Destroy {
                        what: target_filtered(R::Enchantment),
                    },
                )
            },
            act(
                cost(&[generic(3), u(), u()]),
                Effect::CounterSpell {
                    what: target_filtered(R::IsSpellOnStack.and(R::Enchantment)),
                },
            ),
        ],
        ..permanent("Arenson's Aura", cost(&[generic(2), w()]), CardType::Enchantment)
    }
}

/// Pyrrhic Revival — {3}{W/B}{W/B}{W/B} sorcery. Each player returns each creature card from their graveyard to the
/// battlefield with an additional -1/-1 counter on it.
pub fn pyrrhic_revival() -> CardDefinition {
    card(
        "Pyrrhic Revival",
        cost(&[
            generic(3),
            hybrid(Color::White, Color::Black),
            hybrid(Color::White, Color::Black),
            hybrid(Color::White, Color::Black),
        ]),
        CardType::Sorcery,
        Effect::Seq(vec![
            Effect::EntryCounterRider {
                filter: R::Creature,
                kind: CounterType::MinusOneMinusOne,
                amount: Value::ONE,
            },
            Effect::Move {
                what: Selector::EachMatching {
                    zone: ZoneRef::Graveyard(PlayerRef::EachPlayer),
                    filter: R::Creature,
                },
                to: ZoneDest::Battlefield {
                    controller: PlayerRef::OwnerOfMoved,
                    tapped: false,
                },
            },
        ]),
    )
}

/// Quarry Hauler — {3}{G} 4/3. When it enters, for each kind of counter on target permanent, put another counter of
/// that kind on it or remove one from it.
pub fn quarry_hauler() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::AddOrRemoveCounterOfEachKindOn {
            what: target_filtered(R::Permanent),
        })],
        ..creature(
            "Quarry Hauler",
            cost(&[generic(3), g()]),
            vec![CreatureType::Camel],
            4,
            3,
        )
    }
}

/// Thundering Sparkmage — {3}{R} 2/2. When it enters, it deals X damage to target creature or planeswalker, where X
/// is the number of creatures in your party.
pub fn thundering_sparkmage() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(deal(
            target_filtered(R::Creature.or(R::Planeswalker)),
            Value::PartyCount,
        ))],
        ..creature(
            "Thundering Sparkmage",
            cost(&[generic(3), r()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Decision Paralysis — {3}{U} instant. Tap up to two target creatures. Those creatures don't untap during their
/// controller's next untap step.
pub fn decision_paralysis() -> CardDefinition {
    card(
        "Decision Paralysis",
        cost(&[generic(3), u()]),
        CardType::Instant,
        up_to(
            2,
            R::Creature,
            Effect::Seq(vec![
                Effect::Tap {
                    what: Selector::Target(0),
                },
                Effect::SkipNextUntap {
                    what: Selector::Target(0),
                },
            ]),
        ),
    )
}

/// Bant Battlemage — {2}{W} 2/2. {G}, {T}: Target creature gains trample until end of turn. {U}, {T}: Target creature
/// gains flying until end of turn.
pub fn bant_battlemage() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                ..act(cost(&[g()]), grant_eot(target_filtered(R::Creature), Keyword::Trample))
            },
            ActivatedAbility {
                tap_cost: true,
                ..act(cost(&[u()]), grant_eot(target_filtered(R::Creature), Keyword::Flying))
            },
        ],
        ..creature(
            "Bant Battlemage",
            cost(&[generic(2), w()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Rhox Oracle — {4}{G} 4/2. When it enters, draw a card.
pub fn rhox_oracle() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(draw(1))],
        ..creature(
            "Rhox Oracle",
            cost(&[generic(4), g()]),
            vec![CreatureType::Rhino, CreatureType::Monk],
            4,
            2,
        )
    }
}

/// Aerial Engineer — {2}{W}{U} 2/4. As long as you control an artifact, it gets +2/+0 and has flying.
pub fn aerial_engineer() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "As long as you control an artifact, this creature gets +2/+0 and has flying.",
            pump_self_if(control(R::Artifact), 2, 0, vec![Keyword::Flying]),
        ),
        ..creature(
            "Aerial Engineer",
            cost(&[generic(2), w(), u()]),
            vec![CreatureType::Human, CreatureType::Artificer],
            2,
            4,
        )
    }
}

/// Vivid Flying Fish — {1}{U} 1/1. It has flying as long as it's attacking.
pub fn vivid_flying_fish() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "This creature has flying as long as it's attacking.",
            StaticEffect::SelfHasKeywordWhile {
                keyword: Keyword::Flying,
                condition: R::IsAttacking,
            },
        ),
        ..creature(
            "Vivid Flying Fish",
            cost(&[generic(1), u()]),
            vec![CreatureType::Fish, CreatureType::Lizard],
            1,
            1,
        )
    }
}

/// Ore-Scale Guardian — {5}{R}{R} 4/4. This spell costs {1} less to cast for each land card in your graveyard.
/// Flying, haste
pub fn ore_scale_guardian() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Haste],
        static_abilities: ab(
            "This spell costs {1} less to cast for each land card in your graveyard.",
            StaticEffect::SelfCostReducedByValue {
                amount: Value::CardsInGraveyardMatching {
                    who: PlayerRef::You,
                    filter: R::Land,
                },
            },
        ),
        ..creature(
            "Ore-Scale Guardian",
            cost(&[generic(5), r(), r()]),
            vec![CreatureType::Dragon],
            4,
            4,
        )
    }
}

/// Sky-Eel School — {3}{U}{U} 3/3. Flying When it enters, draw a card, then discard a card.
pub fn sky_eel_school() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::Seq(vec![draw(1), discard(Selector::You, 1, false)]))],
        ..creature(
            "Sky-Eel School",
            cost(&[generic(3), u(), u()]),
            vec![CreatureType::Fish],
            3,
            3,
        )
    }
}

/// Exultant Cultist — {2}{U} 2/2. When it dies, draw a card.
pub fn exultant_cultist() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(draw(1))],
        ..creature(
            "Exultant Cultist",
            cost(&[generic(2), u()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            2,
            2,
        )
    }
}

/// Molder Beast — {4}{G} 5/3. Trample Whenever an artifact is put into a graveyard from the battlefield, it gets
/// +2/+0 until end of turn.
pub fn molder_beast() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![another(
            EventKind::PermanentDied,
            R::Artifact,
            pump(Selector::This, 2, 0),
        )],
        ..creature(
            "Molder Beast",
            cost(&[generic(4), g()]),
            vec![CreatureType::Beast],
            5,
            3,
        )
    }
}

/// Goblin Commando — {4}{R} 2/2. When it enters, it deals 2 damage to target creature.
pub fn goblin_commando() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(deal(target_filtered(R::Creature), Value::Const(2)))],
        ..creature(
            "Goblin Commando",
            cost(&[generic(4), r()]),
            vec![CreatureType::Goblin],
            2,
            2,
        )
    }
}

/// Hunt Down — {G} sorcery. Target creature blocks target creature this turn if able.
pub fn hunt_down() -> CardDefinition {
    card(
        "Hunt Down",
        cost(&[g()]),
        CardType::Sorcery,
        Effect::MustBlockTarget {
            blocker: Selector::TargetFiltered {
                slot: 0,
                filter: R::Creature,
            },
            attacker: Selector::TargetFiltered {
                slot: 1,
                filter: R::Creature,
            },
        },
    )
}

/// Sledding Otter-Penguin — {2}{W} 2/3. {3}: Put a +1/+1 counter on it.
pub fn sledding_otter_penguin() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(cost(&[generic(3)]), counters(Selector::This, 1))],
        ..creature(
            "Sledding Otter-Penguin",
            cost(&[generic(2), w()]),
            vec![CreatureType::Otter, CreatureType::Bird],
            2,
            3,
        )
    }
}

/// Axgard Braggart — {3}{W} 3/3. Boast — {1}{W}: Untap it. Put a +1/+1 counter on it.
pub fn axgard_braggart() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![boast(
            cost(&[generic(1), w()]),
            Effect::Seq(vec![
                Effect::Untap {
                    what: Selector::This,
                    up_to: None,
                },
                counters(Selector::This, 1),
            ]),
        )],
        ..creature(
            "Axgard Braggart",
            cost(&[generic(3), w()]),
            vec![CreatureType::Dwarf, CreatureType::Warrior],
            3,
            3,
        )
    }
}

/// Seismic Elemental — {3}{R}{R} 4/4. When it enters, creatures without flying can't block this turn.
pub fn seismic_elemental() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::MatchingCantBlockThisTurn {
            filter: R::Creature.and(R::HasKeyword(Keyword::Flying).negate()),
            live: true,
        })],
        ..creature(
            "Seismic Elemental",
            cost(&[generic(3), r(), r()]),
            vec![CreatureType::Elemental],
            4,
            4,
        )
    }
}

/// Grasp of Phantoms — {3}{U} sorcery. Put target creature on top of its owner's library. Flashback {7}{U}
pub fn grasp_of_phantoms() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flashback(cost(&[generic(7), u()]))],
        ..card(
            "Grasp of Phantoms",
            cost(&[generic(3), u()]),
            CardType::Sorcery,
            Effect::Move {
                what: target_filtered(R::Creature),
                to: ZoneDest::Library {
                    who: PlayerRef::OwnerOfMoved,
                    pos: LibraryPosition::Top,
                },
            },
        )
    }
}

/// Lamplighter of Selhoff — {4}{U} 3/5. When it enters, if you control another Zombie, you may draw a card. If you
/// do, discard a card.
pub fn lamplighter_of_selhoff() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![recheck_filter(filtered(
            etb(may(
                "Draw, then discard?",
                Effect::Seq(vec![draw(1), discard(Selector::You, 1, false)]),
            )),
            control(kind(CreatureType::Zombie).and(R::OtherThanSource)),
        ))],
        ..creature(
            "Lamplighter of Selhoff",
            cost(&[generic(4), u()]),
            vec![CreatureType::Zombie, CreatureType::Horror],
            3,
            5,
        )
    }
}

/// Parasitic Strix — {2}{U} 2/2 artifact. Flying When it enters, if you control a black permanent, target player
/// loses 2 life and you gain 2 life.
pub fn parasitic_strix() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![recheck_filter(filtered(
            etb(Effect::Drain {
                from: target_filtered(R::Player),
                to: Selector::You,
                amount: Value::Const(2),
            }),
            control(R::HasColor(Color::Black)),
        ))],
        ..creature(
            "Parasitic Strix",
            cost(&[generic(2), u()]),
            vec![CreatureType::Bird],
            2,
            2,
        )
    }
}

/// Spell Snip — {2}{U} instant. Counter target spell unless its controller pays {1}. Cycling {2}
pub fn spell_snip() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2)]))],
        ..card(
            "Spell Snip",
            cost(&[generic(2), u()]),
            CardType::Instant,
            Effect::CounterUnlessPaid {
                what: target_filtered(R::IsSpellOnStack),
                mana_cost: cost(&[generic(1)]),
                exile: false,
                extra_generic: None,
                if_paid: None,
            },
        )
    }
}

/// Deadshot Minotaur — {3}{R}{G} 3/4. When it enters, it deals 3 damage to target creature with flying. Cycling {R/G}
pub fn deadshot_minotaur() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[hybrid(Color::Red, Color::Green)]))],
        triggered_abilities: vec![etb(deal(target_filtered(flier()), Value::Const(3)))],
        ..creature(
            "Deadshot Minotaur",
            cost(&[generic(3), r(), g()]),
            vec![CreatureType::Minotaur],
            3,
            4,
        )
    }
}

/// Rabid Bloodsucker — {4}{B} 3/2. Flying When it enters, each player loses 2 life.
pub fn rabid_bloodsucker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::LoseLife {
            who: Selector::Player(PlayerRef::EachPlayer),
            amount: Value::Const(2),
        })],
        ..creature(
            "Rabid Bloodsucker",
            cost(&[generic(4), b()]),
            vec![CreatureType::Vampire],
            3,
            2,
        )
    }
}

/// Goblin Raider — {1}{R} 2/2. It can't block.
pub fn goblin_raider() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBlock],
        ..creature(
            "Goblin Raider",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin, CreatureType::Warrior],
            2,
            2,
        )
    }
}

/// Mental Agony — {3}{B} sorcery. Target player discards two cards and loses 2 life.
pub fn mental_agony() -> CardDefinition {
    card(
        "Mental Agony",
        cost(&[generic(3), b()]),
        CardType::Sorcery,
        Effect::Seq(vec![
            discard(target_filtered(R::Player), 2, false),
            Effect::LoseLife {
                who: Selector::Player(PlayerRef::Target(0)),
                amount: Value::Const(2),
            },
        ]),
    )
}

/// Ominous Sphinx — {3}{U}{U} 4/4. Flying Whenever you cycle or discard a card, target creature an opponent controls
/// gets -2/-0 until end of turn.
pub fn ominous_sphinx() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![this_controllers(
            EventKind::CardDiscarded,
            pump(opposing(R::Creature), -2, 0),
        )],
        ..creature(
            "Ominous Sphinx",
            cost(&[generic(3), u(), u()]),
            vec![CreatureType::Sphinx],
            4,
            4,
        )
    }
}

/// Dwindle — {2}{U} enchantment. Enchant creature It gets -6/-0. When enchanted creature blocks, destroy it.
pub fn dwindle() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![host_event(EventKind::Blocks, Effect::Destroy { what: enchanted() })],
        ..aura(
            "Dwindle",
            cost(&[generic(2), u()]),
            R::Creature,
            EquipBonus {
                power: -6,
                ..Default::default()
            },
        )
    }
}

/// Custodian of the Trove — {3} 2/5 artifact. Defender It enters tapped.
pub fn custodian_of_the_trove() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Defender],
        static_abilities: ab(
            "This creature enters tapped.",
            StaticEffect::EntersTapped {
                applies_to: Selector::This,
            },
        ),
        ..creature(
            "Custodian of the Trove",
            cost(&[generic(3)]),
            vec![CreatureType::Golem],
            2,
            5,
        )
    }
}

/// Venser's Sliver — {5} 3/3 artifact.
pub fn vensers_sliver() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..creature("Venser's Sliver", cost(&[generic(5)]), vec![CreatureType::Sliver], 3, 3)
    }
}

/// Old Ghastbark — {3}{G/W}{G/W} 3/6.
pub fn old_ghastbark() -> CardDefinition {
    creature(
        "Old Ghastbark",
        cost(&[
            generic(3),
            hybrid(Color::Green, Color::White),
            hybrid(Color::Green, Color::White),
        ]),
        vec![CreatureType::Treefolk, CreatureType::Warrior],
        3,
        6,
    )
}

/// Rotting Fensnake — {3}{B} 5/1.
pub fn rotting_fensnake() -> CardDefinition {
    creature(
        "Rotting Fensnake",
        cost(&[generic(3), b()]),
        vec![CreatureType::Zombie, CreatureType::Snake],
        5,
        1,
    )
}

/// Bogstomper — {4}{B}{B} 6/5.
pub fn bogstomper() -> CardDefinition {
    creature(
        "Bogstomper",
        cost(&[generic(4), b(), b()]),
        vec![CreatureType::Beast],
        6,
        5,
    )
}

/// Guardian Lions — {4}{W} 1/6. Vigilance
pub fn guardian_lions() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        ..creature(
            "Guardian Lions",
            cost(&[generic(4), w()]),
            vec![CreatureType::Cat],
            1,
            6,
        )
    }
}

/// Undercity Necrolisk — {3}{B} 3/3. {1}, Sacrifice another creature: Put a +1/+1 counter on it. It gains menace
/// until end of turn. Activate only as a sorcery.
pub fn undercity_necrolisk() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            sac_other_filter: Some((R::Creature.and(R::OtherThanSource), 1)),
            ..act(
                cost(&[generic(1)]),
                Effect::Seq(vec![
                    counters(Selector::This, 1),
                    grant_eot(Selector::This, Keyword::Menace),
                ]),
            )
        }],
        ..creature(
            "Undercity Necrolisk",
            cost(&[generic(3), b()]),
            vec![CreatureType::Zombie, CreatureType::Lizard],
            3,
            3,
        )
    }
}

/// Seeker of Insight — {1}{U} 1/3. {T}: Draw a card, then discard a card. Activate only if you've cast a noncreature
/// spell this turn.
pub fn seeker_of_insight() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            condition: Some(Predicate::NoncreatureSpellsCastThisTurnAtLeast {
                who: PlayerRef::You,
                at_least: Value::ONE,
            }),
            ..tapping(Effect::Seq(vec![draw(1), discard(Selector::You, 1, false)]))
        }],
        ..creature(
            "Seeker of Insight",
            cost(&[generic(1), u()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            1,
            3,
        )
    }
}

/// Dread Rider — {5}{B} 3/7. {1}{B}, {T}, Exile a creature card from your graveyard: Target opponent loses 3 life.
pub fn dread_rider() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            exile_other_filter: Some((R::Creature, 1)),
            ..act(
                cost(&[generic(1), b()]),
                on_target_opponent(Effect::LoseLife {
                    who: Selector::Player(PlayerRef::Target(0)),
                    amount: Value::Const(3),
                }),
            )
        }],
        ..creature(
            "Dread Rider",
            cost(&[generic(5), b()]),
            vec![CreatureType::Spirit, CreatureType::Knight],
            3,
            7,
        )
    }
}

/// Healing Leaves — {G} instant. Choose one — • Target player gains 3 life. • Prevent the next 3 damage that would be
/// dealt to any target this turn.
pub fn healing_leaves() -> CardDefinition {
    card(
        "Healing Leaves",
        cost(&[g()]),
        CardType::Instant,
        Effect::ChooseMode(vec![
            Effect::GainLife {
                who: target_filtered(R::Player),
                amount: Value::Const(3),
            },
            Effect::PreventNextDamage {
                target: target_any(),
                amount: Value::Const(3),
            },
        ]),
    )
}

/// Moldgraf Scavenger — {1}{G} 0/4. Delirium — It gets +3/+0 as long as there are four or more card types among cards
/// in your graveyard.
pub fn moldgraf_scavenger() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "Delirium — This creature gets +3/+0 as long as there are four or more card types among cards in your graveyard.",
            pump_self_if(Predicate::DeliriumActive { who: PlayerRef::You }, 3, 0, vec![]),
        ),
        ..creature(
            "Moldgraf Scavenger",
            cost(&[generic(1), g()]),
            vec![CreatureType::Fungus],
            0,
            4,
        )
    }
}

/// Elgaud Inquisitor — {3}{W} 2/2. Lifelink When it dies, create a 1/1 white Spirit creature token with flying.
pub fn elgaud_inquisitor() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        triggered_abilities: vec![on_dies(mint(
            Value::ONE,
            TokenDefinition {
                keywords: vec![Keyword::Flying],
                ..token("Spirit", 1, 1, vec![Color::White], vec![CreatureType::Spirit])
            },
        ))],
        ..creature(
            "Elgaud Inquisitor",
            cost(&[generic(3), w()]),
            vec![CreatureType::Human, CreatureType::Cleric],
            2,
            2,
        )
    }
}

/// Ezuri's Brigade — {2}{G}{G} 4/4. Metalcraft — As long as you control three or more artifacts, it gets +4/+4 and
/// has trample.
pub fn ezuris_brigade() -> CardDefinition {
    CardDefinition {
        static_abilities: ab(
            "Metalcraft — As long as you control three or more artifacts, this creature gets +4/+4 and has trample.",
            pump_self_if(
                Predicate::SelectorCountAtLeast {
                    sel: each(yours(R::Artifact)),
                    n: Value::Const(3),
                },
                4,
                4,
                vec![Keyword::Trample],
            ),
        ),
        ..creature(
            "Ezuri's Brigade",
            cost(&[generic(2), g(), g()]),
            vec![CreatureType::Elf, CreatureType::Warrior],
            4,
            4,
        )
    }
}

/// Break of Day — {1}{W} instant. Creatures you control get +1/+1 until end of turn. Fateful hour — If you have 5 or
/// less life, those creatures gain indestructible until end of turn.
pub fn break_of_day() -> CardDefinition {
    card(
        "Break of Day",
        cost(&[generic(1), w()]),
        CardType::Instant,
        Effect::Seq(vec![
            pump(each(yours(R::Creature)), 1, 1),
            when(
                Predicate::ValueAtMost(Value::LifeOf(PlayerRef::You), Value::Const(5)),
                grant_eot(each(yours(R::Creature)), Keyword::Indestructible),
            ),
        ]),
    )
}

/// Guardian of Pilgrims — {1}{W} 2/2. When it enters, target creature gets +1/+1 until end of turn.
pub fn guardian_of_pilgrims() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(pump(target_filtered(R::Creature), 1, 1))],
        ..creature(
            "Guardian of Pilgrims",
            cost(&[generic(1), w()]),
            vec![CreatureType::Spirit, CreatureType::Cleric],
            2,
            2,
        )
    }
}

/// Sigiled Behemoth — {4}{G}{W} 5/4. Exalted
pub fn sigiled_behemoth() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![exalted()],
        ..creature(
            "Sigiled Behemoth",
            cost(&[generic(4), g(), w()]),
            vec![CreatureType::Beast],
            5,
            4,
        )
    }
}

/// Drudge Reavers — {3}{B} 2/1. Flash {B}: Regenerate it.
pub fn drudge_reavers() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        activated_abilities: vec![act(cost(&[b()]), Effect::Regenerate { what: Selector::This })],
        ..creature(
            "Drudge Reavers",
            cost(&[generic(3), b()]),
            vec![CreatureType::Skeleton],
            2,
            1,
        )
    }
}

/// Bloodborn Scoundrels — {5}{B} 4/4. Assist When it enters, target opponent loses 2 life and you gain 2 life.
pub fn bloodborn_scoundrels() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Assist],
        triggered_abilities: vec![etb(on_target_opponent(Effect::Drain {
            from: Selector::Player(PlayerRef::Target(0)),
            to: Selector::You,
            amount: Value::Const(2),
        }))],
        ..creature(
            "Bloodborn Scoundrels",
            cost(&[generic(5), b()]),
            vec![CreatureType::Vampire, CreatureType::Rogue],
            4,
            4,
        )
    }
}

/// Vedalken Ghoul — {U}{B} 1/1. Whenever it becomes blocked, defending player loses 4 life.
pub fn vedalken_ghoul() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![this_event(
            EventKind::BecomesBlocked,
            Effect::LoseLife {
                who: Selector::Player(PlayerRef::DefendingPlayer),
                amount: Value::Const(4),
            },
        )],
        ..creature(
            "Vedalken Ghoul",
            cost(&[u(), b()]),
            vec![CreatureType::Vedalken, CreatureType::Zombie],
            1,
            1,
        )
    }
}

/// Lava-Field Overlord — {7}{R}{R} 5/4. Assist Flying When it enters, it deals 4 damage to target creature an
/// opponent controls.
pub fn lava_field_overlord() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Assist, Keyword::Flying],
        triggered_abilities: vec![etb(deal(opposing(R::Creature), Value::Const(4)))],
        ..creature(
            "Lava-Field Overlord",
            cost(&[generic(7), r(), r()]),
            vec![CreatureType::Dragon],
            5,
            4,
        )
    }
}

/// Furtive Analyst — {2}{U} 1/4. Vigilance {2}, {T}: Draw a card, then discard a card.
pub fn furtive_analyst() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        activated_abilities: vec![ActivatedAbility {
            tap_cost: true,
            ..act(
                cost(&[generic(2)]),
                Effect::Seq(vec![draw(1), discard(Selector::You, 1, false)]),
            )
        }],
        ..creature(
            "Furtive Analyst",
            cost(&[generic(2), u()]),
            vec![CreatureType::Human, CreatureType::Wizard],
            1,
            4,
        )
    }
}

/// Acolyte of the Inferno — {2}{R} 3/1. Renown 1 Whenever it becomes blocked by a creature, it deals 2 damage to that
/// creature.
pub fn acolyte_of_the_inferno() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            renown(1),
            blocked_by_each(R::Creature, deal(Selector::TriggerSource, Value::Const(2))),
        ],
        ..creature(
            "Acolyte of the Inferno",
            cost(&[generic(2), r()]),
            vec![CreatureType::Human, CreatureType::Monk],
            3,
            1,
        )
    }
}

/// Merfolk Falconer — {3}{U}{U} 4/4. Flying Whenever you cast a kicked spell, scry 2.
pub fn merfolk_falconer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![kicked_spell(Effect::Scry {
            who: PlayerRef::You,
            amount: Value::Const(2),
        })],
        ..creature(
            "Merfolk Falconer",
            cost(&[generic(3), u(), u()]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            4,
            4,
        )
    }
}

/// Hollowsage — {3}{B} 2/2. Whenever it becomes untapped, you may have target player discard a card.
pub fn hollowsage() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![this_event(
            EventKind::BecomesUntapped,
            may(
                "Target player discards a card?",
                Effect::Discard {
                    who: target_filtered(R::Player),
                    amount: Value::ONE,
                    random: false,
                },
            ),
        )],
        ..creature(
            "Hollowsage",
            cost(&[generic(3), b()]),
            vec![CreatureType::Merfolk, CreatureType::Wizard],
            2,
            2,
        )
    }
}
