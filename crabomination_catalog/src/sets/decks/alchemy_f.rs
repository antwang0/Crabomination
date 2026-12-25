//! Arena's legends that specialize, continued: Lukamina to Wyll. Tests in
//! `tests/recent_b/alchemy_f.rs`.

use super::alchemy_e::{etb_cast, knight, soldier};
use super::alchemy_kit::*;
use super::cmdr_kit::{
    act, arc, control_n, creature, discards, dmg, each, end_step, filtered, gain_by, grant_eot, grow, lose,
    may, mint, n, on, pump, pump_by, put, seq, stat, target_player, tap_act, tgt, theirs, to_hand, token, untap,
    up_to, when, you_cast, your_turn, yours,
};
use crate::card::{
    ActivatedAbility, CardDefinition, CounterType, CreatureType as C, EventKind, EventScope, ExileReturnZone, Keyword,
    LandType, Predicate, SelectionRequirement as R, TokenDefinition, TriggeredAbility, WardCost,
};
use crate::effect::shortcut::{etb, on_attack, on_dies};
use crate::effect::{
    DelayedTriggerKind, Duration, Effect, LibraryPosition, LookPick, Perpetual, PlayerRef, Selector, StaticEffect, Value,
};
use crate::mana::{Color, ManaCost, b, cost, g, generic, r, u, w};

fn opponents() -> Selector {
    Selector::Player(PlayerRef::EachOpponent)
}

fn when_you_do(body: Effect) -> Effect {
    Effect::ReflexiveTrigger { body: Box::new(body) }
}

// ── Lukamina ───────────────────────────────────────────────

/// Lukamina, Moon Druid — {2}{G} 2/2, specialize {3} with six lands. Enters, if cast: seek a land card with a basic land
/// type.
pub fn lukamina_moon_druid() -> CardDefinition {
    let faces = [
        "Lukamina, Hawk Form",
        "Lukamina, Crocodile Form",
        "Lukamina, Scorpion Form",
        "Lukamina, Wolf Form",
        "Lukamina, Bear Form",
    ];
    let typed = [LandType::Plains, LandType::Island, LandType::Swamp, LandType::Mountain, LandType::Forest]
        .into_iter()
        .map(R::HasLandType)
        .reduce(|a, b| a.or(b))
        .unwrap_or(R::Land);
    CardDefinition {
        activated_abilities: specialize(cost(&[generic(3)]), faces)
            .into_iter()
            .map(|a| ActivatedAbility { condition: Some(control_n(R::Land, 6)), ..a })
            .collect(),
        triggered_abilities: vec![etb_cast(seek(typed))],
        ..legend(creature("Lukamina, Moon Druid", cost(&[generic(2), g()]), vec![C::Human, C::Druid], 2, 2))
    }
}

/// A 4/4 form that unspecializes and comes back tapped when it dies.
fn lukamina(name: &'static str, pips: ManaCost, form: C, keywords: Vec<Keyword>) -> CardDefinition {
    let reverts = on_dies(seq(vec![
        Effect::Specialize { into: "Lukamina, Moon Druid".into(), quiet: true },
        Effect::Move { what: Selector::This, to: onto_battlefield(true) },
    ]));
    face(CardDefinition {
        keywords,
        triggered_abilities: vec![reverts],
        ..creature(name, cost(&[generic(2)]).plus(&pips), vec![form, C::Druid], 4, 4)
    })
}

/// Lukamina, Hawk Form — {2}{G}{W} 4/4 flying, lifelink.
pub fn lukamina_hawk_form() -> CardDefinition {
    lukamina("Lukamina, Hawk Form", cost(&[g(), w()]), C::Bird, vec![Keyword::Flying, Keyword::Lifelink])
}

/// Lukamina, Crocodile Form — {2}{G}{U} 4/4. Specializes: an opponent's nonland permanent is tapped and stays so while you
/// control it.
pub fn lukamina_crocodile_form() -> CardDefinition {
    let mut d = lukamina("Lukamina, Crocodile Form", cost(&[g(), u()]), C::Crocodile, vec![]);
    d.triggered_abilities.push(on_specialize(Effect::TapAndLockWhileSourcePresent {
        what: tgt(theirs(R::Permanent.and(R::Nonland))),
        while_you_control: true,
    }));
    d
}

/// Lukamina, Scorpion Form — {2}{B}{G} 4/4 deathtouch, must be blocked.
pub fn lukamina_scorpion_form() -> CardDefinition {
    let keywords = vec![Keyword::Deathtouch, Keyword::MustBeBlocked];
    lukamina("Lukamina, Scorpion Form", cost(&[b(), g()]), C::Scorpion, keywords)
}

/// Lukamina, Wolf Form — {2}{R}{G} 4/4 menace. Specializes or attacks: a 2/2 Wolf.
pub fn lukamina_wolf_form() -> CardDefinition {
    let wolf = || mint(n(1), token("Wolf", 2, 2, vec![Color::Green], vec![C::Wolf]));
    let mut d = lukamina("Lukamina, Wolf Form", cost(&[r(), g()]), C::Wolf, vec![Keyword::Menace]);
    d.triggered_abilities.extend([on_specialize(wolf()), on_attack(wolf())]);
    d
}

/// Lukamina, Bear Form — {2}{G}{G} 4/4 trample. Your other creatures get +1/+1 and trample.
pub fn lukamina_bear_form() -> CardDefinition {
    let others = || each(yours(R::Creature.and(R::OtherThanSource)));
    CardDefinition {
        static_abilities: vec![
            stat(
                "Other creatures you control get +1/+1.",
                StaticEffect::PumpPT { applies_to: others(), power: 1, toughness: 1 },
            ),
            stat(
                "Other creatures you control have trample.",
                StaticEffect::GrantKeyword { applies_to: others(), keyword: Keyword::Trample },
            ),
        ],
        ..lukamina("Lukamina, Bear Form", cost(&[g(), g()]), C::Bear, vec![Keyword::Trample])
    }
}

// ── Lulu ───────────────────────────────────────────────────

/// Lulu, Forgetful Hollyphant — {2}{W} 1/3 flier, specialize {2}. Enters: a boon, your next creature spell without flying
/// perpetually gains it.
pub fn lulu_forgetful_hollyphant() -> CardDefinition {
    let lifted = you_cast(
        R::Creature.and(R::HasKeyword(Keyword::Flying).negate()),
        perpetual_keywords(Selector::TriggerSource, vec![Keyword::Flying]),
    );
    CardDefinition {
        keywords: vec![Keyword::Flying],
        activated_abilities: specialize(
            cost(&[generic(2)]),
            [
                "Lulu, Helpful Hollyphant",
                "Lulu, Curious Hollyphant",
                "Lulu, Vengeful Hollyphant",
                "Lulu, Inspiring Hollyphant",
                "Lulu, Wild Hollyphant",
            ],
        ),
        triggered_abilities: vec![etb(boon(lifted))],
        ..legend(creature(
            "Lulu, Forgetful Hollyphant",
            cost(&[generic(2), w()]),
            vec![C::Elephant, C::Angel],
            1,
            3,
        ))
    }
}

/// Another creature with flying.
fn wing() -> R {
    R::Creature.and(R::HasKeyword(Keyword::Flying)).and(R::OtherThanSource)
}

/// How many of them attacked, fixed as it triggers (CR 603.2).
fn that_many() -> Value {
    Value::TriggerEventAmount
}

/// A 2/4 flier. "Whenever you attack with one or more other creatures with flying, …"
fn lulu(name: &'static str, pips: ManaCost, effect: Effect) -> CardDefinition {
    face(CardDefinition {
        keywords: vec![Keyword::Flying],
        triggered_abilities: vec![filtered(
            on(EventKind::YouAttack, EventScope::YourControl, effect),
            Predicate::AttackedWithCreatureMatching { who: PlayerRef::You, filter: wing() },
        )],
        ..creature(name, cost(&[generic(2)]).plus(&pips), vec![C::Elephant, C::Angel], 2, 4)
    })
}

/// Lulu, Helpful Hollyphant — {2}{W}{W} 2/4; gain twice that many life.
pub fn lulu_helpful_hollyphant() -> CardDefinition {
    let twice = Value::Times(arc(that_many()), arc(n(2)));
    lulu("Lulu, Helpful Hollyphant", cost(&[w(), w()]), gain_by(twice))
}

/// Lulu, Curious Hollyphant — {2}{W}{U} 2/4; draw that many, then discard one.
pub fn lulu_curious_hollyphant() -> CardDefinition {
    let peek = Effect::Draw { who: Selector::You, amount: that_many() };
    lulu(
        "Lulu, Curious Hollyphant",
        cost(&[w(), u()]),
        seq(vec![peek, discards(Selector::You, 1, false)]),
    )
}

/// Lulu, Vengeful Hollyphant — {2}{W}{B} 2/4; each opponent loses that much life and you gain as much.
pub fn lulu_vengeful_hollyphant() -> CardDefinition {
    let toll = Effect::LoseLife { who: opponents(), amount: that_many() };
    lulu("Lulu, Vengeful Hollyphant", cost(&[w(), b()]), seq(vec![toll, gain_by(that_many())]))
}

/// Lulu, Inspiring Hollyphant — {2}{R}{W} 2/4; that many 1/1 Soldiers, attacking.
pub fn lulu_inspiring_hollyphant() -> CardDefinition {
    let charge = Effect::CreateTokenAttacking {
        who: PlayerRef::You,
        count: that_many(),
        definition: arc(soldier()),
        cleanup: Default::default(),
        defender: None,
    };
    lulu("Lulu, Inspiring Hollyphant", cost(&[r(), w()]), charge)
}

/// Lulu, Wild Hollyphant — {2}{G}{W} 2/4; those creatures get +2/+2.
pub fn lulu_wild_hollyphant() -> CardDefinition {
    lulu("Lulu, Wild Hollyphant", cost(&[g(), w()]), pump(each(yours(wing().and(R::IsAttacking))), 2, 2))
}

// ── Rasaad ─────────────────────────────────────────────────

/// Rasaad, Monk of Selûne — {2}{W} 2/2, specialize {5}. Enters: exile an opponent's creature until it leaves.
pub fn rasaad_monk_of_selune() -> CardDefinition {
    CardDefinition {
        activated_abilities: specialize(
            cost(&[generic(5)]),
            [
                "Rasaad, Radiant Monk",
                "Rasaad, Dragon Monk",
                "Rasaad, Shadow Monk",
                "Rasaad, Warrior Monk",
                "Rasaad, Sylvan Monk",
            ],
        ),
        triggered_abilities: vec![etb(Effect::ExileUntilSourceLeaves {
            what: tgt(theirs(R::Creature)),
            return_to: ExileReturnZone::Battlefield,
        })],
        ..legend(creature("Rasaad, Monk of Selûne", cost(&[generic(2), w()]), vec![C::Human, C::Monk], 2, 2))
    }
}

fn rasaad(name: &'static str, pips: ManaCost, ability: TriggeredAbility) -> CardDefinition {
    face(CardDefinition {
        triggered_abilities: vec![ability],
        ..creature(name, cost(&[generic(2)]).plus(&pips), vec![C::Human, C::Monk], 4, 4)
    })
}

/// Rasaad, Radiant Monk — {2}{W}{W} 4/4; a creature card exiled with it perpetually becomes a 1/1 without abilities.
pub fn rasaad_radiant_monk() -> CardDefinition {
    let humbled = Perpetual { loses_abilities: true, base_pt: Some((n(1), n(1))), ..Default::default() };
    let what = tgt(R::InExile.and(R::Creature).and(R::ExiledWithSource));
    rasaad("Rasaad, Radiant Monk", cost(&[w(), w()]), on_specialize(perpetually(what, humbled)))
}

/// Rasaad, Dragon Monk — {2}{W}{U} 4/4; dies: two 1/1 flying Faerie Dragons.
pub fn rasaad_dragon_monk() -> CardDefinition {
    let drake = TokenDefinition {
        keywords: vec![Keyword::Flying],
        ..token("Faerie Dragon", 1, 1, vec![Color::Blue], vec![C::Faerie, C::Dragon])
    };
    rasaad("Rasaad, Dragon Monk", cost(&[w(), u()]), on_dies(mint(n(2), drake)))
}

/// Rasaad, Shadow Monk — {2}{W}{B} 4/4; dies: a 4/1 Skeleton with menace.
pub fn rasaad_shadow_monk() -> CardDefinition {
    let bones = TokenDefinition {
        keywords: vec![Keyword::Menace],
        ..token("Skeleton", 4, 1, vec![Color::Black], vec![C::Skeleton])
    };
    rasaad("Rasaad, Shadow Monk", cost(&[w(), b()]), on_dies(mint(n(1), bones)))
}

/// Rasaad, Warrior Monk — {2}{R}{W} 4/4; dies: three 1/1 Soldiers.
pub fn rasaad_warrior_monk() -> CardDefinition {
    rasaad("Rasaad, Warrior Monk", cost(&[r(), w()]), on_dies(mint(n(3), soldier())))
}

/// Rasaad, Sylvan Monk — {2}{G}{W} 4/4; dies: two 2/2 Boars.
pub fn rasaad_sylvan_monk() -> CardDefinition {
    let boar = token("Boar", 2, 2, vec![Color::Green], vec![C::Boar]);
    rasaad("Rasaad, Sylvan Monk", cost(&[g(), w()]), on_dies(mint(n(2), boar)))
}

// ── Sarevok ────────────────────────────────────────────────

/// "At the beginning of combat on your turn, target creature you control [gains `keyword` and] gets +X/+0, where X is the
/// number of [filter] cards in your graveyard."
fn empowers(filter: R, keyword: Option<Keyword>) -> TriggeredAbility {
    let x = Value::CardsInGraveyardMatching { who: PlayerRef::You, filter };
    let mut steps = vec![pump_by(tgt(yours(R::Creature)), x, n(0))];
    steps.extend(keyword.map(|k| grant_eot(Selector::Target(0), k)));
    begin_combat(seq(steps))
}

/// Sarevok the Usurper — {3}{B} 3/3, specialize {3}. Your combat: a creature of yours gets +X/+0, X the creature cards in
/// your graveyard.
pub fn sarevok_the_usurper() -> CardDefinition {
    CardDefinition {
        activated_abilities: specialize(
            cost(&[generic(3)]),
            [
                "Sarevok, Divine Usurper",
                "Sarevok, Deceitful Usurper",
                "Sarevok, Deadly Usurper",
                "Sarevok, Ferocious Usurper",
                "Sarevok, Mighty Usurper",
            ],
        ),
        triggered_abilities: vec![empowers(R::Creature, None)],
        ..legend(creature("Sarevok the Usurper", cost(&[generic(3), b()]), vec![C::Human, C::Knight], 3, 3))
    }
}

/// A 4/4 with the keyword it lends.
fn sarevok(name: &'static str, pips: ManaCost, counts: R, keyword: Option<Keyword>) -> CardDefinition {
    face(CardDefinition {
        keywords: keyword.iter().cloned().collect(),
        triggered_abilities: vec![empowers(counts, keyword)],
        ..creature(name, cost(&[generic(3)]).plus(&pips), vec![C::Human, C::Knight], 4, 4)
    })
}

/// Sarevok, Divine Usurper — {3}{W}{B} 4/4 first strike, which it lends.
pub fn sarevok_divine_usurper() -> CardDefinition {
    sarevok("Sarevok, Divine Usurper", cost(&[w(), b()]), R::Creature, Some(Keyword::FirstStrike))
}

/// Sarevok, Deceitful Usurper — {3}{U}{B} 4/4; instant and sorcery cards count too.
pub fn sarevok_deceitful_usurper() -> CardDefinition {
    sarevok("Sarevok, Deceitful Usurper", cost(&[u(), b()]), R::Creature.or(instant_or_sorcery()), None)
}

/// Sarevok, Deadly Usurper — {3}{B}{B} 4/4. Specializes: seek a creature card into your graveyard, with two duplicates.
pub fn sarevok_deadly_usurper() -> CardDefinition {
    let mut d = sarevok("Sarevok, Deadly Usurper", cost(&[b(), b()]), R::Creature, None);
    d.triggered_abilities.insert(
        0,
        on_specialize(seq(vec![
            seek_to(R::Creature, n(1), crate::effect::ZoneDest::Graveyard),
            conjures(
                crate::effect::Conjured::DuplicateOf(Selector::LastMoved),
                n(2),
                crate::effect::ZoneDest::Graveyard,
            ),
        ])),
    );
    d
}

/// Sarevok, Ferocious Usurper — {3}{B}{R} 4/4 menace, which it lends.
pub fn sarevok_ferocious_usurper() -> CardDefinition {
    sarevok("Sarevok, Ferocious Usurper", cost(&[b(), r()]), R::Creature, Some(Keyword::Menace))
}

/// Sarevok, Mighty Usurper — {3}{B}{G} 4/4 trample, which it lends.
pub fn sarevok_mighty_usurper() -> CardDefinition {
    sarevok("Sarevok, Mighty Usurper", cost(&[b(), g()]), R::Creature, Some(Keyword::Trample))
}

// ── Shadowheart ────────────────────────────────────────────

/// "At the beginning of your end step, this deals 1 damage to each player."
fn loss() -> TriggeredAbility {
    end_step(dmg(Selector::Player(PlayerRef::EachPlayer), n(1)))
}

/// Shadowheart, Sharran Cleric — {1}{B} 2/2 deathtouch. Specialize {2} once a player is at 13 or less life. Your end step:
/// 1 damage to each player.
pub fn shadowheart_sharran_cleric() -> CardDefinition {
    let faces = [
        "Shadowheart, Cleric of Order",
        "Shadowheart, Cleric of Trickery",
        "Shadowheart, Cleric of Graves",
        "Shadowheart, Cleric of War",
        "Shadowheart, Cleric of Twilight",
    ];
    let low = Predicate::ValueAtMost(Value::LowestLifeTotal, n(13));
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        activated_abilities: specialize(cost(&[generic(2)]), faces)
            .into_iter()
            .map(|a| ActivatedAbility { condition: Some(low.clone()), ..a })
            .collect(),
        triggered_abilities: vec![loss()],
        ..legend(creature(
            "Shadowheart, Sharran Cleric",
            cost(&[generic(1), b()]),
            vec![C::Human, C::Elf, C::Cleric],
            2,
            2,
        ))
    }
}

/// A 4/4 with deathtouch, the end step ping, and "Whenever you lose life during your turn, [suffer]"
fn shadowheart(name: &'static str, pips: ManaCost, suffer: Option<Effect>) -> CardDefinition {
    let grief = suffer.map(|e| filtered(on(EventKind::LifeLost, EventScope::YourControl, e), your_turn()));
    face(CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: std::iter::once(loss()).chain(grief).collect(),
        ..creature(name, cost(&[generic(1)]).plus(&pips), vec![C::Human, C::Elf, C::Cleric], 4, 4)
    })
}

/// Shadowheart, Cleric of Order — {1}{W}{B} 4/4; losing life makes a 2/2 Knight.
pub fn shadowheart_cleric_of_order() -> CardDefinition {
    shadowheart("Shadowheart, Cleric of Order", cost(&[w(), b()]), Some(mint(n(1), knight())))
}

/// Shadowheart, Cleric of Trickery — {1}{U}{B} 4/4; losing life draws a card.
pub fn shadowheart_cleric_of_trickery() -> CardDefinition {
    shadowheart("Shadowheart, Cleric of Trickery", cost(&[u(), b()]), Some(draw_n(1)))
}

/// Shadowheart, Cleric of Graves — {1}{B}{B} 4/4 lifelink.
pub fn shadowheart_cleric_of_graves() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch, Keyword::Lifelink],
        ..shadowheart("Shadowheart, Cleric of Graves", cost(&[b(), b()]), None)
    }
}

/// Shadowheart, Cleric of War — {1}{B}{R} 4/4; losing life deals that much to each opponent.
pub fn shadowheart_cleric_of_war() -> CardDefinition {
    let share = dmg(opponents(), Value::TriggerEventAmount);
    shadowheart("Shadowheart, Cleric of War", cost(&[b(), r()]), Some(share))
}

/// Shadowheart, Cleric of Twilight — {1}{B}{G} 4/4, can't be blocked by power 2 or less; losing life grows it.
pub fn shadowheart_cleric_of_twilight() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch, Keyword::CantBeBlockedByPowerAtMost(2)],
        ..shadowheart("Shadowheart, Cleric of Twilight", cost(&[b(), g()]), Some(grow(Selector::This, 1)))
    }
}

// ── Skanos ─────────────────────────────────────────────────

/// "Whenever this attacks, another target attacking creature [does `first` and] gets +X/+0, where X is its power."
fn inspires(first: impl Fn(Selector) -> Option<Effect>) -> TriggeredAbility {
    let ally = || tgt(R::Creature.and(R::IsAttacking).and(R::OtherThanSource));
    let surge = pump_by(ally(), Value::NonNeg(arc(Value::PowerOf(arc(Selector::This)))), n(0));
    on_attack(seq(first(ally()).into_iter().chain([surge]).collect()))
}

/// Skanos, Dragon Vassal — {4}{G} 4/4, specialize {4}. Attacks: another attacker gets +X/+0, X its power.
pub fn skanos_dragon_vassal() -> CardDefinition {
    CardDefinition {
        activated_abilities: specialize(
            cost(&[generic(4)]),
            [
                "Skanos, White Dragon Vassal",
                "Skanos, Blue Dragon Vassal",
                "Skanos, Black Dragon Vassal",
                "Skanos, Red Dragon Vassal",
                "Skanos, Green Dragon Vassal",
            ],
        ),
        triggered_abilities: vec![inspires(|_| None)],
        ..legend(creature("Skanos, Dragon Vassal", cost(&[generic(4), g()]), vec![C::Dragon, C::Ranger], 4, 4))
    }
}

fn skanos(name: &'static str, pips: ManaCost, size: i32, keyword: Keyword) -> CardDefinition {
    face(CardDefinition {
        keywords: vec![keyword.clone()],
        triggered_abilities: vec![inspires(|ally| {
            Some(if keyword == Keyword::Vigilance { untap(ally) } else { grant_eot(ally, keyword.clone()) })
        })],
        ..creature(name, cost(&[generic(4)]).plus(&pips), vec![C::Dragon, C::Ranger], size, size)
    })
}

/// Skanos, White Dragon Vassal — {4}{G}{W} 4/4 lifelink, which it lends.
pub fn skanos_white_dragon_vassal() -> CardDefinition {
    skanos("Skanos, White Dragon Vassal", cost(&[g(), w()]), 4, Keyword::Lifelink)
}

/// Skanos, Blue Dragon Vassal — {4}{G}{U} 4/4 flying, which it lends.
pub fn skanos_blue_dragon_vassal() -> CardDefinition {
    skanos("Skanos, Blue Dragon Vassal", cost(&[g(), u()]), 4, Keyword::Flying)
}

/// Skanos, Black Dragon Vassal — {4}{B}{G} 5/5 menace, which it lends.
pub fn skanos_black_dragon_vassal() -> CardDefinition {
    skanos("Skanos, Black Dragon Vassal", cost(&[b(), g()]), 5, Keyword::Menace)
}

/// Skanos, Red Dragon Vassal — {4}{R}{G} 5/5 first strike, which it lends.
pub fn skanos_red_dragon_vassal() -> CardDefinition {
    skanos("Skanos, Red Dragon Vassal", cost(&[r(), g()]), 5, Keyword::FirstStrike)
}

/// Skanos, Green Dragon Vassal — {4}{G}{G} 6/6 vigilance; untaps the other attacker.
pub fn skanos_green_dragon_vassal() -> CardDefinition {
    skanos("Skanos, Green Dragon Vassal", cost(&[g(), g()]), 6, Keyword::Vigilance)
}

// ── Vhal ───────────────────────────────────────────────────

fn loot() -> Effect {
    seq(vec![draw_n(1), discards(Selector::You, 1, false)])
}

/// Vhal, Eager Scholar — {2}{U} 2/2, specialize {5}. {T}: loot, and a study counter on it.
pub fn vhal_eager_scholar() -> CardDefinition {
    let mut activated_abilities = specialize(
        cost(&[generic(5)]),
        [
            "Vhal, Scholar of Tactics",
            "Vhal, Scholar of Prophecy",
            "Vhal, Scholar of Mortality",
            "Vhal, Scholar of Elements",
            "Vhal, Scholar of Creation",
        ],
    );
    activated_abilities.insert(0, tap_act(cost(&[]), seq(vec![loot(), put(Selector::This, CounterType::Study, 1)])));
    CardDefinition {
        activated_abilities,
        ..legend(creature("Vhal, Eager Scholar", cost(&[generic(2), u()]), vec![C::Human, C::Wizard], 2, 2))
    }
}

/// A 4/4 looter. Specializes: remove all study counters, X of them, then `then`.
fn vhal(name: &'static str, pips: ManaCost, then: Effect) -> CardDefinition {
    let lore = || Value::CountersOn { what: arc(Selector::This), kind: CounterType::Study };
    let shed = Effect::RemoveCounter { what: Selector::This, kind: CounterType::Study, amount: Value::XFromCost };
    let recall = Effect::WithX { x: lore(), body: Box::new(seq(vec![shed, then])) };
    face(CardDefinition {
        triggered_abilities: vec![on_specialize(recall)],
        activated_abilities: vec![tap_act(cost(&[]), loot())],
        ..creature(name, cost(&[generic(2)]).plus(&pips), vec![C::Human, C::Wizard], 4, 4)
    })
}

/// Vhal, Scholar of Tactics — {2}{W}{U} 4/4; distributes X +1/+1 counters.
pub fn vhal_scholar_of_tactics() -> CardDefinition {
    let drill = when_you_do(Effect::DistributeCounters {
        total: Value::XFromCost,
        counter: CounterType::PlusOnePlusOne,
        filter: R::Creature,
        max_targets: 20,
    });
    vhal("Vhal, Scholar of Tactics", cost(&[w(), u()]), drill)
}

/// Vhal, Scholar of Prophecy — {2}{U}{U} 4/4; looks at the top X, one to hand.
pub fn vhal_scholar_of_prophecy() -> CardDefinition {
    let scan = Effect::LookPickToHand(Box::new(LookPick {
        who: PlayerRef::You,
        count: Value::XFromCost,
        rest_bottom_random: true,
        ..Default::default()
    }));
    vhal("Vhal, Scholar of Prophecy", cost(&[u(), u()]), scan)
}

/// Vhal, Scholar of Mortality — {2}{U}{B} 4/4; a creature card of mana value X or less from any graveyard, under your
/// control.
pub fn vhal_scholar_of_mortality() -> CardDefinition {
    let raise = when_you_do(Effect::Move {
        what: tgt(R::Creature.and(R::InGraveyard).and(R::ManaValueAtMostXFromCost)),
        to: onto_battlefield(false),
    });
    vhal("Vhal, Scholar of Mortality", cost(&[u(), b()]), raise)
}

/// Vhal, Scholar of Elements — {2}{U}{R} 4/4; X damage to an opponent's creature or planeswalker.
pub fn vhal_scholar_of_elements() -> CardDefinition {
    let blast = when_you_do(dmg(tgt(theirs(R::Creature.or(R::Planeswalker))), Value::XFromCost));
    vhal("Vhal, Scholar of Elements", cost(&[u(), r()]), blast)
}

/// Vhal, Scholar of Creation — {2}{G}{U} 4/4; seeks two creature cards of mana value X or less, one onto the battlefield
/// and the other shuffled away.
pub fn vhal_scholar_of_creation() -> CardDefinition {
    let pile = |chosen| Selector::SeparatedPile { chosen };
    let summon = seq(vec![
        seek_n(R::Creature.and(R::ManaValueAtMostXFromCost), 2),
        Effect::ChooseOneAmong {
            what: Selector::LastMoved,
            chooser: PlayerRef::You,
            chosen: Box::new(Effect::Move { what: pile(true), to: onto_battlefield(false) }),
            other: Box::new(Effect::Move { what: pile(false), to: into_library(LibraryPosition::Shuffled) }),
        },
    ]);
    vhal("Vhal, Scholar of Creation", cost(&[g(), u()]), summon)
}

// ── Viconia ────────────────────────────────────────────────

/// "{1}: Exile target card from a graveyard."
fn robs_graves() -> ActivatedAbility {
    act(cost(&[generic(1)]), Effect::ExileWithSource { what: tgt(R::InGraveyard) })
}

/// Viconia, Nightsinger's Disciple — {1}{B} 2/3, specialize {2}. {1}: exile a card from a graveyard.
pub fn viconia_nightsingers_disciple() -> CardDefinition {
    let mut activated_abilities = specialize(
        cost(&[generic(2)]),
        [
            "Viconia, Disciple of Rebirth",
            "Viconia, Disciple of Arcana",
            "Viconia, Disciple of Blood",
            "Viconia, Disciple of Violence",
            "Viconia, Disciple of Strength",
        ],
    );
    activated_abilities.insert(0, robs_graves());
    CardDefinition {
        activated_abilities,
        ..legend(creature(
            "Viconia, Nightsinger's Disciple",
            cost(&[generic(1), b()]),
            vec![C::Elf, C::Cleric],
            2,
            3,
        ))
    }
}

fn exiled_card(filter: R) -> R {
    R::InExile.and(filter).and(R::ExiledWithSource)
}

/// A 3/4 grave robber. Specializes: a prismatic duplicate of a creature card exiled with it, perpetually changed too.
fn viconia(name: &'static str, pips: ManaCost, change: Perpetual, then: Effect) -> CardDefinition {
    let mut change = change;
    change.keywords.push(Keyword::Prismatic);
    let recall = seq(vec![
        duplicate(tgt(exiled_card(R::Creature)), to_your_hand()),
        perpetually(Selector::LastMoved, change),
        then,
    ]);
    viconia_face(name, pips, recall)
}

fn viconia_face(name: &'static str, pips: ManaCost, effect: Effect) -> CardDefinition {
    face(CardDefinition {
        triggered_abilities: vec![on_specialize(effect)],
        activated_abilities: vec![robs_graves()],
        ..creature(name, cost(&[generic(1)]).plus(&pips), vec![C::Elf, C::Cleric], 3, 4)
    })
}

/// Viconia, Disciple of Rebirth — {1}{W}{B} 3/4; one of mana value 3 or less may go onto the battlefield.
pub fn viconia_disciple_of_rebirth() -> CardDefinition {
    let small = Predicate::EntityMatches { what: Selector::LastMoved, filter: R::ManaValueAtMost(3) };
    let put = Effect::Move { what: Selector::LastMoved, to: onto_battlefield(false) };
    viconia(
        "Viconia, Disciple of Rebirth",
        cost(&[w(), b()]),
        Perpetual::default(),
        when(small, may("Put it onto the battlefield?", put)),
    )
}

/// Viconia, Disciple of Arcana — {1}{U}{B} 3/4; duplicates of up to one creature card and one instant or sorcery card.
pub fn viconia_disciple_of_arcana() -> CardDefinition {
    let one = |filter: R| up_to(1, exiled_card(filter), prismatic_duplicate(Selector::Target(0)));
    viconia_face(
        "Viconia, Disciple of Arcana",
        cost(&[u(), b()]),
        Effect::SlotGroups(vec![one(R::Creature), one(instant_or_sorcery())]),
    )
}

/// Viconia, Disciple of Blood — {1}{B}{B} 3/4; the duplicate drains each opponent for 2 as it enters.
pub fn viconia_disciple_of_blood() -> CardDefinition {
    let drain = etb(seq(vec![lose(opponents(), 2), super::cmdr_kit::gain(2)]));
    let change = Perpetual { triggered: vec![drain], ..Default::default() };
    viconia("Viconia, Disciple of Blood", cost(&[b(), b()]), change, Effect::Noop)
}

/// Viconia, Disciple of Violence — {1}{B}{R} 3/4; the duplicate gets +1/+0 and haste.
pub fn viconia_disciple_of_violence() -> CardDefinition {
    let change = Perpetual { pump: Some((n(1), n(0))), keywords: vec![Keyword::Haste], ..Default::default() };
    viconia("Viconia, Disciple of Violence", cost(&[b(), r()]), change, Effect::Noop)
}

/// Viconia, Disciple of Strength — {1}{B}{G} 3/4; the duplicate gets +2/+2.
pub fn viconia_disciple_of_strength() -> CardDefinition {
    let change = Perpetual { pump: Some((n(2), n(2))), ..Default::default() };
    viconia("Viconia, Disciple of Strength", cost(&[b(), g()]), change, Effect::Noop)
}

// ── Wilson ─────────────────────────────────────────────────

fn ward_two() -> Keyword {
    Keyword::Ward(WardCost::generic(2))
}

/// Wilson, Bear Comrade — {1}{G} 2/2 reach, trample, ward {2}, specialize {4}.
pub fn wilson_bear_comrade() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Reach, Keyword::Trample, ward_two()],
        activated_abilities: specialize(
            cost(&[generic(4)]),
            [
                "Wilson, Urbane Bear",
                "Wilson, Subtle Bear",
                "Wilson, Fearsome Bear",
                "Wilson, Ardent Bear",
                "Wilson, Majestic Bear",
            ],
        ),
        ..legend(creature("Wilson, Bear Comrade", cost(&[generic(1), g()]), vec![C::Bear, C::Warrior], 2, 2))
    }
}

/// Reach, trample, ward {2} and `own`; its mana cost exiles it from your graveyard to give a creature `change` for good.
fn wilson(name: &'static str, pips: ManaCost, pt: (i32, i32), own: Option<Keyword>, change: Perpetual) -> CardDefinition {
    let mana = cost(&[generic(1)]).plus(&pips);
    let mentor = ActivatedAbility {
        from_graveyard: true,
        exile_self_cost: true,
        sorcery_speed: true,
        ..act(mana.clone(), perpetually(tgt(yours(R::Creature)), change))
    };
    face(CardDefinition {
        keywords: [Keyword::Reach, Keyword::Trample, ward_two()].into_iter().chain(own).collect(),
        activated_abilities: vec![mentor],
        ..creature(name, mana, vec![C::Bear, C::Warrior], pt.0, pt.1)
    })
}

/// A Wilson that teaches the keyword it has.
fn tutor(name: &'static str, pips: ManaCost, pt: (i32, i32), k: Keyword) -> CardDefinition {
    wilson(name, pips, pt, Some(k.clone()), Perpetual { keywords: vec![k], ..Default::default() })
}

/// Wilson, Urbane Bear — {1}{G}{W} 3/4 lifelink.
pub fn wilson_urbane_bear() -> CardDefinition {
    tutor("Wilson, Urbane Bear", cost(&[g(), w()]), (3, 4), Keyword::Lifelink)
}

/// Wilson, Subtle Bear — {1}{G}{U} 3/3, unblockable.
pub fn wilson_subtle_bear() -> CardDefinition {
    tutor("Wilson, Subtle Bear", cost(&[g(), u()]), (3, 3), Keyword::Unblockable)
}

/// Wilson, Fearsome Bear — {1}{B}{G} 4/4 menace.
pub fn wilson_fearsome_bear() -> CardDefinition {
    tutor("Wilson, Fearsome Bear", cost(&[b(), g()]), (4, 4), Keyword::Menace)
}

/// Wilson, Ardent Bear — {1}{R}{G} 2/3 double strike.
pub fn wilson_ardent_bear() -> CardDefinition {
    tutor("Wilson, Ardent Bear", cost(&[r(), g()]), (2, 3), Keyword::DoubleStrike)
}

/// Wilson, Majestic Bear — {1}{G}{G} 5/5; gives +1/+1, reach, trample and ward {2}.
pub fn wilson_majestic_bear() -> CardDefinition {
    let change = Perpetual {
        pump: Some((n(1), n(1))),
        keywords: vec![Keyword::Reach, Keyword::Trample, ward_two()],
        ..Default::default()
    };
    wilson("Wilson, Majestic Bear", cost(&[g(), g()]), (5, 5), None, change)
}

// ── Wyll ───────────────────────────────────────────────────

/// Wyll, Pact-Bound Duelist — {3}{R}{R} 4/4, specialize {2}. Enters: an opponent's artifact or creature of mana value 4 or
/// less is yours until the end of your next turn.
pub fn wyll_pact_bound_duelist() -> CardDefinition {
    let prize = theirs(R::Artifact.or(R::Creature)).and(R::ManaValueAtMost(4));
    CardDefinition {
        activated_abilities: specialize(
            cost(&[generic(2)]),
            [
                "Wyll of the Celestial Pact",
                "Wyll of the Elder Pact",
                "Wyll of the Fiend Pact",
                "Wyll of the Blade Pact",
                "Wyll of the Fey Pact",
            ],
        ),
        triggered_abilities: vec![etb(Effect::GainControl {
            what: tgt(prize),
            to: None,
            duration: Duration::UntilEndOfYourNextTurn,
        })],
        ..legend(creature(
            "Wyll, Pact-Bound Duelist",
            cost(&[generic(3), r(), r()]),
            vec![C::Human, C::Warlock],
            4,
            4,
        ))
    }
}

/// Specializes: you may sacrifice another creature or an artifact to `then`.
fn wyll(name: &'static str, pip: ManaCost, then: Effect) -> CardDefinition {
    let pact = Effect::MaySacrifice {
        description: "Sacrifice another creature or an artifact?".into(),
        filter: R::Creature.and(R::OtherThanSource).or(R::Artifact),
        count: n(1),
        then: Box::new(then),
        else_: None,
    };
    face(CardDefinition {
        triggered_abilities: vec![on_specialize(pact)],
        ..creature(name, cost(&[generic(3), r(), r()]).plus(&pip), vec![C::Human, C::Warlock], 5, 5)
    })
}

/// Wyll of the Celestial Pact — {3}{R}{R}{W} 5/5; a creature card back from your graveyard, hasty, and sacrificed at your
/// next end step if its mana value is 4 or more.
pub fn wyll_of_the_celestial_pact() -> CardDefinition {
    let doomed = Predicate::EntityMatches { what: Selector::Target(0), filter: R::ManaValueAtLeast(4) };
    let raise = when_you_do(seq(vec![
        Effect::Move { what: tgt(R::Creature.and(R::InYourGraveyard)), to: onto_battlefield(false) },
        Effect::GrantKeyword { what: Selector::Target(0), keyword: Keyword::Haste, duration: Duration::Permanent },
        when(
            doomed,
            Effect::DelayUntil {
                kind: DelayedTriggerKind::YourNextEndStep,
                body: Box::new(Effect::SacrificePermanent { what: Selector::Target(0) }),
            },
        ),
    ]));
    wyll("Wyll of the Celestial Pact", cost(&[w()]), raise)
}

/// Wyll of the Elder Pact — {3}{U}{R}{R} 5/5; an instant or sorcery card back to your hand.
pub fn wyll_of_the_elder_pact() -> CardDefinition {
    let recall = when_you_do(to_hand(tgt(instant_or_sorcery().and(R::InYourGraveyard))));
    wyll("Wyll of the Elder Pact", cost(&[u()]), recall)
}

/// Wyll of the Fiend Pact — {3}{B}{R}{R} 5/5; three cards unless target opponent pays 5 life.
pub fn wyll_of_the_fiend_pact() -> CardDefinition {
    let bargain = Effect::UnlessPlayerPays {
        who: PlayerRef::Target(0),
        cost: WardCost::Life(5),
        then: Box::new(draw_n(3)),
        if_paid: None,
    };
    wyll("Wyll of the Fiend Pact", cost(&[b()]), when_you_do(target_player(R::OpponentPlayer, bargain)))
}

/// Wyll of the Blade Pact — {3}{R}{R}{R} 5/5; it untaps, and another combat and main phase follow.
pub fn wyll_of_the_blade_pact() -> CardDefinition {
    let again = seq(vec![untap(Selector::This), Effect::AdditionalCombatPhaseAfterMain { count: n(1) }]);
    wyll("Wyll of the Blade Pact", cost(&[r()]), again)
}

/// Wyll of the Fey Pact — {3}{R}{R}{G} 5/5; it perpetually gets +3/+3 and trample.
pub fn wyll_of_the_fey_pact() -> CardDefinition {
    let change = Perpetual { pump: Some((n(3), n(3))), keywords: vec![Keyword::Trample], ..Default::default() };
    wyll("Wyll of the Fey Pact", cost(&[g()]), perpetually(Selector::This, change))
}
