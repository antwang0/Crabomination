//! CR 902 — the Vanguard cards `sets::vanguard` doesn't have: the rest of the paper sets of 1997-98 and of Magic
//! Online's avatars, each named as printed. "You" is whose command zone it is in.

use super::cmdr_kit::*;
use crate::card::{
    ActivatedAbility, ArtifactSubtype, CardDefinition, CardType, CounterType, CreatureType as C, EventKind,
    EventScope, Keyword, MayPlayDuration, Predicate, SelectionRequirement as R, StaticAbility, TokenDefinition,
    TriggeredAbility, WardCost, Zone,
};
use crate::effect::shortcut::{choose_one_then, chosen_one, exalted, grant_tap_for_any_color, on_target_opponent};
use crate::effect::{
    CounteredSpellZone, Duration, Effect, ExtraManaKind, KeywordAct, LibraryPosition, LookPick, ManaPayload, OpeningHandEffect,
    PlayerRef, PlayerStaticTarget, RandomOffer, Selector, StaticEffect, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, ManaCost, ManaSymbol, b, cost, g, generic, x};

fn avatar(name: &'static str, hand: i32, life: i32) -> CardDefinition {
    CardDefinition { name, card_types: vec![CardType::Vanguard], hand_modifier: hand, life_modifier: life, ..Default::default() }
}

fn with_static(name: &'static str, hand: i32, life: i32, statics: Vec<StaticAbility>) -> CardDefinition {
    CardDefinition { static_abilities: statics, ..avatar(name, hand, life) }
}

fn with_trigger(name: &'static str, hand: i32, life: i32, t: TriggeredAbility) -> CardDefinition {
    CardDefinition { triggered_abilities: vec![t], ..avatar(name, hand, life) }
}

fn with_ability(name: &'static str, hand: i32, life: i32, a: ActivatedAbility) -> CardDefinition {
    CardDefinition { activated_abilities: vec![a], ..avatar(name, hand, life) }
}

/// An activated ability of the avatar itself, from the command zone.
fn power(mana_cost: ManaCost, effect: Effect) -> ActivatedAbility {
    ActivatedAbility { from_command_zone: true, ..act(mana_cost, effect) }
}

fn free() -> ManaCost {
    ManaCost::default()
}

fn mine() -> R {
    yours(R::Creature)
}

fn my_creatures() -> Selector {
    each(mine())
}

fn them() -> Selector {
    Selector::TriggerSource
}

fn target_opponent() -> Selector {
    player(PlayerRef::Target(0))
}

fn team_has(description: &'static str, keyword: Keyword) -> StaticAbility {
    stat(description, StaticEffect::GrantKeyword { applies_to: my_creatures(), keyword })
}

fn team_gets(description: &'static str, power: i32, toughness: i32) -> StaticAbility {
    stat(description, StaticEffect::PumpPT { applies_to: my_creatures(), power, toughness })
}

fn step(at: TurnStep, effect: Effect) -> TriggeredAbility {
    on(EventKind::StepBegins(at), EventScope::YourControl, effect)
}

fn yours_when(kind: EventKind, filter: R, effect: Effect) -> TriggeredAbility {
    filtered(on(kind, EventScope::YourControl, effect), subject(filter))
}

fn random_of(what: Selector) -> Selector {
    Selector::RandomOf(arc(what))
}

fn in_your(zone: Zone, filter: R) -> Selector {
    Selector::CardsInZone { who: PlayerRef::You, zone, filter }
}

fn draw(k: i32) -> Effect {
    draw_x(n(k))
}

fn draw_x(amount: Value) -> Effect {
    Effect::Draw { who: Selector::You, amount }
}

fn onto_yours() -> ZoneDest {
    ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false }
}

fn into_library(pos: LibraryPosition) -> ZoneDest {
    ZoneDest::Library { who: PlayerRef::You, pos }
}

fn top_card() -> Selector {
    Selector::TopOfLibrary { who: PlayerRef::You, count: n(1) }
}

fn shuffle() -> Effect {
    Effect::ShuffleLibrary { who: PlayerRef::You }
}

fn at_random(modes: impl IntoIterator<Item = Effect>) -> Effect {
    Effect::ChooseModeAtRandom(modes.into_iter().collect())
}

/// `body` with X a number chosen at random from 0 to `hi`.
fn random_up_to(hi: Value, body: Effect) -> Effect {
    Effect::WithX { x: Value::RandomBetween(arc(n(0)), arc(hi)), body: Box::new(body) }
}

fn each_player_may_put(filter: R, tapped: bool) -> Effect {
    Effect::EachPlayerDoes {
        who: PlayerRef::EachPlayer,
        body: Box::new(Effect::PutFromHandOntoBattlefield {
            who: PlayerRef::You,
            filter,
            count: n(1),
            tapped,
            haste: false,
            sacrifice_eot: false,
            return_eot: false,
            then: None,
        }),
    }
}

fn discard_a_card() -> Option<(R, u32)> {
    Some((R::Any, 1))
}

// ── The paper sets (1997-98) ────────────────────────────────────────────────

/// Titania — an additional land each turn.
pub fn titania() -> CardDefinition {
    with_static("Titania", 2, -5, vec![stat("You may play an additional land on each of your turns.", StaticEffect::ExtraLandPerTurn)])
}

/// Ashnod — whatever creature hits you is destroyed.
pub fn ashnod() -> CardDefinition {
    let mut struck = on(EventKind::PlayerDamaged, EventScope::SourceDamagedYou, destroy(them()));
    struck.event = struck.event.dealt_by(R::Creature);
    with_trigger("Ashnod", 1, -8, struck)
}

/// Starke — you may draw again on your draw step, then bottom a card.
pub fn starke() -> CardDefinition {
    let trade = seq(vec![draw(1), Effect::PutCardsFromHandOnBottom { who: Selector::You, count: n(1) }]);
    with_trigger("Starke", 0, -2, step(TurnStep::Draw, may("Draw an additional card, then put a card from your hand on the bottom?", trade)))
}

/// Orim — your creatures have reach.
pub fn orim() -> CardDefinition {
    with_static("Orim", 0, 12, vec![team_has("Creatures you control have reach.", Keyword::Reach)])
}

/// Karn — your noncreature artifacts are creatures of their mana value.
pub fn karn() -> CardDefinition {
    let wakes = "Each noncreature artifact you control is an artifact creature with power and toughness each equal to its mana value.";
    with_static("Karn", 1, 6, vec![stat(wakes, StaticEffect::NoncreatureArtifactsAreCreatures { yours: true })])
}

/// Gix — {3}: raise a creature card to your hand.
pub fn gix() -> CardDefinition {
    with_ability("Gix", -2, 18, power(cost(&[generic(3)]), to_hand(tgt(R::Creature.and(R::InYourGraveyard)))))
}

/// Sliver Queen, Brood Mother — {3}: a 1/1 Sliver.
pub fn sliver_queen_brood_mother() -> CardDefinition {
    with_ability("Sliver Queen, Brood Mother", 0, 8, power(cost(&[generic(3)]), mint(n(1), token("Sliver", 1, 1, vec![], vec![C::Sliver]))))
}

/// Sidar Kondo — {3}: +3/+3.
pub fn sidar_kondo() -> CardDefinition {
    with_ability("Sidar Kondo", -1, 12, power(cost(&[generic(3)]), pump(tgt(R::Creature), 3, 3)))
}

/// Takara — sacrifice a creature: 1 damage to any target.
pub fn takara() -> CardDefinition {
    let throw = ActivatedAbility { sac_other_filter: Some((R::Creature, 1)), ..power(free(), dmg(tgt(R::any_target()), n(1))) };
    with_ability("Takara", 3, -8, throw)
}

/// Tawnos — your artifacts, creatures and enchantments have flash.
pub fn tawnos() -> CardDefinition {
    let any_time = StaticEffect::ControllerSpellsHaveFlash { filter: R::Artifact.or(R::Creature).or(R::Enchantment) };
    with_static("Tawnos", 3, -4, vec![stat("You may cast artifact, creature, and enchantment spells as though they had flash.", any_time)])
}

/// Ertai — your creatures have hexproof.
pub fn ertai() -> CardDefinition {
    with_static("Ertai", -1, 4, vec![team_has("Creatures you control have hexproof.", Keyword::Hexproof)])
}

/// Squee — your opponents' hands are revealed.
pub fn squee() -> CardDefinition {
    with_static("Squee", 3, -4, vec![stat("Your opponents play with their hands revealed.", StaticEffect::OpponentsPlayWithHandsRevealed)])
}

/// Mishra — your creatures deal double damage.
pub fn mishra() -> CardDefinition {
    let doubled = "If a creature you control would deal damage, it deals double that damage instead.";
    with_static("Mishra", 0, -3, vec![stat(doubled, StaticEffect::DoubleDamageFromControlledCreatures)])
}

/// Sisay — each land you tap gives one more of what it gave.
pub fn sisay() -> CardDefinition {
    let mirror = StaticEffect::ExtraManaOnLandTap {
        enchanted_only: false,
        filter: yours(R::Land),
        extra: ExtraManaKind::Mirror,
        while_monarch: false,
    };
    with_static("Sisay", -2, -3, vec![stat("Whenever you tap a land for mana, add one mana of any type that land produced.", mirror)])
}

/// Multani — your creatures have as much more power as you have cards in hand.
pub fn multani() -> CardDefinition {
    let grown = StaticEffect::PumpPTByValue { applies_to: my_creatures(), power: Value::HandSizeOf(PlayerRef::You), toughness: n(0) };
    with_static("Multani", -3, -2, vec![stat("Creatures you control get +X/+0, where X is the number of cards in your hand.", grown)])
}

/// Hanna — your spells cost {1} less.
pub fn hanna() -> CardDefinition {
    with_static("Hanna", 1, -5, vec![stat("Spells you cast cost {1} less to cast.", StaticEffect::CostReduction { filter: R::Any, amount: 1 })])
}

/// Selenia — your creatures have vigilance.
pub fn selenia() -> CardDefinition {
    with_static("Selenia", 1, 7, vec![team_has("Creatures you control have vigilance.", Keyword::Vigilance)])
}

/// Tahngarth — your creatures have haste.
pub fn tahngarth() -> CardDefinition {
    with_static("Tahngarth", -1, 7, vec![team_has("Creatures you control have haste.", Keyword::Haste)])
}

/// Maraxus — your creatures get +1/+0.
pub fn maraxus() -> CardDefinition {
    with_static("Maraxus", 1, 2, vec![team_gets("Creatures you control get +1/+0.", 1, 0)])
}

/// Xantcha — sacrifice a permanent: regenerate a creature.
pub fn xantcha() -> CardDefinition {
    let mend = power(free(), Effect::Regenerate { what: tgt(R::Creature) });
    with_ability("Xantcha", 1, 3, ActivatedAbility { sac_other_filter: Some((R::Permanent, 1)), ..mend })
}

/// Serra — your creatures get +0/+2.
pub fn serra() -> CardDefinition {
    with_static("Serra", 1, 1, vec![team_gets("Creatures you control get +0/+2.", 0, 2)])
}

/// Lyna — your creatures have shadow.
pub fn lyna() -> CardDefinition {
    with_static("Lyna", 2, -4, vec![team_has("Creatures you control have shadow.", Keyword::Shadow)])
}

/// Rofellos — a card for each creature of yours that dies.
pub fn rofellos() -> CardDefinition {
    with_trigger("Rofellos", -2, 4, on(EventKind::CreatureDied, EventScope::YourControl, draw(1)))
}

/// Gerrard — a second card on your draw step.
pub fn gerrard() -> CardDefinition {
    with_trigger("Gerrard", -4, 0, step(TurnStep::Draw, draw(1)))
}

/// Oracle — {0}: an attacker of yours leaves combat untapped.
pub fn oracle() -> CardDefinition {
    let back = seq(vec![untap(tgt(mine().and(R::IsAttacking))), Effect::RemoveFromCombat { what: Selector::Target(0) }]);
    with_ability("Oracle", 1, 9, power(free(), back))
}

/// Volrath — a creature of yours that dies may go on top of your library.
pub fn volrath() -> CardDefinition {
    let keep = may("Put it on top of your library?", Effect::Move { what: them(), to: into_library(LibraryPosition::Top) });
    with_trigger("Volrath", 2, -3, yours_when(EventKind::CreatureDied, R::OwnedByYou, keep))
}

/// Eladamri — {0}: you take the next 1 damage a creature of yours would.
pub fn eladamri() -> CardDefinition {
    let instead = Effect::RedirectNextDamage { target: tgt(mine()), to: Selector::You, amount: n(1) };
    with_ability("Eladamri", -1, 15, power(free(), instead))
}

/// Greven il-Vec — what your creatures damage is destroyed.
pub fn greven_il_vec() -> CardDefinition {
    let slain = on(EventKind::DealsDamageToCreature, EventScope::YourControl, Effect::DestroyNoRegen { what: Selector::Target(0) });
    with_trigger("Greven il-Vec", -1, 2, slain)
}

/// Mirri — your basic lands give whatever color you like.
pub fn mirri() -> CardDefinition {
    let prism = "If a basic land you control is tapped for mana, it produces mana of a color of your choice instead of any other type.";
    with_static("Mirri", 0, 5, vec![stat(prism, StaticEffect::YourBasicLandsProduceAnyColorInstead)])
}

// ── Magic Online's avatars ──────────────────────────────────────────────────

/// Sisters of Stone Death Avatar — your creatures must be blocked; {4}: exile a blocker.
pub fn sisters_of_stone_death_avatar() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![team_has("Each creature you control must be blocked if able.", Keyword::MustBeBlocked)],
        ..with_ability(
            "Sisters of Stone Death Avatar",
            1,
            -5,
            power(cost(&[generic(4)]), Effect::Exile { what: tgt(R::Creature.and(R::BlockingYourCreature)) }),
        )
    }
}

/// Stuffy Doll Avatar — {0}, once a turn: a source's damage to you is halved and shared with an opponent.
pub fn stuffy_doll_avatar() -> CardDefinition {
    let half = || Value::HalvedRoundUp(arc(Value::TriggerEventAmount));
    let shield = Effect::PreventNextDamageToYouFromChosenSourceWithRider {
        filter: R::Any,
        whole_turn: true,
        rider: Box::new(seq(vec![dmg(Selector::You, half()), dmg(Selector::Target(0), half())])),
    };
    let shared = Effect::WithTargets { what: tgt(R::OpponentPlayer.or(R::Planeswalker)), body: Box::new(shield) };
    with_ability("Stuffy Doll Avatar", 0, -6, ActivatedAbility { once_per_turn: true, ..power(free(), shared) })
}

/// Prodigal Sorcerer Avatar — upkeep: look at your top card; you may bury it.
pub fn prodigal_sorcerer_avatar() -> CardDefinition {
    let bury = may("Put the top card of your library into your graveyard?", Effect::Move { what: top_card(), to: ZoneDest::Graveyard });
    let peek = seq(vec![Effect::LookAtTop { who: PlayerRef::You, amount: n(1) }, bury]);
    with_trigger("Prodigal Sorcerer Avatar", 0, 5, upkeep(peek))
}

/// Orcish Squatters Avatar — first main phase: {C} for each land of target opponent's.
pub fn orcish_squatters_avatar() -> CardDefinition {
    let squat = Effect::AddMana {
        who: PlayerRef::You,
        pool: ManaPayload::Colorless(Value::count(Selector::ControlledBy { who: PlayerRef::Target(0), filter: R::Land })),
    };
    with_trigger("Orcish Squatters Avatar", -1, -1, step(TurnStep::PreCombatMain, on_target_opponent(squat)))
}

/// Teysa, Orzhov Scion Avatar — any nontoken creature that dies leaves you a Spirit.
pub fn teysa_orzhov_scion_avatar() -> CardDefinition {
    let spirit = TokenDefinition { keywords: vec![Keyword::Flying], ..token("Spirit", 1, 1, vec![Color::White], vec![C::Spirit]) };
    let t = filtered(on(EventKind::CreatureDied, EventScope::AnyPlayer, mint(n(1), spirit)), subject(R::NotToken));
    with_trigger("Teysa, Orzhov Scion Avatar", 0, -2, t)
}

/// Eight-and-a-Half-Tails Avatar — {1}: protection from a color it isn't protected from, at random.
pub fn eight_and_a_half_tails_avatar() -> CardDefinition {
    let ward = Effect::GainRandomKeywords {
        what: tgt(yours(R::Permanent)),
        among: Color::ALL.into_iter().map(Keyword::Protection).collect(),
        count: 1,
        missing: true,
        duration: Duration::EndOfTurn,
    };
    with_ability("Eight-and-a-Half-Tails Avatar", 2, -3, power(cost(&[generic(1)]), ward))
}

/// Maro Avatar — tap a creature and discard a card: +X/+X, X your hand.
pub fn maro_avatar() -> CardDefinition {
    let hand = || Value::HandSizeOf(PlayerRef::You);
    let grow = ActivatedAbility {
        tap_other_filter: Some(R::Creature),
        discard_cost: discard_a_card(),
        ..power(free(), pump_by(tgt(mine()), hand(), hand()))
    };
    with_ability("Maro Avatar", 2, -7, grow)
}

/// Enigma Sphinx Avatar — your first colored artifact spell each turn finds a lesser one to play free.
pub fn enigma_sphinx_avatar() -> CardDefinition {
    let colored = || R::Artifact.and(R::Colorless.negate());
    let mv = || Value::ManaValueOf(arc(them()));
    let one = in_your(Zone::Library, colored().and(R::ManaValueAtMostXFromCost));
    let found = || Selector::LastMoved;
    let play = seq(vec![
        Effect::Move { what: random_of(one), to: ZoneDest::Exile },
        Effect::CastWithoutPayingImmediate {
            what: found(),
            source_zone: Zone::Exile,
            exile_after: false,
            copy: false,
            reduce_generic: 0,
            pay_own_cost: false,
        },
        when(
            Predicate::EntityMatches { what: found(), filter: R::InExile },
            Effect::Move { what: found(), to: into_library(LibraryPosition::Bottom) },
        ),
    ]);
    let below = Effect::WithX { x: Value::Diff(arc(mv()), arc(n(1))), body: Box::new(play) };
    let mut first = you_cast(colored(), when(Predicate::ValueAtLeast(mv(), n(1)), below));
    first.event = first.event.once_per_turn();
    with_trigger("Enigma Sphinx Avatar", -1, 5, first)
}

/// Rith, the Awakener Avatar — pay {5} when a creature of yours connects: a 5/5 Dragon.
pub fn rith_the_awakener_avatar() -> CardDefinition {
    let dragon = TokenDefinition { keywords: vec![Keyword::Flying], ..token("Dragon", 5, 5, vec![Color::Red], vec![C::Dragon]) };
    let hatch = may_pay("Pay {5} to create a 5/5 Dragon?", cost(&[generic(5)]), mint(n(1), dragon));
    with_trigger("Rith, the Awakener Avatar", 0, 6, yours_when(EventKind::DealsCombatDamageToPlayer, R::Creature, hatch))
}

/// Elvish Champion Avatar — you begin the game with a mana Elf.
pub fn elvish_champion_avatar() -> CardDefinition {
    let elf = TokenDefinition {
        activated_abilities: vec![tap_act(free(), mana_of(vec![Color::Green]))],
        ..token("Elf", 1, 1, vec![Color::Green], vec![C::Elf])
    };
    CardDefinition { opening_hand: Some(OpeningHandEffect::BeginGame(mint(n(1), elf))), ..avatar("Elvish Champion Avatar", 0, -5) }
}

/// Hell's Caretaker Avatar — {3}, sacrifice a creature: raise another.
pub fn hells_caretaker_avatar() -> CardDefinition {
    let raise = power(cost(&[generic(3)]), Effect::Move { what: tgt(R::Creature.and(R::InYourGraveyard)), to: onto_yours() });
    with_ability("Hell's Caretaker Avatar", -1, -4, ActivatedAbility { sac_other_filter: Some((R::Creature, 1)), ..raise })
}

/// Momir Vig, Simic Visionary Avatar — {X}, discard a card: a random creature of mana value X.
pub fn momir_vig_simic_visionary_avatar() -> CardDefinition {
    let any = Effect::TokenOfRandomCard { filter: R::Creature.and(R::ManaValueExactlyXFromCost) };
    let momir = ActivatedAbility { discard_cost: discard_a_card(), sorcery_speed: true, once_per_turn: true, ..power(cost(&[x()]), any) };
    with_ability("Momir Vig, Simic Visionary Avatar", 0, 4, momir)
}

/// Raksha Golden Cub Avatar — +0/+1 for all, +1/+0 and first strike for the equipped.
pub fn raksha_golden_cub_avatar() -> CardDefinition {
    let armed = || each(mine().and(R::IsEquipped));
    with_static(
        "Raksha Golden Cub Avatar",
        1,
        9,
        vec![
            team_gets("Creatures you control get +0/+1.", 0, 1),
            stat("Equipped creatures you control get +1/+0.", StaticEffect::PumpPT { applies_to: armed(), power: 1, toughness: 0 }),
            stat(
                "Equipped creatures you control have first strike.",
                StaticEffect::GrantKeyword { applies_to: armed(), keyword: Keyword::FirstStrike },
            ),
        ],
    )
}

/// Tradewind Rider Avatar — {3}: each player bounces a permanent or pays 2 life.
pub fn tradewind_rider_avatar() -> CardDefinition {
    let one = Effect::MoveChosen {
        from: Selector::ControlledBy { who: PlayerRef::You, filter: R::Any },
        filter: None,
        count: n(1),
        up_to: false,
        to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
    };
    let toll = Effect::UnlessPlayerPays { who: PlayerRef::You, cost: WardCost::Life(2), then: Box::new(one), if_paid: None };
    let gust = Effect::EachPlayerDoes { who: PlayerRef::EachPlayer, body: Box::new(toll) };
    with_ability("Tradewind Rider Avatar", 1, 4, power(cost(&[generic(3)]), gust))
}

/// Ral's Vanguard — your instants and sorceries draw and deal one more. (Its deck is all of them and lands.)
pub fn rals_vanguard() -> CardDefinition {
    let more = "Instant and sorcery spells you cast draw you an additional card and deal 1 additional damage.";
    with_static("Ral's Vanguard", 1, -5, vec![stat(more, StaticEffect::YourInstantsAndSorceriesDrawAndDealOneMore)])
}

/// Bosh, Iron Golem Avatar — {X}, sacrifice an artifact of mana value X: X damage.
pub fn bosh_iron_golem_avatar() -> CardDefinition {
    let throw = ActivatedAbility {
        sac_other_filter: Some((R::Artifact.and(R::ManaValueExactlyXFromCost), 1)),
        ..power(cost(&[x()]), dmg(tgt(R::any_target()), Value::XFromCost))
    };
    with_ability("Bosh, Iron Golem Avatar", 0, -2, throw)
}

/// Peacekeeper Avatar — {3}: an Arrest on a random creature of each opponent's.
pub fn peacekeeper_avatar() -> CardDefinition {
    let theirs = || Selector::ControlledBy { who: PlayerRef::Triggerer, filter: R::Creature };
    let arrest = seq(vec![
        Effect::TokenOfRandomCard { filter: named("Arrest") },
        Effect::Attach { what: Selector::LastCreatedToken, to: random_of(theirs()) },
    ]);
    let all = Effect::ForEachOpponent { body: Box::new(when(Predicate::SelectorExists(theirs()), arrest)) };
    with_ability("Peacekeeper Avatar", 0, 9, power(cost(&[generic(3)]), all))
}

/// Viridian Zealot Avatar — {2}, sacrifice a creature: Naturalize, and find another of it.
pub fn viridian_zealot_avatar() -> CardDefinition {
    let twin = Effect::SearchSameNameAs {
        who: PlayerRef::You,
        subject: Selector::SacrificedCard,
        to: ZoneDest::Hand(PlayerRef::You),
        count: None,
    };
    let zeal = power(cost(&[generic(2)]), seq(vec![destroy(tgt(R::Artifact.or(R::Enchantment))), twin]));
    with_ability("Viridian Zealot Avatar", 0, 2, ActivatedAbility { sac_other_filter: Some((R::Creature, 1)), ..zeal })
}

/// Birds of Paradise Avatar — your lands tap for any color.
pub fn birds_of_paradise_avatar() -> CardDefinition {
    with_static("Birds of Paradise Avatar", 0, -3, vec![grant_tap_for_any_color(yours(R::Land))])
}

/// Fallen Angel Avatar — a creature of yours that dies drains an opponent for 1.
pub fn fallen_angel_avatar() -> CardDefinition {
    let drain = on_target_opponent(seq(vec![lose(target_opponent(), 1), gain(1)]));
    with_trigger("Fallen Angel Avatar", 0, -5, on(EventKind::CreatureDied, EventScope::YourControl, drain))
}

/// Haakon, Stromgald Scourge Avatar — pay 1 life to cast a creature from your graveyard; it's a black Zombie Knight,
/// exiled when it dies.
pub fn haakon_stromgald_scourge_avatar() -> CardDefinition {
    let raise = Effect::GrantMayPlay {
        what: tgt(R::Creature.and(R::InYourGraveyard)),
        duration: MayPlayDuration::EndOfThisTurn,
        to_owner: false,
        exile_after: false,
        pay_own_cost: true,
        any_color: false,
    };
    let knighted = seq(vec![
        Effect::BecomeColor { what: them(), colors: vec![Color::Black], duration: Duration::Permanent, additive: false },
        Effect::BecomeCreatureType { what: them(), creature_types: vec![C::Zombie, C::Knight], duration: Duration::Permanent },
    ]);
    let mut cast = you_cast(R::Creature, knighted);
    cast = filtered(cast, Predicate::All(vec![Predicate::CastSpellMatches(R::Creature), Predicate::CastSpellFromGraveyard]));
    CardDefinition {
        static_abilities: vec![stat(
            "If a Zombie Knight would be put into your graveyard from the battlefield, exile it instead.",
            StaticEffect::DiesToExileInstead { filter: kind(C::Zombie).and(kind(C::Knight)) },
        )],
        triggered_abilities: vec![cast],
        ..with_ability("Haakon, Stromgald Scourge Avatar", 0, -3, ActivatedAbility { life_cost: 1, ..power(free(), raise) })
    }
}

/// Dakkon Blackblade Avatar — any colored card in your hand is a basic land of one of its colors, if you like.
pub fn dakkon_blackblade_avatar() -> CardDefinition {
    let forged = "You may play any colored card from your hand as a copy of a basic land card chosen at random that can produce mana of one of the card's colors.";
    with_static("Dakkon Blackblade Avatar", 1, 0, vec![stat(forged, StaticEffect::ColoredHandCardsPlayAsRandomBasics)])
}

/// Royal Assassin Avatar — upkeep: a card for a life.
pub fn royal_assassin_avatar() -> CardDefinition {
    with_trigger("Royal Assassin Avatar", -2, 0, upkeep(seq(vec![draw(1), lose(Selector::You, 1)])))
}

/// Figure of Destiny Avatar — {X}: a +1/+1 counter on a creature with fewer than X.
pub fn figure_of_destiny_avatar() -> CardDefinition {
    let small = R::WithFewerCountersThanX(CounterType::PlusOnePlusOne);
    with_ability("Figure of Destiny Avatar", 0, 3, power(cost(&[x()]), grow(tgt(R::Creature.and(small)), 1)))
}

/// Sakashima the Impostor Avatar — {2}: a creature of yours becomes a copy of target creature, name aside.
pub fn sakashima_the_impostor_avatar() -> CardDefinition {
    let copy = Effect::BecomeCopyOf {
        what: chosen_one(),
        source: Selector::Target(0),
        extra_creature_types: vec![],
        keep_own_triggered: false,
        keep_own_activated: false,
        keep_name: true,
    };
    let pose = Effect::WithTargets {
        what: tgt(R::Creature),
        body: Box::new(choose_one_then(my_creatures(), PlayerRef::You, copy)),
    };
    with_ability("Sakashima the Impostor Avatar", 0, 1, power(cost(&[generic(2)]), pose))
}

/// Loxodon Hierarch Avatar — sacrifice a permanent: regenerate a creature of yours.
pub fn loxodon_hierarch_avatar() -> CardDefinition {
    let mend = power(free(), Effect::Regenerate { what: tgt(mine()) });
    with_ability("Loxodon Hierarch Avatar", 0, 12, ActivatedAbility { sac_other_filter: Some((R::Permanent, 1)), ..mend })
}

/// Kresh the Bloodbraided Avatar — a creature of yours that is devoured leaves an Ooze of its power.
pub fn kresh_the_bloodbraided_avatar() -> CardDefinition {
    let power = || Value::PowerOf(arc(them()));
    let ooze = TokenDefinition { dynamic_pt: Some((power(), power())), ..token("Ooze", 0, 0, vec![Color::Green], vec![C::Ooze]) };
    let t = yours_when(EventKind::Performed(KeywordAct::Devoured), R::Creature, mint(n(1), ooze));
    with_trigger("Kresh the Bloodbraided Avatar", 1, -3, t)
}

/// Erhnam Djinn Avatar — a Saproling with each creature spell.
pub fn erhnam_djinn_avatar() -> CardDefinition {
    let saproling = token("Saproling", 1, 1, vec![Color::Green], vec![C::Saproling]);
    with_trigger("Erhnam Djinn Avatar", 0, 3, you_cast(R::Creature, mint(n(1), saproling)))
}

/// Jhoira of the Ghitu Avatar — {3}, discard a card: one of three random instants free, or of three sorceries.
pub fn jhoira_of_the_ghitu_avatar() -> CardDefinition {
    let three = |t: CardType| {
        let offer = RandomOffer { filter: R::HasCardType(t), count: 3, ..Default::default() };
        ActivatedAbility { discard_cost: discard_a_card(), ..power(cost(&[generic(3)]), Effect::OfferRandomCopies(Box::new(offer))) }
    };
    CardDefinition {
        activated_abilities: vec![
            three(CardType::Instant),
            ActivatedAbility { sorcery_speed: true, ..three(CardType::Sorcery) },
        ],
        ..avatar("Jhoira of the Ghitu Avatar", 1, 0)
    }
}

/// Nekrataal Avatar — your creature spells cost {B} less.
pub fn nekrataal_avatar() -> CardDefinition {
    let less = StaticEffect::ColoredOnlyCostReduction { filter: R::Creature, less: cost(&[b()]) };
    with_static("Nekrataal Avatar", -1, -4, vec![stat("Creature spells you cast cost {B} less to cast.", less)])
}

/// Necropotence Avatar — no draw step; each of your end steps past the first turn, a death counter, that many cards and
/// that much life.
pub fn necropotence_avatar() -> CardDefinition {
    let deaths = || counters_on(Selector::This, CounterType::Death);
    let toll = seq(vec![
        put(Selector::This, CounterType::Death, 1),
        draw_x(deaths()),
        Effect::LoseLife { who: Selector::You, amount: deaths() },
    ]);
    let t = filtered(end_step(toll), Predicate::ValueAtLeast(Value::TurnNumber, n(2)));
    CardDefinition {
        static_abilities: vec![stat("Skip your draw step.", StaticEffect::ControllerSkipsDrawStep)],
        ..with_trigger("Necropotence Avatar", 0, 4, t)
    }
}

/// Phage the Untouchable Avatar — pay 1 life for this turn's death touch, given or taken.
pub fn phage_the_untouchable_avatar() -> CardDefinition {
    let paid = |effect| ActivatedAbility { life_cost: 1, ..power(free(), effect) };
    CardDefinition {
        activated_abilities: vec![
            paid(Effect::TriggersThisTurn {
                triggered: vec![on_self(EventKind::ControllerDealtCombatDamage, destroy(them()))],
            }),
            paid(Effect::GrantTriggeredAbility {
                what: tgt(mine()),
                trigger: Box::new(on_self(EventKind::DealsCombatDamageToCreature, destroy(Selector::Target(0)))),
                duration: Duration::EndOfTurn,
            }),
        ],
        ..avatar("Phage the Untouchable Avatar", 0, -5)
    }
}

/// Two-Headed Giant of Foriys Avatar — menace, and each blocks one more.
pub fn two_headed_giant_of_foriys_avatar() -> CardDefinition {
    with_static(
        "Two-Headed Giant of Foriys Avatar",
        1,
        -4,
        vec![
            team_has("Creatures you control have menace.", Keyword::Menace),
            team_has("Each creature you control can block an additional creature each combat.", Keyword::CanBlockAdditional(1)),
        ],
    )
}

/// Dauntless Escort Avatar — your creatures have exalted.
pub fn dauntless_escort_avatar() -> CardDefinition {
    let lent = StaticEffect::GrantTriggeredAbility { filter: mine(), ability: Box::new(exalted()) };
    with_static("Dauntless Escort Avatar", 1, 1, vec![stat("Creatures you control have exalted.", lent)])
}

/// Etched Oracle Avatar — {W}{U}{B}{R}{G} pays for any spell of yours.
pub fn etched_oracle_avatar() -> CardDefinition {
    let five = "You may pay {W}{U}{B}{R}{G} rather than pay the mana cost for spells that you cast.";
    with_static("Etched Oracle Avatar", 1, -4, vec![stat(five, StaticEffect::FiveColorAlternativeCost)])
}

/// Reaper King Avatar — +1/+1 for each of a creature's colors.
pub fn reaper_king_avatar() -> CardDefinition {
    let motley = StaticEffect::PumpTeamByControlledPermanents {
        applies_to: R::Creature,
        count_filter: R::Any,
        per_power: 1,
        per_toughness: 1,
        count_graveyard: false,
        exclude_self: false,
        per_own_color: true,
        per_own_counter: None,
        per_own_pips: None,
        any_controller: false,
    };
    with_static("Reaper King Avatar", -2, -5, vec![stat("Each creature you control gets +1/+1 for each of its colors.", motley)])
}

/// Rumbling Slum Avatar — upkeep: 1 damage to each opponent.
pub fn rumbling_slum_avatar() -> CardDefinition {
    with_trigger("Rumbling Slum Avatar", 1, 1, upkeep(dmg(player(PlayerRef::EachOpponent), n(1))))
}

/// Murderous Redcap Avatar — a creature that enters with a counter may deal its power.
pub fn murderous_redcap_avatar() -> CardDefinition {
    let hit = Effect::DealDamageFrom { source: them(), to: tgt(R::any_target()), amount: Value::PowerOf(arc(them())) };
    let t = yours_when(EventKind::EntersBattlefield, R::Creature.and(R::WithAnyCounter), may("Have it deal damage equal to its power?", hit));
    with_trigger("Murderous Redcap Avatar", 0, -2, t)
}

/// Karona, False God Avatar — upkeep: a random permanent of yours for one of an opponent's.
pub fn karona_false_god_avatar() -> CardDefinition {
    let swap = Effect::ExchangeControl {
        a: random_of(each(yours(R::Permanent))),
        b: random_of(Selector::ControlledBy { who: PlayerRef::Target(0), filter: R::Permanent }),
    };
    with_trigger("Karona, False God Avatar", -1, 8, upkeep(on_target_opponent(swap)))
}

/// Mirri the Cursed Avatar — your creatures tap to drain another.
pub fn mirri_the_cursed_avatar() -> CardDefinition {
    let bite = tap_act(free(), seq(vec![pump(tgt(R::Creature.and(R::OtherThanSource)), -1, -1), grow(Selector::This, 1)]));
    let lent = StaticEffect::GrantActivatedAbility { applies_to: my_creatures(), ability: bite, condition: None };
    let text = "Creatures you control have \"{T}: Another target creature gets -1/-1 until end of turn. Put a +1/+1 counter on this creature.\"";
    with_static("Mirri the Cursed Avatar", -2, -3, vec![stat(text, lent)])
}

/// Maelstrom Archangel Avatar — end of combat: random cards at the costs of the creatures that connected; {3} for one.
pub fn maelstrom_archangel_avatar() -> CardDefinition {
    let offer = RandomOffer {
        filter: R::Nonland,
        same_cost_as: Some(each(mine().and(R::CombatDamagedAPlayerThisTurn))),
        price: Some(cost(&[generic(3)])),
        ..Default::default()
    };
    with_trigger("Maelstrom Archangel Avatar", 0, 5, combat_ends(Effect::OfferRandomCopies(Box::new(offer))))
}

/// Vampire Nocturnus Avatar — your top card revealed; while it's black, black creatures of yours get +2/+1.
pub fn vampire_nocturnus_avatar() -> CardDefinition {
    let night = StaticEffect::AnthemForFilterIf {
        filter: R::Creature.and(color(Color::Black)),
        power: 2,
        toughness: 1,
        keywords: vec![],
        condition: Predicate::EntityMatches { what: top_card(), filter: color(Color::Black) },
        all_players: false,
    };
    with_static(
        "Vampire Nocturnus Avatar",
        -1,
        -2,
        vec![
            stat("Play with the top card of your library revealed.", StaticEffect::TopOfLibraryRevealed),
            stat("As long as the top card of your library is black, black creatures you control get +2/+1.", night),
        ],
    )
}

/// Goblin Warchief Avatar — your attackers get +1/+0.
pub fn goblin_warchief_avatar() -> CardDefinition {
    let charge = StaticEffect::PumpPT { applies_to: each(mine().and(R::IsAttacking)), power: 1, toughness: 0 };
    with_static("Goblin Warchief Avatar", 1, 2, vec![stat("Attacking creatures you control get +1/+0.", charge)])
}

/// Heartwood Storyteller Avatar — your first creature each turn is {1} cheaper, an opponent's first other spell {1} dearer.
pub fn heartwood_storyteller_avatar() -> CardDefinition {
    with_static(
        "Heartwood Storyteller Avatar",
        -1,
        4,
        vec![
            stat("The first creature spell you cast each turn costs {1} less to cast.", StaticEffect::CostReductionFirstCreatureSpell { amount: 1 }),
            stat(
                "The first noncreature spell each opponent casts each turn costs {1} more to cast.",
                StaticEffect::OpponentsFirstSpellEachTurnCostsMore { filter: R::Noncreature, amount: 1 },
            ),
        ],
    )
}

/// Mayael the Anima Avatar — upkeep: a great creature on top goes to your hand; anything else may go under.
pub fn mayael_the_anima_avatar() -> CardDefinition {
    let great = Predicate::EntityMatches { what: top_card(), filter: R::Creature.and(R::PowerAtLeast(5)) };
    let under = may("Put it on the bottom of your library?", Effect::Move { what: top_card(), to: into_library(LibraryPosition::Bottom) });
    let shown = seq(vec![
        Effect::RevealTopCard { who: PlayerRef::You },
        Effect::If { cond: great, then: Box::new(Effect::Move { what: top_card(), to: ZoneDest::Hand(PlayerRef::You) }), else_: Box::new(under) },
    ]);
    with_trigger("Mayael the Anima Avatar", 1, 5, upkeep(shown))
}

/// Higure, the Still Wind Avatar — a nontoken creature that connects finds a random creature.
pub fn higure_the_still_wind_avatar() -> CardDefinition {
    let found = seq(vec![
        Effect::Move { what: random_of(in_your(Zone::Library, R::Creature)), to: ZoneDest::Hand(PlayerRef::You) },
        shuffle(),
    ]);
    let t = yours_when(EventKind::DealsCombatDamageToPlayer, R::Creature.and(R::NotToken), found);
    with_trigger("Higure, the Still Wind Avatar", -1, 3, t)
}

/// Stalking Tiger Avatar — {1} for a card with each creature spell.
pub fn stalking_tiger_avatar() -> CardDefinition {
    let t = you_cast(R::Creature, may_pay("Pay {1} to draw a card?", cost(&[generic(1)]), draw(1)));
    with_trigger("Stalking Tiger Avatar", 0, 2, t)
}

/// Morinfen Avatar — upkeep: 1 life for each permanent you control.
pub fn morinfen_avatar() -> CardDefinition {
    let toll = Effect::LoseLife { who: Selector::You, amount: how_many(yours(R::Permanent)) };
    with_trigger("Morinfen Avatar", 0, 30, upkeep(toll))
}

/// Mirror Entity Avatar — {X}: a type of your creatures is X/X and of every type.
pub fn mirror_entity_avatar() -> CardDefinition {
    let they = || each(mine().and(R::IsSourceChosenCreatureType));
    let become_x = seq(vec![
        Effect::SetBasePT { what: they(), power: Value::XFromCost, toughness: Value::XFromCost, duration: Duration::EndOfTurn },
        grant_eot(they(), Keyword::Changeling),
    ]);
    let mirror = Effect::ChooseCreatureTypeThen { who: PlayerRef::You, then: Box::new(become_x) };
    with_ability("Mirror Entity Avatar", 1, -2, power(cost(&[x()]), mirror))
}

/// Malfegor Avatar — the unearthed get +3/+0, and shuffle back in when exiled.
pub fn malfegor_avatar() -> CardDefinition {
    let raised = || R::Creature.and(R::WasUnearthed);
    let fury = Effect::PumpPT { what: them(), power: n(3), toughness: n(0), duration: Duration::Permanent };
    let home = Effect::Move { what: them(), to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Shuffled } };
    CardDefinition {
        triggered_abilities: vec![
            yours_when(EventKind::EntersBattlefield, raised(), fury),
            // As it left; then the card, where it went.
            yours_when(EventKind::PermanentLeavesBattlefield, raised().and(R::InExile), home),
        ],
        ..avatar("Malfegor Avatar", 2, -2)
    }
}

/// Platinum Angel Avatar — with an artifact, a creature, an enchantment and a land you can't lose.
pub fn platinum_angel_avatar() -> CardDefinition {
    let all_four = Predicate::All([R::Artifact, R::Creature, R::Enchantment, R::Land].into_iter().map(control).collect());
    let safe = StaticEffect::WhileCondition { condition: all_four, inner: Box::new(StaticEffect::ControllerCantLoseGame) };
    let text = "If you control an artifact, a creature, an enchantment, and a land, you can't lose the game and your opponents can't win the game.";
    with_static("Platinum Angel Avatar", -1, -2, vec![stat(text, safe)])
}

/// Arcanis, the Omnipotent Avatar — {X}, bounce a creature of mana value X: up to X cards, at random.
pub fn arcanis_the_omnipotent_avatar() -> CardDefinition {
    let insight = ActivatedAbility {
        bounce_other_filter: Some((R::Creature.and(R::ManaValueExactlyXFromCost), 1)),
        x_nonzero: true,
        ..power(cost(&[x()]), random_up_to(Value::XFromCost, draw_x(Value::XFromCost)))
    };
    with_ability("Arcanis, the Omnipotent Avatar", 1, -3, insight)
}

/// Grinning Demon Avatar — a nontoken creature of yours that dies costs an opponent a card.
pub fn grinning_demon_avatar() -> CardDefinition {
    let t = yours_when(EventKind::CreatureDied, R::NotToken, on_target_opponent(discards(target_opponent(), 1, false)));
    with_trigger("Grinning Demon Avatar", -1, -2, t)
}

/// Stonehewer Giant Avatar — each creature of yours enters with a random lesser Equipment on it.
pub fn stonehewer_giant_avatar() -> CardDefinition {
    let mv = || Value::ManaValueOf(arc(them()));
    let gear = R::HasArtifactSubtype(ArtifactSubtype::Equipment).and(R::ManaValueAtMostXFromCost);
    let hew = Effect::WithX {
        x: Value::Diff(arc(mv()), arc(n(1))),
        body: Box::new(seq(vec![
            Effect::TokenOfRandomCard { filter: gear },
            Effect::Attach { what: Selector::LastCreatedToken, to: them() },
        ])),
    };
    let t = yours_when(EventKind::EntersBattlefield, R::Creature, when(Predicate::ValueAtLeast(mv(), n(1)), hew));
    with_trigger("Stonehewer Giant Avatar", 1, -5, t)
}

/// Maralen of the Mornsong Avatar — pay life as the game begins; you never draw, but choose one of that many each turn.
pub fn maralen_of_the_mornsong_avatar() -> CardDefinition {
    let pay = seq(vec![
        Effect::ChooseNumberForSource { max: 40, pays_life: true, min: 0, own_creature_pt: false },
        Effect::LoseLife { who: Selector::You, amount: Value::ChosenNumberOfSource },
    ]);
    let find = seq(vec![
        Effect::LookPickToHand(Box::new(LookPick { count: Value::ChosenNumberOfSource, rest_on_top: true, ..Default::default() })),
        shuffle(),
    ]);
    CardDefinition {
        opening_hand: Some(OpeningHandEffect::BeginGame(pay)),
        static_abilities: vec![stat(
            "You can't draw cards.",
            StaticEffect::CapDrawsPerTurn { target: PlayerStaticTarget::Controller, max: 0 },
        )],
        ..with_trigger("Maralen of the Mornsong Avatar", 0, -3, step(TurnStep::Draw, find))
    }
}

/// Lyzolda, the Blood Witch Avatar — hellbent: double damage, and each opponent discards.
pub fn lyzolda_the_blood_witch_avatar() -> CardDefinition {
    let doubled = "Hellbent — As long as you have no cards in hand, if a source you control would deal damage to a permanent or player, it deals double that damage instead.";
    let t = filtered(end_step(discards(player(PlayerRef::EachOpponent), 1, false)), Predicate::HellbentActive { who: PlayerRef::You });
    CardDefinition {
        static_abilities: vec![stat(doubled, StaticEffect::DoubleYourSourcesDamageWhileHellbent)],
        ..with_trigger("Lyzolda, the Blood Witch Avatar", -1, -1, t)
    }
}

/// Flametongue Kavu Avatar — a nontoken creature of yours that enters deals 0 to 4, at random.
pub fn flametongue_kavu_avatar() -> CardDefinition {
    let spit = Effect::DealDamageFrom { source: them(), to: tgt(R::Creature), amount: Value::XFromCost };
    let t = yours_when(EventKind::EntersBattlefield, R::Creature.and(R::NotToken), random_up_to(n(4), spit));
    with_trigger("Flametongue Kavu Avatar", 0, -6, t)
}

/// Ashling, the Extinguisher Avatar — {5}, once a game on your turn: destroy all nonland permanents.
pub fn ashling_the_extinguisher_avatar() -> CardDefinition {
    let out = power(cost(&[generic(5)]), destroy(each(R::Permanent.and(R::Nonland))));
    with_ability("Ashling, the Extinguisher Avatar", 1, -3, only_if(your_turn(), ActivatedAbility { activate_once: true, ..out }))
}

/// Diamond Faerie Avatar — {S}: +1/+1.
pub fn diamond_faerie_avatar() -> CardDefinition {
    with_ability("Diamond Faerie Avatar", 0, 5, power(cost(&[ManaSymbol::Snow]), pump(tgt(mine()), 1, 1)))
}

/// Jaya Ballard Avatar — {X}, once a turn: 0 to X damage, at random.
pub fn jaya_ballard_avatar() -> CardDefinition {
    let burn = random_up_to(Value::XFromCost, dmg(tgt(R::any_target()), Value::XFromCost));
    with_ability("Jaya Ballard Avatar", 0, 1, ActivatedAbility { once_per_turn: true, ..power(cost(&[x()]), burn) })
}

/// Eladamri, Lord of Leaves Avatar — {G}{G} for each player on their first main phase.
pub fn eladamri_lord_of_leaves_avatar() -> CardDefinition {
    let bloom = Effect::AddMana { who: PlayerRef::ActivePlayer, pool: ManaPayload::Colors(vec![Color::Green, Color::Green]) };
    let t = on(EventKind::StepBegins(TurnStep::PreCombatMain), EventScope::AnyPlayer, bloom);
    with_trigger("Eladamri, Lord of Leaves Avatar", -1, 2, t)
}

/// Frenetic Efreet Avatar — your permanents phase; at your end step, a coin for an extra turn.
pub fn frenetic_efreet_avatar() -> CardDefinition {
    let phased = StaticEffect::GrantKeyword { applies_to: each(yours(R::Permanent)), keyword: Keyword::Phasing };
    let flip = Effect::FlipCoin {
        count: n(1),
        on_heads: Box::new(Effect::TakeExtraTurn { who: PlayerRef::You, count: n(1) }),
        on_tails: Box::new(Effect::Noop),
    };
    CardDefinition {
        static_abilities: vec![stat("Each permanent you control has phasing.", phased)],
        ..with_trigger("Frenetic Efreet Avatar", -1, -3, end_step(flip))
    }
}

/// Hermit Druid Avatar — upkeep: a random land from your library onto the battlefield.
pub fn hermit_druid_avatar() -> CardDefinition {
    let found = Effect::Move { what: random_of(in_your(Zone::Library, R::Land)), to: onto_yours() };
    with_trigger("Hermit Druid Avatar", -2, -2, upkeep(found))
}

/// Oni of Wild Places Avatar — haste for all, and one goes home each upkeep.
pub fn oni_of_wild_places_avatar() -> CardDefinition {
    CardDefinition {
        static_abilities: vec![team_has("Creatures you control have haste.", Keyword::Haste)],
        ..with_trigger(
            "Oni of Wild Places Avatar",
            0,
            -2,
            upkeep(Effect::ReturnOneYouControl { filter: R::Creature, keep_best: false }),
        )
    }
}

/// Ink-Eyes, Servant of Oni Avatar — an opponent starts a card down; {X} and X life steal from their graveyards.
pub fn ink_eyes_servant_of_oni_avatar() -> CardDefinition {
    let peek = Effect::DiscardChosen { from: player(PlayerRef::HostileOpponent), count: n(1), filter: R::Nonland };
    let theirs = R::Creature.and(R::InOpponentGraveyard).and(R::ManaValueExactlyXFromCost);
    let steal = power(cost(&[x()]), Effect::Move { what: tgt(theirs), to: onto_yours() });
    CardDefinition {
        opening_hand: Some(OpeningHandEffect::BeginGame(peek)),
        ..with_ability("Ink-Eyes, Servant of Oni Avatar", 0, -3, ActivatedAbility { x_life_cost: true, ..steal })
    }
}

/// Akroma, Angel of Wrath Avatar — each creature of yours enters with two of her seven abilities.
pub fn akroma_angel_of_wrath_avatar() -> CardDefinition {
    let gift = Effect::GainRandomKeywords {
        what: them(),
        among: vec![
            Keyword::Flying,
            Keyword::FirstStrike,
            Keyword::Trample,
            Keyword::Haste,
            Keyword::Protection(Color::Black),
            Keyword::Protection(Color::Red),
            Keyword::Vigilance,
        ],
        count: 2,
        missing: false,
        duration: Duration::Permanent,
    };
    with_trigger("Akroma, Angel of Wrath Avatar", 1, 7, yours_when(EventKind::EntersBattlefield, R::Creature, gift))
}

/// Seshiro the Anointed Avatar — your creatures are all of one more type, everywhere.
pub fn seshiro_the_anointed_avatar() -> CardDefinition {
    CardDefinition {
        opening_hand: Some(OpeningHandEffect::BeginGame(Effect::NameCreatureType { what: Selector::This })),
        ..with_static(
            "Seshiro the Anointed Avatar",
            0,
            -1,
            vec![
                stat(
                    "Creatures you control have the chosen type in addition to their other types.",
                    StaticEffect::MatchingAreChosenTypeToo { filter: mine() },
                ),
                stat(
                    "The same is true for creature spells you control and creature cards you own that aren't on the battlefield.",
                    StaticEffect::OwnedCardsOffBattlefieldAreChosenTypeToo { filter: R::Creature },
                ),
            ],
        )
    }
}

/// Master of the Wild Hunt Avatar — {2}{G}: a Wolf, an Antelope, a Cat or a Rhino, at random.
pub fn master_of_the_wild_hunt_avatar() -> CardDefinition {
    let beast = |name: &'static str, (p, t): (i32, i32), kind: C, keywords: Vec<Keyword>| {
        mint(n(1), TokenDefinition { keywords, ..token(name, p, t, vec![Color::Green], vec![kind]) })
    };
    let hunt = at_random([
        beast("Wolf", (2, 2), C::Wolf, vec![]),
        beast("Antelope", (2, 3), C::Antelope, vec![Keyword::Landwalk(crate::card::LandType::Forest)]),
        beast("Cat", (3, 2), C::Cat, vec![Keyword::Shroud]),
        beast("Rhino", (4, 4), C::Rhino, vec![Keyword::Trample]),
    ]);
    with_ability("Master of the Wild Hunt Avatar", 1, 3, power(cost(&[generic(2), g()]), hunt))
}

/// Braids, Conjurer Adept Avatar — {2}, {3} or {4}: each player may put down a land, an artifact or a creature.
pub fn braids_conjurer_adept_avatar() -> CardDefinition {
    CardDefinition {
        activated_abilities: vec![
            power(cost(&[generic(2)]), each_player_may_put(R::Land, true)),
            power(cost(&[generic(3)]), each_player_may_put(R::Artifact.and(R::Noncreature), false)),
            ActivatedAbility { sorcery_speed: true, ..power(cost(&[generic(4)]), each_player_may_put(R::Creature, false)) },
        ],
        ..avatar("Braids, Conjurer Adept Avatar", 0, 3)
    }
}

/// Sliver Queen Avatar — your other creature spells become random Slivers of the same mana value.
pub fn sliver_queen_avatar() -> CardDefinition {
    let sliver = R::Creature.and(kind(C::Sliver)).and(kind(C::Shapeshifter).negate()).and(R::ManaValueExactlyXFromCost);
    let hatch = Effect::WithX {
        x: Value::ManaValueOf(arc(them())),
        body: Box::new(seq(vec![
            Effect::MoveSpellToZone { what: them(), zone: CounteredSpellZone::Exile },
            when(
                Predicate::EntityMatches { what: them(), filter: R::InExile },
                Effect::TokenOfRandomCard { filter: sliver },
            ),
        ])),
    };
    with_trigger("Sliver Queen Avatar", 0, 7, you_cast(R::Creature.and(kind(C::Sliver).negate()), hatch))
}
