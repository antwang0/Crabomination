//! Convention promos, playtest and un-set cards the ordinary rules carry whole. Tests in `tests/recent_b/playtest_w.rs`.

use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EnchantmentSubtype, EventKind, EventScope, Keyword,
    Predicate, SelectionRequirement as R, Subtypes, Supertype,
};
use crate::effect::{Duration, Effect, PlayerRef, RevealMissDest, Selector, StaticEffect, Value};
use crate::mana::{b, cost, g, generic, r, u, w, x, Color};

fn legend(d: CardDefinition) -> CardDefinition {
    CardDefinition { supertypes: vec![Supertype::Legendary], ..d }
}

/// The Cinematic Phoenix — {3}{B}{R} 4/4 flying, haste, protection from red. {1}, {T}: raise a legendary creature card. Tap six
/// untapped creatures: it comes back from the graveyard, and six legendary ones win the game.
pub fn the_cinematic_phoenix() -> CardDefinition {
    let rise = || Effect::Move { what: Selector::This, to: onto_yours(false) };
    let crew = Selector::TappedToPayForSourceThisTurn;
    let stars = Predicate::ValueAtLeast(Value::CountMatching { sel: arc(crew), filter: R::HasSupertype(Supertype::Legendary) }, n(6));
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Haste, Keyword::Protection(Color::Red)],
        activated_abilities: vec![
            ActivatedAbility {
                tap_cost: true,
                mana_cost: cost(&[generic(1)]),
                effect: Effect::Move {
                    what: tgt(R::Creature.and(R::HasSupertype(Supertype::Legendary)).and(R::InYourGraveyard)),
                    to: onto_yours(false),
                },
                ..Default::default()
            },
            ActivatedAbility {
                from_graveyard: true,
                tap_n_filter: Some((R::Creature, 6)),
                remembers_tapped: true,
                // Counted before the move: it comes back as a new object.
                effect: Effect::If {
                    cond: stars,
                    then: Box::new(seq(vec![rise(), Effect::WinGame { who: PlayerRef::You }])),
                    else_: Box::new(rise()),
                },
                ..Default::default()
            },
        ],
        ..legend(creature("The Cinematic Phoenix", cost(&[generic(3), b(), r()]), vec![C::Phoenix], 4, 4))
    }
}

/// Optimus Prime, Inspiring Leader — {3}{R}{W} 4/5 Autobot. {1}: turn a permanent of yours to its other face. {1}: he is a 6/6
/// Construct this turn, and your creatures trample.
pub fn optimus_prime_inspiring_leader() -> CardDefinition {
    let roll_out = seq(vec![
        Effect::BecomeCreatureType { what: Selector::This, creature_types: vec![C::Construct], duration: Duration::EndOfTurn },
        Effect::SetBasePT { what: Selector::This, power: n(6), toughness: n(6), duration: Duration::EndOfTurn },
        grant_eot(each(yours(R::Creature)), Keyword::Trample),
    ]);
    CardDefinition {
        activated_abilities: vec![
            ActivatedAbility { mana_cost: cost(&[generic(1)]), effect: Effect::Transform { what: tgt(yours(R::Permanent)) }, ..Default::default() },
            ActivatedAbility { mana_cost: cost(&[generic(1)]), effect: roll_out, ..Default::default() },
        ],
        ..also(CardType::Artifact, legend(creature("Optimus Prime, Inspiring Leader", cost(&[generic(3), r(), w()]), vec![C::Autobot], 4, 5)))
    }
}

/// The Legend of Arena — {1}{U}{R}{W} Saga, a commander. I, II: a 2/1 red Human Wizard, and this turn's spells cost {1} less for each
/// Wizard of yours. III: a planeswalker card from your library, with a loyalty counter more for each.
pub fn the_legend_of_arena() -> CardDefinition {
    let wizards = || how_many(yours(kind(C::Wizard)));
    let recruit = || {
        seq(vec![
            mint(n(1), token("Human Wizard", 2, 1, vec![Color::Red], vec![C::Human, C::Wizard])),
            Effect::SpellsCostLessThisTurnByValue { filter: R::Any, amount: wizards() },
        ])
    };
    let walker = seq(vec![
        tutor(R::Planeswalker, onto_yours(false)),
        Effect::AddCounter { what: Selector::LastMoved, kind: CounterType::Loyalty, amount: wizards() },
    ]);
    CardDefinition {
        can_be_commander: true,
        supertypes: vec![Supertype::Legendary],
        subtypes: Subtypes { enchantment_subtypes: vec![EnchantmentSubtype::Saga], ..Default::default() },
        saga_chapters: vec![(1, recruit()), (2, recruit()), (3, walker)],
        ..card("The Legend of Arena", cost(&[generic(1), u(), r(), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// M'Odo, the Gnarled Oracle — {B}{U}{G} 0/3. Eminence — {X}, Discard a card: a player reveals to a creature card of mana value X or
/// less; it is yours, and the rest are shuffled away.
pub fn modo_the_gnarled_oracle() -> CardDefinition {
    let find = Effect::RevealUntilFind {
        who: PlayerRef::Target(0),
        find: R::Creature.and(R::ManaValueAtMostXFromCost),
        to: onto_yours(false),
        cap: n(i32::from(i16::MAX)),
        life_per_revealed: 0,
        miss_dest: RevealMissDest::ShuffleIntoLibrary,
    };
    let eminence = |from_command_zone| ActivatedAbility {
        mana_cost: cost(&[x()]),
        discard_cost: Some((R::Any, 1)),
        from_command_zone,
        effect: target_player(R::Player, find.clone()),
        ..Default::default()
    };
    CardDefinition {
        activated_abilities: vec![eminence(false), eminence(true)],
        ..legend(creature("M'Odo, the Gnarled Oracle", cost(&[b(), u(), g()]), vec![C::Zombie, C::Elf, C::Wizard], 0, 3))
    }
}

/// Domesticated Watercourse — a tapped {U} or {B} land. {U}{B}: an Equipment artifact with equip {2} this turn. The wearer connects:
/// draw a card.
pub fn domesticated_watercourse() -> CardDefinition {
    let wade = seq(vec![
        Effect::SetCardTypesFor { what: Selector::This, card_types: vec![CardType::Artifact], duration: Duration::EndOfTurn },
        Effect::AddArtifactSubtypeFor { what: Selector::This, subtype: ArtifactSubtype::Equipment, duration: Duration::EndOfTurn },
        grant_eot(Selector::This, Keyword::Equip(cost(&[generic(2)]))),
    ]);
    let tap = |c| ActivatedAbility { tap_cost: true, effect: mana_of(vec![c]), ..Default::default() };
    CardDefinition {
        static_abilities: vec![crate::sets::enters_tapped()],
        activated_abilities: vec![
            tap(Color::Blue),
            tap(Color::Black),
            ActivatedAbility { mana_cost: cost(&[u(), b()]), effect: wade, ..Default::default() },
        ],
        triggered_abilities: vec![on(EventKind::DealsCombatDamageToPlayer, EventScope::EnchantedBySource, draw(1))],
        ..card("Domesticated Watercourse", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// Arteeoh, Dread Scavenger — {1}{B}{G}{U} 3/3 flying, deathtouch. Connects: you may exchange control of two other artifacts; when you
/// do, a token copy of an artifact you don't control, a 1/1 green Squirrel creature besides.
pub fn arteeoh_dread_scavenger() -> CardDefinition {
    let other = || R::Artifact.and(R::OtherThanSource);
    let nest = Effect::CreateTokenCopyOf {
        who: PlayerRef::You,
        count: n(1),
        source: tgt(R::Artifact.and(R::ControlledByYou.negate())),
        extra_creature_types: vec![C::Squirrel],
        extra_card_types: vec![CardType::Creature],
        override_pt: Some((1, 1)),
        override_colors: None,
        enters_tapped: false,
        non_legendary: false,
        legendary: false,
        extra_keywords: vec![],
        no_mana_cost: false,
        enters_with_counters: None,
        remove_keywords: vec![],
    };
    let green = Effect::AmendCopiableValues {
        what: Selector::LastCreatedToken,
        name: None,
        set_creature_types: None,
        add_creature_types: vec![],
        legendary: false,
        add_colors: vec![Color::Green],
        set_card_types: None,
    };
    let swap = Effect::ExchangeControl {
        a: Selector::TargetFiltered { slot: 0, filter: other() },
        b: Selector::TargetFiltered { slot: 1, filter: other().and(R::OtherThanTargetSlot(0)) },
    };
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Deathtouch],
        triggered_abilities: vec![on_self(
            EventKind::DealsCombatDamageToPlayer,
            may("Exchange control of the two artifacts?", seq(vec![swap, Effect::Reflexive { body: Box::new(seq(vec![nest, green])) }])),
        )],
        ..also(CardType::Artifact, legend(creature("Arteeoh, Dread Scavenger", cost(&[generic(1), b(), g(), u()]), vec![C::Robot], 3, 3)))
    }
}

/// Htbr, Racetrack Referee — {1}{W} 2/2. Nobody casts for an alternative cost, or for free.
pub fn htbr_racetrack_referee() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Players can't cast spells by paying alternative costs or without paying their mana costs.",
            StaticEffect::NoAlternativeCosts,
        )],
        ..legend(creature("Htbr, Racetrack Referee", cost(&[generic(1), w()]), vec![C::Homunculus], 2, 2))
    }
}

/// Dan, Shrewd Trader — {3}{B} 3/4. You bargain with any permanent. You cast a bargained spell: copy it.
pub fn dan_shrewd_trader() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "You can bargain any permanent instead of just artifacts, enchantments, and tokens.",
            StaticEffect::ControllerBargainsAnyPermanent,
        )],
        triggered_abilities: vec![you_cast(R::Bargained, Effect::CopySpell { what: Selector::TriggerSource, count: n(1) })],
        ..legend(creature("Dan, Shrewd Trader", cost(&[generic(3), b()]), vec![C::Human, C::Gamer], 3, 4))
    }
}

/// Enroll in the Coalition — {3}{W}. You are a Flagbearer, and your opponents choose at least one when they target.
pub fn enroll_in_the_coalition() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![
            stat("You are a Flagbearer.", StaticEffect::ControllerIsFlagbearer),
            stat(
                "While choosing targets as part of casting a spell or activating an ability, your opponents must choose at least one Flagbearer if able.",
                StaticEffect::FlagbearersMustBeTargeted,
            ),
        ],
        ..card("Enroll in the Coalition", cost(&[generic(3), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Frie, Displaced in Time — {U}{B}{R} 3/3. A card exiled because it was warped gets three time counters and suspend.
pub fn frie_displaced_in_time() -> CardDefinition {
    // The card in exile, not "that spell" on the stack.
    let there = Selector::MatchingAmong { inner: arc(Selector::TriggerSource), filter: R::ExiledByWarp };
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(EventKind::CardExiled, EventScope::AnyPlayer, Effect::GrantSuspend { what: there, time_counters: 3 }),
            subject(R::ExiledByWarp),
        )],
        ..legend(creature("Frie, Displaced in Time", cost(&[u(), b(), r()]), vec![C::Human, C::Citizen], 3, 3))
    }
}

/// The Countess of Counterspells — {1}{U} 1/3 flying. A permanent spell of yours may be countered for a token copy that is only a
/// Nail artifact. {U}{U}: counter target spell, with ten Nails.
pub fn the_countess_of_counterspells() -> CardDefinition {
    let nail = || Selector::LastCreatedTokens;
    let hammer = seq(vec![
        Effect::CounterSpell { what: Selector::TriggerSource },
        when(
            not(subject(R::IsSpellOnStack)),
            seq(vec![
                crate::effect::shortcut::token_copy_of(PlayerRef::You, n(1), Selector::TriggerSource),
                Effect::SetCardTypesTo { what: nail(), card_types: vec![CardType::Artifact] },
                Effect::BecomeArtifactSubtypesFor { what: nail(), subtypes: vec![ArtifactSubtype::Nail], duration: Duration::Permanent },
            ]),
        ),
    ]);
    let permanent = R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)).negate();
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![you_cast(permanent, may("Counter it for a Nail that's a copy of it?", hammer))],
        activated_abilities: vec![only_if(
            control_n(R::HasArtifactSubtype(ArtifactSubtype::Nail), 10),
            act(cost(&[u(), u()]), Effect::CounterSpell { what: tgt(R::IsSpellOnStack) }),
        )],
        ..legend(creature("The Countess of Counterspells", cost(&[generic(1), u()]), vec![C::Faerie, C::Artist], 1, 3))
    }
}
