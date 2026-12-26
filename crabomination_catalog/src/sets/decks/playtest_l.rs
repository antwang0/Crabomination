//! Unstable's and Unsanctioned's hosts, and the cards with augment that combine with them (`game/augment.rs`). Tests in
//! `tests/recent_b/playtest_l.rs`.

use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CounterType, CreatureType as C, EventKind, EventScope, Keyword, Predicate,
    SelectionRequirement as R, Supertype, TriggeredAbility,
};
use crate::effect::shortcut::{augment, etb, landfall};
use crate::effect::{Effect, PlayerRef, Selector, Value};
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w};

/// "Host Creature — [kind]", with the enters ability an augment takes over.
fn host(name: &'static str, mana: ManaCost, types: Vec<C>, pt: (i32, i32), enters: Effect) -> CardDefinition {
    CardDefinition {
        supertypes: vec![Supertype::Host],
        triggered_abilities: vec![etb(enters)],
        ..creature(name, mana, types, pt.0, pt.1)
    }
}

/// A die, then `then`, which reads it (`Value::LastDieRoll`).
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

/// A card with augment: no mana cost, modifiers for a power and toughness.
fn augmenting(name: &'static str, hue: Option<Color>, types: Vec<C>, pt: (i32, i32), pays: ManaCost) -> CardDefinition {
    CardDefinition {
        color_indicator: hue.into_iter().collect(),
        keywords: vec![Keyword::Augment],
        activated_abilities: vec![augment(pays)],
        ..creature(name, ManaCost::default(), types, pt.0, pt.1)
    }
}

/// The augment's condition, before the host's effect.
fn whenever(mut t: TriggeredAbility, mut d: CardDefinition) -> CardDefinition {
    t.effect = Effect::HostsAbility;
    d.triggered_abilities.push(t);
    d
}

fn each_end_step() -> TriggeredAbility {
    TriggeredAbility {
        event: crate::card::EventSpec::new(EventKind::StepBegins(crate::game::types::TurnStep::End), EventScope::AnyPlayer),
        effect: Effect::HostsAbility,
    }
}

fn with(keyword: Keyword, mut d: CardDefinition) -> CardDefinition {
    d.keywords.push(keyword);
    d
}

// ── Hosts ───────────────────────────────────────────────────────────────────

/// Adorable Kitten — {W} 1/1. Enters: a die in life.
pub fn adorable_kitten() -> CardDefinition {
    host("Adorable Kitten", cost(&[w()]), vec![C::Cat], (1, 1), d6(gain_by(Value::LastDieRoll)))
}

/// Shaggy Camel — {3}{W} 3/3. Enters: your creatures get +1/+1.
pub fn shaggy_camel() -> CardDefinition {
    host("Shaggy Camel", cost(&[generic(3), w()]), vec![C::Camel], (3, 3), pump(each(yours(R::Creature)), 1, 1))
}

/// Ordinary Pony — {2}{W} 2/3. Enters: you may blink target non-Horse creature of yours, once a turn each.
pub fn ordinary_pony() -> CardDefinition {
    // "That wasn't put onto the battlefield with this ability this turn" stops the loop an augment would make of it.
    let mark = yours(R::Creature).and(kind(C::Horse).negate()).and(R::EnteredThisTurn.and(R::PutOntoBattlefieldBySource).negate());
    let blink = Effect::ExileAndReturnToOwner { what: tgt(mark) };
    host("Ordinary Pony", cost(&[generic(2), w()]), vec![C::Horse], (2, 3), may("Exile it and return it?", blink))
}

/// Strutting Turkey — {3}{W} 2/2. Enters: a creature card of mana value 2 or less out of your graveyard, onto a host if it augments.
pub fn strutting_turkey() -> CardDefinition {
    let find = tgt(R::Creature.and(R::ManaValueAtMost(2)).from_your_graveyard());
    let raise = Effect::If {
        cond: Predicate::EntityMatches { what: Selector::Target(0), filter: R::HasKeyword(Keyword::Augment) },
        then: Box::new(Effect::If {
            cond: Predicate::SelectorExists(each(yours(R::HasSupertype(Supertype::Host)))),
            then: Box::new(crate::effect::shortcut::choose_one_then(
                each(yours(R::HasSupertype(Supertype::Host))),
                PlayerRef::You,
                Effect::CombineWithHost { card: Selector::Target(0), host: crate::effect::shortcut::chosen_one() },
            )),
            // With no host it stays exiled (ruling).
            else_: Box::new(Effect::Move { what: Selector::Target(0), to: crate::effect::ZoneDest::Exile }),
        }),
        else_: Box::new(Effect::Move { what: Selector::Target(0), to: onto_yours(false) }),
    };
    host("Strutting Turkey", cost(&[generic(3), w()]), vec![C::Bird], (2, 2), seq(vec![put(find, CounterType::Study, 0), raise]))
}

/// Mer Man — {4}{U} 3/3. Enters: you may draw a card.
pub fn mer_man() -> CardDefinition {
    host("Mer Man", cost(&[generic(4), u()]), vec![C::Human, C::Fish], (3, 3), may("Draw a card?", draw(1)))
}

/// Numbing Jellyfish — {3}{U} 2/3. Enters: target player mills a die.
pub fn numbing_jellyfish() -> CardDefinition {
    let mill = d6(Effect::Mill { who: tgt(R::Player), amount: Value::LastDieRoll });
    host("Numbing Jellyfish", cost(&[generic(3), u()]), vec![C::Jellyfish], (2, 3), mill)
}

/// Crafty Octopus — {2}{U} 1/3 Rigger. Enters: it assembles a Contraption.
pub fn crafty_octopus() -> CardDefinition {
    host("Crafty Octopus", cost(&[generic(2), u()]), vec![C::Octopus, C::Rigger], (1, 3), assemble(1))
}

/// Dirty Rat — {1}{B} 1/1. Enters: target opponent discards a card.
pub fn dirty_rat() -> CardDefinition {
    host("Dirty Rat", cost(&[generic(1), b()]), vec![C::Rat], (1, 1), discards(tgt(R::OpponentPlayer), 1, false))
}

/// Stinging Scorpion — {4}{B} 3/2. Enters: target creature an opponent controls gets -1/-1.
pub fn stinging_scorpion() -> CardDefinition {
    host("Stinging Scorpion", cost(&[generic(4), b()]), vec![C::Scorpion], (3, 2), pump(tgt(theirs(R::Creature)), -1, -1))
}

/// Big Boa Constrictor — {3}{B} 1/2. Enters: target opponent loses a die in life.
pub fn big_boa_constrictor() -> CardDefinition {
    let squeeze = d6(Effect::LoseLife { who: tgt(R::OpponentPlayer), amount: Value::LastDieRoll });
    host("Big Boa Constrictor", cost(&[generic(3), b()]), vec![C::Snake], (1, 2), squeeze)
}

/// Bumbling Pangolin — {3}{R} 2/2. Enters: you may destroy target artifact.
pub fn bumbling_pangolin() -> CardDefinition {
    let smash = may("Destroy it?", destroy(tgt(R::Artifact)));
    host("Bumbling Pangolin", cost(&[generic(3), r()]), vec![C::Pangolin, C::Beast], (2, 2), smash)
}

/// Common Iguana — {1}{R} 1/3. Enters: you may discard a card to draw one.
pub fn common_iguana() -> CardDefinition {
    let rummage = Effect::MayDiscard {
        description: "Discard a card to draw a card?".into(),
        count: n(1),
        then: Box::new(draw(1)),
        else_: None,
    };
    host("Common Iguana", cost(&[generic(1), r()]), vec![C::Lizard], (1, 3), rummage)
}

/// Feisty Stegosaurus — {4}{R} 2/1. Enters: a die in damage to target creature an opponent controls.
pub fn feisty_stegosaurus() -> CardDefinition {
    let gore = d6(dmg(tgt(theirs(R::Creature)), Value::LastDieRoll));
    host("Feisty Stegosaurus", cost(&[generic(4), r()]), vec![C::Dinosaur], (2, 1), gore)
}

/// Eager Beaver — {2}{G} 3/2. Enters: you may untap target permanent.
pub fn eager_beaver() -> CardDefinition {
    let gnaw = may("Untap it?", untap(tgt(R::Permanent)));
    host("Eager Beaver", cost(&[generic(2), g()]), vec![C::Beaver], (3, 2), gnaw)
}

/// Wild Crocodile — {1}{G} 1/1. Enters: a basic land card to hand.
pub fn wild_crocodile() -> CardDefinition {
    let snap = tutor_to_hand(R::Land.and(R::HasSupertype(Supertype::Basic)));
    host("Wild Crocodile", cost(&[generic(1), g()]), vec![C::Crocodile], (1, 1), snap)
}

/// Mother Kangaroo — {4}{G} 1/1. Enters: a die in +1/+1 counters.
pub fn mother_kangaroo() -> CardDefinition {
    let pouch = Effect::AddCounter { what: Selector::This, kind: CounterType::PlusOnePlusOne, amount: Value::LastDieRoll };
    host("Mother Kangaroo", cost(&[generic(4), g()]), vec![C::Kangaroo], (1, 1), d6(pouch))
}

/// Angelic Rocket — {8} 4/4 flier. Enters: you may destroy target nonland permanent.
pub fn angelic_rocket() -> CardDefinition {
    let blast = may("Destroy it?", destroy(tgt(R::Permanent.and(R::Nonland))));
    also(CardType::Artifact, with(Keyword::Flying, host("Angelic Rocket", cost(&[generic(8)]), vec![C::Angel], (4, 4), blast)))
}

/// Gnome-Made Engine — {4} 2/2. Enters: a 1/1 colorless Gnome artifact creature.
pub fn gnome_made_engine() -> CardDefinition {
    let mut gnome = token("Gnome", 1, 1, vec![], vec![C::Gnome]);
    gnome.card_types.insert(0, CardType::Artifact);
    also(CardType::Artifact, host("Gnome-Made Engine", cost(&[generic(4)]), vec![C::Construct], (2, 2), mint(n(1), gnome)))
}

/// Labro Bot — {5} 3/3. Enters: target host or augment card back from your graveyard.
pub fn labro_bot() -> CardDefinition {
    let fetch = to_hand(tgt(R::HasSupertype(Supertype::Host).or(R::HasKeyword(Keyword::Augment)).from_your_graveyard()));
    also(CardType::Artifact, host("Labro Bot", cost(&[generic(5)]), vec![C::Dog], (3, 3), fetch))
}

/// Voracious Vacuum — {3} 1/1. Enters: a +1/+1 counter on target creature.
pub fn voracious_vacuum() -> CardDefinition {
    also(CardType::Artifact, host("Voracious Vacuum", cost(&[generic(3)]), vec![C::Construct], (1, 1), grow(tgt(R::Creature), 1)))
}

// ── Augments ────────────────────────────────────────────────────────────────

/// Half-Kitten, Half- — +1/+2. Whenever you're dealt damage. Augment {2}{W}.
pub fn half_kitten_half() -> CardDefinition {
    let hurt = on(EventKind::PlayerDamaged, EventScope::SourceDamagedYou, Effect::Noop);
    whenever(hurt, augmenting("Half-Kitten, Half-", Some(Color::White), vec![C::Cat], (1, 2), cost(&[generic(2), w()])))
}

/// Humming- — +2/+3 flier. Whenever you attack with two or more creatures. Augment {3}{W}.
pub fn humming() -> CardDefinition {
    let sortie = filtered(
        on(EventKind::YouAttack, EventScope::YourControl, Effect::Noop),
        Predicate::AttackingWithAtLeast(2),
    );
    let bird = augmenting("Humming-", Some(Color::White), vec![C::Bird], (2, 3), cost(&[generic(3), w()]));
    whenever(sortie, with(Keyword::Flying, bird))
}

/// Rhino- — +1/+4. Whenever this creature blocks. Augment {3}{W}.
pub fn rhino() -> CardDefinition {
    whenever(
        crate::effect::shortcut::blocks(Effect::Noop),
        augmenting("Rhino-", Some(Color::White), vec![C::Rhino], (1, 4), cost(&[generic(3), w()])),
    )
}

/// Half-Shark, Half- — +3/+3. At the beginning of your upkeep. Augment {5}{U}.
pub fn half_shark_half() -> CardDefinition {
    whenever(upkeep(Effect::Noop), augmenting("Half-Shark, Half-", Some(Color::Blue), vec![C::Shark], (3, 3), cost(&[generic(5), u()])))
}

/// Ninja — +1/+0. Whenever this creature connects. Augment {2}{B}, at instant speed.
pub fn ninja() -> CardDefinition {
    let mut d = augmenting("Ninja", Some(Color::Black), vec![C::Ninja], (1, 0), cost(&[generic(2), b()]));
    d.activated_abilities[0].sorcery_speed = false;
    whenever(on_self(EventKind::DealsCombatDamageToPlayer, Effect::Noop), d)
}

/// Bat- — +1/+1 flier. At each end step, if an opponent lost 3 or more life this turn. Augment {1}{B}.
pub fn bat() -> CardDefinition {
    let bled = crate::effect::shortcut::intervening_if(filtered(
        each_end_step(),
        Predicate::ValueAtLeast(Value::LifeLostThisTurn(PlayerRef::EachOpponent), n(3)),
    ));
    whenever(bled, with(Keyword::Flying, augmenting("Bat-", Some(Color::Black), vec![C::Bat], (1, 1), cost(&[generic(1), b()]))))
}

/// Zombified — +2/+2. {2}{B}, exile a creature card from your graveyard. Augment {4}{B}, or the same from your graveyard.
pub fn zombified() -> CardDefinition {
    let mut d = augmenting("Zombified", Some(Color::Black), vec![C::Zombie], (2, 2), cost(&[generic(4), b()]));
    let rise = ActivatedAbility { from_hand: false, from_graveyard: true, sorcery_speed: false, ..augment(cost(&[generic(4), b()])) };
    d.activated_abilities.push(rise);
    d.activated_abilities.push(ActivatedAbility {
        exile_other_filter: Some((R::Creature, 1)),
        ..act(cost(&[generic(2), b()]), Effect::HostsAbility)
    });
    d
}

/// Half-Orc, Half- — +3/+1 trample. At each end step, if an opponent was dealt damage this turn. Augment {1}{R}{R}.
pub fn half_orc_half() -> CardDefinition {
    let bruised = crate::effect::shortcut::intervening_if(filtered(each_end_step(), Predicate::ValueAtLeast(Value::OpponentsDealtDamageThisTurn, n(1))));
    let orc = augmenting("Half-Orc, Half-", Some(Color::Red), vec![C::Orc, C::Warrior], (3, 1), cost(&[generic(1), r(), r()]));
    whenever(bruised, with(Keyword::Trample, orc))
}

/// Half-Squirrel, Half- — -1/-0. Whenever a nontoken creature enters. Augment {G}.
pub fn half_squirrel_half() -> CardDefinition {
    let arrival = filtered(
        on(EventKind::EntersBattlefield, EventScope::AnyPlayer, Effect::Noop),
        subject(R::Creature.and(R::IsToken.negate())),
    );
    whenever(arrival, augmenting("Half-Squirrel, Half-", Some(Color::Green), vec![C::Squirrel], (-1, 0), cost(&[g()])))
}

/// Monkey- — +2/+2. Whenever a nontoken creature you control dies. Augment {2}{G}.
pub fn monkey() -> CardDefinition {
    let death = filtered(on(EventKind::CreatureDied, EventScope::YourControl, Effect::Noop), subject(R::IsToken.negate()));
    whenever(death, augmenting("Monkey-", Some(Color::Green), vec![C::Monkey], (2, 2), cost(&[generic(2), g()])))
}

/// Multi-Headed — +4/+4. At each end step, if you rolled a die this turn. Augment {4}{G}.
pub fn multi_headed() -> CardDefinition {
    let rolled = crate::effect::shortcut::intervening_if(filtered(
        each_end_step(),
        Predicate::ValueAtLeast(Value::DiceRolledThisTurn(PlayerRef::You), n(1)),
    ));
    whenever(rolled, augmenting("Multi-Headed", Some(Color::Green), vec![C::Hydra], (4, 4), cost(&[generic(4), g()])))
}

/// Serpentine — +3/+3. Landfall. Augment {2}{G}.
pub fn serpentine() -> CardDefinition {
    whenever(landfall(Effect::Noop), augmenting("Serpentine", Some(Color::Green), vec![C::Wurm], (3, 3), cost(&[generic(2), g()])))
}

/// Robo- — +1/+1. At each end step, if an artifact entered under your control this turn. Augment {2}.
pub fn robo() -> CardDefinition {
    let built = crate::effect::shortcut::intervening_if(filtered(each_end_step(), Predicate::ArtifactEnteredThisTurn { who: PlayerRef::You }));
    let robo = augmenting("Robo-", None, vec![C::Construct], (1, 1), cost(&[generic(2)]));
    whenever(built, also(CardType::Artifact, robo))
}

/// Steam-Powered — +0/+4. {5}. Augment {4}.
pub fn steam_powered() -> CardDefinition {
    let mut d = augmenting("Steam-Powered", None, vec![C::Construct], (0, 4), cost(&[generic(4)]));
    d.activated_abilities.push(act(cost(&[generic(5)]), Effect::HostsAbility));
    also(CardType::Artifact, d)
}
