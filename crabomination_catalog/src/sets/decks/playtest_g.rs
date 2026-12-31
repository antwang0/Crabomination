//! More "Unknown Event" playtest cards, Mystery Booster's second sheet and un-set leftovers: old cards in new
//! company. Tests in `tests/recent_b/playtest_g.rs`.

use super::alchemy_kit::{enters_yours, legend};
use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EquipBonus, EquipScale,
    EventKind, EventScope, ExileReturnZone, Keyword, LandType, LoyaltyAbility, Predicate, SelectionRequirement as R, Subtypes, Supertype,
    TokenDefinition, WardCost,
};
use crate::effect::shortcut::{self, choose_one_then, chosen_one, etb, on_attack};
use crate::effect::{Conjured, Duration, Effect, LibraryPosition, PlayerRef, Selector, StaticEffect, Value, VoteOption, ZoneDest, ZoneRef};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, colorless, cost, g, generic, r, u, w, x};
use crabomination_base::tokens::{eldrazi_scion_token, food_token, lander_token, treasure_token};

fn enchantment(name: &'static str, mana: ManaCost) -> CardDefinition {
    card(name, mana, CardType::Enchantment, Effect::Noop)
}

fn artifact(name: &'static str, mana: ManaCost) -> CardDefinition {
    card(name, mana, CardType::Artifact, Effect::Noop)
}

/// "Create a token that's a copy of [one of these cards], chosen at random."
fn copy_of_one(names: &[&str]) -> Effect {
    Effect::TokenOfRandomCard { filter: names.iter().map(|k| named(k)).reduce(R::or).unwrap_or(R::Any) }
}

fn equipment_token(name: &str, power: i32, toughness: i32, equip: u32) -> TokenDefinition {
    TokenDefinition {
        name: name.into(),
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Equipment], ..Default::default() },
        keywords: vec![Keyword::Equip(cost(&[generic(equip)]))],
        equipped_bonus: Some(EquipBonus { power, toughness, ..Default::default() }),
        ..Default::default()
    }
}

/// Zinnia, Born for the Stage — {2}{U}{W}{R} 2/4 flying, haste. Attacks: flicker up to one other creature. Each opponent's combat:
/// you may lend her to them for the turn, untapped and goaded.
pub fn zinnia_born_for_the_stage() -> CardDefinition {
    let flicker = up_to(
        1,
        R::Creature.and(R::OtherThanSource),
        seq(vec![
            Effect::Exile { what: Selector::Target(0) },
            Effect::Move { what: Selector::Target(0), to: ZoneDest::Battlefield { controller: PlayerRef::OwnerOfMoved, tapped: false } },
        ]),
    );
    let lend = may(
        "Have that player gain control of Zinnia until end of turn?",
        seq(vec![
            Effect::GainControl { what: Selector::This, to: Some(PlayerRef::ActivePlayer), duration: Duration::EndOfTurn },
            untap(Selector::This),
            Effect::Goad { what: Selector::This },
        ]),
    );
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Haste],
        triggered_abilities: vec![on_attack(flicker), on(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::OpponentControl, lend)],
        ..legend(creature("Zinnia, Born for the Stage", cost(&[generic(2), u(), w(), r()]), vec![C::Bird, C::Bard], 2, 4))
    }
}

/// The Crab Queen — {3}{U} 1/6. Attacks: a token of one of six crabby cards at random.
pub fn the_crab_queen() -> CardDefinition {
    let court = ["Skitter Eel", "Skittering Crustacean", "Ruin Crab", "Charix, the Raging Isle", "Scuttletide", "Heartstone"];
    CardDefinition {
        triggered_abilities: vec![on_attack(copy_of_one(&court))],
        ..legend(creature("The Crab Queen", cost(&[generic(3), u()]), vec![C::Crab, C::Human], 1, 6))
    }
}

/// The Ash Lizard — {4}{R}{G} 5/5. Your other Lizards, Treefolk and Warriors get +2/+2. Attacks: a token of one of six ashen cards.
pub fn the_ash_lizard() -> CardDefinition {
    let ashes = ["Ash Zealot", "Bog-Strider Ash", "Grotag Thrasher", "Seedguide Ash", "Unstoppable Ash", "Viashino Warrior"];
    let kin = kind(C::Lizard).or(kind(C::Treefolk)).or(kind(C::Warrior));
    CardDefinition {
        static_abilities: vec![stat(
            "Other Lizards, Treefolk, and Warriors you control get +2/+2.",
            StaticEffect::PumpPT { applies_to: each(yours(R::Creature.and(kin).and(R::OtherThanSource))), power: 2, toughness: 2 },
        )],
        triggered_abilities: vec![on_attack(copy_of_one(&ashes))],
        ..legend(creature("The Ash Lizard", cost(&[generic(4), r(), g()]), vec![C::Lizard, C::Warrior], 5, 5))
    }
}

/// Call Up Emrakul to Help — {7} Instant, kicker {6}. Exile a nonland permanent; an Eldrazi Scion, or kicked, Emrakul, the Promised End.
pub fn call_up_emrakul_to_help() -> CardDefinition {
    let help = Effect::If {
        cond: Predicate::SpellWasKicked,
        then: Box::new(copy_of_one(&["Emrakul, the Promised End"])),
        else_: Box::new(mint(n(1), eldrazi_scion_token())),
    };
    CardDefinition {
        keywords: vec![Keyword::Kicker(cost(&[generic(6)]))],
        ..instant("Call Up Emrakul to Help", cost(&[generic(7)]), seq(vec![Effect::Exile { what: tgt(R::Permanent.and(R::Nonland)) }, help]))
    }
}

/// Hydradoodle — {X}{X}{G}{G} 0/0 reach, trample. Enters with the total of X dice in +1/+1 counters.
pub fn hydradoodle() -> CardDefinition {
    let grown = Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::LastDieRoll };
    CardDefinition {
        keywords: vec![Keyword::Reach, Keyword::Trample],
        as_enters_effect: Some(Effect::RollDie {
            sides: 6,
            count: Value::XFromCost,
            modifier: n(0),
            reroll_at_most: 0,
            ignore_lowest: 0,
            results: vec![(1, 6, grown)],
            on_doubles: None,
        }),
        ..creature("Hydradoodle", cost(&[x(), x(), g(), g()]), vec![C::Hydra, C::Dog], 0, 0)
    }
}

/// Banding Sliver — {3}{W}{W} 3/3. Every Sliver has banding.
pub fn banding_sliver() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "All Slivers have banding.",
            StaticEffect::GrantKeyword { applies_to: each(R::Creature.and(kind(C::Sliver))), keyword: Keyword::Banding },
        )],
        ..creature("Banding Sliver", cost(&[generic(3), w(), w()]), vec![C::Sliver], 3, 3)
    }
}

/// Krosan Adaptation — {G} Aura with storm: +1/+0 and vigilance.
pub fn krosan_adaptation() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Storm],
        ..aura("Krosan Adaptation", cost(&[g()]), R::Creature, EquipBonus { power: 1, keywords: vec![Keyword::Vigilance], ..Default::default() })
    }
}

/// Luxior and Shadowspear — {3} Equipment. +1/+1 for each counter on it, trample and lifelink; the wearer is a creature and no
/// planeswalker. {1}: your opponents' permanents lose hexproof and indestructible this turn. Equip creature or planeswalker {3}.
pub fn luxior_and_shadowspear() -> CardDefinition {
    let strip = |keyword| Effect::LoseKeyword { what: each(R::ControlledByOpponent), keyword, duration: Duration::EndOfTurn };
    CardDefinition {
        keywords: vec![Keyword::Equip(cost(&[generic(3)]))],
        equip_filtered_cost: Some((R::Planeswalker, cost(&[generic(3)]))),
        activated_abilities: vec![act(cost(&[generic(1)]), seq(vec![strip(Keyword::Hexproof), strip(Keyword::Indestructible)]))],
        ..legend(equipment(
            "Luxior and Shadowspear",
            cost(&[generic(3)]),
            EquipBonus {
                keywords: vec![Keyword::Trample, Keyword::Lifelink],
                add_card_types: vec![CardType::Creature],
                remove_card_types: vec![CardType::Planeswalker],
                scale: Some(EquipScale { filter: R::Any, per_power: 1, per_toughness: 1, count_host_counters: true, ..Default::default() }),
                ..Default::default()
            },
        ))
    }
}

/// The Keeper of Four Scythes — {3}{W}{W} 1/1, echo {3}{W}{W}. Four Scythes (+1/+1, equip {2}); your equipped creatures get +1/+1.
pub fn the_keeper_of_four_scythes() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Echo(cost(&[generic(3), w(), w()]))],
        triggered_abilities: vec![etb(mint(n(4), equipment_token("Scythe", 1, 1, 2)))],
        static_abilities: vec![stat(
            "Equipped creatures you control get +1/+1.",
            StaticEffect::PumpPT { applies_to: each(yours(R::Creature.and(R::IsEquipped))), power: 1, toughness: 1 },
        )],
        ..legend(creature("The Keeper of Four Scythes", cost(&[generic(3), w(), w()]), vec![C::Human, C::Wizard], 1, 1))
    }
}

/// Myojin of Night's Reach and Grim Betrayal — {5}{B}{B}{B} 10/4, an indestructible counter if cast from hand. That counter:
/// each opponent discards their hand, then every creature card that reached a graveyard this turn is yours.
pub fn myojin_of_nights_reach_and_grim_betrayal() -> CardDefinition {
    let toll = Effect::EachPlayerDoes {
        who: PlayerRef::EachOpponent,
        body: Box::new(Effect::Discard { who: Selector::You, amount: Value::HandSizeOf(PlayerRef::You), random: false }),
    };
    let spoils = Effect::Move {
        what: Selector::EachMatching { zone: ZoneRef::Graveyard(PlayerRef::EachPlayer), filter: R::Creature.and(R::PutIntoGraveyardThisTurn) },
        to: onto_yours(false),
    };
    CardDefinition {
        as_enters_effect: Some(when(
            Predicate::EntityMatches { what: Selector::This, filter: R::WasCastFromHand },
            put(Selector::This, CounterType::Indestructible, 1),
        )),
        static_abilities: vec![stat(
            "Has indestructible as long as it has an indestructible counter on it.",
            StaticEffect::SelfHasKeywordWhileCountersAtLeast { kind: CounterType::Indestructible, n: 1, keyword: Keyword::Indestructible },
        )],
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::Indestructible, 1)),
            ..act(ManaCost::default(), seq(vec![toll, spoils]))
        }],
        ..legend(creature("Myojin of Night's Reach and Grim Betrayal", cost(&[generic(5), b(), b(), b()]), vec![C::Spirit], 10, 4))
    }
}

/// Gunk Slug — {2}{B} 2/3. Enters: three Gunk into a target opponent's library.
pub fn gunk_slug() -> CardDefinition {
    let gunk = Effect::Conjure(Box::new(crate::effect::Conjure {
        who: PlayerRef::Target(0),
        what: Conjured::Named(vec!["Gunk".into()]),
        count: n(3),
        to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Shuffled },
    }));
    CardDefinition {
        triggered_abilities: vec![etb(target_player(R::OpponentPlayer, gunk))],
        ..creature("Gunk Slug", cost(&[generic(2), b()]), vec![C::Slug], 2, 3)
    }
}

/// Leech Medic — {3}{W} 3/4. Enters: a Leeches card to your hand.
pub fn leech_medic() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(super::alchemy_kit::conjure("Leeches", ZoneDest::Hand(PlayerRef::You)))],
        ..creature("Leech Medic", cost(&[generic(3), w()]), vec![C::Leech, C::Cleric], 3, 4)
    }
}

/// Louvaq, the Aberrant — {2}{G}{U} 3/4, protection from modified creatures. Each end step: you may put a +1/+1 counter on
/// target creature of the player whose turn it is.
pub fn louvaq_the_aberrant() -> CardDefinition {
    let gift = targets(0, 1, R::Creature.and(R::ControlledByActivePlayer), grow(Selector::Target(0), 1));
    CardDefinition {
        keywords: vec![Keyword::ProtectionFromMatching(arc(R::Creature.and(R::IsModified)))],
        triggered_abilities: vec![on(EventKind::StepBegins(TurnStep::End), EventScope::AnyPlayer, gift)],
        ..legend(creature("Louvaq, the Aberrant", cost(&[generic(2), g(), u()]), vec![C::Mutant], 3, 4))
    }
}

/// Night Out in Vegas — {2}{B}{B}. Your upkeeps, each once: three Food; two 2/2 Performers; a tutor and a random discard; and
/// 15 life with the enchantment itself.
pub fn night_out_in_vegas() -> CardDefinition {
    let evening = Effect::ChooseUnchosenMode {
        modes: vec![
            mint(n(3), food_token()),
            mint(n(2), token("Performer", 2, 2, vec![Color::White], vec![C::Performer])),
            seq(vec![tutor_to_hand(R::Any), discards(Selector::You, 1, true)]),
            seq(vec![lose(Selector::You, 15), Effect::SacrificeSource]),
        ],
    };
    CardDefinition { triggered_abilities: vec![upkeep(evening)], ..enchantment("Night Out in Vegas", cost(&[generic(2), b(), b()])) }
}

/// Clambassadors — {3}{U} 4/4. Damages a player: that player gains control of an artifact, creature or land of yours.
pub fn clambassadors() -> CardDefinition {
    let gift = choose_one_then(
        each(yours(R::Artifact.or(R::Creature).or(R::Land))),
        PlayerRef::You,
        Effect::GainControl { what: chosen_one(), to: Some(PlayerRef::Triggerer), duration: Duration::Permanent },
    );
    CardDefinition {
        triggered_abilities: vec![on_self(EventKind::DealsDamageToPlayer, gift)],
        ..creature("Clambassadors", cost(&[generic(3), u()]), vec![C::Clamfolk], 4, 4)
    }
}

/// Emerin, Shivan Angel — {4}{R}{W} 4/5, saddle 4. Your Angels and Dragons have flying, lifelink, ward {2} and firebreathing.
/// 2 life a Treasure sacrificed; two Treasures when it connects saddled.
pub fn emerin_shivan_angel() -> CardDefinition {
    let kin = || each(yours(R::Creature.and(kind(C::Angel).or(kind(C::Dragon)))));
    let share = |text, keyword| stat(text, StaticEffect::GrantKeyword { applies_to: kin(), keyword });
    CardDefinition {
        keywords: vec![Keyword::Saddle(4)],
        static_abilities: vec![
            share("Angels and Dragons you control have flying.", Keyword::Flying),
            share("Angels and Dragons you control have lifelink.", Keyword::Lifelink),
            share("Angels and Dragons you control have ward {2}.", Keyword::Ward(WardCost::Mana(cost(&[generic(2)])))),
            stat(
                "Angels and Dragons you control have \"{R}: This creature gets +1/+0 until end of turn.\"",
                StaticEffect::GrantActivatedAbility {
                    applies_to: kin(),
                    ability: act(cost(&[r()]), pump(Selector::This, 1, 0)),
                    condition: None,
                },
            ),
        ],
        triggered_abilities: vec![
            filtered(
                on(EventKind::PermanentSacrificed, EventScope::YourControl, gain(2)),
                subject(R::HasArtifactSubtype(ArtifactSubtype::Treasure)),
            ),
            filtered(on_self(EventKind::DealsCombatDamageToPlayer, mint(n(2), treasure_token())), Predicate::SourceSaddled),
        ],
        ..legend(creature("Emerin, Shivan Angel", cost(&[generic(4), r(), w()]), vec![C::Angel, C::Dragon], 4, 5))
    }
}

/// Hungry Hungry Heifer — {2}{G} 3/3. Your upkeep: take a counter off a permanent of yours, or sacrifice it.
pub fn hungry_hungry_heifer() -> CardDefinition {
    let graze = seq(vec![
        Effect::RemoveAnyCounterFromAmongThen { filter: yours(R::Permanent), then: Box::new(Effect::MarkSourceThisTurn) },
        when(not(Predicate::SourceMarkedThisTurn), Effect::SacrificeSource),
    ]);
    CardDefinition {
        triggered_abilities: vec![upkeep(graze)],
        ..creature("Hungry Hungry Heifer", cost(&[generic(2), g()]), vec![C::Cow], 3, 3)
    }
}

/// AWOL — {2}{W} Instant. Exile target attacking creature, and then some.
pub fn awol() -> CardDefinition {
    instant("AWOL", cost(&[generic(2), w()]), Effect::Exile { what: tgt(R::Creature.and(R::IsAttacking)) })
}

/// Princess Snowfall — {4}{W}{R} 4/4 snow. Enters and your upkeeps: a Seven Dwarves; when you do, each Dwarf of yours deals 1
/// damage to any target.
pub fn princess_snowfall() -> CardDefinition {
    let mine = seq(vec![
        copy_of_one(&["Seven Dwarves"]),
        Effect::ReflexiveTrigger {
            body: Box::new(targets(
                1,
                1,
                R::any_target(),
                Effect::ForEach {
                    selector: each(yours(kind(C::Dwarf))),
                    body: Box::new(Effect::DealDamageFrom { source: Selector::TriggerSource, to: Selector::Target(0), amount: n(1) }),
                },
            )),
        },
    ]);
    CardDefinition {
        supertypes: vec![Supertype::Legendary, Supertype::Snow],
        triggered_abilities: vec![etb(mine.clone()), upkeep(mine)],
        ..creature("Princess Snowfall", cost(&[generic(4), w(), r()]), vec![C::Human, C::Noble], 4, 4)
    }
}

/// Rankle, Master of Pranksters — {2}{B}{B} 3/3 flying, haste. Connects: each player gets a token of the same random Prankster.
pub fn rankle_master_of_pranksters() -> CardDefinition {
    let prank = |name| Effect::EachPlayerDoes { who: PlayerRef::EachPlayer, body: Box::new(copy_of_one(&[name])) };
    let pranks = ["Glen Elendra Pranksters", "Pyretic Prankster", "Spiteful Prankster"].map(prank).to_vec();
    CardDefinition {
        keywords: vec![Keyword::Flying, Keyword::Haste],
        triggered_abilities: vec![on_self(EventKind::DealsCombatDamageToPlayer, Effect::ChooseModeAtRandom(pranks))],
        ..legend(creature("Rankle, Master of Pranksters", cost(&[generic(2), b(), b()]), vec![C::Faerie, C::Rogue], 3, 3))
    }
}

/// Blast from the Past — {2}{R} Instant: 2 damage to any target, a Goblin too if kicked. Madness {R}, cycling {1}{R}, kicker
/// {2}{R}, flashback {3}{R}, buyback {4}{R}.
pub fn blast_from_the_past() -> CardDefinition {
    let goblin = when(Predicate::SpellWasKicked, mint(n(1), token("Goblin", 1, 1, vec![Color::Red], vec![C::Goblin])));
    CardDefinition {
        keywords: vec![
            Keyword::Madness(cost(&[r()])),
            Keyword::Cycling(cost(&[generic(1), r()])),
            Keyword::Kicker(cost(&[generic(2), r()])),
            Keyword::Flashback(cost(&[generic(3), r()])),
            Keyword::Buyback(cost(&[generic(4), r()])),
        ],
        ..instant("Blast from the Past", cost(&[generic(2), r()]), seq(vec![dmg(shortcut::target_any(), n(2)), goblin]))
    }
}

/// GO TO JAIL — {W}. Exiles an opponent's creature while it stays. Its owner rolls two dice each upkeep: doubles get them out.
pub fn go_to_jail() -> CardDefinition {
    let roll = Effect::RollDie {
        sides: 6,
        count: n(2),
        modifier: n(0),
        reroll_at_most: 0,
        ignore_lowest: 0,
        results: vec![],
        on_doubles: Some(Box::new(Effect::SacrificeSource)),
    };
    CardDefinition {
        triggered_abilities: vec![
            etb(Effect::ExileUntilSourceLeaves { what: tgt(theirs(R::Creature)), return_to: ExileReturnZone::Battlefield }),
            filtered(
                on(EventKind::StepBegins(TurnStep::Upkeep), EventScope::AnyPlayer, roll),
                Predicate::IsTurnOf(PlayerRef::OwnerOf(arc(Selector::CardExiledWithSource))),
            ),
        ],
        ..enchantment("GO TO JAIL", cost(&[w()]))
    }
}

/// Gerrard and Hanna — {3}{W} 3/4. Attacks: 1 life for each card in a target opponent's hand, then an artifact or enchantment
/// card back to hand, or up to one creature tapped.
pub fn gerrard_and_hanna() -> CardDefinition {
    let life = target_player(R::OpponentPlayer, gain_by(Value::HandSizeOf(PlayerRef::Target(0))));
    let back = to_hand(tgt(R::InYourGraveyard.and(R::Artifact.or(R::Enchantment))));
    let hold = up_to(1, R::Creature, Effect::Tap { what: Selector::Target(0) });
    CardDefinition {
        triggered_abilities: vec![on_attack(seq(vec![life, Effect::ReflexiveTrigger { body: Box::new(Effect::ChooseMode(vec![back, hold])) }]))],
        ..legend(creature("Gerrard and Hanna", cost(&[generic(3), w()]), vec![C::Human, C::Soldier, C::Artificer], 3, 4))
    }
}

/// The Paradise Bird — {2}{G} 1/1 flier. Your other Birds get +1/+1. {G}, {T}: a Birds of Paradise token.
pub fn the_paradise_bird() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        static_abilities: vec![stat(
            "Other Birds you control get +1/+1.",
            StaticEffect::PumpPT { applies_to: each(yours(R::Creature.and(kind(C::Bird)).and(R::OtherThanSource))), power: 1, toughness: 1 },
        ), stat(
            "If The Paradise Bird is your commander, your deck can include cards of any color identity.",
            StaticEffect::RulebreakerAnyColorIdentity { cards: crate::effect::RulebreakerCards::Any },
        )],
        activated_abilities: vec![tap_act(cost(&[g()]), copy_of_one(&["Birds of Paradise"]))],
        ..legend(creature("The Paradise Bird", cost(&[generic(2), g()]), vec![C::Bird], 1, 1))
    }
}

/// May the Mana Be with You — {3} Sorcery, demonstrate. A token of the Ravnican shock land of two basic land types you choose.
pub fn may_the_mana_be_with_you() -> CardDefinition {
    let shocks = [
        ("Plains and Island", "Hallowed Fountain"),
        ("Island and Swamp", "Watery Grave"),
        ("Swamp and Mountain", "Blood Crypt"),
        ("Mountain and Forest", "Stomping Ground"),
        ("Forest and Plains", "Temple Garden"),
        ("Plains and Swamp", "Godless Shrine"),
        ("Island and Mountain", "Steam Vents"),
        ("Swamp and Forest", "Overgrown Tomb"),
        ("Mountain and Plains", "Sacred Foundry"),
        ("Forest and Island", "Breeding Pool"),
    ];
    CardDefinition {
        triggered_abilities: vec![on_self(EventKind::SpellCast, Effect::Demonstrate)],
        ..sorcery(
            "May the Mana Be with You",
            cost(&[generic(3)]),
            choose_among(shocks.iter().map(|(label, name)| (*label, copy_of_one(&[name]))).collect()),
        )
    }
}

/// Drop Bear — {3}{R}{G}, flash, haste, as big as your Forests and Bears. Enters: it fights up to one target creature.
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

/// Strategy, Schmategy — {1}{R} Sorcery. A die: nothing, artifacts, lands, 3 damage to everything, a wheel, or twice more.
pub fn strategy_schmategy() -> CardDefinition {
    fn process(depth: u32) -> Effect {
        let everyone = || player(PlayerRef::EachPlayer);
        let burn = seq(vec![dmg(each(R::Creature), n(3)), dmg(everyone(), n(3))]);
        let wheel = Effect::EachPlayerDoes {
            who: PlayerRef::EachPlayer,
            body: Box::new(seq(vec![Effect::Discard { who: Selector::You, amount: Value::HandSizeOf(PlayerRef::You), random: false }, draw(7)])),
        };
        // Repeats beyond the sixth in a row do nothing: about one cast in fifty thousand gets there.
        let more = if depth == 0 { Effect::Noop } else { seq(vec![process(depth - 1), process(depth - 1)]) };
        Effect::RollDie {
            sides: 6,
            count: n(1),
            modifier: n(0),
            reroll_at_most: 0,
            ignore_lowest: 0,
            results: vec![(2, 2, destroy(each(R::Artifact))), (3, 3, destroy(each(R::Land))), (4, 4, burn), (5, 5, wheel), (6, 6, more)],
            on_doubles: None,
        }
    }
    sorcery("Strategy, Schmategy", cost(&[generic(1), r()]), process(5))
}

/// Form of the Stax Player — {5}{W}. Your upkeep: a random tax-minded token. It leaves: they all go.
pub fn form_of_the_stax_player() -> CardDefinition {
    let pieces = ["Aven Mindcensor", "Drannith Magistrate", "Ghostly Prison", "Hushbringer", "Smokestack", "Thalia, Guardian of Thraben"];
    CardDefinition {
        triggered_abilities: vec![
            upkeep(copy_of_one(&pieces)),
            on_self(EventKind::PermanentLeavesBattlefield, Effect::SacrificePermanent { what: Selector::TokensCreatedBySource }),
        ],
        ..enchantment("Form of the Stax Player", cost(&[generic(5), w()]))
    }
}

/// Colorless Ultimatum — {4}{C}{C}{C} Sorcery. Each opponent exiles half their library; your creatures gain annihilator 1.
pub fn colorless_ultimatum() -> CardDefinition {
    let half = Effect::EachPlayerDoes {
        who: PlayerRef::EachOpponent,
        body: Box::new(Effect::ExileTopOfLibrary {
            who: Selector::You,
            amount: Value::HalfLibrarySizeRoundedUp(PlayerRef::You),
            link_to_source: false,
            face_down: false,
        }),
    };
    sorcery(
        "Colorless Ultimatum",
        cost(&[generic(2), colorless(1), colorless(1), colorless(1), generic(2)]),
        seq(vec![half, grant_eot(each(yours(R::Creature)), Keyword::Annihilator(1))]),
    )
}

/// The Herald of Numot — {U}{R}{W} 1/3 double strike, vigilance, haste. Connects: a Numot, the Devastator into your library; yours
/// have vigilance and haste and no legend rule.
pub fn the_herald_of_numot() -> CardDefinition {
    let numot = || named("Numot, the Devastator");
    let share = |text, keyword| stat(text, StaticEffect::GrantKeyword { applies_to: each(yours(numot())), keyword });
    let shuffle = ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Shuffled };
    CardDefinition {
        keywords: vec![Keyword::DoubleStrike, Keyword::Vigilance, Keyword::Haste],
        triggered_abilities: vec![on_self(EventKind::DealsCombatDamageToPlayer, super::alchemy_kit::conjure("Numot, the Devastator", shuffle))],
        static_abilities: vec![
            share("Numot, the Devastators you control have vigilance.", Keyword::Vigilance),
            share("Numot, the Devastators you control have haste.", Keyword::Haste),
            stat("The \"legend rule\" doesn't apply to them.", StaticEffect::LegendRuleDoesntApplyToYourMatching(numot())),
        ],
        ..legend(creature("The Herald of Numot", cost(&[u(), r(), w()]), vec![C::Dragon], 1, 3))
    }
}

/// Lander Rizzi — {X}{G}{G} 1/1 Lander. Enters: X Lander tokens. A +1/+1 counter for each Lander that joins you, and a Lander's
/// own ability.
pub fn lander_rizzi() -> CardDefinition {
    let landers = R::HasArtifactSubtype(ArtifactSubtype::Lander);
    let land = tutor(R::IsBasicLand, ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true });
    CardDefinition {
        subtypes: Subtypes { creature_types: vec![C::Rogue], artifact_subtypes: vec![ArtifactSubtype::Lander], ..Default::default() },
        triggered_abilities: vec![etb(mint(Value::XFromCost, lander_token())), enters_yours(landers, grow(Selector::This, 1))],
        activated_abilities: vec![eat(cost(&[generic(2)]), land)],
        ..legend(also(CardType::Artifact, creature("Lander Rizzi", cost(&[x(), g(), g()]), vec![], 1, 1)))
    }
}

/// Koma and Toski, Compleated — {6}{U}{G} 7/7, uncounterable. Each upkeep: a 1/1 Toski's Coil that draws when it connects.
/// Another Serpent or Squirrel: a creature must attack and does nothing else, or this is indestructible for the turn.
pub fn koma_and_toski_compleated() -> CardDefinition {
    let coil = TokenDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        triggered_abilities: vec![on_self(EventKind::DealsCombatDamageToPlayer, draw(1))],
        ..token("Toski's Coil", 1, 1, vec![], vec![C::Phyrexian, C::Serpent, C::Squirrel])
    };
    let goad = seq(vec![
        grant_eot(tgt(R::Creature), Keyword::MustAttack),
        Effect::LockActivatedAbilitiesThisTurn { what: Selector::Target(0) },
    ]);
    CardDefinition {
        keywords: vec![Keyword::CantBeCountered],
        triggered_abilities: vec![on(EventKind::StepBegins(TurnStep::Upkeep), EventScope::AnyPlayer, mint(n(1), coil))],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((kind(C::Serpent).or(kind(C::Squirrel)), 1)),
            ..act(ManaCost::default(), Effect::ChooseMode(vec![goad, grant_eot(Selector::This, Keyword::Indestructible)]))
        }],
        ..legend(creature(
            "Koma and Toski, Compleated",
            cost(&[generic(6), u(), g()]),
            vec![C::Phyrexian, C::Serpent, C::Squirrel],
            7,
            7,
        ))
    }
}

/// Sagrada Familiar — {3} 0/5 reach, defender. Your commander spells cost {1} less, and each brings a 1/1 Stained Glass of all
/// colors for each of its own.
pub fn sagrada_familiar() -> CardDefinition {
    let glass = TokenDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        ..token("Stained Glass", 1, 1, Color::ALL.to_vec(), vec![])
    };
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

/// Really Charming Prince — {1}{U} 2/1 flier. Enters: a free copy of one of four Charms at random, if you like.
pub fn really_charming_prince() -> CardDefinition {
    let charms = ["Piracy Charm", "Sapphire Charm", "Trickery Charm", "Vision Charm"];
    let gift = Effect::CastRandomCopyFree { filter: charms.map(named).into_iter().reduce(R::or).unwrap_or(R::Any) };
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(may("Cast a copy of a random Charm?", gift))],
        ..creature("Really Charming Prince", cost(&[generic(1), u()]), vec![C::Faerie, C::Noble], 2, 1)
    }
}

/// The Spike Cactus — {1}{G}{G} 0/0 with a +1/+1 counter for each mana spent on it. {2} and one of them: one on target creature.
pub fn the_spike_cactus() -> CardDefinition {
    CardDefinition {
        enters_with_counters: Some((CounterType::PlusOnePlusOne, Value::CastSpellManaSpent)),
        activated_abilities: vec![ActivatedAbility {
            remove_counter_cost: Some((CounterType::PlusOnePlusOne, 1)),
            ..act(cost(&[generic(2)]), grow(tgt(R::Creature), 1))
        }],
        ..legend(creature("The Spike Cactus", cost(&[generic(1), g(), g()]), vec![C::Spike], 0, 0))
    }
}

/// The Master of Cuisine — {R}{G}{W} 3/3. Attacks: a Food. A Food sacrificed: haste and trample, a scry, or a creature tapped.
pub fn the_master_of_cuisine() -> CardDefinition {
    let gelato = seq(vec![grant_eot(tgt(R::Creature), Keyword::Haste), grant_eot(Selector::Target(0), Keyword::Trample)]);
    let pasta = Effect::Scry { who: PlayerRef::You, amount: n(1) };
    let pizza = Effect::Tap { what: tgt(R::Creature) };
    CardDefinition {
        triggered_abilities: vec![
            on_attack(mint(n(1), food_token())),
            filtered(
                on(EventKind::PermanentSacrificed, EventScope::YourControl, Effect::ChooseMode(vec![gelato, pasta, pizza])),
                subject(R::HasArtifactSubtype(ArtifactSubtype::Food)),
            ),
        ],
        ..legend(creature("The Master of Cuisine", cost(&[r(), g(), w()]), vec![C::Human, C::Chef], 3, 3))
    }
}

/// Segante, Doing Crimes — {2}{B}{G} 3/3. {X}{B}{G}, as a sorcery: an opponent's creature gets -X/-X and one of yours +X/+X. Your
/// end step: a target player gains the life your opponents lost this turn; a card if it wasn't you.
pub fn segante_doing_crimes() -> CardDefinition {
    let minus = || Value::Times(arc(n(-1)), arc(Value::XFromCost));
    let crime = seq(vec![
        pump_by(tgt(theirs(R::Creature)), minus(), minus()),
        pump_by(Selector::TargetFiltered { slot: 1, filter: yours(R::Creature).and(R::OtherThanTargetSlot(0)) }, Value::XFromCost, Value::XFromCost),
    ]);
    let lost = || Value::LifeLostThisTurn(PlayerRef::EachOpponent);
    let share = seq(vec![
        Effect::GainLife { who: tgt(R::Player), amount: lost() },
        when(
            both(Predicate::ValueAtLeast(lost(), n(1)), not(Predicate::SamePlayer(PlayerRef::Target(0), PlayerRef::You))),
            draw(1),
        ),
    ]);
    CardDefinition {
        activated_abilities: vec![ActivatedAbility { sorcery_speed: true, ..act(cost(&[x(), b(), g()]), crime) }],
        triggered_abilities: vec![end_step(share)],
        ..legend(creature("Segante, Doing Crimes", cost(&[generic(2), b(), g()]), vec![C::Human, C::Wizard], 3, 3))
    }
}

/// Deb Thomas — {3}{R}, loyalty 3, one more for each Employee that joins you. +1: a 1/1 Employee. -X: Employees and Dogs get +X/+0.
pub fn deb_thomas() -> CardDefinition {
    let staff = || kind(C::Employee);
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        base_loyalty: 3,
        triggered_abilities: vec![enters_yours(staff(), put(Selector::This, CounterType::Loyalty, 1))],
        loyalty_abilities: vec![
            LoyaltyAbility {
                loyalty_cost: 1,
                effect: mint(n(1), token("Employee", 1, 1, vec![Color::Red], vec![C::Employee])),
                x_cost: false,
                condition: None,
            },
            LoyaltyAbility {
                loyalty_cost: 0,
                effect: pump_by(each(yours(R::Creature.and(staff().or(kind(C::Dog))))), Value::XFromCost, n(0)),
                x_cost: true,
                condition: None,
            },
        ],
        ..card("Deb Thomas", cost(&[generic(3), r()]), CardType::Planeswalker, Effect::Noop)
    }
}

/// Item Crate — {2}. {1}, {T}, sacrifice: a tapped Banana, Shell, Star or Best Shell at random.
pub fn item_crate() -> CardDefinition {
    let item = |name: &str, effects: Vec<Effect>| {
        mint(
            n(1),
            TokenDefinition {
                name: name.into(),
                card_types: vec![CardType::Artifact],
                tapped: true,
                activated_abilities: effects.into_iter().map(|e| eat(ManaCost::default(), e)).collect(),
                ..Default::default()
            },
        )
    };
    let banana = [Color::Red, Color::Green].map(|c| seq(vec![mana_of(vec![c]), gain(2)])).to_vec();
    let star = seq(vec![grant_eot(tgt(R::Creature), Keyword::Deathtouch), grant_eot(Selector::Target(0), Keyword::Indestructible)]);
    let items = Effect::ChooseModeAtRandom(vec![
        item("Banana", banana),
        item("Shell", vec![dmg(shortcut::target_any(), n(2))]),
        item("Star", vec![star]),
        item("Best Shell", vec![destroy(tgt(R::Creature.and(R::HasGreatestPowerAmongAllCreatures)))]),
    ]);
    CardDefinition { activated_abilities: vec![eat(cost(&[generic(1)]), items)], ..artifact("Item Crate", cost(&[generic(2)])) }
}

/// Bone Rattler — {3}{B}{B} 4/4. Into your graveyard from anywhere: exile it, and four Reassembling Skeletons take its place.
pub fn bone_rattler() -> CardDefinition {
    let rattle = when(Predicate::EntityMatches { what: Selector::This, filter: R::InGraveyard }, seq(vec![
        Effect::Exile { what: Selector::This },
        Effect::ReflexiveTrigger { body: Box::new(super::alchemy_kit::conjure_n("Reassembling Skeleton", 4, ZoneDest::Graveyard)) },
    ]));
    CardDefinition {
        triggered_abilities: vec![on_self(EventKind::PutIntoGraveyard, rattle)],
        ..creature("Bone Rattler", cost(&[generic(3), b(), b()]), vec![C::Skeleton], 4, 4)
    }
}

/// The Cobra King — {4}{G}{U} 5/2. Each upkeep: a Cobra Coil; when you do, with five Snakes and Serpents, one of them fights an
/// opponent's creature or all of them grow.
pub fn the_cobra_king() -> CardDefinition {
    let brood = || yours(R::Creature.and(kind(C::Snake).or(kind(C::Serpent))));
    let first = Effect::Fight {
        attacker: tgt(brood()),
        defender: Selector::TargetFiltered { slot: 1, filter: theirs(R::Creature) },
    };
    let hard = grow(each(brood()), 1);
    let strike = Effect::ReflexiveTrigger { body: Box::new(Effect::ChooseMode(vec![first, hard])) };
    let coil = seq(vec![
        mint(n(1), token("Cobra Coil", 1, 1, vec![Color::Blue], vec![C::Serpent])),
        when(control_n(R::Creature.and(kind(C::Snake).or(kind(C::Serpent))), 5), strike),
    ]);
    CardDefinition {
        triggered_abilities: vec![on(EventKind::StepBegins(TurnStep::Upkeep), EventScope::AnyPlayer, coil)],
        ..legend(creature("The Cobra King", cost(&[generic(4), g(), u()]), vec![C::Snake, C::Hawk, C::Warrior], 5, 2))
    }
}

/// Save Point — {1}{W}. Enters: draw. Sacrifice it before combat damage: everyone out of combat, attackers awake, and another combat.
pub fn save_point() -> CardDefinition {
    let reload = seq(vec![
        Effect::RemoveFromCombat { what: each(R::Creature) },
        untap(each(R::Creature.and(R::AttackedThisTurn))),
        Effect::AdditionalCombatPhase { count: n(1) },
    ]);
    CardDefinition {
        triggered_abilities: vec![etb(draw(1))],
        activated_abilities: vec![only_if(
            shortcut::cast_in_steps(&[TurnStep::BeginCombat, TurnStep::DeclareAttackers, TurnStep::DeclareBlockers]),
            sac_act(ManaCost::default(), reload),
        )],
        ..enchantment("Save Point", cost(&[generic(1), w()]))
    }
}

/// Dialogue Tree — {U} Sorcery. Scry 1; when you do, draw a card, or have this back at the next end step.
pub fn dialogue_tree() -> CardDefinition {
    let again = seq(vec![
        Effect::Exile { what: Selector::This },
        Effect::AtNextEndStep { body: Box::new(Effect::Move { what: Selector::This, to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) }) },
    ]);
    sorcery(
        "Dialogue Tree",
        cost(&[u()]),
        seq(vec![
            Effect::Scry { who: PlayerRef::You, amount: n(1) },
            Effect::ReflexiveTrigger { body: Box::new(Effect::ChooseMode(vec![draw(1), again])) },
        ]),
    )
}

/// Chatzuk, Mighty Guitarist — {1}{G}{W} 2/2 bander. Your banding creatures cost {2} less; a band of yours attacks with +1/+1 for
/// each creature in it.
pub fn chatzuk_mighty_guitarist() -> CardDefinition {
    let it = || Selector::TriggerSource;
    let size = || Value::Sum(vec![n(1), Value::count(Selector::BandedWith(arc(it())))]);
    let chorus = Effect::ForEach {
        selector: each(yours(R::Creature.and(R::IsAttacking))),
        body: Box::new(when(Predicate::SelectorExists(Selector::BandedWith(arc(it()))), pump_by(it(), size(), size()))),
    };
    CardDefinition {
        keywords: vec![Keyword::Banding],
        static_abilities: vec![stat(
            "Creature spells you cast with banding cost {2} less to cast.",
            StaticEffect::CostReduction { filter: R::Creature.and(R::HasKeyword(Keyword::Banding)), amount: 2 },
        )],
        triggered_abilities: vec![on(EventKind::YouAttack, EventScope::YourControl, chorus)],
        ..legend(creature("Chatzuk, Mighty Guitarist", cost(&[generic(1), g(), w()]), vec![C::Human, C::Bard], 2, 2))
    }
}

/// Largepox — {B}{B}{B}{B} Sorcery. Twelve small losses, each one everybody's before the next.
pub fn largepox() -> CardDefinition {
    let all = |body| Effect::EachPlayerDoes { who: PlayerRef::EachPlayer, body: Box::new(body) };
    let sac = |t| all(Effect::Sacrifice { who: Selector::You, count: n(1), filter: R::HasCardType(t) });
    let mut steps = vec![all(discards(Selector::You, 1, false)), all(lose(Selector::You, 1))];
    steps.extend(
        [CardType::Artifact, CardType::Creature, CardType::Enchantment, CardType::Land, CardType::Planeswalker, CardType::Kindred].map(sac),
    );
    steps.extend([
        all(Effect::ExileFromGraveyard { who: PlayerRef::You, count: n(1), filter: R::Any }),
        all(Effect::Mill { who: Selector::You, amount: n(1) }),
        all(Effect::RemoveAnyCounterFromAmongThen { filter: yours(R::Permanent), then: Box::new(Effect::Noop) }),
        Effect::AddPoison { who: player(PlayerRef::EachPlayer), amount: n(1) },
    ]);
    sorcery("Largepox", cost(&[b(), b(), b(), b()]), seq(steps))
}

/// Truth or Dare — {1}{U}{U} Sorcery. A target opponent plays with their hand revealed from here on, or mills all but ten cards.
pub fn truth_or_dare() -> CardDefinition {
    // Each half runs as the player who chose it.
    let truth = Effect::CreateEmblem {
        who: PlayerRef::You,
        name: "Truth".into(),
        triggered: vec![],
        statics: vec![stat("You play with your hand revealed.", StaticEffect::ControllerPlaysWithHandRevealed)],
    };
    let most = Value::NonNeg(arc(Value::Diff(arc(Value::LibrarySizeOf(PlayerRef::You)), arc(n(10)))));
    let dare = Effect::Mill { who: Selector::You, amount: most };
    sorcery(
        "Truth or Dare",
        cost(&[generic(1), u(), u()]),
        target_player(
            R::OpponentPlayer,
            Effect::PlayerChoosesOne {
                who: PlayerRef::Target(0),
                options: vec![VoteOption::new("Truth", truth), VoteOption::new("Dare", dare)],
            },
        ),
    )
}

/// Norin and Feldon — {1}{R} 2/2. {2}{R}, {T}, as a sorcery: a hasty artifact token of a creature card in your graveyard, gone the
/// moment anyone casts a spell or attacks.
pub fn norin_and_feldon() -> CardDefinition {
    let revive = Effect::CreateTokenCopyOf {
        who: PlayerRef::You,
        count: n(1),
        source: tgt(R::Creature.from_your_graveyard()),
        extra_creature_types: vec![],
        extra_card_types: vec![CardType::Artifact],
        override_pt: None,
        override_colors: None,
        enters_tapped: false,
        non_legendary: false,
        legendary: false,
        extra_keywords: vec![Keyword::Haste],
        no_mana_cost: false,
        enters_with_counters: None,
        remove_keywords: vec![],
    };
    let flee = |kind| on(kind, EventScope::AnyPlayer, Effect::Exile { what: Selector::This });
    let skittish = Effect::StampTokenCopyExceptions {
        artifact_subtypes: vec![],
        activated: vec![],
        triggered: vec![flee(EventKind::SpellCast), flee(EventKind::Attacks)],
    };
    CardDefinition {
        activated_abilities: vec![ActivatedAbility { sorcery_speed: true, ..tap_act(cost(&[generic(2), r()]), seq(vec![revive, skittish])) }],
        ..legend(creature("Norin and Feldon", cost(&[generic(1), r()]), vec![C::Human, C::Warrior, C::Artificer], 2, 2))
    }
}

/// Rideable Mantis — {2}{W} 3/3, saddle 1. Attacks: flying if a blue creature saddled it this turn, trample if a red one, awake if
/// a white one.
pub fn rideable_mantis() -> CardDefinition {
    let ridden = |c| {
        Predicate::SelectorExists(Selector::MatchingAmong { inner: arc(Selector::CreaturesThatSaddledSource), filter: color(c) })
    };
    CardDefinition {
        keywords: vec![Keyword::Saddle(1)],
        triggered_abilities: vec![on_attack(seq(vec![
            when(ridden(Color::Blue), grant_eot(Selector::This, Keyword::Flying)),
            when(ridden(Color::Red), grant_eot(Selector::This, Keyword::Trample)),
            when(ridden(Color::White), untap(Selector::This)),
        ]))],
        ..creature("Rideable Mantis", cost(&[generic(2), w()]), vec![C::Insect, C::Mount], 3, 3)
    }
}
