//! More un-set cards that read names, or roll. Tests in `tests/recent_b/playtest_m.rs`.

use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    CardDefinition, CardType, CreatureType as C, EventKind, Keyword, Predicate, SelectionRequirement as R, StateTriggeredAbility,
    Supertype,
};
use crate::effect::shortcut::etb;
use crate::effect::{Duration, Effect, ManaPayload, PlayerRef, Selector, StaticEffect, StickerPut, Value};
use crate::mana::{Color, ManaCost, b, cost, g, generic, u, w, x};
use crate::sticker::StickerKinds;

/// Disemvowel — {3}{B}{B}. Destroy target creature; its controller loses 1 life for each unique vowel (Y too) in its name.
pub fn disemvowel() -> CardDefinition {
    let loss = Effect::LoseLife {
        who: player(PlayerRef::ControllerOf(arc(Selector::Target(0)))),
        amount: Value::UniqueVowelsInNameOf(arc(Selector::Target(0))),
    };
    sorcery("Disemvowel", cost(&[generic(3), b(), b()]), seq(vec![destroy(tgt(R::Creature)), loss]))
}

/// Busted! — {1}{U}. Counter target spell unless its controller pays {X}, X the words in the wordiest name among your permanents.
pub fn busted() -> CardDefinition {
    let toll = Effect::CounterUnlessPaid {
        what: tgt(R::IsSpellOnStack),
        mana_cost: ManaCost::default(),
        exile: false,
        extra_generic: Some(Value::MostWordsInNameAmong(arc(each(yours(R::Permanent))))),
        if_paid: None,
    };
    instant("Busted!", cost(&[generic(1), u()]), toll)
}

/// Angelic Harold — {1}{W}{U} 2/2 flier. Enters: a name sticker on a nonland permanent you own. Your creatures of three or more words
/// get +1/+1.
pub fn angelic_harold() -> CardDefinition {
    let sign = Effect::PutSticker(Box::new(StickerPut { kinds: StickerKinds::NAME, ..StickerPut::default() }));
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(sign)],
        static_abilities: vec![stat(
            "Each creature you control with three or more words in its name gets +1/+1.",
            StaticEffect::PumpPT { applies_to: each(yours(R::Creature.and(R::NameWordsAtLeast(3)))), power: 1, toughness: 1 },
        )],
        ..creature("Angelic Harold", cost(&[generic(1), w(), u()]), vec![C::Angel, C::Performer], 2, 2)
    }
}

/// Alpha Guard — {1}{G} 1/2. Enters: choose a letter. {T}: untap another target permanent whose name starts with it.
pub fn alpha_guard() -> CardDefinition {
    let mark = tgt(R::Permanent.and(R::NameBeginsWithChosenLetterOfSource).and(R::OtherThanSource));
    CardDefinition {
        triggered_abilities: vec![etb(Effect::ChooseLetterForSource)],
        activated_abilities: vec![tap_act(ManaCost::default(), untap(mark))],
        ..creature("Alpha Guard", cost(&[generic(1), g()]), vec![C::Elf, C::Employee], 1, 2)
    }
}

/// Earl of Squirrel — {4}{G}{G} 4/4. Damage it deals makes that many Squirrels; your creature tokens are Squirrels too; your other
/// Squirrels get +1/+1.
pub fn earl_of_squirrel() -> CardDefinition {
    let squirrels = mint(Value::TriggerEventAmount, token("Squirrel", 1, 1, vec![Color::Green], vec![C::Squirrel]));
    CardDefinition {
        triggered_abilities: vec![on_self(EventKind::DealsDamage, squirrels)],
        static_abilities: vec![
            stat(
                "Creature tokens you control are Squirrels in addition to their other creature types.",
                StaticEffect::AddCreatureTypeToMatching { applies_to: each(yours(R::Creature.and(R::IsToken))), creature_type: C::Squirrel },
            ),
            stat(
                "Other Squirrels you control get +1/+1.",
                StaticEffect::PumpPT { applies_to: each(yours(kind(C::Squirrel).and(R::OtherThanSource))), power: 1, toughness: 1 },
            ),
        ],
        ..creature("Earl of Squirrel", cost(&[generic(4), g(), g()]), vec![C::Squirrel, C::Noble, C::Advisor], 4, 4)
    }
}

/// Denied! — {U}. Name a card; target spell's controller reveals their hand, and that card in it counters the spell.
pub fn denied() -> CardDefinition {
    let them = || PlayerRef::ControllerOf(arc(Selector::Target(0)));
    let held = Value::count(Selector::CardsInZone { who: them(), zone: crate::card::Zone::Hand, filter: R::NamedBySource });
    let steps = vec![
        Effect::NameCard { what: Selector::This, restrict_to: None },
        Effect::RevealHand { who: them() },
        when(Predicate::ValueAtLeast(held, n(1)), Effect::CounterSpell { what: tgt(R::IsSpellOnStack) }),
    ];
    instant("Denied!", cost(&[u()]), seq(steps))
}

/// Bloodletter — {2}{B} 2/3. Three nonland permanents with one initial: sacrifice it, and it deals 2 to each creature and each player.
pub fn bloodletter() -> CardDefinition {
    let burst = seq(vec![dmg(each(R::Creature), n(2)), dmg(player(PlayerRef::EachPlayer), n(2))]);
    let spill = seq(vec![Effect::SacrificeSource, when(not(Predicate::SourceOnBattlefield), burst)]);
    CardDefinition {
        state_trigger: Some(StateTriggeredAbility { condition: Predicate::NonlandsShareAnInitial(3), effect: spill }),
        ..creature("Bloodletter", cost(&[generic(2), b()]), vec![C::Zombie], 2, 3)
    }
}

/// Urza's Science Fair Project — {6} 4/4. {2}: a die, and what it says until end of turn.
pub fn urzas_science_fair_project() -> CardDefinition {
    let it = || Selector::This;
    let lab = Effect::RollDie {
        sides: 6,
        count: n(1),
        modifier: n(0),
        reroll_at_most: 0,
        ignore_lowest: 0,
        results: vec![
            (0, 1, pump(it(), -2, -2)),
            (2, 2, Effect::PreventCombatDamageByTargetThisTurn { target: it() }),
            (3, 3, grant_eot(it(), Keyword::Vigilance)),
            (4, 4, grant_eot(it(), Keyword::FirstStrike)),
            (5, 5, grant_eot(it(), Keyword::Flying)),
            (6, 6, pump(it(), 2, 2)),
        ],
        on_doubles: None,
    };
    CardDefinition {
        activated_abilities: vec![act(cost(&[generic(2)]), lab)],
        ..also(CardType::Artifact, creature("Urza's Science Fair Project", cost(&[generic(6)]), vec![C::Construct], 4, 4))
    }
}

/// Frenemy of the Guildpact — {1}{G} 3/2, protection from what is two enemy colors.
pub fn frenemy_of_the_guildpact() -> CardDefinition {
    use Color::{Black, Blue, Green, Red, White};
    let feuds = [(White, Black), (Blue, Red), (Black, Green), (Red, White), (Green, Blue)];
    let feuding = feuds.into_iter().map(|(a, z)| color(a).and(color(z))).reduce(R::or).unwrap_or(R::Any);
    CardDefinition {
        keywords: vec![Keyword::ProtectionFromMatching(arc(feuding))],
        ..creature("Frenemy of the Guildpact", cost(&[generic(1), g()]), vec![C::Spirit], 3, 2)
    }
}

/// Clam-I-Am — {2}{U} 2/2. You may reroll a 3 on a six-sided die.
pub fn clam_i_am() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat("If you roll a 3 on a six-sided die, you may reroll that die.", StaticEffect::YouMayRerollThrees)],
        ..creature("Clam-I-Am", cost(&[generic(2), u()]), vec![C::Clamfolk], 2, 2)
    }
}

/// Everythingamajig — {5} (one of six versions). {1}: flip a coin for {C}{C}. {3}, {T}: target player discards, on your turn. {X}: it is an X/X
/// Construct artifact creature this turn.
pub fn everythingamajig() -> CardDefinition {
    let toss = Effect::FlipCoin { count: n(1), on_heads: Box::new(add(ManaPayload::Colorless(n(2)))), on_tails: Box::new(Effect::Noop) };
    let build = Effect::BecomeCreature {
        what: Selector::This,
        power: Value::XFromCost,
        toughness: Value::XFromCost,
        creature_types: vec![C::Construct],
        keywords: vec![],
        duration: Duration::EndOfTurn,
    };
    CardDefinition {
        activated_abilities: vec![
            act(cost(&[generic(1)]), toss),
            only_if(your_turn(), tap_act(cost(&[generic(3)]), discards(tgt(R::Player), 1, false))),
            act(cost(&[x()]), build),
        ],
        ..card("Everythingamajig", cost(&[generic(5)]), CardType::Artifact, Effect::Noop)
    }
}
