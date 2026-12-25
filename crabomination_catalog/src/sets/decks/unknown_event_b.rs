//! The Unknown Event's playtest creatures. Tests in `tests/recent_b/unknown_event.rs`.

use std::sync::Arc;

use super::alchemy_kit::{begin_combat, conjure, enters_yours, legend, on_combat_damage, to_your_hand};
use super::cmdr_kit::{
    act, arc, color, control, counters_on, creature, dmg, each, filtered, gain, grant_eot, grow, how_many,
    kind, may, mint, n, named, not, on, on_self, pump, pump_by, put, seq, stat, subject, tap_act, tgt, token, up_to, upkeep, when,
    you_cast, yours,
};
use super::playtest_kit::*;
use super::unknown_event_a::{gold_token, lord, plain_copy, random_token};
use crate::card::{
    ActivatedAbility, Adventure, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EnchantmentSubtype, EquipBonus,
    EventKind, EventScope, Keyword, LandType, Predicate, SelectionRequirement as R, SoulbondBonus, Subtypes, TokenDefinition,
};
use crate::effect::shortcut::{self, etb, on_attack, scavenge};
use crate::effect::{Duration, Effect, LookPick, PlayerRef, Selector, StaticEffect, Value, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{Color, b, cost, g, generic, r, u, w, x};
use crabomination_base::tokens::{food_token, lander_token, treasure_token};

fn role(name: &str, bonus: EquipBonus) -> Arc<TokenDefinition> {
    arc(TokenDefinition {
        name: name.into(),
        card_types: vec![CardType::Enchantment],
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Aura, EnchantmentSubtype::Role], ..Default::default() },
        equipped_bonus: Some(bonus),
        ..Default::default()
    })
}

/// "Create a [role] attached to up to one other target creature you control."
fn role_on(filter: R, optional: bool, definition: Arc<TokenDefinition>) -> Effect {
    let make = Effect::CreateTokenAttachedTo { target: tgt(filter.clone()), definition: definition.clone() };
    if optional {
        up_to(1, filter, Effect::CreateTokenAttachedTo { target: Selector::Target(0), definition })
    } else {
        make
    }
}

/// Strixhaven Film Student // Cut — {4}{R} 4/3, prepared when a legend of yours connects. Cut: {1}{R}, 4 damage to a creature.
pub fn strixhaven_film_student() -> CardDefinition {
    CardDefinition {
        prepare_spell: Some(Arc::new(sorcery("Cut", cost(&[generic(1), r()]), dmg(tgt(R::Creature), n(4))))),
        triggered_abilities: vec![filtered(
            on(EventKind::DealsCombatDamageToPlayer, EventScope::YourControl, put(Selector::This, CounterType::Prepared, 1)),
            subject(R::Creature.and(R::HasSupertype(crate::card::Supertype::Legendary))),
        )],
        ..creature("Strixhaven Film Student", cost(&[generic(4), r()]), vec![C::Human, C::Advisor], 4, 3)
    }
}

/// Shroomsday, Feast Spoiler — {3}{B}{G} 4/5, +X/+X for the poison among players. Each upkeep: a Food that spoils in two turns.
pub fn shroomsday_feast_spoiler() -> CardDefinition {
    let you = || PlayerRef::You;
    let spoiled = filtered(
        on_self(
            EventKind::CounterRemoved(CounterType::Time),
            seq(vec![super::cmdr_kit::lose(Selector::You, 3), Effect::AddPoison { who: Selector::You, amount: n(2) }]),
        ),
        Predicate::ValueAtMost(counters_on(Selector::This, CounterType::Time), n(0)),
    );
    let mut food = food_token();
    food.keywords.push(Keyword::Vanishing(2));
    food.triggered_abilities.push(spoiled);
    let feast = Effect::CreateToken { who: PlayerRef::ActivePlayer, count: n(1), definition: arc(food) };
    let poison = || Value::Sum(vec![Value::PoisonCountersOf(you()), Value::PoisonCountersAmong(PlayerRef::EachOpponent)]);
    legend(CardDefinition {
        static_abilities: vec![stat(
            "Shroomsday gets +X/+X, where X is the number of poison counters among players.",
            StaticEffect::PumpSelfByValue { amount: poison(), per_power: 1, per_toughness: 1 },
        )],
        triggered_abilities: vec![on(EventKind::StepBegins(TurnStep::Upkeep), EventScope::AnyPlayer, feast)],
        ..creature("Shroomsday, Feast Spoiler", cost(&[generic(3), b(), g()]), vec![C::Plant], 4, 5)
    })
}

/// Tarelily, Lovestruck Archer — {1}{G}{W} 2/3 soulbond. Elf and Dwarf spells cost {1} less. Paired: reach, and lifelink with a Dwarf.
pub fn tarelily_lovestruck_archer() -> CardDefinition {
    let dwarf = || Predicate::EntityMatches { what: Selector::SoulbondPartner, filter: kind(C::Dwarf) };
    let pair = || Selector::Both(arc(Selector::This), arc(Selector::SoulbondPartner));
    legend(CardDefinition {
        keywords: vec![Keyword::Soulbond],
        soulbond_bonus: Some(SoulbondBonus { keywords: vec![Keyword::Reach], ..Default::default() }),
        static_abilities: vec![
            stat(
                "Elf and/or Dwarf spells you cast cost {1} less to cast.",
                StaticEffect::CostReduction { filter: kind(C::Elf).or(kind(C::Dwarf)), amount: 1 },
            ),
            stat(
                "As long as this creature is paired with a Dwarf, both creatures have lifelink.",
                StaticEffect::WhileCondition {
                    condition: dwarf(),
                    inner: Box::new(StaticEffect::GrantKeyword { applies_to: pair(), keyword: Keyword::Lifelink }),
                },
            ),
        ],
        ..creature("Tarelily, Lovestruck Archer", cost(&[generic(1), g(), w()]), vec![C::Elf, C::Archer], 2, 3)
    })
}

/// Emerin, Shivan Angel — {4}{R}{W} 4/5 saddle 4. Your Angels and Dragons have flying, lifelink, ward {2} and firebreathing.
pub fn emerin_shivan_angel() -> CardDefinition {
    let flock = || R::Creature.and(kind(C::Angel).or(kind(C::Dragon)));
    let breath = act(cost(&[r()]), pump(Selector::This, 1, 0));
    let mut hit = on_combat_damage(mint(n(2), treasure_token()));
    hit.event = hit.event.with_filter(Predicate::SourceSaddled);
    let sold = filtered(
        on(EventKind::PermanentSacrificed, EventScope::YourControl, gain(2)),
        subject(R::HasArtifactSubtype(ArtifactSubtype::Treasure)),
    );
    legend(CardDefinition {
        keywords: vec![Keyword::Saddle(4)],
        static_abilities: vec![
            lord(
                "Angels and Dragons you control have flying, lifelink, and ward {2}.",
                flock(),
                0,
                0,
                vec![Keyword::Flying, Keyword::Lifelink, Keyword::Ward(crate::card::WardCost::Mana(cost(&[generic(2)])))],
            ),
            stat(
                "Angels and Dragons you control have \"{R}: This creature gets +1/+0 until end of turn.\"",
                StaticEffect::GrantActivatedAbility { applies_to: each(yours(flock())), ability: breath, condition: None },
            ),
        ],
        triggered_abilities: vec![sold, hit],
        ..creature("Emerin, Shivan Angel", cost(&[generic(4), r(), w()]), vec![C::Angel, C::Dragon], 4, 5)
    })
}

/// Drop Bear — {3}{R}{G} flash, haste, as big as your Forests and Bears. Enters: it fights up to one target creature.
pub fn drop_bear() -> CardDefinition {
    let size = || Value::Sum(vec![how_many(yours(R::HasLandType(LandType::Forest))), how_many(yours(kind(C::Bear)))]);
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Haste],
        static_abilities: vec![stat(
            "Drop Bear has power and toughness each equal to the number of Forests you control plus the number of Bears you control.",
            StaticEffect::SelfBasePtFromValue { power: size(), toughness: size() },
        )],
        triggered_abilities: vec![etb(up_to(
            1,
            R::Creature,
            Effect::Fight { attacker: Selector::This, defender: Selector::Target(0) },
        ))],
        ..creature("Drop Bear", cost(&[generic(3), r(), g()]), vec![C::Koala, C::Bear, C::Horror], 0, 0)
    }
}

/// Auntie Ant, Ant Auntie — {3}{R}{R} 7/7, multiblight 4. Attacks: a counter off any of your creatures is an Insect each.
pub fn auntie_ant_ant_auntie() -> CardDefinition {
    let insect = token("Insect", 1, 1, vec![Color::Green], vec![C::Insect]);
    let march = Effect::ForEachChosen {
        from: each(yours(R::Creature).and(R::WithAnyCounter)),
        body: Box::new(seq(vec![
            Effect::RemoveAnyCounter { what: Selector::TriggerSource },
            mint(n(1), insect),
        ])),
        headless_takes: Some(R::WithCounter(CounterType::MinusOneMinusOne)),
    };
    let spread = Effect::DistributeCountersAmong { what: each(yours(R::Creature)), total: n(4), counter: CounterType::MinusOneMinusOne };
    legend(CardDefinition {
        triggered_abilities: vec![etb(spread), on_attack(march)],
        ..creature("Auntie Ant, Ant Auntie", cost(&[generic(3), r(), r()]), vec![C::Goblin, C::Warlock], 7, 7)
    })
}

/// Brave Falconhawk — {3}{W} 3/3 flying. Brings the Contested Game Ball; attacks grow it by the points on yours.
pub fn brave_falconhawk() -> CardDefinition {
    let ball = "Contested Game Ball";
    let mut score = on_attack(grow_by(Selector::This, counters_on(each(yours(named(ball))), CounterType::Point)));
    score.event = score.event.with_filter(control(named(ball)));
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(random_token(&[ball])), shortcut::recheck_filter(score)],
        ..creature("Brave Falconhawk", cost(&[generic(3), w()]), vec![C::Bird], 3, 3)
    }
}

fn grow_by(what: Selector, amount: Value) -> Effect {
    Effect::AddCounter { what, kind: CounterType::PlusOnePlusOne, amount }
}

/// Lander Rizzi — {X}{G}{G} 1/1. Brings X Landers and is one: a +1/+1 counter for each Lander that enters.
pub fn lander_rizzi() -> CardDefinition {
    let is_lander = || R::HasArtifactSubtype(ArtifactSubtype::Lander);
    let fly = lander_token().activated_abilities;
    let mut d = legend(CardDefinition {
        triggered_abilities: vec![etb(mint(Value::XFromCost, lander_token())), enters_yours(is_lander(), grow(Selector::This, 1))],
        activated_abilities: fly,
        ..also(CardType::Artifact, creature("Lander Rizzi", cost(&[x(), g(), g()]), vec![C::Rogue], 1, 1))
    });
    d.subtypes.artifact_subtypes = vec![ArtifactSubtype::Lander];
    d
}

/// Rideable Mantis — {2}{W} 3/3 saddle 1. Blue riders give it flying, red ones trample, white ones untap it.
pub fn rideable_mantis() -> CardDefinition {
    let rider = |c| Predicate::EntityMatchesAny { what: Selector::CreaturesThatSaddledSource, filter: color(c) };
    CardDefinition {
        keywords: vec![Keyword::Saddle(1)],
        triggered_abilities: vec![on_attack(seq(vec![
            when(rider(Color::Blue), grant_eot(Selector::This, Keyword::Flying)),
            when(rider(Color::Red), grant_eot(Selector::This, Keyword::Trample)),
            when(rider(Color::White), super::cmdr_kit::untap(Selector::This)),
        ]))],
        ..creature("Rideable Mantis", cost(&[generic(2), w()]), vec![C::Insect, C::Mount], 3, 3)
    }
}

/// Red and Black Legac — {1}{B/R} 2/1. A deathtouch counter for black mana or a first strike counter for red, one of them. Upkeep: a
/// coin, and a Treasure for heads with deathtouch or tails with haste.
pub fn red_and_black_legac() -> CardDefinition {
    let spent = |color| Predicate::SourceCastWithColorSpent { color, at_least: 1 };
    let enter = |keyword| Effect::AddKeywordCounter { what: Selector::This, keyword, amount: n(1) };
    let (death, first) = (|| enter(Keyword::Deathtouch), || enter(Keyword::FirstStrike));
    let pick = Effect::If {
        cond: both(spent(Color::Black), spent(Color::Red)),
        then: Box::new(shortcut::your_choice_of([("Deathtouch", death()), ("First strike", first())])),
        else_: Box::new(seq(vec![when(spent(Color::Black), death()), when(spent(Color::Red), first())])),
    };
    let has = |k| Predicate::EntityMatches { what: Selector::This, filter: R::HasKeyword(k) };
    let gold = || mint(n(1), treasure_token());
    CardDefinition {
        as_enters_effect: Some(pick),
        triggered_abilities: vec![upkeep(Effect::FlipCoin {
            count: n(1),
            on_heads: Box::new(when(has(Keyword::Deathtouch), gold())),
            on_tails: Box::new(when(has(Keyword::Haste), gold())),
        })],
        ..creature(
            "Red and Black Legac",
            cost(&[generic(1), crate::mana::hybrid(Color::Black, Color::Red)]),
            vec![C::Lizard],
            2,
            1,
        )
    }
}

/// "Create a copy of one of the following, chosen at random. You may cast the copy without paying its mana cost."
fn free_copy(names: &[&str]) -> Effect {
    Effect::CastRandomCopyFree { filter: one_of(names) }
}

fn dragonmech(name: &'static str, kind: C, copies: &[&str]) -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_combat_damage(free_copy(copies))],
        ..also(CardType::Artifact, creature(name, cost(&[generic(5)]), vec![kind], 4, 4))
    }
}

/// Winter's Demonmech — {5} 4/4 flying. A hit is a free copy of a random winter.
pub fn winters_demonmech() -> CardDefinition {
    let winters = ["Early Winter", "Plunge into Winter", "Winterflame", "Winter Sky", "Winter's Grasp", "Winter's Intervention"];
    dragonmech("Winter's Demonmech", C::Horror, &winters)
}

/// Chandra's Dragonmech — {5} 4/4 flying. A hit is a free copy of a random card of Chandra's.
pub fn chandras_dragonmech() -> CardDefinition {
    let hers = [
        "Chandra's Fury",
        "Chandra's Ignition",
        "Chandra's Magmutt",
        "Chandra's Regulator",
        "Chandra's Spitfire",
        "Chandra's Outrage",
    ];
    dragonmech("Chandra's Dragonmech", C::Dragon, &hers)
}

/// MagicConsecrated Sphinx — {4}{U}{U} 4/6 flying. An opponent's draw: friends, a Clue, a Treasure, or sleep it off and start again.
pub fn magicconsecrated_sphinx() -> CardDefinition {
    let con = Effect::ChooseUnchosenMode {
        modes: vec![
            mint(n(1), token("Gamer", 1, 1, vec![], vec![C::Gamer])),
            shortcut::investigate(1),
            mint(n(1), treasure_token()),
            Effect::ExileAndReturnToOwner { what: Selector::This },
        ],
    };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on(EventKind::CardDrawn, EventScope::OpponentControl, con)],
        ..creature("MagicConsecrated Sphinx", cost(&[generic(4), u(), u()]), vec![C::Sphinx], 4, 6)
    }
}

/// Try-My-Deck Elemental — {3}{W} 4/3 flying. Your commander spells have demonstrate, and your commanders skip the legend rule.
pub fn try_my_deck_elemental() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![stat(
            "The \"legend rule\" doesn't apply to commanders you control.",
            StaticEffect::LegendRuleDoesntApplyToYourMatching(R::IsCommander),
        )],
        triggered_abilities: vec![you_cast(R::IsCommander, Effect::Demonstrate)],
        ..creature("Try-My-Deck Elemental", cost(&[generic(3), w()]), vec![C::Elemental], 4, 3)
    }
}

/// Genevieve, Conniving Dragon — {W}{U}{B}{R}{G} 5/5 flying. Each combat: the party die (d4, d8, d12, d20), that many Treasures.
pub fn genevieve_conniving_dragon() -> CardDefinition {
    let roll = |sides: u8| Effect::RollDie {
        sides,
        count: n(1),
        modifier: n(0),
        reroll_at_most: 0,
        ignore_lowest: 0,
        results: vec![(1, sides, mint(Value::LastDieRoll, treasure_token()))],
        on_doubles: None,
    };
    let party = |k, then: Effect, else_: Effect| Effect::If {
        cond: Predicate::ValueAtLeast(Value::PartyCount, n(k)),
        then: Box::new(then),
        else_: Box::new(else_),
    };
    let die = party(4, roll(20), party(3, roll(12), party(2, roll(8), party(1, roll(4), Effect::Noop))));
    legend(CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![begin_combat(die)],
        ..creature(
            "Genevieve, Conniving Dragon",
            cost(&[w(), u(), b(), r(), g()]),
            vec![C::Elder, C::Dragon, C::Gamer],
            5,
            5,
        )
    })
}

/// Really Charming Prince — {1}{U} 2/1 flying. Enters: a free copy of one of the four blue Charms of old, at random.
pub fn really_charming_prince() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(free_copy(&["Piracy Charm", "Sapphire Charm", "Trickery Charm", "Vision Charm"]))],
        ..creature("Really Charming Prince", cost(&[generic(1), u()]), vec![C::Faerie, C::Noble], 2, 1)
    }
}

/// Rankle, Master of Pranksters — {2}{B}{B} 3/3 flying, haste. A hit: everyone gets one of three pranksters.
pub fn rankle_master_of_pranksters() -> CardDefinition {
    let all = |name: &str| Effect::EachPlayerDoes { who: PlayerRef::EachPlayer, body: Box::new(random_token(&[name])) };
    legend(CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Haste],
        triggered_abilities: vec![on_combat_damage(Effect::ChooseModeAtRandom(vec![
            all("Glen Elendra Pranksters"),
            all("Pyretic Prankster"),
            all("Spiteful Prankster"),
        ]))],
        ..creature("Rankle, Master of Pranksters", cost(&[generic(2), b(), b()]), vec![C::Faerie, C::Rogue], 3, 3)
    })
}

/// Princess Snowfall — {4}{W}{R} 4/4 snow. Enters and each upkeep: a Seven Dwarves, and each Dwarf you control deals 1 to a target.
pub fn princess_snowfall() -> CardDefinition {
    let heigh_ho = || {
        let volley = Effect::EachDealsDamage { dealers: each(yours(kind(C::Dwarf))), to: shortcut::target_any(), amount: n(1) };
        seq(vec![random_token(&["Seven Dwarves"]), Effect::ReflexiveTrigger { body: Box::new(volley) }])
    };
    CardDefinition {
        supertypes: vec![crate::card::Supertype::Legendary, crate::card::Supertype::Snow],
        triggered_abilities: vec![etb(heigh_ho()), upkeep(heigh_ho())],
        ..creature("Princess Snowfall", cost(&[generic(4), w(), r()]), vec![C::Human, C::Noble], 4, 4)
    }
}

/// Slobad, Actually Just Fine — {1}{B}{R} 3/3. {1}, {T}, sacrifice another artifact or creature: a rebuilding counter.
/// {T}, three of them: Bosh, Iron Golem.
pub fn slobad_actually_just_fine() -> CardDefinition {
    let rebuilding = CounterType::Rebuilding;
    legend(CardDefinition {
        activated_abilities: vec![
            ActivatedAbility {
                sac_other_filter: Some((R::Artifact.or(R::Creature), 1)),
                ..tap_act(cost(&[generic(1)]), put(Selector::This, rebuilding, 1))
            },
            ActivatedAbility { remove_counter_cost: Some((rebuilding, 3)), ..tap_act(cost(&[]), random_token(&["Bosh, Iron Golem"])) },
        ],
        ..creature("Slobad, Actually Just Fine", cost(&[generic(1), b(), r()]), vec![C::Goblin, C::Artificer], 3, 3)
    })
}

/// Norin and Feldon — {1}{R} 2/2. {2}{R}, {T}: an artifact copy, hasty and skittish, of a creature card in your graveyard.
pub fn norin_and_feldon() -> CardDefinition {
    let vanish = || Effect::Exile { what: Selector::This };
    let mut raise = plain_copy(tgt(R::Creature.and(R::InYourGraveyard)), false);
    if let Effect::CreateTokenCopyOf { extra_card_types, extra_keywords, .. } = &mut raise {
        *extra_card_types = vec![CardType::Artifact];
        *extra_keywords = vec![Keyword::Haste];
    }
    let skittish = Effect::StampTokenCopyExceptions {
        artifact_subtypes: vec![],
        activated: vec![],
        triggered: vec![
            on(EventKind::SpellCast, EventScope::AnyPlayer, vanish()),
            on(EventKind::Attacks, EventScope::AnyPlayer, vanish()),
        ],
    };
    legend(CardDefinition {
        activated_abilities: vec![ActivatedAbility { sorcery_speed: true, ..tap_act(cost(&[generic(2), r()]), seq(vec![raise, skittish])) }],
        ..creature("Norin and Feldon", cost(&[generic(1), r()]), vec![C::Human, C::Warrior, C::Artificer], 2, 2)
    })
}

/// Growing Detective — {2}{G} 3/3. Upkeep: a +1/+1 counter (no commander here is ever secret).
pub fn growing_detective() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![upkeep(grow(Selector::This, 1))],
        ..creature("Growing Detective", cost(&[generic(2), g()]), vec![C::Dryad, C::Detective], 3, 3)
    }
}

/// Educated Detective — {3}{U} 2/4. {1}{U}, {T}: draw a card (a surveil while a commander of yours is secret, which none is).
pub fn educated_detective() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(cost(&[generic(1), u()]), draw(1))],
        ..creature("Educated Detective", cost(&[generic(3), u()]), vec![C::Weird, C::Detective], 2, 4)
    }
}

/// Demon Detective — {1}{B} 4/4 flying, castable while your commanders are all revealed: always.
pub fn demon_detective() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        ..creature("Demon Detective", cost(&[generic(1), b()]), vec![C::Demon, C::Detective], 4, 4)
    }
}

/// Aggressive Detective — {3}{R} 4/4. Attacks: 2 damage to each opponent (your commanders are revealed).
pub fn aggressive_detective() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(dmg(opponents(), n(2)))],
        ..creature("Aggressive Detective", cost(&[generic(3), r()]), vec![C::Minotaur, C::Detective], 4, 4)
    }
}

/// Illuminating Detective — {1}{W} 2/2. Enters: a flying counter, their commanders being revealed already.
pub fn illuminating_detective() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::AddKeywordCounter { what: Selector::This, keyword: Keyword::Flying, amount: n(1) })],
        ..creature("Illuminating Detective", cost(&[generic(1), w()]), vec![C::Insect, C::Detective], 2, 2)
    }
}

/// Wistful Puppeteer — {3}{U} 2/2. Enters: an Animated Role (a 4/4 artifact creature) on up to one noncreature artifact of yours. Your
/// artifact creatures connecting draw a card.
pub fn wistful_puppeteer() -> CardDefinition {
    let animated = role(
        "Animated Role",
        EquipBonus { set_base_pt: Some((4, 4)), add_card_types: vec![CardType::Creature], ..Default::default() },
    );
    let mut show = on(EventKind::DealsCombatDamageToPlayer, EventScope::YourControl, draw(1));
    show.event = show.event.with_filter(subject(R::Artifact.and(R::Creature)));
    show.event.once_per_batch = true;
    CardDefinition {
        triggered_abilities: vec![etb(role_on(yours(R::Artifact.and(R::Noncreature)), true, animated)), show],
        ..creature("Wistful Puppeteer", cost(&[generic(3), u()]), vec![C::Human, C::Artificer], 2, 2)
    }
}

/// Ratatwotwo — {3}{W} 2/2. Enters: a Chef Role (+1/+1, a Food an attack) on up to one other creature of yours. Chefs fight bigger by
/// its power.
pub fn ratatwotwo() -> CardDefinition {
    let chef = role(
        "Chef Role",
        EquipBonus { power: 1, toughness: 1, triggered_abilities: vec![on_attack(mint(n(1), food_token()))], ..Default::default() },
    );
    let chefs = || R::Creature.and(R::AttachedByMatching(arc(named("Chef Role"))));
    let heat = || {
        let power = || Value::NonNeg(arc(Value::PowerOf(arc(Selector::This))));
        pump_by(Selector::TriggerSource, power(), power())
    };
    legend(CardDefinition {
        triggered_abilities: vec![
            etb(role_on(yours(R::Creature).and(R::OtherThanSource), true, chef)),
            filtered(on(EventKind::Attacks, EventScope::YourControl, heat()), subject(chefs())),
            filtered(on(EventKind::Blocks, EventScope::YourControl, heat()), subject(chefs())),
        ],
        ..creature("Ratatwotwo", cost(&[generic(3), w()]), vec![C::Rat], 2, 2)
    })
}

/// Garruk's Lost Wolf // Hey, Has Anyone Seen Garruk? — {3}{G} 2/2 that brings a Huntsman Role (+1/+1, taps for {G}). {1}{G} Sorcery:
/// mill four, take back a creature or planeswalker.
pub fn garruks_lost_wolf() -> CardDefinition {
    let huntsman = role(
        "Huntsman Role",
        EquipBonus { power: 1, toughness: 1, activated_abilities: vec![crate::sets::tap_add(Color::Green)], ..Default::default() },
    );
    CardDefinition {
        triggered_abilities: vec![etb(role_on(yours(R::Creature).and(R::OtherThanSource), false, huntsman))],
        adventure: Some(Box::new(Adventure {
            name: "Hey, Has Anyone Seen Garruk?",
            cost: cost(&[generic(1), g()]),
            card_types: vec![CardType::Sorcery],
            effect: Effect::MillThenToHand {
                amount: n(4),
                filter: R::Creature.or(R::Planeswalker),
                otherwise: None,
                optional: false,
            },
        })),
        ..creature("Garruk's Lost Wolf", cost(&[generic(3), g()]), vec![C::Wolf], 2, 2)
    }
}

/// Rinta, Cousin of Sitka — {3}{U} 3/3. Playtest cards cost {1} less and draw a card.
pub fn rinta_cousin_of_sitka() -> CardDefinition {
    legend(CardDefinition {
        static_abilities: vec![stat(
            "Playtest cards you cast cost {1} less to cast.",
            StaticEffect::CostReduction { filter: R::IsPlaytest, amount: 1 },
        )],
        triggered_abilities: vec![you_cast(R::IsPlaytest, draw(1))],
        ..creature("Rinta, Cousin of Sitka", cost(&[generic(3), u()]), vec![C::Human, C::Wizard], 3, 3)
    })
}

/// Stika, Playtestress — {2}{W} 2/3. Once a turn, a playtest card cast draws a card.
pub fn stika_playtestress() -> CardDefinition {
    legend(CardDefinition {
        triggered_abilities: vec![super::alchemy_kit::once_each_turn(you_cast(R::IsPlaytest, draw(1)))],
        ..creature("Stika, Playtestress", cost(&[generic(2), w()]), vec![C::Human, C::Druid], 2, 3)
    })
}

/// Magic Designer — {2} 2/2. Enters: a playtest card from the top ten, revealed, into your hand.
pub fn magic_designer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::LookPickToHand(Box::new(LookPick {
            who: PlayerRef::You,
            count: n(10),
            pick_filter: Some(R::IsPlaytest),
            optional: true,
            rest_bottom_random: true,
            ..Default::default()
        })))],
        ..creature("Magic Designer", cost(&[generic(2)]), vec![C::Human, C::Gamer], 2, 2)
    }
}

/// Lord of Atlanta — {U}{U} 2/2. Other Merfolk and playtest creatures of yours get +1/+1 and townwalk.
pub fn lord_of_atlanta() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![lord(
            "Other Merfolk and playtest creatures you control get +1/+1 and have townwalk.",
            R::Creature.and(kind(C::Merfolk).or(R::IsPlaytest)).and(R::OtherThanSource),
            1,
            1,
            vec![Keyword::Landwalk(LandType::Town)],
        )],
        ..creature("Lord of Atlanta", cost(&[u(), u()]), vec![C::Merfolk, C::Gamer], 2, 2)
    }
}

/// Cinnamon, Seasoned Steed — {1} 1/1 Food Horse. Your other Food creatures have horsemanship. Each combat it may wake a Food as a Knight.
pub fn cinnamon_seasoned_steed() -> CardDefinition {
    let food = || R::HasArtifactSubtype(ArtifactSubtype::Food);
    let wake = may(
        "Put a +1/+1 counter on that Food and make it a Knight?",
        seq(vec![
            grow(tgt(yours(food()).and(R::Noncreature)), 1),
            Effect::BecomeCreature {
                what: Selector::Target(0),
                power: n(0),
                toughness: n(0),
                creature_types: vec![C::Knight],
                keywords: vec![],
                duration: Duration::Permanent,
            },
        ]),
    );
    let mut d = legend(CardDefinition {
        static_abilities: vec![lord(
            "Other Food creatures you control have horsemanship.",
            R::Creature.and(food()).and(R::OtherThanSource),
            0,
            0,
            vec![Keyword::Horsemanship],
        )],
        triggered_abilities: vec![begin_combat(wake)],
        activated_abilities: vec![eat(cost(&[generic(2)]), gain(3))],
        ..also(CardType::Artifact, creature("Cinnamon, Seasoned Steed", cost(&[generic(1)]), vec![C::Horse], 1, 1))
    });
    d.subtypes.artifact_subtypes = vec![ArtifactSubtype::Food];
    d
}

/// "[Eminence] if your deck's color identity is mono-[its color]": the commanders' identity is one color, and the card is in the deck.
fn mono_eminence(description: &'static str, power: i32, keywords: Vec<Keyword>) -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Partner],
        statics_in_command_zone: true,
        static_abilities: vec![stat(
            description,
            StaticEffect::AnthemForFilterIf {
                filter: R::Creature,
                power,
                toughness: 0,
                keywords,
                condition: Predicate::ValueEquals(Value::CommandersColorIdentityCount(PlayerRef::You), n(1)),
                all_players: false,
            },
        )],
        ..Default::default()
    }
}

/// Mzed, Mercenary Leader — {3}{R} 4/2 partner. Mono eminence: your creatures have haste. Each combat: a Mercenary that can't block.
pub fn mzed_mercenary_leader() -> CardDefinition {
    let mut hired = token("Mercenary", 1, 1, vec![Color::Red], vec![C::Mercenary]);
    hired.keywords = vec![Keyword::CantBlock];
    let base = mono_eminence(
        "If Mzed is on the battlefield or in your command zone and your deck's color identity is mono-red, creatures you control have haste.",
        0,
        vec![Keyword::Haste],
    );
    legend(CardDefinition {
        keywords: base.keywords,
        statics_in_command_zone: true,
        static_abilities: base.static_abilities,
        triggered_abilities: vec![begin_combat(mint(n(1), hired))],
        ..creature("Mzed, Mercenary Leader", cost(&[generic(3), r()]), vec![C::Human, C::Mercenary], 4, 2)
    })
}

/// Auntie Flint — {2}{B} 2/2 partner. Mono eminence: your creatures get +1/+0. Attacks: another creature gains fear.
pub fn auntie_flint() -> CardDefinition {
    let base = mono_eminence(
        "If Auntie Flint is on the battlefield or in the command zone and your deck's color identity is mono-black, creatures you control get +1/+0.",
        1,
        vec![],
    );
    legend(CardDefinition {
        keywords: base.keywords,
        statics_in_command_zone: true,
        static_abilities: base.static_abilities,
        triggered_abilities: vec![on_attack(grant_eot(tgt(R::Creature.and(R::OtherThanSource)), Keyword::Fear))],
        ..creature("Auntie Flint", cost(&[generic(2), b()]), vec![C::Goblin], 2, 2)
    })
}

/// Sagrada Familiar — {3} 0/5 reach, defender. Commander spells cost {1} less, and bring a Stained Glass for each of their colors.
pub fn sagrada_familiar() -> CardDefinition {
    let mut glass = token("Stained Glass", 1, 1, Color::ALL.to_vec(), vec![]);
    glass.card_types.insert(0, CardType::Artifact);
    CardDefinition {
        keywords: vec![Keyword::Reach, Keyword::Defender],
        static_abilities: vec![stat(
            "Commander spells you cast cost {1} less to cast.",
            StaticEffect::CostReduction { filter: R::IsCommander, amount: 1 },
        )],
        triggered_abilities: vec![you_cast(R::IsCommander, mint(Value::ColorCountOf(arc(Selector::TriggerSource)), glass))],
        ..also(CardType::Artifact, creature("Sagrada Familiar", cost(&[generic(3)]), vec![C::Wall], 0, 5))
    }
}

/// Margle, Cousin of Yargle — {3}{G}{W} 5/2. Your other creatures lose all abilities and get +2/+2.
pub fn margle_cousin_of_yargle() -> CardDefinition {
    let others = || R::Creature.and(R::OtherThanSource);
    legend(CardDefinition {
        static_abilities: vec![
            stat(
                "Other creatures you control lose all abilities and can't gain abilities.",
                StaticEffect::MatchingLoseAllAbilities { applies_to: each(yours(others())) },
            ),
            lord("Other creatures you control get +2/+2.", others(), 2, 2, vec![]),
        ],
        ..creature("Margle, Cousin of Yargle", cost(&[generic(3), g(), w()]), vec![C::Frog, C::Noble], 5, 2)
    })
}

/// Myojin of Night's Reach and Grim Betrayal — {5}{B}{B}{B} 10/4, indestructible if cast from hand. Shed that: opponents discard their
/// hands, and every creature card binned this turn is yours.
pub fn myojin_of_nights_reach_and_grim_betrayal() -> CardDefinition {
    let betrayal = seq(vec![
        Effect::Discard { who: opponents(), amount: n(99), random: false },
        Effect::Move {
            what: Selector::CardsInZone {
                who: PlayerRef::EachPlayer,
                zone: crate::card::Zone::Graveyard,
                filter: R::Creature.and(R::PutIntoGraveyardThisTurn),
            },
            to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
        },
    ]);
    legend(CardDefinition {
        static_abilities: vec![stat(
            "Enters with an indestructible counter on it if you cast it from your hand.",
            StaticEffect::SelfEntersWithKeywordCounter { keyword: Keyword::Indestructible, if_cast_from_hand: true },
        )],
        activated_abilities: vec![ActivatedAbility {
            remove_keyword_counter_cost: Some(Keyword::Indestructible),
            ..act(cost(&[]), betrayal)
        }],
        ..creature(
            "Myojin of Night's Reach and Grim Betrayal",
            cost(&[generic(5), b(), b(), b()]),
            vec![C::Spirit],
            10,
            4,
        )
    })
}

/// Kylem All-Star — {3}{W} 2/2. Brings All That Glitters. Your enchantments are Gold artifacts too.
pub fn kylem_all_star() -> CardDefinition {
    let gild = seq(vec![
        random_token(&["All That Glitters"]),
        Effect::Attach { what: Selector::LastCreatedToken, to: Selector::This },
    ]);
    let cash = gold_token().activated_abilities.remove(0);
    CardDefinition {
        static_abilities: vec![
            stat(
                "Enchantments you control are artifacts in addition to their other types.",
                StaticEffect::AddCardTypeToMatching { applies_to: each(yours(R::Enchantment)), card_type: CardType::Artifact, artifact_subtype: None },
            ),
            stat(
                "Enchantments you control have \"Sacrifice this artifact: Add one mana of any color.\"",
                StaticEffect::GrantActivatedAbility { applies_to: each(yours(R::Enchantment)), ability: cash, condition: None },
            ),
        ],
        triggered_abilities: vec![etb(gild)],
        ..creature("Kylem All-Star", cost(&[generic(3), w()]), vec![C::Human, C::Warrior], 2, 2)
    }
}

/// Koma and Toski, Compleated — {6}{U}{G} 7/7, uncounterable. A drawing 1/1 Coil each upkeep; feed it a Serpent or Squirrel to goad and
/// gag a creature, or to stand firm.
pub fn koma_and_toski_compleated() -> CardDefinition {
    let mut coil = token("Toski's Coil", 1, 1, vec![], vec![C::Phyrexian, C::Serpent, C::Squirrel]);
    coil.card_types.insert(0, CardType::Artifact);
    coil.triggered_abilities = vec![on_combat_damage(draw(1))];
    let press = seq(vec![
        grant_eot(tgt(R::Creature), Keyword::MustAttack),
        grant_eot(Selector::Target(0), Keyword::CantActivateAbilities),
    ]);
    legend(CardDefinition {
        keywords: vec![Keyword::CantBeCountered],
        triggered_abilities: vec![on(EventKind::StepBegins(TurnStep::Upkeep), EventScope::AnyPlayer, mint(n(1), coil))],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((kind(C::Serpent).or(kind(C::Squirrel)), 1)),
            ..act(cost(&[]), Effect::ChooseMode(vec![press, grant_eot(Selector::This, Keyword::Indestructible)]))
        }],
        ..creature(
            "Koma and Toski, Compleated",
            cost(&[generic(6), u(), g()]),
            vec![C::Phyrexian, C::Serpent, C::Squirrel],
            7,
            7,
        )
    })
}

/// Gerrard and Hanna — {3}{W} 3/4. Attacks: 1 life a card in an opponent's hand, then regrow an artifact or enchantment, or tap up to one
/// creature.
pub fn gerrard_and_hanna() -> CardDefinition {
    let count = seq(vec![
        shortcut::declare_target_opponent(),
        super::cmdr_kit::gain_by(Value::HandSizeOf(PlayerRef::Target(0))),
    ]);
    let relic = Selector::TargetFiltered { slot: 1, filter: R::Artifact.or(R::Enchantment).and(R::InYourGraveyard) };
    let tap = Effect::OptionalTargets {
        min: 1,
        body: Box::new(Effect::Tap { what: Selector::TargetFiltered { slot: 1, filter: R::Creature } }),
    };
    legend(CardDefinition {
        triggered_abilities: vec![on_attack(Effect::ChooseMode(vec![
            seq(vec![count.clone(), super::cmdr_kit::to_hand(relic)]),
            seq(vec![count, tap]),
        ]))],
        ..creature("Gerrard and Hanna", cost(&[generic(3), w()]), vec![C::Human, C::Soldier, C::Artificer], 3, 4)
    })
}

/// Farseeing Flockmate — {3}{U} 3/2 flying, flying backup: a flying counter, and its surveil lent for the turn.
pub fn farseeing_flockmate() -> CardDefinition {
    let look = || {
        let mut t = on_self(EventKind::DealsCombatDamageToPlayer, Effect::Surveil { who: PlayerRef::You, amount: n(1) });
        t.event.or_battle = true;
        t
    };
    let lend = when(
        Predicate::EntityMatches { what: Selector::Target(0), filter: R::OtherThanSource },
        Effect::GrantTriggeredAbility { what: Selector::Target(0), trigger: Box::new(look()), duration: Duration::EndOfTurn },
    );
    let mut walker = look();
    walker.event.kind = EventKind::DealsCombatDamageToPlaneswalker;
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            etb(seq(vec![Effect::AddKeywordCounter { what: tgt(R::Creature), keyword: Keyword::Flying, amount: n(1) }, lend])),
            look(),
            walker,
        ],
        ..creature("Farseeing Flockmate", cost(&[generic(3), u()]), vec![C::Bird, C::Wizard], 3, 2)
    }
}

/// Battle Myrsphere — {7} 4/7. Digs up a battle; attacks tap your battles for +X/+0 and X damage to what it attacks.
pub fn battle_myrsphere() -> CardDefinition {
    let battle = || R::HasCardType(CardType::Battle);
    let volley = seq(vec![
        pump_by(Selector::This, Value::PermanentsTappedThisEffect, n(0)),
        dmg(Selector::AttackedBySource, Value::PermanentsTappedThisEffect),
    ]);
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::RevealUntilMatchingToBattlefield { filter: battle(), count: n(1), rest_bottom: true, any_number: false }),
            on_attack(Effect::TapAnyNumberThen { filter: yours(battle()).and(R::Untapped), body: Box::new(volley) }),
        ],
        ..also(CardType::Artifact, creature("Battle Myrsphere", cost(&[generic(7)]), vec![C::Phyrexian, C::Myr], 4, 7))
    }
}

/// Phyrexian Esthetician — {3}{R} 4/3 haste. Oil scavenge {3}{R}.
pub fn phyrexian_esthetician() -> CardDefinition {
    let mut oil = scavenge(cost(&[generic(3), r()]));
    if let Effect::AddCounter { kind, .. } = &mut oil.effect {
        *kind = CounterType::Oil;
    }
    CardDefinition {
        keywords: vec![Keyword::Haste],
        activated_abilities: vec![oil],
        ..also(
            CardType::Artifact,
            creature("Phyrexian Esthetician", cost(&[generic(3), r()]), vec![C::Phyrexian, C::Cleric], 4, 3),
        )
    }
}

/// Leech Medic — {3}{W} 3/4. Enters: a Leeches token card in your hand.
pub fn leech_medic() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(conjure("Leeches", to_your_hand()))],
        ..creature("Leech Medic", cost(&[generic(3), w()]), vec![C::Leech, C::Cleric], 3, 4)
    }
}

/// Hound of Urabrask — {3}{R}{R} 3/3, oildying. +1/+1 for each oil counter, and double strike with one.
pub fn hound_of_urabrask() -> CardDefinition {
    let oiled = || Predicate::TriggerSourceHadCounter(CounterType::Oil);
    CardDefinition {
        static_abilities: vec![
            stat(
                "Hound of Urabrask gets +1/+1 for each oil counter on it.",
                StaticEffect::PumpSelfByValue { amount: counters_on(Selector::This, CounterType::Oil), per_power: 1, per_toughness: 1 },
            ),
            stat(
                "As long as Hound of Urabrask has an oil counter on it, it has double strike.",
                StaticEffect::SelfHasKeywordWhileCountersAtLeast { kind: CounterType::Oil, n: 1, keyword: Keyword::DoubleStrike },
            ),
        ],
        triggered_abilities: vec![filtered(
            on_self(EventKind::CreatureDied, Effect::PersistUndyingReturn { kind: CounterType::Oil }),
            not(oiled()),
        )],
        ..creature("Hound of Urabrask", cost(&[generic(3), r(), r()]), vec![C::Phyrexian], 3, 3)
    }
}

/// Bram, Baguette Brawler — {1}{W} 2/2. Brings a Food. Your noncreature Foods are Equipment: +1/+1, equip {1}.
pub fn bram_baguette_brawler() -> CardDefinition {
    let bread = R::HasArtifactSubtype(ArtifactSubtype::Food).and(R::Noncreature);
    legend(CardDefinition {
        static_abilities: vec![stat(
            "Each noncreature Food you control is an Equipment with equip {1} and \"Equipped creature gets +1/+1.\"",
            StaticEffect::MatchingArtifactsAreEquipment { filter: yours(bread), equip: cost(&[generic(1)]), power: 1, toughness: 1, filtered_equip: None },
        )],
        triggered_abilities: vec![etb(mint(n(1), food_token()))],
        ..creature("Bram, Baguette Brawler", cost(&[generic(1), w()]), vec![C::Human, C::Peasant], 2, 2)
    })
}
