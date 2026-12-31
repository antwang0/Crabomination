//! The Theros challenge decks: Face the Hydra (`tfth`), Battle the Horde (`tbth`) and Defeat a God (`tdag`). The deck plays
//! itself against one or more heroes; `game/challenge.rs` sets the table and has the rules no card can carry. "Each player" on
//! these cards is each hero, so each opponent of the seat that has them. Tests in `recent_b/challenge_decks`.

use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CreatureType as C, EquipBonus, EventKind, EventScope, Keyword, Predicate,
    SelectionRequirement as R, Supertype, TriggeredAbility, Zone,
};
use crate::effect::shortcut::{choose_one_then, chosen_one, etb, target_any};
use crate::effect::{
    DelayedTriggerKind, Duration, Effect, PlayerRef, RevealMissDest, Selector, StaticEffect, Value, VoteOption, ZoneDest,
};
use crate::mana::{ManaCost, cost, generic};
use crabomination_base::turn_step::TurnStep;

/// A card of a challenge deck: no mana cost and no color.
fn plain(name: &'static str, kind: CardType, effect: Effect) -> CardDefinition {
    card(name, ManaCost::default(), kind, effect)
}

/// A `kind` card of the deck's library or board.
fn body(name: &'static str, types: Vec<C>, power: i32, toughness: i32) -> CardDefinition {
    creature(name, ManaCost::default(), types, power, toughness)
}

fn heads() -> R {
    kind(C::Head).and(R::ControlledByYou)
}

fn revelers() -> R {
    kind(C::Reveler)
}

fn heroes() -> Selector {
    opponents()
}

fn heroes_gain(life: i32) -> Effect {
    Effect::GainLife { who: heroes(), amount: n(life) }
}

fn heroes_draw() -> Effect {
    Effect::Draw { who: heroes(), amount: n(1) }
}

/// "Hero's Reward — When this leaves the battlefield, …"
fn reward(effect: Effect) -> TriggeredAbility {
    on_self(EventKind::PermanentLeavesBattlefield, effect)
}

fn at(step: TurnStep, effect: Effect) -> TriggeredAbility {
    on(EventKind::StepBegins(step), EventScope::YourControl, effect)
}

/// "Reveal the top card of the library; it is cast."
fn cast_top(count: i32) -> Effect {
    Effect::CastTopOfLibrary { count: n(count) }
}

/// A choice the heroes make for the deck.
fn hero() -> PlayerRef {
    PlayerRef::HostileOpponent
}

fn heroes_choose(options: Vec<(&str, Effect)>) -> Effect {
    Effect::PlayerChoosesOne { who: hero(), options: options.into_iter().map(|(l, e)| VoteOption::new(l, e)).collect() }
}

/// "At the beginning of combat this turn, …"
fn this_combat(body: Effect) -> Effect {
    Effect::DelayUntil { kind: DelayedTriggerKind::NextCombat, body: Box::new(body) }
}

// ── The rules on the playmat, as the deck's own card in the command zone ─────

/// Face the Hydra — a card a turn, damage from every untapped Head, two cards turned up when a Head leaves, and the heroes win
/// at the end of a turn with no Head left.
pub fn face_the_hydra() -> CardDefinition {
    let untapped = |f: R| how_many(heads().and(f).and(R::Untapped));
    let bite = Value::Sum(vec![
        untapped(named("Hydra Head")),
        Value::Times(arc(n(2)), arc(untapped(R::HasSupertype(Supertype::Elite)))),
    ]);
    let grow = Effect::LookTopPutMatchingOntoBattlefield {
        count: n(2),
        filter: kind(C::Head),
        then: None,
        max: None,
        tapped: false,
        exile_rest: false,
        rest_to_graveyard: true,
        mandatory: false,
    };
    CardDefinition {
        triggered_abilities: vec![
            at(TurnStep::PreCombatMain, cast_top(1)),
            at(TurnStep::PostCombatMain, dmg(heroes(), bite)),
            filtered(on(EventKind::PermanentLeavesBattlefield, EventScope::YourControl, grow), subject(kind(C::Head))),
            filtered(
                on(EventKind::StepBegins(TurnStep::End), EventScope::AnyPlayer, heroes_win()),
                not(control(kind(C::Head))),
            ),
        ],
        ..plain("Face the Hydra", CardType::Conspiracy, Effect::Noop)
    }
}

/// Battle the Horde — `cards` a turn: two, and one more for each hero past the first.
pub fn battle_the_horde(cards: i32) -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![at(TurnStep::PreCombatMain, cast_top(cards))],
        ..plain("Battle the Horde", CardType::Conspiracy, Effect::Noop)
    }
}

/// Defeat a God — two cards a turn.
pub fn defeat_a_god() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![at(TurnStep::PreCombatMain, cast_top(2))],
        ..plain("Defeat a God", CardType::Conspiracy, Effect::Noop)
    }
}

fn heroes_win() -> Effect {
    Effect::LoseGame { who: PlayerRef::You }
}

type Copies = (usize, fn() -> CardDefinition);

fn deal(copies: &[Copies]) -> Vec<CardDefinition> {
    copies.iter().flat_map(|&(k, card)| std::iter::repeat_with(card).take(k)).collect()
}

/// The sixty cards of Face the Hydra.
pub fn hydra_deck() -> Vec<CardDefinition> {
    deal(&[
        (11, hydra_head),
        (4, ravenous_brute_head),
        (1, savage_vigor_head),
        (1, shrieking_titan_head),
        (1, snapping_fang_head),
        (5, disorienting_glower),
        (5, distract_the_hydra),
        (4, grown_from_the_stump),
        (4, hydras_impenetrable_hide),
        (3, neck_tangle),
        (4, noxious_hydra_breath),
        (2, strike_the_weak_spot),
        (5, swallow_the_hero_whole),
        (4, torn_between_heads),
        (6, unified_lunge),
    ])
}

/// The sixty cards of Battle the Horde.
pub fn horde_deck() -> Vec<CardDefinition> {
    deal(&[
        (10, minotaur_goreseeker),
        (15, minotaur_younghorn),
        (4, mogiss_chosen),
        (10, phoberos_reaver),
        (4, reckless_minotaur),
        (2, consuming_rage),
        (2, descend_on_the_prey),
        (2, intervention_of_keranos),
        (2, touch_of_the_horned_god),
        (2, unquenchable_fury_tbth),
        (1, altar_of_mogis),
        (1, massacre_totem),
        (2, plundered_statue),
        (2, refreshing_elixir),
        (1, vitality_salve),
    ])
}

/// The sixty cards of Defeat a God.
pub fn xenagos_deck() -> Vec<CardDefinition> {
    deal(&[
        (16, ecstatic_piper),
        (2, maddened_oread),
        (4, pheres_band_revelers),
        (6, rollicking_throng),
        (2, serpent_dancers),
        (2, wild_maenads),
        (1, xenagos_ascended),
        (7, impulsive_charge),
        (2, impulsive_destruction),
        (4, impulsive_return),
        (2, rip_to_pieces),
        (3, xenagoss_scorn),
        (5, xenagoss_strike),
        (2, dance_of_flame),
        (2, dance_of_panic),
    ])
}

/// The Hero cards and Hero artifacts, three quests' worth.
pub fn hero_cards() -> Vec<CardDefinition> {
    let all: [fn() -> CardDefinition; 21] = [
        the_avenger,
        the_harvester,
        the_hunter,
        the_philosopher,
        the_protector,
        the_slayer,
        the_warrior,
        the_explorer,
        the_general,
        the_provider,
        the_savant,
        the_tyrant,
        the_vanquisher,
        the_warmonger,
        the_champion,
        the_destined,
        axe_of_the_warmonger,
        bow_of_the_hunter,
        cloak_of_the_philosopher,
        lash_of_the_tyrant,
        spear_of_the_general,
    ];
    all.iter().map(|f| f()).collect()
}

// ── Face the Hydra ───────────────────────────────────────────────────────────

fn head(name: &'static str, toughness: i32, life: i32, card: bool) -> CardDefinition {
    let mut prize = vec![heroes_gain(life)];
    prize.extend(card.then(heroes_draw));
    CardDefinition { triggered_abilities: vec![reward(seq(prize))], ..body(name, vec![C::Head], 0, toughness) }
}

fn elite(end: Option<Effect>, mut d: CardDefinition) -> CardDefinition {
    d.supertypes = vec![Supertype::Elite];
    d.triggered_abilities.extend(end.map(end_step));
    d
}

/// Hydra Head — 0/3. Reward: 2 life each.
pub fn hydra_head() -> CardDefinition {
    head("Hydra Head", 3, 2, false)
}

/// Ravenous Brute Head — elite 0/6. Reward: 2 life and a card each.
pub fn ravenous_brute_head() -> CardDefinition {
    elite(None, head("Ravenous Brute Head", 6, 2, true))
}

/// Savage Vigor Head — elite 0/8. End step: another card is cast. Reward: 4 life and a card each.
pub fn savage_vigor_head() -> CardDefinition {
    elite(Some(cast_top(1)), head("Savage Vigor Head", 8, 4, true))
}

/// Shrieking Titan Head — elite 0/8. End step: each player discards a card. Reward: 4 life and a card each.
pub fn shrieking_titan_head() -> CardDefinition {
    elite(Some(discards(heroes(), 1, false)), head("Shrieking Titan Head", 8, 4, true))
}

/// Snapping Fang Head — elite 0/8. End step: 1 damage to each player. Reward: 4 life and a card each.
pub fn snapping_fang_head() -> CardDefinition {
    elite(Some(dmg(heroes(), n(1))), head("Snapping Fang Head", 8, 4, true))
}

/// Disorienting Glower — players can't cast spells until the Hydra's next turn.
pub fn disorienting_glower() -> CardDefinition {
    let mute = stat("Players can't cast spells.", StaticEffect::OpponentsCantCastMatching { filter: R::Any });
    plain("Disorienting Glower", CardType::Sorcery, Effect::StaticsUntilYourNextTurn { statics: vec![mute] })
}

/// Distract the Hydra — each player may sacrifice a creature to tap a Head; who doesn't loses 3 life.
pub fn distract_the_hydra() -> CardDefinition {
    let distract = Effect::MaySacrifice {
        description: "Sacrifice a creature to tap a Head?".into(),
        filter: R::Creature.and(R::ControlledByYou),
        count: n(1),
        then: Box::new(choose_one_then(each(kind(C::Head)), PlayerRef::You, Effect::Tap { what: chosen_one() })),
        else_: Some(Box::new(lose(Selector::You, 3))),
    };
    plain(
        "Distract the Hydra",
        CardType::Sorcery,
        Effect::EachPlayerDoes { who: PlayerRef::EachOpponent, body: Box::new(distract) },
    )
}

/// Grown from the Stump — exactly two Hydra Heads from the graveyard, or else the library's next Head, the rest binned.
pub fn grown_from_the_stump() -> CardDefinition {
    let stumps = || Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: named("Hydra Head") };
    let next = Effect::RevealUntilFind {
        who: PlayerRef::You,
        find: kind(C::Head),
        to: onto_yours(false),
        cap: n(i32::MAX),
        life_per_revealed: 0,
        miss_dest: RevealMissDest::Graveyard,
    };
    let regrow = Effect::If {
        cond: Predicate::SelectorCountAtLeast { sel: stumps(), n: n(2) },
        then: Box::new(Effect::Move { what: Selector::Take { inner: arc(stumps()), count: arc(n(2)) }, to: onto_yours(false) }),
        else_: Box::new(next),
    };
    plain("Grown from the Stump", CardType::Sorcery, regrow)
}

/// Hydra's Impenetrable Hide — Heads are indestructible until the end of the Hydra's next turn.
pub fn hydras_impenetrable_hide() -> CardDefinition {
    let hide = Effect::GrantKeyword {
        what: each(kind(C::Head)),
        keyword: Keyword::Indestructible,
        duration: Duration::UntilEndOfYourNextTurn,
    };
    plain("Hydra's Impenetrable Hide", CardType::Sorcery, hide)
}

/// Tap up to `count` Heads for good: they stay tapped through the Hydra's next untap step. The heroes pick.
fn tie_up(count: usize) -> Effect {
    let free = || each(heads().and(R::Untapped));
    let knot = || {
        choose_one_then(
            free(),
            hero(),
            seq(vec![Effect::Tap { what: chosen_one() }, Effect::SkipNextUntap { what: chosen_one() }]),
        )
    };
    seq((0..count).map(|_| when(Predicate::SelectorExists(free()), knot())).collect())
}

/// Neck Tangle — with five Heads out two of them are tied up; otherwise the next card is cast.
pub fn neck_tangle() -> CardDefinition {
    let tangle = Effect::If {
        cond: Predicate::SelectorCountAtLeast { sel: each(kind(C::Head)), n: n(5) },
        then: Box::new(tie_up(2)),
        else_: Box::new(cast_top(1)),
    };
    plain("Neck Tangle", CardType::Sorcery, tangle)
}

/// Noxious Hydra Breath — 5 damage to each player, or each tapped creature that isn't a Head dies.
pub fn noxious_hydra_breath() -> CardDefinition {
    let tapped = each(R::Creature.and(R::Tapped).and(R::Not(arc(kind(C::Head)))));
    let pick = heroes_choose(vec![
        ("5 damage to each player", seq(vec![dmg(Selector::You, n(5)), dmg(player(PlayerRef::EachTeammate), n(5))])),
        ("Destroy each tapped non-Head creature", destroy(tapped)),
    ]);
    plain("Noxious Hydra Breath", CardType::Sorcery, pick)
}

/// Strike the Weak Spot — destroy target Head; for an elite one the Hydra takes an extra turn.
pub fn strike_the_weak_spot() -> CardDefinition {
    let was_elite = Predicate::EntityMatches { what: Selector::Target(0), filter: R::HasSupertype(Supertype::Elite) };
    let strike = Effect::If {
        cond: was_elite,
        then: Box::new(seq(vec![
            destroy(tgt(kind(C::Head))),
            Effect::TakeExtraTurn { who: PlayerRef::You, count: n(1) },
        ])),
        else_: Box::new(destroy(tgt(kind(C::Head)))),
    };
    plain("Strike the Weak Spot", CardType::Sorcery, strike)
}

/// Swallow the Hero Whole — each player exiles a creature they control, back when a Head leaves before the Hydra's next turn.
pub fn swallow_the_hero_whole() -> CardDefinition {
    let gulp = choose_one_then(
        each(R::Creature.and(R::ControlledByYou)),
        PlayerRef::You,
        Effect::ExileWithSource { what: chosen_one() },
    );
    let back = Effect::Move {
        what: Selector::CardExiledWithSource,
        to: ZoneDest::Battlefield { controller: PlayerRef::OwnerOfMoved, tapped: false },
    };
    let cough = filtered(on(EventKind::PermanentLeavesBattlefield, EventScope::AnyPlayer, back), subject(kind(C::Head)));
    plain(
        "Swallow the Hero Whole",
        CardType::Sorcery,
        seq(vec![
            Effect::EachPlayerDoes { who: PlayerRef::EachOpponent, body: Box::new(gulp) },
            Effect::TriggersUntilYourNextTurn { triggered: vec![cough] },
        ]),
    )
}

/// Torn Between Heads — two Heads are tied up, and 5 damage to each player.
pub fn torn_between_heads() -> CardDefinition {
    plain("Torn Between Heads", CardType::Sorcery, seq(vec![tie_up(2), dmg(heroes(), n(5))]))
}

/// Unified Lunge — damage to each player equal to the number of Heads.
pub fn unified_lunge() -> CardDefinition {
    plain("Unified Lunge", CardType::Sorcery, dmg(heroes(), how_many(kind(C::Head))))
}

// ── Battle the Horde ─────────────────────────────────────────────────────────

fn minotaur(name: &'static str, power: i32, toughness: i32) -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Haste, Keyword::MustAttack],
        ..body(name, vec![C::Minotaur], power, toughness)
    }
}

/// Minotaur Goreseeker — 3/2 haste, attacks each turn.
pub fn minotaur_goreseeker() -> CardDefinition {
    minotaur("Minotaur Goreseeker", 3, 2)
}

/// Minotaur Younghorn — 2/2 haste, attacks each turn.
pub fn minotaur_younghorn() -> CardDefinition {
    minotaur("Minotaur Younghorn", 2, 2)
}

/// Phoberos Reaver — 2/3 haste, attacks each turn.
pub fn phoberos_reaver() -> CardDefinition {
    minotaur("Phoberos Reaver", 2, 3)
}

/// Mogis's Chosen — 5/4, enters tapped, attacks each turn.
pub fn mogiss_chosen() -> CardDefinition {
    CardDefinition { keywords: vec![Keyword::MustAttack], static_abilities: vec![crate::sets::enters_tapped()], ..minotaur("Mogis's Chosen", 5, 4) }
}

/// Reckless Minotaur — 4/1 haste, attacks each turn, destroyed at the next end step.
pub fn reckless_minotaur() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![on(
            EventKind::StepBegins(TurnStep::End),
            EventScope::AnyPlayer,
            destroy(Selector::This),
        )],
        ..minotaur("Reckless Minotaur", 4, 1)
    }
}

/// "Whenever a Minotaur attacks this turn, …"
fn stampede(name: &'static str, body: Effect) -> CardDefinition {
    plain(name, CardType::Sorcery, Effect::OnMatchingAttacksThisTurn { filter: kind(C::Minotaur), body: Box::new(body) })
}

/// Consuming Rage — attacking Minotaurs get +2/+0 and are destroyed at end of combat.
pub fn consuming_rage() -> CardDefinition {
    let spent = Effect::DelayUntilWithCapture {
        kind: DelayedTriggerKind::EndOfCombat,
        capture: Selector::TriggerSource,
        body: Box::new(destroy(Selector::Target(0))),
    };
    stampede("Consuming Rage", seq(vec![pump(Selector::TriggerSource, 2, 0), spent]))
}

/// Descend on the Prey — attacking Minotaurs gain first strike and must be blocked.
pub fn descend_on_the_prey() -> CardDefinition {
    let gain = |k| grant_eot(Selector::TriggerSource, k);
    stampede("Descend on the Prey", seq(vec![gain(Keyword::FirstStrike), gain(Keyword::MustBeBlocked)]))
}

/// Intervention of Keranos — 3 damage to each creature as this turn's combat begins.
pub fn intervention_of_keranos() -> CardDefinition {
    plain("Intervention of Keranos", CardType::Sorcery, this_combat(dmg(each(R::Creature), n(3))))
}

/// Touch of the Horned God — attacking Minotaurs gain deathtouch.
pub fn touch_of_the_horned_god() -> CardDefinition {
    stampede("Touch of the Horned God", grant_eot(Selector::TriggerSource, Keyword::Deathtouch))
}

/// Unquenchable Fury (the Horde's) — Minotaurs can't be blocked except by two or more creatures this turn.
pub fn unquenchable_fury_tbth() -> CardDefinition {
    let fury = StaticEffect::GrantKeyword { applies_to: each(kind(C::Minotaur)), keyword: Keyword::Menace };
    let statics = vec![stat("Each Minotaur can't be blocked except by two or more creatures.", fury)];
    plain("Unquenchable Fury (TBTH)", CardType::Sorcery, Effect::StaticsThisTurn { statics })
}

/// An artifact of the Horde's: one more card each turn, and a reward when it is put into a graveyard from anywhere.
fn idol(name: &'static str, prize: Effect) -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            at(TurnStep::PreCombatMain, cast_top(1)),
            on_self(EventKind::PutIntoGraveyard, prize),
        ],
        ..plain(name, CardType::Artifact, Effect::Noop)
    }
}

/// Altar of Mogis — reward: the Horde sacrifices two Minotaurs.
pub fn altar_of_mogis() -> CardDefinition {
    idol("Altar of Mogis", Effect::Sacrifice { who: Selector::You, count: n(2), filter: kind(C::Minotaur) })
}

/// Massacre Totem — reward: the Horde mills seven cards.
pub fn massacre_totem() -> CardDefinition {
    idol("Massacre Totem", Effect::Mill { who: Selector::You, amount: n(7) })
}

/// Plundered Statue — reward: a card each.
pub fn plundered_statue() -> CardDefinition {
    idol("Plundered Statue", heroes_draw())
}

/// Refreshing Elixir — reward: 5 life each.
pub fn refreshing_elixir() -> CardDefinition {
    idol("Refreshing Elixir", heroes_gain(5))
}

/// Vitality Salve — reward: each player returns a creature card from their graveyard to the battlefield.
pub fn vitality_salve() -> CardDefinition {
    let dead = Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: R::Creature };
    let rise = choose_one_then(dead, PlayerRef::You, Effect::Move { what: chosen_one(), to: onto_yours(false) });
    idol("Vitality Salve", Effect::EachPlayerDoes { who: PlayerRef::EachOpponent, body: Box::new(rise) })
}

// ── Defeat a God ─────────────────────────────────────────────────────────────

fn xenagos() -> Selector {
    each(named("Xenagos Ascended"))
}

fn revel_of_five() -> Predicate {
    Predicate::SelectorCountAtLeast { sel: each(revelers()), n: n(5) }
}

/// Xenagos Ascended — 6/5. Can't leave the battlefield while a Reveler is on it; when he does, the heroes win.
pub fn xenagos_ascended() -> CardDefinition {
    let rooted = vec![Keyword::Indestructible, Keyword::CantBeSacrificed, Keyword::SurvivesZeroToughness];
    CardDefinition {
        supertypes: vec![Supertype::Legendary],
        card_types: vec![CardType::Enchantment, CardType::Creature],
        static_abilities: vec![
            stat(
                "Xenagos Ascended can't leave the battlefield as long as a Reveler is on the battlefield.",
                StaticEffect::CantLeaveWhile { filter: revelers() },
            ),
            stat("", self_if(Predicate::SelectorExists(each(revelers())), 0, 0, rooted)),
        ],
        triggered_abilities: vec![reward(heroes_win())],
        ..body("Xenagos Ascended", vec![C::God], 6, 5)
    }
}

/// Ecstatic Piper — 2/2. Enters: Xenagos Ascended attacks this turn. Reward: 2 life each.
pub fn ecstatic_piper() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(grant_eot(xenagos(), Keyword::MustAttack)), reward(heroes_gain(2))],
        ..body("Ecstatic Piper", vec![C::Satyr, C::Reveler], 2, 2)
    }
}

/// Maddened Oread — 4/2. Attacks each turn while five Revelers are out. Reward: 3 life each.
pub fn maddened_oread() -> CardDefinition {
    CardDefinition {
        card_types: vec![CardType::Enchantment, CardType::Creature],
        static_abilities: vec![stat(
            "As long as five or more Revelers are on the battlefield, this creature attacks each turn if able.",
            self_if(revel_of_five(), 0, 0, vec![Keyword::MustAttack]),
        )],
        triggered_abilities: vec![reward(heroes_gain(3))],
        ..body("Maddened Oread", vec![C::Nymph, C::Reveler], 4, 2)
    }
}

/// Pheres-Band Revelers — 4/4. Reward: a card each.
pub fn pheres_band_revelers() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![reward(heroes_draw())],
        ..body("Pheres-Band Revelers", vec![C::Centaur, C::Reveler], 4, 4)
    }
}

/// Rollicking Throng — 1/3. Enters: the next card is cast.
pub fn rollicking_throng() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![etb(cast_top(1))],
        ..body("Rollicking Throng", vec![C::Human, C::Reveler], 1, 3)
    }
}

/// Serpent Dancers — 2/4 deathtouch. Reward: a card each.
pub fn serpent_dancers() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![reward(heroes_draw())],
        ..body("Serpent Dancers", vec![C::Human, C::Reveler], 2, 4)
    }
}

/// Wild Maenads — 3/1 first strike. Reward: 3 life each.
pub fn wild_maenads() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        triggered_abilities: vec![reward(heroes_gain(3))],
        ..body("Wild Maenads", vec![C::Human, C::Reveler], 3, 1)
    }
}

/// Impulsive Charge — as combat begins, Revelers gain haste and attack.
pub fn impulsive_charge() -> CardDefinition {
    let gain = |k| grant_eot(each(revelers()), k);
    let charge = seq(vec![gain(Keyword::Haste), gain(Keyword::MustAttack)]);
    plain("Impulsive Charge", CardType::Sorcery, this_combat(charge))
}

/// Impulsive Destruction — each player sacrifices an artifact or enchantment or takes 3.
pub fn impulsive_destruction() -> CardDefinition {
    let spare = Effect::MaySacrifice {
        description: "Sacrifice an artifact or enchantment rather than take 3 damage?".into(),
        filter: R::Artifact.or(R::Enchantment).and(R::ControlledByYou),
        count: n(1),
        then: Box::new(Effect::Noop),
        else_: Some(Box::new(dmg(Selector::You, n(3)))),
    };
    plain(
        "Impulsive Destruction",
        CardType::Sorcery,
        Effect::EachPlayerDoes { who: PlayerRef::EachOpponent, body: Box::new(spare) },
    )
}

/// Impulsive Return — two Ecstatic Pipers come back; as combat begins, damage to each player for every Reveler.
pub fn impulsive_return() -> CardDefinition {
    let pipers = Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: named("Ecstatic Piper") };
    let encore = Effect::Move { what: Selector::Take { inner: arc(pipers), count: arc(n(2)) }, to: onto_yours(false) };
    plain(
        "Impulsive Return",
        CardType::Sorcery,
        seq(vec![encore, this_combat(dmg(heroes(), how_many(revelers())))]),
    )
}

/// Rip to Pieces — as combat begins, each Reveler deals 1 damage to each player and each creature of theirs.
pub fn rip_to_pieces() -> CardDefinition {
    let theirs = || each(R::Creature.and(R::ControlledByOpponent));
    let claw = |to: Selector| Effect::EachDealsDamage { dealers: each(revelers()), to, amount: n(1) };
    plain("Rip to Pieces", CardType::Sorcery, this_combat(seq(vec![claw(heroes()), claw(theirs())])))
}

/// Xenagos's Scorn — Xenagos Ascended gains trample and attacks this turn.
pub fn xenagoss_scorn() -> CardDefinition {
    let gain = |k| grant_eot(xenagos(), k);
    plain("Xenagos's Scorn", CardType::Sorcery, seq(vec![gain(Keyword::Trample), gain(Keyword::MustAttack)]))
}

/// Xenagos's Strike — 4 damage to each player.
pub fn xenagoss_strike() -> CardDefinition {
    plain("Xenagos's Strike", CardType::Sorcery, dmg(heroes(), n(4)))
}

/// Dance of Flame — an attacking Reveler costs each player 1 life in damage.
pub fn dance_of_flame() -> CardDefinition {
    let burn = on(EventKind::Attacks, EventScope::AnyPlayer, dmg(heroes(), n(1)));
    CardDefinition {
        triggered_abilities: vec![filtered(burn, subject(revelers()))],
        ..plain("Dance of Flame", CardType::Enchantment, Effect::Noop)
    }
}

/// Dance of Panic — with five Revelers out they all have haste and attack each turn.
pub fn dance_of_panic() -> CardDefinition {
    let all_have = |keyword| StaticEffect::WhileCondition {
        condition: revel_of_five(),
        inner: Box::new(StaticEffect::GrantKeyword { applies_to: each(revelers()), keyword }),
    };
    CardDefinition {
        static_abilities: vec![
            stat("As long as five or more Revelers are on the battlefield, all Revelers have haste.", all_have(Keyword::Haste)),
            stat("They attack each turn if able.", all_have(Keyword::MustAttack)),
        ],
        ..plain("Dance of Panic", CardType::Enchantment, Effect::Noop)
    }
}

// ── The Hero's Path ──────────────────────────────────────────────────────────

/// A Hero card: a permanent its player starts the game with.
fn hero_card(name: &'static str, abilities: Vec<ActivatedAbility>) -> CardDefinition {
    CardDefinition { activated_abilities: abilities, ..plain(name, CardType::Hero, Effect::Noop) }
}

/// "Exile [this]: [effect]"
fn feat(name: &'static str, effect: Effect) -> CardDefinition {
    hero_card(name, vec![exiling(act(ManaCost::default(), effect))])
}

fn exiling(ability: ActivatedAbility) -> ActivatedAbility {
    ActivatedAbility { exile_self_cost: true, ..ability }
}

fn tap_for(mana: u32) -> ManaCost {
    if mana == 0 { ManaCost::default() } else { cost(&[generic(mana)]) }
}

fn mine() -> R {
    R::Creature.and(R::ControlledByYou)
}

/// The Avenger — {3}, {T}: a creature of yours gains deathtouch.
pub fn the_avenger() -> CardDefinition {
    hero_card("The Avenger", vec![tap_act(tap_for(3), grant_eot(tgt(mine()), Keyword::Deathtouch))])
}

/// The Harvester — {T}: draw a card, then discard a card.
pub fn the_harvester() -> CardDefinition {
    hero_card("The Harvester", vec![tap_act(tap_for(0), seq(vec![draw(1), discards(Selector::You, 1, false)]))])
}

/// The Hunter — {T}: a creature of yours gets +1/+1.
pub fn the_hunter() -> CardDefinition {
    hero_card("The Hunter", vec![tap_act(tap_for(0), pump(tgt(mine()), 1, 1))])
}

/// The Philosopher — {2}, {T}: tap target creature.
pub fn the_philosopher() -> CardDefinition {
    hero_card("The Philosopher", vec![tap_act(tap_for(2), Effect::Tap { what: tgt(R::Creature) })])
}

/// The Protector — {T}: prevent the next 1 damage to any target.
pub fn the_protector() -> CardDefinition {
    hero_card("The Protector", vec![tap_act(tap_for(0), shield(target_any(), 1))])
}

/// The Slayer — you start with 7 more life.
pub fn the_slayer() -> CardDefinition {
    CardDefinition { life_modifier: 7, ..hero_card("The Slayer", vec![]) }
}

/// The Warrior — {T}: a creature of yours gains haste.
pub fn the_warrior() -> CardDefinition {
    hero_card("The Warrior", vec![tap_act(tap_for(0), grant_eot(tgt(mine()), Keyword::Haste))])
}

/// The Explorer — an additional land each turn.
pub fn the_explorer() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "You may play an additional land on each of your turns.",
            StaticEffect::ExtraLandPerTurn,
        )],
        ..hero_card("The Explorer", vec![])
    }
}

/// The General — exile it: your creatures get +1/+1 and untap.
pub fn the_general() -> CardDefinition {
    feat("The General", seq(vec![pump(each(mine()), 1, 1), untap(each(mine()))]))
}

/// The Provider — exile it: two +1/+1 counters on a creature of yours, and life equal to its toughness.
pub fn the_provider() -> CardDefinition {
    let life = gain_by(Value::NonNeg(arc(Value::ToughnessOf(arc(Selector::Target(0))))));
    feat("The Provider", seq(vec![grow(tgt(mine()), 2), life]))
}

/// The Savant — exile it: your opponents' creatures are tapped and stay so through their next untap steps.
pub fn the_savant() -> CardDefinition {
    let theirs = || each(R::Creature.and(R::ControlledByOpponent));
    feat("The Savant", seq(vec![Effect::Tap { what: theirs() }, Effect::SkipNextUntap { what: theirs() }]))
}

/// The Tyrant — exile it: your opponents' creatures get -1/-1.
pub fn the_tyrant() -> CardDefinition {
    feat("The Tyrant", pump(each(R::Creature.and(R::ControlledByOpponent)), -1, -1))
}

/// The Vanquisher — a card more in your starting and your maximum hand size.
pub fn the_vanquisher() -> CardDefinition {
    CardDefinition {
        hand_modifier: 1,
        static_abilities: vec![stat(
            "Your maximum hand size is increased by one.",
            StaticEffect::ControllerMaxHandSizeIncreased(1),
        )],
        ..hero_card("The Vanquisher", vec![])
    }
}

/// The Warmonger — exile it: your creatures get +2/+0 and haste.
pub fn the_warmonger() -> CardDefinition {
    feat("The Warmonger", seq(vec![pump(each(mine()), 2, 0), grant_eot(each(mine()), Keyword::Haste)]))
}

/// The Champion — {2}, {T}, exile it: a legendary noncreature artifact from your library onto the battlefield.
pub fn the_champion() -> CardDefinition {
    let relic = R::HasSupertype(Supertype::Legendary).and(R::Artifact).and(R::Not(arc(R::Creature)));
    hero_card("The Champion", vec![exiling(tap_act(tap_for(2), tutor(relic, onto_yours(false))))])
}

/// The Destined — your spells that target a creature of yours cost {2} less.
pub fn the_destined() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat(
            "Spells you control that target a creature you control cost {2} less to cast.",
            StaticEffect::CostReductionTargetingFilter { spell_filter: R::Any, target_filter: mine(), amount: 2 },
        )],
        ..hero_card("The Destined", vec![])
    }
}

fn hero_gear(name: &'static str, power: i32, toughness: i32, keywords: Vec<Keyword>) -> CardDefinition {
    let mut d = equipment(name, ManaCost::default(), EquipBonus { power, toughness, keywords, ..Default::default() });
    d.card_types.insert(0, CardType::Hero);
    d.keywords.push(Keyword::Equip(cost(&[generic(2)])));
    d
}

/// Axe of the Warmonger — +2/+1 and haste. Equip {2}.
pub fn axe_of_the_warmonger() -> CardDefinition {
    hero_gear("Axe of the Warmonger", 2, 1, vec![Keyword::Haste])
}

/// Bow of the Hunter — equipped creature has "{T}: 2 damage to any target". Equip {2}.
pub fn bow_of_the_hunter() -> CardDefinition {
    let mut d = hero_gear("Bow of the Hunter", 0, 0, vec![]);
    if let Some(b) = d.equipped_bonus.as_mut() {
        b.activated_abilities.push(tap_act(tap_for(0), dmg(target_any(), n(2))));
    }
    d
}

/// Cloak of the Philosopher — +1/+1; {2}: untap equipped creature. Equip {2}.
pub fn cloak_of_the_philosopher() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![act(tap_for(2), untap(enchanted()))],
        ..hero_gear("Cloak of the Philosopher", 1, 1, vec![])
    }
}

/// Lash of the Tyrant — +1/+2 and deathtouch. Equip {2}.
pub fn lash_of_the_tyrant() -> CardDefinition {
    hero_gear("Lash of the Tyrant", 1, 2, vec![Keyword::Deathtouch])
}

/// Spear of the General — +2/+0 and first strike. Equip {2}.
pub fn spear_of_the_general() -> CardDefinition {
    hero_gear("Spear of the General", 2, 0, vec![Keyword::FirstStrike])
}
