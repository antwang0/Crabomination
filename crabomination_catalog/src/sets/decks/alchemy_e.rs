//! Magic: The Gathering Arena's legends that specialize (Alchemy Horizons:
//! Baldur's Gate), Alora to Lae'zel: each card and its five faces. Tests in
//! `tests/recent_b/alchemy_e.rs`.

use super::alchemy_kit::*;
use super::cmdr_kit::{
    arc, buried, creature, discards, dmg, each, gain, grant_eot, grow, lose, may, mint, n, on, on_self, pump, pump_by, seq,
    stat, tgt, theirs, to_hand, token, up_to, when, you_cast, yours,
};
use crate::card::{
    CardDefinition, CardType, CounterType, CreatureType as C, EventKind, EventScope, EventSpec, Keyword, Predicate,
    SelectionRequirement as R, TokenDefinition, TriggeredAbility,
};
use crate::effect::shortcut::{choose_one_then, chosen_one, etb, mint_treasures, on_attack, on_cast};
use crate::effect::{
    ActivatedAbility, DelayedTriggerKind, Effect, KeywordAct, Perpetual, PlayerRef, Selector, StaticEffect,
    Value,
};
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w};

fn opponents() -> Selector {
    Selector::Player(PlayerRef::EachOpponent)
}

fn when_you_do(body: Effect) -> Effect {
    Effect::ReflexiveTrigger { body: Box::new(body) }
}

/// "When this enters, if you cast it, …"
pub(super) fn etb_cast(effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        event: EventSpec::new(EventKind::EntersBattlefield, EventScope::SelfSource)
            .with_filter(Predicate::SourceWasCast),
        effect,
    }
}

pub(super) fn soldier() -> TokenDefinition {
    token("Soldier", 1, 1, vec![Color::White], vec![C::Soldier])
}

pub(super) fn knight() -> TokenDefinition {
    token("Knight", 2, 2, vec![Color::White], vec![C::Knight])
}

pub(super) fn zombie() -> TokenDefinition {
    token("Zombie", 2, 2, vec![Color::Black], vec![C::Zombie])
}

// ── Alora ──────────────────────────────────────────────────

/// "Whenever you attack, up to one target attacking creature can't be blocked this turn. At the beginning of the next end
/// step, return that creature to its owner's hand. If you do, [then]"
fn smuggles(then: Effect) -> TriggeredAbility {
    let back = Effect::DelayUntil {
        kind: DelayedTriggerKind::NextEndStep,
        body: Box::new(if_moved(to_hand(Selector::Target(0)), then)),
    };
    on(
        EventKind::YouAttack,
        EventScope::YourControl,
        up_to(
            1,
            R::Creature.and(R::IsAttacking),
            seq(vec![grant_eot(Selector::Target(0), Keyword::Unblockable), back]),
        ),
    )
}

/// Alora, Rogue Companion — {3}{U} 3/3, specialize {2}. You attack: up to one attacker is unblockable and goes back to hand
/// at end of turn.
pub fn alora_rogue_companion() -> CardDefinition {
    CardDefinition {
        activated_abilities: specialize(
            cost(&[generic(2)]),
            [
                "Alora, Cheerful Mastermind",
                "Alora, Cheerful Thief",
                "Alora, Cheerful Assassin",
                "Alora, Cheerful Swashbuckler",
                "Alora, Cheerful Scout",
            ],
        ),
        triggered_abilities: vec![smuggles(Effect::Noop)],
        ..legend(creature("Alora, Rogue Companion", cost(&[generic(3), u()]), vec![C::Halfling, C::Rogue], 3, 3))
    }
}

fn alora(name: &'static str, mana: ManaCost, types: Vec<C>, then: Effect) -> CardDefinition {
    face(CardDefinition { triggered_abilities: vec![smuggles(then)], ..creature(name, mana, types, 4, 4) })
}

/// Alora, Cheerful Mastermind — {3}{W}{U} 4/4; returning the creature makes a 1/1 Soldier.
pub fn alora_cheerful_mastermind() -> CardDefinition {
    let mana = cost(&[generic(3), w(), u()]);
    alora("Alora, Cheerful Mastermind", mana, vec![C::Halfling, C::Rogue], mint(n(1), soldier()))
}

/// Alora, Cheerful Thief — {3}{U}{U} 4/4; returning the creature perpetually gives an opponent's creature -1/-0.
pub fn alora_cheerful_thief() -> CardDefinition {
    let shrink = choose_one_then(each(theirs(R::Creature)), PlayerRef::You, perpetual_pump(chosen_one(), -1, 0));
    alora("Alora, Cheerful Thief", cost(&[generic(3), u(), u()]), vec![C::Halfling, C::Rogue], shrink)
}

/// Alora, Cheerful Assassin — {3}{U}{B} 4/4; returning the creature costs each opponent 2 life.
pub fn alora_cheerful_assassin() -> CardDefinition {
    let mana = cost(&[generic(3), u(), b()]);
    alora("Alora, Cheerful Assassin", mana, vec![C::Halfling, C::Rogue, C::Assassin], lose(opponents(), 2))
}

/// Alora, Cheerful Swashbuckler — {3}{U}{R} 4/4; returning the creature makes a Treasure.
pub fn alora_cheerful_swashbuckler() -> CardDefinition {
    let mana = cost(&[generic(3), u(), r()]);
    alora("Alora, Cheerful Swashbuckler", mana, vec![C::Halfling, C::Rogue], mint_treasures(1))
}

/// Alora, Cheerful Scout — {3}{G}{U} 4/4; the creature it returns perpetually gets +1/+1.
pub fn alora_cheerful_scout() -> CardDefinition {
    let mana = cost(&[generic(3), g(), u()]);
    let growth = perpetual_pump(Selector::LastMoved, 1, 1);
    alora("Alora, Cheerful Scout", mana, vec![C::Halfling, C::Rogue, C::Scout], growth)
}

// ── Ambergris ──────────────────────────────────────────────

/// "Whenever this attacks, you may discard your hand and draw [cards] cards. If you do, [then]"
fn gambles(cards: i32, then: Effect) -> TriggeredAbility {
    on_attack(may(
        "Discard your hand and draw?",
        seq(vec![
            Effect::Discard { who: Selector::You, amount: Value::HandSizeOf(PlayerRef::You), random: false },
            draw_n(cards),
            then,
        ]),
    ))
}

fn discarded() -> Value {
    Value::CardsDiscardedThisTurn(PlayerRef::You)
}

/// Ambergris, Citadel Agent — {2}{R} 3/2 haste, specialize {3}. Attacks: may discard your hand and draw two.
pub fn ambergris_citadel_agent() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste],
        activated_abilities: specialize(
            cost(&[generic(3)]),
            [
                "Ambergris, Agent of Law",
                "Ambergris, Agent of Progress",
                "Ambergris, Agent of Tyranny",
                "Ambergris, Agent of Destruction",
                "Ambergris, Agent of Balance",
            ],
        ),
        triggered_abilities: vec![gambles(2, Effect::Noop)],
        ..legend(creature("Ambergris, Citadel Agent", cost(&[generic(2), r()]), vec![C::Dwarf, C::Cleric], 3, 2))
    }
}

fn ambergris(name: &'static str, mana: ManaCost, cards: i32, then: Effect) -> CardDefinition {
    face(CardDefinition {
        keywords: vec![Keyword::Haste],
        triggered_abilities: vec![gambles(cards, then)],
        ..creature(name, mana, vec![C::Dwarf, C::Cleric], 4, 3)
    })
}

/// Ambergris, Agent of Law — {2}{R}{W} 4/3; then your other creatures get +X/+X, X the cards you've discarded this turn.
pub fn ambergris_agent_of_law() -> CardDefinition {
    let others = each(yours(R::Creature.and(R::OtherThanSource)));
    let swell = pump_by(others, discarded(), discarded());
    ambergris("Ambergris, Agent of Law", cost(&[generic(2), r(), w()]), 2, swell)
}

/// Ambergris, Agent of Progress — {2}{U}{R} 4/3; draws three.
pub fn ambergris_agent_of_progress() -> CardDefinition {
    ambergris("Ambergris, Agent of Progress", cost(&[generic(2), u(), r()]), 3, Effect::Noop)
}

/// Ambergris, Agent of Tyranny — {2}{B}{R} 4/3; when you do, an opponent's creature gets -X/-X.
pub fn ambergris_agent_of_tyranny() -> CardDefinition {
    let less = || Value::Negate(arc(discarded()));
    let wither = when_you_do(pump_by(tgt(theirs(R::Creature)), less(), less()));
    ambergris("Ambergris, Agent of Tyranny", cost(&[generic(2), b(), r()]), 2, wither)
}

/// Ambergris, Agent of Destruction — {2}{R}{R} 4/3; then X damage to each opponent.
pub fn ambergris_agent_of_destruction() -> CardDefinition {
    ambergris("Ambergris, Agent of Destruction", cost(&[generic(2), r(), r()]), 2, dmg(opponents(), discarded()))
}

/// Ambergris, Agent of Balance — {2}{R}{G} 4/3; when you do, X +1/+1 counters on another creature of yours.
pub fn ambergris_agent_of_balance() -> CardDefinition {
    let grown = when_you_do(Effect::AddCounter {
        what: tgt(yours(R::Creature.and(R::OtherThanSource))),
        kind: CounterType::PlusOnePlusOne,
        amount: discarded(),
    });
    ambergris("Ambergris, Agent of Balance", cost(&[generic(2), r(), g()]), 2, grown)
}

// ── Gale ───────────────────────────────────────────────────

/// Gale, Conduit of the Arcane — {3}{U} 2/3, specialize {2}. Enters, if cast: an instant or sorcery card back from your
/// graveyard.
pub fn gale_conduit_of_the_arcane() -> CardDefinition {
    CardDefinition {
        activated_abilities: specialize(
            cost(&[generic(2)]),
            [
                "Gale, Holy Conduit",
                "Gale, Temporal Conduit",
                "Gale, Abyssal Conduit",
                "Gale, Storm Conduit",
                "Gale, Primeval Conduit",
            ],
        ),
        triggered_abilities: vec![etb_cast(to_hand(tgt(instant_or_sorcery().and(R::InYourGraveyard))))],
        ..legend(creature(
            "Gale, Conduit of the Arcane",
            cost(&[generic(3), u()]),
            vec![C::Human, C::Wizard],
            2,
            3,
        ))
    }
}

/// A 4/5 that answers your instants and sorceries.
fn gale(name: &'static str, mana: ManaCost, effect: Effect) -> CardDefinition {
    face(CardDefinition {
        triggered_abilities: vec![you_cast(instant_or_sorcery(), effect)],
        ..creature(name, mana, vec![C::Human, C::Wizard], 4, 5)
    })
}

/// Gale, Holy Conduit — {3}{W}{U} 4/5; instants and sorceries make 1/1 fliers.
pub fn gale_holy_conduit() -> CardDefinition {
    let pegasus = TokenDefinition {
        keywords: vec![Keyword::Flying],
        ..token("Pegasus", 1, 1, vec![Color::White], vec![C::Pegasus])
    };
    gale("Gale, Holy Conduit", cost(&[generic(3), w(), u()]), mint(n(1), pegasus))
}

/// Gale, Temporal Conduit — {3}{U}{U} 4/5; instants and sorceries loot.
pub fn gale_temporal_conduit() -> CardDefinition {
    let loot = seq(vec![draw_n(1), discards(Selector::You, 1, false)]);
    gale("Gale, Temporal Conduit", cost(&[generic(3), u(), u()]), loot)
}

/// Gale, Abyssal Conduit — {3}{U}{B} 4/5; instants and sorceries cost each opponent 2 life.
pub fn gale_abyssal_conduit() -> CardDefinition {
    gale("Gale, Abyssal Conduit", cost(&[generic(3), u(), b()]), lose(opponents(), 2))
}

/// Gale, Storm Conduit — {3}{U}{R} 4/5; instants and sorceries perpetually add "Creatures you control get +1/+0."
pub fn gale_storm_conduit() -> CardDefinition {
    let anthem = stat(
        "Creatures you control get +1/+0.",
        StaticEffect::PumpPT { applies_to: each(yours(R::Creature)), power: 1, toughness: 0 },
    );
    gale(
        "Gale, Storm Conduit",
        cost(&[generic(3), u(), r()]),
        perpetually(Selector::This, Perpetual { statics: vec![anthem], ..Default::default() }),
    )
}

/// Gale, Primeval Conduit — {3}{G}{U} 4/5; instants and sorceries put two +1/+1 counters on a creature.
pub fn gale_primeval_conduit() -> CardDefinition {
    gale("Gale, Primeval Conduit", cost(&[generic(3), g(), u()]), grow(tgt(R::Creature), 2))
}

// ── Gut ────────────────────────────────────────────────────

/// Gut, Fanatical Priestess — {4}{R}{R} 4/3, specialize {5}. Enters: up to one creature of yours fights one you don't
/// control, which is exiled if it would die this turn.
pub fn gut_fanatical_priestess() -> CardDefinition {
    let foe = || Selector::TargetFiltered { slot: 0, filter: R::Creature.and(R::ControlledByYou.negate()) };
    let brawl = seq(vec![
        Effect::ExileIfWouldDieThisTurnLinked { what: foe() },
        Effect::Fight {
            attacker: Selector::TargetFiltered { slot: 1, filter: yours(R::Creature) },
            defender: Selector::Target(0),
        },
    ]);
    CardDefinition {
        activated_abilities: specialize(
            cost(&[generic(5)]),
            [
                "Gut, Zealous Fanatic",
                "Gut, Devious Fanatic",
                "Gut, Brutal Fanatic",
                "Gut, Furious Fanatic",
                "Gut, Bestial Fanatic",
            ],
        ),
        triggered_abilities: vec![etb(Effect::OptionalTargets { min: 1, body: Box::new(brawl) })],
        ..legend(creature(
            "Gut, Fanatical Priestess",
            cost(&[generic(4), r(), r()]),
            vec![C::Goblin, C::Shaman],
            4,
            3,
        ))
    }
}

/// Specializes: `count` hasty copies of a creature card exiled with it, `pt` in size, sacrificed at the end step.
fn gut(name: &'static str, pip: ManaCost, count: i32, pt: Option<(i32, i32)>, keyword: Option<Keyword>) -> CardDefinition {
    let copy = Effect::CreateTokenCopyOf {
        who: PlayerRef::You,
        count: n(count),
        source: chosen_one(),
        extra_creature_types: vec![],
        extra_card_types: vec![],
        override_pt: pt,
        override_colors: None,
        enters_tapped: false,
        non_legendary: false,
        legendary: false,
        extra_keywords: keyword.into_iter().chain([Keyword::Haste]).collect(),
        no_mana_cost: false,
        enters_with_counters: None,
        remove_keywords: vec![],
    };
    face(CardDefinition {
        triggered_abilities: vec![on_specialize(choose_one_then(
            exiled_with_this(R::Creature),
            PlayerRef::You,
            seq(vec![copy, Effect::SacrificeLastCreatedTokensAtNextEndStep]),
        ))],
        ..creature(name, cost(&[generic(4), r(), r()]).plus(&pip), vec![C::Goblin, C::Shaman], 5, 4)
    })
}

/// Gut, Zealous Fanatic — {4}{R}{R}{W} 5/4; two 2/2 copies.
pub fn gut_zealous_fanatic() -> CardDefinition {
    gut("Gut, Zealous Fanatic", cost(&[w()]), 2, Some((2, 2)), None)
}

/// Gut, Devious Fanatic — {4}{U}{R}{R} 5/4; a 3/3 flying copy.
pub fn gut_devious_fanatic() -> CardDefinition {
    gut("Gut, Devious Fanatic", cost(&[u()]), 1, Some((3, 3)), Some(Keyword::Flying))
}

/// Gut, Brutal Fanatic — {4}{B}{R}{R} 5/4; a 4/4 copy with menace.
pub fn gut_brutal_fanatic() -> CardDefinition {
    gut("Gut, Brutal Fanatic", cost(&[b()]), 1, Some((4, 4)), Some(Keyword::Menace))
}

/// Gut, Furious Fanatic — {4}{R}{R}{R} 5/4; a copy with double strike.
pub fn gut_furious_fanatic() -> CardDefinition {
    gut("Gut, Furious Fanatic", cost(&[r()]), 1, None, Some(Keyword::DoubleStrike))
}

/// Gut, Bestial Fanatic — {4}{R}{R}{G} 5/4; a 5/5 copy with trample.
pub fn gut_bestial_fanatic() -> CardDefinition {
    gut("Gut, Bestial Fanatic", cost(&[g()]), 1, Some((5, 5)), Some(Keyword::Trample))
}

// ── Imoen ──────────────────────────────────────────────────

/// Imoen, Trickster Friend — {1}{U} 2/1, specialize {5}, {3} less with two instant or sorcery cards in your graveyard.
/// Unblockable while attacking alone.
pub fn imoen_trickster_friend() -> CardDefinition {
    let cheaper = |a: ActivatedAbility| ActivatedAbility {
        cost_reduction_if: Some((buried(instant_or_sorcery(), 2), 3)),
        ..a
    };
    let faces = [
        "Imoen, Honorable Trickster",
        "Imoen, Wily Trickster",
        "Imoen, Occult Trickster",
        "Imoen, Chaotic Trickster",
        "Imoen, Wise Trickster",
    ];
    CardDefinition {
        activated_abilities: specialize(cost(&[generic(5)]), faces).into_iter().map(cheaper).collect(),
        static_abilities: vec![stat(
            "Imoen can't be blocked as long as it's attacking alone.",
            StaticEffect::SelfHasKeywordWhile { keyword: Keyword::Unblockable, condition: R::IsAttackingAlone },
        )],
        ..legend(creature(
            "Imoen, Trickster Friend",
            cost(&[generic(1), u()]),
            vec![C::Human, C::Rogue, C::Wizard],
            2,
            1,
        ))
    }
}

/// An unblockable 3/2 that may exile an instant or sorcery card of yours when it connects; if it does, `then`.
fn imoen(name: &'static str, mana: ManaCost, then: Effect) -> CardDefinition {
    face(CardDefinition {
        keywords: vec![Keyword::Unblockable],
        triggered_abilities: vec![on_combat_damage(Effect::MayExileFromYourGraveyard {
            filter: instant_or_sorcery(),
            max: Some(1),
            then: Box::new(then),
        })],
        ..creature(name, mana, vec![C::Human, C::Rogue, C::Wizard], 3, 2)
    })
}

/// Imoen, Honorable Trickster — {1}{W}{U} 3/2; a +1/+1 counter on each creature you control.
pub fn imoen_honorable_trickster() -> CardDefinition {
    imoen("Imoen, Honorable Trickster", cost(&[generic(1), w(), u()]), grow(each(yours(R::Creature)), 1))
}

/// Imoen, Wily Trickster — {1}{U}{U} 3/2; taps an opponent's creature through its next untap step.
pub fn imoen_wily_trickster() -> CardDefinition {
    let freeze = when_you_do(seq(vec![
        Effect::Tap { what: tgt(theirs(R::Creature)) },
        Effect::SkipNextUntap { what: Selector::Target(0) },
    ]));
    imoen("Imoen, Wily Trickster", cost(&[generic(1), u(), u()]), freeze)
}

/// Imoen, Occult Trickster — {1}{U}{B} 3/2; a 2/2 Zombie.
pub fn imoen_occult_trickster() -> CardDefinition {
    imoen("Imoen, Occult Trickster", cost(&[generic(1), u(), b()]), mint(n(1), zombie()))
}

/// Imoen, Chaotic Trickster — {1}{U}{R} 3/2; 2 damage to each opponent.
pub fn imoen_chaotic_trickster() -> CardDefinition {
    imoen("Imoen, Chaotic Trickster", cost(&[generic(1), u(), r()]), dmg(opponents(), n(2)))
}

/// Imoen, Wise Trickster — {1}{G}{U} 3/2; a card and a land play.
pub fn imoen_wise_trickster() -> CardDefinition {
    let more = seq(vec![draw_n(1), Effect::GrantExtraLandPlay { who: PlayerRef::You, count: n(1) }]);
    imoen("Imoen, Wise Trickster", cost(&[generic(1), g(), u()]), more)
}

// ── Jaheira ────────────────────────────────────────────────

fn warded() -> Vec<Keyword> {
    vec![Keyword::HexproofFromCardTypes(vec![CardType::Artifact, CardType::Enchantment])]
}

/// Jaheira, Harper Emissary — {1}{G} 2/3, hexproof from artifacts and enchantments, specialize {2}.
pub fn jaheira_harper_emissary() -> CardDefinition {
    CardDefinition {
        keywords: warded(),
        activated_abilities: specialize(
            cost(&[generic(2)]),
            [
                "Jaheira, Heroic Harper",
                "Jaheira, Insightful Harper",
                "Jaheira, Ruthless Harper",
                "Jaheira, Stirring Harper",
                "Jaheira, Merciful Harper",
            ],
        ),
        ..legend(creature(
            "Jaheira, Harper Emissary",
            cost(&[generic(1), g()]),
            vec![C::Human, C::Elf, C::Druid],
            2,
            3,
        ))
    }
}

/// "Destroy up to one target artifact or enchantment."
fn disenchant() -> Effect {
    up_to(1, R::Artifact.or(R::Enchantment), Effect::Destroy { what: Selector::Target(0) })
}

/// Specializes: `disenchant`, then `then`.
fn jaheira(name: &'static str, mana: ManaCost, effect: Effect) -> CardDefinition {
    face(CardDefinition {
        keywords: warded(),
        triggered_abilities: vec![on_specialize(effect)],
        ..creature(name, mana, vec![C::Human, C::Elf, C::Druid], 3, 4)
    })
}

/// Jaheira, Heroic Harper — {1}{G}{W} 3/4; also a +1/+1 counter on up to two other creatures.
pub fn jaheira_heroic_harper() -> CardDefinition {
    let bolstered = up_to(2, R::Creature.and(R::OtherThanTargetSlot(0)), grow(Selector::Target(0), 1));
    jaheira(
        "Jaheira, Heroic Harper",
        cost(&[generic(1), g(), w()]),
        Effect::SlotGroups(vec![disenchant(), bolstered]),
    )
}

/// Jaheira, Insightful Harper — {1}{G}{U} 3/4; also scry 2.
pub fn jaheira_insightful_harper() -> CardDefinition {
    let scry = Effect::Scry { who: PlayerRef::You, amount: n(2) };
    jaheira("Jaheira, Insightful Harper", cost(&[generic(1), g(), u()]), seq(vec![disenchant(), scry]))
}

/// Jaheira, Ruthless Harper — {1}{B}{G} 3/4; also each opponent loses 3 life.
pub fn jaheira_ruthless_harper() -> CardDefinition {
    let drain = seq(vec![disenchant(), lose(opponents(), 3)]);
    jaheira("Jaheira, Ruthless Harper", cost(&[generic(1), b(), g()]), drain)
}

/// Jaheira, Stirring Harper — {1}{R}{G} 3/4; also a boon: your next creature spell perpetually gets +1/+0 and haste.
pub fn jaheira_stirring_harper() -> CardDefinition {
    let spur = perpetually(
        Selector::TriggerSource,
        Perpetual { pump: Some((n(1), n(0))), keywords: vec![Keyword::Haste], ..Default::default() },
    );
    jaheira(
        "Jaheira, Stirring Harper",
        cost(&[generic(1), r(), g()]),
        seq(vec![disenchant(), boon(you_cast(R::Creature, spur))]),
    )
}

/// Jaheira, Merciful Harper — {1}{G}{G} 3/4; also you gain 4 life.
pub fn jaheira_merciful_harper() -> CardDefinition {
    jaheira("Jaheira, Merciful Harper", cost(&[generic(1), g(), g()]), seq(vec![disenchant(), gain(4)]))
}

// ── Karlach ────────────────────────────────────────────────

/// Karlach, Raging Tiefling — {1}{R} 2/2 first strike. Specialize {6}, from your graveyard too.
pub fn karlach_raging_tiefling() -> CardDefinition {
    let faces = [
        "Karlach, Tiefling Zealot",
        "Karlach, Tiefling Spellrager",
        "Karlach, Tiefling Punisher",
        "Karlach, Tiefling Berserker",
        "Karlach, Tiefling Guardian",
    ];
    let rage = specialize(cost(&[generic(6)]), faces);
    let buried = rage.clone().into_iter().map(|a| ActivatedAbility { from_graveyard: true, ..a });
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        activated_abilities: rage.iter().cloned().chain(buried).collect(),
        ..legend(creature(
            "Karlach, Raging Tiefling",
            cost(&[generic(1), r()]),
            vec![C::Tiefling, C::Barbarian],
            2,
            2,
        ))
    }
}

/// First strike, haste. Specializing from the graveyard brings it back, perpetually unable to block; from anywhere, `then`.
fn karlach(name: &'static str, mana: ManaCost, then: Effect) -> CardDefinition {
    let back = seq(vec![
        Effect::Move { what: Selector::This, to: onto_battlefield(false) },
        perpetual_keywords(Selector::This, vec![Keyword::CantBlock]),
    ]);
    face(CardDefinition {
        keywords: vec![Keyword::FirstStrike, Keyword::Haste],
        triggered_abilities: vec![
            on_self(EventKind::Performed(KeywordAct::SpecializedFromGraveyard), back),
            on_specialize(then),
        ],
        ..creature(name, mana, vec![C::Tiefling, C::Barbarian], 4, 4)
    })
}

/// Karlach, Tiefling Zealot — {1}{R}{W} 4/4; a 2/2 Knight, then your creatures get +1/+1 and haste.
pub fn karlach_tiefling_zealot() -> CardDefinition {
    let all = || each(yours(R::Creature));
    let charge = seq(vec![mint(n(1), knight()), pump(all(), 1, 1), grant_eot(all(), Keyword::Haste)]);
    karlach("Karlach, Tiefling Zealot", cost(&[generic(1), r(), w()]), charge)
}

/// Karlach, Tiefling Spellrager — {1}{U}{R} 4/4; seek an instant or sorcery of mana value 3 or less, free this turn.
pub fn karlach_tiefling_spellrager() -> CardDefinition {
    let find = seq(vec![
        seek(instant_or_sorcery().and(R::ManaValueAtMost(3))),
        playable(crate::card::MayPlayDuration::EndOfThisTurn, true),
    ]);
    karlach("Karlach, Tiefling Spellrager", cost(&[generic(1), u(), r()]), find)
}

/// Karlach, Tiefling Punisher — {1}{B}{R} 4/4; may sacrifice a creature to draw two and cost each opponent 2 life.
pub fn karlach_tiefling_punisher() -> CardDefinition {
    let paid = Predicate::PlayerSacrificedThisResolution(PlayerRef::You);
    let feast = may(
        "Sacrifice a creature?",
        seq(vec![
            Effect::Sacrifice { who: Selector::You, count: n(1), filter: R::Creature },
            when(paid, seq(vec![draw_n(2), lose(opponents(), 2)])),
        ]),
    );
    karlach("Karlach, Tiefling Punisher", cost(&[generic(1), b(), r()]), feast)
}

/// Karlach, Tiefling Berserker — {1}{R}{R} 4/4; an opponent's creature can't block this turn.
pub fn karlach_tiefling_berserker() -> CardDefinition {
    let cow = grant_eot(tgt(theirs(R::Creature)), Keyword::CantBlock);
    karlach("Karlach, Tiefling Berserker", cost(&[generic(1), r(), r()]), cow)
}

/// Karlach, Tiefling Guardian — {1}{R}{G} 4/4; another creature of yours gets +4/+4.
pub fn karlach_tiefling_guardian() -> CardDefinition {
    let guard = pump(tgt(yours(R::Creature.and(R::OtherThanSource))), 4, 4);
    karlach("Karlach, Tiefling Guardian", cost(&[generic(1), r(), g()]), guard)
}

// ── Klement ────────────────────────────────────────────────

/// Klement, Novice Acolyte — {1}{W} 2/2, specialize {2}. Enters: creature cards in your hand perpetually get +1/+1.
pub fn klement_novice_acolyte() -> CardDefinition {
    CardDefinition {
        activated_abilities: specialize(
            cost(&[generic(2)]),
            [
                "Klement, Life Acolyte",
                "Klement, Knowledge Acolyte",
                "Klement, Death Acolyte",
                "Klement, Tempest Acolyte",
                "Klement, Nature Acolyte",
            ],
        ),
        triggered_abilities: vec![etb(perpetual_pump(in_hand(R::Creature), 1, 1))],
        ..legend(creature("Klement, Novice Acolyte", cost(&[generic(1), w()]), vec![C::Tiefling, C::Cleric], 2, 2))
    }
}

fn klement(name: &'static str, pip: ManaCost, p: i32, t: i32, k: Option<Keyword>, ability: TriggeredAbility) -> CardDefinition {
    face(CardDefinition {
        keywords: k.into_iter().collect(),
        triggered_abilities: vec![ability],
        ..creature(name, cost(&[generic(1)]).plus(&pip), vec![C::Tiefling, C::Cleric], p, t)
    })
}

/// Klement, Life Acolyte — {1}{W}{W} 3/3 lifelink; a boon: your next creature enters with a lifelink counter.
pub fn klement_life_acolyte() -> CardDefinition {
    let counter =
        Effect::SpellEntersWithKeywordCounter { what: Selector::TriggerSource, keyword: Keyword::Lifelink };
    let blessing = on_specialize(boon(you_cast(R::Creature, counter)));
    klement("Klement, Life Acolyte", cost(&[w(), w()]), 3, 3, Some(Keyword::Lifelink), blessing)
}

/// Klement, Knowledge Acolyte — {1}{W}{U} 3/4 vigilance; seek three nonland permanent cards, keep one.
pub fn klement_knowledge_acolyte() -> CardDefinition {
    let study = seq(vec![
        seek_n(R::Nonland.and(R::PermanentCard), 3),
        Effect::ChooseOneAmong {
            what: Selector::LastMoved,
            chooser: PlayerRef::You,
            // Not `Noop`: that reads as "any survivor, or none".
            chosen: Box::new(seq(vec![])),
            other: Box::new(Effect::Move {
                what: Selector::SeparatedPile { chosen: false },
                to: into_library(crate::effect::LibraryPosition::Shuffled),
            }),
        },
    ]);
    let k = Some(Keyword::Vigilance);
    klement("Klement, Knowledge Acolyte", cost(&[w(), u()]), 3, 4, k, on_specialize(study))
}

/// Klement, Death Acolyte — {1}{W}{B} 3/3; two 2/2 Zombies.
pub fn klement_death_acolyte() -> CardDefinition {
    klement("Klement, Death Acolyte", cost(&[w(), b()]), 3, 3, None, on_specialize(mint(n(2), zombie())))
}

/// Klement, Tempest Acolyte — {1}{R}{W} 2/3 double strike; damage dealt to it goes to any target.
pub fn klement_tempest_acolyte() -> CardDefinition {
    let spite = on_self(
        EventKind::DealtDamage,
        dmg(crate::effect::shortcut::target_any(), Value::TriggerEventAmount),
    );
    klement("Klement, Tempest Acolyte", cost(&[r(), w()]), 2, 3, Some(Keyword::DoubleStrike), spite)
}

/// Klement, Nature Acolyte — {1}{G}{W} 4/4; leaves the battlefield: a 4/4 Ox.
pub fn klement_nature_acolyte() -> CardDefinition {
    let ox = mint(n(1), token("Ox", 4, 4, vec![Color::Green], vec![C::Ox]));
    let gone = on_self(EventKind::PermanentLeavesBattlefield, ox);
    klement("Klement, Nature Acolyte", cost(&[g(), w()]), 4, 4, None, gone)
}

// ── Lae'zel ────────────────────────────────────────────────

/// Lae'zel, Githyanki Warrior — {3}{W} 2/4 double strike, specialize {1}. Cast: it gains "When an opponent's spell or
/// ability targets this, you may exile it, then return it."
pub fn laezel_githyanki_warrior() -> CardDefinition {
    let blink = Effect::ExileAndReturnToOwner { what: Selector::This };
    let slips = TriggeredAbility {
        event: EventSpec::new(EventKind::BecameTarget, EventScope::OpponentControl),
        effect: may("Exile this creature, then return it?", blink),
    };
    CardDefinition {
        keywords: vec![Keyword::DoubleStrike],
        activated_abilities: specialize(
            cost(&[generic(1)]),
            [
                "Lae'zel, Blessed Warrior",
                "Lae'zel, Illithid Thrall",
                "Lae'zel, Callous Warrior",
                "Lae'zel, Wrathful Warrior",
                "Lae'zel, Primal Warrior",
            ],
        ),
        triggered_abilities: vec![on_cast(Effect::SpellGainsTrigger {
            what: Selector::This,
            trigger: Box::new(slips),
        })],
        ..legend(creature("Lae'zel, Githyanki Warrior", cost(&[generic(3), w()]), vec![C::Gith, C::Warrior], 2, 4))
    }
}

/// A 3/6 double striker; it enters or specializes: `effect`.
fn laezel(name: &'static str, pips: ManaCost, types: Vec<C>, effect: Effect) -> CardDefinition {
    face(CardDefinition {
        keywords: vec![Keyword::DoubleStrike],
        triggered_abilities: vec![etb(effect.clone()), on_specialize(effect)],
        ..creature(name, cost(&[generic(3)]).plus(&pips), types, 3, 6)
    })
}

/// Lae'zel, Blessed Warrior — {3}{W}{W} 3/6; seek a nonland permanent card of mana value 3 or less.
pub fn laezel_blessed_warrior() -> CardDefinition {
    let find = seek(R::Nonland.and(R::PermanentCard).and(R::ManaValueAtMost(3)));
    laezel("Lae'zel, Blessed Warrior", cost(&[w(), w()]), vec![C::Gith, C::Warrior], find)
}

/// Lae'zel, Illithid Thrall — {3}{W}{U} 3/6; a prismatic duplicate of a random creature card in an opponent's library.
pub fn laezel_illithid_thrall() -> CardDefinition {
    let take = from_an_opponents_library(R::Creature);
    laezel("Lae'zel, Illithid Thrall", cost(&[w(), u()]), vec![C::Gith, C::Horror, C::Warrior], take)
}

/// Lae'zel, Callous Warrior — {3}{W}{B} 3/6; up to two creature cards of total mana value 3 or less back from your
/// graveyard.
pub fn laezel_callous_warrior() -> CardDefinition {
    let raise = up_to(
        2,
        R::Creature.and(R::InYourGraveyard).and(R::SlotsTotalManaValueAtMost(3)),
        Effect::Move { what: Selector::Target(0), to: onto_battlefield(false) },
    );
    laezel("Lae'zel, Callous Warrior", cost(&[w(), b()]), vec![C::Gith, C::Warrior], raise)
}

/// Lae'zel, Wrathful Warrior — {3}{R}{W} 3/6; two 1/1 Soldiers.
pub fn laezel_wrathful_warrior() -> CardDefinition {
    laezel("Lae'zel, Wrathful Warrior", cost(&[r(), w()]), vec![C::Gith, C::Warrior], mint(n(2), soldier()))
}

/// Lae'zel, Primal Warrior — {3}{G}{W} 3/6; your other creatures and the creature cards in your hand perpetually get
/// +1/+1.
pub fn laezel_primal_warrior() -> CardDefinition {
    let others = each(yours(R::Creature.and(R::OtherThanSource)));
    let growth = perpetual_pump(Selector::Both(arc(others), arc(in_hand(R::Creature))), 1, 1);
    laezel("Lae'zel, Primal Warrior", cost(&[g(), w()]), vec![C::Gith, C::Warrior], growth)
}
