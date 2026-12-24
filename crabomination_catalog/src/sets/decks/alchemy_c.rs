//! Magic: The Gathering Arena's own cards: "perpetually" — a change that stays
//! with the card in every zone. Tests in `tests/recent_b/alchemy_c.rs`.

use super::alchemy_kit::*;
use super::cmdr_kit::{
    act, arc, aura, card, control, creature, destroy, dmg, each, end_step, equipment, etb_if, filtered, gain, gain_by,
    grant_eot, how_many, kind, lose, may, may_pay, mint, n, named, not, on, on_self, pump, sac_act, seq,
    stat, subject, tap_act, target_player, tgt, theirs, token, up_to, upkeep, when, you_cast, yours,
};
use crate::card::{
    ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EquipBonus, EventKind, EventScope,
    Keyword, Predicate, SelectionRequirement as R, StaticAbility, Subtypes, Supertype, TriggeredAbility, WardCost,
    Zone,
};
use crate::effect::shortcut::{
    battle_cry, choose_one_then, chosen_one, etb, evolve, landfall, on_attack, on_dies, target_any, warp,
};
use crate::effect::{
    ActivatedAbility, DelayedTriggerKind, Duration, Effect, LibraryPosition, ManaPayload, Perpetual, PlayerRef,
    Selector, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, hybrid, r, u, w, x};
use crate::sets::{enters_tapped, tap_add_any_color};

fn legend(d: CardDefinition) -> CardDefinition {
    CardDefinition { supertypes: vec![Supertype::Legendary], ..d }
}


fn once_per_batch(mut t: TriggeredAbility) -> TriggeredAbility {
    t.event.once_per_batch = true;
    t
}

fn enters_yours(filter: R, effect: Effect) -> TriggeredAbility {
    filtered(on(EventKind::EntersBattlefield, EventScope::YourControl, effect), subject(filter))
}

/// "Survival — At the beginning of your second main phase, if this creature is tapped, …"
fn survival(effect: Effect) -> TriggeredAbility {
    on(
        EventKind::StepBegins(TurnStep::PostCombatMain),
        EventScope::YourControl,
        when(Predicate::EntityMatches { what: Selector::This, filter: R::Tapped }, effect),
    )
}

fn begin_combat(effect: Effect) -> TriggeredAbility {
    on(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::YourControl, effect)
}

fn both(a: Selector, c: Selector) -> Selector {
    Selector::Both(arc(a), arc(c))
}

fn costs_more(what: Selector, more: i32) -> Effect {
    perpetual_discount(what, -more)
}

/// "perpetually gains 'When you cast this spell, …'"
fn when_cast(what: Selector, effect: Effect) -> Effect {
    perpetual_trigger(what, crate::effect::shortcut::on_cast(effect))
}

fn enters_tapped_too() -> Perpetual {
    Perpetual { statics: vec![enters_tapped()], ..Default::default() }
}

/// The evergreen keywords these cards copy, in printed order.
fn evergreens() -> [Keyword; 11] {
    [
        Keyword::Flying,
        Keyword::FirstStrike,
        Keyword::DoubleStrike,
        Keyword::Deathtouch,
        Keyword::Haste,
        Keyword::Hexproof,
        Keyword::Indestructible,
        Keyword::Lifelink,
        Keyword::Menace,
        Keyword::Reach,
        Keyword::Trample,
    ]
}

// ── A creature card in your hand ────────────────────────────────────────────

/// A creature whose entry marks a card in your hand for good.
fn marks(d: CardDefinition, filter: R, change: Perpetual) -> CardDefinition {
    let mut d = d;
    d.triggered_abilities.push(etb(choose_in_hand(filter, |it| perpetually(it, change))));
    d
}

fn gives(keyword: Keyword) -> Perpetual {
    Perpetual { keywords: vec![keyword], ..Default::default() }
}

fn grows(p: i32, t: i32) -> Perpetual {
    Perpetual { pump: Some((n(p), n(t))), ..Default::default() }
}

/// Veteran Charger — {2}{G} 2/2. Enters: a creature card in your hand perpetually gets +2/+2.
pub fn veteran_charger() -> CardDefinition {
    marks(
        creature("Veteran Charger", cost(&[generic(2), g()]), vec![C::Centaur, C::Soldier], 2, 2),
        R::Creature,
        grows(2, 2),
    )
}

/// Leonin Sanctifier — {1}{W} 2/1 lifelink. Enters: a creature card in your hand perpetually gains lifelink.
pub fn leonin_sanctifier() -> CardDefinition {
    marks(
        CardDefinition {
            keywords: vec![Keyword::Lifelink],
            ..creature("Leonin Sanctifier", cost(&[generic(1), w()]), vec![C::Cat, C::Cleric], 2, 1)
        },
        R::Creature,
        gives(Keyword::Lifelink),
    )
}

/// Plaguecrafter's Familiar — {1}{B} 1/1 deathtouch. Enters: a creature card in your hand perpetually gains deathtouch.
pub fn plaguecrafters_familiar() -> CardDefinition {
    marks(
        CardDefinition {
            keywords: vec![Keyword::Deathtouch],
            ..creature("Plaguecrafter's Familiar", cost(&[generic(1), b()]), vec![C::Rat], 1, 1)
        },
        R::Creature,
        gives(Keyword::Deathtouch),
    )
}

/// Reckless Ringleader — {R} 1/1 haste. Enters: a creature card in your hand perpetually gains haste.
pub fn reckless_ringleader() -> CardDefinition {
    marks(
        CardDefinition {
            keywords: vec![Keyword::Haste],
            ..creature("Reckless Ringleader", cost(&[r()]), vec![C::Goblin, C::Rogue], 1, 1)
        },
        R::Creature,
        gives(Keyword::Haste),
    )
}

/// Mentor of Evos Isle — {2}{U} 2/1 flier. Enters: a creature card in your hand perpetually gains flying.
pub fn mentor_of_evos_isle() -> CardDefinition {
    marks(
        CardDefinition {
            keywords: vec![Keyword::Flying],
            ..creature("Mentor of Evos Isle", cost(&[generic(2), u()]), vec![C::Bird, C::Wizard], 2, 1)
        },
        R::Creature,
        gives(Keyword::Flying),
    )
}

/// Geistchanneler — {1}{U} 1/3. Enters: an instant or sorcery card in your hand of mana value 3 or greater perpetually
/// costs {2} less.
pub fn geistchanneler() -> CardDefinition {
    marks(
        creature("Geistchanneler", cost(&[generic(1), u()]), vec![C::Human, C::Wizard], 1, 3),
        instant_or_sorcery().and(R::ManaValueAtLeast(3)),
        Perpetual { cost_less: Some(n(2)), ..Default::default() },
    )
}

/// Spelldrain Assassin — {U}{B}{R} 3/3. Enters: an instant or sorcery card in your hand perpetually gains casualty 2.
pub fn spelldrain_assassin() -> CardDefinition {
    marks(
        creature("Spelldrain Assassin", cost(&[u(), b(), r()]), vec![C::Vampire, C::Assassin], 3, 3),
        instant_or_sorcery(),
        gives(Keyword::Casualty(2)),
    )
}

/// Cottontail Caretaker — {1}{W} 2/2. Enters: a white creature card in your hand perpetually gains offspring {1}.
pub fn cottontail_caretaker() -> CardDefinition {
    marks(
        creature("Cottontail Caretaker", cost(&[generic(1), w()]), vec![C::Rabbit, C::Citizen], 2, 2),
        R::Creature.and(R::HasColor(Color::White)),
        gives(Keyword::Offspring(cost(&[generic(1)]))),
    )
}

/// Kobold Warcaller — {R} 1/1. {T}: a creature card in your hand perpetually gains haste.
pub fn kobold_warcaller() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            ManaCost::default(),
            choose_in_hand(R::Creature, |it| perpetually(it, gives(Keyword::Haste))),
        )],
        ..creature("Kobold Warcaller", cost(&[r()]), vec![C::Kobold], 1, 1)
    }
}

/// Bloodsprout Talisman — {B}{G} Artifact, enters tapped. {T}, pay 1 life: a nonland card in your hand perpetually costs
/// {1} less.
pub fn bloodsprout_talisman() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![enters_tapped()],
        activated_abilities: vec![ActivatedAbility {
            life_cost: 1,
            ..tap_act(ManaCost::default(), choose_in_hand(R::Nonland, |it| perpetual_discount(it, 1)))
        }],
        ..card("Bloodsprout Talisman", cost(&[b(), g()]), CardType::Artifact, Effect::Noop)
    }
}

/// Angel of Unity — {1}{W} 1/3 flying, lifelink. Enters, or you cast a party spell: a party creature card in your hand
/// perpetually gets +1/+1.
pub fn angel_of_unity() -> CardDefinition {
    let party = || kind(C::Cleric).or(kind(C::Rogue)).or(kind(C::Warrior)).or(kind(C::Wizard));
    let bless = || choose_in_hand(R::Creature.and(party()), |it| perpetual_pump(it, 1, 1));
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Lifelink],
        triggered_abilities: vec![etb(bless()), you_cast(party(), bless())],
        ..creature("Angel of Unity", cost(&[generic(1), w()]), vec![C::Angel, C::Cleric], 1, 3)
    }
}

/// Ethereal Escort — {2}{W} 3/3 lifelink. Enters or attacks: a card in your hand perpetually gains lifelink.
pub fn ethereal_escort() -> CardDefinition {
    let share = || choose_in_hand(R::Any, |it| perpetually(it, gives(Keyword::Lifelink)));
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        triggered_abilities: vec![etb(share()), on_attack(share())],
        ..creature("Ethereal Escort", cost(&[generic(2), w()]), vec![C::Spirit], 3, 3)
    }
}

/// Sap Vitality — {B}{B} Instant. 3 to a creature or planeswalker; a creature card in your hand perpetually gets +3/+0.
pub fn sap_vitality() -> CardDefinition {
    card(
        "Sap Vitality",
        cost(&[b(), b()]),
        CardType::Instant,
        seq(vec![
            dmg(tgt(R::Creature.or(R::Planeswalker)), n(3)),
            choose_in_hand(R::Creature, |it| perpetual_pump(it, 3, 0)),
        ]),
    )
}

/// Argivian Welcome — {W}{U} Instant. Destroy up to one creature with power 4 or greater; a nonland card in your hand
/// perpetually gains flash.
pub fn argivian_welcome() -> CardDefinition {
    card(
        "Argivian Welcome",
        cost(&[w(), u()]),
        CardType::Instant,
        seq(vec![
            up_to(1, R::Creature.and(R::PowerAtLeast(4)), destroy(Selector::Target(0))),
            choose_in_hand(R::Nonland, |it| perpetually(it, gives(Keyword::Flash))),
        ]),
    )
}

/// Ravenous Pursuit — {1}{G} Sorcery. Your creature bites one you don't control; a creature card in your hand perpetually
/// gets +X/+X for the excess damage.
pub fn ravenous_pursuit() -> CardDefinition {
    let excess = || Value::ExcessDamageDealtThisResolution;
    card(
        "Ravenous Pursuit",
        cost(&[generic(1), g()]),
        CardType::Sorcery,
        seq(vec![
            Effect::DealDamageEqualToPower {
                source: Selector::TargetFiltered { slot: 0, filter: yours(R::Creature) },
                target: Selector::TargetFiltered { slot: 1, filter: R::Creature.and(R::ControlledByYou.negate()) },
            },
            choose_in_hand(R::Creature, |it| perpetual_pump_by(it, excess(), excess())),
        ]),
    )
}

/// Prairie Survivalist — {1}{W} 0/1 flier. Your combat: a creature of yours, then a creature card in your hand, each
/// perpetually get +1/+0.
pub fn prairie_survivalist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![begin_combat(seq(vec![
            perpetual_pump(tgt(yours(R::Creature)), 1, 0),
            choose_in_hand(R::Creature, |it| perpetual_pump(it, 1, 0)),
        ]))],
        ..creature("Prairie Survivalist", cost(&[generic(1), w()]), vec![C::Human, C::Scout], 0, 1)
    }
}

/// Longtusk Stalker — {G} 1/1. Enters or attacks: {E}. Pay {E}{E}: it perpetually gets +1/+0, and so may a creature card
/// in your hand.
pub fn longtusk_stalker() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(Effect::AddEnergy(n(1))), on_attack(Effect::AddEnergy(n(1)))],
        activated_abilities: vec![ActivatedAbility {
            energy_cost: 2,
            ..act(
                ManaCost::default(),
                seq(vec![
                    perpetual_pump(Selector::This, 1, 0),
                    choose_in_hand(R::Creature, |it| perpetual_pump(it, 1, 0)),
                ]),
            )
        }],
        ..creature("Longtusk Stalker", cost(&[g()]), vec![C::Cat], 1, 1)
    }
}

/// Dina, Flesh Sower — {G}{W} 1/1 lifelink. You gain life: she perpetually gets +1/+1. Dies: a creature card in your
/// hand perpetually gains trample and +X/+X, X her power.
pub fn dina_flesh_sower() -> CardDefinition {
    let power = || Value::PowerOf(arc(Selector::This));
    CardDefinition {
        keywords: vec![Keyword::Lifelink],
        triggered_abilities: vec![
            on(EventKind::LifeGained, EventScope::YourControl, perpetual_pump(Selector::This, 1, 1)),
            on_dies(choose_in_hand(R::Creature, |it| {
                perpetually(
                    it,
                    Perpetual {
                        pump: Some((power(), power())),
                        keywords: vec![Keyword::Trample],
                        ..Default::default()
                    },
                )
            })),
        ],
        ..legend(creature("Dina, Flesh Sower", cost(&[g(), w()]), vec![C::Dryad, C::Cleric], 1, 1))
    }
}

/// Scour the Scene — {W}{U} Enchantment. Enters: a 2/2 Detective. You sacrifice an artifact: a creature of yours, or a
/// creature card in your hand, perpetually gets +1/+0.
pub fn scour_the_scene() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(mint(n(1), crate::game::effects::detective_token())),
            filtered(
                on(
                    EventKind::PermanentSacrificed,
                    EventScope::YourControl,
                    choose_one_then(
                        both(each(yours(R::Creature)), in_hand(R::Creature)),
                        PlayerRef::You,
                        perpetual_pump(chosen_one(), 1, 0),
                    ),
                ),
                subject(R::Artifact),
            ),
        ],
        ..card("Scour the Scene", cost(&[w(), u()]), CardType::Enchantment, Effect::Noop)
    }
}

// ── Every such card you have ────────────────────────────────────────────────

/// Begin Anew — {G}{G}{W}{W} Sorcery. Destroy all creatures; creature cards in your hand perpetually get +1/+1.
pub fn begin_anew() -> CardDefinition {
    card(
        "Begin Anew",
        cost(&[g(), g(), w(), w()]),
        CardType::Sorcery,
        seq(vec![destroy(each(R::Creature)), perpetual_pump(in_hand(R::Creature), 1, 1)]),
    )
}

/// Thoughtweft's Call — {W} Sorcery. Seek a Kithkin card, exiled at the next end step if still in hand; or creature cards
/// in your hand perpetually get +1/+1.
pub fn thoughtwefts_call() -> CardDefinition {
    card(
        "Thoughtweft's Call",
        cost(&[w()]),
        CardType::Sorcery,
        Effect::ChooseMode(vec![
            seq(vec![
                seek(kind(C::Kithkin)),
                Effect::DiscardTheseLater {
                    what: Selector::LastMoved,
                    kind: DelayedTriggerKind::NextEndStep,
                    exile: true,
                },
            ]),
            perpetual_pump(in_hand(R::Creature), 1, 1),
        ]),
    )
}

/// Rope Line Attendant — {G}{W} 2/2. Enters: creature cards in your hand perpetually gain "When this creature enters,
/// create a 1/1 green and white Citizen."
pub fn rope_line_attendant() -> CardDefinition {
    let citizen = token("Citizen", 1, 1, vec![Color::Green, Color::White], vec![C::Citizen]);
    CardDefinition {
        triggered_abilities: vec![etb(perpetual_trigger(in_hand(R::Creature), etb(mint(n(1), citizen))))],
        ..creature("Rope Line Attendant", cost(&[g(), w()]), vec![C::Cat, C::Citizen], 2, 2)
    }
}

/// Fountainport Charmer — {1}{G} 2/3, offspring {2}. Enters: creature cards in your hand perpetually cost {1} less.
pub fn fountainport_charmer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Offspring(cost(&[generic(2)]))],
        triggered_abilities: vec![etb(perpetual_discount(in_hand(R::Creature), 1))],
        ..creature("Fountainport Charmer", cost(&[generic(1), g()]), vec![C::Frog, C::Bard], 2, 3)
    }
}

/// Fearsome Whelp — {1}{R} 1/1 flying, haste. Your end step: Dragon cards in your hand perpetually cost {1} less.
pub fn fearsome_whelp() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Haste],
        triggered_abilities: vec![end_step(perpetual_discount(in_hand(kind(C::Dragon)), 1))],
        ..creature("Fearsome Whelp", cost(&[generic(1), r()]), vec![C::Dragon], 1, 1)
    }
}

/// Blooming Cactusfolk — {3}{G}{G} 5/5 trampler. Your end step: nonland cards in your hand perpetually cost {1} less.
pub fn blooming_cactusfolk() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Trample],
        triggered_abilities: vec![end_step(perpetual_discount(in_hand(R::Nonland), 1))],
        ..creature("Blooming Cactusfolk", cost(&[generic(3), g(), g()]), vec![C::Plant, C::Druid], 5, 5)
    }
}

/// Topsoil Turner — {2}{G} 2/4 reach. Enters: Forest and Treefolk cards in your hand perpetually gain "{T}: Add {G}{G}."
pub fn topsoil_turner() -> CardDefinition {
    let double = tap_act(
        ManaCost::default(),
        super::cmdr_kit::mana_of(vec![Color::Green, Color::Green]),
    );
    CardDefinition {
        keywords: vec![Keyword::Reach],
        triggered_abilities: vec![etb(perpetually(
            in_hand(R::HasLandType(crate::card::LandType::Forest).or(kind(C::Treefolk))),
            Perpetual { activated: vec![double], ..Default::default() },
        ))],
        ..creature("Topsoil Turner", cost(&[generic(2), g()]), vec![C::Treefolk, C::Druid], 2, 4)
    }
}

/// Arming Gala — {3}{G}{W} Enchantment. Your end step: creatures you control and creature cards in your hand, library and
/// graveyard perpetually get +1/+1.
pub fn arming_gala() -> CardDefinition {
    let all = both(
        both(each(yours(R::Creature)), in_hand(R::Creature)),
        both(in_library(R::Creature), in_graveyard(R::Creature)),
    );
    CardDefinition {
        triggered_abilities: vec![end_step(perpetual_pump(all, 1, 1))],
        ..card("Arming Gala", cost(&[generic(3), g(), w()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Bramblearmor Brawler — {2}{G}{G} 5/5 trampler, can't be countered. An opponent casts a noncreature spell: creature
/// cards in your library perpetually get +1/+1.
pub fn bramblearmor_brawler() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::CantBeCountered, Keyword::Trample],
        triggered_abilities: vec![filtered(
            on(
                EventKind::SpellCast,
                EventScope::OpponentControl,
                perpetual_pump(in_library(R::Creature), 1, 1),
            ),
            Predicate::CastSpellMatches(R::Noncreature),
        )],
        ..creature("Bramblearmor Brawler", cost(&[generic(2), g(), g()]), vec![C::Raccoon, C::Warrior], 5, 5)
    }
}

/// Stalwart Speartail — {1}{R}{G} 4/4. Enrage: your other Dinosaurs, and Dinosaur cards in your hand and library,
/// perpetually get +1/+1. Attacks: 1 to each creature and each planeswalker.
pub fn stalwart_speartail() -> CardDefinition {
    let dino = || kind(C::Dinosaur);
    CardDefinition {
        triggered_abilities: vec![
            crate::effect::shortcut::enrage(perpetual_pump(
                both(each(yours(dino().and(R::OtherThanSource))), both(in_hand(dino()), in_library(dino()))),
                1,
                1,
            )),
            on_attack(dmg(each(R::Creature.or(R::Planeswalker)), n(1))),
        ],
        ..creature("Stalwart Speartail", cost(&[generic(1), r(), g()]), vec![C::Dinosaur], 4, 4)
    }
}

/// Coalition Construct — {3} 2/2. As it enters, choose a creature type; it is that type too. Enters: your other creatures
/// of the type, and such creature cards in your hand, perpetually get +1/+1.
pub fn coalition_construct() -> CardDefinition {
    let chosen = || R::Creature.and(R::IsSourceChosenCreatureType);
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        as_enters_effect: Some(Effect::NameCreatureType { what: Selector::This }),
        static_abilities: vec![stat(
            "This creature is the chosen type in addition to its other types.",
            StaticEffect::MatchingAreChosenTypeToo { filter: R::IsSource },
        )],
        triggered_abilities: vec![etb(perpetual_pump(
            both(each(yours(chosen().and(R::OtherThanSource))), in_hand(chosen())),
            1,
            1,
        ))],
        ..creature("Coalition Construct", cost(&[generic(3)]), vec![C::Construct], 2, 2)
    }
}

/// Network Marauder — {2}{U} 1/2. It or another artifact of yours with mana value 3 or greater enters: every artifact
/// creature and Spacecraft card you own perpetually gets +1/+1. Warp {1}{U}.
pub fn network_marauder() -> CardDefinition {
    let fleet = || R::Artifact.and(R::Creature).or(R::HasArtifactSubtype(ArtifactSubtype::Spacecraft));
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        alternative_cost: Some(warp(cost(&[generic(1), u()]))),
        triggered_abilities: vec![enters_yours(
            R::IsSource.or(R::Artifact.and(R::ManaValueAtLeast(3)).and(R::OtherThanSource)),
            perpetual_pump(Selector::CardsYouOwn(fleet()), 1, 1),
        )],
        ..creature("Network Marauder", cost(&[generic(2), u()]), vec![C::Robot, C::Pirate], 1, 2)
    }
}

/// Naktamun Shines Again — {2}{W} Saga. Your creature cards of mana value 2 or less perpetually get +1/+0; seek one onto
/// the battlefield; those you control gain flying.
pub fn naktamun_shines_again() -> CardDefinition {
    let small = || R::Creature.and(R::ManaValueAtMost(2));
    saga(
        "Naktamun Shines Again",
        cost(&[generic(2), w()]),
        vec![
            (1, perpetual_pump(Selector::CardsYouOwn(small()), 1, 0)),
            (2, seek_to(small(), n(1), onto_battlefield(false))),
            (3, grant_eot(each(yours(small())), Keyword::Flying)),
        ],
    )
}

/// Phyresis Roach — {G} 1/1 toxic 1. Connects: your Insects, and Insect cards in your graveyard, hand and library,
/// perpetually gain toxic 1.
pub fn phyresis_roach() -> CardDefinition {
    let bug = || kind(C::Insect);
    CardDefinition {
        keywords: vec![Keyword::Toxic(1)],
        triggered_abilities: vec![on_combat_damage(perpetually(
            both(both(each(yours(bug())), in_graveyard(bug())), both(in_hand(bug()), in_library(bug()))),
            gives(Keyword::Toxic(1)),
        ))],
        ..creature("Phyresis Roach", cost(&[g()]), vec![C::Phyrexian, C::Insect], 1, 1)
    }
}

/// Legion of Clay — {3}{G} Enchantment. Your creatures have trample. Nontoken artifacts of yours enter: your creatures
/// perpetually get +1/+1.
pub fn legion_of_clay() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Creatures you control have trample.",
            StaticEffect::GrantKeyword { applies_to: each(yours(R::Creature)), keyword: Keyword::Trample },
        )],
        triggered_abilities: vec![once_per_batch(enters_yours(
            R::Artifact.and(R::NotToken),
            perpetual_pump(each(yours(R::Creature)), 1, 1),
        ))],
        ..card("Legion of Clay", cost(&[generic(3), g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Seething Skitter-Priest — {2}{W}{B} 3/3 toxic 1. Enters: your creatures and creature cards in hand perpetually gain
/// "When this creature dies, create a 1/1 Phyrexian Mite with toxic 1 that can't block."
pub fn seething_skitter_priest() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Toxic(1)],
        triggered_abilities: vec![etb(perpetual_trigger(
            both(each(yours(R::Creature)), in_hand(R::Creature)),
            on_dies(mint(n(1), crabomination_base::tokens::phyrexian_mite_token())),
        ))],
        ..creature("Seething Skitter-Priest", cost(&[generic(2), w(), b()]), vec![C::Phyrexian, C::Cleric], 3, 3)
    }
}

/// Valgavoth, the Lifeline — {2}{W} 2/4 flier. You gain life: creature cards in your hand and graveyard perpetually get
/// +1/+1. Having gained life this turn, you may cast creature spells from your graveyard; each enters with a finality
/// counter.
pub fn valgavoth_the_lifeline() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            on(
                EventKind::LifeGained,
                EventScope::YourControl,
                perpetual_pump(both(in_hand(R::Creature), in_graveyard(R::Creature)), 1, 1),
            ),
            filtered(
                on(
                    EventKind::SpellCast,
                    EventScope::YourControl,
                    Effect::SpellEntersWithCounters {
                        what: Selector::TriggerSource,
                        kind: CounterType::Finality,
                        amount: n(1),
                    },
                ),
                Predicate::All(vec![
                    Predicate::CastSpellFromGraveyard,
                    Predicate::CastSpellMatches(R::Creature),
                ]),
            ),
        ],
        static_abilities: vec![stat(
            "If you gained life this turn, you may cast creature spells from your graveyard with a finality counter.",
            StaticEffect::WhileCondition {
                condition: Predicate::PlayerGainedLifeThisTurn { who: PlayerRef::You },
                inner: Box::new(StaticEffect::CastFromGraveyardMatching { filter: R::Creature }),
            },
        )],
        ..legend(creature(
            "Valgavoth, the Lifeline",
            cost(&[generic(2), w()]),
            vec![C::Insect, C::Angel],
            2,
            4,
        ))
    }
}

/// Distracted Botanist — {1}{B}{G} 3/2 deathtouch, lifelink. Dies: permanent cards in your graveyard perpetually gain
/// "When this permanent enters, you draw a card and gain 1 life."
pub fn distracted_botanist() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch, Keyword::Lifelink],
        triggered_abilities: vec![on_dies(perpetual_trigger(
            in_graveyard(R::PermanentCard),
            etb(seq(vec![draw_n(1), gain(1)])),
        ))],
        ..creature("Distracted Botanist", cost(&[generic(1), b(), g()]), vec![C::Frog, C::Druid], 3, 2)
    }
}

/// Elvish Elegy — {B/G} Kindred Sorcery, Elf. Mill three; creature cards in your graveyard perpetually get +1/+1. You may
/// take an Elf or land card from among those milled.
pub fn elvish_elegy() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Kindred, CardType::Sorcery],
        subtypes: Subtypes { creature_types: vec![C::Elf], ..Default::default() },
        ..card(
            "Elvish Elegy",
            cost(&[hybrid(Color::Black, Color::Green)]),
            CardType::Sorcery,
            seq(vec![
                Effect::Mill { who: Selector::You, amount: n(3) },
                perpetual_pump(in_graveyard(R::Creature), 1, 1),
                crate::effect::shortcut::choose_some_then(
                    Selector::MatchingAmong { inner: arc(Selector::LastMoved), filter: kind(C::Elf).or(R::Land) },
                    PlayerRef::You,
                    n(1),
                    true,
                    Effect::Move { what: chosen_one(), to: to_your_hand() },
                ),
            ]),
        )
    }
}

/// Mycoid Resurrection — {4}{B}{G} Sorcery. Fathomless descent: creature cards in your graveyard perpetually get +X/+X, X
/// your permanent cards there; then one of them onto the battlefield.
pub fn mycoid_resurrection() -> CardDefinition {
    let depth = || Value::CountOf(arc(in_graveyard(R::PermanentCard)));
    card(
        "Mycoid Resurrection",
        cost(&[generic(4), b(), g()]),
        CardType::Sorcery,
        seq(vec![
            perpetual_pump_by(in_graveyard(R::Creature), depth(), depth()),
            choose_one_then(
                in_graveyard(R::Creature),
                PlayerRef::You,
                Effect::Move { what: chosen_one(), to: onto_battlefield(false) },
            ),
        ]),
    )
}

/// Feed the Bog — {1}{B} Sorcery, replicate {1}{B}. Creature cards in your graveyard perpetually get +1/+1, then one of
/// mana value 3 or less onto the battlefield.
pub fn feed_the_bog() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Replicate(cost(&[generic(1), b()]))],
        ..card(
            "Feed the Bog",
            cost(&[generic(1), b()]),
            CardType::Sorcery,
            seq(vec![
                perpetual_pump(in_graveyard(R::Creature), 1, 1),
                Effect::Move {
                    what: tgt(R::Creature.and(R::InYourGraveyard).and(R::ManaValueAtMost(3))),
                    to: onto_battlefield(false),
                },
            ]),
        )
    }
}

/// Giant Regrowth — {1}{G}{G} Instant. A card from your graveyard to your hand; a creature card perpetually gets +3/+3.
pub fn giant_regrowth() -> CardDefinition {
    card(
        "Giant Regrowth",
        cost(&[generic(1), g(), g()]),
        CardType::Instant,
        seq(vec![
            Effect::Move { what: tgt(R::InYourGraveyard), to: to_your_hand() },
            perpetual_pump(
                Selector::MatchingAmong { inner: arc(Selector::LastMoved), filter: R::Creature },
                3,
                3,
            ),
        ]),
    )
}

// ── A random or topmost card ────────────────────────────────────────────────

/// Golden Sidekick — {W}{B} 1/3 flying, lifelink. You gain life: a random creature card in your hand perpetually gets
/// that much +X/+X.
pub fn golden_sidekick() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Enchantment, CardType::Creature],
        keywords: vec![Keyword::Flying, Keyword::Lifelink],
        triggered_abilities: vec![on(
            EventKind::LifeGained,
            EventScope::YourControl,
            perpetual_pump_by(
                random_of(in_hand(R::Creature)),
                Value::TriggerEventAmount,
                Value::TriggerEventAmount,
            ),
        )],
        ..creature("Golden Sidekick", cost(&[w(), b()]), vec![C::Bat, C::Glimmer], 1, 3)
    }
}

/// Foundry Beetle — {1}{R} 2/2 first strike, reconfigure {R}; the wearer has first strike. Upkeep: a random artifact card
/// in your hand perpetually costs {1} less.
pub fn foundry_beetle() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        subtypes: Subtypes {
            creature_types: vec![C::Insect],
            artifact_subtypes: vec![ArtifactSubtype::Equipment],
            ..Default::default()
        },
        keywords: vec![Keyword::FirstStrike, Keyword::Reconfigure(cost(&[r()]))],
        equipped_bonus: Some(EquipBonus { keywords: vec![Keyword::FirstStrike], ..Default::default() }),
        triggered_abilities: vec![upkeep(perpetual_discount(random_of(in_hand(R::Artifact)), 1))],
        ..creature("Foundry Beetle", cost(&[generic(1), r()]), vec![C::Insect], 2, 2)
    }
}

/// Ambassador of Evendo — {G}{U} 1/3. Landfall: a random land card in your library perpetually gains "Whenever this land
/// becomes tapped, draw a card."
pub fn ambassador_of_evendo() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![landfall(perpetual_trigger(
            random_of(in_library(R::Land)),
            on_self(EventKind::Tapped, draw_n(1)),
        ))],
        ..creature("Ambassador of Evendo", cost(&[g(), u()]), vec![C::Insect, C::Advisor], 1, 3)
    }
}

/// Consuming Oni — {2}{B}{B} 6/6 flying, menace. Your end step: a random nonland card in your hand perpetually gains
/// "When you cast this spell, you lose 3 life."
pub fn consuming_oni() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Menace],
        triggered_abilities: vec![end_step(when_cast(random_of(in_hand(R::Nonland)), lose(Selector::You, 3)))],
        ..creature("Consuming Oni", cost(&[generic(2), b(), b()]), vec![C::Ogre, C::Demon], 6, 6)
    }
}

/// Painful Bond — {1}{B} Instant. Draw two; nonland cards in your hand of mana value 3 or less perpetually gain "When you
/// cast this spell, you lose 1 life."
pub fn painful_bond() -> CardDefinition {
    card(
        "Painful Bond",
        cost(&[generic(1), b()]),
        CardType::Instant,
        seq(vec![
            draw_n(2),
            when_cast(in_hand(R::Nonland.and(R::ManaValueAtMost(3))), lose(Selector::You, 1)),
        ]),
    )
}

/// A random nonland card in the hand of the player just dealt combat damage.
fn their_random_nonland() -> Selector {
    random_of(Selector::CardsInZone {
        who: PlayerRef::TriggerEventPlayer,
        zone: Zone::Hand,
        filter: R::Nonland,
    })
}

/// Wagon Wrecker — {1}{R} 2/1 menace. Connects: a random nonland card in that hand perpetually costs its caster 2 life.
pub fn wagon_wrecker() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![on_combat_damage(when_cast(their_random_nonland(), lose(Selector::You, 2)))],
        ..creature("Wagon Wrecker", cost(&[generic(1), r()]), vec![C::Ogre, C::Mercenary], 2, 1)
    }
}

/// Skullpiercer Gnat — {G}{U} 1/1 flying, toxic 1. Connects: a random nonland card in that hand perpetually gives its
/// caster a poison counter.
pub fn skullpiercer_gnat() -> CardDefinition {
    let poison = Effect::AddPoison { who: Selector::You, amount: n(1) };
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Toxic(1)],
        triggered_abilities: vec![on_combat_damage(when_cast(their_random_nonland(), poison))],
        ..creature("Skullpiercer Gnat", cost(&[g(), u()]), vec![C::Phyrexian, C::Insect], 1, 1)
    }
}

/// Dalkovan Outrider — {1}{B}{R} 3/4 mobilize 2. You sacrifice a permanent: the topmost creature card in your library
/// perpetually gets +1/+1.
pub fn dalkovan_outrider() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            crate::effect::shortcut::mobilize(2),
            on(
                EventKind::PermanentSacrificed,
                EventScope::YourControl,
                perpetual_pump(topmost(R::Creature), 1, 1),
            ),
        ],
        ..creature("Dalkovan Outrider", cost(&[generic(1), b(), r()]), vec![C::Orc, C::Warrior], 3, 4)
    }
}

/// Improvising Aerialist — {1}{W} 3/2. Survival: it and the topmost creature card in your library without flying
/// perpetually gain flying.
pub fn improvising_aerialist() -> CardDefinition {
    let grounded = R::Creature.and(R::HasKeyword(Keyword::Flying).negate());
    CardDefinition {
        triggered_abilities: vec![survival(perpetually(
            both(Selector::This, topmost(grounded)),
            gives(Keyword::Flying),
        ))],
        ..creature("Improvising Aerialist", cost(&[generic(1), w()]), vec![C::Human, C::Survivor], 3, 2)
    }
}

/// Vigorous Farming — {2}{G} Enchantment. Your lands enter untapped. Your end step: the topmost land card in your library
/// perpetually gains "Whenever this land is tapped for mana, add an additional {G}."
pub fn vigorous_farming() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat("Lands you control enter untapped.", StaticEffect::LandsEnterUntapped)],
        triggered_abilities: vec![end_step(perpetual_trigger(
            topmost(R::Land),
            on_self(
                EventKind::TappedForMana,
                Effect::AddMana { who: PlayerRef::You, pool: ManaPayload::Colors(vec![Color::Green]) },
            ),
        ))],
        ..card("Vigorous Farming", cost(&[generic(2), g()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Fuel Tank Feaster — {1}{G} 1/3. Your first main phase: a random one of the dearest creature cards in your hand
/// perpetually costs {1} less. {T}: one mana of any color.
pub fn fuel_tank_feaster() -> CardDefinition {
    let dearest = Selector::TakeGreatestManaValue { inner: arc(in_hand(R::Creature)), count: arc(n(1)) };
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::StepBegins(TurnStep::PreCombatMain),
            EventScope::YourControl,
            perpetual_discount(dearest, 1),
        )],
        activated_abilities: vec![tap_add_any_color()],
        ..creature("Fuel Tank Feaster", cost(&[generic(1), g()]), vec![C::Ooze, C::Druid], 1, 3)
    }
}

// ── It itself ───────────────────────────────────────────────────────────────

/// Scion of Shiv — {2}{R}{R} 3/3 flier. {2}{R}: it perpetually gets +1/+0.
pub fn scion_of_shiv() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![act(cost(&[generic(2), r()]), perpetual_pump(Selector::This, 1, 0))],
        ..creature("Scion of Shiv", cost(&[generic(2), r(), r()]), vec![C::Dragon], 3, 3)
    }
}

/// Hook Horror — {4}{B} 3/3. Dies: it perpetually gets -1/-1, then comes back if its toughness is 1 or greater.
pub fn hook_horror() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_dies(seq(vec![
            perpetual_pump(Selector::This, -1, -1),
            when(
                Predicate::EntityMatches {
                    what: Selector::This,
                    filter: R::InGraveyard.and(R::ToughnessAtLeast(1)),
                },
                Effect::Move {
                    what: Selector::This,
                    to: ZoneDest::Battlefield { controller: PlayerRef::OwnerOf(arc(Selector::This)), tapped: false },
                },
            ),
        ]))],
        ..creature("Hook Horror", cost(&[generic(4), b()]), vec![C::Horror], 3, 3)
    }
}

/// Runeblade Raiser — {B} 2/1, enters tapped. Dies: back to the battlefield, and it perpetually loses this ability.
pub fn runeblade_raiser() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![enters_tapped()],
        triggered_abilities: vec![on_dies(seq(vec![
            perpetually(Selector::This, Perpetual { loses_trigger: Some(EventKind::CreatureDied), ..Default::default() }),
            Effect::Move {
                what: Selector::This,
                to: ZoneDest::Battlefield { controller: PlayerRef::OwnerOf(arc(Selector::This)), tapped: false },
            },
        ]))],
        ..creature("Runeblade Raiser", cost(&[b()]), vec![C::Human, C::Warrior], 2, 1)
    }
}

/// Diminished Returner — {1}{B}{B} 4/3, enters tapped. {B}{B}, from your graveyard while its toughness is 2 or greater: it
/// perpetually gets -1/-1 and returns to the battlefield.
pub fn diminished_returner() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![enters_tapped()],
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            condition: Some(Predicate::EntityMatches { what: Selector::This, filter: R::ToughnessAtLeast(2) }),
            ..act(
                cost(&[b(), b()]),
                seq(vec![
                    perpetual_pump(Selector::This, -1, -1),
                    Effect::Move { what: Selector::This, to: onto_battlefield(false) },
                ]),
            )
        }],
        ..creature("Diminished Returner", cost(&[generic(1), b(), b()]), vec![C::Phyrexian, C::Skeleton], 4, 3)
    }
}

/// Phoenix of Iteration — {U}{R} 2/1 flier. Opus: it perpetually gets +1/+1, from your graveyard too; at five mana you may
/// exile it and return it tapped.
pub fn phoenix_of_iteration() -> CardDefinition {
    let hatch = || {
        seq(vec![
            perpetual_pump(Selector::This, 1, 1),
            when(
                Predicate::CastSpellManaSpentAtLeast(5),
                may(
                    "Exile Phoenix of Iteration, then return it tapped?",
                    seq(vec![
                        Effect::Exile { what: Selector::This },
                        Effect::Move {
                            what: Selector::This,
                            to: ZoneDest::Battlefield {
                                controller: PlayerRef::OwnerOf(arc(Selector::This)),
                                tapped: true,
                            },
                        },
                    ]),
                ),
            ),
        ])
    };
    let heard = |scope| {
        filtered(on(EventKind::SpellCast, scope, hatch()), Predicate::CastSpellMatches(instant_or_sorcery()))
    };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![heard(EventScope::YourControl), heard(EventScope::FromYourGraveyard)],
        ..creature("Phoenix of Iteration", cost(&[u(), r()]), vec![C::Elemental, C::Phoenix], 2, 1)
    }
}

/// Second Little Pig — {1}{W/B} 2/3. {2}{W/B}{W/B}, unless it is a Spirit: it is perpetually a 4/4 Boar Spirit flier.
pub fn second_little_pig() -> CardDefinition {
    let wb = || hybrid(Color::White, Color::Black);
    CardDefinition {
        activated_abilities: vec![super::cmdr_kit::only_if(
            not(Predicate::EntityMatches { what: Selector::This, filter: kind(C::Spirit) }),
            act(
                cost(&[generic(2), wb(), wb()]),
                perpetually(
                    Selector::This,
                    Perpetual {
                        base_pt: Some((n(4), n(4))),
                        creature_types: vec![C::Spirit],
                        keywords: vec![Keyword::Flying],
                        ..Default::default()
                    },
                ),
            ),
        )],
        ..creature("Second Little Pig", cost(&[generic(1), wb()]), vec![C::Boar], 2, 3)
    }
}

/// Heir to Dragonfire — {1}{R} 2/2. {R}: +1/+0. {2}{R}, revealed from your hand: it is perpetually a Dragon with +3/+3 and
/// flying.
pub fn heir_to_dragonfire() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            act(cost(&[r()]), pump(Selector::This, 1, 0)),
            ActivatedAbility {
                from_hand: true,
                ..act(
                    cost(&[generic(2), r()]),
                    perpetually(
                        Selector::This,
                        Perpetual {
                            pump: Some((n(3), n(3))),
                            creature_types: vec![C::Dragon],
                            keywords: vec![Keyword::Flying],
                            ..Default::default()
                        },
                    ),
                )
            },
        ],
        ..creature("Heir to Dragonfire", cost(&[generic(1), r()]), vec![C::Human, C::Warlock], 2, 2)
    }
}

/// Hurkyl's Prodigy — {2}{U} 1/4. Enters: a tapped Powerstone. Attacks: you may pay {2}; it can't be blocked this turn and
/// perpetually gets +2/+0.
pub fn hurkyls_prodigy() -> CardDefinition {
    let stone = crate::card::TokenDefinition {
        static_abilities: vec![enters_tapped()],
        ..crabomination_base::tokens::powerstone_token()
    };
    CardDefinition {
        triggered_abilities: vec![
            etb(mint(n(1), stone)),
            on_attack(may_pay(
                "Pay {2} to make it unblockable and grow?",
                cost(&[generic(2)]),
                seq(vec![
                    grant_eot(Selector::This, Keyword::Unblockable),
                    perpetual_pump(Selector::This, 2, 0),
                ]),
            )),
        ],
        ..creature("Hurkyl's Prodigy", cost(&[generic(2), u()]), vec![C::Human, C::Soldier], 1, 4)
    }
}

/// Wary Zone Guard — {2}{G} 3/3, enters tapped. Survival: up to one land card from your graveyard onto the battlefield, and
/// it perpetually gets +1/+1.
pub fn wary_zone_guard() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![enters_tapped()],
        triggered_abilities: vec![survival(seq(vec![
            up_to(
                1,
                R::Land.and(R::InYourGraveyard),
                Effect::Move { what: Selector::Target(0), to: onto_battlefield(false) },
            ),
            perpetual_pump(Selector::This, 1, 1),
        ]))],
        ..creature("Wary Zone Guard", cost(&[generic(2), g()]), vec![C::Human, C::Survivor], 3, 3)
    }
}

/// Benalish Partisan — {1}{W} 1/2 lifelink, cycling {1}{W}. You cycle another card: pay {1}{W} to return it from your
/// graveyard tapped, with a perpetual +1/+0.
pub fn benalish_partisan() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Lifelink, Keyword::Cycling(cost(&[generic(1), w()]))],
        triggered_abilities: vec![filtered(
            on(
                EventKind::CardCycled,
                EventScope::FromYourGraveyard,
                may_pay(
                    "Pay {1}{W} to return Benalish Partisan?",
                    cost(&[generic(1), w()]),
                    seq(vec![
                        Effect::Move { what: Selector::This, to: onto_battlefield(true) },
                        perpetual_pump(Selector::This, 1, 0),
                    ]),
                ),
            ),
            not(Predicate::TriggerSourceIsSelf),
        )],
        ..creature("Benalish Partisan", cost(&[generic(1), w()]), vec![C::Human, C::Soldier], 1, 2)
    }
}

/// Unbreakable Remnant — {W} 2/1, escape — {1}{W} and two other cards. You cast it from your graveyard: every card you own
/// named Unbreakable Remnant perpetually gets +1/+1.
pub fn unbreakable_remnant() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Escape(cost(&[generic(1), w()]), 2)],
        triggered_abilities: vec![filtered(
            crate::effect::shortcut::on_cast(perpetual_pump(
                Selector::CardsYouOwn(named("Unbreakable Remnant")),
                1,
                1,
            )),
            Predicate::CastSpellFromGraveyard,
        )],
        ..creature("Unbreakable Remnant", cost(&[w()]), vec![C::Spirit, C::Soldier], 2, 1)
    }
}

/// Arvad, Weatherlight Smuggler — {W}{B} 1/1 deathtouch, lifelink. Your end step, a creature having died: he perpetually
/// gets +X/+X for each that did, from your graveyard too.
pub fn arvad_weatherlight_smuggler() -> CardDefinition {
    let died = || Value::CreaturesDiedThisTurnTotal;
    let mourn = |scope| {
        filtered(
            on(EventKind::StepBegins(TurnStep::End), scope, perpetual_pump_by(Selector::This, died(), died())),
            Predicate::ValueAtLeast(died(), n(1)),
        )
    };
    CardDefinition {
        keywords: vec![Keyword::Deathtouch, Keyword::Lifelink],
        triggered_abilities: vec![mourn(EventScope::YourControl), mourn(EventScope::FromYourGraveyard)],
        ..legend(creature(
            "Arvad, Weatherlight Smuggler",
            cost(&[w(), b()]),
            vec![C::Vampire, C::Knight],
            1,
            1,
        ))
    }
}

/// Perennial Gravewarden — {B}{G} 1/1 menace. Enters: it perpetually gets +1/+1. Your end step, a creature having entered
/// and one died this turn: back from your graveyard tapped.
pub fn perennial_gravewarden() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![
            etb(perpetual_pump(Selector::This, 1, 1)),
            filtered(
                on(
                    EventKind::StepBegins(TurnStep::End),
                    EventScope::FromYourGraveyard,
                    Effect::Move { what: Selector::This, to: onto_battlefield(true) },
                ),
                Predicate::All(vec![
                    Predicate::CreaturesDiedThisTurnTotalAtLeast { at_least: n(1) },
                    Predicate::CreatureEnteredThisTurnMatching { who: PlayerRef::EachPlayer, filter: R::Creature },
                ]),
            ),
        ],
        ..creature("Perennial Gravewarden", cost(&[b(), g()]), vec![C::Elf, C::Warlock], 1, 1)
    }
}

/// Mutable Pupa — {G} 1/1 evolve. Another creature of yours enters: it perpetually gains each evergreen keyword that
/// creature has.
pub fn mutable_pupa() -> CardDefinition {
    let learn = evergreens()
        .into_iter()
        .chain([Keyword::Vigilance])
        .map(|k| {
            when(
                Predicate::EntityMatches { what: Selector::TriggerSource, filter: R::HasKeyword(k.clone()) },
                perpetually(Selector::This, gives(k)),
            )
        })
        .collect();
    CardDefinition {
        triggered_abilities: vec![
            evolve(),
            enters_yours(R::Creature.and(R::OtherThanSource), seq(learn)),
        ],
        ..creature("Mutable Pupa", cost(&[g()]), vec![C::Insect], 1, 1)
    }
}

/// Leaf-Leap Guide — {G}{U} 1/1 vigilance. Another creature of yours enters: both perpetually get +1/+1. {1}, {T}: return
/// another creature you control to its owner's hand.
pub fn leaf_leap_guide() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Vigilance],
        triggered_abilities: vec![enters_yours(
            R::Creature.and(R::OtherThanSource),
            perpetual_pump(both(Selector::This, Selector::TriggerSource), 1, 1),
        )],
        activated_abilities: vec![tap_act(
            cost(&[generic(1)]),
            super::cmdr_kit::to_hand(tgt(yours(R::Creature.and(R::OtherThanSource)))),
        )],
        ..creature("Leaf-Leap Guide", cost(&[g(), u()]), vec![C::Frog, C::Scout], 1, 1)
    }
}

/// Marshland Hordemaster — {B}{R} 2/2. It or another Lizard of yours enters: it perpetually gains battle cry. One of them
/// dies: drain target opponent for 1.
pub fn marshland_hordemaster() -> CardDefinition {
    let lizard = || kind(C::Lizard).or(R::IsSource);
    CardDefinition {
        triggered_abilities: vec![
            enters_yours(lizard(), perpetual_trigger(Selector::This, battle_cry(1))),
            filtered(
                on(
                    EventKind::CreatureDied,
                    EventScope::YourControl,
                    crate::effect::shortcut::drain_target_opponent(1),
                ),
                subject(lizard()),
            ),
        ],
        ..creature("Marshland Hordemaster", cost(&[b(), r()]), vec![C::Lizard, C::Warlock], 2, 2)
    }
}

/// Vladimir and Godfrey — {2}{W} 3/2. {2}{W}, from your graveyard with a 1/1 creature out: return them tapped, with a
/// perpetual +1/+1.
pub fn vladimir_and_godfrey() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            condition: Some(control(
                R::Creature.and(R::PowerAtLeast(1)).and(R::PowerAtMost(1)).and(R::ToughnessAtLeast(1)).and(
                    R::ToughnessAtMost(1),
                ),
            )),
            ..act(
                cost(&[generic(2), w()]),
                seq(vec![
                    Effect::Move { what: Selector::This, to: onto_battlefield(true) },
                    perpetual_pump(Selector::This, 1, 1),
                ]),
            )
        }],
        ..legend(creature("Vladimir and Godfrey", cost(&[generic(2), w()]), vec![C::Zombie, C::Knight], 3, 2))
    }
}

/// Craving of Yeenoghu — {2}{R} Aura on your creature: +3/+2, haste, attacks each combat. {R}, sorcery speed, from your
/// graveyard: back onto a creature of yours, perpetually weaker by -1/-1.
pub fn craving_of_yeenoghu() -> CardDefinition {
    let weaker = stat(
        "Enchanted creature gets -1/-1.",
        StaticEffect::PumpPT { applies_to: Selector::attached_to(Selector::This), power: -1, toughness: -1 },
    );
    CardDefinition {
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            sorcery_speed: true,
            ..act(
                cost(&[r()]),
                seq(vec![
                    Effect::AttachAuraFromGraveyardTo {
                        aura: Selector::This,
                        host: tgt(yours(R::Creature)),
                    },
                    perpetually(
                        Selector::This,
                        Perpetual { statics: vec![weaker], ..Default::default() },
                    ),
                ]),
            )
        }],
        ..aura(
            "Craving of Yeenoghu",
            cost(&[generic(2), r()]),
            yours(R::Creature),
            EquipBonus {
                power: 3,
                toughness: 2,
                keywords: vec![Keyword::Haste, Keyword::MustAttack],
                ..Default::default()
            },
        )
    }
}

// ── What it touches ─────────────────────────────────────────────────────────

/// Davriel's Withering — {B} Instant. An opponent's creature perpetually gets -1/-2.
pub fn davriels_withering() -> CardDefinition {
    card(
        "Davriel's Withering",
        cost(&[b()]),
        CardType::Instant,
        perpetual_pump(tgt(theirs(R::Creature)), -1, -2),
    )
}

/// Shattering Finale — {1}{B} Sorcery, casualty 1. An opponent's creature perpetually gets -0/-3.
pub fn shattering_finale() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Casualty(1)],
        ..card(
            "Shattering Finale",
            cost(&[generic(1), b()]),
            CardType::Sorcery,
            perpetual_pump(tgt(theirs(R::Creature)), 0, -3),
        )
    }
}

/// Baffling Defenses — {1}{W} Instant. A creature's base power perpetually becomes 0.
pub fn baffling_defenses() -> CardDefinition {
    card(
        "Baffling Defenses",
        cost(&[generic(1), w()]),
        CardType::Instant,
        perpetually(
            tgt(R::Creature),
            Perpetual { base_power: Some(n(0)), ..Default::default() },
        ),
    )
}

/// Hypnotic Pattern — {U} Instant. One creature perpetually gets -2/-0, and one gets -2/-0 this turn.
pub fn hypnotic_pattern() -> CardDefinition {
    card(
        "Hypnotic Pattern",
        cost(&[u()]),
        CardType::Instant,
        seq(vec![
            perpetual_pump(Selector::TargetFiltered { slot: 0, filter: R::Creature }, -2, 0),
            pump(Selector::TargetFiltered { slot: 1, filter: R::Creature }, -2, 0),
        ]),
    )
}

/// Ethereal Grasp — {2}{U} Instant. Tap a creature; it perpetually doesn't untap, and has "{8}: Untap this creature."
pub fn ethereal_grasp() -> CardDefinition {
    card(
        "Ethereal Grasp",
        cost(&[generic(2), u()]),
        CardType::Instant,
        seq(vec![
            Effect::Tap { what: tgt(R::Creature) },
            perpetually(
                Selector::Target(0),
                Perpetual {
                    statics: vec![stat(
                        "This creature doesn't untap during your untap step.",
                        StaticEffect::PreventUntap { applies_to: Selector::This },
                    )],
                    activated: vec![act(
                        cost(&[generic(8)]),
                        Effect::Untap { what: Selector::This, up_to: None },
                    )],
                    ..Default::default()
                },
            ),
        ]),
    )
}

/// "[That creature] perpetually loses all abilities, then [this] deals damage to it."
fn humble(target: R, amount: Value) -> Effect {
    seq(vec![
        perpetually(tgt(target), Perpetual { loses_abilities: true, ..Default::default() }),
        dmg(Selector::Target(0), amount),
    ])
}

/// Resolute Rejection — {1}{W} Instant, cycling {2}. A tapped creature perpetually loses all abilities, then takes 4.
pub fn resolute_rejection() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Cycling(cost(&[generic(2)]))],
        ..card(
            "Resolute Rejection",
            cost(&[generic(1), w()]),
            CardType::Instant,
            humble(R::Creature.and(R::Tapped), n(4)),
        )
    }
}

/// Patriar's Humiliation — {W} Instant. A creature perpetually loses all abilities, then takes 1 for each creature you
/// control.
pub fn patriars_humiliation() -> CardDefinition {
    card(
        "Patriar's Humiliation",
        cost(&[w()]),
        CardType::Instant,
        humble(R::Creature, how_many(yours(R::Creature))),
    )
}

/// Melt Through — {R} Instant. 2 to any target; a creature perpetually keeps its damage through cleanup.
pub fn melt_through() -> CardDefinition {
    card(
        "Melt Through",
        cost(&[r()]),
        CardType::Instant,
        seq(vec![
            dmg(target_any(), n(2)),
            when(
                Predicate::EntityMatches { what: Selector::Target(0), filter: R::Creature },
                perpetually(
                    Selector::Target(0),
                    Perpetual { statics: vec![keeps_damage()], ..Default::default() },
                ),
            ),
        ]),
    )
}

fn keeps_damage() -> StaticAbility {
    stat(
        "Damage isn't removed from this creature during cleanup steps.",
        StaticEffect::KeepsDamageThroughCleanup,
    )
}

/// Paths of Tuinvale — {1}{U} Instant. Return a creature you control, which perpetually costs {1} less; and/or one you
/// don't, which costs {1} more.
pub fn paths_of_tuinvale() -> CardDefinition {
    let bounce = |filter: R, less| {
        seq(vec![super::cmdr_kit::to_hand(tgt(filter)), perpetual_discount(Selector::Target(0), less)])
    };
    card(
        "Paths of Tuinvale",
        cost(&[generic(1), u()]),
        CardType::Instant,
        Effect::ChooseModesCast {
            modes: vec![
                bounce(yours(R::Creature), 1),
                bounce(R::Creature.and(R::ControlledByYou.negate()), -1),
            ],
            min: 1,
            max: 2,
            allow_repeats: false,
        },
    )
}

/// Nightclub Bouncer — {2}{U}{U} 2/3 flash. Enters: an opponent's nonland permanent back to hand, perpetually {2} dearer.
pub fn nightclub_bouncer() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flash],
        triggered_abilities: vec![etb(seq(vec![
            super::cmdr_kit::to_hand(tgt(theirs(R::Nonland.and(R::Permanent)))),
            costs_more(Selector::Target(0), 2),
        ]))],
        ..creature("Nightclub Bouncer", cost(&[generic(2), u(), u()]), vec![C::Human, C::Rogue], 2, 3)
    }
}

/// Putrid Hexhag — {1}{B} 0/5. Counters are put on it: an opponent's creature perpetually gains "When this creature dies,
/// you lose 2 life."
pub fn putrid_hexhag() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on_self(
            EventKind::AnyCounterAdded,
            perpetual_trigger(tgt(theirs(R::Creature)), on_dies(lose(Selector::You, 2))),
        )],
        ..creature("Putrid Hexhag", cost(&[generic(1), b()]), vec![C::Goblin, C::Warlock], 0, 5)
    }
}

/// Sewer Plague — {2}{B} Instant. An opponent's creature perpetually gets -2/-2 and shrinks by -1/-1 each upkeep.
pub fn sewer_plague() -> CardDefinition {
    let rot = on(
        EventKind::StepBegins(TurnStep::Upkeep),
        EventScope::AnyPlayer,
        perpetual_pump(Selector::This, -1, -1),
    );
    card(
        "Sewer Plague",
        cost(&[generic(2), b()]),
        CardType::Instant,
        perpetually(
            tgt(theirs(R::Creature)),
            Perpetual { pump: Some((n(-2), n(-2))), triggered: vec![rot], ..Default::default() },
        ),
    )
}

/// "Gain control of target creature until end of turn. Untap that creature."
fn threaten() -> Vec<Effect> {
    vec![
        Effect::GainControl { what: tgt(R::Creature), to: None, duration: Duration::EndOfTurn },
        Effect::Untap { what: Selector::Target(0), up_to: None },
    ]
}

/// Incessant Provocation — {3}{R} Sorcery. Threaten a creature; it perpetually attacks each combat.
pub fn incessant_provocation() -> CardDefinition {
    let mut steps = threaten();
    steps.push(grant_eot(Selector::Target(0), Keyword::Haste));
    steps.push(perpetually(Selector::Target(0), gives(Keyword::MustAttack)));
    card("Incessant Provocation", cost(&[generic(3), r()]), CardType::Sorcery, seq(steps))
}

/// Traumatic Prank — {2}{R} Sorcery. Threaten a creature; it perpetually has haste, can't block, and pings its controller
/// each upkeep.
pub fn traumatic_prank() -> CardDefinition {
    let mut steps = threaten();
    steps.push(perpetually(
        Selector::Target(0),
        Perpetual {
            keywords: vec![Keyword::Haste, Keyword::CantBlock],
            triggered: vec![upkeep(dmg(Selector::You, n(1)))],
            ..Default::default()
        },
    ));
    card("Traumatic Prank", cost(&[generic(2), r()]), CardType::Sorcery, seq(steps))
}

/// Brokers' Safeguard — {W}{U} Instant. Exile your nonartifact creature; it perpetually enters with a shield counter; then
/// return it.
pub fn brokers_safeguard() -> CardDefinition {
    card(
        "Brokers' Safeguard",
        cost(&[w(), u()]),
        CardType::Instant,
        seq(vec![
            Effect::Exile { what: tgt(yours(R::Creature.and(R::Artifact.negate()))) },
            perpetually(Selector::Target(0), enters_shielded()),
            Effect::Move {
                what: Selector::Target(0),
                to: ZoneDest::Battlefield {
                    controller: PlayerRef::OwnerOf(arc(Selector::Target(0))),
                    tapped: false,
                },
            },
        ]),
    )
}

/// "This creature enters with an additional shield counter on it."
fn enters_shielded() -> Perpetual {
    Perpetual {
        statics: vec![stat(
            "This creature enters with an additional shield counter on it.",
            StaticEffect::MatchingEntersWithExtraCounters {
                filter: R::IsSource,
                kind: CounterType::Shield,
                amount: 1,
            },
        )],
        ..Default::default()
    }
}

/// Skyline Savior — {1}{W}{W} 3/4 flier. Enters: return a permanent you control; a non-Angel creature card perpetually gets
/// +1/+1, flying, and is an Angel too.
pub fn skyline_savior() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(choose_one_then(
            each(R::Permanent.and(R::ControlledByYou)),
            PlayerRef::You,
            seq(vec![
                super::cmdr_kit::to_hand(chosen_one()),
                perpetually(
                    Selector::MatchingAmong {
                        inner: arc(Selector::LastMoved),
                        filter: R::Creature.and(kind(C::Angel).negate()),
                    },
                    Perpetual {
                        pump: Some((n(1), n(1))),
                        keywords: vec![Keyword::Flying],
                        creature_types: vec![C::Angel],
                        ..Default::default()
                    },
                ),
            ]),
        ))],
        ..creature("Skyline Savior", cost(&[generic(1), w(), w()]), vec![C::Angel], 3, 4)
    }
}

/// Reezug, the Bonecobbler — {1}{B} 1/3. {T}: a creature card in your graveyard is perpetually an artifact; you may cast it
/// this turn.
pub fn reezug_the_bonecobbler() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(
            ManaCost::default(),
            seq(vec![
                perpetually(
                    tgt(R::Creature.and(R::InYourGraveyard)),
                    Perpetual { card_types: vec![CardType::Artifact], ..Default::default() },
                ),
                Effect::GrantMayPlay {
                    what: Selector::Target(0),
                    duration: crate::card::MayPlayDuration::EndOfThisTurn,
                    to_owner: false,
                    exile_after: false,
                    pay_own_cost: true,
                    any_color: false,
                },
            ]),
        )],
        ..legend(creature(
            "Reezug, the Bonecobbler",
            cost(&[generic(1), b()]),
            vec![C::Spirit, C::Artificer],
            1,
            3,
        ))
    }
}

/// Woodland Investigation — {G} Sorcery. A basic from your library to your hand; it is perpetually a Clue too, with "{2},
/// Sacrifice this permanent: Draw a card."
pub fn woodland_investigation() -> CardDefinition {
    card(
        "Woodland Investigation",
        cost(&[g()]),
        CardType::Sorcery,
        seq(vec![
            Effect::Search { who: PlayerRef::You, filter: R::IsBasicLand, to: to_your_hand() },
            perpetually(
                Selector::LastMoved,
                Perpetual {
                    card_types: vec![CardType::Artifact],
                    artifact_subtypes: vec![ArtifactSubtype::Clue],
                    activated: vec![sac_act(cost(&[generic(2)]), draw_n(1))],
                    ..Default::default()
                },
            ),
        ]),
    )
}

/// Undersimplify — {1}{U} Instant.
/// A creature spell perpetually gets -2/-0; counter it unless its controller pays {2}.
pub fn undersimplify() -> CardDefinition {
    card(
        "Undersimplify",
        cost(&[generic(1), u()]),
        CardType::Instant,
        seq(vec![
            when(
                Predicate::EntityMatches { what: Selector::Target(0), filter: R::Creature },
                perpetual_pump(Selector::Target(0), -2, 0),
            ),
            Effect::CounterUnlessPaid {
                what: tgt(R::IsSpellOnStack),
                mana_cost: cost(&[generic(2)]),
                exile: false,
                extra_generic: None,
                if_paid: None,
            },
        ]),
    )
}

/// Boareskyr Tollkeeper — {1}{W} 3/1. Enters: a creature or land card you choose from target opponent's hand perpetually
/// enters tapped.
pub fn boareskyr_tollkeeper() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(their_hand(R::Creature.or(R::Land), enters_tapped_too()))],
        ..creature("Boareskyr Tollkeeper", cost(&[generic(1), w()]), vec![C::Orc, C::Knight], 3, 1)
    }
}

/// "Target opponent reveals [filter] cards in their hand. You choose one of them. It perpetually …"
fn their_hand(filter: R, change: Perpetual) -> Effect {
    target_player(
        R::OpponentPlayer,
        seq(vec![
            Effect::RevealHand { who: PlayerRef::Target(0) },
            choose_one_then(
                Selector::CardsInZone { who: PlayerRef::Target(0), zone: Zone::Hand, filter },
                PlayerRef::You,
                perpetually(chosen_one(), change),
            ),
        ]),
    )
}

/// Wingbright Thief — {W}{U} 2/2 flier. Enters: a nonland card you choose from target opponent's hand perpetually gains
/// "When you cast this spell, each opponent draws a card and gains 3 life."
pub fn wingbright_thief() -> CardDefinition {
    let gift = crate::effect::shortcut::on_cast(seq(vec![
        Effect::Draw { who: Selector::Player(PlayerRef::EachOpponent), amount: n(1) },
        Effect::GainLife { who: Selector::Player(PlayerRef::EachOpponent), amount: n(3) },
    ]));
    CardDefinition {
        card_types: vec![CardType::Enchantment, CardType::Creature],
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(their_hand(
            R::Nonland,
            Perpetual { triggered: vec![gift], ..Default::default() },
        ))],
        ..creature("Wingbright Thief", cost(&[w(), u()]), vec![C::Bird, C::Glimmer], 2, 2)
    }
}

/// Racketeer Boss — {R}{G} 3/2. Enters: up to two creature or planeswalker cards in your hand each make a Treasure the
/// next time you cast them.
pub fn racketeer_boss() -> CardDefinition {
    let deal = crate::effect::shortcut::on_cast(seq(vec![
        crate::effect::shortcut::mint_treasures(1),
        perpetually(Selector::This, Perpetual { loses_trigger: Some(EventKind::SpellCast), ..Default::default() }),
    ]));
    CardDefinition {
        triggered_abilities: vec![etb(crate::effect::shortcut::choose_some_then(
            in_hand(R::Creature.or(R::Planeswalker)),
            PlayerRef::You,
            n(2),
            true,
            perpetual_trigger(chosen_one(), deal),
        ))],
        ..creature("Racketeer Boss", cost(&[r(), g()]), vec![C::Cat, C::Warrior], 3, 2)
    }
}

/// Mace of Disruption — {1}{W} Equipment. +0/+2 and protection from Demons and from Devils. The wearer attacks: it
/// perpetually gets +1/+0 if its name matches another creature of yours or a creature card in your graveyard. Equip {1}.
pub fn mace_of_disruption() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(1)]))],
        triggered_abilities: vec![filtered(
            on(
                EventKind::Attacks,
                EventScope::EnchantedBySource,
                perpetual_pump(Selector::attached_to(Selector::This), 1, 0),
            ),
            subject(R::SharesNameWithAnotherPermanentYouControl.or(R::SharesNameWithControllerGraveyardCard)),
        )],
        ..equipment(
            "Mace of Disruption",
            cost(&[generic(1), w()]),
            EquipBonus {
                toughness: 2,
                keywords: vec![
                    Keyword::ProtectionFromCreatureType(C::Demon),
                    Keyword::ProtectionFromCreatureType(C::Devil),
                ],
                ..Default::default()
            },
        )
    }
}

/// Wizened Githzerai — {1}{U} 2/1. A creature blocks it: that creature perpetually gets -2/-0.
pub fn wizened_githzerai() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::blocked_by_each(
            R::Creature,
            perpetual_pump(Selector::TriggerSource, -2, 0),
        )],
        ..creature("Wizened Githzerai", cost(&[generic(1), u()]), vec![C::Gith, C::Monk], 2, 1)
    }
}

/// Rimewall Protector — {1}{U}{U} 3/4 ward {1}. Enters: your other Giants and Wizards, and such cards in your hand,
/// perpetually gain ward {1}.
pub fn rimewall_protector() -> CardDefinition {
    let kin = || kind(C::Giant).or(kind(C::Wizard));
    CardDefinition {
        keywords: vec![Keyword::Ward(WardCost::generic(1))],
        triggered_abilities: vec![etb(perpetually(
            both(each(yours(kin().and(R::OtherThanSource))), in_hand(kin())),
            gives(Keyword::Ward(WardCost::generic(1))),
        ))],
        ..creature("Rimewall Protector", cost(&[generic(1), u(), u()]), vec![C::Giant, C::Wizard], 3, 4)
    }
}

/// Mardu Thunderkite — {R}{W}{B} 2/4 flier, mobilize 1. Enters: your creatures perpetually gain menace, lifelink, or haste.
pub fn mardu_thunderkite() -> CardDefinition {
    let all = |k| perpetually(each(yours(R::Creature)), gives(k));
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![
            crate::effect::shortcut::mobilize(1),
            etb(Effect::ChooseMode(vec![
                all(Keyword::Lifelink),
                all(Keyword::Menace),
                all(Keyword::Haste),
            ])),
        ],
        ..creature("Mardu Thunderkite", cost(&[r(), w(), b()]), vec![C::Dragon], 2, 4)
    }
}

/// Penregon Besieged — {1}{B} Enchantment. Your end step: one of your opponents' creatures with the least toughness
/// perpetually gets -1/-1. They control no creatures: sacrifice it.
pub fn penregon_besieged() -> CardDefinition {
    let foe = || theirs(R::Creature);
    CardDefinition {
        triggered_abilities: vec![end_step(choose_one_then(
            each(foe().and(R::HasLeastToughnessAmong(arc(foe())))),
            PlayerRef::You,
            perpetual_pump(chosen_one(), -1, -1),
        ))],
        sacrifice_when: Some(not(Predicate::SelectorExists(each(foe())))),
        ..card("Penregon Besieged", cost(&[generic(1), b()]), CardType::Enchantment, Effect::Noop)
    }
}

/// Emperor Apatzec Intli IV — {R}{G}{W} 3/4. Another creature of yours enters: power 4 or
/// greater perpetually gives it haste, toughness 4 gains you 4 life, mana value 4 seeks a creature card.
pub fn emperor_apatzec_intli_iv() -> CardDefinition {
    let is = |filter| Predicate::EntityMatches { what: Selector::TriggerSource, filter };
    CardDefinition {
        triggered_abilities: vec![enters_yours(
            R::Creature.and(R::OtherThanSource),
            seq(vec![
                when(is(R::PowerAtLeast(4)), perpetually(Selector::TriggerSource, gives(Keyword::Haste))),
                when(is(R::ToughnessAtLeast(4)), gain(4)),
                when(is(R::ManaValueAtLeast(4)), seek(R::Creature)),
            ]),
        )],
        ..legend(creature(
            "Emperor Apatzec Intli IV",
            cost(&[r(), g(), w()]),
            vec![C::Human, C::Noble],
            3,
            4,
        ))
    }
}

/// Darigaaz's Whelp — {1}{B} 2/1 flier, kicker {1}{R}. You draw a Dragon card: it perpetually gets +1/+1. Kicked: seek a
/// Dragon card, and both perpetually get +1/+1.
pub fn darigaazs_whelp() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Kicker(cost(&[generic(1), r()]))],
        triggered_abilities: vec![
            filtered(
                on(EventKind::CardDrawn, EventScope::YourControl, perpetual_pump(Selector::TriggerSource, 1, 1)),
                subject(kind(C::Dragon)),
            ),
            etb_if(
                Predicate::SpellWasKicked,
                seq(vec![
                    seek(kind(C::Dragon)),
                    perpetual_pump(both(Selector::This, Selector::LastMoved), 1, 1),
                ]),
            ),
        ],
        ..creature("Darigaaz's Whelp", cost(&[generic(1), b()]), vec![C::Dragon], 2, 1)
    }
}

/// Puppet Raiser — {3}{B} 3/4. Your end step: exile up to one creature card from your graveyard to seek a creature card one
/// mana value up, which perpetually gains menace.
pub fn puppet_raiser() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![end_step(up_to(
            1,
            R::Creature.and(R::InYourGraveyard),
            Effect::WithX {
                x: Value::Sum(vec![Value::ManaValueOf(arc(Selector::Target(0))), n(1)]),
                body: Box::new(seq(vec![
                    Effect::Exile { what: Selector::Target(0) },
                    seek(R::Creature.and(R::ManaValueExactlyXFromCost)),
                    perpetually(
                        Selector::MatchingAmong { inner: arc(Selector::LastMoved), filter: R::InExile.negate() },
                        gives(Keyword::Menace),
                    ),
                ])),
            },
        ))],
        ..creature("Puppet Raiser", cost(&[generic(3), b()]), vec![C::Zombie, C::Wizard], 3, 4)
    }
}

/// Thought Rattle — {U}{B} Sorcery. Exile a nonland card you choose from target opponent's hand. Threshold: seek a Rat card,
/// perpetually {1} cheaper. 1 life for each Rat card in your hand.
pub fn thought_rattle() -> CardDefinition {
    let rat = || kind(C::Rat);
    card(
        "Thought Rattle",
        cost(&[u(), b()]),
        CardType::Sorcery,
        target_player(
            R::OpponentPlayer,
            seq(vec![
                choose_one_then(
                    Selector::CardsInZone { who: PlayerRef::Target(0), zone: Zone::Hand, filter: R::Nonland },
                    PlayerRef::You,
                    Effect::Exile { what: chosen_one() },
                ),
                when(
                    Predicate::ThresholdActive { who: PlayerRef::You },
                    seq(vec![
                        seek(rat()),
                        perpetual_discount(
                            Selector::MatchingAmong {
                                inner: arc(Selector::LastMoved),
                                filter: rat().and(R::InExile.negate()),
                            },
                            1,
                        ),
                    ]),
                ),
                gain_by(Value::CountOf(arc(in_hand(rat())))),
            ]),
        ),
    )
}

/// Indris, the Hydrostatic Surge — {4}{U}{R} 5/5. Enters: four Lightning Bolts into your library, perpetually with storm.
/// You cast an instant or sorcery spell: draw a card.
pub fn indris_the_hydrostatic_surge() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(seq(vec![
                conjure_n("Lightning Bolt", 4, into_library(LibraryPosition::Top)),
                perpetually(Selector::LastMoved, gives(Keyword::Storm)),
                Effect::ShuffleLibrary { who: PlayerRef::You },
            ])),
            you_cast(instant_or_sorcery(), draw_n(1)),
        ],
        ..legend(creature(
            "Indris, the Hydrostatic Surge",
            cost(&[generic(4), u(), r()]),
            vec![C::Otter, C::Incarnation],
            5,
            5,
        ))
    }
}

/// Jewel Mine Overseer — {1}{R}{W} 3/3. Enters: seven Seven Dwarves on top of your library, perpetually with "When this
/// creature enters, draw a card", then shuffle. Upkeep: exile your top card; you may play it this turn.
pub fn jewel_mine_overseer() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            etb(seq(vec![
                conjure_n("Seven Dwarves", 7, into_library(LibraryPosition::Top)),
                perpetual_trigger(Selector::LastMoved, etb(draw_n(1))),
                Effect::ShuffleLibrary { who: PlayerRef::You },
            ])),
            upkeep(Effect::ExileTopAndGrantMayPlay {
                who: PlayerRef::You,
                count: n(1),
                duration: crate::card::MayPlayDuration::EndOfThisTurn,
                pay_any_color: false,
                max_mana_value: None,
                pay_own_cost: true,
                uncast_penalty: None,
            }),
        ],
        ..creature("Jewel Mine Overseer", cost(&[generic(1), r(), w()]), vec![C::Human, C::Noble], 3, 3)
    }
}

/// Fallaji Antiquarian — {3}{R} 3/3 haste. Enters: a duplicate of another nontoken creature or artifact of yours into your
/// graveyard, perpetually with unearth {1}{R}.
pub fn fallaji_antiquarian() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![etb(seq(vec![
            duplicate(
                tgt(yours(R::Creature.or(R::Artifact).and(R::NotToken).and(R::OtherThanSource))),
                ZoneDest::Graveyard,
            ),
            perpetually(
                Selector::LastMoved,
                Perpetual {
                    activated: vec![crate::effect::shortcut::unearth(cost(&[generic(1), r()]))],
                    ..Default::default()
                },
            ),
        ]))],
        ..creature("Fallaji Antiquarian", cost(&[generic(3), r()]), vec![C::Human, C::Artificer], 3, 3)
    }
}

/// Pampered Loamfrill — {G} 1/1 deathtouch. Renew — {1}{G}: a duplicate of another creature card in your graveyard on top
/// of your library, perpetually +1/+1 with deathtouch.
pub fn pampered_loamfrill() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            exile_self_cost: true,
            sorcery_speed: true,
            ..act(
                cost(&[generic(1), g()]),
                seq(vec![
                    duplicate(
                        tgt(R::Creature.and(R::InYourGraveyard).and(R::OtherThanSource)),
                        into_library(LibraryPosition::Top),
                    ),
                    perpetually(
                        Selector::LastMoved,
                        Perpetual {
                            pump: Some((n(1), n(1))),
                            keywords: vec![Keyword::Deathtouch],
                            ..Default::default()
                        },
                    ),
                ]),
            )
        }],
        ..creature("Pampered Loamfrill", cost(&[g()]), vec![C::Lizard], 1, 1)
    }
}

/// Veko, Death's Doorkeeper — {W}{B} 1/3 extort. {T}, sacrifice a
/// non-Spirit creature, sorcery speed: a creature card from your graveyard to your hand, perpetually a 1/1 Spirit castable
/// for {W/B}.
pub fn veko_deaths_doorkeeper() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![crate::effect::shortcut::extort()],
        activated_abilities: vec![ActivatedAbility {
            sorcery_speed: true,
            sac_other_filter: Some((R::Creature.and(kind(C::Spirit).negate()), 1)),
            ..tap_act(
                ManaCost::default(),
                seq(vec![
                    Effect::Move { what: tgt(R::Creature.and(R::InYourGraveyard)), to: to_your_hand() },
                    perpetually(
                        Selector::Target(0),
                        Perpetual {
                            base_pt: Some((n(1), n(1))),
                            creature_types: vec![C::Spirit],
                            castable_for: Some(cost(&[hybrid(Color::White, Color::Black)])),
                            ..Default::default()
                        },
                    ),
                ]),
            )
        }],
        ..legend(creature("Veko, Death's Doorkeeper", cost(&[w(), b()]), vec![C::Spirit, C::Cleric], 1, 3))
    }
}

/// Soul Shredder — {2} 2/2 Vehicle, haste, crew 1. Other creatures die: it
/// perpetually gets +1/+1, from your graveyard too. {1}, sacrifice two creatures, sorcery speed: back from your graveyard.
pub fn soul_shredder() -> CardDefinition {
    let feed = |scope, filter: R| {
        once_per_batch(filtered(on(EventKind::CreatureDied, scope, perpetual_pump(Selector::This, 1, 1)), subject(filter)))
    };
    CardDefinition {
        power: 2,
        toughness: 2,
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Vehicle], ..Default::default() },
        keywords: vec![Keyword::Haste, Keyword::Crew(1)],
        triggered_abilities: vec![
            feed(EventScope::AnyPlayer, R::OtherThanSource),
            feed(EventScope::FromYourGraveyardAnyPlayer, R::OtherThanSource),
        ],
        activated_abilities: vec![ActivatedAbility {
            from_graveyard: true,
            sorcery_speed: true,
            sac_other_filter: Some((R::Creature, 2)),
            ..act(
                cost(&[generic(1)]),
                Effect::Move { what: Selector::This, to: onto_battlefield(false) },
            )
        }],
        ..card("Soul Shredder", cost(&[generic(2)]), CardType::Artifact, Effect::Noop)
    }
}

/// Divine Purge — {1}{W}{W} Sorcery. Exile artifacts and creatures of mana value 3 or less; they perpetually cost {2} more
/// and enter tapped, and their owners may play them while exiled.
pub fn divine_purge() -> CardDefinition {
    card(
        "Divine Purge",
        cost(&[generic(1), w(), w()]),
        CardType::Sorcery,
        seq(vec![
            Effect::Exile { what: each(R::Artifact.or(R::Creature).and(R::ManaValueAtMost(3))) },
            perpetually(
                Selector::ExiledThisResolution { filter: R::Any },
                Perpetual { cost_less: Some(n(-2)), ..enters_tapped_too() },
            ),
            Effect::GrantMayPlay {
                what: Selector::ExiledThisResolution { filter: R::Any },
                duration: crate::card::MayPlayDuration::WhileExiled,
                to_owner: true,
                exile_after: false,
                pay_own_cost: true,
                any_color: false,
            },
        ]),
    )
}

/// Better Offer — {X}{U} Sorcery. A random creature card of mana value X or less from target opponent's library, under your
/// control, perpetually X/X with ward {1}.
pub fn better_offer() -> CardDefinition {
    card(
        "Better Offer",
        cost(&[x(), u()]),
        CardType::Sorcery,
        target_player(
            R::OpponentPlayer,
            seq(vec![
                Effect::Move {
                    what: random_of(Selector::CardsInZone {
                        who: PlayerRef::Target(0),
                        zone: Zone::Library,
                        filter: R::Creature.and(R::ManaValueAtMostXFromCost),
                    }),
                    to: onto_battlefield(false),
                },
                perpetually(
                    Selector::LastMoved,
                    Perpetual {
                        base_pt: Some((Value::XFromCost, Value::XFromCost)),
                        keywords: vec![Keyword::Ward(WardCost::generic(1))],
                        ..Default::default()
                    },
                ),
            ]),
        ),
    )
}
