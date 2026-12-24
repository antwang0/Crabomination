//! Magic: The Gathering Arena's own cards: seek, conjure, perpetual changes,
//! boons and spellbooks once more, A to M. Tests in
//! `tests/recent_b/alchemy_h.rs`.

use super::alchemy_books as books;
use super::alchemy_kit::*;
use super::cmdr_kit::{
    act, arc, card, control, creature, destroy, discards, dmg, each, end_step, etb_if, filtered, gain, grant_eot, how_many,
    kind, lose, may, mint, n, named, not, on, on_self, pump_by, put, seq, stat, subject, target_player, tap_act, tgt, theirs,
    token, up_to, upkeep, when, you_cast, yours,
};
use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType as C, EventKind, EventScope, Keyword,
    LandType, MayPlayDuration, PlaneswalkerSubtype, Predicate, SelectionRequirement as R, Subtypes, Supertype,
    TokenDefinition, TriggeredAbility, WardCost, Zone,
};
use crate::effect::shortcut::{choose_one_then, chosen_one, enlist, etb, on_attack, on_dies, prowess};
use crate::effect::{
    Conjure, Conjured, DelayedTriggerKind, Duration, Effect, KeywordAct, LibraryPosition, LoyaltyAbility, ManaPayload,
    Perpetual, PlayerRef, Selector, StaticEffect, Value, VoteOption, ZoneDest,
};
use crate::mana::{Color, b, cost, g, generic, hybrid, r, u, w};

fn opponents() -> Selector {
    Selector::Player(PlayerRef::EachOpponent)
}

fn them() -> Selector {
    Selector::Player(PlayerRef::Target(0))
}

fn hand_of(who: PlayerRef, filter: R) -> Selector {
    Selector::CardsInZone { who, zone: Zone::Hand, filter }
}

/// "Choose up to one of [what]. If you do, [then]"
fn may_choose(what: Selector, then: Effect) -> Effect {
    Effect::ChooseSomeAmong {
        what,
        chooser: PlayerRef::You,
        count: n(1),
        up_to: true,
        chosen: Box::new(then),
        other: Box::new(Effect::Noop),
    }
}

/// "[They] discard a [filter] card with the greatest mana value among cards in their hand."
fn discards_dearest(who: PlayerRef, filter: R) -> Effect {
    let what = Selector::TakeGreatestManaValue { inner: arc(hand_of(who, filter)), count: arc(n(1)) };
    Effect::DiscardThese { what, exile: false }
}

fn onto_yours() -> ZoneDest {
    onto_battlefield(false)
}

fn sorcery_only(a: ActivatedAbility) -> ActivatedAbility {
    ActivatedAbility { sorcery_speed: true, ..a }
}

/// "{T}: Add one mana of any color."
fn any_color() -> ActivatedAbility {
    tap_act(cost(&[]), Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(n(1)) })
}

/// A Golden Opportunity — {2}{G} Saga. I: a Gilded Goose. II, III: tap a Bird and sacrifice an artifact for a Golden Egg.
pub fn a_golden_opportunity() -> CardDefinition {
    let lay = seq(vec![
        Effect::Sacrifice { who: Selector::You, count: n(1), filter: R::Artifact },
        conjure("Golden Egg", onto_yours()),
    ]);
    let sit = when(
        control(R::Artifact),
        Effect::MayTap {
            description: "Tap a Bird and sacrifice an artifact?".into(),
            filter: kind(C::Bird),
            count: n(1),
            then: Box::new(lay),
            else_: None,
        },
    );
    let chapters = vec![(1, conjure("Gilded Goose", onto_yours())), (2, sit.clone()), (3, sit)];
    saga("A Golden Opportunity", cost(&[generic(2), g()]), chapters)
}

/// Algorithmic Ferocity — {G} Sorcery. A creature of yours gains indestructible and +1/+0 for each card of mana value 4 or
/// greater in your hand, then fights an opponent's creature.
pub fn algorithmic_ferocity() -> CardDefinition {
    let mine = || Selector::TargetFiltered { slot: 0, filter: yours(R::Creature) };
    let dear = Value::CountOf(arc(in_hand(R::ManaValueAtLeast(4))));
    card(
        "Algorithmic Ferocity",
        cost(&[g()]),
        CardType::Sorcery,
        seq(vec![
            grant_eot(mine(), Keyword::Indestructible),
            pump_by(Selector::Target(0), dear, n(0)),
            Effect::Fight {
                attacker: Selector::Target(0),
                defender: Selector::TargetFiltered { slot: 1, filter: theirs(R::Creature) },
            },
        ]),
    )
}

/// Benalish Knight-Counselor — {W} 2/1 enlist. Enlists: a boon, your next creature enters with a +1/+1 counter.
pub fn benalish_knight_counselor() -> CardDefinition {
    let advice = boon(you_cast(R::Creature, enters_with(&[])));
    CardDefinition {
        triggered_abilities: vec![enlist(), on_self(EventKind::Performed(KeywordAct::Enlisted), advice)],
        ..creature("Benalish Knight-Counselor", cost(&[w()]), vec![C::Human, C::Knight], 2, 1)
    }
}

/// Bend Mortal Limits — {B} Sorcery. Exile a creature or planeswalker card from a player's hand; a duplicate of it into
/// your graveyard.
pub fn bend_mortal_limits() -> CardDefinition {
    card(
        "Bend Mortal Limits",
        cost(&[b()]),
        CardType::Sorcery,
        target_player(
            R::Player,
            seq(vec![
                Effect::LookAtHand { who: them() },
                may_choose(
                    hand_of(PlayerRef::Target(0), R::Creature.or(R::Planeswalker)),
                    seq(vec![
                        Effect::Exile { what: chosen_one() },
                        duplicate(chosen_one(), ZoneDest::Graveyard),
                    ]),
                ),
            ]),
        ),
    )
}

/// Blood Age Muster — {R}{W} Enchantment. Cards leave your graveyard, once each turn: a random card from its spellbook onto
/// the battlefield, perpetually 2/2.
pub fn blood_age_muster() -> CardDefinition {
    let muster = seq(vec![
        conjures(Conjured::RandomFrom(book(books::BLOOD_AGE_MUSTER)), n(1), onto_yours()),
        perpetually(Selector::LastMoved, Perpetual { base_pt: Some((n(2), n(2))), ..Default::default() }),
    ]);
    CardDefinition {
        triggered_abilities: vec![once_each_turn(on(EventKind::CardLeftGraveyard, EventScope::YourControl, muster))],
        ..card("Blood Age Muster", cost(&[r(), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Bloodrage Alpha — {3}{R} 4/4. Enters: another Wolf or Werewolf of yours fights; or a boon, your next one fights as it
/// enters.
pub fn bloodrage_alpha() -> CardDefinition {
    let pack = || kind(C::Wolf).or(kind(C::Werewolf));
    let foe = || R::Creature.and(R::ControlledByYou.negate());
    let brawl = Effect::Fight {
        attacker: Selector::TargetFiltered { slot: 0, filter: yours(R::Creature.and(pack()).and(R::OtherThanSource)) },
        defender: Selector::TargetFiltered { slot: 1, filter: foe() },
    };
    let ambush =
        etb(up_to(1, foe(), Effect::Fight { attacker: Selector::This, defender: Selector::Target(0) }));
    let howl = boon(you_cast(
        R::Creature.and(pack()),
        Effect::SpellGainsTrigger { what: Selector::TriggerSource, trigger: Box::new(ambush) },
    ));
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ChooseMode(vec![brawl, howl]))],
        ..creature("Bloodrage Alpha", cost(&[generic(3), r()]), vec![C::Wolf], 4, 4)
    }
}

/// "Target player reveals their nonland cards. You may exile one; if you do, that player conjures [consolation] into their
/// hand."
fn trades_for(consolation: &str) -> Effect {
    let gift = Effect::Conjure(Box::new(Conjure {
        who: PlayerRef::Target(0),
        what: Conjured::Named(vec![consolation.into()]),
        count: n(1),
        to: to_your_hand(),
    }));
    target_player(
        R::Player,
        seq(vec![
            Effect::LookAtHand { who: them() },
            may_choose(
                hand_of(PlayerRef::Target(0), R::Nonland),
                seq(vec![Effect::Exile { what: chosen_one() }, gift]),
            ),
        ]),
    )
}

/// Boisterous Clique — {1}{B}{B} 3/1 flash, flier. Enters: exile a nonland card from a player's hand for a Mind Stone.
pub fn boisterous_clique() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Flying],
        triggered_abilities: vec![etb(trades_for("Mind Stone"))],
        ..creature("Boisterous Clique", cost(&[generic(1), b(), b()]), vec![C::Faerie, C::Warlock], 3, 1)
    }
}

/// Juggernaut Peddler — {W}{B} 2/2 vigilance. Enters: exile a nonland card from a player's hand for a Juggernaut.
pub fn juggernaut_peddler() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![etb(trades_for("Juggernaut"))],
        ..creature("Juggernaut Peddler", cost(&[w(), b()]), vec![C::Human, C::Artificer], 2, 2)
    }
}

/// Break Expectations — {B} Sorcery. Exile a card of mana value 2 or greater from a player's hand; they draft from its
/// spellbook.
pub fn break_expectations() -> CardDefinition {
    let salve = Effect::Conjure(Box::new(Conjure {
        who: PlayerRef::Target(0),
        what: Conjured::Draft(book(books::BREAK_EXPECTATIONS)),
        count: n(1),
        to: to_your_hand(),
    }));
    card(
        "Break Expectations",
        cost(&[b()]),
        CardType::Sorcery,
        target_player(
            R::Player,
            seq(vec![
                Effect::RevealHand { who: PlayerRef::Target(0) },
                choose_one_then(
                    hand_of(PlayerRef::Target(0), R::ManaValueAtLeast(2)),
                    PlayerRef::You,
                    seq(vec![Effect::Exile { what: chosen_one() }, salve]),
                ),
            ]),
        ),
    )
}

/// Cackling Observer — {1}{B}{B} 3/1 flier. Enters: exile a nonland card from an opponent's hand. Leaves: its owner seeks a
/// nonland card of lesser mana value.
pub fn cackling_observer() -> CardDefinition {
    let taken = || arc(Selector::CardExiledWithSource);
    let less = Value::Diff(arc(Value::ManaValueOf(taken())), arc(n(1)));
    let owner = || PlayerRef::OwnerOf(taken());
    let amends = when(
        Predicate::SelectorExists(Selector::CardExiledWithSource),
        when(
            Predicate::ValueAtLeast(less.clone(), n(0)),
            Effect::WithX {
                x: less,
                body: Box::new(Effect::Seek {
                    who: owner(),
                    filter: R::Nonland.and(R::ManaValueAtMostXFromCost),
                    count: n(1),
                    to: ZoneDest::Hand(owner()),
                }),
            },
        ),
    );
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            etb(target_player(
                R::OpponentPlayer,
                seq(vec![
                    Effect::RevealHand { who: PlayerRef::Target(0) },
                    choose_one_then(
                        hand_of(PlayerRef::Target(0), R::Nonland),
                        PlayerRef::You,
                        Effect::ExileWithSource { what: chosen_one() },
                    ),
                ]),
            )),
            on_self(EventKind::PermanentLeavesBattlefield, amends),
        ],
        ..creature("Cackling Observer", cost(&[generic(1), b(), b()]), vec![C::Imp], 3, 1)
    }
}

/// Champions of Tyr — {2}{W}{W} 4/3 flier, double team. Enters: a boon, your next creature enters with a +1/+1, flying or
/// lifelink counter.
pub fn champions_of_tyr() -> CardDefinition {
    let counter = |keyword| Effect::SpellEntersWithKeywordCounter { what: Selector::TriggerSource, keyword };
    // "Your choice of" is made as the boon resolves: no mode of the trigger.
    let pick = Effect::PlayerChoosesOne {
        who: PlayerRef::You,
        options: vec![
            VoteOption::new("A +1/+1 counter", enters_with(&[])),
            VoteOption::new("A flying counter", counter(Keyword::Flying)),
            VoteOption::new("A lifelink counter", counter(Keyword::Lifelink)),
        ],
    };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack(Effect::DoubleTeam), etb(boon(you_cast(R::Creature, pick)))],
        ..creature("Champions of Tyr", cost(&[generic(2), w(), w()]), vec![C::Angel, C::Knight], 4, 3)
    }
}

/// Chronicler of Worship — {1}{G} 1/1. Enters: a random Shrine card from the top seven to hand, perpetually {1} cheaper,
/// then shuffle. {T}: any color.
pub fn chronicler_of_worship() -> CardDefinition {
    let shrines = Selector::MatchingAmong {
        inner: arc(Selector::TopOfLibrary { who: PlayerRef::You, count: n(7) }),
        filter: R::HasEnchantmentSubtype(crate::card::EnchantmentSubtype::Shrine),
    };
    let find = seq(vec![
        Effect::Move { what: random_of(shrines), to: to_your_hand() },
        perpetual_discount(Selector::LastMoved, 1),
        Effect::ShuffleLibrary { who: PlayerRef::You },
    ]);
    CardDefinition {
        triggered_abilities: vec![etb(find)],
        activated_abilities: vec![any_color()],
        ..creature("Chronicler of Worship", cost(&[generic(1), g()]), vec![C::Human, C::Monk], 1, 1)
    }
}

/// Circadian Struggle — {4}{G/U}{G/U} Instant. Vivid: seek X cards sharing a color with your permanents, perpetually {X}
/// cheaper, X the colors among them.
pub fn circadian_struggle() -> CardDefinition {
    let hue = || hybrid(Color::Green, Color::Blue);
    let colors = Value::DistinctColorsAmong(arc(each(yours(R::Permanent))));
    let find = seq(vec![
        seek_to(R::SharesColorWithPermanentYouControl, Value::XFromCost, to_your_hand()),
        perpetually(Selector::LastMoved, Perpetual { cost_less: Some(Value::XFromCost), ..Default::default() }),
    ]);
    card(
        "Circadian Struggle",
        cost(&[generic(4), hue(), hue()]),
        CardType::Instant,
        Effect::WithX { x: colors, body: Box::new(find) },
    )
}

/// Citystalker Connoisseur — {3}{B} 3/3 deathtouch. Enters: an opponent discards their dearest nonland card, and a Blood
/// token.
pub fn citystalker_connoisseur() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![etb(target_player(
            R::OpponentPlayer,
            seq(vec![
                discards_dearest(PlayerRef::Target(0), R::Nonland),
                mint(n(1), crabomination_base::tokens::blood_token()),
            ]),
        ))],
        ..creature("Citystalker Connoisseur", cost(&[generic(3), b()]), vec![C::Vampire], 3, 3)
    }
}

/// Cogwork Progenitor — {1}{W} 2/2. Your end step: exile another artifact, or an artifact card in your graveyard, to seek
/// an artifact card, perpetually a 1/1 Gnome creature.
pub fn cogwork_progenitor() -> CardDefinition {
    let scrap = Selector::Both(
        arc(in_graveyard(R::Artifact)),
        arc(each(yours(R::Artifact.and(R::OtherThanSource)))),
    );
    let gnome = Perpetual {
        base_pt: Some((n(1), n(1))),
        card_types: vec![CardType::Creature],
        creature_types: vec![C::Gnome],
        ..Default::default()
    };
    let rebuild = seq(vec![
        Effect::Exile { what: chosen_one() },
        Effect::ClearLastMoved,
        seek(R::Artifact),
        perpetually(Selector::LastMoved, gnome),
    ]);
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![end_step(may_choose(scrap, rebuild))],
        ..creature("Cogwork Progenitor", cost(&[generic(1), w()]), vec![C::Gnome], 2, 2)
    }
}

/// Crescendo Conductor // Boltwave — {1}{R} 2/2 reach. You conjure: it becomes prepared. {R} Sorcery: 3 damage to each
/// opponent.
pub fn crescendo_conductor() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach],
        triggered_abilities: vec![on(
            EventKind::Performed(KeywordAct::Conjured),
            EventScope::YourControl,
            prepares(),
        )],
        prepare_spell: Some(arc(card("Boltwave", cost(&[r()]), CardType::Sorcery, dmg(opponents(), n(3))))),
        ..creature("Crescendo Conductor", cost(&[generic(1), r()]), vec![C::Orc, C::Sorcerer], 2, 2)
    }
}

/// Dazzling Flameweaver — {1}{B}{R} 3/3 menace, ward—3 life. Your creatures connect: a random card from its spellbook into
/// exile, playable until the end of your next turn.
pub fn dazzling_flameweaver() -> CardDefinition {
    let weave = seq(vec![
        conjures(Conjured::RandomFrom(book(books::DAZZLING_FLAMEWEAVER)), n(1), ZoneDest::Exile),
        playable(MayPlayDuration::EndOfControllersNextTurn, false),
    ]);
    CardDefinition {
        keywords: vec![Keyword::Menace, Keyword::Ward(WardCost::Life(3))],
        triggered_abilities: vec![once_per_batch(filtered(
            on(EventKind::DealsCombatDamageToPlayer, EventScope::YourControl, weave),
            subject(R::Creature),
        ))],
        ..creature("Dazzling Flameweaver", cost(&[generic(1), b(), r()]), vec![C::Lizard, C::Warlock], 3, 3)
    }
}

/// Deviant Skytech — {2}{U} Enchantment, start your engines. Enters: two 1/1 flying Thopters. Max speed: sacrifice it for
/// two more.
pub fn deviant_skytech() -> CardDefinition {
    let thopters = || {
        let thopter = TokenDefinition {
            card_types: vec![CardType::Artifact, CardType::Creature],
            keywords: vec![Keyword::Flying],
            ..token("Thopter", 1, 1, vec![], vec![C::Thopter])
        };
        mint(n(2), thopter)
    };
    CardDefinition {
        keywords: vec![Keyword::StartYourEngines],
        triggered_abilities: vec![etb(thopters())],
        activated_abilities: vec![ActivatedAbility {
            sac_cost: true,
            condition: Some(Predicate::SpeedAtLeast { who: PlayerRef::You, speed: 4 }),
            ..act(cost(&[]), thopters())
        }],
        ..card("Deviant Skytech", cost(&[generic(2), u()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Dragonborn Immolator — {3}{R} 2/4. {2}{R}: +2/+0. Dies with power: a boon, your next creature spell perpetually gets
/// that much power.
pub fn dragonborn_immolator() -> CardDefinition {
    let power = || Value::PowerOf(arc(Selector::This));
    let gift = you_cast(R::Creature, perpetual_pump_by(Selector::TriggerSource, Value::XFromCost, n(0)));
    CardDefinition {
        activated_abilities: vec![act(cost(&[generic(2), r()]), pump_by(Selector::This, n(2), n(0)))],
        triggered_abilities: vec![on_dies(when(
            Predicate::ValueAtLeast(power(), n(1)),
            Effect::GetBoonNoting { noted: power(), trigger: Box::new(gift) },
        ))],
        ..creature("Dragonborn Immolator", cost(&[generic(3), r()]), vec![C::Dragon, C::Shaman], 2, 4)
    }
}

/// Drover of the Swine — {2}{W}{B}{G} 5/5. Enters: a Pig of your choice; or up to three differently named Boar cards back
/// from your graveyard.
pub fn drover_of_the_swine() -> CardDefinition {
    let herd = R::Creature.and(kind(C::Boar)).and(R::InYourGraveyard).and(R::NameDiffersFromOtherTargets);
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ChooseMode(vec![
            conjures(Conjured::ChosenFrom(book(books::THREE_PIGS)), n(1), onto_yours()),
            up_to(3, herd, Effect::Move { what: Selector::Target(0), to: onto_yours() }),
        ]))],
        ..creature(
            "Drover of the Swine",
            cost(&[generic(2), w(), b(), g()]),
            vec![C::Human, C::Warlock],
            5,
            5,
        )
    }
}

/// Swine Rebellion — {2}{G} Sorcery. With three differently named Boars, all three Pigs onto the battlefield; else two of
/// your choice, one of them onto it.
pub fn swine_rebellion() -> CardDefinition {
    let names = Value::DistinctNamesControlledMatching(kind(C::Boar));
    let two = seq(vec![
        conjures(Conjured::ChosenFrom(book(books::THREE_PIGS)), n(2), to_your_hand()),
        choose_one_then(
            Selector::LastMoved,
            PlayerRef::You,
            Effect::Move { what: chosen_one(), to: onto_yours() },
        ),
    ]);
    card(
        "Swine Rebellion",
        cost(&[generic(2), g()]),
        CardType::Sorcery,
        Effect::If {
            cond: Predicate::ValueAtLeast(names, n(3)),
            then: Box::new(conjures(Conjured::Named(book(books::THREE_PIGS)), n(1), onto_yours())),
            else_: Box::new(two),
        },
    )
}

/// Echoing Cavern — Land — Cave. As it enters, choose a creature type. {T}: {C}, or any color for a spell of the type.
/// Exhaust {4}, {T}: seek a card of the type.
pub fn echoing_cavern() -> CardDefinition {
    let of_type = ManaPayload::RestrictedToChosenTypePlain(Box::new(ManaPayload::AnyOneColor(n(1))));
    let add = |pool| tap_act(cost(&[]), Effect::AddMana { who: PlayerRef::You, pool });
    CardDefinition {
        subtypes: Subtypes { land_types: vec![LandType::Cave], ..Default::default() },
        activated_abilities: vec![
            add(ManaPayload::Colorless(n(1))),
            add(of_type),
            ActivatedAbility {
                exhaust: true,
                ..tap_act(cost(&[generic(4)]), seek(R::IsSourceChosenCreatureType))
            },
        ],
        as_enters_effect: Some(Effect::NameCreatureType { what: Selector::This }),
        ..card("Echoing Cavern", cost(&[]), CardType::Land, Effect::Noop)
    }
}

/// Enduring Friendship — {1}{U}{R} 2/2 double team. Your instants and sorceries give your Otters and enchantment creatures
/// +1/+1. Dies as a creature: it returns as an enchantment.
pub fn enduring_friendship() -> CardDefinition {
    let friends = yours(R::Creature.and(kind(C::Otter).or(R::Enchantment)));
    CardDefinition {
        card_types: vec![CardType::Enchantment, CardType::Creature],
        triggered_abilities: vec![
            on_attack(Effect::DoubleTeam),
            you_cast(instant_or_sorcery(), super::cmdr_kit::pump(each(friends), 1, 1)),
            on_dies(Effect::ReturnSelfAsEnchantment),
        ],
        ..creature("Enduring Friendship", cost(&[generic(1), u(), r()]), vec![C::Otter, C::Glimmer], 2, 2)
    }
}

/// Flames of Moradin — {2}{R}{R} Sorcery. Destroy up to three artifacts; a duplicate of each nontoken one, perpetually
/// castable for {R} and sacrificed at your end step.
pub fn flames_of_moradin() -> CardDefinition {
    let embers = Perpetual {
        castable_for: Some(cost(&[r()])),
        triggered: vec![end_step(Effect::SacrificeSource)],
        ..Default::default()
    };
    let ruined = Selector::DestroyedThisResolution { filter: R::Artifact.and(R::NotToken) };
    card(
        "Flames of Moradin",
        cost(&[generic(2), r(), r()]),
        CardType::Sorcery,
        seq(vec![
            up_to(3, R::Artifact, destroy(Selector::Target(0))),
            Effect::ClearLastMoved,
            duplicate(ruined, to_your_hand()),
            perpetually(Selector::LastMoved, embers),
        ]),
    )
}

/// Fragment Reality — {W} Instant. Exile an opponent's nontoken artifact, creature or enchantment; that player gets a
/// random cheaper creature card from their library, tapped.
pub fn fragment_reality() -> CardDefinition {
    let victim = theirs(R::Artifact.or(R::Creature).or(R::Enchantment)).and(R::NotToken);
    let holder = || PlayerRef::ControllerOf(arc(Selector::Target(0)));
    let less = Value::Diff(arc(Value::ManaValueOf(arc(Selector::Target(0)))), arc(n(1)));
    let cheaper = Selector::CardsInZone {
        who: holder(),
        zone: Zone::Library,
        filter: R::Creature.and(R::ManaValueAtMostXFromCost),
    };
    let fill = when(
        Predicate::ValueAtLeast(less.clone(), n(0)),
        Effect::WithX {
            x: less,
            body: Box::new(Effect::Move {
                what: random_of(cheaper),
                to: ZoneDest::Battlefield { controller: holder(), tapped: true },
            }),
        },
    );
    card(
        "Fragment Reality",
        cost(&[w()]),
        CardType::Instant,
        seq(vec![Effect::Exile { what: tgt(victim) }, fill]),
    )
}

/// Galathul Galecaller // Corvid Squall — {1}{U} 2/1 flash, flier. Attacks: it becomes prepared. {1}{U} Sorcery, storm: a
/// Storm Crow.
pub fn galathul_galecaller() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash, Keyword::Flying],
        triggered_abilities: vec![on_attack(prepares())],
        prepare_spell: Some(arc(CardDefinition {
            keywords: vec![Keyword::Storm],
            ..card(
                "Corvid Squall",
                cost(&[generic(1), u()]),
                CardType::Sorcery,
                conjure("Storm Crow", onto_yours()),
            )
        })),
        ..creature("Galathul Galecaller", cost(&[generic(1), u()]), vec![C::Bird, C::Wizard], 2, 1)
    }
}

pub(super) fn loyalty(loyalty_cost: i32, effect: Effect) -> LoyaltyAbility {
    LoyaltyAbility { loyalty_cost, effect, ..Default::default() }
}

/// Garruk, Wrath of the Wilds — {2}{G}{G}, loyalty 4. +1: a creature card in your hand perpetually gets +1/+1 and costs {1}
/// less. −1: draft a creature onto the battlefield. −6: your creatures get +3/+3 and trample.
pub fn garruk_wrath_of_the_wilds() -> CardDefinition {
    let change = Perpetual { pump: Some((n(1), n(1))), cost_less: Some(n(1)), ..Default::default() };
    let all = || each(yours(R::Creature));
    CardDefinition {
        base_loyalty: 4,
        subtypes: Subtypes { planeswalker_subtypes: vec![PlaneswalkerSubtype::Garruk], ..Default::default() },
        loyalty_abilities: vec![
            loyalty(1, choose_in_hand(R::Creature, |it| perpetually(it, change))),
            loyalty(-1, draft(books::GARRUK, onto_yours())),
            loyalty(
                -6,
                seq(vec![super::cmdr_kit::pump(all(), 3, 3), grant_eot(all(), Keyword::Trample)]),
            ),
        ],
        ..legend(card(
            "Garruk, Wrath of the Wilds",
            cost(&[generic(2), g(), g()]),
            CardType::Planeswalker,
            Effect::Noop,
        ))
    }
}

/// Ghitu Embercoiler — {1}{R} 2/2 prowess. Your first main phase: discard a card to exile a dearer one from your library,
/// playable until the end of your next turn.
pub fn ghitu_embercoiler() -> CardDefinition {
    let coil = Effect::WithX {
        x: Value::LastDiscardedManaValue,
        body: Box::new(seq(vec![
            Effect::ClearLastMoved,
            seek_to(R::ManaValueAtMostXFromCost.negate(), n(1), ZoneDest::Exile),
            playable(MayPlayDuration::EndOfControllersNextTurn, false),
        ])),
    };
    CardDefinition {
        keywords: vec![Keyword::Prowess],
        triggered_abilities: vec![
            prowess(),
            on(
                EventKind::StepBegins(crate::game::types::TurnStep::PreCombatMain),
                EventScope::YourControl,
                Effect::MayDiscard {
                    description: "Discard a card to seek a dearer one?".into(),
                    count: n(1),
                    then: Box::new(coil),
                    else_: None,
                },
            ),
        ],
        ..creature("Ghitu Embercoiler", cost(&[generic(1), r()]), vec![C::Human, C::Wizard], 2, 2)
    }
}

/// Great Desert Hellion — {1}{B}{R} 5/5 menace, intensity 1. Your upkeep: discard a card and it intensifies, or it's
/// sacrificed. Leaves: trade your hand for cards equal to its intensity.
pub fn great_desert_hellion() -> CardDefinition {
    let feed = Effect::MayDiscard {
        description: "Discard a card to keep Great Desert Hellion?".into(),
        count: n(1),
        then: Box::new(intensify(Selector::This, n(1))),
        else_: Some(Box::new(Effect::SacrificeSource)),
    };
    let burrow = may(
        "Discard your hand and draw?",
        seq(vec![
            Effect::Discard { who: Selector::You, amount: Value::HandSizeOf(PlayerRef::You), random: false },
            Effect::Draw { who: Selector::You, amount: Value::SourceIntensity },
        ]),
    );
    CardDefinition {
        intensity: 1,
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![upkeep(feed), on_self(EventKind::PermanentLeavesBattlefield, burrow)],
        ..creature("Great Desert Hellion", cost(&[generic(1), b(), r()]), vec![C::Hellion], 5, 5)
    }
}

/// Great Fang Chroniclers — {1}{G} 2/2 double team. {3}{G}, once: a Muraganda Petroglyphs onto the battlefield.
pub fn great_fang_chroniclers() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_attack(Effect::DoubleTeam)],
        activated_abilities: vec![ActivatedAbility {
            activate_once: true,
            ..sorcery_only(act(cost(&[generic(3), g()]), conjure("Muraganda Petroglyphs", onto_yours())))
        }],
        ..creature("Great Fang Chroniclers", cost(&[generic(1), g()]), vec![C::Ape, C::Druid], 2, 2)
    }
}

// ── The Hags of the Hourglass Coven ────────────────────────

fn hag(name: &'static str) -> CardDefinition {
    creature(name, cost(&[generic(2), b()]), vec![C::Hag, C::Warlock], 2, 2)
}

/// "At the beginning of your upkeep, …"
fn hag_of(name: &'static str, spell: Effect) -> CardDefinition {
    CardDefinition { triggered_abilities: vec![upkeep(spell)], ..hag(name) }
}

fn coven_has(name: &'static str, text: &'static str, keyword: Keyword) -> CardDefinition {
    let warlocks = each(yours(R::Creature.and(kind(C::Warlock))));
    CardDefinition {
        static_abilities: vec![stat(text, StaticEffect::GrantKeyword { applies_to: warlocks, keyword })],
        ..hag(name)
    }
}

/// Hag of Ceaseless Torment — {2}{B} 2/2. Your upkeep: each opponent sacrifices a nonland permanent, discards a card or
/// loses 3 life.
pub fn hag_of_ceaseless_torment() -> CardDefinition {
    let discard = Effect::MayDiscard {
        description: "Discard a card rather than lose 3 life?".into(),
        count: n(1),
        then: Box::new(Effect::Noop),
        else_: Some(Box::new(lose(Selector::You, 3))),
    };
    let sacrifice = Effect::MaySacrifice {
        description: "Sacrifice a nonland permanent rather than lose 3 life?".into(),
        filter: R::Permanent.and(R::Nonland),
        count: n(1),
        then: Box::new(Effect::Noop),
        else_: Some(Box::new(discard)),
    };
    let torment = Effect::EachPlayerDoes { who: PlayerRef::EachOpponent, body: Box::new(sacrifice) };
    hag_of("Hag of Ceaseless Torment", torment)
}

/// Hag of Dark Duress — {2}{B} 2/2. Your upkeep: each opponent discards a card.
pub fn hag_of_dark_duress() -> CardDefinition {
    hag_of("Hag of Dark Duress", discards(opponents(), 1, false))
}

/// Hag of Death's Legion — {2}{B} 2/2. Your upkeep: a 1/1 Skeleton.
pub fn hag_of_deaths_legion() -> CardDefinition {
    hag_of("Hag of Death's Legion", mint(n(1), token("Skeleton", 1, 1, vec![Color::Black], vec![C::Skeleton])))
}

/// Hag of Inner Weakness — {2}{B} 2/2. Your upkeep: an opponent's creature gets -2/-1 until your next turn.
pub fn hag_of_inner_weakness() -> CardDefinition {
    let sap = Effect::PumpPT {
        what: tgt(theirs(R::Creature)),
        power: n(-2),
        toughness: n(-1),
        duration: Duration::UntilNextTurn,
    };
    hag_of("Hag of Inner Weakness", sap)
}

/// Hag of Mage's Doom — {2}{B} 2/2. Your Warlocks have ward—2 life.
pub fn hag_of_mages_doom() -> CardDefinition {
    coven_has(
        "Hag of Mage's Doom",
        "Warlocks you control have \"Ward—Pay 2 life.\"",
        Keyword::Ward(WardCost::Life(2)),
    )
}

/// Hag of Noxious Nightmares — {2}{B} 2/2. Your Warlocks have menace.
pub fn hag_of_noxious_nightmares() -> CardDefinition {
    coven_has("Hag of Noxious Nightmares", "Warlocks you control have menace.", Keyword::Menace)
}

/// Hag of Scoured Thoughts — {2}{B} 2/2. Your upkeep: each opponent mills five, then their graveyards are exiled.
pub fn hag_of_scoured_thoughts() -> CardDefinition {
    let graves = Selector::CardsInZone { who: PlayerRef::EachOpponent, zone: Zone::Graveyard, filter: R::Any };
    hag_of(
        "Hag of Scoured Thoughts",
        seq(vec![Effect::Mill { who: opponents(), amount: n(5) }, Effect::Exile { what: graves }]),
    )
}

/// Hag of Syphoned Breath — {2}{B} 2/2. Your upkeep: each opponent loses 2 life and you gain 2.
pub fn hag_of_syphoned_breath() -> CardDefinition {
    hag_of("Hag of Syphoned Breath", seq(vec![lose(opponents(), 2), gain(2)]))
}

/// Hag of Twisted Visions — {2}{B} 2/2. Your upkeep: scry 2.
pub fn hag_of_twisted_visions() -> CardDefinition {
    hag_of("Hag of Twisted Visions", Effect::Scry { who: PlayerRef::You, amount: n(2) })
}

/// The Hourglass Coven — {4}{B}{B} 3/3. Enters: draft two Hags onto the battlefield. Your other Warlocks get +1/+1.
pub fn the_hourglass_coven() -> CardDefinition {
    let sisters = each(yours(R::Creature.and(kind(C::Warlock)).and(R::OtherThanSource)));
    CardDefinition {
        triggered_abilities: vec![etb(conjures(
            Conjured::Draft(book(books::HOURGLASS_COVEN)),
            n(2),
            onto_yours(),
        ))],
        static_abilities: vec![stat(
            "Other Warlocks you control get +1/+1.",
            StaticEffect::PumpPT { applies_to: sisters, power: 1, toughness: 1 },
        )],
        ..legend(creature(
            "The Hourglass Coven",
            cost(&[generic(4), b(), b()]),
            vec![C::Hag, C::Warlock],
            3,
            3,
        ))
    }
}

/// Housemeld — {2}{U}{U} Sorcery. Exile a creature; it perpetually becomes only an enchantment, and is yours at the next end
/// step.
pub fn housemeld() -> CardDefinition {
    card(
        "Housemeld",
        cost(&[generic(2), u(), u()]),
        CardType::Sorcery,
        seq(vec![
            Effect::Exile { what: tgt(R::Creature) },
            perpetually(
                Selector::Target(0),
                Perpetual { only_card_types: vec![CardType::Enchantment], ..Default::default() },
            ),
            Effect::DelayUntilWithCapture {
                kind: DelayedTriggerKind::NextEndStep,
                capture: Selector::Target(0),
                body: Box::new(Effect::Move { what: Selector::Target(0), to: onto_yours() }),
            },
        ]),
    )
}

/// Hydroponics Architect — {U} 1/2 flier. Attacks: a random land card in your library is perpetually a basic Island too, and
/// draws a card as it enters.
pub fn hydroponics_architect() -> CardDefinition {
    let change = Perpetual {
        supertypes: vec![Supertype::Basic],
        land_types: vec![LandType::Island],
        triggered: vec![etb(draw_n(1))],
        ..Default::default()
    };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![on_attack(perpetually(random_of(in_library(R::Land)), change))],
        ..creature("Hydroponics Architect", cost(&[u()]), vec![C::Insect], 1, 2)
    }
}

/// Intruder's Inquisition — {B}{R} Sorcery. A creature of yours bites an opponent's; on excess damage its controller
/// discards their dearest card.
pub fn intruders_inquisition() -> CardDefinition {
    let loser = PlayerRef::ControllerOf(arc(Selector::Target(1)));
    card(
        "Intruder's Inquisition",
        cost(&[b(), r()]),
        CardType::Sorcery,
        seq(vec![
            Effect::DealDamageEqualToPower {
                source: Selector::TargetFiltered { slot: 0, filter: yours(R::Creature) },
                target: Selector::TargetFiltered { slot: 1, filter: theirs(R::Creature) },
            },
            when(Predicate::ExcessDamageDealtThisResolution, discards_dearest(loser, R::Any)),
        ]),
    )
}

/// Jon Irenicus, the Exile — {2}{U}{B} 3/5. Your end step: a card if your library is bigger than an opponent's, else each
/// opponent mills five.
pub fn jon_irenicus_the_exile() -> CardDefinition {
    let theirs = Value::Sum(vec![Value::LibrarySizeOf(PlayerRef::Target(0)), n(1)]);
    let study = Effect::If {
        cond: Predicate::ValueAtLeast(Value::LibrarySizeOf(PlayerRef::You), theirs),
        then: Box::new(draw_n(1)),
        else_: Box::new(Effect::Mill { who: opponents(), amount: n(5) }),
    };
    CardDefinition {
        triggered_abilities: vec![end_step(target_player(R::OpponentPlayer, study))],
        ..legend(creature(
            "Jon Irenicus, the Exile",
            cost(&[generic(2), u(), b()]),
            vec![C::Elf, C::Wizard],
            3,
            5,
        ))
    }
}

/// Kami of Transmutation — {1}{W} 2/2. Enters or leaves: the permanent cards in your hand are perpetually artifacts, or
/// enchantments, too.
pub fn kami_of_transmutation() -> CardDefinition {
    let into = |t| {
        perpetually(in_hand(R::PermanentCard), Perpetual { card_types: vec![t], ..Default::default() })
    };
    let shift = || Effect::ChooseMode(vec![into(CardType::Artifact), into(CardType::Enchantment)]);
    CardDefinition {
        triggered_abilities: vec![etb(shift()), on_self(EventKind::PermanentLeavesBattlefield, shift())],
        ..creature("Kami of Transmutation", cost(&[generic(1), w()]), vec![C::Spirit], 2, 2)
    }
}

/// Kavaron Consumed — {3}{R}{R} Sorcery. An artifact or creature card from your hand onto the battlefield, perpetually a
/// hasty 4/4 artifact creature, sacrificed at the next end step.
pub fn kavaron_consumed() -> CardDefinition {
    let change = Perpetual {
        only_card_types: vec![CardType::Artifact, CardType::Creature],
        base_pt: Some((n(4), n(4))),
        keywords: vec![Keyword::Haste],
        ..Default::default()
    };
    card(
        "Kavaron Consumed",
        cost(&[generic(3), r(), r()]),
        CardType::Sorcery,
        may_choose(
            in_hand(R::Artifact.or(R::Creature)),
            seq(vec![
                Effect::Move { what: chosen_one(), to: onto_yours() },
                perpetually(Selector::LastMoved, change),
                Effect::DelayUntilWithCapture {
                    kind: DelayedTriggerKind::NextEndStep,
                    capture: Selector::LastMoved,
                    body: Box::new(Effect::SacrificePermanent { what: Selector::Target(0) }),
                },
            ]),
        ),
    )
}

/// Legion Reconsecrator — {2}{B} 3/2. Attacks: exile a creature card from a graveyard for a duplicate in yours, perpetually
/// a black 3/1 Skeleton too. Dies: another creature card of yours with power or toughness 1 returns.
pub fn legion_reconsecrator() -> CardDefinition {
    let bones = Perpetual {
        added_colors: vec![Color::Black],
        creature_types: vec![C::Skeleton],
        base_pt: Some((n(3), n(1))),
        ..Default::default()
    };
    let one = |low: R, high: R| low.and(high.negate());
    let frail = one(R::PowerAtMost(1), R::PowerAtMost(0)).or(one(R::ToughnessAtMost(1), R::ToughnessAtMost(0)));
    let raise = Effect::Move {
        what: tgt(R::Creature.and(R::InYourGraveyard).and(R::OtherThanSource).and(frail)),
        to: onto_yours(),
    };
    CardDefinition {
        triggered_abilities: vec![
            on_attack(up_to(
                1,
                R::Creature.and(R::InGraveyard),
                seq(vec![
                    Effect::Exile { what: Selector::Target(0) },
                    Effect::ClearLastMoved,
                    duplicate(Selector::Target(0), ZoneDest::Graveyard),
                    perpetually(Selector::LastMoved, bones),
                ]),
            )),
            on_dies(raise),
        ],
        ..creature("Legion Reconsecrator", cost(&[generic(2), b()]), vec![C::Vampire, C::Soldier], 3, 2)
    }
}

/// Mangled Soulrager — {1}{U}{R} 1/4 flier, cycling {1}{U}. Enters: switch every creature's power and toughness, and a
/// twelve-time boon does so to each creature of yours that enters.
pub fn mangled_soulrager() -> CardDefinition {
    let switch = |what| Effect::SwitchPT { what, duration: Duration::Permanent };
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Cycling(cost(&[generic(1), u()]))],
        triggered_abilities: vec![etb(seq(vec![
            switch(each(R::Creature)),
            boons(12, enters_yours(R::Creature, switch(Selector::TriggerSource))),
        ]))],
        ..creature("Mangled Soulrager", cost(&[generic(1), u(), r()]), vec![C::Spirit], 1, 4)
    }
}

/// Mephidross Slime — {1}{B}{G} 3/3 trample. Dies: another into your graveyard, both perpetually doubled, then shuffled into
/// your library.
pub fn mephidross_slime() -> CardDefinition {
    let double = |what: fn() -> Selector| {
        perpetual_pump_by(what(), Value::PowerOf(arc(what())), Value::ToughnessOf(arc(what())))
    };
    let split = seq(vec![
        Effect::ClearLastMoved,
        conjure("Mephidross Slime", ZoneDest::Graveyard),
        double(|| Selector::This),
        double(|| Selector::LastMoved),
        Effect::Move {
            what: Selector::Both(arc(Selector::This), arc(Selector::LastMoved)),
            to: ZoneDest::Library {
                who: PlayerRef::OwnerOf(arc(Selector::This)),
                pos: LibraryPosition::Shuffled,
            },
        },
    ]);
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![on_dies(split)],
        ..creature("Mephidross Slime", cost(&[generic(1), b(), g()]), vec![C::Phyrexian, C::Ooze], 3, 3)
    }
}

/// 4 damage to a creature or planeswalker; on excess damage, a boon noting it.
fn overkill(name: &'static str, trigger: TriggeredAbility) -> CardDefinition {
    let excess = Effect::GetBoonNoting {
        noted: Value::ExcessDamageDealtThisResolution,
        trigger: Box::new(trigger),
    };
    card(
        name,
        cost(&[generic(1), r()]),
        CardType::Sorcery,
        seq(vec![
            dmg(tgt(R::Creature.or(R::Planeswalker)), n(4)),
            when(Predicate::ExcessDamageDealtThisResolution, excess),
        ]),
    )
}

/// Mephit's Enthusiasm — {1}{R} Sorcery. 4 damage; the excess is perpetual power for your next creature spell.
pub fn mephits_enthusiasm() -> CardDefinition {
    let spur = perpetual_pump_by(Selector::TriggerSource, Value::XFromCost, n(0));
    overkill("Mephit's Enthusiasm", you_cast(R::Creature, spur))
}

/// Molten Impact — {1}{R} Sorcery. 4 damage; the excess strikes an opponent's creature or planeswalker with your next
/// instant or sorcery.
pub fn molten_impact() -> CardDefinition {
    let splash = dmg(tgt(theirs(R::Creature.or(R::Planeswalker))), Value::XFromCost);
    overkill("Molten Impact", you_cast(instant_or_sorcery(), splash))
}

/// Merfolk Tunnel-Guide — {G}{U} 2/2. Enters: a three-time boon, Merfolk of yours entering make one explore.
pub fn merfolk_tunnel_guide() -> CardDefinition {
    let dig = Effect::Explore { who: tgt(yours(R::Creature.and(kind(C::Merfolk)))) };
    CardDefinition {
        triggered_abilities: vec![etb(boons(3, once_per_batch(enters_yours(kind(C::Merfolk), dig))))],
        ..creature("Merfolk Tunnel-Guide", cost(&[g(), u()]), vec![C::Merfolk, C::Wizard], 2, 2)
    }
}

/// Minthara of the Absolute — {2}{W}{B} 2/4. Your permanents leave, once each turn: your Mintharas intensify. Your creatures
/// get +X/+0, X her intensity.
pub fn minthara_of_the_absolute() -> CardDefinition {
    let mine = Selector::CardsYouOwn(named("Minthara of the Absolute"));
    CardDefinition {
        triggered_abilities: vec![once_each_turn(on(
            EventKind::PermanentLeavesBattlefield,
            EventScope::YourControl,
            intensify(mine, n(1)),
        ))],
        static_abilities: vec![stat(
            "Creatures you control get +X/+0, where X is Minthara's intensity.",
            StaticEffect::PumpPTByValue {
                applies_to: each(yours(R::Creature)),
                power: Value::SourceIntensity,
                toughness: n(0),
            },
        )],
        ..legend(creature(
            "Minthara of the Absolute",
            cost(&[generic(2), w(), b()]),
            vec![C::Elf, C::Cleric],
            2,
            4,
        ))
    }
}

/// Mothrider Cavalry — {2}{W}{W} 2/2 flier, {2} less unless you hold a creature card of another name. Your other creatures
/// get +1/+1.
pub fn mothrider_cavalry() -> CardDefinition {
    let strangers = in_hand(R::Creature.and(named("Mothrider Cavalry").negate()));
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![
            stat(
                "This spell costs {2} less to cast if the only other creature cards in your hand are named Mothrider \
                 Cavalry.",
                StaticEffect::SelfCostReducedIfPredicate {
                    amount: 2,
                    condition: not(Predicate::SelectorExists(strangers)),
                },
            ),
            stat(
                "Other creatures you control get +1/+1.",
                StaticEffect::PumpPT {
                    applies_to: each(yours(R::Creature.and(R::OtherThanSource))),
                    power: 1,
                    toughness: 1,
                },
            ),
        ],
        ..creature("Mothrider Cavalry", cost(&[generic(2), w(), w()]), vec![C::Human, C::Samurai], 2, 2)
    }
}

/// Electrostatic Blast — {1}{R} Instant. 2 damage to any target, and a boon: your next instant or sorcery exiles your top
/// three, one playable this turn.
pub fn electrostatic_blast() -> CardDefinition {
    let spark = seq(vec![
        Effect::ExileTopAndGrantMayPlay {
            who: PlayerRef::You,
            count: n(3),
            duration: MayPlayDuration::EndOfThisTurn,
            pay_any_color: false,
            max_mana_value: None,
            pay_own_cost: true,
            uncast_penalty: None,
        },
        Effect::PlaysAmongGranted { what: Selector::LastMoved, plays: 1 },
    ]);
    card(
        "Electrostatic Blast",
        cost(&[generic(1), r()]),
        CardType::Instant,
        seq(vec![
            dmg(crate::effect::shortcut::target_any(), n(2)),
            boon(you_cast(instant_or_sorcery(), spark)),
        ]),
    )
}

/// Brood Astronomer — {1}{G} 2/2. Enters: sacrifice a land to draft a Planet onto the battlefield, tapped. {T}: one mana of
/// any color, or three with a fully charged Planet.
pub fn brood_astronomer() -> CardDefinition {
    let charged = R::HasLandType(LandType::Planet).and(R::WithCounterAtLeast(CounterType::Charge, 12));
    let amount =
        Value::IfPred { pred: Box::new(control(charged)), then: arc(n(3)), else_: arc(n(1)) };
    let survey = Effect::MaySacrifice {
        description: "Sacrifice a land to draft a Planet?".into(),
        filter: R::Land,
        count: n(1),
        then: Box::new(draft(books::PLANETS, onto_battlefield(true))),
        else_: None,
    };
    CardDefinition {
        triggered_abilities: vec![etb(survey)],
        activated_abilities: vec![tap_act(
            cost(&[]),
            Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::AnyOneColor(amount) },
        )],
        ..creature("Brood Astronomer", cost(&[generic(1), g()]), vec![C::Insect, C::Scientist], 2, 2)
    }
}

/// Dragonweave Tapestry — {4} Artifact. Enters: its spellbook into your library twice. A Dragon or Omen spell draws a card.
/// {T}: any color.
pub fn dragonweave_tapestry() -> CardDefinition {
    let pages = conjures(
        Conjured::Named(book(books::DRAGONWEAVE_TAPESTRY)),
        n(2),
        into_library(LibraryPosition::Shuffled),
    );
    let woven = Predicate::Any(vec![Predicate::CastSpellMatches(kind(C::Dragon)), Predicate::CastSpellIsOmen]);
    CardDefinition {
        triggered_abilities: vec![
            etb(pages),
            filtered(on(EventKind::SpellCast, EventScope::YourControl, draw_n(1)), woven),
        ],
        activated_abilities: vec![any_color()],
        ..card("Dragonweave Tapestry", cost(&[generic(4)]), CardType::Artifact, Effect::Noop)
    }
}

/// "becomes prepared"
pub(super) fn prepares() -> Effect {
    put(Selector::This, CounterType::Prepared, 1)
}

/// Niambi, Beloved Protector — {W}{U} 2/2 flash. Enters, if cast: a nonlegendary creature card that died this turn returns,
/// perpetually drawing a card when targeted, once each turn.
pub fn niambi_beloved_protector() -> CardDefinition {
    let fallen = R::Creature
        .and(R::HasSupertype(Supertype::Legendary).negate())
        .and(R::InYourGraveyard)
        .and(R::PutIntoGraveyardFromBattlefieldThisTurn);
    let watched = once_each_turn(on_self(EventKind::BecameTarget, draw_n(1)));
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![super::alchemy_e::etb_cast(seq(vec![
            Effect::Move { what: tgt(fallen), to: onto_yours() },
            perpetual_trigger(Selector::Target(0), watched),
        ]))],
        ..legend(creature("Niambi, Beloved Protector", cost(&[w(), u()]), vec![C::Human, C::Cleric], 2, 2))
    }
}

/// How many Goats you control, for affinity.
fn goats() -> Value {
    how_many(yours(kind(C::Goat)))
}

/// The Grand Goatnapper — {2}{B}{R} 3/4. Your spells have affinity for Goats. {T}: another creature is perpetually a Goat
/// too, and a Goatnap to your hand.
pub fn the_grand_goatnapper() -> CardDefinition {
    let rustle = seq(vec![
        perpetually(
            tgt(R::Creature.and(R::OtherThanSource).and(kind(C::Goat).negate())),
            Perpetual { creature_types: vec![C::Goat], ..Default::default() },
        ),
        conjure("Goatnap", to_your_hand()),
    ]);
    CardDefinition {
        static_abilities: vec![stat(
            "Spells you cast have affinity for Goats.",
            StaticEffect::CostReductionByValue { filter: R::Any, amount: goats() },
        )],
        activated_abilities: vec![sorcery_only(tap_act(cost(&[]), rustle))],
        ..legend(creature(
            "The Grand Goatnapper",
            cost(&[generic(2), b(), r()]),
            vec![C::Goblin, C::Rogue],
            3,
            4,
        ))
    }
}

/// Pull of the Mist Moon — {1}{W}{W} Enchantment, kicker {1}{U}. Enters: exile an opponent's nonland permanent until it
/// leaves; kicked, a nonland permanent card in your hand perpetually does the same.
pub fn pull_of_the_mist_moon() -> CardDefinition {
    let pull = || {
        etb(Effect::ExileUntilSourceLeaves {
            what: tgt(theirs(R::Permanent.and(R::Nonland))),
            return_to: crate::card::ExileReturnZone::Battlefield,
        })
    };
    let teach = choose_in_hand(R::Nonland.and(R::PermanentCard), |it| perpetual_trigger(it, pull()));
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(1), u()]))],
        triggered_abilities: vec![pull(), etb_if(Predicate::SpellWasKicked, teach)],
        ..card("Pull of the Mist Moon", cost(&[generic(1), w(), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Sanguine Soothsayer — {1}{B} 2/2 flier, lifelink. Attacks: a Sanguine Bond into your top fifteen, perpetually free and
/// drawing a card as it enters.
pub fn sanguine_soothsayer() -> CardDefinition {
    let change =
        Perpetual { castable_for: Some(cost(&[generic(0)])), triggered: vec![etb(draw_n(1))], ..Default::default() };
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Lifelink],
        triggered_abilities: vec![on_attack(seq(vec![
            conjure("Sanguine Bond", into_library(LibraryPosition::WithinTop(15))),
            perpetually(Selector::LastMoved, change),
        ]))],
        ..creature("Sanguine Soothsayer", cost(&[generic(1), b()]), vec![C::Bat, C::Cleric], 2, 2)
    }
}

/// Sworn to the Legion — {4}{W}{W} Enchantment. Enters: your nontoken creatures perpetually gain double team; so does each
/// creature spell you cast.
pub fn sworn_to_the_legion() -> CardDefinition {
    let team = |what| perpetual_trigger(what, on_attack(Effect::DoubleTeam));
    CardDefinition {
        triggered_abilities: vec![
            etb(team(each(yours(R::Creature.and(R::NotToken))))),
            you_cast(R::Creature, team(Selector::TriggerSource)),
        ],
        ..card("Sworn to the Legion", cost(&[generic(4), w(), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Riveteers Provocateur — {B}{R} 3/1 menace, blitz {B}{R}. Enters: a creature card in your hand perpetually gains blitz for
/// its own mana cost.
pub fn riveteers_provocateur() -> CardDefinition {
    let rile = |it| perpetually(it, Perpetual { blitz_for_own_cost: true, ..Default::default() });
    CardDefinition {
        keywords: vec![Keyword::Menace],
        alternative_cost: Some(crate::effect::shortcut::blitz(cost(&[b(), r()]))),
        triggered_abilities: vec![etb(choose_in_hand(R::Creature, rile))],
        ..creature("Riveteers Provocateur", cost(&[b(), r()]), vec![C::Lizard, C::Warrior], 3, 1)
    }
}

/// Aquatic Subtlety — {U}{U}{U} Sorcery. Draw two, then two cards from your hand go to the bottom; blue creature cards in
/// your hand perpetually gain "Evoke—Exile a blue card from your hand."
pub fn aquatic_subtlety() -> CardDefinition {
    let evoke = Perpetual { evoke_exiling: Some(Color::Blue), ..Default::default() };
    card(
        "Aquatic Subtlety",
        cost(&[u(), u(), u()]),
        CardType::Sorcery,
        seq(vec![
            draw_n(2),
            Effect::PutCardsFromHandOnBottom { who: Selector::You, count: n(2) },
            perpetually(in_hand(R::Creature.and(R::HasColor(Color::Blue))), evoke),
        ]),
    )
}
