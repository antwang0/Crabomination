//! The Unknown Event's playtest cards (Scryfall `unk`), whose text the ordinary
//! rules carry: "The …" legends. Tests in `tests/recent_b/unknown_event.rs`.

use super::alchemy_kit::{begin_combat, instant_or_sorcery, legend, on_combat_damage};
use super::cmdr_kit::{
    act, arc, color, control, creature, dmg, each, filtered, gain, gain_by, grant_eot, grow, how_many, kind,
    lose, mint, n, named, on, on_self, seq, stat, subject, tap_act, tgt, token, when, you_cast, yours,
};
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EnterMode, EquipBonus, EventKind,
    EventScope, Keyword, LandType, PlaneswalkerSubtype, Predicate, SelectionRequirement as R, Subtypes, Supertype, TokenDefinition,
};
use crate::effect::shortcut::{self, etb, on_attack};
use crate::effect::{
    AttackingTokenCleanup, Conjure, Conjured, Duration, Effect, LibraryPosition, PlayerRef, Selector, StaticEffect,
    Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w};
use crate::sets::{tap_add_any_color, tap_add_colorless};
use crabomination_base::tokens::food_token;

pub(super) const READY_TO_RUN: &str = "Ready to run";
const KING_AND_QUEEN: &str = "King and Queen";

/// "Create a token that's a copy of one of the following, chosen at random."
pub(super) fn random_token(names: &[&str]) -> Effect {
    Effect::TokenOfRandomCard { filter: one_of(names) }
}

/// "Whenever this enters or attacks, …"
pub(super) fn enters_or_attacks(effect: Effect) -> Vec<crate::card::TriggeredAbility> {
    vec![etb(effect.clone()), on_attack(effect)]
}

/// Those tokens join the fight, tapped.
fn into_the_fray() -> Effect {
    let made = || Selector::LastCreatedTokens;
    seq(vec![
        Effect::Tap { what: made() },
        Effect::JoinCombatAttackingChosen { what: made(), cleanup: AttackingTokenCleanup::None },
    ])
}

pub(super) fn lord(description: &'static str, filter: R, power: i32, toughness: i32, keywords: Vec<Keyword>) -> crate::card::StaticAbility {
    stat(
        description,
        StaticEffect::AnthemForFilter {
            filter,
            power,
            toughness,
            keywords,
            opponents: false,
            all_players: false,
            only_your_turn: false,
            scale_by_counters_on_self: None,
        },
    )
}

pub(super) fn equipment_token(name: &str, equip: ManaCost, bonus: EquipBonus) -> TokenDefinition {
    TokenDefinition {
        name: name.into(),
        card_types: vec![CardType::Artifact],
        subtypes: Subtypes { artifact_subtypes: vec![ArtifactSubtype::Equipment], ..Default::default() },
        keywords: vec![Keyword::Equip(equip)],
        equipped_bonus: Some(bonus),
        ..Default::default()
    }
}

/// The Swamp Kitten — {3}{B} 2/2. Land creatures and menaces you control get +1/+1; each combat wakes a Swamp.
pub fn the_swamp_kitten() -> CardDefinition {
    let swamp = || tgt(yours(R::HasLandType(LandType::Swamp)));
    let wake = seq(vec![
        Effect::BecomeCreature {
            what: swamp(),
            power: n(0),
            toughness: n(0),
            creature_types: vec![],
            keywords: vec![Keyword::Menace],
            duration: Duration::Permanent,
        },
        Effect::BecomeColor { what: Selector::Target(0), colors: vec![Color::Black], duration: Duration::Permanent, additive: false },
        grow(Selector::Target(0), 1),
    ]);
    legend(CardDefinition {
        static_abilities: vec![lord(
            "Land creatures and/or creatures you control with menace get +1/+1.",
            R::Creature.and(R::Land.or(R::HasKeyword(Keyword::Menace))),
            1,
            1,
            vec![],
        )],
        triggered_abilities: vec![begin_combat(wake)],
        ..creature("The Swamp Kitten", cost(&[generic(3), b()]), vec![C::Cat], 2, 2)
    })
}

/// The Queen of Wolves — {3}{R}{G} 5/5. Wolves' and Werewolves' lord. Attacks: a random Wolf creature joins in.
pub fn the_queen_of_wolves() -> CardDefinition {
    let pack = seq(vec![Effect::TokenOfRandomCard { filter: R::Creature.and(kind(C::Wolf)) }, into_the_fray()]);
    legend(CardDefinition {
        keywords: vec![Keyword::PartnerLabel(KING_AND_QUEEN.into())],
        static_abilities: vec![lord(
            "Other Wolves and Werewolves you control get +1/+1.",
            R::Creature.and(kind(C::Wolf).or(kind(C::Werewolf))).and(R::OtherThanSource),
            1,
            1,
            vec![],
        )],
        triggered_abilities: vec![on_attack(pack)],
        ..creature("The Queen of Wolves", cost(&[generic(3), r(), g()]), vec![C::Wolf, C::Noble], 5, 5)
    })
}

/// The King of Grixis — {3}{U}{B}{R} 7/7. Attackers have deathtouch. A hit costs one of the hitters for a free Grixis spell,
/// from hand or at random.
pub fn the_king_of_grixis() -> CardDefinition {
    let grixis = || {
        [Color::Blue, Color::Black, Color::Red]
            .into_iter()
            .map(color)
            .fold(R::ColorCount(3).and(R::Nonland), |all, c| all.and(c))
    };
    let mut hit = filtered(
        on(
            EventKind::DealsCombatDamageToPlayer,
            EventScope::YourControl,
            // The batch wraps the whole body: combat fills only an outermost one.
            Effect::OverTriggerBatch {
                ids: vec![],
                body: Box::new(seq(vec![
                    shortcut::choose_one_then(
                        Selector::TriggerBatch,
                        PlayerRef::You,
                        Effect::SacrificeSelected { what: shortcut::chosen_one() },
                    ),
                    Effect::MayCastFromHandFreeMatching {
                        filter: grixis(),
                        max_mv: n(99),
                        else_: Box::new(Effect::CastRandomCopyFree { filter: grixis() }),
                    },
                ])),
            },
        ),
        subject(R::Creature.and(R::OtherThanSource)),
    );
    hit.event.once_per_batch = true;
    legend(CardDefinition {
        keywords: vec![Keyword::PartnerLabel(KING_AND_QUEEN.into())],
        static_abilities: vec![stat(
            "Attacking creatures you control have deathtouch.",
            StaticEffect::GrantKeyword { applies_to: each(yours(R::Creature).and(R::IsAttacking)), keyword: Keyword::Deathtouch },
        )],
        triggered_abilities: vec![hit],
        ..creature("The King of Grixis", cost(&[generic(3), u(), b(), r()]), vec![C::Human, C::Noble], 7, 7)
    })
}

/// The Karfell Rocker — {2}{U} 2/3. A LOUD spell (mana value 5 or more, or three words in its name) draws.
pub fn the_karfell_rocker() -> CardDefinition {
    legend(CardDefinition {
        triggered_abilities: vec![you_cast(R::ManaValueAtLeast(5).or(R::NameWordsAtLeast(3)), draw(1))],
        ..creature("The Karfell Rocker", cost(&[generic(2), u()]), vec![C::Human, C::Bard], 2, 3)
    })
}

/// The Ice Dancer — {R}{W}{U} 2/2. {2}, {Q}: flying. A hit makes a Gold, then draws, gains and burns by your artifact tokens.
pub fn the_ice_dancer() -> CardDefinition {
    let tokens = || how_many(yours(R::Artifact).and(R::IsToken));
    let score = seq(vec![
        mint(n(1), gold_token()),
        Effect::WithX {
            x: tokens(),
            body: Box::new(seq(vec![draw_by(Value::XFromCost), gain_by(Value::XFromCost), dmg(opponents(), Value::XFromCost)])),
        },
    ]);
    legend(CardDefinition {
        activated_abilities: vec![super::cmdr_kit::untap_act(cost(&[generic(2)]), grant_eot(Selector::This, Keyword::Flying))],
        triggered_abilities: vec![on_combat_damage(score)],
        ..creature("The Ice Dancer", cost(&[r(), w(), u()]), vec![C::Human, C::Athlete], 2, 2)
    })
}

/// "Gold" — an artifact with "Sacrifice this token: Add one mana of any color."
pub(super) fn gold_token() -> TokenDefinition {
    TokenDefinition {
        name: "Gold".into(),
        card_types: vec![CardType::Artifact],
        activated_abilities: vec![ActivatedAbility { tap_cost: false, sac_cost: true, ..tap_add_any_color() }],
        ..Default::default()
    }
}

/// The Mox Painter — {1}{G}{U} 1/4. {1}, {T}: a random Mox you lack. {W}{U}{B}{R}{G}: untap it.
pub fn the_mox_painter() -> CardDefinition {
    let moxen = [
        "Mox Amber",
        "Chrome Mox",
        "Mox Diamond",
        "Mox Emerald",
        "Mox Jet",
        "Mox Opal",
        "Mox Pearl",
        "Mox Ruby",
        "Mox Sapphire",
        "Mox Tantalite",
    ];
    let lotus = TokenDefinition {
        name: "Mox Lotus".into(),
        card_types: vec![CardType::Artifact],
        // {T}: Add {∞}; as much as any cost here asks for.
        activated_abilities: vec![tap_act(cost(&[]), add(crate::effect::ManaPayload::Colorless(n(1_000))))],
        ..Default::default()
    };
    let paint = seq(vec![
        Effect::TokenOfRandomCard { filter: one_of(&moxen).and(R::NameNotSharedWithYourPermanents) },
        when(Predicate::All(moxen.iter().map(|m| control(named(m))).collect()), mint(n(1), lotus)),
    ]);
    legend(CardDefinition {
        activated_abilities: vec![
            tap_act(cost(&[generic(1)]), paint),
            act(cost(&[w(), u(), b(), r(), g()]), Effect::Untap { what: Selector::This, up_to: None }),
        ],
        ..creature("The Mox Painter", cost(&[generic(1), g(), u()]), vec![C::Human, C::Artist], 1, 4)
    })
}

/// The Covert Blue Mage — {2}{U} 1/1. Brings the Covert Sunglasses. As your commander, no deck is too big.
pub fn the_covert_blue_mage() -> CardDefinition {
    let shades = equipment_token(
        "Covert Sunglasses",
        cost(&[generic(2), crate::mana::hybrid(Color::White, Color::Blue)]),
        EquipBonus { keywords: vec![Keyword::Unblockable], ..Default::default() },
    );
    legend(CardDefinition {
        static_abilities: vec![stat(
            "If The Covert Blue Mage is your commander, your starting deck can contain any number of cards.",
            StaticEffect::RulebreakerNoMaxDeckSize,
        )],
        triggered_abilities: vec![etb(mint(n(1), shades))],
        ..creature("The Covert Blue Mage", cost(&[generic(2), u()]), vec![C::Human, C::Rogue], 1, 1)
    })
}

/// The Caffeinated Runner — {1}{R}{W} 3/2. A Food as it enters or attacks. Eat one: haste, and it untaps the next time it taps.
pub fn the_caffeinated_runner() -> CardDefinition {
    let mut once = on_self(EventKind::Tapped, Effect::Untap { what: Selector::This, up_to: None });
    once.event.once_per_turn = true;
    let jolt = seq(vec![
        grant_eot(tgt(R::Creature), Keyword::Haste),
        Effect::GrantTriggeredAbility { what: Selector::Target(0), trigger: Box::new(once), duration: Duration::EndOfTurn },
    ]);
    legend(CardDefinition {
        keywords: vec![Keyword::PartnerLabel(READY_TO_RUN.into())],
        triggered_abilities: enters_or_attacks(mint(n(1), food_token())),
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::HasArtifactSubtype(ArtifactSubtype::Food), 1)),
            ..act(cost(&[]), jolt)
        }],
        ..creature("The Caffeinated Runner", cost(&[generic(1), r(), w()]), vec![C::Elemental, C::Gamer], 3, 2)
    })
}

/// The Bus Runner — {1}{B}{G}{U} 3/4. Brings the bus: a 4/4 Desert Vehicle land with eight hour counters. Each time it or one of
/// your Gamers taps an hour goes; at the last, a drain for 1 and eight more.
pub fn the_bus_runner() -> CardDefinition {
    let hour = CounterType::Hour;
    let mut tick = on(
        EventKind::Tapped,
        EventScope::YourControl,
        seq(vec![
            Effect::RemoveCounter { what: Selector::This, kind: hour, amount: n(1) },
            when(
                Predicate::ValueAtMost(super::cmdr_kit::counters_on(Selector::This, hour), n(0)),
                seq(vec![lose(opponents(), 1), gain(1), super::cmdr_kit::put(Selector::This, hour, 8)]),
            ),
        ]),
    );
    tick.event = tick.event.with_filter(Predicate::Any(vec![Predicate::TriggerSourceIsSelf, subject(kind(C::Gamer))]));
    let bus = TokenDefinition {
        name: "Desert Vehicle".into(),
        power: 4,
        toughness: 4,
        card_types: vec![CardType::Artifact, CardType::Land],
        subtypes: Subtypes {
            land_types: vec![LandType::Desert],
            artifact_subtypes: vec![ArtifactSubtype::Vehicle],
            ..Default::default()
        },
        keywords: vec![Keyword::Crew(2)],
        activated_abilities: vec![tap_add_colorless()],
        triggered_abilities: vec![tick],
        ..Default::default()
    };
    legend(CardDefinition {
        keywords: vec![Keyword::PartnerLabel(READY_TO_RUN.into())],
        triggered_abilities: vec![etb(seq(vec![mint(n(1), bus), super::cmdr_kit::put(Selector::LastCreatedToken, hour, 8)]))],
        ..creature("The Bus Runner", cost(&[generic(1), b(), g(), u()]), vec![C::Human, C::Gamer], 3, 4)
    })
}

/// The Wise Sable — {4}{R}{G}{W} 5/5. Judge Call! A token of one of six rules headaches at random.
pub fn the_wise_sable() -> CardDefinition {
    let calls = ["Blood Moon", "Enraging Licid", "Humility", "Life and Limb", "Opalescence", "Yavimaya, Cradle of Growth"];
    legend(CardDefinition {
        triggered_abilities: vec![etb(random_token(&calls))],
        ..creature("The Wise Sable", cost(&[generic(4), r(), g(), w()]), vec![C::Elder, C::Sable, C::Judge], 5, 5)
    })
}

/// The Marvelous Scientist — {1}{U}{R} 2/2. As it enters, cosplay (it takes the size of your creature and planeswalker spells) or
/// science (2 damage to each opponent an instant or sorcery).
pub fn the_marvelous_scientist() -> CardDefinition {
    let mv = || Value::ManaValueOf(arc(Selector::TriggerSource));
    let dress_up = Effect::SetBasePT { what: Selector::This, power: mv(), toughness: mv(), duration: Duration::EndOfTurn };
    let mode = |label: &'static str, t| EnterMode { label: label.into(), triggered_abilities: vec![t], ..Default::default() };
    legend(CardDefinition {
        enter_modes: Some(vec![
            mode("Cosplay", you_cast(R::Creature.or(R::Planeswalker), dress_up)),
            mode("Science", you_cast(instant_or_sorcery(), dmg(opponents(), n(2)))),
        ]),
        ..creature("The Marvelous Scientist", cost(&[generic(1), u(), r()]), vec![C::Human, C::Wizard], 2, 2)
    })
}

/// The Keeper of the Yellow Hat — {W}{U} 1/1, not before your eighth turn. Brings the Yellow Hat: +4/+4 and lifelink, equip {2}.
pub fn the_keeper_of_the_yellow_hat() -> CardDefinition {
    let hat = TokenDefinition {
        supertypes: vec![Supertype::Legendary],
        ..equipment_token(
            "Yellow Hat",
            cost(&[generic(2)]),
            EquipBonus { power: 4, toughness: 4, keywords: vec![Keyword::Lifelink], ..Default::default() },
        )
    };
    legend(CardDefinition {
        cast_condition: Some(Predicate::ValueAtLeast(Value::TurnsBegunBy(PlayerRef::You), n(8))),
        triggered_abilities: vec![etb(mint(n(1), hat))],
        ..creature("The Keeper of the Yellow Hat", cost(&[w(), u()]), vec![C::Human, C::Wizard], 1, 1)
    })
}

/// The Joiner of Cats — {2}{R}{W} 3/4. Attacks: a Cat from the top six joins in, or else a Lurrus does.
pub fn the_joiner_of_cats() -> CardDefinition {
    let join = |what: Selector| {
        seq(vec![
            Effect::Tap { what: what.clone() },
            Effect::JoinCombatAttackingChosen { what, cleanup: AttackingTokenCleanup::None },
        ])
    };
    let dig = Effect::LookPickToHand(Box::new(crate::effect::LookPick {
        who: PlayerRef::You,
        count: n(6),
        pick_filter: Some(R::Creature.and(kind(C::Cat))),
        to_battlefield: true,
        optional: true,
        rest_bottom_random: true,
        then_if_picked: Some(Box::new(join(Selector::LastMoved))),
        then_if_not_picked: Some(Box::new(seq(vec![random_token(&["Lurrus of the Dream-Den"]), into_the_fray()]))),
        ..Default::default()
    }));
    legend(CardDefinition {
        triggered_abilities: vec![on_attack(dig)],
        ..creature("The Joiner of Cats", cost(&[generic(2), r(), w()]), vec![C::Human, C::Warrior], 3, 4)
    })
}

/// The Disciple of Vess — {2}{B}{B} 2/2. Attacks: a planeswalker from your hand, or a random Liliana.
pub fn the_disciple_of_vess() -> CardDefinition {
    let call = seq(vec![
        Effect::ClearLastMoved,
        Effect::PutFromHandOntoBattlefield {
            who: PlayerRef::You,
            filter: R::Planeswalker,
            count: n(1),
            tapped: false,
            haste: false,
            sacrifice_eot: false,
            return_eot: false,
            then: None,
        },
        Effect::If {
            cond: Predicate::EntityMatchesAny { what: Selector::LastMoved, filter: R::OnBattlefield },
            then: Box::new(Effect::Noop),
            else_: Box::new(Effect::TokenOfRandomCard {
                filter: R::Planeswalker.and(R::HasPlaneswalkerType(PlaneswalkerSubtype::Liliana)),
            }),
        },
    ]);
    legend(CardDefinition {
        triggered_abilities: vec![on_attack(call)],
        ..creature("The Disciple of Vess", cost(&[generic(2), b(), b()]), vec![C::Human, C::Cleric], 2, 2)
    })
}

/// The Scholar of Seas — {1}{W}{U}{G} 2/2, lord of Merfolk. Brings one of six Merfolk at random.
pub fn the_scholar_of_seas() -> CardDefinition {
    let school = [
        "Judge of Currents",
        "Merrow Reejerey",
        "Lord of Atlantis",
        "Merfolk Sovereign",
        "Sygg, River Guide",
        "Kumena, Tyrant of Orazca",
    ];
    legend(CardDefinition {
        static_abilities: vec![lord(
            "Other Merfolk you control get +1/+1.",
            R::Creature.and(kind(C::Merfolk)).and(R::OtherThanSource),
            1,
            1,
            vec![],
        )],
        triggered_abilities: vec![etb(random_token(&school))],
        ..creature("The Scholar of Seas", cost(&[generic(1), w(), u(), g()]), vec![C::Merfolk, C::Advisor], 2, 2)
    })
}

/// The Urza Finder — {2}{W}{U} 0/0, +1/+1 for each Urza you control by name. Enters or attacks: a free copy of a random Urza.
pub fn the_urza_finder() -> CardDefinition {
    let urza = || R::NameContains("Urza".into());
    let size = || Value::DistinctNamesControlledMatching(urza());
    legend(CardDefinition {
        static_abilities: vec![stat(
            "Gets +1/+1 for each different card name with \"Urza\" in it among permanents you control.",
            StaticEffect::PumpSelfByValue { amount: size(), per_power: 1, per_toughness: 1 },
        )],
        triggered_abilities: enters_or_attacks(Effect::CastRandomCopyFree { filter: urza().and(R::Nonland) }),
        ..creature("The Urza Finder", cost(&[generic(2), w(), u()]), vec![C::Human, C::Artificer], 0, 0)
    })
}

/// The Water Maro — {1}{W}{U}{G}, as big as your tokens and Maros. Cast it and a nonlegendary twin comes first.
pub fn the_water_maro() -> CardDefinition {
    let size = || how_many(yours(R::Permanent).and(R::IsToken.or(R::NameContains("Maro".into()))));
    legend(CardDefinition {
        static_abilities: vec![stat(
            "The Water Maro's power and toughness are each equal to the number of permanents you control that are tokens and/or have the word \"Maro\" in the name.",
            StaticEffect::SelfBasePtFromValue { power: size(), toughness: size() },
        )],
        triggered_abilities: vec![shortcut::on_cast(plain_copy(Selector::This, true))],
        ..creature("The Water Maro", cost(&[generic(1), w(), u(), g()]), vec![C::Elemental], 0, 0)
    })
}

/// "Create a token that's a copy of [source]", nonlegendary if asked.
pub(super) fn plain_copy(source: Selector, non_legendary: bool) -> Effect {
    Effect::CreateTokenCopyOf {
        who: PlayerRef::You,
        count: n(1),
        source,
        extra_creature_types: vec![],
        extra_card_types: vec![],
        override_pt: None,
        override_colors: None,
        enters_tapped: false,
        non_legendary,
        legendary: false,
        extra_keywords: vec![],
        no_mana_cost: false,
        enters_with_counters: None,
        remove_keywords: vec![],
    }
}

/// The Value Knight — {3}{U} 1/1, a +1/+1 counter a card drawn. Brings Syr Acha, a Food Knight who doubles a turn's draws.
pub fn the_value_knight() -> CardDefinition {
    let value = Effect::StaticsThisTurn {
        statics: vec![stat("If you would draw a card, draw two cards instead.", StaticEffect::ControllerDrawsDoubled)],
    };
    let mut acha = token("Syr Acha", 1, 1, vec![Color::Red], vec![C::Knight]);
    acha.supertypes = vec![Supertype::Legendary];
    acha.card_types.insert(0, CardType::Artifact);
    acha.subtypes.artifact_subtypes = vec![ArtifactSubtype::Food];
    acha.activated_abilities = vec![eat(cost(&[generic(2)]), seq(vec![gain(3), value]))];
    legend(CardDefinition {
        triggered_abilities: vec![etb(mint(n(1), acha)), on(EventKind::CardDrawn, EventScope::YourControl, grow(Selector::This, 1))],
        ..creature("The Value Knight", cost(&[generic(3), u()]), vec![C::Human, C::Knight], 1, 1)
    })
}

/// The Magic Bandit — {3}{B} 3/2. Steals the top card it hits for; what you cast or play and don't own, you copy.
pub fn the_magic_bandit() -> CardDefinition {
    let steal = Effect::LookTopExileOneMayPlay {
        count: n(1),
        who: PlayerRef::TriggerEventPlayer,
        grant: crate::effect::LookExileGrant::AnyTypeWhileExiled,
    };
    let mut spell = you_cast(R::Any, Effect::CopySpellMayChooseTargets { what: Selector::TriggerSource, count: n(1) });
    spell.event = spell.event.with_filter(Predicate::CastSpellNotOwnedByYou);
    let land = filtered(
        on(EventKind::LandPlayed, EventScope::YourControl, plain_copy(Selector::TriggerSource, false)),
        both(shortcut::land_was_played(), subject(R::OwnedByYou.negate())),
    );
    legend(CardDefinition {
        triggered_abilities: vec![on_combat_damage(steal), spell, land],
        ..creature("The Magic Bandit", cost(&[generic(3), b()]), vec![C::Human, C::Rogue], 3, 2)
    })
}

/// The Gunky Runner — {5}{B} 5/5. Three Gunks into each opponent's library as it enters, or from the command zone at the first
/// upkeep; each life an opponent loses is one more.
pub fn the_gunky_runner() -> CardDefinition {
    let gunk = |who, count| Effect::Conjure(Box::new(Conjure {
        who,
        what: Conjured::Named(vec!["Gunk".into()]),
        count,
        to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Shuffled },
    }));
    let mut first = on(EventKind::StepBegins(TurnStep::Upkeep), EventScope::AnyPlayer, gunk(PlayerRef::EachOpponent, n(3)));
    first.event = first.event.command_zone_only().with_filter(Predicate::ValueEquals(Value::TurnNumber, n(1)));
    let bleed = on(EventKind::LifeLost, EventScope::OpponentControl, gunk(PlayerRef::TriggerEventPlayer, Value::TriggerEventAmount));
    legend(CardDefinition {
        keywords: vec![Keyword::PartnerLabel(READY_TO_RUN.into())],
        triggered_abilities: vec![etb(gunk(PlayerRef::EachOpponent, n(3))), first, bleed],
        ..creature("The Gunky Runner", cost(&[generic(5), b()]), vec![C::Slug, C::Gamer], 5, 5)
    })
}

/// The Unknown Wizard — {2}{W}{U}{B}{R}{G} 6/6. Eminence: your other playtest cards cost {1} less. Enters or attacks: a legendary
/// playtest card from the top ten.
pub fn the_unknown_wizard() -> CardDefinition {
    let dig = Effect::LookPickToHand(Box::new(crate::effect::LookPick {
        who: PlayerRef::You,
        count: n(10),
        pick_filter: Some(R::IsPlaytest.and(R::HasSupertype(Supertype::Legendary)).and(R::PermanentCard)),
        to_battlefield: true,
        optional: true,
        rest_bottom_random: true,
        ..Default::default()
    }));
    legend(CardDefinition {
        statics_in_command_zone: true,
        static_abilities: vec![stat(
            "As long as The Unknown Wizard is in the command zone or on the battlefield, other playtest cards you cast cost {1} less to cast.",
            StaticEffect::CostReduction { filter: R::IsPlaytest.and(R::OtherThanSource), amount: 1 },
        )],
        triggered_abilities: enters_or_attacks(dig),
        ..creature("The Unknown Wizard", cost(&[generic(2), w(), u(), b(), r(), g()]), vec![C::Human, C::Wizard], 6, 6)
    })
}
