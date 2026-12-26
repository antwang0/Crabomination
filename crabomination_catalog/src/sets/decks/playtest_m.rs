//! Un-set and playtest cards off their names, their dice and their hosts, one small rule each at most. Tests in
//! `tests/recent_b/playtest_m.rs`.

use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, AlternativeCost, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EventKind, EventScope, Keyword,
    LandType, Predicate, SelectionRequirement as R, Subtypes, Supertype, TokenDefinition,
};
use crate::effect::shortcut::etb;
use crate::effect::{Effect, PlayerRef, Selector, StaticEffect, Value};
use crate::mana::{Color, b, cost, g, generic, hybrid, r, u, w};

fn augmentable() -> R {
    R::HasSupertype(Supertype::Host).or(R::HasKeyword(Keyword::Augment))
}

/// Exactly `k` words in its name.
fn words(k: u8) -> R {
    R::NameWordsAtLeast(k).and(R::NameWordsAtLeast(k + 1).negate())
}

fn d6(then: Effect) -> Effect {
    Effect::RollDie {
        sides: 6,
        count: n(1),
        modifier: n(0),
        reroll_at_most: 0,
        ignore_lowest: 0,
        results: vec![(1, u8::MAX, then)],
        on_doubles: None,
    }
}

// ── Hosts and augments ──────────────────────────────────────────────────────

/// Dr. Julius Jumblemorph — {2}{G}{W} 4/4, every creature type. A host of yours enters: you may find an augment in library or graveyard
/// for it.
pub fn dr_julius_jumblemorph() -> CardDefinition {
    let splice = Effect::SearchCombine { host: Selector::TriggerSource, graveyard: true };
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        keywords: vec![Keyword::Changeling],
        triggered_abilities: vec![filtered(
            on(EventKind::EntersBattlefield, EventScope::YourControl, may("Search for a card with augment?", splice)),
            subject(R::HasSupertype(Supertype::Host)),
        )],
        ..creature("Dr. Julius Jumblemorph", cost(&[generic(2), g(), w()]), vec![], 4, 4)
    }
}

/// Teacher's Pet — {1}{W} 2/1. {2}{W}, sacrifice it: an augment out of your library onto target host you control.
pub fn teachers_pet() -> CardDefinition {
    let splice = Effect::SearchCombine { host: tgt(yours(R::HasSupertype(Supertype::Host))), graveyard: false };
    CardDefinition {
        activated_abilities: vec![sac_act(cost(&[generic(2), w()]), splice)],
        ..creature("Teacher's Pet", cost(&[generic(1), w()]), vec![C::Cat, C::Bird, C::Scientist], 2, 1)
    }
}

/// Clever Combo — {1}{G}. A host card or a card with augment, from library to hand.
pub fn clever_combo() -> CardDefinition {
    sorcery("Clever Combo", cost(&[generic(1), g()]), tutor_to_hand(augmentable()))
}

/// Success! — {W}. +2/+2, and lifelink for a host or an augmented creature.
pub fn success() -> CardDefinition {
    let toast = when(
        Predicate::EntityMatches { what: Selector::Target(0), filter: augmentable() },
        grant_eot(Selector::Target(0), Keyword::Lifelink),
    );
    instant("Success!", cost(&[w()]), seq(vec![pump(tgt(R::Creature), 2, 2), toast]))
}

/// Really Epic Punch — {1}{G}. Your creature gets +2/+2 if it is a host or augmented, then fights one you don't control.
pub fn really_epic_punch() -> CardDefinition {
    let mine = tgt(yours(R::Creature));
    let theirs = Selector::TargetFiltered { slot: 1, filter: R::Creature.and(R::ControlledByYou.negate()) };
    let windup = when(
        Predicate::EntityMatches { what: Selector::Target(0), filter: augmentable() },
        Effect::PumpPT {
            what: Selector::Target(0),
            power: n(2),
            toughness: n(2),
            duration: crate::effect::Duration::Permanent,
        },
    );
    let punch = Effect::Fight { attacker: Selector::Target(0), defender: theirs };
    sorcery("Really Epic Punch", cost(&[generic(1), g()]), seq(vec![pump(mine, 0, 0), windup, punch]))
}

// ── Names ───────────────────────────────────────────────────────────────────

/// Main Event Horizon — {3}{W}{W}. Destroy each creature whose name begins with A through M, or N through Z.
pub fn main_event_horizon() -> CardDefinition {
    let range = |from: char, to: char| {
        let begins = (from..=to).map(|c| R::NameStartsWith(c.to_string())).reduce(R::or).unwrap_or(R::Any);
        destroy(each(R::Creature.and(begins)))
    };
    let modes = vec![range('A', 'M'), range('N', 'Z')];
    sorcery("Main Event Horizon", cost(&[generic(3), w(), w()]), Effect::ChooseMode(modes))
}

/// Oddly Uneven — {3}{W}{W}. Destroy each creature with an odd, or an even, number of words in its name.
pub fn oddly_uneven() -> CardDefinition {
    let parity = |first: u8| {
        let counts = (first..=21).step_by(2).map(words).reduce(R::or).unwrap_or(R::Any);
        destroy(each(R::Creature.and(counts)))
    };
    sorcery("Oddly Uneven", cost(&[generic(3), w(), w()]), Effect::ChooseMode(vec![parity(1), parity(2)]))
}

/// Leading Performance — {1}{W}. Two letters: a +1/+1 counter on each creature of yours whose name begins with either.
pub fn leading_performance() -> CardDefinition {
    let twice = Effect::PickLetterThen {
        among: each(yours(R::Creature)),
        then: Box::new(seq(vec![
            grow(each(yours(R::Creature.and(R::NameStartsWithPickedLetter))), 1),
            Effect::PickLetterThen {
                among: each(yours(R::Creature.and(R::NameStartsWithPickedLetter.negate()))),
                then: Box::new(grow(each(yours(R::Creature.and(R::NameStartsWithPickedLetter))), 1)),
                initials: true,
            },
        ])),
        initials: true,
    };
    sorcery("Leading Performance", cost(&[generic(1), w()]), twice)
}

/// Gray Merchant of Alphabet — {3}{B}{B} 2/4. Enters: choose a letter; drain each opponent 1 per creature of yours with it in its name.
pub fn gray_merchant_of_alphabet() -> CardDefinition {
    let counted = || how_many(yours(R::Creature.and(R::NameHasPickedLetter)));
    let drain = seq(vec![gain_by(counted()), Effect::LoseLife { who: opponents(), amount: counted() }]);
    CardDefinition {
        triggered_abilities: vec![etb(Effect::PickLetterThen {
            among: each(yours(R::Creature)),
            then: Box::new(drain),
            initials: false,
        })],
        ..creature("Gray Merchant of Alphabet", cost(&[generic(3), b(), b()]), vec![C::Zombie, C::Performer], 2, 4)
    }
}

/// When Fluffy Bunnies Attack — {3}{B}. Target creature gets -X/-X, X how often a letter of your choice is in its name.
pub fn when_fluffy_bunnies_attack() -> CardDefinition {
    let less = || Value::Diff(arc(n(0)), arc(Value::PickedLettersInNameOf(arc(Selector::Target(0)))));
    let hop = Effect::PickLetterThen {
        among: Selector::Target(0),
        then: Box::new(pump_by(tgt(R::Creature), less(), less())),
        initials: false,
    };
    instant("When Fluffy Bunnies Attack", cost(&[generic(3), b()]), hop)
}

/// Monkey Monkey Monkey — {3}{G} 1/1. As it enters, a letter: +1/+1 for each nonland permanent whose name begins with it.
pub fn monkey_monkey_monkey() -> CardDefinition {
    let named_so = how_many(R::Permanent.and(R::Nonland).and(R::NameBeginsWithChosenLetterOfSource));
    CardDefinition {
        as_enters_effect: Some(Effect::ChooseLetterForSource),
        static_abilities: vec![stat(
            "This creature gets +1/+1 for each nonland permanent whose name begins with the chosen letter.",
            StaticEffect::PumpSelfByValue { amount: named_so, per_power: 1, per_toughness: 1 },
        )],
        ..creature("Monkey Monkey Monkey", cost(&[generic(3), g()]), vec![C::Monkey], 1, 1)
    }
}

/// How Is This a Par Three?! — {2}{U}{U}. You cast a spell: you may have target player mill a card per word in its name.
pub fn how_is_this_a_par_three() -> CardDefinition {
    let words = || Value::WordsInNameOf(arc(Selector::TriggerSource));
    let putt = may("Mill a card for each word in its name?", Effect::Mill { who: tgt(R::Player), amount: words() });
    // Too few cards left: the mill can't be chosen.
    let holes = Predicate::ValueAtLeast(Value::LibrarySizeOf(PlayerRef::Target(0)), words());
    CardDefinition {
        triggered_abilities: vec![you_cast(R::Any, when(holes, putt))],
        ..card("How Is This a Par Three?!", cost(&[generic(2), u(), u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Wordmail — {W}. Enchanted creature gets +1/+1 for each word in its name.
pub fn wordmail() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Enchanted creature gets +1/+1 for each word in its name.",
            StaticEffect::PumpPTByValue {
                applies_to: enchanted(),
                power: Value::WordsInNameOf(arc(enchanted())),
                toughness: Value::WordsInNameOf(arc(enchanted())),
            },
        )],
        ..aura("Wordmail", cost(&[w()]), R::Creature, crate::card::EquipBonus::default())
    }
}

/// Ineffable Blessing — {1}{G} (the version that counts words). As it enters, a number: a creature of yours with that many words in its
/// name enters, draw a card.
pub fn ineffable_blessing() -> CardDefinition {
    CardDefinition {
        as_enters_effect: Some(Effect::ChooseNumberForSource { max: 21, pays_life: false, min: 0, own_creature_pt: false }),
        triggered_abilities: vec![filtered(
            on(EventKind::EntersBattlefield, EventScope::YourControl, draw(1)),
            subject(R::Creature.and(R::NameWordsAreChosenNumber)),
        )],
        ..card("Ineffable Blessing", cost(&[generic(1), g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Knight of the Kitchen Sink — {W}{W} 2/2 first strike, protection from two-word names (one of six versions).
pub fn knight_of_the_kitchen_sink() -> CardDefinition {
    let knight = creature("Knight of the Kitchen Sink", cost(&[w(), w()]), vec![C::Cyborg, C::Knight], 2, 2);
    CardDefinition {
        keywords: vec![Keyword::FirstStrike, Keyword::ProtectionFromMatching(arc(words(2)))],
        ..also(CardType::Artifact, knight)
    }
}

/// Treacherous Trapezist — {1}{U}{U} 2/3 flier. An alliterative spell: scry 2. Your other alliterative creatures fly.
pub fn treacherous_trapezist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![you_cast(R::NameAlliterative, Effect::Scry { who: PlayerRef::You, amount: n(2) })],
        static_abilities: vec![stat(
            "Other alliterative creatures you control have flying.",
            StaticEffect::GrantKeyword {
                applies_to: each(yours(R::Creature.and(R::NameAlliterative).and(R::OtherThanSource))),
                keyword: Keyword::Flying,
            },
        )],
        ..creature("Treacherous Trapezist", cost(&[generic(1), u(), u()]), vec![C::Porcupine, C::Performer], 2, 3)
    }
}

/// Now I Know My ABC's — {1}{U}{U}. Your upkeep: with all twenty-six letters among your permanents' names, you win.
pub fn now_i_know_my_abcs() -> CardDefinition {
    let sing = crate::effect::shortcut::intervening_if(filtered(upkeep(Effect::WinGame { who: PlayerRef::You }), Predicate::YourNamesSpellTheAlphabet));
    CardDefinition {
        triggered_abilities: vec![sing],
        ..card("Now I Know My ABC's", cost(&[generic(1), u(), u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Mise — {U}. Name a nonland card, reveal your top card: named so, draw three.
pub fn mise() -> CardDefinition {
    let top = Selector::TopOfLibrary { who: PlayerRef::You, count: n(1) };
    let called = Predicate::EntityMatches { what: top, filter: R::NamedBySource };
    let name = Effect::NameCard { what: Selector::This, restrict_to: Some(R::Nonland) };
    instant("Mise", cost(&[u()]), seq(vec![name, Effect::RevealTopOfLibrary { who: PlayerRef::You }, when(called, draw(3))]))
}

/// TL;DR — {B}{B}. Exile target creature if it has an ability that isn't a keyword.
pub fn tl_dr() -> CardDefinition {
    let wordy = Predicate::EntityMatches { what: Selector::Target(0), filter: R::HasNonKeywordAbility };
    let skip = when(wordy, Effect::Exile { what: Selector::Target(0) });
    instant("TL;DR", cost(&[b(), b()]), seq(vec![put(tgt(R::Creature), CounterType::Study, 0), skip]))
}

// ── Strikes ─────────────────────────────────────────────────────────────────

/// Extremely Slow Zombie — {1}{B} 3/3 last strike.
pub fn extremely_slow_zombie() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::LastStrike],
        ..creature("Extremely Slow Zombie", cost(&[generic(1), b()]), vec![C::Zombie], 3, 3)
    }
}

/// Three-Headed Goblin — {3}{R}{R} 3/3 triple strike.
pub fn three_headed_goblin() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::TripleStrike],
        ..creature("Three-Headed Goblin", cost(&[generic(3), r(), r()]), vec![C::Goblin, C::Mutant], 3, 3)
    }
}

/// Just Desserts — {1}{R}. π damage to target creature: 3, and a smidgen the engine has no use for.
pub fn just_desserts() -> CardDefinition {
    instant("Just Desserts", cost(&[generic(1), r()]), dmg(tgt(R::Creature), n(3)))
}

/// Noble Ox — {3}{W} 2/4 flash. Enters: all unblocked creatures attacking you become blocked by it. It can block any number.
pub fn noble_ox() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::CanBlockAnyNumber],
        triggered_abilities: vec![etb(Effect::BlockUnblockedAttackersOfYou)],
        ..creature("Noble Ox", cost(&[generic(3), w()]), vec![C::Noble, C::Ox], 2, 4)
    }
}

// ── Dice ────────────────────────────────────────────────────────────────────

/// Squirrel-Powered Scheme — {2}{B}. Each die you roll comes out 2 higher.
pub fn squirrel_powered_scheme() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat("Increase the result of each die you roll by 2.", StaticEffect::YourDieResultsRaised(2))],
        ..card("Squirrel-Powered Scheme", cost(&[generic(2), b()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Krark's Other Thumb — {2}. Roll two dice for each you would, and ignore one of the two.
pub fn krarks_other_thumb() -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        static_abilities: vec![stat(
            "If you would roll a die, instead roll two of those dice and ignore one of those results.",
            StaticEffect::YourDiceRolledTwice,
        )],
        ..card("Krark's Other Thumb", cost(&[generic(2)]), CardType::Artifact, Effect::Noop)
    }
}

/// The Big Idea — {4}{R}{R} 4/4. {2}{B/R}{B/R}, {T}: a die in 1/1 red Brainiacs. Tap three Brainiacs: your next six-sided die is two.
pub fn the_big_idea() -> CardDefinition {
    let brainiac = token("Brainiac", 1, 1, vec![Color::Red], vec![C::Brainiac]);
    let bids = hybrid(Color::Black, Color::Red);
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        activated_abilities: vec![
            tap_act(cost(&[generic(2), bids, bids]), d6(mint(Value::LastDieRoll, brainiac))),
            ActivatedAbility {
                tap_n_filter: Some((kind(C::Brainiac), 3)),
                effect: Effect::NextSixSidedRollIsTwo,
                ..Default::default()
            },
        ],
        ..creature("The Big Idea", cost(&[generic(4), r(), r()]), vec![C::Brainiac, C::Villain], 4, 4)
    }
}

// ── Attractions ─────────────────────────────────────────────────────────────

fn attraction(name: &'static str, lights: &[u8], visit: Effect) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Attraction], ..Default::default() },
        attraction_lights: lights.to_vec(),
        triggered_abilities: vec![on_self(EventKind::VisitedAttraction, visit)],
        ..Default::default()
    }
}

/// Gift Shop — Visit: one that hasn't been chosen: a Balloon, a Teddy Bear, two Foods, three tickets, or a sticker.
pub fn gift_shop() -> CardDefinition {
    let balloon = TokenDefinition { keywords: vec![Keyword::Flying], ..token("Balloon", 1, 1, vec![Color::Red], vec![C::Balloon]) };
    let teddy = token("Teddy Bear", 2, 2, vec![], vec![C::Teddy, C::Bear]);
    attraction(
        "Gift Shop",
        &[2, 6],
        Effect::ChooseUnchosenMode {
            modes: vec![
                mint(n(1), balloon),
                mint(n(1), teddy),
                mint(n(2), crabomination_base::tokens::food_token()),
                Effect::GainTickets { who: PlayerRef::You, amount: 3 },
                Effect::PutSticker(Box::default()),
            ],
        },
    )
}

// ── The rest ────────────────────────────────────────────────────────────────

/// Nearby Planet — a land of every land type. Enters tapped; sacrifice it unless you pay {1}.
pub fn nearby_planet() -> CardDefinition {
    let mut kinds = LandType::BASICS.to_vec();
    kinds.extend(LandType::NONBASIC);
    CardDefinition {
        name: "Nearby Planet",
        card_types: vec![CardType::Land],
        subtypes: Subtypes { land_types: kinds, ..Default::default() },
        static_abilities: vec![crate::sets::enters_tapped()],
        activated_abilities: Color::ALL.into_iter().map(crate::sets::tap_add).collect(),
        triggered_abilities: vec![etb_toll(crate::card::WardCost::Mana(cost(&[generic(1)])))],
        ..Default::default()
    }
}

/// The Knight of Land Drops — {1}{R} 1/1. Any legendary Knight may lead beside it. Your Knights have haste, and at your end step, no land
/// played, may rummage.
pub fn the_knight_of_land_drops() -> CardDefinition {
    let knights = || each(yours(kind(C::Knight)));
    let rummage = Effect::MayDiscard {
        description: "Discard a card, then draw a card?".into(),
        count: n(1),
        then: Box::new(draw(1)),
        else_: None,
    };
    let idle = not(Predicate::ValueAtLeast(Value::LandsPlayedThisTurn(PlayerRef::You), n(1)));
    let grumble = crate::effect::shortcut::intervening_if(filtered(end_step(rummage), idle));
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        keywords: vec![Keyword::AlsoCommander(arc(R::HasSupertype(Supertype::Legendary).and(kind(C::Knight))))],
        static_abilities: vec![
            stat("Knights you control have haste.", StaticEffect::GrantKeyword { applies_to: knights(), keyword: Keyword::Haste }),
            stat(
                "Knights you control have \"At the beginning of your end step, if you didn't play a land this turn, you may discard a card, then draw a card.\"",
                StaticEffect::GrantTriggeredAbility { filter: yours(kind(C::Knight)), ability: Box::new(grumble) },
            ),
        ],
        ..creature("The Knight of Land Drops", cost(&[generic(1), r()]), vec![C::Human, C::Knight], 1, 1)
    }
}

/// Gorilla Tactics — {1}{G}. A 2/2 green Gorilla; two, when an opponent makes you discard it.
pub fn gorilla_tactics() -> CardDefinition {
    let ape = || token("Gorilla", 2, 2, vec![Color::Green], vec![C::Gorilla]);
    CardDefinition {
        triggered_abilities: vec![on_self(EventKind::OpponentCausedYouToDiscard, mint(n(2), ape()))],
        ..instant("Gorilla Tactics", cost(&[generic(1), g()]), mint(n(1), ape()))
    }
}

/// Graveyard Dig — {1}{B/G}. Up to two black or green creature cards back from your graveyard; any two for {2}{B/G}{B/G}.
pub fn graveyard_dig() -> CardDefinition {
    let mud = hybrid(Color::Black, Color::Green);
    let dig = |filter: R| up_to(2, filter.from_your_graveyard(), to_hand(Selector::Target(0)));
    let hued = R::Creature.and(color(Color::Black).or(color(Color::Green)));
    CardDefinition {
        alternative_cost: Some(AlternativeCost {
            mana_cost: cost(&[generic(2), mud, mud]),
            effect_override: Some(dig(R::Creature)),
            ..Default::default()
        }),
        ..sorcery("Graveyard Dig", cost(&[generic(1), mud]), dig(hued))
    }
}

/// Very Cryptic Command — {1}{U}{U}{U} (one of six versions). Two of: untap two permanents; tap a player's one-word permanents; a new hand;
/// an instant or sorcery card back.
pub fn very_cryptic_command() -> CardDefinition {
    let terse = Selector::ControlledBy { who: PlayerRef::Target(0), filter: R::Permanent.and(words(1)) };
    let spell = R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery));
    let wheel = seq(vec![
        Effect::Discard { who: Selector::You, amount: Value::HandSizeOf(PlayerRef::You), random: false },
        draw_by(Value::CardsDiscardedThisEffect),
    ]);
    let modes = vec![
        targets(2, 2, R::Permanent, untap(Selector::Target(0))),
        target_player(R::Player, Effect::Tap { what: terse }),
        wheel,
        to_hand(tgt(spell.from_your_graveyard())),
    ];
    instant("Very Cryptic Command", cost(&[generic(1), u(), u(), u()]), Effect::ChooseN { picks: vec![0, 1], modes, up_to: None })
}
