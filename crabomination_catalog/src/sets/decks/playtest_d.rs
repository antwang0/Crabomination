//! Cards that only ever existed in software, for their random numbers: MicroProse's Astral cards (1997) and the
//! Dreamcast game's (2001). Tests in `tests/recent_b/playtest_d.rs`.

use super::cmdr_kit::{act, card, color, creature, dmg, each, grant_eot, kind, mint, n, on, pump, put, seq, subject, tap_act, tgt, token, upkeep, when, yours};
use super::playtest_kit::*;
use crate::card::{ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType as C, EquipBonus, Keyword, LandType, SelectionRequirement as R, Zone};
use crate::effect::shortcut::{choose_some_then, chosen_one, etb, token_copy_of};
use crate::effect::{Duration, Effect, EventKind, EventScope, ManaPayload, PlayerRef, Predicate, Selector, Value};
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w, x};
use std::sync::Arc;

const BASICS: [LandType; 5] = [LandType::Plains, LandType::Island, LandType::Swamp, LandType::Mountain, LandType::Forest];

/// One of these at random, each as likely.
fn at_random<T>(among: impl IntoIterator<Item = T>, f: impl FnMut(T) -> Effect) -> Effect {
    Effect::ChooseModeAtRandom(among.into_iter().map(f).collect())
}

fn becomes_random_color() -> Effect {
    at_random(Color::ALL, |c| Effect::BecomeColor {
        what: Selector::This,
        colors: vec![c],
        duration: Duration::Permanent,
        additive: false,
    })
}

fn keep_keyword(keyword: Keyword) -> Effect {
    Effect::GrantKeyword { what: Selector::This, keyword, duration: Duration::Permanent }
}

/// Rainbow Knights — {W}{W} 2/1. Enters: protection from a random color for good. {1}: first strike.
/// {W}{W}: +0/+0, +1/+0 or +2/+0 at random.
pub fn rainbow_knights() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(at_random(Color::ALL, |c| keep_keyword(Keyword::Protection(c))))],
        activated_abilities: vec![
            act(cost(&[generic(1)]), grant_eot(Selector::This, Keyword::FirstStrike)),
            act(cost(&[w(), w()]), at_random(0..=2, |k| pump(Selector::This, k, 0))),
        ],
        ..creature("Rainbow Knights", cost(&[w(), w()]), vec![C::Knight], 2, 1)
    }
}

/// Prismatic Dragon — {2}{W}{W} 2/3 flier. At your upkeep, and for {2}, it becomes a random color for good.
pub fn prismatic_dragon() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![upkeep(becomes_random_color())],
        activated_abilities: vec![act(cost(&[generic(2)]), becomes_random_color())],
        ..creature("Prismatic Dragon", cost(&[generic(2), w(), w()]), vec![C::Dragon], 2, 3)
    }
}

/// Gem Bazaar — a land of the random color chosen last; each tap chooses again.
pub fn gem_bazaar() -> CardDefinition {
    let choose = || at_random(Color::ALL, |c| Effect::ChooseColorForSelfAmong(vec![c]));
    CardDefinition {
        triggered_abilities: vec![etb(choose())],
        activated_abilities: vec![tap_act(ManaCost::default(), seq(vec![add(ManaPayload::ChosenColorOfSource), choose()]))],
        ..card("Gem Bazaar", ManaCost::default(), CardType::Land, Effect::Noop)
    }
}

/// Orcish Catapult — {X}{R}{R} Instant. X -0/-1 counters, each on a random creature.
pub fn orcish_catapult() -> CardDefinition {
    instant(
        "Orcish Catapult",
        cost(&[x(), r(), r()]),
        Effect::Repeat {
            count: Value::XFromCost,
            body: Box::new(put(Selector::RandomOf(Arc::new(each(R::Creature))), CounterType::MinusZeroMinusOne, 1)),
        },
    )
}

/// Necropolis of Azar — {2}{B}{B}. A husk counter for each nonblack creature that dies.
/// {5}, one of them: a black Spawn of Azar with swampwalk, each side 1 to 3 at random.
pub fn necropolis_of_azar() -> CardDefinition {
    let spawn = |(p, t)| {
        let mut spawn = token("Spawn of Azar", p, t, vec![Color::Black], vec![C::Spawn]);
        spawn.keywords = vec![Keyword::Landwalk(LandType::Swamp)];
        mint(n(1), spawn)
    };
    let mut died = on(EventKind::CreatureDied, EventScope::AnyPlayer, put(Selector::This, CounterType::Death, 1));
    died.event = died.event.with_filter(subject(color(Color::Black).negate()));
    CardDefinition {
        triggered_abilities: vec![died],
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::Death, 1)),
            ..act(cost(&[generic(5)]), at_random((1..=3).flat_map(|p| (1..=3).map(move |t| (p, t))), spawn))
        }],
        ..card("Necropolis of Azar", cost(&[generic(2), b(), b()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Goblin Polka Band — {R}{R} 1/1. {2}, {T}, {R} each: taps that many creatures at random; Goblins stay down a turn.
pub fn goblin_polka_band() -> CardDefinition {
    let dancer = || Selector::TriggerSource;
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            x_mana_color: Some(Color::Red),
            ..tap_act(
                cost(&[x(), generic(2)]),
                Effect::ForEach {
                    selector: Selector::TakeRandom { inner: Arc::new(each(R::Creature)), count: Arc::new(Value::XFromCost) },
                    body: Box::new(seq(vec![
                        Effect::Tap { what: dancer() },
                        when(
                            Predicate::EntityMatches { what: dancer(), filter: kind(C::Goblin) },
                            Effect::SkipNextUntap { what: dancer() },
                        ),
                    ])),
                },
            )
        }],
        ..creature("Goblin Polka Band", cost(&[r(), r()]), vec![C::Goblin], 1, 1)
    }
}

/// Power Struggle — {2}{U}{U}{U}. Each upkeep, that player's random artifact, creature or land is exchanged for a
/// random one of a random opponent's, of the same type.
pub fn power_struggle() -> CardDefinition {
    let mine = Selector::TriggerSource;
    let swap = |t: CardType| Effect::ExchangeControl {
        a: Selector::TriggerSource,
        b: Selector::RandomOf(Arc::new(Selector::ControlledBy {
            who: PlayerRef::ChosenPlayerOfSource,
            filter: R::HasCardType(t),
        })),
    };
    let is = |t: CardType| Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::HasCardType(t) };
    let of_type = Effect::If {
        cond: is(CardType::Land),
        then: Box::new(swap(CardType::Land)),
        else_: Box::new(Effect::If {
            cond: Predicate::EntityMatches { what: mine, filter: R::Creature },
            then: Box::new(swap(CardType::Creature)),
            else_: Box::new(swap(CardType::Artifact)),
        }),
    };
    let trade = Effect::ForEach {
        selector: Selector::RandomOf(Arc::new(each(yours(R::Artifact.or(R::Creature).or(R::Land))))),
        body: Box::new(of_type),
    };
    let mut upkeep = upkeep(Effect::AsPlayer {
        who: PlayerRef::ActivePlayer,
        body: Box::new(Effect::WithRandomOpponent { body: Box::new(trade) }),
    });
    upkeep.event.scope = EventScope::AnyPlayer;
    CardDefinition {
        triggered_abilities: vec![upkeep],
        ..card("Power Struggle", cost(&[generic(2), u(), u(), u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Pandora's Box — {5}. {3}, {T}: a random creature card of the players' libraries; each player flips a coin, and on
/// heads gets a token of it.
pub fn pandoras_box() -> CardDefinition {
    let summons = Selector::CardsInZone { who: PlayerRef::EachPlayer, zone: Zone::Library, filter: R::Creature };
    let flips = Effect::EachPlayerFlipsCoin {
        who: PlayerRef::EachPlayer,
        on_heads: Box::new(token_copy_of(PlayerRef::You, n(1), chosen_one())),
        on_tails: Box::new(Effect::Noop),
    };
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[generic(3)]),
            Effect::ChooseOneAtRandomAmong { what: summons, chosen: Box::new(flips), other: Box::new(Effect::Noop) },
        )],
        ..card("Pandora's Box", cost(&[generic(5)]), CardType::Artifact, Effect::Noop)
    }
}

/// Whimsy — {X}{U}{U} Sorcery. X random instants, played for free.
pub fn whimsy() -> CardDefinition {
    sorcery(
        "Whimsy",
        cost(&[x(), u(), u()]),
        Effect::Repeat {
            count: Value::XFromCost,
            body: Box::new(Effect::CastRandomCopyFree { filter: R::HasCardType(CardType::Instant) }),
        },
    )
}

/// Call from the Grave — {2}{B} Sorcery. A random creature card of the graveyards, under your control; it costs you
/// its mana value in damage.
pub fn call_from_the_grave() -> CardDefinition {
    let summons = Selector::CardsInZone { who: PlayerRef::EachPlayer, zone: Zone::Graveyard, filter: R::Creature };
    sorcery(
        "Call from the Grave",
        cost(&[generic(2), b()]),
        Effect::ForEach {
            selector: Selector::RandomOf(Arc::new(summons)),
            body: Box::new(seq(vec![
                Effect::Move { what: Selector::TriggerSource, to: onto_yours(false) },
                dmg(Selector::You, Value::ManaValueOf(Arc::new(Selector::TriggerSource))),
            ])),
        },
    )
}

/// Saji's Torrent — {1}{U} Instant. Tap 0 to 5 creatures, as many as chance says.
pub fn sajis_torrent() -> CardDefinition {
    instant(
        "Saji's Torrent",
        cost(&[generic(1), u()]),
        at_random(0..=5, |k| {
            choose_some_then(each(R::Creature), PlayerRef::You, n(k), false, Effect::Tap { what: chosen_one() })
        }),
    )
}

/// Murgish Cemetery — {4}{B}{B}. {3}{B}, discard a card: an X/X black Zombie, X from 2 to 6 at random.
pub fn murgish_cemetery() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            discard_cost: Some((R::Any, 1)),
            ..act(
                cost(&[generic(3), b()]),
                at_random(2..=6, |k| mint(n(1), token("Zombie", k, k, vec![Color::Black], vec![C::Zombie]))),
            )
        }],
        ..card("Murgish Cemetery", cost(&[generic(4), b(), b()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Lydari Elephant — {4}{G}. As it enters, its power and its toughness are each 3 to 7 at random.
pub fn lydari_elephant() -> CardDefinition {
    let body = |(p, t)| Effect::SetBasePT { what: Selector::This, power: n(p), toughness: n(t), duration: Duration::Permanent };
    CardDefinition {
        as_enters_effect: Some(at_random((3..=7).flat_map(|p| (3..=7).map(move |t| (p, t))), body)),
        ..creature("Lydari Elephant", cost(&[generic(4), g()]), vec![C::Elephant], 0, 0)
    }
}

/// Lydari Druid — {2}{G} 2/2. Enters: each land becomes a random basic land type, indefinitely.
pub fn lydari_druid() -> CardDefinition {
    let turn = |t| Effect::BecomeBasicLand { what: Selector::TriggerSource, land_type: t, duration: Duration::Permanent };
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ForEach {
            selector: each(R::Land),
            body: Box::new(at_random(BASICS, turn)),
        })],
        ..creature("Lydari Druid", cost(&[generic(2), g()]), vec![C::Druid], 2, 2)
    }
}

/// Camato Scout — {1}{U}{U} 2/3. As it enters, landwalk of a random basic land type.
pub fn camato_scout() -> CardDefinition {
    CardDefinition {
        as_enters_effect: Some(at_random(BASICS, |t| keep_keyword(Keyword::Landwalk(t)))),
        ..creature("Camato Scout", cost(&[generic(1), u(), u()]), vec![C::Merfolk], 2, 3)
    }
}

/// Ashuza's Breath — {1}{R} Sorcery. 0 to 2 damage to each creature, rolled for each.
pub fn ashuzas_breath() -> CardDefinition {
    sorcery(
        "Ashuza's Breath",
        cost(&[generic(1), r()]),
        Effect::ForEach { selector: each(R::Creature), body: Box::new(at_random(0..=2, |k| dmg(Selector::TriggerSource, n(k)))) },
    )
}

/// Tornellan Protector — {2}{W} 1/2. {T}: until end of turn, 1 to 3 of each damage dealt to a creature or player, at
/// random each time, is prevented.
pub fn tornellan_protector() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            ManaCost::default(),
            Effect::PreventRandomEachTimeThisTurn { target: tgt(R::Creature.or(R::Player)), most: 3 },
        )],
        ..creature("Tornellan Protector", cost(&[generic(2), w()]), vec![C::Cleric], 1, 2)
    }
}

/// Flanking Licid — {1}{R} 1/1 Licid: {R}, {T} makes it an Aura that grants flanking; {R} ends that.
pub fn flanking_licid() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            cost(&[r()]),
            Effect::LicidAttach { host: tgt(R::Creature), end_cost: cost(&[r()]) },
        )],
        equipped_bonus: Some(EquipBonus { keywords: vec![Keyword::Flanking], ..Default::default() }),
        ..creature("Flanking Licid", cost(&[generic(1), r()]), vec![C::Licid], 1, 1)
    }
}
