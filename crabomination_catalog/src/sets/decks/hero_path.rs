//! The Theros "Hero's Path": the three challenge decks (Face the Hydra, Battle the Horde, Defeat a God) and the Hero cards.
//! A challenge card is only ever controlled by its deck's own seat (`game/challenge.rs`), so its "each player" is that seat's
//! opponents and the choices it leaves open are theirs. Tests in `tests/recent_b/hero_path.rs`.

use super::cmdr_kit::*;
use super::playtest_kit::*;
use crate::card::{
    ActivatedAbility, CardDefinition, CardType, CreatureType as C, EquipBonus, EventKind, EventScope, EventSpec, Keyword,
    Predicate, SelectionRequirement as R, Supertype, TriggeredAbility, Zone,
};
use crate::effect::shortcut::{choose_one_then, choose_some_then, chosen_one, etb};
use crate::effect::{
    DelayedTriggerKind, Duration, Effect, PlayerRef, RevealMissDest, Selector, StaticEffect, Value, VoteOption, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{ManaCost, cost, generic};

// ── The vocabulary of a challenge deck ──────────────────────────────────────

/// "Each player": whoever has taken the challenge.
fn heroes() -> Selector {
    player(PlayerRef::EachOpponent)
}

/// "You make any choices for the Hydra": one of them does.
fn a_hero() -> PlayerRef {
    PlayerRef::OpponentToYourLeft
}

/// "Reveal the top [n] cards of the library. The Hydra casts them." One that can't be cast goes to the graveyard.
pub fn challenge_casts(count: i32) -> Effect {
    let shown = || Selector::ExiledThisResolution { filter: R::InExile };
    seq(vec![
        Effect::ExileTopOfLibrary { who: Selector::You, amount: n(count), link_to_source: false, face_down: false },
        Effect::ForEach { selector: shown(), body: Box::new(Effect::CastFreeIfAble { what: Selector::TriggerSource }) },
        Effect::Move { what: shown(), to: ZoneDest::Graveyard },
    ])
}

/// "Hero's Reward — When this leaves the battlefield, each player gains [life] and draws [cards]."
fn reward(life: i32, cards: i32) -> TriggeredAbility {
    let mut spoils = Vec::new();
    if life > 0 {
        spoils.push(Effect::GainLife { who: heroes(), amount: n(life) });
    }
    if cards > 0 {
        spoils.push(Effect::Draw { who: heroes(), amount: n(cards) });
    }
    on_self(EventKind::PermanentLeavesBattlefield, seq(spoils))
}

fn hurts(amount: Value) -> Effect {
    dmg(heroes(), amount)
}

/// "At the beginning of combat this turn, …"
fn as_combat_begins(body: Effect) -> Effect {
    Effect::DelayUntil { kind: DelayedTriggerKind::NextCombatThisTurn, body: Box::new(body) }
}

fn free() -> ManaCost {
    ManaCost::default()
}

// ── Face the Hydra ──────────────────────────────────────────────────────────

fn head() -> R {
    kind(C::Head)
}

fn heads() -> Selector {
    each(head())
}

/// An elite Head: any but the ones named Hydra Head.
pub fn elite_head() -> R {
    head().and(named("Hydra Head").negate())
}

fn a_head(name: &'static str, toughness: i32, extra: Vec<TriggeredAbility>) -> CardDefinition {
    CardDefinition { triggered_abilities: extra, ..creature(name, free(), vec![C::Head], 0, toughness) }
}

/// Hydra Head — 0/3. Reward: 2 life.
pub fn hydra_head() -> CardDefinition {
    a_head("Hydra Head", 3, vec![reward(2, 0)])
}

/// Ravenous Brute Head — elite 0/6. Reward: 2 life and a card.
pub fn ravenous_brute_head() -> CardDefinition {
    a_head("Ravenous Brute Head", 6, vec![reward(2, 1)])
}

/// Savage Vigor Head — elite 0/8. The Hydra's end step: it casts its top card. Reward: 4 life and a card.
pub fn savage_vigor_head() -> CardDefinition {
    a_head("Savage Vigor Head", 8, vec![end_step(challenge_casts(1)), reward(4, 1)])
}

/// Shrieking Titan Head — elite 0/8. The Hydra's end step: each player discards. Reward: 4 life and a card.
pub fn shrieking_titan_head() -> CardDefinition {
    a_head("Shrieking Titan Head", 8, vec![end_step(discards(heroes(), 1, false)), reward(4, 1)])
}

/// Snapping Fang Head — elite 0/8. The Hydra's end step: 1 damage to each player. Reward: 4 life and a card.
pub fn snapping_fang_head() -> CardDefinition {
    a_head("Snapping Fang Head", 8, vec![end_step(hurts(n(1))), reward(4, 1)])
}

/// Disorienting Glower — nobody casts a spell until the Hydra's next turn.
pub fn disorienting_glower() -> CardDefinition {
    let hush = stat("Players can't cast spells.", StaticEffect::OpponentsCantCastMatching { filter: R::Any });
    sorcery("Disorienting Glower", free(), Effect::StaticsUntilYourNextTurn { statics: vec![hush] })
}

/// Distract the Hydra — each player may sacrifice a creature: those tap a Head, the others lose 3 life.
pub fn distract_the_hydra() -> CardDefinition {
    let lure = Effect::MaySacrifice {
        description: "Sacrifice a creature to tap a Head? (Otherwise you lose 3 life.)".into(),
        filter: R::Creature,
        count: n(1),
        then: Box::new(choose_one_then(heads(), PlayerRef::You, Effect::Tap { what: chosen_one() })),
        else_: Some(Box::new(lose(Selector::You, 3))),
    };
    sorcery("Distract the Hydra", free(), Effect::EachPlayerDoes { who: PlayerRef::EachOpponent, body: Box::new(lure) })
}

/// Grown from the Stump — two Hydra Heads out of the graveyard; short of two, the next Head off the library.
pub fn grown_from_the_stump() -> CardDefinition {
    let stumps = || Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: named("Hydra Head") };
    let grown = Effect::Move { what: Selector::Take { inner: arc(stumps()), count: arc(n(2)) }, to: onto_yours(false) };
    let dig = Effect::RevealUntilFind {
        who: PlayerRef::You,
        find: head(),
        to: onto_yours(false),
        cap: n(60),
        life_per_revealed: 0,
        miss_dest: RevealMissDest::Graveyard,
    };
    let two = Predicate::ValueAtLeast(Value::CountOf(arc(stumps())), n(2));
    sorcery("Grown from the Stump", free(), Effect::If { cond: two, then: Box::new(grown), else_: Box::new(dig) })
}

/// Hydra's Impenetrable Hide — each Head is indestructible until the end of the Hydra's next turn.
pub fn hydras_impenetrable_hide() -> CardDefinition {
    let hide = Effect::GrantKeyword { what: heads(), keyword: Keyword::Indestructible, duration: Duration::UntilEndOfYourNextTurn };
    sorcery("Hydra's Impenetrable Hide", free(), hide)
}

/// "Tap [two] Heads. They don't untap during the Hydra's next untap step."
fn tangled(up_to: bool) -> Effect {
    let knot = seq(vec![Effect::Tap { what: chosen_one() }, Effect::SkipNextUntap { what: chosen_one() }]);
    choose_some_then(heads(), a_hero(), n(2), up_to, knot)
}

/// Neck Tangle — with five Heads or more, two of them are tapped for a turn; with fewer, the Hydra casts its top card.
pub fn neck_tangle() -> CardDefinition {
    let many = Predicate::ValueAtLeast(how_many(head()), n(5));
    let knot = Effect::If { cond: many, then: Box::new(tangled(false)), else_: Box::new(challenge_casts(1)) };
    sorcery("Neck Tangle", free(), knot)
}

/// Noxious Hydra Breath — 5 damage to each player, or every tapped creature that isn't a Head is destroyed.
pub fn noxious_hydra_breath() -> CardDefinition {
    // The hero who picks controls what they pick, so the damage names its players from there.
    let all = Selector::Both(arc(Selector::You), arc(player(PlayerRef::EachTeammate)));
    let wither = destroy(each(R::Creature.and(R::Tapped).and(head().negate())));
    let breath = Effect::PlayerChoosesOne {
        who: a_hero(),
        options: vec![VoteOption::new("5 damage to each player", dmg(all, n(5))), VoteOption::new("Destroy each tapped non-Head creature", wither)],
    };
    sorcery("Noxious Hydra Breath", free(), breath)
}

/// Strike the Weak Spot — destroys a Head; an elite one gives the Hydra another turn.
pub fn strike_the_weak_spot() -> CardDefinition {
    let elite = Predicate::EntityMatches { what: Selector::Target(0), filter: elite_head() };
    let again = Effect::TakeExtraTurn { who: PlayerRef::You, count: n(1) };
    let strike = seq(vec![when(elite, again), destroy(Selector::Target(0))]);
    sorcery("Strike the Weak Spot", free(), targets(1, 1, head(), strike))
}

/// Swallow the Hero Whole — each player exiles a creature of theirs; a Head that leaves before the Hydra's next turn gives them back.
pub fn swallow_the_hero_whole() -> CardDefinition {
    let gulp = Effect::EachPlayerDoes {
        who: PlayerRef::EachOpponent,
        body: Box::new(choose_one_then(each(yours(R::Creature)), PlayerRef::You, Effect::Move { what: chosen_one(), to: ZoneDest::ExileWithSourceStamp })),
    };
    let give_back = Effect::ForEach {
        selector: Selector::CardExiledWithSource,
        body: Box::new(Effect::Move {
            what: Selector::TriggerSource,
            to: ZoneDest::Battlefield { controller: PlayerRef::OwnerOfMoved, tapped: false },
        }),
    };
    let a_head_leaves = filtered(on(EventKind::PermanentLeavesBattlefield, EventScope::YourControl, give_back), subject(head()));
    let spat_out = Effect::TriggersUntilYourNextTurn { triggered: vec![a_head_leaves] };
    sorcery("Swallow the Hero Whole", free(), seq(vec![gulp, spat_out]))
}

/// Torn Between Heads — up to two Heads are tapped for a turn, and 5 damage to each player.
pub fn torn_between_heads() -> CardDefinition {
    sorcery("Torn Between Heads", free(), seq(vec![tangled(true), hurts(n(5))]))
}

/// Unified Lunge — damage to each player for the Heads there are.
pub fn unified_lunge() -> CardDefinition {
    sorcery("Unified Lunge", free(), hurts(how_many(head())))
}

// ── Battle the Horde ────────────────────────────────────────────────────────

fn minotaur(name: &'static str, power: i32, toughness: i32, keywords: Vec<Keyword>) -> CardDefinition {
    let keywords = keywords.into_iter().chain([Keyword::MustAttack]).collect();
    CardDefinition { keywords, ..creature(name, free(), vec![C::Minotaur], power, toughness) }
}

/// Minotaur Goreseeker — 3/2 haste, attacks each turn.
pub fn minotaur_goreseeker() -> CardDefinition {
    minotaur("Minotaur Goreseeker", 3, 2, vec![Keyword::Haste])
}

/// Minotaur Younghorn — 2/2 haste, attacks each turn.
pub fn minotaur_younghorn() -> CardDefinition {
    minotaur("Minotaur Younghorn", 2, 2, vec![Keyword::Haste])
}

/// Mogis's Chosen — 5/4, enters tapped, attacks each turn.
pub fn mogiss_chosen() -> CardDefinition {
    let mut d = minotaur("Mogis's Chosen", 5, 4, vec![]);
    d.static_abilities.push(stat("This creature enters tapped.", StaticEffect::EntersTapped { applies_to: Selector::This }));
    d
}

/// Phoberos Reaver — 2/3 haste, attacks each turn.
pub fn phoberos_reaver() -> CardDefinition {
    minotaur("Phoberos Reaver", 2, 3, vec![Keyword::Haste])
}

/// Reckless Minotaur — 4/1 haste, attacks each turn, destroyed at the end step.
pub fn reckless_minotaur() -> CardDefinition {
    let burnt_out = TriggeredAbility {
        event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::AnyPlayer),
        effect: destroy(Selector::This),
    };
    CardDefinition { triggered_abilities: vec![burnt_out], ..minotaur("Reckless Minotaur", 4, 1, vec![Keyword::Haste]) }
}

/// A Horde artifact: one more card a turn while it stands, and a reward for putting it in the graveyard from anywhere.
fn relic(name: &'static str, spoils: Effect) -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![
            on(EventKind::StepBegins(TurnStep::PreCombatMain), EventScope::YourControl, challenge_casts(1)),
            on_self(EventKind::PutIntoGraveyard, spoils),
        ],
        ..card(name, free(), CardType::Artifact, Effect::Noop)
    }
}

/// Altar of Mogis — reward: the Horde sacrifices two Minotaurs.
pub fn altar_of_mogis() -> CardDefinition {
    relic("Altar of Mogis", Effect::Sacrifice { who: Selector::You, count: n(2), filter: kind(C::Minotaur) })
}

/// Massacre Totem — reward: seven cards off the Horde's library.
pub fn massacre_totem() -> CardDefinition {
    relic("Massacre Totem", Effect::Mill { who: Selector::You, amount: n(7) })
}

/// Plundered Statue — reward: a card each.
pub fn plundered_statue() -> CardDefinition {
    relic("Plundered Statue", Effect::Draw { who: heroes(), amount: n(1) })
}

/// Refreshing Elixir — reward: 5 life each.
pub fn refreshing_elixir() -> CardDefinition {
    relic("Refreshing Elixir", Effect::GainLife { who: heroes(), amount: n(5) })
}

/// Vitality Salve — reward: a creature card each, out of the graveyard onto the battlefield.
pub fn vitality_salve() -> CardDefinition {
    let mine = Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: R::Creature };
    let back = choose_one_then(mine, PlayerRef::You, Effect::Move { what: chosen_one(), to: onto_yours(false) });
    relic("Vitality Salve", Effect::EachPlayerDoes { who: PlayerRef::EachOpponent, body: Box::new(back) })
}

/// "Whenever a Minotaur attacks this turn, …": it is `Selector::TriggerSource`.
fn charge(name: &'static str, body: Vec<Effect>) -> CardDefinition {
    sorcery(name, free(), Effect::OnMatchingAttacksThisTurn { filter: kind(C::Minotaur), body: Box::new(seq(body)) })
}

/// Consuming Rage — a Minotaur that attacks this turn gets +2/+0, and is destroyed as combat ends.
pub fn consuming_rage() -> CardDefinition {
    let spent = Effect::DelayUntilWithCapture {
        kind: DelayedTriggerKind::EndOfCombat,
        capture: Selector::TriggerSource,
        body: Box::new(destroy(Selector::Target(0))),
    };
    charge("Consuming Rage", vec![pump(Selector::TriggerSource, 2, 0), spent])
}

/// Descend on the Prey — a Minotaur that attacks this turn gains first strike and must be blocked.
pub fn descend_on_the_prey() -> CardDefinition {
    let gives = |k| grant_eot(Selector::TriggerSource, k);
    charge("Descend on the Prey", vec![gives(Keyword::FirstStrike), gives(Keyword::MustBeBlocked)])
}

/// Intervention of Keranos — as combat begins this turn, 3 damage to each creature.
pub fn intervention_of_keranos() -> CardDefinition {
    sorcery("Intervention of Keranos", free(), as_combat_begins(dmg(each(R::Creature), n(3))))
}

/// Touch of the Horned God — a Minotaur that attacks this turn gains deathtouch.
pub fn touch_of_the_horned_god() -> CardDefinition {
    charge("Touch of the Horned God", vec![grant_eot(Selector::TriggerSource, Keyword::Deathtouch)])
}

/// The Horde's own Unquenchable Fury: Minotaurs have menace, in effect, this turn. Another card has the name, so it is no
/// factory of the catalog.
fn hordes_unquenchable_fury() -> CardDefinition {
    let fury = Effect::GrantKeywordToMatchingThisTurn { filter: kind(C::Minotaur), keyword: Keyword::CantBeBlockedExceptByN(2) };
    sorcery("Unquenchable Fury", free(), fury)
}

// ── Defeat a God ────────────────────────────────────────────────────────────

fn reveler() -> R {
    kind(C::Reveler)
}

fn revelers() -> Selector {
    each(reveler())
}

fn xenagos() -> Selector {
    each(named(XENAGOS))
}

/// The god of the third deck.
pub const XENAGOS: &str = "Xenagos Ascended";

/// "[It] attacks this turn if able."
fn let_loose(what: Selector) -> Effect {
    grant_eot(what, Keyword::MustAttack)
}

/// "Five or more Revelers are on the battlefield."
fn in_full_swing() -> Predicate {
    Predicate::ValueAtLeast(how_many(reveler()), n(5))
}

fn a_reveler(name: &'static str, race: C, power: i32, toughness: i32) -> CardDefinition {
    creature(name, free(), vec![race, C::Reveler], power, toughness)
}

/// Xenagos Ascended — 6/5. Can't leave while there is a Reveler; when it does, each player wins.
pub fn xenagos_ascended() -> CardDefinition {
    also(
        CardType::Enchantment,
        CardDefinition {
            supertypes: vec![Supertype::Legendary],
            static_abilities: [Keyword::Indestructible, Keyword::CantBeSacrificed, Keyword::SurvivesZeroToughness]
                .map(|keyword| {
                    let condition = Predicate::SelectorExists(revelers());
                    stat("This can't leave the battlefield as long as a Reveler is on the battlefield.", StaticEffect::SelfHasKeywordWhilePredicate { keyword, condition })
                })
                .into(),
            triggered_abilities: vec![on_self(EventKind::PermanentLeavesBattlefield, Effect::WinGame { who: PlayerRef::EachOpponent })],
            ..creature(XENAGOS, free(), vec![C::God], 6, 5)
        },
    )
}

/// Rollicking Throng — 1/3. Enters: Xenagos casts his top card.
pub fn rollicking_throng() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(challenge_casts(1))], ..a_reveler("Rollicking Throng", C::Human, 1, 3) }
}

/// Ecstatic Piper — 2/2. Enters: Xenagos attacks this turn. Reward: 2 life.
pub fn ecstatic_piper() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![etb(let_loose(xenagos())), reward(2, 0)], ..a_reveler("Ecstatic Piper", C::Satyr, 2, 2) }
}

/// Maddened Oread — 4/2, attacks each turn while there are five Revelers. Reward: 3 life.
pub fn maddened_oread() -> CardDefinition {
    let wild = StaticEffect::SelfHasKeywordWhilePredicate { keyword: Keyword::MustAttack, condition: in_full_swing() };
    also(
        CardType::Enchantment,
        CardDefinition {
            static_abilities: vec![stat("As long as five or more Revelers are on the battlefield, this attacks each turn if able.", wild)],
            triggered_abilities: vec![reward(3, 0)],
            ..a_reveler("Maddened Oread", C::Nymph, 4, 2)
        },
    )
}

/// Pheres-Band Revelers — 4/4. Reward: a card.
pub fn pheres_band_revelers() -> CardDefinition {
    CardDefinition { triggered_abilities: vec![reward(0, 1)], ..a_reveler("Pheres-Band Revelers", C::Centaur, 4, 4) }
}

/// Serpent Dancers — 2/4 deathtouch. Reward: a card.
pub fn serpent_dancers() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::Deathtouch],
        triggered_abilities: vec![reward(0, 1)],
        ..a_reveler("Serpent Dancers", C::Human, 2, 4)
    }
}

/// Wild Maenads — 3/1 first strike. Reward: 3 life.
pub fn wild_maenads() -> CardDefinition {
    CardDefinition {
        keywords: vec![Keyword::FirstStrike],
        triggered_abilities: vec![reward(3, 0)],
        ..a_reveler("Wild Maenads", C::Human, 3, 1)
    }
}

/// Dance of Flame — a Reveler attacks: 1 damage to each player.
pub fn dance_of_flame() -> CardDefinition {
    CardDefinition {
        triggered_abilities: vec![filtered(on(EventKind::Attacks, EventScope::AnyPlayer, hurts(n(1))), subject(reveler()))],
        ..card("Dance of Flame", free(), CardType::Enchantment, Effect::Noop)
    }
}

/// Dance of Panic — with five Revelers or more, all of them have haste and attack each turn.
pub fn dance_of_panic() -> CardDefinition {
    let line = "As long as five or more Revelers are on the battlefield, all Revelers have haste and attack each turn if able.";
    let gives = |keyword| {
        let inner = Box::new(StaticEffect::GrantKeyword { applies_to: revelers(), keyword });
        stat(line, StaticEffect::WhileCondition { condition: in_full_swing(), inner })
    };
    CardDefinition {
        static_abilities: vec![gives(Keyword::Haste), gives(Keyword::MustAttack)],
        ..card("Dance of Panic", free(), CardType::Enchantment, Effect::Noop)
    }
}

/// Impulsive Charge — as combat begins this turn, all Revelers gain haste and attack.
pub fn impulsive_charge() -> CardDefinition {
    let go = seq(vec![grant_eot(revelers(), Keyword::Haste), let_loose(revelers())]);
    sorcery("Impulsive Charge", free(), as_combat_begins(go))
}

/// Impulsive Destruction — each player sacrifices an artifact or enchantment, or takes 3.
pub fn impulsive_destruction() -> CardDefinition {
    let burnt = Effect::DealDamage { to: Selector::You, amount: n(3) };
    let toll = Effect::MaySacrifice {
        description: "Sacrifice an artifact or enchantment? (Otherwise you take 3 damage.)".into(),
        filter: R::Artifact.or(R::Enchantment),
        count: n(1),
        then: Box::new(Effect::Noop),
        else_: Some(Box::new(burnt)),
    };
    sorcery("Impulsive Destruction", free(), Effect::EachPlayerDoes { who: PlayerRef::EachOpponent, body: Box::new(toll) })
}

/// Impulsive Return — two Ecstatic Pipers back from the graveyard; as combat begins, damage to each player for the Revelers.
pub fn impulsive_return() -> CardDefinition {
    let pipers = Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: named("Ecstatic Piper") };
    let back = Effect::Move { what: Selector::Take { inner: arc(pipers), count: arc(n(2)) }, to: onto_yours(false) };
    sorcery("Impulsive Return", free(), seq(vec![back, as_combat_begins(hurts(how_many(reveler())))]))
}

/// Rip to Pieces — as combat begins this turn, each Reveler deals 1 damage to each player and each creature of theirs.
pub fn rip_to_pieces() -> CardDefinition {
    let claws = Effect::ForEach {
        selector: revelers(),
        body: Box::new(seq(vec![
            Effect::DealDamageFrom { source: Selector::TriggerSource, to: heroes(), amount: n(1) },
            Effect::DealDamageFrom { source: Selector::TriggerSource, to: each(theirs(R::Creature)), amount: n(1) },
        ])),
    };
    sorcery("Rip to Pieces", free(), as_combat_begins(claws))
}

/// Xenagos's Scorn — Xenagos gains trample and attacks this turn.
pub fn xenagoss_scorn() -> CardDefinition {
    sorcery("Xenagos's Scorn", free(), seq(vec![grant_eot(xenagos(), Keyword::Trample), let_loose(xenagos())]))
}

/// Xenagos's Strike — 4 damage to each player.
pub fn xenagoss_strike() -> CardDefinition {
    sorcery("Xenagos's Strike", free(), hurts(n(4)))
}

// ── The decks ───────────────────────────────────────────────────────────────

fn stack_up(counts: &[(usize, fn() -> CardDefinition)]) -> Vec<CardDefinition> {
    counts.iter().flat_map(|&(k, f)| std::iter::repeat_with(f).take(k)).collect()
}

/// Face the Hydra's 60 cards.
pub fn hydra_challenge_deck() -> Vec<CardDefinition> {
    stack_up(&[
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

/// Battle the Horde's 60 cards.
pub fn horde_challenge_deck() -> Vec<CardDefinition> {
    stack_up(&[
        (10, minotaur_goreseeker),
        (15, minotaur_younghorn),
        (4, mogiss_chosen),
        (10, phoberos_reaver),
        (4, reckless_minotaur),
        (2, consuming_rage),
        (2, descend_on_the_prey),
        (2, intervention_of_keranos),
        (2, touch_of_the_horned_god),
        (2, hordes_unquenchable_fury),
        (1, altar_of_mogis),
        (1, massacre_totem),
        (2, plundered_statue),
        (2, refreshing_elixir),
        (1, vitality_salve),
    ])
}

/// Defeat a God's 60 cards.
pub fn god_challenge_deck() -> Vec<CardDefinition> {
    stack_up(&[
        (1, xenagos_ascended),
        (16, ecstatic_piper),
        (2, maddened_oread),
        (4, pheres_band_revelers),
        (6, rollicking_throng),
        (2, serpent_dancers),
        (2, wild_maenads),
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

// ── The Heroes ──────────────────────────────────────────────────────────────

fn hero(name: &'static str) -> CardDefinition {
    card(name, free(), CardType::Hero, Effect::Noop)
}

fn hero_with(name: &'static str, ability: ActivatedAbility) -> CardDefinition {
    CardDefinition { activated_abilities: vec![ability], ..hero(name) }
}

/// "Exile [this hero]: …"
fn last_stand(name: &'static str, effect: Effect) -> CardDefinition {
    hero_with(name, ActivatedAbility { exile_self_cost: true, ..act(free(), effect) })
}

fn ally() -> Selector {
    tgt(yours(R::Creature))
}

fn allies() -> Selector {
    each(yours(R::Creature))
}

/// The Warrior — {T}: a creature of yours gains haste.
pub fn the_warrior() -> CardDefinition {
    hero_with("The Warrior", tap_act(free(), grant_eot(ally(), Keyword::Haste)))
}

/// The Slayer — 7 more life to start with.
pub fn the_slayer() -> CardDefinition {
    CardDefinition { life_modifier: 7, ..hero("The Slayer") }
}

/// The Protector — {T}: prevents the next 1 damage to any target.
pub fn the_protector() -> CardDefinition {
    hero_with("The Protector", tap_act(free(), shield(crate::effect::shortcut::target_any(), 1)))
}

/// The Philosopher — {2}, {T}: tap a creature.
pub fn the_philosopher() -> CardDefinition {
    hero_with("The Philosopher", tap_act(cost(&[generic(2)]), Effect::Tap { what: tgt(R::Creature) }))
}

/// The Hunter — {T}: a creature of yours gets +1/+1.
pub fn the_hunter() -> CardDefinition {
    hero_with("The Hunter", tap_act(free(), pump(ally(), 1, 1)))
}

/// The Harvester — {T}: loot.
pub fn the_harvester() -> CardDefinition {
    hero_with("The Harvester", tap_act(free(), seq(vec![draw(1), discards(Selector::You, 1, false)])))
}

/// The Avenger — {3}, {T}: a creature of yours gains deathtouch.
pub fn the_avenger() -> CardDefinition {
    hero_with("The Avenger", tap_act(cost(&[generic(3)]), grant_eot(ally(), Keyword::Deathtouch)))
}

/// The Warmonger — exile it: your creatures get +2/+0 and haste.
pub fn the_warmonger() -> CardDefinition {
    last_stand("The Warmonger", seq(vec![pump(allies(), 2, 0), grant_eot(allies(), Keyword::Haste)]))
}

/// The Vanquisher — one more card in your opening hand, and in your hand.
pub fn the_vanquisher() -> CardDefinition {
    CardDefinition { hand_modifier: 1, ..hero("The Vanquisher") }
}

/// The Tyrant — exile it: your opponents' creatures get -1/-1.
pub fn the_tyrant() -> CardDefinition {
    last_stand("The Tyrant", pump(each(theirs(R::Creature)), -1, -1))
}

/// The Savant — exile it: your opponents' creatures are tapped, and stay so through an untap step.
pub fn the_savant() -> CardDefinition {
    let foes = || each(theirs(R::Creature));
    last_stand("The Savant", seq(vec![Effect::Tap { what: foes() }, Effect::SkipNextUntap { what: foes() }]))
}

/// The Provider — exile it: two +1/+1 counters on a creature of yours, and life for its toughness.
pub fn the_provider() -> CardDefinition {
    last_stand("The Provider", seq(vec![grow(ally(), 2), gain_by(Value::ToughnessOf(arc(Selector::Target(0))))]))
}

/// The General — exile it: your creatures get +1/+1 and untap.
pub fn the_general() -> CardDefinition {
    last_stand("The General", seq(vec![pump(allies(), 1, 1), untap(allies())]))
}

/// The Explorer — a second land each turn.
pub fn the_explorer() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![stat("You may play an additional land on each of your turns.", StaticEffect::ExtraLandPerTurn)],
        ..hero("The Explorer")
    }
}

/// The Destined — your spells that target a creature of yours cost {2} less.
pub fn the_destined() -> CardDefinition {
    let less = StaticEffect::CostReductionTargetingFilter { spell_filter: R::ControlledByYou, target_filter: yours(R::Creature), amount: 2 };
    CardDefinition {
        static_abilities: vec![stat("Spells you control that target a creature you control cost {2} less to cast.", less)],
        ..hero("The Destined")
    }
}

/// The Champion — {2}, {T}, exile it: a legendary artifact that isn't a creature, out of the library.
pub fn the_champion() -> CardDefinition {
    let gift = R::Artifact.and(R::HasSupertype(Supertype::Legendary)).and(R::Noncreature);
    hero_with(
        "The Champion",
        ActivatedAbility { exile_self_cost: true, ..tap_act(cost(&[generic(2)]), tutor(gift, onto_yours(false))) },
    )
}

/// A Hero's own weapon: equip {2}.
fn heirloom(name: &'static str, power: i32, toughness: i32, keywords: Vec<Keyword>) -> CardDefinition {
    let bonus = EquipBonus { power, toughness, keywords, ..Default::default() };
    also(CardType::Hero, CardDefinition { keywords: vec![Keyword::Equip(cost(&[generic(2)]))], ..equipment(name, free(), bonus) })
}

/// Spear of the General — +2/+0 and first strike.
pub fn spear_of_the_general() -> CardDefinition {
    heirloom("Spear of the General", 2, 0, vec![Keyword::FirstStrike])
}

/// Lash of the Tyrant — +1/+2 and deathtouch.
pub fn lash_of_the_tyrant() -> CardDefinition {
    heirloom("Lash of the Tyrant", 1, 2, vec![Keyword::Deathtouch])
}

/// Cloak of the Philosopher — +1/+1. {2}: untap the wearer.
pub fn cloak_of_the_philosopher() -> CardDefinition {
    let wearer = Selector::AttachedTo(arc(Selector::This));
    let mut d = heirloom("Cloak of the Philosopher", 1, 1, vec![]);
    d.activated_abilities.push(act(cost(&[generic(2)]), untap(wearer)));
    d
}

/// Bow of the Hunter — "{T}: This creature deals 2 damage to any target."
pub fn bow_of_the_hunter() -> CardDefinition {
    let shot = tap_act(free(), dmg(crate::effect::shortcut::target_any(), n(2)));
    let archer = Selector::AttachedTo(arc(Selector::This));
    let mut d = heirloom("Bow of the Hunter", 0, 0, vec![]);
    d.static_abilities.push(stat(
        "Equipped creature has \"{T}: This creature deals 2 damage to any target.\"",
        StaticEffect::GrantActivatedAbility { applies_to: archer, ability: shot, condition: None },
    ));
    d
}

/// Axe of the Warmonger — +2/+1 and haste.
pub fn axe_of_the_warmonger() -> CardDefinition {
    heirloom("Axe of the Warmonger", 2, 1, vec![Keyword::Haste])
}
