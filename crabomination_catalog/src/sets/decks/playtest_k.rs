//! Unstable's Riggers and the rest that assemble Contraptions (`game/contraptions.rs`). Tests in
//! `tests/recent_b/playtest_j.rs`.

use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, AdditionalCastCost, ArtifactSubtype, CardDefinition, CardType, CreatureType as C, EventKind, EventScope, Keyword,
    SelectionRequirement as R,
};
use crate::effect::shortcut::{etb, target_any};
use crate::effect::{Effect, Selector, Value};
use crate::mana::{ManaCost, b, cost, g, generic, r, u, w, x};

pub(super) fn is_contraption() -> R {
    R::HasArtifactSubtype(ArtifactSubtype::Contraption)
}

fn cyborg(name: &'static str, mana: ManaCost, job: C, power: i32, toughness: i32) -> CardDefinition {
    also(CardType::Artifact, creature(name, mana, vec![C::Cyborg, job], power, toughness))
}

/// "You may sacrifice another artifact. If you do, two +1/+1 counters on this and it assembles a Contraption."
fn scrap_and_build() -> Effect {
    Effect::MaySacrifice {
        description: "Sacrifice another artifact?".into(),
        filter: R::Artifact.and(R::OtherThanSource),
        count: n(1),
        then: Box::new(seq(vec![grow(Selector::This, 2), assemble(1)])),
        else_: None,
    }
}

/// Aerial Toastmaster — {3}{W} 3/2 flier. {3}{W}, sacrifice another artifact: it assembles a Contraption.
pub fn aerial_toastmaster() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![ActivatedAbility {
            sac_other_filter: Some((R::Artifact, 1)),
            ..act(cost(&[generic(3), w()]), assemble(1))
        }],
        ..cyborg("Aerial Toastmaster", cost(&[generic(3), w()]), C::Rigger, 3, 2)
    }
}

/// Riveting Rigger — {2}{W} 2/2. Enters: scrap another artifact to grow by two and build.
pub fn riveting_rigger() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(scrap_and_build())],
        ..cyborg("Riveting Rigger", cost(&[generic(2), w()]), C::Rigger, 2, 2)
    }
}

/// Chipper Chopper — {3}{U} 1/1 flier. Enters: scrap another artifact to grow by two and build.
pub fn chipper_chopper() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![etb(scrap_and_build())],
        ..cyborg("Chipper Chopper", cost(&[generic(3), u()]), C::Rigger, 1, 1)
    }
}

/// Jackknight — {1}{W} 1/1. Another artifact of yours enters: a +1/+1 counter, and lifelink this turn if it is a Contraption.
pub fn jackknight() -> CardDefinition {
    let cheer = seq(vec![grow(Selector::This, 1), when(subject(is_contraption()), grant_eot(Selector::This, Keyword::Lifelink))]);
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(EventKind::EntersBattlefield, EventScope::YourControl, cheer),
            subject(R::Artifact.and(R::OtherThanSource)),
        )],
        ..cyborg("Jackknight", cost(&[generic(1), w()]), C::Knight, 1, 1)
    }
}

/// Midlife Upgrade — {3}{W}, sacrifice X Contraptions. Assemble X plus one.
pub fn midlife_upgrade() -> CardDefinition {
    CardDefinition {
        additional_cast_cost: vec![AdditionalCastCost::SacrificeXFromCost { filter: is_contraption() }],
        ..sorcery("Midlife Upgrade", cost(&[generic(3), w()]), assemble_by(Value::Sum(vec![Value::XFromCost, n(1)])))
    }
}

/// Incite Insight — {X}{U}{U}. Assemble X Contraptions.
pub fn incite_insight() -> CardDefinition {
    sorcery("Incite Insight", cost(&[x(), u(), u()]), assemble_by(Value::XFromCost))
}

/// Spell Suck — {2}{U}{U}. Counter target spell, then assemble a Contraption.
pub fn spell_suck() -> CardDefinition {
    instant("Spell Suck", cost(&[generic(2), u(), u()]), seq(vec![Effect::CounterSpell { what: tgt(R::IsSpellOnStack) }, assemble(1)]))
}

/// Suspicious Nanny — {4}{U} 3/4. Connects: it reassembles target Contraption that player controls.
pub fn suspicious_nanny() -> CardDefinition {
    let snatch = Effect::ReassembleContraption { what: tgt(is_contraption().and(R::ControlledByTriggerPlayer)) };
    CardDefinition {
        triggered_abilities: vec![on_self(EventKind::DealsCombatDamageToPlayer, snatch)],
        ..creature("Suspicious Nanny", cost(&[generic(4), u()]), vec![C::Human, C::Spy, C::Rigger], 3, 4)
    }
}

/// Overt Operative — {3}{B} 2/3 menace. Connects: it assembles a Contraption.
pub fn overt_operative() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Menace],
        triggered_abilities: vec![on_self(EventKind::DealsCombatDamageToPlayer, assemble(1))],
        ..creature("Overt Operative", cost(&[generic(3), b()]), vec![C::Human, C::Ninja, C::Rigger], 2, 3)
    }
}

/// Steady-Handed Mook — {2}{B} 1/1 deathtouch. Enters: it assembles a Contraption.
pub fn steady_handed_mook() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![etb(assemble(1))],
        ..creature("Steady-Handed Mook", cost(&[generic(2), b()]), vec![C::Human, C::Rigger], 1, 1)
    }
}

/// Finders, Keepers — {5}{B}. Destroy target creature, then assemble a Contraption.
pub fn finders_keepers() -> CardDefinition {
    sorcery("Finders, Keepers", cost(&[generic(5), b()]), seq(vec![destroy(tgt(R::Creature)), assemble(1)]))
}

/// Garbage Elemental — {4}{R} 3/3 cascade (one of six versions). Enters: a die in damage to target opponent or planeswalker.
pub fn garbage_elemental() -> CardDefinition {
    let hurl = Effect::RollDie {
        sides: 6,
        count: n(1),
        modifier: n(0),
        reroll_at_most: 0,
        ignore_lowest: 0,
        results: vec![(1, u8::MAX, dmg(tgt(R::OpponentPlayer.or(R::Planeswalker)), Value::LastDieRoll))],
        on_doubles: None,
    };
    CardDefinition {
        keywords: vec![Keyword::Cascade],
        triggered_abilities: vec![etb(hurl)],
        ..creature("Garbage Elemental", cost(&[generic(4), r()]), vec![C::Elemental], 3, 3)
    }
}

/// Steamflogger of the Month — {3}{R}{R} 3/3. Enters: it assembles a Contraption for each you control.
pub fn steamflogger_of_the_month() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(assemble_by(how_many(yours(is_contraption()))))],
        ..creature("Steamflogger of the Month", cost(&[generic(3), r(), r()]), vec![C::Goblin, C::Rigger], 3, 3)
    }
}

/// Steamflogger Temp — {1}{R} 2/1. {6}, {T}: it assembles a Contraption.
pub fn steamflogger_temp() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(cost(&[generic(6)]), assemble(1))],
        ..creature("Steamflogger Temp", cost(&[generic(1), r()]), vec![C::Goblin, C::Rigger], 2, 1)
    }
}

/// Steamfloggery — {4}{R}{R}. Roll a six-sided die; assemble that many Contraptions.
pub fn steamfloggery() -> CardDefinition {
    let roll = Effect::RollDie {
        sides: 6,
        count: n(1),
        modifier: n(0),
        reroll_at_most: 0,
        ignore_lowest: 0,
        results: vec![(1, u8::MAX, assemble_by(Value::LastDieRoll))],
        on_doubles: None,
    };
    instant("Steamfloggery", cost(&[generic(4), r(), r()]), roll)
}

/// Work a Double — {2}{R}{R}. Assemble two Contraptions.
pub fn work_a_double() -> CardDefinition {
    sorcery("Work a Double", cost(&[generic(2), r(), r()]), assemble(2))
}

/// Wrench-Rigger — {R} 1/1. Enters: it assembles a Contraption.
pub fn wrench_rigger() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(assemble(1))],
        ..creature("Wrench-Rigger", cost(&[r()]), vec![C::Goblin, C::Rigger], 1, 1)
    }
}

/// First Pick — {3}{G}. Destroy target artifact or enchantment. Assemble a Contraption.
pub fn first_pick() -> CardDefinition {
    let body = seq(vec![destroy(tgt(R::Artifact.or(R::Enchantment))), assemble(1)]);
    instant("First Pick", cost(&[generic(3), g()]), body)
}

/// Joyride Rigger — {3}{G} 3/3. Enters: it assembles a Contraption.
pub fn joyride_rigger() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(assemble(1))],
        ..creature("Joyride Rigger", cost(&[generic(3), g()]), vec![C::Goblin, C::Rigger], 3, 3)
    }
}

/// Steamflogger Service Rep — {2}{G} 1/1. Another Goblin of yours enters: you may pay {1} to have it assemble a Contraption.
pub fn steamflogger_service_rep() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(
            on(
                EventKind::EntersBattlefield,
                EventScope::YourControl,
                may_pay("Pay {1} to assemble a Contraption?", cost(&[generic(1)]), assemble(1)),
            ),
            subject(kind(C::Goblin).and(R::OtherThanSource)),
        )],
        ..creature("Steamflogger Service Rep", cost(&[generic(2), g()]), vec![C::Goblin, C::Rigger], 1, 1)
    }
}

/// Clock of DOOOOOOOOOOOOM! — {4}. {4}, {T}: your CRANK! counter moves on; crank any number of Contraptions there.
pub fn clock_of_doooooooooooom() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![tap_act(cost(&[generic(4)]), Effect::CrankNextSprocket)],
        ..card("Clock of DOOOOOOOOOOOOM!", cost(&[generic(4)]), CardType::Artifact, Effect::Noop)
    }
}

/// Cogmentor — {1} 1/1 flier. {4}: reassemble target Contraption you control.
pub fn cogmentor() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: vec![act(cost(&[generic(4)]), Effect::ReassembleContraption { what: tgt(yours(is_contraption())) })],
        ..also(CardType::Artifact, creature("Cogmentor", cost(&[generic(1)]), vec![C::Gnome, C::Rigger], 1, 1))
    }
}

/// Contraption Cannon — {4}. {2}, sacrifice this: damage to any target equal to the Contraptions you control.
pub fn contraption_cannon() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![sac_act(cost(&[generic(2)]), dmg(target_any(), how_many(yours(is_contraption()))))],
        ..card("Contraption Cannon", cost(&[generic(4)]), CardType::Artifact, Effect::Noop)
    }
}
