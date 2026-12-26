//! Unfinity's sticker cards (CR 123): tickets, and name, art, ability and power/toughness stickers.
//! Tests in `tests/recent_b/cmdr_dec23_k.rs`.

use super::cmdr_kit::{
    act, arc, aura, card, creature, dmg, each, enchanted, equipment, filtered, gain_by, grant_eot, grow, may, n,
    on, on_self, pump, pump_by, seq, stat, subject, tap_act, tgt, up_to, when, yours,
};
use crate::card::{
    CardDefinition, CardType, CounterType, CreatureType, DynamicPt, EquipBonus, EventKind, EventScope, Keyword,
    Predicate, SelectionRequirement as R, Supertype, TriggeredAbility, WardCost, Zone,
};
use crate::effect::shortcut::{choose_one_then, chosen_one, etb, mint_treasures, target_n};
use crate::effect::{
    DelayedTriggerKind, Duration, Effect, KeywordAct, LookPick, PlayerRef, Selector, StaticEffect, StickerMeasure,
    StickerPut, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{ManaCost, b, cost, g, generic, r, u, w, x};
use crate::sticker::StickerKinds as K;

fn tickets(amount: u32) -> Effect {
    Effect::GainTickets { who: PlayerRef::You, amount }
}

/// "You may put a sticker on a nonland permanent you own."
fn sticker() -> Effect {
    Effect::PutSticker(Box::default())
}

/// "You may put a [kind] sticker on [on]."
fn put(kinds: K, on: Selector) -> Effect {
    Effect::PutSticker(Box::new(StickerPut { on, kinds, ..StickerPut::default() }))
}

/// "You may put a name sticker on it", its words ranked by what the card counts.
fn name_it(names_by: StickerMeasure) -> Effect {
    Effect::PutSticker(Box::new(StickerPut {
        on: Selector::This,
        kinds: K::NAME,
        names_by,
        ..StickerPut::default()
    }))
}

/// "You get {TK}.., then you may put a sticker on a nonland permanent you own."
fn ticketed(amount: u32) -> Effect {
    seq(vec![tickets(amount), sticker()])
}

/// The number of unique vowels on that sticker.
fn vowels() -> Value {
    Value::NameStickerUniqueVowels
}

fn on_this(measure: StickerMeasure) -> Value {
    Value::StickersOn(arc(Selector::This), measure)
}

/// "Whenever you put a [kind] sticker on [filter]".
fn placed(kinds: K, filter: R, effect: Effect) -> TriggeredAbility {
    filtered(on(EventKind::Performed(KeywordAct::StickerPlaced(kinds)), EventScope::YourControl, effect), subject(filter))
}

/// "Whenever you put a sticker on this enchantment".
fn placed_here(effect: Effect) -> TriggeredAbility {
    filtered(
        on(EventKind::Performed(KeywordAct::StickerPlaced(K::ANY)), EventScope::YourControl, effect),
        Predicate::TriggerSourceIsSelf,
    )
}

/// "Whenever you put a [kind] sticker on a creature, you may return this card from your graveyard to your hand."
fn comes_back(kinds: K) -> TriggeredAbility {
    filtered(
        on(
            EventKind::Performed(KeywordAct::StickerPlaced(kinds)),
            EventScope::FromYourGraveyard,
            may(
                "Return this card from your graveyard to your hand?",
                Effect::Move { what: Selector::This, to: ZoneDest::Hand(PlayerRef::You) },
            ),
        ),
        subject(R::Creature),
    )
}

/// "This creature has [keyword] as long as you control a stickered permanent."
fn sticker_fan(name: &'static str, mana: ManaCost, types: Vec<CreatureType>, p: i32, t: i32, keyword: Keyword) -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "This creature has a keyword as long as you control a stickered permanent.",
            StaticEffect::SelfHasKeywordWhilePredicate {
                keyword,
                condition: Predicate::SelectorExists(each(yours(R::HasSticker(K::ANY)))),
            },
        )],
        ..creature(name, mana, types, p, t)
    }
}

/// "When this creature enters, you get {TK}.., then you may put a sticker on a nonland permanent you own."
fn performer(
    name: &'static str,
    mana: ManaCost,
    types: Vec<CreatureType>,
    p: i32,
    t: i32,
    amount: u32,
    keywords: Vec<Keyword>,
) -> CardDefinition {
    CardDefinition {
        keywords,
        triggered_abilities: vec![etb(ticketed(amount))],
        ..creature(name, mana, types, p, t)
    }
}

/// Aerialephant — {3}{W} 3/2. Flying; enters: {TK}, then a sticker.
pub fn aerialephant() -> CardDefinition {
    performer(
        "Aerialephant",
        cost(&[generic(3), w()]),
        vec![CreatureType::Elephant, CreatureType::Performer],
        3,
        2,
        1,
        vec![Keyword::Flying],
    )
}

/// A Good Day to Pie — {1}{W} Instant. Tap up to two target creatures. Whenever you put a name sticker on a creature,
/// you may return this card from your graveyard to your hand.
pub fn a_good_day_to_pie() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![comes_back(K::NAME)],
        ..card(
            "A Good Day to Pie",
            cost(&[generic(1), w()]),
            CardType::Instant,
            up_to(2, R::Creature, Effect::Tap { what: Selector::Target(0) }),
        )
    }
}

/// Ambassador Blorpityblorpboop — {3}{G}{U} 3/3 legend. Enters: {TK}{TK}{TK}, then a sticker. Each combat, you may
/// have its base power and toughness become the total power and toughness of the stickers on permanents you control.
pub fn ambassador_blorpityblorpboop() -> CardDefinition {
    let total = |m| Value::StickersOn(arc(each(R::ControlledByYou)), m);
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        triggered_abilities: vec![
            etb(ticketed(3)),
            on(
                EventKind::StepBegins(TurnStep::BeginCombat),
                EventScope::AnyPlayer,
                may(
                    "Set its base power and toughness to your stickers' totals?",
                    Effect::SetBasePT {
                        what: Selector::This,
                        power: total(StickerMeasure::Power),
                        toughness: total(StickerMeasure::Toughness),
                        duration: Duration::Permanent,
                    },
                ),
            ),
        ],
        ..creature(
            "Ambassador Blorpityblorpboop",
            cost(&[generic(3), g(), u()]),
            vec![CreatureType::Alien, CreatureType::Advisor, CreatureType::Guest],
            3,
            3,
        )
    }
}

/// Baaallerina — {3}{U} 3/3 flier. Enters: a name sticker on a nonland permanent you own. {2}{U}: another target
/// creature with a name sticker on it gains flying until end of turn.
pub fn baaallerina() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(put(K::NAME, StickerPut::default().on))],
        activated_abilities: vec![act(
            cost(&[generic(2), u()]),
            grant_eot(tgt(R::Creature.and(R::HasSticker(K::NAME)).and(R::OtherThanSource)), Keyword::Flying),
        )],
        ..creature("Baaallerina", cost(&[generic(3), u()]), vec![CreatureType::Sheep, CreatureType::Performer], 3, 3)
    }
}

/// _____ Balls of Fire — {3}{R} Enchantment. Enters: you may put a name sticker on it. Whenever you put a sticker on
/// it, it deals damage equal to the number of o's in name stickers on it to any target.
pub fn blank_balls_of_fire() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(name_it(StickerMeasure::Letter('o'))),
            placed_here(dmg(crate::effect::shortcut::target_any(), on_this(StickerMeasure::Letter('o')))),
        ],
        ..card("_____ Balls of Fire", cost(&[generic(3), r()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Big Winner — {3}{R} 5/2. Trample as long as you control a stickered permanent.
pub fn big_winner() -> CardDefinition {
    sticker_fan(
        "Big Winner",
        cost(&[generic(3), r()]),
        vec![CreatureType::Ogre, CreatureType::Warrior, CreatureType::Guest],
        5,
        2,
        Keyword::Trample,
    )
}

/// Bioluminary — {2}{U} 1/3. Combat damage to a player: {TK}{TK}, then a sticker.
pub fn bioluminary() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_self(EventKind::DealsCombatDamageToPlayer, ticketed(2))],
        ..creature("Bioluminary", cost(&[generic(2), u()]), vec![CreatureType::Merfolk, CreatureType::Performer], 1, 3)
    }
}

/// _____ Bird Gets the Worm — {3}{W}{W} 2/4 flier. Enters: you may put a name sticker on it; gain life equal to its
/// unique vowels.
pub fn blank_bird_gets_the_worm() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(seq(vec![name_it(StickerMeasure::UniqueVowels), gain_by(vowels())]))],
        ..creature(
            "_____ Bird Gets the Worm",
            cost(&[generic(3), w(), w()]),
            vec![CreatureType::Bird, CreatureType::Guest],
            2,
            4,
        )
    }
}

/// Carnival Carnivore — {5}{B} 4/6. Deathtouch; enters: {TK}, then a sticker.
pub fn carnival_carnivore() -> CardDefinition {
    performer(
        "Carnival Carnivore",
        cost(&[generic(5), b()]),
        vec![CreatureType::Alien, CreatureType::Crab, CreatureType::Horror],
        4,
        6,
        1,
        vec![Keyword::Deathtouch],
    )
}

/// Chicken Troupe — {1}{G} 2/2. Ward {2}; enters: {TK}, then a sticker.
pub fn chicken_troupe() -> CardDefinition {
    performer(
        "Chicken Troupe",
        cost(&[generic(1), g()]),
        vec![CreatureType::Bird, CreatureType::Performer],
        2,
        2,
        1,
        vec![Keyword::Ward(WardCost::Mana(cost(&[generic(2)])))],
    )
}

/// Clandestine Chameleon — {3}{G} 4/3. Enters: {TK}{TK}, then a sticker. It has all abilities of ability stickers on
/// other permanents you own and cards in your graveyard.
pub fn clandestine_chameleon() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Clandestine Chameleon has all abilities of ability stickers on other permanents you own and cards in your graveyard.",
            StaticEffect::BorrowsAbilityStickers { equipped: false },
        )],
        ..performer(
            "Clandestine Chameleon",
            cost(&[generic(3), g()]),
            vec![CreatureType::Lizard, CreatureType::Guest],
            4,
            3,
            2,
            vec![],
        )
    }
}

/// Croakid Amphibonaut — {4}{U} 4/3. Flying as long as you control a stickered permanent.
pub fn croakid_amphibonaut() -> CardDefinition {
    sticker_fan(
        "Croakid Amphibonaut",
        cost(&[generic(4), u()]),
        vec![CreatureType::Frog, CreatureType::Guest],
        4,
        3,
        Keyword::Flying,
    )
}

/// Fight the _____ Fight — {1}{G} Aura (creature you control). Enters: you may put a name sticker on it; when you do,
/// the enchanted creature fights up to one target creature you don't control. +0/+2 for each name sticker on it with
/// eight or more letters.
pub fn fight_the_blank_fight() -> CardDefinition {
    let long = StickerMeasure::NamesLongerThan(8);
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![
            name_it(long),
            when(
                Predicate::ValueAtLeast(vowels(), n(1)),
                Effect::ReflexiveTrigger {
                    body: Box::new(Effect::OptionalTargets {
                        min: 0,
                        body: Box::new(Effect::Fight {
                            attacker: enchanted(),
                            defender: tgt(R::Creature.and(R::ControlledByYou.negate())),
                        }),
                    }),
                },
            ),
        ]))],
        static_abilities: vec![stat(
            "Enchanted creature gets +0/+2 for each name sticker on this Aura with eight or more letters.",
            StaticEffect::PumpPTByValue {
                applies_to: enchanted(),
                power: Value::ZERO,
                toughness: Value::Times(arc(n(2)), arc(on_this(long))),
            },
        )],
        ..aura(
            "Fight the _____ Fight",
            cost(&[generic(1), g()]),
            yours(R::Creature),
            EquipBonus::default(),
        )
    }
}

/// Finishing Move — {2}{G} Sorcery. {TK}{TK}, then a sticker. Target creature you control deals damage equal to its
/// power to target creature you don't control.
pub fn finishing_move() -> CardDefinition {
    card(
        "Finishing Move",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        seq(vec![
            tickets(2),
            sticker(),
            Effect::DealDamageEqualToPower {
                source: tgt(yours(R::Creature)),
                target: Selector::TargetFiltered { slot: 1, filter: R::Creature.and(R::ControlledByYou.negate()) },
            },
        ]),
    )
}

/// Glitterflitter — {2}{U} 2/2 flier. Enters: {TK}, then a sticker.
pub fn glitterflitter() -> CardDefinition {
    performer(
        "Glitterflitter",
        cost(&[generic(2), u()]),
        vec![CreatureType::Faerie, CreatureType::Performer],
        2,
        2,
        1,
        vec![Keyword::Flying],
    )
}

/// Goblin Airbrusher — {1}{R} 2/1. Whenever you place a sticker, create a Treasure; two for an art sticker.
pub fn goblin_airbrusher() -> CardDefinition {
    let placed = |kinds, count| {
        on(EventKind::Performed(KeywordAct::StickerPlaced(kinds)), EventScope::YourControl, mint_treasures(count))
    };
    CardDefinition {
        triggered_abilities: vec![placed(K::NAME.or(K::ABILITY).or(K::PT), 1), placed(K::ART, 2)],
        ..creature(
            "Goblin Airbrusher",
            cost(&[generic(1), r()]),
            vec![CreatureType::Goblin, CreatureType::Employee],
            2,
            1,
        )
    }
}

/// Grabby Tabby — {3}{G} 4/3. Vigilance as long as you control a stickered permanent.
pub fn grabby_tabby() -> CardDefinition {
    sticker_fan(
        "Grabby Tabby",
        cost(&[generic(3), g()]),
        vec![CreatureType::Cat, CreatureType::Guest],
        4,
        3,
        Keyword::Vigilance,
    )
}

/// Last Voyage of the _____ — {3}{B} Enchantment. Enters: you may put a name sticker on it, then it becomes an Aura
/// with enchant creature; return a creature card from your graveyard to the battlefield and attach it. +2/+0 for each
/// name sticker on it with seven or fewer letters. When it leaves, sacrifice the enchanted creature.
pub fn last_voyage_of_the_blank() -> CardDefinition {
    let short = StickerMeasure::NamesUpTo(7);
    CardDefinition {
        triggered_abilities: vec![
            etb(seq(vec![
                name_it(short),
                Effect::SourceBecomesAura,
                choose_one_then(
                    Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: R::Creature },
                    PlayerRef::You,
                    seq(vec![
                        Effect::Move {
                            what: chosen_one(),
                            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
                        },
                        Effect::Attach { what: Selector::This, to: Selector::LastMoved },
                    ]),
                ),
            ])),
            on_self(
                EventKind::PermanentLeavesBattlefield,
                Effect::SacrificePermanent { what: enchanted() },
            ),
        ],
        static_abilities: vec![stat(
            "Enchanted creature gets +2/+0 for each name sticker on this Aura with seven or fewer letters.",
            StaticEffect::PumpPTByValue {
                applies_to: enchanted(),
                power: Value::Times(arc(n(2)), arc(on_this(short))),
                toughness: Value::ZERO,
            },
        )],
        ..card("Last Voyage of the _____", cost(&[generic(3), b()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Lineprancers — {1}{G} 2/2. Enters: {TK}{TK}, then a P/T sticker on a creature you own. {3}{G}: target creature you
/// don't control blocks target creature you control with a P/T sticker on it other than this one this turn if able.
pub fn lineprancers() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![
            tickets(2),
            put(K::PT, each(R::Creature.and(R::OwnedByYou))),
        ]))],
        activated_abilities: vec![act(
            cost(&[generic(3), g()]),
            Effect::MustBlockTarget {
                blocker: tgt(R::Creature.and(R::ControlledByYou.negate())),
                attacker: Selector::TargetFiltered {
                    slot: 1,
                    filter: yours(R::Creature.and(R::HasSticker(K::PT)).and(R::OtherThanSource)),
                },
            },
        )],
        ..creature(
            "Lineprancers",
            cost(&[generic(1), g()]),
            vec![CreatureType::Centaur, CreatureType::Performer],
            2,
            2,
        )
    }
}

/// Make a _____ Splash — {2}{U} Enchantment, flash. Enters: you may put a name sticker on it. Whenever you put a
/// sticker on it, tap up to X target creatures, where X is the number of u's in name stickers on it.
pub fn make_a_blank_splash() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![
            etb(name_it(StickerMeasure::Letter('u'))),
            placed_here(Effect::CapTargetsAt {
                amount: on_this(StickerMeasure::Letter('u')),
                body: Box::new(up_to(20, R::Creature, Effect::Tap { what: Selector::Target(0) })),
            }),
        ],
        ..card("Make a _____ Splash", cost(&[generic(2), u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Minotaur de Force — {1}{R} 2/1. Haste; enters: {TK}, then a sticker.
pub fn minotaur_de_force() -> CardDefinition {
    performer(
        "Minotaur de Force",
        cost(&[generic(1), r()]),
        vec![CreatureType::Minotaur, CreatureType::Performer],
        2,
        1,
        1,
        vec![Keyword::Haste],
    )
}

/// _____-o-saurus — {4}{G}{G} 3/3 trample. Enters: you may put a name sticker on it; a +1/+1 counter on it for each
/// unique vowel on that sticker.
pub fn blank_o_saurus() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![etb(seq(vec![
            name_it(StickerMeasure::UniqueVowels),
            Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: vowels() },
        ]))],
        ..creature(
            "_____-o-saurus",
            cost(&[generic(4), g(), g()]),
            vec![CreatureType::Alien, CreatureType::Dinosaur],
            3,
            3,
        )
    }
}

/// Park Bleater — {2}{W} 2/2. Whenever another creature you own enters, {TK}. {W}, {T}: you may put a sticker on a
/// creature you own that entered this turn.
pub fn park_bleater() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(EventKind::EntersBattlefield, EventScope::AnyPlayer, tickets(1)),
            subject(R::Creature.and(R::OwnedByYou).and(R::OtherThanSource)),
        )],
        activated_abilities: vec![tap_act(
            cost(&[w()]),
            put(K::ANY, each(R::Creature.and(R::OwnedByYou).and(R::EnteredThisTurn))),
        )],
        ..creature("Park Bleater", cost(&[generic(2), w()]), vec![CreatureType::Goat, CreatureType::Employee], 2, 2)
    }
}

/// Pin Collection — {X}{W} Equipment. Enters: you may put an ability sticker with ticket cost X or less on it without
/// paying. Equipped creature gets +1/+1 and has all abilities of ability stickers on it. Equip {2}.
pub fn pin_collection() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(2)]))],
        triggered_abilities: vec![etb(Effect::PutSticker(Box::new(StickerPut {
            on: Selector::This,
            kinds: K::ABILITY,
            free_up_to: Some(Value::XFromCost),
            ..StickerPut::default()
        })))],
        static_abilities: vec![stat(
            "Equipped creature has all abilities of ability stickers on this Equipment.",
            StaticEffect::BorrowsAbilityStickers { equipped: true },
        )],
        ..equipment(
            "Pin Collection",
            cost(&[x(), w()]),
            EquipBonus { power: 1, toughness: 1, ..Default::default() },
        )
    }
}

/// Prize Wall — {1}{U} 0/4 defender. {U}, {T}: {TK}. {4}{U}, {T}: a sticker, as a sorcery.
pub fn prize_wall() -> CardDefinition {
    let mut stick = tap_act(cost(&[generic(4), u()]), sticker());
    stick.sorcery_speed = true;
    CardDefinition {
        keywords: vec![Keyword::Defender],
        activated_abilities: vec![tap_act(cost(&[u()]), tickets(1)), stick],
        ..creature("Prize Wall", cost(&[generic(1), u()]), vec![CreatureType::Wall], 0, 4)
    }
}

/// Proficient Pyrodancer — {2}{R} 2/3. Enters: an art sticker on a nonland permanent you own. {2}{R}: another target
/// creature with an art sticker on it gets +2/+0 and gains menace until end of turn.
pub fn proficient_pyrodancer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(put(K::ART, StickerPut::default().on))],
        activated_abilities: vec![act(
            cost(&[generic(2), r()]),
            seq(vec![
                pump(tgt(R::Creature.and(R::HasSticker(K::ART)).and(R::OtherThanSource)), 2, 0),
                grant_eot(target_n(0), Keyword::Menace),
            ]),
        )],
        ..creature(
            "Proficient Pyrodancer",
            cost(&[generic(2), r()]),
            vec![CreatureType::Human, CreatureType::Performer],
            2,
            3,
        )
    }
}

/// Robo-Piñata — {2}{W} 2/1 artifact creature. Dies: {TK}{TK}, or a sticker.
pub fn robo_pinata() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![on_self(EventKind::CreatureDied, Effect::ChooseMode(vec![tickets(2), sticker()]))],
        ..creature("Robo-Piñata", cost(&[generic(2), w()]), vec![CreatureType::Clown, CreatureType::Robot], 2, 1)
    }
}

/// _____ _____ Rocketship — {4} 2/3 Vehicle, flying. Enters: up to two name stickers on it. Attacks: choose a letter;
/// +1/+1 for each name sticker on it that begins with that letter. Crew 2.
pub fn blank_rocketship() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Crew(2)],
        power: 2,
        toughness: 3,
        subtypes: crate::card::Subtypes {
            artifact_subtypes: vec![crate::card::ArtifactSubtype::Vehicle],
            ..Default::default()
        },
        triggered_abilities: vec![
            etb(Effect::PutSticker(Box::new(StickerPut {
                on: Selector::This,
                kinds: K::NAME,
                count: 2,
                ..StickerPut::default()
            }))),
            on_self(EventKind::Attacks, Effect::PumpPerStickerLetter { what: Selector::This }),
        ],
        ..card("_____ _____ Rocketship", cost(&[generic(4)]), CardType::Artifact, Effect::Noop)
    }
}

/// Roxi, Publicist to the Stars — {2}{U}{R} */4 legendary flier. Its power is the permanents you control and the cards
/// in your graveyard with an art sticker. Enters: up to two art stickers among one or two nonland permanents you own.
pub fn roxi_publicist_to_the_stars() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        keywords: vec![Keyword::Flying],
        dynamic_pt: Some(DynamicPt::Stickered { kinds: K::ART, base_t: 4 }),
        triggered_abilities: vec![etb(Effect::PutSticker(Box::new(StickerPut {
            kinds: K::ART,
            count: 2,
            ..StickerPut::default()
        })))],
        ..creature(
            "Roxi, Publicist to the Stars",
            cost(&[generic(2), u(), r()]),
            vec![CreatureType::Human, CreatureType::Employee],
            0,
            4,
        )
    }
}

/// Sanguine Sipper — {1}{W} 3/1. Lifelink as long as you control a stickered permanent.
pub fn sanguine_sipper() -> CardDefinition {
    sticker_fan(
        "Sanguine Sipper",
        cost(&[generic(1), w()]),
        vec![CreatureType::Vampire, CreatureType::Guest],
        3,
        1,
        Keyword::Lifelink,
    )
}

/// Scampire — {2}{B} 1/3. Enters: {TK}, then a sticker on a creature card in your graveyard. {3}{B}: return target
/// creature card with a sticker on it from your graveyard to the battlefield with haste; exile it at the next end step.
/// Only as a sorcery.
pub fn scampire() -> CardDefinition {
    let mut raise = act(
        cost(&[generic(3), b()]),
        seq(vec![
            Effect::Move {
                what: tgt(R::Creature.and(R::HasSticker(K::ANY)).from_your_graveyard()),
                to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
            },
            Effect::GrantKeyword { what: target_n(0), keyword: Keyword::Haste, duration: Duration::Permanent },
            Effect::DelayUntil {
                kind: DelayedTriggerKind::NextEndStep,
                body: Box::new(Effect::Exile { what: target_n(0) }),
            },
        ]),
    );
    raise.sorcery_speed = true;
    let buried = Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: R::Creature };
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![tickets(1), put(K::ANY, buried)]))],
        activated_abilities: vec![raise],
        ..creature("Scampire", cost(&[generic(2), b()]), vec![CreatureType::Vampire, CreatureType::Employee], 1, 3)
    }
}

/// Scared Stiff — {2}{B} 3/2. Menace as long as you control a stickered permanent.
pub fn scared_stiff() -> CardDefinition {
    sticker_fan(
        "Scared Stiff",
        cost(&[generic(2), b()]),
        vec![CreatureType::Zombie, CreatureType::Coward, CreatureType::Guest],
        3,
        2,
        Keyword::Menace,
    )
}

/// Stiltstrider — {3}{G}{G} 5/4. Reach; enters: {TK}{TK}, then a sticker.
pub fn stiltstrider() -> CardDefinition {
    performer(
        "Stiltstrider",
        cost(&[generic(3), g(), g()]),
        vec![CreatureType::Rhino, CreatureType::Performer],
        5,
        4,
        2,
        vec![Keyword::Reach],
    )
}

/// Sword-Swallowing Seraph — {4}{W}{W} 4/4 flying, vigilance. Enters: a name sticker on a nonland permanent you own.
/// {1}{W}, {T}: a +1/+1 counter on another target creature with a name sticker on it, as a sorcery.
pub fn sword_swallowing_seraph() -> CardDefinition {
    let mut feed = tap_act(
        cost(&[generic(1), w()]),
        grow(tgt(R::Creature.and(R::HasSticker(K::NAME)).and(R::OtherThanSource)), 1),
    );
    feed.sorcery_speed = true;
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Vigilance],
        triggered_abilities: vec![etb(put(K::NAME, StickerPut::default().on))],
        activated_abilities: vec![feed],
        ..creature(
            "Sword-Swallowing Seraph",
            cost(&[generic(4), w(), w()]),
            vec![CreatureType::Angel, CreatureType::Performer],
            4,
            4,
        )
    }
}

/// Ticketomaton — {3} 2/2 artifact creature. Enters: {TK}, then a sticker.
pub fn ticketomaton() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..performer("Ticketomaton", cost(&[generic(3)]), vec![CreatureType::Robot], 2, 2, 1, vec![])
    }
}

/// _____ _____ _____ Trespasser — {1}{U} 2/1. Enters: you may put a name sticker on it. {3}{U}: +1/+0 until end of
/// turn for each name sticker on it; it can't be blocked this turn.
pub fn blank_trespasser() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(name_it(StickerMeasure::Names))],
        activated_abilities: vec![act(
            cost(&[generic(3), u()]),
            seq(vec![
                pump_by(Selector::This, on_this(StickerMeasure::Names), Value::ZERO),
                grant_eot(Selector::This, Keyword::Unblockable),
            ]),
        )],
        ..creature(
            "_____ _____ _____ Trespasser",
            cost(&[generic(1), u()]),
            vec![CreatureType::Human, CreatureType::Rogue, CreatureType::Guest],
            2,
            1,
        )
    }
}

/// Tusk and Whiskers — {3}{G}{W} 4/4 legend. Whenever you put an ability sticker on a creature, a +1/+1 counter on it.
/// {2}{G}{W}, {T}: {TK}; you may put a sticker on a nonland permanent you own.
pub fn tusk_and_whiskers() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        triggered_abilities: vec![placed(K::ABILITY, R::Creature, grow(Selector::TriggerSource, 1))],
        activated_abilities: vec![tap_act(cost(&[generic(2), g(), w()]), ticketed(1))],
        ..creature(
            "Tusk and Whiskers",
            cost(&[generic(3), g(), w()]),
            vec![CreatureType::Elephant, CreatureType::Mouse, CreatureType::Performer],
            4,
            4,
        )
    }
}

/// Unlawful Entry — {1}{U} Instant. Target creature gets +1/+0 and gains flying until end of turn. Whenever you put an
/// art sticker on a creature, you may return this card from your graveyard to your hand.
pub fn unlawful_entry() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![comes_back(K::ART)],
        ..card(
            "Unlawful Entry",
            cost(&[generic(1), u()]),
            CardType::Instant,
            seq(vec![pump(tgt(R::Creature), 1, 0), grant_eot(target_n(0), Keyword::Flying)]),
        )
    }
}

/// Wicker Picker — {3} 2/3 artifact creature. Creature spells you cast have sticker kicker {1} (CR 702.33h).
pub fn wicker_picker() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        static_abilities: vec![stat(
            "Creature spells you cast have sticker kicker {1}.",
            StaticEffect::CreatureSpellsHaveStickerKicker { generic: 1 },
        )],
        ..creature("Wicker Picker", cost(&[generic(3)]), vec![CreatureType::Scarecrow, CreatureType::Guest], 2, 3)
    }
}

/// Wizards of the _____ — {2}{U}{U} 3/1. Enters: you may put a name sticker on it, then look at the top X cards of
/// your library, X its unique vowels; one to hand, the rest on the bottom in any order.
pub fn wizards_of_the_blank() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![
            name_it(StickerMeasure::UniqueVowels),
            Effect::LookPickToHand(Box::new(LookPick { who: PlayerRef::You, count: vowels(), ..Default::default() })),
        ]))],
        ..creature(
            "Wizards of the _____",
            cost(&[generic(2), u(), u()]),
            vec![CreatureType::Human, CreatureType::Wizard, CreatureType::Performer],
            3,
            1,
        )
    }
}

/// Wolf in _____ Clothing — {3}{B} 2/3. Enters: you may put a name sticker on it. When you do, up to X target
/// creatures each get -1/-1 until end of turn, X the unique vowels on that sticker.
pub fn wolf_in_blank_clothing() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(seq(vec![
            name_it(StickerMeasure::UniqueVowels),
            when(
                Predicate::ValueAtLeast(vowels(), n(1)),
                Effect::ReflexiveTrigger {
                    body: Box::new(Effect::CapTargetsAt {
                        amount: vowels(),
                        body: Box::new(up_to(20, R::Creature, pump(Selector::Target(0), -1, -1))),
                    }),
                },
            ),
        ]))],
        ..creature(
            "Wolf in _____ Clothing",
            cost(&[generic(3), b()]),
            vec![CreatureType::Wolf, CreatureType::Guest],
            2,
            3,
        )
    }
}
