//! Magic: The Gathering Arena's own cards, the last of them: the ones that needed a rule of their own, and S to Z. Tests in
//! `tests/recent_b/alchemy_m.rs`.

use super::alchemy_books as books;
use super::alchemy_h::loyalty;
use super::alchemy_h::prepares;
use super::alchemy_kit::*;
use super::cmdr_kit::{
    act, arc, card, creature, discards, dmg, each, filtered, gain, grant_eot, how_many, kind, lose, may,
    mint, n, named, on, on_self, player, pump, put, sac_act, seq, shed, stat, subject, tap_act, target_player, tgt,
    theirs, to_hand, token, up_to, upkeep, when, you_cast, yours,
};
use crate::card::{
    ActivatedAbility, AdditionalCastCost, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C,
    EnchantmentSubtype, EquipBonus, EventKind, EventScope, Keyword, LandType, MayPlayDuration, PlaneswalkerSubtype,
    Predicate, SelectionRequirement as R, StaticAbility, Subtypes, TokenDefinition, WardCost, Zone,
};
use crate::effect::shortcut::{choose_one_then, chosen_one, etb, flurry, impending, on_attack, on_dies, target_any};
use crate::effect::{
    AttackedScope, Conjured, Duration, Effect, ExtraManaKind, GraveyardPlayRider, KeywordAct,
    LoyaltyAbility, ManaPayload, Perpetual, PlayerRef, RevealMissDest, Selector, StaticEffect, Value, VoteOption, ZoneDest,
};
use crate::mana::{Color, ManaCost, SpendRestriction, b, cost, g, generic, hybrid, r, u, w, x};

fn opponents() -> Selector {
    player(PlayerRef::EachOpponent)
}

fn onto_yours() -> ZoneDest {
    onto_battlefield(false)
}

fn add(pool: ManaPayload) -> Effect {
    Effect::AddMana { who: PlayerRef::You, pool }
}

fn walker_or_creature() -> R {
    R::Creature.or(R::Planeswalker)
}

/// "The next [filter] spell you cast costs {less} less to cast."
fn next_costs_less(filter: R, less: Value) -> Effect {
    Effect::NextSpellCosts { who: PlayerRef::You, filter, less }
}

fn walker(
    name: &'static str,
    mana: ManaCost,
    subtype: PlaneswalkerSubtype,
    base_loyalty: u32,
    loyalty_abilities: Vec<LoyaltyAbility>,
) -> CardDefinition {
    CardDefinition {
        base_loyalty,
        subtypes: Subtypes { planeswalker_subtypes: vec![subtype], ..Default::default() },
        loyalty_abilities,
        ..legend(card(name, mana, CardType::Planeswalker, Effect::Noop))
    }
}

/// "… put into your hand from your library, …"
fn off_your_library(filter: R, effect: Effect) -> crate::card::TriggeredAbility {
    filtered(
        on(EventKind::Performed(KeywordAct::PutIntoHandFromLibrary), EventScope::YourControl, effect),
        subject(filter),
    )
}

/// Angel of Eternal Dawn — {2}{W} 2/4 flier. Enters: it's day, and can't become night. Opponents can't cast spells of mana
/// value greater than the turns they've begun.
pub fn angel_of_eternal_dawn() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(Effect::BecomeDay)],
        static_abilities: vec![
            stat("It can't become night.", StaticEffect::CantBecomeNight),
            stat(
                "Your opponents can't cast spells with mana value greater than the number of turns they have begun.",
                StaticEffect::OpponentsCantCastAboveTurnsBegun,
            ),
        ],
        ..creature("Angel of Eternal Dawn", cost(&[generic(2), w()]), vec![C::Angel], 2, 4)
    }
}

/// Awestruck Cygnet — {W} 2/1. Another flier of yours enters: your Awestruck Cygnets intensify. At intensity 3 it's a 4/4
/// flying, vigilant Radiant Swan.
pub fn awestruck_cygnet() -> CardDefinition {
    const SWAN: &str = "Radiant Swan";
    let cygnet = || named("Awestruck Cygnet");
    let grown = |of| Predicate::ValueAtLeast(Value::IntensityOf(arc(of)), n(3));
    let molt = |what: Selector| when(grown(what.clone()), Effect::BecomeNamed { what, name: SWAN });
    let admire = seq(vec![
        intensify(Selector::CardsYouOwn(cygnet()), n(1)),
        Effect::ForEach { selector: each(yours(cygnet())), body: Box::new(molt(Selector::TriggerSource)) },
    ]);
    let has = |keyword| StaticEffect::SelfHasKeywordIf { keyword, condition: grown(Selector::This) };
    CardDefinition {
        as_enters_effect: Some(molt(Selector::This)),
        triggered_abilities: vec![filtered(
            on(EventKind::EntersBattlefield, EventScope::AnotherOfYours, admire),
            Predicate::All(vec![
                subject(R::Creature.and(R::HasKeyword(Keyword::Flying))),
                Predicate::EntityMatches { what: Selector::This, filter: cygnet() },
            ]),
        )],
        static_abilities: vec![
            stat(
                "At intensity 3 it has base power and toughness 4/4.",
                StaticEffect::SetBasePtIf { condition: grown(Selector::This), power: 4, toughness: 4 },
            ),
            stat("At intensity 3 it has flying.", has(Keyword::Flying)),
            stat("At intensity 3 it has vigilance.", has(Keyword::Vigilance)),
        ],
        ..creature("Awestruck Cygnet", cost(&[w()]), vec![C::Bird, C::Scout], 2, 1)
    }
}

/// Blighted Nightmare — {2}{B} Enchantment. Enters: creature cards in your graveyard perpetually get +1/+1. Blight X, return
/// it to hand: return a creature card of mana value X or less.
pub fn blighted_nightmare() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(perpetual_pump(in_graveyard(R::Creature), 1, 1))],
        activated_abilities: vec![ActivatedAbility {
            blight_x: true,
            return_self_cost: true,
            sorcery_speed: true,
            ..act(
                cost(&[]),
                Effect::Move {
                    what: tgt(R::Creature.and(R::InYourGraveyard).and(R::ManaValueAtMostXFromCost)),
                    to: onto_yours(),
                },
            )
        }],
        ..card("Blighted Nightmare", cost(&[generic(2), b()]), CardType::Enchantment, Effect::Noop)
    }
}

/// By Elspeth's Command — {2}{W} Enchantment. Your combat, one not chosen last combat: a Soldier, or a Soldier card in hand,
/// perpetually gets +1/+1 and flying, or vigilance; or a 1/1 Soldier artifact creature.
pub fn by_elspeths_command() -> CardDefinition {
    let soldier = || kind(C::Soldier);
    let rally = |k| Perpetual { pump: Some((n(1), n(1))), keywords: vec![k], ..Default::default() };
    let recruit = TokenDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..token("Soldier", 1, 1, vec![], vec![C::Soldier])
    };
    let modes = vec![
        up_to(1, R::Permanent.and(soldier()), perpetually(Selector::Target(0), rally(Keyword::Flying))),
        choose_in_hand(soldier(), |it| perpetually(it, rally(Keyword::Vigilance))),
        mint(n(1), recruit),
    ];
    CardDefinition {
        triggered_abilities: vec![begin_combat(Effect::ChooseModeNotLastCombat { modes })],
        ..card("By Elspeth's Command", cost(&[generic(2), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Yotian Courier — {U}{R} 2/2 flier. Attacks, one not chosen last combat: a tapped Powerstone, or a nonland card of mana
/// value equal to your Powerstones.
pub fn yotian_courier() -> CardDefinition {
    let stone = TokenDefinition { tapped: true, ..crabomination_base::tokens::powerstone_token() };
    let stones = how_many(yours(R::HasArtifactSubtype(ArtifactSubtype::Powerstone)));
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack(Effect::ChooseModeNotLastCombat {
            modes: vec![mint(n(1), stone), seek_mv(R::Nonland, stones)],
        })],
        ..creature("Yotian Courier", cost(&[u(), r()]), vec![C::Human, C::Artificer], 2, 2)
    }
}

/// Captain Eberhart — {1}{W} 1/2 double strike. Cards you drew this turn cost {1} less to cast; cards your opponents drew
/// this turn cost them {1} more.
pub fn captain_eberhart() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::DoubleStrike],
        as_enters_effect: Some(Effect::WatchHandArrivals),
        static_abilities: vec![
            stat(
                "Spells cast from among cards you drew this turn cost {1} less to cast.",
                StaticEffect::CostReduction { filter: R::DrawnThisTurn, amount: 1 },
            ),
            stat(
                "Spells cast from among cards your opponents drew this turn cost {1} more to cast.",
                StaticEffect::OpponentSpellsCostMore { filter: R::DrawnThisTurn, amount: 1 },
            ),
        ],
        ..legend(creature("Captain Eberhart", cost(&[generic(1), w()]), vec![C::Human, C::Soldier], 1, 2))
    }
}

/// Quicksilver Servitor — {2}{U} 3/3 ward {2}. You cast a card put into your hand this turn: proliferate.
pub fn quicksilver_servitor() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Ward(WardCost::generic(2))],
        as_enters_effect: Some(Effect::WatchHandArrivals),
        triggered_abilities: vec![you_cast(R::PutIntoHandThisTurn, Effect::Proliferate)],
        ..creature("Quicksilver Servitor", cost(&[generic(2), u()]), vec![C::Phyrexian, C::Cleric], 3, 3)
    }
}

/// Chittering Illuminator — {G}{G} 2/2. You may cast it off the top of your library, and, while it's in play, any creature
/// card there.
pub fn chittering_illuminator() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Enchantment, CardType::Creature],
        static_abilities: vec![
            stat(
                "As long as this card is the top card of your library, you may look at it any time and you may cast it.",
                StaticEffect::CastSelfFromLibraryTop,
            ),
            stat(
                "As long as the top card of your library is a creature card, you may look at it any time and you may cast it.",
                StaticEffect::PlayFromLibraryTop { filter: R::Creature },
            ),
        ],
        ..creature("Chittering Illuminator", cost(&[g(), g()]), vec![C::Squirrel, C::Glimmer], 2, 2)
    }
}

/// Cloudsculpt Armorer — {3}{U} 3/3. Enters: a shield counter on an artifact or creature. Counters are removed from a
/// permanent of yours: seek a nonland card.
pub fn cloudsculpt_armorer() -> CardDefinition {
    let polish = once_per_batch(on(
        EventKind::Performed(KeywordAct::CountersRemoved),
        EventScope::YourControl,
        seek(R::Nonland),
    ));
    CardDefinition {
        triggered_abilities: vec![etb(put(tgt(R::Artifact.or(R::Creature)), CounterType::Shield, 1)), polish],
        ..creature("Cloudsculpt Armorer", cost(&[generic(3), u()]), vec![C::Jellyfish, C::Artificer], 3, 3)
    }
}

/// Concert Kaboomist — {1}{R}{R} 4/2 trample, disguise {R}. Enters or is turned up: damage to an opponent for each
/// noncreature spell you've cast since your last turn began.
pub fn concert_kaboomist() -> CardDefinition {
    let kaboom = || {
        target_player(
            R::OpponentPlayer,
            dmg(player(PlayerRef::Target(0)), Value::NoncreatureSpellsSinceLastTurn(PlayerRef::You)),
        )
    };
    CardDefinition {
        keywords: vec![Keyword::Trample, Keyword::Disguise(cost(&[r()]))],
        triggered_abilities: vec![etb(kaboom()), super::cmdr_kit::turned_up(kaboom())],
        ..creature("Concert Kaboomist", cost(&[generic(1), r(), r()]), vec![C::Goblin, C::Artificer], 4, 2)
    }
}

/// Conductive Current — {R}{R}{R} Sorcery. 3 damage to each creature. An instant or sorcery card in your hand perpetually
/// deals 2 more noncombat damage.
pub fn conductive_current() -> CardDefinition {
    let charge = Perpetual {
        statics: vec![stat(
            "If this spell would deal noncombat damage to a permanent or player, it deals that much damage plus 2 instead.",
            StaticEffect::OwnNoncombatDamagePlus { amount: 2 },
        )],
        ..Default::default()
    };
    card(
        "Conductive Current",
        cost(&[r(), r(), r()]),
        CardType::Sorcery,
        seq(vec![
            dmg(each(R::Creature), n(3)),
            choose_in_hand(instant_or_sorcery(), |it| perpetually(it, charge)),
        ]),
    )
}

/// Davriel, Soul Broker — {2}{B}{B}, loyalty 4. +1: until your next turn, attacking you costs an opponent a card or an attacker.
/// −2: one of three offers, then one of three conditions. −3: an opponent's creature perpetually gets -3/-3.
pub fn davriel_soul_broker() -> CardDefinition {
    let toll = Effect::AsPlayer {
        who: PlayerRef::ControllerOf(arc(Selector::TriggerSource)),
        body: Box::new(Effect::If {
            cond: Predicate::SelectorExists(in_hand(R::Any)),
            then: Box::new(discards(Selector::You, 1, false)),
            else_: Box::new(Effect::Sacrifice {
                who: Selector::You,
                count: n(1),
                filter: R::Creature.and(R::IsAttacking),
            }),
        }),
    };
    let emblem = |triggered, statics| Effect::CreateEmblem {
        who: PlayerRef::You,
        name: "Davriel, Soul Broker".into(),
        triggered,
        statics,
    };
    let rule = |description, effect| emblem(vec![], vec![StaticAbility { description, effect }]);
    let creatures = || each(yours(R::Creature));
    let from_graveyard = |count: i32, to: ZoneDest, change: Perpetual| {
        let random = Selector::TakeRandom { inner: arc(in_graveyard(R::Creature)), count: arc(n(count)) };
        if_moved(Effect::Move { what: random, to }, perpetually(Selector::LastMoved, change))
    };
    let dearest =
        Selector::TakeGreatestManaValue { inner: arc(in_graveyard(R::Creature)), count: arc(n(1)) };
    let on_draw = |effect| on(EventKind::CardDrawn, EventScope::YourControl, effect);
    let pump = Perpetual { pump: Some((n(1), n(1))), ..Default::default() };
    let offers = vec![
        VoteOption::new("Draw three cards", draw_n(3)),
        VoteOption::new("Conjure a Manor Guardian into your hand", conjure("Manor Guardian", to_your_hand())),
        VoteOption::new(
            "Return two random creature cards to your hand, perpetually +1/+1",
            from_graveyard(2, to_your_hand(), pump.clone()),
        ),
        VoteOption::new(
            "Return your dearest creature card to the battlefield",
            Effect::Move { what: dearest, to: onto_yours() },
        ),
        VoteOption::new(
            "Emblem: your creatures get +2/+0",
            rule(
                "Creatures you control get +2/+0.",
                StaticEffect::PumpPT { applies_to: creatures(), power: 2, toughness: 0 },
            ),
        ),
        VoteOption::new(
            "Emblem: your spells cost {B} less",
            rule(
                "Spells you cast cost {B} less to cast.",
                StaticEffect::ColoredCostReduction { filter: R::Any, less: cost(&[b()]) },
            ),
        ),
        VoteOption::new(
            "Emblem: your Davriels have \"+2: Draw a card\"",
            rule(
                "Davriel planeswalkers you control have \"[+2]: Draw a card.\"",
                StaticEffect::PlaneswalkersHaveLoyaltyAbilities { abilities: vec![loyalty(2, draw_n(1))] },
            ),
        ),
        VoteOption::new("Emblem: a draw gains you 2 life", emblem(vec![on_draw(gain(2))], vec![])),
    ];
    let exile_two = seq(vec![
        Effect::ExileFromHand { who: Selector::You, amount: n(2) },
        Effect::Draw {
            who: opponents(),
            amount: Value::NonNeg(arc(Value::Diff(
                arc(n(2)),
                arc(Value::CountOf(arc(Selector::ExiledThisResolution { filter: R::Any }))),
            ))),
        },
    ]);
    let not_yours = each(R::Creature.and(R::ControlledByYou.negate()));
    let conditions = vec![
        VoteOption::new("Lose 6 life", lose(Selector::You, 6)),
        VoteOption::new("Exile two cards from your hand", exile_two),
        VoteOption::new(
            "Sacrifice two permanents",
            Effect::Sacrifice { who: Selector::You, count: n(2), filter: R::Permanent },
        ),
        VoteOption::new("Creatures you don't control perpetually get +1/+1", perpetually(not_yours, pump)),
        VoteOption::new(
            "Emblem: your creatures get -1/-0",
            rule(
                "Creatures you control get -1/-0.",
                StaticEffect::PumpPT { applies_to: creatures(), power: -1, toughness: 0 },
            ),
        ),
        VoteOption::new(
            "Emblem: your spells cost {B} more",
            rule(
                "Spells you cast cost {B} more to cast.",
                StaticEffect::ColoredSpellTax { filter: R::Any, more: cost(&[b()]) },
            ),
        ),
        VoteOption::new(
            "Emblem: a draw exiles your top two cards",
            emblem(
                vec![on_draw(Effect::Exile {
                    what: Selector::TopOfLibrary { who: PlayerRef::You, count: n(2) },
                })],
                vec![],
            ),
        ),
        VoteOption::new(
            "Emblem: each upkeep, lose 1 life for each of your creatures",
            emblem(
                vec![upkeep(Effect::LoseLife { who: Selector::You, amount: how_many(yours(R::Creature)) })],
                vec![],
            ),
        ),
    ];
    let offer = |options| Effect::ChooseAmongRandom { count: 3, options };
    walker(
        "Davriel, Soul Broker",
        cost(&[generic(2), b(), b()]),
        PlaneswalkerSubtype::Davriel,
        4,
        vec![
            loyalty(
                1,
                Effect::OnAttackedUntilYourNextTurn {
                    body: Box::new(toll),
                    scope: AttackedScope::OncePerDeclaration,
                },
            ),
            loyalty(-2, seq(vec![offer(offers), offer(conditions)])),
            loyalty(-3, perpetual_pump(tgt(theirs(R::Creature)), -3, -3)),
        ],
    )
}

/// Desert Cenote — Desert, tapped if you were the starting player. As it enters, up to two colors of cards in your hand;
/// {T}: {C}, or one of them.
pub fn desert_cenote() -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { land_types: vec![LandType::Desert], ..Default::default() },
        static_abilities: vec![stat(
            "If you were the starting player, this land enters tapped.",
            StaticEffect::EntersTappedUnless { applies_to: Selector::This, condition: on_the_draw() },
        )],
        as_enters_effect: Some(Effect::ChooseHandColorsForSource { max: 2 }),
        activated_abilities: vec![tap_act(cost(&[]), add(ManaPayload::Colorless(n(1))))],
        ..card("Desert Cenote", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// Diabolic Formula — {U}{B} Enchantment. Instants or sorceries leave your graveyard: a random creature card of the greatest
/// mana value among them onto the battlefield.
pub fn diabolic_formula() -> CardDefinition {
    let greatest = Value::HighestManaValueAmong(arc(Selector::MatchingAmong {
        inner: arc(Selector::BoundTriggerBatch),
        filter: instant_or_sorcery(),
    }));
    let brew = Effect::WithX {
        x: greatest,
        body: Box::new(conjures(
            Conjured::RandomMatching(R::Creature.and(R::ManaValueExactlyXFromCost)),
            n(1),
            onto_yours(),
        )),
    };
    CardDefinition {
        triggered_abilities: vec![once_per_batch(filtered(
            on(
                EventKind::CardLeftGraveyard,
                EventScope::YourControl,
                Effect::WithTriggerBatch { body: Box::new(brew), ids: vec![] },
            ),
            subject(instant_or_sorcery()),
        ))],
        ..card("Diabolic Formula", cost(&[u(), b()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Draconic Debut — {X}{R} Sorcery. X damage to any target; your next Dragon creature spell costs {X} less.
pub fn draconic_debut() -> CardDefinition {
    card(
        "Draconic Debut",
        cost(&[x(), r()]),
        CardType::Sorcery,
        seq(vec![
            dmg(target_any(), Value::XFromCost),
            next_costs_less(R::Creature.and(kind(C::Dragon)), Value::XFromCost),
        ]),
    )
}

/// Sparks Ablaze — {R} Instant. 2 damage to a creature or planeswalker, exiled if it would die this turn. Your next
/// planeswalker spell costs {1} less.
pub fn sparks_ablaze() -> CardDefinition {
    card(
        "Sparks Ablaze",
        cost(&[r()]),
        CardType::Instant,
        seq(vec![
            Effect::ExileIfWouldDieThisTurn { what: tgt(walker_or_creature()) },
            dmg(Selector::Target(0), n(2)),
            next_costs_less(R::Planeswalker, n(1)),
        ]),
    )
}

/// Stalwart Realmwarden — {1}{W}{W} 2/2 first strike, lifelink. Enters: target opponent's next noncreature spell costs {2}
/// more.
pub fn stalwart_realmwarden() -> CardDefinition {
    let ward = Effect::NextSpellCosts { who: PlayerRef::Target(0), filter: R::Noncreature, less: n(-2) };
    CardDefinition {
        keywords: vec![Keyword::FirstStrike, Keyword::Lifelink],
        triggered_abilities: vec![etb(target_player(R::OpponentPlayer, ward))],
        ..creature("Stalwart Realmwarden", cost(&[generic(1), w(), w()]), vec![C::Human, C::Soldier], 2, 2)
    }
}

/// Xho Cai, Flickering Talon — {U}{R}{W} 2/4 flying, vigilance, haste. Enters: your next noncreature spell costs {1} less.
/// Flurry: flicker a creature of yours.
pub fn xho_cai_flickering_talon() -> CardDefinition {
    let flicker =
        up_to(1, yours(R::Creature), Effect::ExileAndReturnToOwner { what: Selector::Target(0) });
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Vigilance, Keyword::Haste],
        triggered_abilities: vec![etb(next_costs_less(R::Noncreature, n(1))), flurry(flicker)],
        ..legend(creature(
            "Xho Cai, Flickering Talon",
            cost(&[u(), r(), w()]),
            vec![C::Bird, C::Monk],
            2,
            4,
        ))
    }
}

fn may_behold(filter: R) -> Option<AdditionalCastCost> {
    Some(AdditionalCastCost::Behold { filter })
}

/// Draconic Fealty — {B} Sorcery, you may behold a Dragon. A player discards their dearest card; beheld, that player's
/// graveyard is exiled.
pub fn draconic_fealty() -> CardDefinition {
    let theirs = Selector::CardsInZone { who: PlayerRef::Target(0), zone: Zone::Hand, filter: R::Any };
    let dearest = Selector::TakeGreatestManaValue { inner: arc(theirs), count: arc(n(1)) };
    CardDefinition {
        kicker_action_cost: may_behold(kind(C::Dragon)),
        ..card(
            "Draconic Fealty",
            cost(&[b()]),
            CardType::Sorcery,
            target_player(
                R::Player,
                seq(vec![
                    Effect::DiscardThese { what: dearest, exile: false },
                    when(
                        Predicate::SpellWasKicked,
                        Effect::ExilePlayerGraveyard { who: PlayerRef::Target(0), filter: None },
                    ),
                ]),
            ),
        )
    }
}

/// Territorial Strike — {1}{B}{G} Sorcery, you may behold a Dragon creature. Destroy a nonland permanent; the beheld Dragon
/// perpetually gets +2/+2.
pub fn territorial_strike() -> CardDefinition {
    let dragon = || R::Creature.and(kind(C::Dragon));
    // The one beheld is named as the spell resolves.
    let near = Selector::Both(arc(each(yours(dragon()))), arc(in_hand(dragon())));
    CardDefinition {
        kicker_action_cost: may_behold(dragon()),
        ..card(
            "Territorial Strike",
            cost(&[generic(1), b(), g()]),
            CardType::Sorcery,
            seq(vec![
                super::cmdr_kit::destroy(tgt(R::Permanent.and(R::Nonland))),
                when(
                    Predicate::SpellWasKicked,
                    choose_one_then(near, PlayerRef::You, perpetual_pump(chosen_one(), 2, 2)),
                ),
            ]),
        )
    }
}

/// Traverse Valley — {G} Sorcery, kicker—forage. Seek a nonbasic land card; kicked, onto the battlefield tapped.
pub fn traverse_valley() -> CardDefinition {
    let forage = AdditionalCastCost::OneOf(vec![
        AdditionalCastCost::ExileFromGraveyard { filter: R::Any, count: 3 },
        AdditionalCastCost::SacrificePermanent {
            filter: R::HasArtifactSubtype(ArtifactSubtype::Food),
            count: 1,
        },
    ]);
    let find = |to| seek_to(R::IsNonbasicLand, n(1), to);
    CardDefinition {
        kicker_action_cost: Some(forage),
        ..card(
            "Traverse Valley",
            cost(&[g()]),
            CardType::Sorcery,
            Effect::If {
                cond: Predicate::SpellWasKicked,
                then: Box::new(find(onto_battlefield(true))),
                else_: Box::new(find(to_your_hand())),
            },
        )
    }
}

/// Enter the Eternities — {G}{U} Sorcery. Exile a creature of yours: a legendary planeswalker token of its name and colors
/// with a drafted [+1], [−2] and [−8], its loyalty the creature's power.
pub fn enter_the_eternities() -> CardDefinition {
    let nonland_other = || R::Permanent.and(R::Nonland).and(R::OtherThanSource);
    let elf = TokenDefinition {
        activated_abilities: vec![tap_act(cost(&[]), super::cmdr_kit::mana_of(vec![Color::Green]))],
        ..token("Elf Druid", 1, 1, vec![Color::Green], vec![C::Elf, C::Druid])
    };
    let mine = || each(yours(R::Creature));
    let shrink = |what, by, duration| Effect::PumpPT { what, power: n(by), toughness: n(0), duration };
    let plus = vec![
        mint(n(1), elf),
        up_to(2, R::Land, super::cmdr_kit::untap(Selector::Target(0))),
        draw_n(1),
        up_to(1, R::Creature, shrink(Selector::Target(0), -4, Duration::UntilNextTurn)),
        up_to(2, R::Creature, put(Selector::Target(0), CounterType::PlusOnePlusOne, 1)),
        Effect::SlotGroups(vec![
            up_to(1, R::Creature, super::cmdr_kit::untap(Selector::Target(0))),
            up_to(1, R::Land, super::cmdr_kit::untap(Selector::Target(0))),
        ]),
        up_to(
            1,
            yours(R::Land),
            Effect::BecomeCreature {
                what: Selector::Target(0),
                power: n(3),
                toughness: n(3),
                creature_types: vec![C::Elemental],
                keywords: vec![Keyword::Vigilance, Keyword::Haste],
                duration: Duration::Permanent,
            },
        ),
        seq(vec![
            draw_n(2),
            Effect::DiscardUnlessKind { who: PlayerRef::You, count: n(2), instead: R::Creature },
        ]),
        Effect::OnAttackedUntilYourNextTurn {
            body: Box::new(pump(Selector::TriggerSource, -1, 0)),
            scope: Default::default(),
        },
        seq(vec![gain(2), put(Selector::This, CounterType::Loyalty, 1)]),
    ];
    let bird = TokenDefinition {
        keywords: vec![Keyword::Flying],
        ..token("Bird", 2, 2, vec![Color::Blue], vec![C::Bird])
    };
    let elk = seq(vec![
        Effect::ResetCreature {
            what: tgt(R::Artifact.or(R::Creature)),
            power: n(3),
            toughness: n(3),
            creature_types: vec![C::Elk],
            duration: Duration::Permanent,
        },
        Effect::BecomeColor {
            what: Selector::Target(0),
            colors: vec![Color::Green],
            duration: Duration::Permanent,
            additive: false,
        },
    ]);
    let bite = Effect::DealDamageEqualToPower {
        source: Selector::TargetFiltered { slot: 0, filter: yours(R::Creature) },
        target: Selector::TargetFiltered { slot: 1, filter: walker_or_creature() },
    };
    let minus = vec![
        super::cmdr_kit::destroy(tgt(R::Artifact.or(R::Enchantment))),
        seq(vec![mint(n(1), bird), draw_n(1), discards(Selector::You, 1, false)]),
        Effect::If {
            cond: Predicate::ControlsGreatestPowerCreature { who: PlayerRef::You },
            then: Box::new(draw_n(2)),
            else_: Box::new(draw_n(1)),
        },
        to_hand(tgt(R::InYourGraveyard)),
        elk,
        bite,
        to_hand(tgt(nonland_other())),
        seek(R::Noncreature.and(R::Nonland)),
        super::cmdr_kit::targets(1, 3, R::Permanent, super::cmdr_kit::untap(Selector::Target(0))),
        conjure("Tropical Island", onto_yours()),
    ];
    let octopus = token("Octopus", 8, 8, vec![Color::Blue], vec![C::Octopus]);
    let copy_all = Effect::ForEach {
        selector: each(yours(nonland_other())),
        body: Box::new(crate::effect::shortcut::token_copy_of(PlayerRef::You, n(1), Selector::TriggerSource)),
    };
    let ultimate = vec![
        Effect::Draw { who: Selector::You, amount: how_many(yours(R::Creature)) },
        seq(vec![pump(mine(), 3, 3), grant_eot(mine(), Keyword::Trample)]),
        Effect::GainControl {
            what: tgt(R::Permanent.and(R::OtherThanSource)),
            to: None,
            duration: Duration::Permanent,
        },
        Effect::SearchAndCastFree { filter: instant_or_sorcery(), include_hand: false },
        copy_all,
        add(ManaPayload::AnyOneColor(n(10))),
        mint(n(2), octopus),
        Effect::CreateEmblem {
            who: PlayerRef::You,
            name: "Enter the Eternities".into(),
            triggered: vec![],
            statics: vec![stat(
                "{2}: Draw a card.",
                StaticEffect::EmblemHasAbility { ability: Box::new(act(cost(&[generic(2)]), draw_n(1))) },
            )],
        },
        Effect::TakeExtraTurn { who: PlayerRef::You, count: n(1) },
        Effect::OnEachSpellCastThisTurn {
            body: Box::new(Effect::CopySpellMayChooseTargets { what: Selector::TriggerSource, count: n(1) }),
        },
    ];
    let pool = |by, effects: Vec<Effect>| effects.into_iter().map(|e| loyalty(by, e)).collect::<Vec<_>>();
    card(
        "Enter the Eternities",
        cost(&[g(), u()]),
        CardType::Sorcery,
        Effect::ForgePlaneswalker {
            from: tgt(yours(R::Creature)),
            pools: vec![pool(1, plus), pool(-2, minus), pool(-8, ultimate)],
        },
    )
}

/// Flourishing Forces — {G}{W}{W} Sorcery. A 2/2 Wizard Soldier named Cadet, and another for every 3 life you've gained this
/// game.
pub fn flourishing_forces() -> CardDefinition {
    let cadet = token("Cadet", 2, 2, vec![], vec![C::Wizard, C::Soldier]);
    let count = Value::Sum(vec![
        n(1),
        Value::DivDown(arc(Value::LifeGainedThisGame(PlayerRef::You)), 3),
    ]);
    card("Flourishing Forces", cost(&[g(), w(), w()]), CardType::Sorcery, mint(count, cadet))
}

/// Gravitic Herald — {3}{B} 2/4 lifelink. Enters: seek a nonland permanent card of mana value 3 or less, with warp {0} this
/// turn; lose 2 life.
pub fn gravitic_herald() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        triggered_abilities: vec![etb(seq(vec![
            if_moved(
                seek(R::Nonland.and(R::PermanentCard).and(R::ManaValueAtMost(3))),
                Effect::GrantWarpThisTurn { what: Selector::LastMoved, cost: cost(&[generic(0)]) },
            ),
            lose(Selector::You, 2),
        ]))],
        ..creature("Gravitic Herald", cost(&[generic(3), b()]), vec![C::Human, C::Soldier], 2, 4)
    }
}

/// Grenzo, Crooked Jailer — {4}{B}{R} 6/4. Enters, and each upkeep: heist an opponent's library. Once each turn, a spell you
/// don't own of mana value 3 or less costs {0}.
pub fn grenzo_crooked_jailer() -> CardDefinition {
    let rob = || target_player(R::OpponentPlayer, Effect::Heist { who: PlayerRef::Target(0) });
    CardDefinition {
        triggered_abilities: vec![etb(rob()), upkeep(rob())],
        static_abilities: vec![stat(
            "Once each turn, you may pay {0} rather than pay the mana cost for a spell you cast that you don't own with mana \
             value 3 or less.",
            StaticEffect::ZeroCostOncePerTurnFromAnywhere {
                filter: R::OwnedByYou.negate().and(R::ManaValueAtMost(3)),
            },
        )],
        ..legend(creature(
            "Grenzo, Crooked Jailer",
            cost(&[generic(4), b(), r()]),
            vec![C::Goblin, C::Rogue],
            6,
            4,
        ))
    }
}

/// "Search your hand and library for any number of cards with the same name [as the chosen one], exile them, then shuffle",
/// then `then` with X the cards exiled from hand.
fn exile_the_set(from: R, then: Effect) -> Effect {
    let alike = || in_hand(R::SameNameAsTarget);
    choose_some(
        in_hand(from),
        Effect::WithTargets {
            what: chosen_one(),
            body: Box::new(Effect::WithX {
                x: Value::CountOf(arc(alike())),
                body: Box::new(seq(vec![
                    Effect::Exile { what: alike() },
                    Effect::SearchAnyNumber {
                        who: PlayerRef::You,
                        filter: R::SameNameAsTarget,
                        to: ZoneDest::Exile,
                    },
                    then,
                ])),
            }),
        },
    )
}

/// "You may [choose one of] [what]. If you do, [then]."
fn choose_some(what: Selector, then: Effect) -> Effect {
    Effect::ChooseSomeAmong {
        what,
        chooser: PlayerRef::You,
        count: n(1),
        up_to: true,
        chosen: Box::new(then),
        other: Box::new(Effect::Noop),
    }
}

/// Grizzled Huntmaster — {1}{G}{G} 4/3. Enters: exile a creature card from your hand and its namesakes there and in your
/// library for that many duplicates of a creature card you own from outside the game.
pub fn grizzled_huntmaster() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(exile_the_set(
            R::Creature,
            conjures(Conjured::FromOutsideTheGame(R::Creature), Value::XFromCost, to_your_hand()),
        ))],
        ..creature("Grizzled Huntmaster", cost(&[generic(1), g(), g()]), vec![C::Human, C::Warrior], 4, 3)
    }
}

/// Unexpected Conversion — {2}{U} Sorcery. Draw two. Exile an instant or sorcery card from your hand and its namesakes there
/// and in your library, and seek an instant or sorcery for each from your hand.
pub fn unexpected_conversion() -> CardDefinition {
    card(
        "Unexpected Conversion",
        cost(&[generic(2), u()]),
        CardType::Sorcery,
        seq(vec![
            draw_n(2),
            exile_the_set(
                instant_or_sorcery(),
                seek_to(instant_or_sorcery(), Value::XFromCost, to_your_hand()),
            ),
        ]),
    )
}

/// Herald of Vengeance — {3}{W}{W} 4/5 flier. Enters: destroy each permanent you don't control named like one that dealt
/// damage to you last turn.
pub fn herald_of_vengeance() -> CardDefinition {
    let guilty = R::ControlledByYou.negate().and(R::NamedLikeLastTurnsDamagerOfYou);
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(super::cmdr_kit::destroy(each(guilty)))],
        ..creature("Herald of Vengeance", cost(&[generic(3), w(), w()]), vec![C::Angel], 4, 5)
    }
}

/// Kithkin Brinefarer — {1}{G}{W} 3/3. A Kithkin card comes to your hand from your library: a duplicate of it too. You
/// attack: Kithkin creature cards in your hand perpetually get +1/+1.
pub fn kithkin_brinefarer() -> CardDefinition {
    let kin = || kind(C::Kithkin);
    CardDefinition {
        as_enters_effect: Some(Effect::WatchHandArrivals),
        triggered_abilities: vec![
            off_your_library(kin(), duplicate(Selector::TriggerSource, to_your_hand())),
            on(
                EventKind::YouAttack,
                EventScope::YourControl,
                perpetual_pump(in_hand(R::Creature.and(kin())), 1, 1),
            ),
        ],
        ..creature("Kithkin Brinefarer", cost(&[generic(1), g(), w()]), vec![C::Kithkin, C::Warrior, C::Bard], 3, 3)
    }
}

/// Volatile Rift — {R/G}{R/G} Enchantment. Vivid: a creature card that comes to your hand from your library perpetually gets
/// +X/+0, X the colors among your permanents.
pub fn volatile_rift() -> CardDefinition {
    let hue = || hybrid(Color::Red, Color::Green);
    let colors = Value::DistinctColorsAmong(arc(each(yours(R::Permanent))));
    CardDefinition {
        as_enters_effect: Some(Effect::WatchHandArrivals),
        triggered_abilities: vec![off_your_library(
            R::Creature,
            perpetual_pump_by(Selector::TriggerSource, colors, n(0)),
        )],
        ..card("Volatile Rift", cost(&[hue(), hue()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Lupine Harbingers — {3}{G} 4/4 trample, haste, foretell {4}{G}{G}. A +1/+1 counter for each turn you've begun since it was
/// foretold.
pub fn lupine_harbingers() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample, Keyword::Haste],
        foretell_cost: Some(cost(&[generic(4), g(), g()])),
        enters_with_counters: Some((CounterType::PlusOnePlusOne, Value::TurnsBegunSinceForetold)),
        ..creature("Lupine Harbingers", cost(&[generic(3), g()]), vec![C::Wolf], 4, 4)
    }
}

/// Lurker in the Deep — {3}{U}{U}{U} 7/7, impending 3—{2}{U}{U}. Enters or attacks: seek a nonland card. You seek on your
/// turn: duplicates of those cards, manifested.
pub fn lurker_in_the_deep() -> CardDefinition {
    let depths = Effect::WithTriggerBatch {
        body: Box::new(seq(vec![
            Effect::ClearLastMoved,
            duplicate(Selector::BoundTriggerBatch, to_your_hand()),
            Effect::ManifestCards { what: Selector::LastMoved },
        ])),
        ids: vec![],
    };
    let fish = || seek(R::Nonland);
    CardDefinition {
        card_types: vec![CardType::Enchantment, CardType::Creature],
        keywords: vec![Keyword::Impending(3)],
        alternative_cost: Some(impending(3, cost(&[generic(2), u(), u()]))),
        triggered_abilities: vec![
            etb(fish()),
            on_attack(fish()),
            once_per_batch(filtered(
                on(EventKind::Performed(KeywordAct::SoughtCard), EventScope::YourControl, depths),
                super::cmdr_kit::your_turn(),
            )),
        ],
        ..creature(
            "Lurker in the Deep",
            cost(&[generic(3), u(), u(), u()]),
            vec![C::Fish, C::Illusion],
            7,
            7,
        )
    }
}

/// Mischievous Lookout — {W}{B} 2/1. Once on each of your turns, cast a non-Aura, noncreature permanent card from your
/// graveyard; it's perpetually a 2/1 Rat creature too.
pub fn mischievous_lookout() -> CardDefinition {
    let trash = R::PermanentCard
        .and(R::Nonland)
        .and(R::Noncreature)
        .and(R::HasEnchantmentSubtype(EnchantmentSubtype::Aura).negate());
    CardDefinition {
        card_types: vec![CardType::Enchantment, CardType::Creature],
        static_abilities: vec![stat(
            "Once during each of your turns, you may cast a permanent spell from among non-Aura, noncreature permanent cards \
             in your graveyard. If you do, it perpetually becomes a 2/1 Rat creature in addition to its other types.",
            StaticEffect::GraveyardPlayOncePerTurnWithRider {
                filter: trash,
                rider: GraveyardPlayRider::PerpetualRat,
                land_filter: Some(R::Any.negate()),
            },
        )],
        ..creature("Mischievous Lookout", cost(&[w(), b()]), vec![C::Rat, C::Glimmer], 2, 1)
    }
}

/// Pool of Vigorous Growth — {1}{G} Artifact. {X}, {T}, discard a card: a token copy of a random creature card of mana value
/// X.
pub fn pool_of_vigorous_growth() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Any, 1)),
            sorcery_speed: true,
            ..tap_act(
                cost(&[x()]),
                Effect::TokenOfRandomCard { filter: R::Creature.and(R::ManaValueExactlyXFromCost) },
            )
        }],
        ..card("Pool of Vigorous Growth", cost(&[generic(1), g()]), CardType::Artifact, Effect::Noop)
    }
}

/// Rahilda, Wanted Cutthroat // Rahilda, Feral Outlaw — {1}{R} 2/2 first strike, daybound // double strike, nightbound.
/// Connects: a random nonland card of theirs is exiled, castable with any mana on turns you attack with a Wolf or Werewolf.
pub fn rahilda_wanted_cutthroat() -> CardDefinition {
    let rob = || {
        let library = Selector::CardsInZone {
            who: PlayerRef::DefendingPlayer,
            zone: Zone::Library,
            filter: R::Nonland,
        };
        on_combat_damage(if_moved(
            Effect::Move { what: random_of(library), to: ZoneDest::Exile },
            Effect::GrantMayPlay {
                what: Selector::LastMoved,
                duration: MayPlayDuration::TurnsHolderAttacksWithEither {
                    holder: 0,
                    types: [C::Wolf, C::Werewolf],
                },
                to_owner: false,
                exile_after: false,
                pay_own_cost: true,
                any_color: true,
            },
        ))
    };
    let feral = CardDefinition {
        keywords: vec![Keyword::DoubleStrike, Keyword::Nightbound],
        color_indicator: vec![Color::Red],
        triggered_abilities: vec![rob()],
        ..legend(creature("Rahilda, Feral Outlaw", cost(&[]), vec![C::Werewolf], 2, 2))
    };
    CardDefinition {
        keywords: vec![Keyword::FirstStrike, Keyword::Daybound],
        triggered_abilities: vec![rob()],
        back_face: Some(Box::new(feral)),
        ..legend(creature(
            "Rahilda, Wanted Cutthroat",
            cost(&[generic(1), r()]),
            vec![C::Human, C::Werewolf],
            2,
            2,
        ))
    }
}

/// Remnants of Beleren — {1}{U} Artifact. Empowering Jace may grow a Jace you control instead. {T}: empower Jace 1. {1}{U},
/// {T}: draft from the Beleren Spellbook.
pub fn remnants_of_beleren() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "If you would empower Jace, you may instead put that many loyalty counters on a Jace you control.",
            StaticEffect::EmpowerMayGrowAnyJace,
        )],
        activated_abilities: vec![
            tap_act(cost(&[]), Effect::EmpowerJace { who: PlayerRef::You, count: n(1) }),
            tap_act(cost(&[generic(1), u()]), draft_to_hand(books::BELEREN)),
        ],
        ..card("Remnants of Beleren", cost(&[generic(1), u()]), CardType::Artifact, Effect::Noop)
    }
}

/// Roalesk, Prime Specimen — {2}{G}{U} 4/5 flier, disguise {G}{U}. It or another of your permanents is turned up: pay {X}
/// for a random creature card of mana value X, cloaked, that {G/U} turns up.
pub fn roalesk_prime_specimen() -> CardDefinition {
    let hue = hybrid(Color::Green, Color::Blue);
    let hatch = ActivatedAbility {
        condition: Some(Predicate::EntityMatches { what: Selector::This, filter: R::FaceDown }),
        ..act(cost(&[hue]), Effect::TurnFaceUpFree { what: Selector::This, if_cant: None })
    };
    let grow = Effect::MayPayX {
        description: "Pay {X} for a cloaked creature of mana value X?".into(),
        body: Box::new(when(
            Predicate::ValueAtLeast(Value::XFromCost, n(1)),
            seq(vec![
                Effect::ClearLastMoved,
                conjures(
                    Conjured::RandomMatching(R::Creature.and(R::ManaValueExactlyXFromCost)),
                    n(1),
                    to_your_hand(),
                ),
                Effect::CloakPileWithTop { what: Selector::LastMoved, count: n(0), tapped: false },
                Effect::GainActivatedAbility {
                    what: Selector::LastMoved,
                    ability: Box::new(hatch),
                    duration: Duration::Permanent,
                },
            ]),
        )),
    };
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Disguise(cost(&[g(), u()]))],
        triggered_abilities: vec![on(EventKind::TurnedFaceUp, EventScope::YourControl, grow)],
        ..legend(creature(
            "Roalesk, Prime Specimen",
            cost(&[generic(2), g(), u()]),
            vec![C::Human, C::Mutant],
            4,
            5,
        ))
    }
}

/// Runaway Growth — {3}{G} Aura on a land, intensity 1. Tapped for mana, the land adds {G} equal to the intensity, which
/// then grows.
pub fn runaway_growth() -> CardDefinition {
    CardDefinition {
        intensity: 1,
        static_abilities: vec![stat(
            "Whenever enchanted land is tapped for mana, its controller adds an additional amount of {G} equal to this Aura's \
             intensity. Then this Aura intensifies.",
            StaticEffect::ExtraManaOnLandTap {
                enchanted_only: true,
                filter: R::Land,
                extra: ExtraManaKind::FixedBySourceIntensity(Color::Green),
                while_monarch: false,
            },
        )],
        ..super::cmdr_kit::aura("Runaway Growth", cost(&[generic(3), g()]), R::Land, EquipBonus::default())
    }
}

/// Soovril, Patient Antiquarian — {R}{W} 2/3 vigilance. {T}: two time counters on a nonland card exiled from your graveyard
/// this turn, with suspend.
pub fn soovril_patient_antiquarian() -> CardDefinition {
    let relic = R::Nonland.and(R::InExile).and(R::ExiledFromYourGraveyardThisTurn);
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        activated_abilities: vec![tap_act(
            cost(&[]),
            Effect::GrantSuspend { what: tgt(relic), time_counters: 2 },
        )],
        ..legend(creature(
            "Soovril, Patient Antiquarian",
            cost(&[r(), w()]),
            vec![C::Orc, C::Cleric],
            2,
            3,
        ))
    }
}

/// Speedbrood Stalker — {3}{B}{B} 3/4 flying, lifelink. Enters: mark an opponent's creature or planeswalker in secret; they
/// sacrifice one of their choice, then the marked one.
pub fn speedbrood_stalker() -> CardDefinition {
    let marked = Selector::ControlledBy { who: PlayerRef::Target(0), filter: walker_or_creature() };
    let doom = choose_one_then(
        marked,
        PlayerRef::You,
        seq(vec![
            Effect::Sacrifice {
                who: player(PlayerRef::Target(0)),
                count: n(1),
                filter: walker_or_creature(),
            },
            Effect::SacrificeSelected { what: chosen_one() },
        ]),
    );
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Lifelink],
        triggered_abilities: vec![etb(target_player(R::OpponentPlayer, doom))],
        ..creature("Speedbrood Stalker", cost(&[generic(3), b(), b()]), vec![C::Insect, C::Assassin], 3, 4)
    }
}

/// Stoic Star-Captain — {1}{W} 2/3. Your creatures crew Vehicles and station permanents as though their power were 2 greater.
/// Exhaust — {1}{W}: seek a Spacecraft card.
pub fn stoic_star_captain() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Each creature you control crews Vehicles and stations permanents as though its power were 2 greater.",
            StaticEffect::CrewStationPowerBonus { applies_to: each(yours(R::Creature)), amount: 2 },
        )],
        activated_abilities: vec![ActivatedAbility {
            exhaust: true,
            ..act(cost(&[generic(1), w()]), seek(R::HasArtifactSubtype(ArtifactSubtype::Spacecraft)))
        }],
        ..creature("Stoic Star-Captain", cost(&[generic(1), w()]), vec![C::Human, C::Pilot], 2, 3)
    }
}

/// Summitfest Closing Ceremony — {4}{U}{R} Instant, intensity 3. Covercast: it intensifies as you cast an instant or sorcery
/// with five or more mana. Add X {U} and X {R}, X its intensity; draw a card.
pub fn summitfest_closing_ceremony() -> CardDefinition {
    CardDefinition {
        intensity: 3,
        static_abilities: vec![stat(
            "Covercast — Whenever you cast another instant or sorcery spell, if five or more mana was spent to cast it, this \
             card intensifies.",
            StaticEffect::Covercast,
        )],
        ..card(
            "Summitfest Closing Ceremony",
            cost(&[generic(4), u(), r()]),
            CardType::Instant,
            seq(vec![
                add(ManaPayload::OfColor(Color::Blue, Value::SourceIntensity)),
                add(ManaPayload::OfColor(Color::Red, Value::SourceIntensity)),
                draw_n(1),
            ]),
        )
    }
}

/// Tajic, Legion's Valor — {2}{R}{W} 1/1 indestructible, haste. Your combat: a +1/+1 counter, then a card from its spellbook
/// of mana value equal to the counters, with haste, attacking if able.
pub fn tajic_legions_valor() -> CardDefinition {
    let counters = super::cmdr_kit::counters_on(Selector::This, CounterType::PlusOnePlusOne);
    let called = Conjured::RandomFromMatching(book(books::TAJIC), R::ManaValueExactlyXFromCost);
    let rally = seq(vec![
        put(Selector::This, CounterType::PlusOnePlusOne, 1),
        Effect::ClearLastMoved,
        Effect::WithX { x: counters, body: Box::new(conjures(called, n(1), onto_yours())) },
        grant_eot(Selector::LastMoved, Keyword::Haste),
        grant_eot(Selector::LastMoved, Keyword::MustAttack),
    ]);
    CardDefinition {
        keywords: vec![Keyword::Indestructible, Keyword::Haste],
        triggered_abilities: vec![begin_combat(rally)],
        ..legend(creature(
            "Tajic, Legion's Valor",
            cost(&[generic(2), r(), w()]),
            vec![C::Human, C::Soldier],
            1,
            1,
        ))
    }
}

/// Talion's Throneguard — {2}{U}{U} 4/2 flash, flying, bargain. Enters: return a spell or nonland permanent to hand;
/// bargained, it perpetually costs {2} more.
pub fn talions_throneguard() -> CardDefinition {
    let it = || Selector::Target(0);
    let send = seq(vec![
        when(Predicate::SpellWasBargained, perpetual_discount(it(), -2)),
        Effect::If {
            cond: Predicate::EntityMatches { what: it(), filter: R::IsSpellOnStack },
            then: Box::new(Effect::MoveSpellToZone {
                what: it(),
                zone: crate::effect::CounteredSpellZone::OwnerHand,
            }),
            else_: Box::new(to_hand(it())),
        },
    ]);
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Bargain, Keyword::Flying],
        triggered_abilities: vec![etb(up_to(
            1,
            R::IsSpellOnStack.or(R::Permanent.and(R::Nonland)),
            send,
        ))],
        ..creature("Talion's Throneguard", cost(&[generic(2), u(), u()]), vec![C::Faerie, C::Wizard], 4, 2)
    }
}

/// Tan Jolom, the Worldwalker — {1}{G}{W}{U} 3/3. Your combat: an artifact or land of yours that's no creature or token is a
/// 3/3 Spirit creature with vigilance and double team this turn.
pub fn tan_jolom_the_worldwalker() -> CardDefinition {
    let still = yours(R::Artifact.or(R::Land)).and(R::Noncreature).and(R::NotToken);
    let wake = seq(vec![
        Effect::BecomeCreature {
            what: Selector::Target(0),
            power: n(3),
            toughness: n(3),
            creature_types: vec![C::Spirit],
            keywords: vec![Keyword::Vigilance],
            duration: Duration::EndOfTurn,
        },
        Effect::GrantTriggeredAbility {
            what: Selector::Target(0),
            trigger: Box::new(on_attack(Effect::DoubleTeam)),
            duration: Duration::EndOfTurn,
        },
    ]);
    CardDefinition {
        triggered_abilities: vec![begin_combat(up_to(1, still, wake))],
        ..legend(creature(
            "Tan Jolom, the Worldwalker",
            cost(&[generic(1), g(), w(), u()]),
            vec![C::Spirit],
            3,
            3,
        ))
    }
}

/// Tasha, Unholy Archmage — {2}{U}{B}, loyalty 4. +1: until your next turn, attackers get a -1/-1 counter. −2: an opponent
/// puts a creature card from their graveyard under your control, with ward {2}. −6: their next three creature cards are yours.
pub fn tasha_unholy_archmage() -> CardDefinition {
    let gift = seq(vec![
        Effect::ClearLastMoved,
        Effect::PlayerChoosesFromGraveyard {
            who: PlayerRef::Target(0),
            filter: R::Creature,
            to: onto_yours(),
        },
        Effect::GrantKeyword {
            what: Selector::LastMoved,
            keyword: Keyword::Ward(WardCost::generic(2)),
            duration: Duration::Permanent,
        },
    ]);
    let summon = Effect::Repeat {
        count: n(3),
        body: Box::new(Effect::RevealUntilFind {
            who: PlayerRef::Target(0),
            find: R::Creature,
            to: onto_yours(),
            cap: n(1000),
            life_per_revealed: 0,
            miss_dest: RevealMissDest::Graveyard,
        }),
    };
    walker(
        "Tasha, Unholy Archmage",
        cost(&[generic(2), u(), b()]),
        PlaneswalkerSubtype::Tasha,
        4,
        vec![
            loyalty(
                1,
                Effect::OnAttackedUntilYourNextTurn {
                    body: Box::new(put(Selector::TriggerSource, CounterType::MinusOneMinusOne, 1)),
                    scope: AttackedScope::YouOrSource,
                },
            ),
            loyalty(-2, target_player(R::OpponentPlayer, gift)),
            loyalty(-6, target_player(R::OpponentPlayer, summon)),
        ],
    )
}

/// Tawnos Endures — {W} Instant. Exile a creature; each of its owner's upkeeps in exile it perpetually gets +1/+1, then may
/// return.
pub fn tawnos_endures() -> CardDefinition {
    let endure = while_exiled(upkeep(seq(vec![
        perpetual_pump(Selector::This, 1, 1),
        may("Put it onto the battlefield?", Effect::Move { what: Selector::This, to: onto_yours() }),
    ])));
    card(
        "Tawnos Endures",
        cost(&[w()]),
        CardType::Instant,
        if_moved(
            Effect::Move { what: tgt(R::Creature), to: ZoneDest::Exile },
            perpetual_trigger(Selector::LastMoved, endure),
        ),
    )
}

/// Teferi's Contingency — {W}{U}{U} Instant. Counter a spell; its namesakes in its controller's graveyard, hand and library
/// perpetually cost {2} more.
pub fn teferis_contingency() -> CardDefinition {
    let alike = |zone| Selector::CardsInZone {
        who: PlayerRef::ControllerOf(arc(Selector::Target(0))),
        zone,
        filter: R::SameNameAsTarget,
    };
    // The spell itself is one of them once it's countered.
    let mut steps: Vec<Effect> = [Zone::Graveyard, Zone::Hand, Zone::Library]
        .into_iter()
        .map(|zone| perpetual_discount(alike(zone), -2))
        .collect();
    steps.push(perpetual_discount(Selector::Target(0), -2));
    steps.push(Effect::CounterSpell { what: tgt(R::IsSpellOnStack) });
    card("Teferi's Contingency", cost(&[w(), u(), u()]), CardType::Instant, seq(steps))
}

/// Tend to the Kiln — {1}{R} Enchantment. Enters: your instants and sorceries are perpetually Elemental kindreds. Your third
/// Elemental spell brings a Flamebraider with haste for the turn.
pub fn tend_to_the_kiln() -> CardDefinition {
    let clay = instant_or_sorcery().and(kind(C::Elemental).negate());
    let fired = Perpetual {
        card_types: vec![CardType::Kindred],
        creature_types: vec![C::Elemental],
        ..Default::default()
    };
    let ready = Predicate::SourceHasCountersAtLeast { counter: CounterType::Flame, n: 3 };
    let braider = seq(vec![
        shed(Selector::This, CounterType::Flame, 99),
        Effect::ClearLastMoved,
        conjure("Flamebraider", onto_yours()),
        Effect::GrantKeyword {
            what: Selector::LastMoved,
            keyword: Keyword::Haste,
            duration: Duration::Permanent,
        },
        Effect::GrantTriggeredAbility {
            what: Selector::LastMoved,
            trigger: Box::new(on(
                EventKind::StepBegins(crate::game::types::TurnStep::End),
                EventScope::AnyPlayer,
                Effect::SacrificeSource,
            )),
            duration: Duration::Permanent,
        },
    ]);
    let stoke = seq(vec![put(Selector::This, CounterType::Flame, 1), when(ready, braider)]);
    CardDefinition {
        triggered_abilities: vec![
            etb(perpetually(Selector::CardsYouOwn(clay), fired)),
            you_cast(kind(C::Elemental), stoke),
        ],
        ..card("Tend to the Kiln", cost(&[generic(1), r()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Tezzeret's Reckoning — {1}{U} Instant. Three random cards from your library, exiled face down; you may play one of them.
pub fn tezzerets_reckoning() -> CardDefinition {
    let three = Selector::TakeRandom { inner: arc(in_library(R::Any)), count: arc(n(3)) };
    card(
        "Tezzeret's Reckoning",
        cost(&[generic(1), u()]),
        CardType::Instant,
        seq(vec![
            Effect::ExileFaceDown { body: Box::new(Effect::Move { what: three, to: ZoneDest::Exile }) },
            playable(MayPlayDuration::WhileExiled, false),
            Effect::PlaysAmongGranted { what: Selector::LastMoved, plays: 1 },
        ]),
    )
}

/// The Bloodbile Swarm — {3}{B}{R} 6/6, ward—sacrifice a Blood. Other creatures are Bloods too. A nontoken creature sacrificed
/// or a creature card discarded is exiled, prismatic, and yours to cast until your next turn ends.
pub fn the_bloodbile_swarm() -> CardDefinition {
    let blood = || R::HasArtifactSubtype(ArtifactSubtype::Blood);
    let others = || each(R::Creature.and(R::OtherThanSource));
    let drink = ActivatedAbility {
        tap_cost: true,
        discard_cost: Some((R::Any, 1)),
        ..sac_act(cost(&[generic(1)]), draw_n(1))
    };
    let absorb = when(
        subject(R::InGraveyard),
        seq(vec![
            Effect::ClearLastMoved,
            Effect::Move { what: Selector::TriggerSource, to: ZoneDest::Exile },
            prismatic(Selector::LastMoved),
            playable(MayPlayDuration::EndOfControllersNextTurn, false),
        ]),
    );
    CardDefinition {
        keywords: vec![Keyword::Ward(WardCost::SacrificeMatching(arc(R::Artifact.and(blood()))))],
        static_abilities: vec![
            stat(
                "Other creatures are Blood artifacts in addition to their other types.",
                StaticEffect::AddCardTypeToMatching {
                    applies_to: others(),
                    card_type: CardType::Artifact,
                    artifact_subtype: Some(ArtifactSubtype::Blood),
                },
            ),
            stat(
                "Other creatures have \"{1}, {T}, Discard a card, Sacrifice this creature: Draw a card.\"",
                StaticEffect::GrantActivatedAbility { applies_to: others(), ability: drink, condition: None },
            ),
        ],
        triggered_abilities: vec![
            filtered(
                on(EventKind::CreatureSacrificed, EventScope::AnyPlayer, absorb.clone()),
                subject(R::NotToken),
            ),
            filtered(on(EventKind::CardDiscarded, EventScope::AnyPlayer, absorb), subject(R::Creature)),
        ],
        ..legend(creature(
            "The Bloodbile Swarm",
            cost(&[generic(3), b(), r()]),
            vec![C::Elemental, C::Insect],
            6,
            6,
        ))
    }
}

/// The Mystical Archive — Land. As it enters, draft a card from its spellbook into exile face down. {T}: {C}. {1}, {T}: two
/// mana of any colors for spells not from your starting deck. {2}, {T}: the card to hand.
pub fn the_mystical_archive() -> CardDefinition {
    let shelve = Effect::ExileFaceDown {
        body: Box::new(draft(books::THE_MYSTICAL_ARCHIVE, ZoneDest::ExileWithSourceStamp)),
    };
    let pool =
        ManaPayload::Restricted(Box::new(ManaPayload::AnyColors(n(2))), SpendRestriction::NotFromStartingDeck);
    let lend = Effect::Move {
        what: Selector::Take { inner: arc(Selector::CardExiledWithSource), count: arc(n(1)) },
        to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
    };
    CardDefinition {
        as_enters_effect: Some(shelve),
        activated_abilities: vec![
            tap_act(cost(&[]), add(ManaPayload::Colorless(n(1)))),
            tap_act(cost(&[generic(1)]), add(pool)),
            tap_act(cost(&[generic(2)]), lend),
        ],
        ..card("The Mystical Archive", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// Three Tree Battalion — {3}{W} Instant. Of your top six, a creature card of mana value 3 or less onto the battlefield, and
/// a duplicate of it, perpetually a 1/1.
pub fn three_tree_battalion() -> CardDefinition {
    let tiny = Perpetual { base_pt: Some((n(1), n(1))), ..Default::default() };
    let twin = Effect::WithTargets {
        what: Selector::LastMoved,
        body: Box::new(seq(vec![
            Effect::ClearLastMoved,
            duplicate(Selector::Target(0), onto_yours()),
            perpetually(Selector::LastMoved, tiny),
        ])),
    };
    card(
        "Three Tree Battalion",
        cost(&[generic(3), w()]),
        CardType::Instant,
        Effect::LookTopPutMatchingOntoBattlefield {
            count: n(6),
            filter: R::Creature.and(R::ManaValueAtMost(3)),
            then: Some(Box::new(twin)),
            max: Some(1),
            tapped: false,
            exile_rest: false,
            rest_to_graveyard: false,
            mandatory: false,
        },
    )
}

/// Thunderbond Vanguard — {2}{W}, its size your creatures. Your creature tokens enter as copies of it.
pub fn thunderbond_vanguard() -> CardDefinition {
    CardDefinition {
        dynamic_pt: Some(crate::card::DynamicPt::PermanentsControlledMatching {
            base_p: 0,
            base_t: 0,
            filter: arc(R::Creature),
        }),
        static_abilities: vec![stat(
            "Each creature token you control enters as a copy of this creature.",
            StaticEffect::CreaturesEnterAsCopyOf { filter: R::Creature.and(R::IsToken), of: Selector::This },
        )],
        ..creature("Thunderbond Vanguard", cost(&[generic(2), w()]), vec![C::Human, C::Warrior], 0, 0)
    }
}

/// Tiana, Angelic Mechanic — {1}{R}{W} 3/2 flier. A legendary creature of yours crews a Vehicle: it perpetually gets +1/+0.
pub fn tiana_angelic_mechanic() -> CardDefinition {
    let tune = filtered(
        on_self(
            EventKind::CrewsOrSaddles { main_phase_only: false },
            perpetual_pump(Selector::TriggerSource, 1, 0),
        ),
        subject(R::HasArtifactSubtype(ArtifactSubtype::Vehicle)),
    );
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![stat(
            "When Tiana or another legendary creature you control crews a Vehicle, that Vehicle perpetually gets +1/+0.",
            StaticEffect::GrantTriggeredAbility {
                filter: yours(R::Creature).and(R::HasSupertype(crate::card::Supertype::Legendary)),
                ability: Box::new(tune),
            },
        )],
        ..legend(creature(
            "Tiana, Angelic Mechanic",
            cost(&[generic(1), r(), w()]),
            vec![C::Angel, C::Artificer],
            3,
            2,
        ))
    }
}

/// Tibalt, Wicked Tormentor — {3}{R}{R}, loyalty 3. +1: {R}{R} and a card drafted from its spellbook to cast this turn. +1: 4
/// damage to a creature or planeswalker unless its controller takes it, and then you may rummage. −X: X Devils.
pub fn tibalt_wicked_tormentor() -> CardDefinition {
    let devil = TokenDefinition {
        triggered_abilities: vec![on_dies(dmg(target_any(), n(1)))],
        ..token("Devil", 1, 1, vec![Color::Red], vec![C::Devil])
    };
    let torment = Effect::UnlessPlayerPays {
        who: PlayerRef::ControllerOf(arc(tgt(walker_or_creature()))),
        cost: WardCost::DamageFromSource(4),
        then: Box::new(dmg(tgt(walker_or_creature()), n(4))),
        if_paid: Some(Box::new(Effect::MayDiscard {
            description: "Discard a card to draw a card?".into(),
            count: n(1),
            then: Box::new(draw_n(1)),
            else_: None,
        })),
    };
    let chaos = seq(vec![
        super::cmdr_kit::mana_of(vec![Color::Red; 2]),
        Effect::ClearLastMoved,
        draft(books::TIBALT, ZoneDest::Exile),
        playable(MayPlayDuration::EndOfThisTurn, false),
    ]);
    walker(
        "Tibalt, Wicked Tormentor",
        cost(&[generic(3), r(), r()]),
        PlaneswalkerSubtype::Tibalt,
        3,
        vec![
            loyalty(1, chaos),
            loyalty(1, torment),
            LoyaltyAbility {
                x_cost: true,
                effect: mint(Value::XFromCost, devil),
                ..Default::default()
            },
        ],
    )
}

/// Tomakul Phoenix — {1}{R}{R} 2/2 flying, haste. Dies: perpetually +2/+2. Your combat, in your graveyard: pay {X}{R}, X its
/// power, to return it.
pub fn tomakul_phoenix() -> CardDefinition {
    let rise = Effect::MayPayValue {
        description: "Pay {X}{R} to return Tomakul Phoenix?".into(),
        generic: Value::PowerOf(arc(Selector::This)),
        plus: cost(&[r()]),
        body: Box::new(Effect::ReturnSelf),
    };
    let at_combat = EventKind::StepBegins(crate::game::types::TurnStep::BeginCombat);
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Haste],
        triggered_abilities: vec![
            on_dies(perpetual_pump(Selector::This, 2, 2)),
            on(at_combat, EventScope::FromYourGraveyard, rise),
        ],
        ..creature("Tomakul Phoenix", cost(&[generic(1), r(), r()]), vec![C::Phoenix], 2, 2)
    }
}

/// Town-Razer Tyrant — {2}{R}{R} 4/4 flier. Enters: a nonbasic land you don't control keeps only its mana abilities, and deals
/// its controller 2 each upkeep unless they sacrifice it.
pub fn town_razer_tyrant() -> CardDefinition {
    let blaze = upkeep(Effect::MaySacrificeSource {
        description: "Sacrifice it, or take 2 damage?".into(),
        then: Box::new(Effect::Noop),
        else_: Some(Box::new(dmg(Selector::You, n(2)))),
    });
    let raze = seq(vec![
        Effect::LoseNonManaAbilities {
            what: tgt(R::IsNonbasicLand.and(R::ControlledByYou.negate())),
        },
        Effect::GrantTriggeredAbility {
            what: Selector::Target(0),
            trigger: Box::new(blaze),
            duration: Duration::Permanent,
        },
    ]);
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(raze)],
        ..creature("Town-Razer Tyrant", cost(&[generic(2), r(), r()]), vec![C::Dragon], 4, 4)
    }
}

/// Valiant Emberkin — {1}{R}{W} 1/2 haste. Enters or attacks: a creature of yours perpetually gets +1/+0. What a creature of
/// yours being targeted triggers, triggers twice.
pub fn valiant_emberkin() -> CardDefinition {
    let spark = || perpetual_pump(tgt(yours(R::Creature)), 1, 0);
    CardDefinition {
        card_types: vec![CardType::Enchantment, CardType::Creature],
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![etb(spark()), on_attack(spark())],
        static_abilities: vec![stat(
            "If a creature you control becoming the target of a spell or ability causes a triggered ability of a permanent you \
             control to trigger, that ability triggers an additional time.",
            StaticEffect::DoubleControllerCreatureTargetedTriggers,
        )],
        ..creature("Valiant Emberkin", cost(&[generic(1), r(), w()]), vec![C::Mouse, C::Glimmer], 1, 2)
    }
}

/// Vv'viza, Orbital Overseer — {1}{G}{W}{U} 4/4 flying, vigilance. Enters: a Planet of your choice onto the battlefield. You
/// attack: a Lander that's a 2/1 flier.
pub fn vvviza_orbital_overseer() -> CardDefinition {
    let launch = seq(vec![
        mint(n(1), crabomination_base::tokens::lander_token()),
        Effect::BecomeCreature {
            what: Selector::LastCreatedToken,
            power: n(2),
            toughness: n(1),
            creature_types: vec![],
            keywords: vec![Keyword::Flying],
            duration: Duration::Permanent,
        },
    ]);
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Vigilance],
        triggered_abilities: vec![
            etb(conjures(Conjured::ChosenFrom(book(books::PLANETS)), n(1), onto_yours())),
            on(EventKind::YouAttack, EventScope::YourControl, launch),
        ],
        ..legend(creature(
            "Vv'viza, Orbital Overseer",
            cost(&[generic(1), g(), w(), u()]),
            vec![C::Jellyfish, C::Advisor],
            4,
            4,
        ))
    }
}

/// Zimone the Calculating // Simple Subtraction — {U}{B} -1/4 whose combat damage counts as positive. Cards go to your
/// graveyard from your library: it becomes prepared. {1}{U} Instant: a creature perpetually gets -3/-0.
pub fn zimone_the_calculating() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::AssignsCombatDamageAsThoughPowerPositive],
        triggered_abilities: vec![once_per_batch(on(
            EventKind::CardMilled,
            EventScope::YourControl,
            prepares(),
        ))],
        prepare_spell: Some(arc(card(
            "Simple Subtraction",
            cost(&[generic(1), u()]),
            CardType::Instant,
            perpetual_pump(tgt(R::Creature), -3, 0),
        ))),
        ..legend(creature("Zimone the Calculating", cost(&[u(), b()]), vec![C::Human, C::Warlock], -1, 4))
    }
}
