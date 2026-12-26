//! Un-set cards the earlier runs left, Unglued to Unfinity. Tests in `tests/recent_b/unsets.rs`.

use super::alchemy_kit::{exiled_with_this, legend};
use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EquipBonus, EventKind,
    EventScope, Keyword, LandType, LoyaltyAbility, MayPlayDuration, PlaneswalkerSubtype, Predicate,
    SelectionRequirement as R, Subtypes, Zone,
};
use crate::effect::shortcut::{etb, your_choice_of};
use crate::effect::{DelayedTriggerKind, Duration, Effect, LibraryPosition, OpeningHandEffect, PlayerRef, Selector, StaticEffect, Value, ZoneDest};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w};

fn d6(results: Vec<(u8, u8, Effect)>) -> Effect {
    Effect::RollDie { sides: 6, count: n(1), modifier: n(0), reroll_at_most: 0, ignore_lowest: 0, results, on_doubles: None }
}

/// "At the beginning of each player's [step], that player …"
fn each_step(step: TurnStep, effect: Effect) -> crate::card::TriggeredAbility {
    on(EventKind::StepBegins(step), EventScope::AnyPlayer, effect)
}

/// Double Header — {3}{U}{U} 2/3 flier. Enters: you may bounce target permanent with a two-word name.
pub fn double_header() -> CardDefinition {
    let two_words = R::Permanent.and(R::NameWordsAtLeast(2)).and(R::Not(arc(R::NameWordsAtLeast(3))));
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(may("Return it to its owner's hand?", to_hand(tgt(two_words))))],
        ..creature("Double Header", cost(&[generic(3), u(), u()]), vec![C::Drake], 2, 3)
    }
}

/// Temp of the Damned — {2}{B} 3/3. Enters with a die's worth of funk counters; sheds one each upkeep, or goes.
pub fn temp_of_the_damned() -> CardDefinition {
    let funk = CounterType::Funk;
    let roll = d6(vec![(1, 6, Effect::AddCounter { what: Selector::This, kind: funk, amount: Value::LastDieRoll })]);
    let shift = Effect::If {
        cond: Predicate::SourceHasCountersAtLeast { counter: funk, n: 1 },
        then: Box::new(shed(Selector::This, funk, 1)),
        else_: Box::new(Effect::SacrificeSource),
    };
    CardDefinition {
        as_enters_effect: Some(roll),
        triggered_abilities: vec![upkeep(shift)],
        ..creature("Temp of the Damned", cost(&[generic(2), b()]), vec![C::Zombie], 3, 3)
    }
}

/// Mine, Mine, Mine! — {4}{G}{G}. Everyone picks up their library; no hand limit, no loss to an empty one, one spell a turn.
pub fn mine_mine_mine() -> CardDefinition {
    let libraries = Selector::CardsInZone { who: PlayerRef::EachPlayer, zone: Zone::Library, filter: R::Any };
    let gather = Effect::Move { what: libraries, to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) };
    let back = Effect::ShuffleHandAndGraveyardIntoLibrary { who: PlayerRef::EachPlayer };
    CardDefinition {
        triggered_abilities: vec![etb(gather), on_self(EventKind::PermanentLeavesBattlefield, back)],
        static_abilities: vec![
            stat("Players have no maximum hand size.", StaticEffect::AllPlayersNoMaximumHandSize),
            stat("Players don't lose the game for drawing from an empty library.", StaticEffect::NobodyLosesToEmptyLibrary),
            stat("Each player can't cast more than one spell each turn.", StaticEffect::OneSpellPerTurn),
        ],
        ..card("Mine, Mine, Mine!", cost(&[generic(4), g(), g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Free-for-All — {3}{U}. Every creature is exiled face down, and each upkeep gives that player one of them at random.
pub fn free_for_all() -> CardDefinition {
    let deal = Effect::Move {
        what: Selector::RandomOf(arc(exiled_with_this(R::Any))),
        to: ZoneDest::Battlefield { controller: PlayerRef::ActivePlayer, tapped: false },
    };
    let hide = Effect::ExileFaceDown { body: Box::new(Effect::ExileWithSource { what: each(R::Creature) }) };
    CardDefinition {
        triggered_abilities: vec![
            etb(hide),
            each_step(TurnStep::Upkeep, deal),
            on_self(
                EventKind::PermanentLeavesBattlefield,
                Effect::Move { what: exiled_with_this(R::Any), to: ZoneDest::Graveyard },
            ),
        ],
        ..card("Free-for-All", cost(&[generic(3), u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Gerrymandering — {2}{G}. Every land is dealt out again at random, to each player as many as they had.
pub fn gerrymandering() -> CardDefinition {
    sorcery("Gerrymandering", cost(&[generic(2), g()]), Effect::RedealLandsAtRandom)
}

/// Team Spirit — {2}{G}. The creatures of target player's team get +1/+1.
pub fn team_spirit() -> CardDefinition {
    let theirs = Selector::ControlledBy { who: PlayerRef::Target(0), filter: R::Creature };
    instant("Team Spirit", cost(&[generic(2), g()]), target_player(R::Player, pump(theirs, 1, 1)))
}

/// Curse of the Fire Penguin — {4}{R}{R} Aura. The creature is a 6/5 Penguin with trample, whose death gives the Curse back.
pub fn curse_of_the_fire_penguin() -> CardDefinition {
    let rise = Effect::ReturnSelfAttachedToChoiceOf { chooser: PlayerRef::You, filter: R::Creature };
    let consumed = EquipBonus {
        set_base_pt: Some((6, 5)),
        set_card_types: Some(vec![CardType::Creature]),
        set_creature_types: Some(vec![C::Penguin]),
        remove_abilities: true,
        keywords: vec![Keyword::Trample],
        ..Default::default()
    };
    CardDefinition {
        triggered_abilities: vec![on(EventKind::CreatureDied, EventScope::EnchantedBySource, rise)],
        ..aura("Curse of the Fire Penguin", cost(&[generic(4), r(), r()]), R::Creature, consumed)
    }
}

/// Greater Morphling — {6}{U}{U} 5/5. {2} for a keyword, a color, a type, a shift of size, or an untap. (An expansion symbol and an
/// artist are nothing the game reads.)
pub fn greater_morphling() -> CardDefinition {
    let it = || Selector::This;
    let k = |label: &'static str, keyword: Keyword| (label, grant_eot(it(), keyword));
    let walk = |label: &'static str, land: LandType| (label, grant_eot(it(), Keyword::Landwalk(land)));
    let ward = |label: &'static str, c: Color| (label, grant_eot(it(), Keyword::Protection(c)));
    let provokes = Effect::GrantTriggeredAbility {
        what: it(),
        trigger: Box::new(crate::effect::shortcut::provoke()),
        duration: Duration::EndOfTurn,
    };
    let learns = your_choice_of([
        k("Double strike", Keyword::DoubleStrike),
        k("Flying", Keyword::Flying),
        k("Trample", Keyword::Trample),
        k("First strike", Keyword::FirstStrike),
        k("Shadow", Keyword::Shadow),
        k("Fear", Keyword::Fear),
        k("Haste", Keyword::Haste),
        k("Banding", Keyword::Banding),
        k("Bushido 1", Keyword::Bushido(1)),
        ("Provoke", provokes),
        k("Rampage 1", Keyword::Rampage(1)),
        walk("Plainswalk", LandType::Plains),
        walk("Islandwalk", LandType::Island),
        walk("Swampwalk", LandType::Swamp),
        walk("Mountainwalk", LandType::Mountain),
        walk("Forestwalk", LandType::Forest),
        ward("Protection from white", Color::White),
        ward("Protection from blue", Color::Blue),
        ward("Protection from black", Color::Black),
        ward("Protection from red", Color::Red),
        ward("Protection from green", Color::Green),
    ]);
    let shift = your_choice_of([("+2/-2", pump(it(), 2, -2)), ("-2/+2", pump(it(), -2, 2))]);
    let duration = Duration::EndOfTurn;
    let does = |effect: Effect| act(cost(&[generic(2)]), effect);
    CardDefinition {
        activated_abilities: vec![
            does(learns),
            does(Effect::BecomeChosenColors { what: it(), duration }),
            does(Effect::BecomeChosenCreatureType { what: it(), duration, excluded: vec![] }),
            does(shift),
            does(untap(it())),
        ],
        ..creature("Greater Morphling", cost(&[generic(6), u(), u()]), vec![C::Shapeshifter], 5, 5)
    }
}

/// Shellephant — {1}{G}{G}, Turtle and/or Elephant. {0}: it is a 1/4 or a 3/3; it says which as it enters, the choice being free.
pub fn shellephant() -> CardDefinition {
    let size = |p, t| Effect::SetBasePT { what: Selector::This, power: n(p), toughness: n(t), duration: Duration::Permanent };
    CardDefinition {
        as_enters_effect: Some(Effect::AsEntersChooseMode(vec![size(3, 3), size(1, 4)])),
        activated_abilities: vec![act(ManaCost::default(), your_choice_of([("1/4", size(1, 4)), ("3/3", size(3, 3))]))],
        ..creature("Shellephant", cost(&[generic(1), g(), g()]), vec![C::Turtle, C::Elephant], 0, 0)
    }
}

/// An Attraction of Unfinity's, with the lights of one of its versions.
fn attraction(name: &'static str, lights: &[u8], visit: Effect) -> CardDefinition {
    CardDefinition {
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Attraction], ..Default::default() },
        attraction_lights: lights.to_vec(),
        triggered_abilities: vec![on_self(EventKind::VisitedAttraction, visit)],
        ..card(name, ManaCost::default(), CardType::Artifact, Effect::Noop)
    }
}

/// Storybook Ride — Visit: exile as many cards as Attractions visited this turn, playable this turn; what is left goes under the library.
pub fn storybook_ride() -> CardDefinition {
    let pages = Selector::TopOfLibrary { who: PlayerRef::You, count: Value::AttractionsVisitedThisTurn(PlayerRef::You) };
    let read = Effect::GrantMayPlay {
        what: Selector::ExiledThisResolution { filter: R::Any },
        duration: MayPlayDuration::EndOfThisTurn,
        to_owner: false,
        exile_after: false,
        pay_own_cost: true,
        any_color: false,
    };
    let under = ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Bottom };
    let shut = Effect::DelayUntil {
        kind: DelayedTriggerKind::NextEndStep,
        body: Box::new(Effect::Move { what: Selector::CardExiledWithSource, to: under }),
    };
    attraction("Storybook Ride", &[2, 5, 6], seq(vec![Effect::ExileLinked { what: pages }, read, shut]))
}

/// Jetpack Janitor — {2}{W} 3/2 with alpha strike.
pub fn jetpack_janitor() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::AlphaStrike],
        ..creature("Jetpack Janitor", cost(&[generic(2), w()]), vec![C::Human, C::Employee], 3, 2)
    }
}

/// Aardwolf's Advantage — {2}{R}. Your creatures get +2/+0 and alpha strike.
pub fn aardwolfs_advantage() -> CardDefinition {
    let mine = || each(yours(R::Creature));
    sorcery("Aardwolf's Advantage", cost(&[generic(2), r()]), seq(vec![pump(mine(), 2, 0), grant_eot(mine(), Keyword::AlphaStrike)]))
}

/// Champions of Archery — {3}{R} 1/4 with reach. Your commanders get +X/+0, X their number.
pub fn champions_of_archery() -> CardDefinition {
    let leaders = || yours(R::IsCommander);
    CardDefinition {
        keywords: vec![Keyword::Reach],
        static_abilities: vec![stat(
            "Commanders you control get +X/+0, where X is the number of commanders you control.",
            StaticEffect::PumpPTByValue { applies_to: each(leaders()), power: how_many(leaders()), toughness: n(0) },
        )],
        ..legend(creature("Champions of Archery", cost(&[generic(3), r()]), vec![C::Human, C::Archer], 1, 4))
    }
}

/// Fabled Path of Searo Point — a legendary Mountain. {W}{U}{B}{R}{G}, {T}: your creatures gain landwalk until end of turn.
pub fn fabled_path_of_searo_point() -> CardDefinition {
    let any_land = Keyword::LandwalkFiltered(arc(R::Land));
    CardDefinition {
        subtypes: Subtypes { land_types: vec![LandType::Mountain], ..Default::default() },
        activated_abilities: vec![
            crate::sets::tap_add(Color::Red),
            tap_act(cost(&[w(), u(), b(), r(), g()]), grant_eot(each(yours(R::Creature)), any_land)),
        ],
        ..legend(card("Fabled Path of Searo Point", ManaCost::default(), CardType::Land, Effect::Noop))
    }
}

/// Chandra, Gremlin Wrangler — {2}{R}{R} 3 loyalty. +1: a 2/2 Gremlin. −2: X damage, X your Gremlins.
pub fn chandra_gremlin_wrangler() -> CardDefinition {
    let gremlin = token("Gremlin", 2, 2, vec![Color::Red], vec![C::Gremlin]);
    let ability = |loyalty_cost, effect| LoyaltyAbility { loyalty_cost, effect, ..Default::default() };
    CardDefinition {
        subtypes: Subtypes { planeswalker_subtypes: vec![PlaneswalkerSubtype::Chandra], ..Default::default() },
        base_loyalty: 3,
        loyalty_abilities: vec![
            ability(1, mint(n(1), gremlin)),
            ability(-2, dmg(tgt(R::Creature.or(R::Player)), how_many(yours(kind(C::Gremlin))))),
        ],
        ..legend(card("Chandra, Gremlin Wrangler", cost(&[generic(2), r(), r()]), CardType::Planeswalker, Effect::Noop))
    }
}

/// Nira, Hellkite Duelist — {W}{U}{B}{R}{G} 6/6. Entering, your next loss this turn is three cards and 5 life instead.
pub fn nira_hellkite_duelist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Flying, Keyword::Trample, Keyword::Haste],
        triggered_abilities: vec![etb(Effect::NextLossThisTurnDraws { cards: 3, life: 5 })],
        ..legend(creature("Nira, Hellkite Duelist", cost(&[w(), u(), b(), r(), g()]), vec![C::Dragon], 6, 6))
    }
}

/// Buried Ogre — {1}{B}{B}{B} 6/4. You may begin the game with it in your graveyard, at the price of 1 life.
pub fn buried_ogre() -> CardDefinition {
    CardDefinition {
        opening_hand: Some(OpeningHandEffect::StartInGraveyard(lose(Selector::You, 1))),
        ..creature("Buried Ogre", cost(&[generic(1), b(), b(), b()]), vec![C::Zombie, C::Ogre], 6, 4)
    }
}

/// Form of the Squirrel — {G}. You are a Squirrel: nothing attacks or targets you, you cast nothing, and you die with it.
pub fn form_of_the_squirrel() -> CardDefinition {
    let you = token("Squirrel", 1, 1, vec![Color::Green], vec![C::Squirrel]);
    let gone = Effect::WhenLastCreatedTokenLeaves { body: Box::new(Effect::LoseGame { who: PlayerRef::You }) };
    let safe = StaticEffect::CreaturesCantAttackController { protect_planeswalkers: false, filter: None };
    CardDefinition {
        as_enters_effect: Some(seq(vec![mint(n(1), you), gone])),
        static_abilities: vec![
            stat("Creatures can't attack you.", safe),
            stat("You have shroud.", StaticEffect::ControllerHasShroud),
            stat("You can't cast spells.", StaticEffect::ControllerCantCastPermanentSpells),
            stat("You can't cast spells.", StaticEffect::ControllerCantCastInstantsOrSorceries),
        ],
        ..card("Form of the Squirrel", cost(&[g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Jalum Grifter — {3}{R}{R} 3/5. {1}{R}, {T}: three-card monte with two of your lands; found, it goes, else target permanent does.
pub fn jalum_grifter() -> CardDefinition {
    // Nobody can see the cards, so the opponent's pick is one in three.
    let missed = || destroy(tgt(R::Permanent));
    let monte = Effect::ChooseModeAtRandom(vec![Effect::SacrificeSource, missed(), missed()]);
    CardDefinition {
        activated_abilities: vec![only_if(control_n(R::Land, 2), tap_act(cost(&[generic(1), r()]), monte))],
        ..legend(creature("Jalum Grifter", cost(&[generic(3), r(), r()]), vec![C::Devil], 3, 5))
    }
}

/// Take the High Ground — {G}. Your creature fights one you don't control; the spell is exiled. (The team's point is the event's to count.)
pub fn take_the_high_ground() -> CardDefinition {
    let fight = Effect::Fight {
        attacker: tgt(yours(R::Creature)),
        defender: Selector::TargetFiltered { slot: 1, filter: R::Creature.and(R::Not(arc(R::ControlledByYou))) },
    };
    CardDefinition { exile_on_resolve: true, ..card("Take the High Ground", cost(&[g()]), CardType::Sorcery, fight) }
}

/// Point to the Scoreboard — {U}. A tapped creature of an opponent's goes home; scry 1; the spell is exiled.
pub fn point_to_the_scoreboard() -> CardDefinition {
    let effect = seq(vec![
        to_hand(tgt(theirs(R::Creature).and(R::Tapped))),
        Effect::Scry { who: PlayerRef::You, amount: n(1) },
    ]);
    CardDefinition { exile_on_resolve: true, ..card("Point to the Scoreboard", cost(&[u()]), CardType::Instant, effect) }
}

/// Alesha, Who Makes History — {2}{R}{W}{B} 4/3 first strike. Enters or attacks: a power-2-or-less creature back out of
/// your graveyard, attacking if she is.
pub fn alesha_who_makes_history() -> CardDefinition {
    let raise = |tapped| Effect::Move {
        what: tgt(R::Creature.and(R::PowerAtMost(2)).from_your_graveyard()),
        to: onto_yours(tapped),
    };
    let join = Effect::JoinCombatAttackingChosen { what: Selector::LastMoved, cleanup: Default::default() };
    let charge = Effect::MayDoElse {
        description: "Have it enter tapped and attacking?".into(),
        body: Box::new(seq(vec![raise(true), join])),
        else_: Box::new(raise(false)),
    };
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        triggered_abilities: vec![etb(raise(false)), crate::effect::shortcut::on_attack(charge)],
        ..legend(creature(
            "Alesha, Who Makes History",
            cost(&[generic(2), r(), w(), b()]),
            vec![C::Human, C::Warrior],
            4,
            3,
        ))
    }
}

/// Auspicious Aquarium — {5}. +2/+2 for your sea creatures; twelve different ones and no Brushwagg win on your upkeep.
pub fn auspicious_aquarium() -> CardDefinition {
    let sea = || {
        let kinds = [
            C::Clamfolk, C::Crab, C::Crocodile, C::Fish, C::Homarid, C::Jellyfish, C::Kraken, C::Leviathan, C::Lobster,
            C::Merfolk, C::Nautilus, C::Octopus, C::Otter, C::Oyster, C::Seal, C::Serpent, C::Shark, C::Sponge,
            C::Squid, C::Starfish, C::Trilobite, C::Turtle, C::Walrus, C::Whale,
        ];
        R::Creature.and(kinds.into_iter().map(kind).reduce(R::or).unwrap())
    };
    let full = both(
        Predicate::ValueAtLeast(Value::DistinctNamesControlledMatching(sea()), n(12)),
        not(control(kind(C::Brushwagg))),
    );
    CardDefinition {
        static_abilities: vec![stat(
            "Each sea creature you control gets +2/+2.",
            StaticEffect::PumpPT { applies_to: each(yours(sea())), power: 2, toughness: 2 },
        )],
        triggered_abilities: vec![filtered(upkeep(Effect::WinGame { who: PlayerRef::You }), full)],
        ..card("Auspicious Aquarium", cost(&[generic(5)]), CardType::Artifact, Effect::Noop)
    }
}
