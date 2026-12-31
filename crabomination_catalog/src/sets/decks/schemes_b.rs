//! Archenemy: the schemes `sets::arc` doesn't have (the 2010 set's other half and Duskmourn Commander's), CR 904.
//! ⚠ "You" of a scheme is the archenemy; `me()` is that seat from inside another player's choice.

use super::cmdr_kit::*;
use crate::card::{
    CardDefinition, CardType, CounterType, CreatureType as C, EventKind, EventScope, EventSpec, Keyword, Predicate,
    SelectionRequirement as R, StaticAbility, Supertype, TokenDefinition, TriggeredAbility, WardCost,
};
use crate::effect::shortcut::{both, choose_one_then, chosen_one, on_target_opponent, token_copy_of};
use crate::effect::{
    Duration, Effect, ExtraManaKind, LibraryPosition, LookPick, PlayerRef, RevealMissDest, Selector, StaticEffect, Value, VoteOption, ZoneDest, ZoneRef,
};
use crate::game::types::TurnStep;
use crate::mana::Color;

fn scheme(name: &'static str, set_in_motion: Effect) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Scheme],
        triggered_abilities: vec![on_self(EventKind::SetInMotion, set_in_motion)],
        ..Default::default()
    }
}

fn ongoing(name: &'static str, static_abilities: Vec<StaticAbility>, triggered_abilities: Vec<TriggeredAbility>) -> CardDefinition {
    CardDefinition {
        name,
        card_types: vec![CardType::Scheme],
        supertypes: vec![Supertype::Ongoing],
        static_abilities,
        triggered_abilities,
        ..Default::default()
    }
}

fn abandon() -> Effect {
    Effect::AbandonThisScheme
}

fn opponents() -> Selector {
    player(PlayerRef::EachOpponent)
}

fn nonland() -> R {
    R::Permanent.and(R::Nonland)
}

fn for_each_opponent(body: Effect) -> Effect {
    Effect::ForEachOpponent { body: Box::new(body) }
}

fn six_lands() -> Predicate {
    control_n(R::Land, 6)
}

/// "At the beginning of your opponents' end step": each opposing player's.
fn opponents_end_step(effect: Effect) -> TriggeredAbility {
    on(EventKind::StepBegins(TurnStep::End), EventScope::OpponentControl, effect)
}

fn each_end_step(cond: Predicate, effect: Effect) -> TriggeredAbility {
    filtered(on(EventKind::StepBegins(TurnStep::End), EventScope::AnyPlayer, effect), cond)
}

fn me() -> PlayerRef {
    PlayerRef::ControllerOf(arc(Selector::This))
}

/// "Target opponent chooses self or others": `mine` is done as that player, `others` as you to each of your other opponents (`Triggerer`).
fn self_or_others(mine: Effect, others: Effect) -> Effect {
    let rest = for_each_opponent(when(not(Predicate::SamePlayer(PlayerRef::Triggerer, PlayerRef::Target(0))), others));
    on_target_opponent(Effect::PlayerChoosesOne {
        who: PlayerRef::Target(0),
        options: vec![VoteOption::new("Self", mine), VoteOption::new("Others", Effect::AsPlayer { who: me(), body: Box::new(rest) })],
    })
}

fn sacrifices(who: Selector, count: i32, filter: R) -> Effect {
    Effect::Sacrifice { who, count: n(count), filter }
}

fn scarecrow() -> TokenDefinition {
    TokenDefinition {
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: vec![Keyword::Vigilance],
        ..token("Scarecrow", 4, 4, vec![], vec![C::Scarecrow])
    }
}

fn devil() -> TokenDefinition {
    TokenDefinition {
        triggered_abilities: vec![on_self(EventKind::CreatureDied, dmg(tgt(R::any_target()), n(1)))],
        ..token("Devil", 1, 1, vec![Color::Red], vec![C::Devil])
    }
}

fn horror() -> TokenDefinition {
    token("Horror", 3, 3, vec![Color::Black], vec![C::Horror])
}

/// "For each opponent, create a token that attacks that player each combat if able."
fn one_after_each(body: TokenDefinition) -> Effect {
    for_each_opponent(seq(vec![mint(n(1), body), hunts(Selector::LastCreatedToken, player(PlayerRef::Triggerer))]))
}

fn hunts(attacker: Selector, defender: Selector) -> Effect {
    Effect::MustAttackPlayerFor { attacker, defender, duration: Duration::Permanent }
}

fn onto_yours() -> ZoneDest {
    ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false }
}

fn draw(k: i32) -> Effect {
    Effect::Draw { who: Selector::You, amount: n(k) }
}

fn your_commander() -> R {
    R::IsCommander.and(R::OwnedByYou)
}

fn locked(who: Selector, spells: Option<R>, attack: bool) -> Effect {
    Effect::LockUntilYourNextTurn { who, spells, attack }
}

/// A Display of My Dark Power — until your next turn, lands tapped for mana add one more of it.
pub fn a_display_of_my_dark_power() -> CardDefinition {
    let flare = StaticEffect::ExtraManaOnLandTap { enchanted_only: false, filter: R::Any, extra: ExtraManaKind::Mirror, while_monarch: false };
    scheme("A Display of My Dark Power", Effect::StaticsUntilYourNextTurn { statics: vec![stat("Lands add one more mana.", flare)] })
}

/// A Premonition of Your Demise — two cards, and their mana value to any target.
pub fn a_premonition_of_your_demise() -> CardDefinition {
    let nonlands = || Selector::MatchingAmong { inner: arc(Selector::LastMoved), filter: R::Nonland };
    let burn = Effect::ReflexiveTrigger { body: Box::new(dmg(tgt(R::any_target()), Value::XFromCost)) };
    scheme(
        "A Premonition of Your Demise",
        seq(vec![
            Effect::Move { what: Selector::TopOfLibrary { who: PlayerRef::You, count: n(2) }, to: ZoneDest::Hand(PlayerRef::You) },
            when(
                Predicate::SelectorExists(nonlands()),
                Effect::WithX { x: Value::TotalManaValueOf(arc(nonlands())), body: Box::new(burn) },
            ),
        ]),
    )
}

/// A Reckoning Approaches — a creature off your top six.
pub fn a_reckoning_approaches() -> CardDefinition {
    scheme(
        "A Reckoning Approaches",
        Effect::LookPickToHand(Box::new(LookPick {
            who: PlayerRef::You,
            count: n(6),
            pick_filter: Some(R::Creature),
            to_battlefield: true,
            optional: true,
            ..Default::default()
        })),
    )
}

/// All Shall Smolder in My Wake — up to one artifact, one enchantment and one nonbasic land.
pub fn all_shall_smolder_in_my_wake() -> CardDefinition {
    let slot = |slot, filter| Selector::TargetFiltered { slot, filter };
    let all = both(both(slot(0, R::Artifact), slot(1, R::Enchantment)), slot(2, R::Land.and(R::IsBasicLand.negate())));
    scheme("All Shall Smolder in My Wake", Effect::OptionalTargets { min: 0, body: Box::new(destroy(all)) })
}

/// Approach My Molten Realm — until your next turn, damage is doubled.
pub fn approach_my_molten_realm() -> CardDefinition {
    scheme(
        "Approach My Molten Realm",
        Effect::StaticsUntilYourNextTurn { statics: vec![stat("Damage is doubled.", StaticEffect::DoubleDamageDealt)] },
    )
}

/// Because I Have Willed It — your spells cost {1} less, until an opponent casts four in a turn.
pub fn because_i_have_willed_it() -> CardDefinition {
    let four = Predicate::ValueAtLeast(Value::SpellsCastThisTurn(PlayerRef::ActivePlayer), n(4));
    ongoing(
        "Because I Have Willed It",
        vec![stat("Spells you cast cost {1} less to cast.", StaticEffect::CostReduction { filter: R::Any, amount: 1 })],
        vec![filtered(opponents_end_step(abandon()), four)],
    )
}

/// Behold My Grandeur — {U}{B}{R}, and off six lands a card of mana value 6 or more.
pub fn behold_my_grandeur() -> CardDefinition {
    let search = Effect::Search { who: PlayerRef::You, filter: R::ManaValueAtLeast(6), to: ZoneDest::Hand(PlayerRef::You) };
    let mut d = scheme("Behold My Grandeur", mana_of(vec![Color::Blue, Color::Black, Color::Red]));
    d.triggered_abilities.push(on_self(
        EventKind::SetInMotion,
        when(six_lands(), may("Search for a card with mana value 6 or greater?", search)),
    ));
    d
}

/// Bow to My Command — one opponent's creatures leave you alone, until they tap eight power.
pub fn bow_to_my_command() -> CardDefinition {
    let theirs = R::Creature.and(R::ControlledByChosenPlayerOfSource);
    let spared = StaticEffect::CreaturesCantAttackController { protect_planeswalkers: true, filter: Some(theirs) };
    let bow = Effect::MayTapTotalPower { who: PlayerRef::ActivePlayer, power: 8, then: Box::new(abandon()) };
    ongoing(
        "Bow to My Command",
        vec![stat("Creatures the chosen player controls can't attack you or planeswalkers you control.", spared)],
        vec![on_self(EventKind::SetInMotion, Effect::ChoosePlayerForSource { opponent: true }), opponents_end_step(bow)],
    )
}

/// Chaos Is My Plaything — a permanent from each opponent is gone, and everyone finds another.
pub fn chaos_is_my_plaything() -> CardDefinition {
    let find = Effect::RevealUntilFind {
        who: PlayerRef::You,
        find: R::PermanentCard,
        to: onto_yours(),
        cap: Value::LibrarySizeOf(PlayerRef::You),
        life_per_revealed: 0,
        miss_dest: RevealMissDest::BottomRandom,
    };
    scheme(
        "Chaos Is My Plaything",
        seq(vec![
            Effect::ForEachOpponentTarget {
                body: Box::new(targets(1, 8, R::Permanent.and(R::ControlledByOpponent), Effect::Exile { what: Selector::Target(0) })),
            },
            Effect::EachPlayerDoes { who: PlayerRef::EachPlayer, body: Box::new(find) },
        ]),
    )
}

/// Choose Your Champion — until your next turn only you and the opponent's pick cast spells and attack.
pub fn choose_your_champion() -> CardDefinition {
    let rest = when(
        not(Predicate::SamePlayer(PlayerRef::Triggerer, PlayerRef::ChosenPlayerOfSource)),
        locked(player(PlayerRef::Triggerer), Some(R::Any), true),
    );
    scheme(
        "Choose Your Champion",
        on_target_opponent(seq(vec![
            Effect::AsPlayer { who: PlayerRef::Target(0), body: Box::new(Effect::ChoosePlayerForSource { opponent: false }) },
            for_each_opponent(rest),
        ])),
    )
}

/// Dance, Pathetic Marionette — each opponent reveals to a creature; one of them dances for you.
pub fn dance_pathetic_marionette() -> CardDefinition {
    let find = Effect::RevealUntilFind {
        who: PlayerRef::Triggerer,
        find: R::Creature,
        to: ZoneDest::Exile,
        cap: Value::LibrarySizeOf(PlayerRef::Triggerer),
        life_per_revealed: 0,
        miss_dest: RevealMissDest::Graveyard,
    };
    let shown = || Selector::ExiledThisResolution { filter: R::Creature.and(R::InExile) };
    scheme(
        "Dance, Pathetic Marionette",
        seq(vec![
            for_each_opponent(find),
            choose_one_then(shown(), PlayerRef::You, Effect::Move { what: chosen_one(), to: onto_yours() }),
            Effect::Move { what: shown(), to: ZoneDest::Graveyard },
        ]),
    )
}

/// Dark Wings Bring Your Downfall — a 5/5 flying Demon with each attack, until two of yours die in a turn.
pub fn dark_wings_bring_your_downfall() -> CardDefinition {
    let demon = TokenDefinition { keywords: vec![Keyword::Flying], ..token("Demon", 5, 5, vec![Color::Black], vec![C::Demon]) };
    let swoop = Effect::CreateTokenAttacking { who: PlayerRef::You, count: n(1), definition: arc(demon), cleanup: Default::default(), defender: None };
    let two = Predicate::ValueAtLeast(Value::CreaturesDiedThisTurn(PlayerRef::You), n(2));
    ongoing(
        "Dark Wings Bring Your Downfall",
        vec![],
        vec![on(EventKind::YouAttack, EventScope::YourControl, swoop), each_end_step(two, abandon())],
    )
}

/// Every Dream a Nightmare — a card from each opponent, and one for you for each land among them.
pub fn every_dream_a_nightmare() -> CardDefinition {
    scheme(
        "Every Dream a Nightmare",
        seq(vec![
            discards(opponents(), 1, false),
            Effect::Draw { who: Selector::You, amount: Value::CountOf(arc(Selector::DiscardedThisResolution { filter: R::Land })) },
        ]),
    )
}

/// Every Last Vestige Shall Rot — pay {X}: a player's small nonland permanents go under their libraries.
pub fn every_last_vestige_shall_rot() -> CardDefinition {
    let small = Selector::ControlledBy { who: PlayerRef::Target(0), filter: nonland().and(R::ManaValueAtMostXFromCost) };
    let under = ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Bottom };
    scheme(
        "Every Last Vestige Shall Rot",
        target_player(
            R::Player,
            Effect::MayPayX { description: "Pay {X} to bury what costs that or less?".into(), body: Box::new(Effect::Move { what: small, to: under }) },
        ),
    )
}

/// Feed the Machine — two creatures from one, or one from each of the others.
pub fn feed_the_machine() -> CardDefinition {
    scheme(
        "Feed the Machine",
        self_or_others(sacrifices(Selector::You, 2, R::Creature), sacrifices(player(PlayerRef::Triggerer), 1, R::Creature)),
    )
}

/// For Each of You, a Gift — a 3/3 Horror after each opponent.
pub fn for_each_of_you_a_gift() -> CardDefinition {
    scheme("For Each of You, a Gift", one_after_each(horror()))
}

/// I Am Duskmourn — one free spell at an end step of yours.
pub fn i_am_duskmourn() -> CardDefinition {
    let free = Effect::PlayerMayCastFromHandFree { who: PlayerRef::You, if_cast: Box::new(abandon()), else_: Box::new(Effect::Noop) };
    ongoing("I Am Duskmourn", vec![], vec![end_step(free)])
}

/// I Am Never Alone — another of your commander, not legendary.
pub fn i_am_never_alone() -> CardDefinition {
    let mut copy = token_copy_of(PlayerRef::You, n(1), chosen_one());
    if let Effect::CreateTokenCopyOf { non_legendary, .. } = &mut copy {
        *non_legendary = true;
    }
    // Wherever everyone can see it.
    let zone = Selector::EachMatching { zone: ZoneRef::Command, filter: your_commander() };
    let commanders = Selector::Both(arc(each(your_commander())), arc(zone));
    scheme("I Am Never Alone", choose_one_then(commanders, PlayerRef::You, copy))
}

/// I Am Untouchable — hexproof all round, until combat damage gets through.
pub fn i_am_untouchable() -> CardDefinition {
    let yours_have = StaticEffect::GrantKeyword { applies_to: each(yours(R::Permanent)), keyword: Keyword::Hexproof };
    ongoing(
        "I Am Untouchable",
        vec![stat("You have hexproof.", StaticEffect::ControllerHasHexproof), stat("Permanents you control have hexproof.", yours_have)],
        vec![TriggeredAbility {
            event: EventSpec::new(EventKind::ControllerDealtCombatDamage, EventScope::SelfSource).once_per_batch(),
            effect: seq(vec![mint(n(1), scarecrow()), abandon()]),
        }],
    )
}

/// I Call for Slaughter — three Devils with haste, and one more damage from all you have this turn.
pub fn i_call_for_slaughter() -> CardDefinition {
    scheme(
        "I Call for Slaughter",
        seq(vec![
            mint(n(3), devil()),
            grant_eot(Selector::LastCreatedTokens, Keyword::Haste),
            Effect::StaticsThisTurn {
                statics: vec![stat("Sources you control deal 1 more damage.", StaticEffect::YourSourcesDealExtraDamage { amount: 1 })],
            },
        ]),
    )
}

/// I Call on the Ancient Magics — a card for each of them, then two for you.
pub fn i_call_on_the_ancient_magics() -> CardDefinition {
    let hand = || ZoneDest::Hand(PlayerRef::You);
    scheme(
        "I Call on the Ancient Magics",
        seq(vec![
            Effect::EachPlayerDoes {
                who: PlayerRef::EachOpponent,
                body: Box::new(Effect::Search { who: PlayerRef::You, filter: R::Any, to: hand() }),
            },
            Effect::SearchUpToN { who: PlayerRef::You, filter: R::Any, to: hand(), count: n(2) },
        ]),
    )
}

/// I Know All, I See All — you untap in every untap step, until three cards hit your graveyard in a turn.
pub fn i_know_all_i_see_all() -> CardDefinition {
    let three = Predicate::ValueAtLeast(Value::CardsPutIntoGraveyardThisTurn(PlayerRef::You), n(3));
    ongoing(
        "I Know All, I See All",
        vec![stat("Untap all permanents you control during each opponent's untap step.", StaticEffect::UntapAllYoursEachUntapStep)],
        vec![each_end_step(three, abandon())],
    )
}

/// I Will Savor Your Agony — three of: a creature destroyed, a card, 5 life.
pub fn i_will_savor_your_agony() -> CardDefinition {
    let modes = [
        destroy(tgt(R::Creature)),
        Effect::Draw { who: tgt(R::Player), amount: n(1) },
        Effect::GainLife { who: tgt(R::Player), amount: n(5) },
    ];
    // "You may choose the same mode more than once": each is printed three times.
    scheme("I Will Savor Your Agony", Effect::ChooseN { picks: vec![0, 1, 2], modes: [modes.clone(), modes.clone(), modes].concat(), up_to: None })
}

/// Ignite the Cloneforge! — a copy of an opponent's permanent.
pub fn ignite_the_cloneforge() -> CardDefinition {
    scheme("Ignite the Cloneforge!", token_copy_of(PlayerRef::You, n(1), tgt(R::Permanent.and(R::ControlledByOpponent))))
}

/// Imprison This Insolent Wretch — one opponent doesn't untap, until somebody turns to them.
pub fn imprison_this_insolent_wretch() -> CardDefinition {
    let held = StaticEffect::PreventUntapGlobal { applies_to: each(R::Permanent.and(R::ControlledByChosenPlayerOfSource)), condition: None };
    let attacked = Predicate::ValueAtLeast(Value::AttackersOfPlayerMatching { who: PlayerRef::ChosenPlayerOfSource, filter: R::Any }, n(1));
    ongoing(
        "Imprison This Insolent Wretch",
        vec![stat("Permanents the chosen player controls don't untap during their untap step.", held)],
        vec![
            on_self(EventKind::SetInMotion, Effect::ChoosePlayerForSource { opponent: true }),
            TriggeredAbility {
                event: EventSpec::new(EventKind::Attacks, EventScope::AnyPlayer).with_filter(attacked).once_per_batch(),
                effect: abandon(),
            },
            on(EventKind::BecameTarget, EventScope::ChosenPlayerTargeted, abandon()),
        ],
    )
}

/// Into the Earthen Maw — a flyer, a creature on the ground and a graveyard, up to one each.
pub fn into_the_earthen_maw() -> CardDefinition {
    let slot = |slot, filter| Selector::TargetFiltered { slot, filter };
    let flying = || R::HasKeyword(Keyword::Flying);
    let buried = Selector::CardsInZone { who: PlayerRef::Target(2), zone: crate::card::Zone::Graveyard, filter: R::Any };
    scheme(
        "Into the Earthen Maw",
        Effect::OptionalTargets {
            min: 0,
            body: Box::new(seq(vec![
                Effect::Exile { what: both(slot(0, R::Creature.and(flying())), slot(1, R::Creature.and(flying().negate()))) },
                when(Predicate::EntityMatches { what: slot(2, R::OpponentPlayer), filter: R::Player }, Effect::Exile { what: buried }),
            ])),
        },
    )
}

/// Know Evil — one opponent can't attack, another can't cast creatures, a third nothing but creatures.
pub fn know_evil() -> CardDefinition {
    let other = |slot: u8| {
        let filter = (0..slot).fold(R::OpponentPlayer, |f, s| f.and(R::OtherThanTargetSlot(s)));
        Selector::TargetFiltered { slot, filter }
    };
    scheme(
        "Know Evil",
        Effect::OptionalTargets {
            min: 0,
            body: Box::new(seq(vec![
                locked(other(0), None, true),
                locked(other(1), Some(R::Creature), false),
                locked(other(2), Some(R::Creature.negate()), false),
            ])),
        },
    )
}

/// May Civilization Collapse — two lands from one, or one from each of the others.
pub fn may_civilization_collapse() -> CardDefinition {
    scheme(
        "May Civilization Collapse",
        self_or_others(sacrifices(Selector::You, 2, R::Land), sacrifices(player(PlayerRef::Triggerer), 1, R::Land)),
    )
}

/// Mine Is the Only Truth — a card for every spell, until your upkeep after a turn you drew in.
pub fn mine_is_the_only_truth() -> CardDefinition {
    ongoing(
        "Mine Is the Only Truth",
        vec![],
        vec![
            on(EventKind::SpellCast, EventScope::AnyPlayer, draw(1)),
            filtered(upkeep(abandon()), Predicate::PlayerDrewLastTurn { who: PlayerRef::You }),
        ],
    )
}

/// Mortal Flesh Is Weak — every opponent is as weak as the weakest.
pub fn mortal_flesh_is_weak() -> CardDefinition {
    scheme("Mortal Flesh Is Weak", Effect::SetLifeTotal { who: opponents(), amount: Value::LowestOpponentLife })
}

/// My Champion Stands Supreme — ward {2} for your commander, which grows as it attacks, while it stands.
pub fn my_champion_stands_supreme() -> CardDefinition {
    let ward = StaticEffect::GrantKeyword { applies_to: each(your_commander()), keyword: Keyword::Ward(WardCost::generic(2)) };
    let it = |kind, effect| filtered(on(kind, EventScope::AnyPlayer, effect), subject(your_commander()));
    ongoing(
        "My Champion Stands Supreme",
        vec![stat("Your commander has ward {2}.", ward)],
        vec![
            it(EventKind::Attacks, grow(Selector::TriggerSource, 2)),
            it(EventKind::PermanentLeavesBattlefield, abandon()),
        ],
    )
}

/// My Crushing Masterstroke — everything they have is yours this turn, and turns on them.
pub fn my_crushing_masterstroke() -> CardDefinition {
    let it = || Selector::TriggerSource;
    let turn_on_them = Effect::MustAttackPlayerThisTurn { attacker: it(), defender: player(PlayerRef::OwnerOf(arc(it()))) };
    scheme(
        "My Crushing Masterstroke",
        Effect::ForEach {
            selector: each(nonland().and(R::ControlledByOpponent)),
            body: Box::new(seq(vec![
                Effect::GainControl { what: it(), to: None, duration: Duration::EndOfTurn },
                untap(it()),
                grant_eot(it(), Keyword::Haste),
                when(subject(R::Creature), turn_on_them),
            ])),
        },
    )
}

/// My Followers Ascend — five +1/+1 counters, flying and vigilance for one of yours, or a Scarecrow.
pub fn my_followers_ascend() -> CardDefinition {
    let ascend = seq(vec![
        grow(chosen_one(), 5),
        grant_eot(chosen_one(), Keyword::Flying),
        grant_eot(chosen_one(), Keyword::Vigilance),
    ]);
    scheme(
        "My Followers Ascend",
        Effect::If {
            cond: control(R::Creature),
            then: Box::new(choose_one_then(each(yours(R::Creature)), PlayerRef::You, ascend)),
            else_: Box::new(mint(n(1), scarecrow())),
        },
    )
}

/// My Forces Are Innumerable — a Horror each turn, until an opponent gives up two creatures.
pub fn my_forces_are_innumerable() -> CardDefinition {
    let pay = Effect::MaySacrifice {
        description: "Sacrifice two creatures to end My Forces Are Innumerable?".into(),
        filter: R::Creature,
        count: n(2),
        then: Box::new(abandon()),
        else_: None,
    };
    ongoing(
        "My Forces Are Innumerable",
        vec![],
        vec![
            end_step(mint(n(1), horror())),
            opponents_end_step(Effect::AsPlayer { who: PlayerRef::ActivePlayer, body: Box::new(pay) }),
        ],
    )
}

/// My Laughter Echoes — a scheme set in motion a second time.
pub fn my_laughter_echoes() -> CardDefinition {
    let echo = may(
        "Abandon My Laughter Echoes to set that scheme in motion again?",
        seq(vec![abandon(), Effect::SetSchemeInMotionAgain { what: Selector::TriggerSource }]),
    );
    ongoing(
        "My Laughter Echoes",
        vec![],
        vec![filtered(
            on(EventKind::SetInMotion, EventScope::YourControl, echo),
            subject(R::HasSupertype(Supertype::Ongoing).negate()),
        )],
    )
}

/// My Tendrils Run Deep — a land more each turn, then two cards at six.
pub fn my_tendrils_run_deep() -> CardDefinition {
    ongoing(
        "My Tendrils Run Deep",
        vec![stat("You may play an additional land on each of your turns.", StaticEffect::ExtraLandPerTurn)],
        vec![filtered(end_step(seq(vec![draw(2), abandon()])), six_lands())],
    )
}

/// My Undead Horde Awakens — a creature out of an opponent's graveyard each turn, until one of them dies.
pub fn my_undead_horde_awakens() -> CardDefinition {
    let raise = Effect::Move { what: Selector::Target(0), to: onto_yours() };
    ongoing(
        "My Undead Horde Awakens",
        vec![],
        vec![
            end_step(up_to(1, R::Creature.and(R::InOpponentGraveyard), raise)),
            filtered(on(EventKind::CreatureDied, EventScope::AnyPlayer, abandon()), subject(R::PutOntoBattlefieldBySource)),
        ],
    )
}

/// My Will Is Irresistible — you pick three of their permanents, an opponent spares one.
pub fn my_will_is_irresistible() -> CardDefinition {
    let take = Effect::GainControl { what: Selector::SeparatedPile { chosen: false }, to: None, duration: Duration::Permanent };
    let spare = Effect::ChooseOneAmong {
        what: chosen_one(),
        chooser: PlayerRef::Target(0),
        chosen: Box::new(Effect::Noop),
        other: Box::new(take),
    };
    let pick = Effect::ChooseSomeAmong {
        what: each(nonland().and(R::ControlledByYou.negate())),
        chooser: PlayerRef::You,
        count: n(3),
        up_to: true,
        chosen: Box::new(spare),
        other: Box::new(Effect::Noop),
    };
    scheme("My Will Is Irresistible", on_target_opponent(pick))
}

/// My Wings Enfold All — two cards, or a copy of each instant and sorcery you cast this turn.
pub fn my_wings_enfold_all() -> CardDefinition {
    let spells = R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery));
    let copy = you_cast(spells, Effect::CopySpellMayChooseTargets { what: Selector::TriggerSource, count: n(1) });
    scheme("My Wings Enfold All", Effect::ChooseMode(vec![draw(2), Effect::TriggersThisTurn { triggered: vec![copy] }]))
}

/// My Wish Is Your Command — a noncreature spell out of an opponent's hand, free.
pub fn my_wish_is_your_command() -> CardDefinition {
    scheme(
        "My Wish Is Your Command",
        Effect::LookAtHandCastFree { who: opponents(), filter: Some(R::Creature.negate().and(R::Nonland)) },
    )
}

/// Nature Demands an Offering — an opponent picks a creature, an artifact, an enchantment and a land of theirs to be shuffled away.
pub fn nature_demands_an_offering() -> CardDefinition {
    let away = || Effect::Move { what: chosen_one(), to: ZoneDest::Library { who: PlayerRef::OwnerOfMoved, pos: LibraryPosition::Shuffled } };
    let offer = |kind: R| choose_one_then(each(kind.and(R::ControlledByYou.negate())), PlayerRef::Target(0), away());
    scheme(
        "Nature Demands an Offering",
        on_target_opponent(seq([R::Creature, R::Artifact, R::Enchantment, R::Land].map(offer).to_vec())),
    )
}

/// Nature Shields Its Own — a Plant in front of each unblocked attacker, until four come at once.
pub fn nature_shields_its_own() -> CardDefinition {
    let plant = arc(token("Plant", 0, 1, vec![Color::Green], vec![C::Plant]));
    let four = Predicate::ValueAtLeast(Value::AttackersOfPlayerMatching { who: PlayerRef::You, filter: R::Any }, n(4));
    ongoing(
        "Nature Shields Its Own",
        vec![],
        vec![
            on(
                EventKind::AttacksAndIsntBlocked,
                EventScope::OpponentAttackerUnblockedAttackingYou,
                Effect::CreateTokenBlockingThat { definition: plant },
            ),
            TriggeredAbility {
                event: EventSpec::new(EventKind::Attacks, EventScope::AnyPlayer).with_filter(four).once_per_batch(),
                effect: Effect::AtEndOfCombat { body: Box::new(abandon()) },
            },
        ],
    )
}

/// No Secret Is Hidden from Me — a free spell off your library, two off six lands.
pub fn no_secret_is_hidden_from_me() -> CardDefinition {
    let once = || Effect::ExileTopUntilNonlandMayPlay {
        who: PlayerRef::You,
        duration: crate::card::MayPlayDuration::EndOfThisTurn,
        free: true,
        hand_unless_mv_below: None,
        grant_to_exiling_player: false,
        cast_now: true,
        discard_cost: false,
    };
    scheme("No Secret Is Hidden from Me", seq(vec![once(), when(six_lands(), once())]))
}

/// Nothing Can Stop Me Now — one damage less from each of their sources, until 5 in a turn.
pub fn nothing_can_stop_me_now() -> CardDefinition {
    let five = Predicate::ValueAtLeast(Value::DamageTakenThisTurn(PlayerRef::You), n(5));
    ongoing(
        "Nothing Can Stop Me Now",
        vec![stat(
            "If a source an opponent controls would deal damage to you, prevent 1 of that damage.",
            StaticEffect::ReduceDamageToControllerFromSource { filter: R::ControlledByOpponent, amount: 1 },
        )],
        vec![each_end_step(five, abandon())],
    )
}

/// Only Blood Ends Your Nightmares — a creature from each opponent, or two cards.
pub fn only_blood_ends_your_nightmares() -> CardDefinition {
    let them = || player(PlayerRef::Triggerer);
    let bleed = Effect::If {
        cond: Predicate::CanSacrifice { who: PlayerRef::Triggerer, filter: R::Creature },
        then: Box::new(sacrifices(them(), 1, R::Creature)),
        else_: Box::new(discards(them(), 2, false)),
    };
    scheme("Only Blood Ends Your Nightmares", Effect::ForEach { selector: opponents(), body: Box::new(bleed) })
}

/// Only I Know What Awaits — from your hand, a permanent of each type your opponents have.
pub fn only_i_know_what_awaits() -> CardDefinition {
    let put = |t: CardType| {
        when(
            Predicate::SelectorExists(each(R::HasCardType(t.clone()).and(R::ControlledByOpponent))),
            Effect::PutFromHandOntoBattlefield {
                who: PlayerRef::You,
                filter: R::HasCardType(t).and(R::PermanentCard),
                count: n(1),
                tapped: false,
                haste: false,
                sacrifice_eot: false,
                return_eot: false,
                then: None,
            },
        )
    };
    let types =
        [CardType::Artifact, CardType::Battle, CardType::Creature, CardType::Enchantment, CardType::Kindred, CardType::Land, CardType::Planeswalker];
    scheme("Only I Know What Awaits", seq(types.map(put).to_vec()))
}

/// Perhaps You've Met My Cohort — a planeswalker, onto the battlefield.
pub fn perhaps_youve_met_my_cohort() -> CardDefinition {
    scheme("Perhaps You've Met My Cohort", Effect::Search { who: PlayerRef::You, filter: R::Planeswalker, to: onto_yours() })
}

/// Plots That Span Centuries — next time, three schemes.
pub fn plots_that_span_centuries() -> CardDefinition {
    scheme("Plots That Span Centuries", Effect::NextSchemesSetInMotion { count: 3 })
}

/// Power Without Equal — three cards, any hand size, and off six lands three free spells.
pub fn power_without_equal() -> CardDefinition {
    let free = || Effect::MayCastFromHandFreeMatching { filter: R::Nonland, max_mv: n(99), else_: Box::new(Effect::Noop) };
    scheme(
        "Power Without Equal",
        seq(vec![
            draw(3),
            Effect::NoMaxHandSizeUntilNextTurn { who: Selector::You },
            when(six_lands(), seq(vec![free(), free(), free()])),
        ]),
    )
}

/// Reality Is Mine to Control — a copy of one spell of yours.
pub fn reality_is_mine_to_control() -> CardDefinition {
    let copy = Effect::CopySpellMayChooseTargets { what: Selector::TriggerSource, count: n(1) };
    ongoing(
        "Reality Is Mine to Control",
        vec![],
        vec![you_cast(R::Any, may("Abandon Reality Is Mine to Control to copy that spell?", seq(vec![abandon(), copy])))],
    )
}

/// Rotted Ones, Lay Siege — a 2/2 Zombie after each opponent.
pub fn rotted_ones_lay_siege() -> CardDefinition {
    scheme("Rotted Ones, Lay Siege", one_after_each(token("Zombie", 2, 2, vec![Color::Black], vec![C::Zombie])))
}

/// Running Is Useless — any creatures of different mana values, destroyed.
pub fn running_is_useless() -> CardDefinition {
    scheme(
        "Running Is Useless",
        Effect::ChoosePerManaValue {
            what: each(R::Creature),
            values: (0..=20).collect(),
            up_to: true,
            chosen: Box::new(destroy(chosen_one())),
            other: Box::new(Effect::Noop),
        },
    )
}

/// Surrender Your Thoughts — four cards from one, or two from each of the others.
pub fn surrender_your_thoughts() -> CardDefinition {
    scheme(
        "Surrender Your Thoughts",
        self_or_others(discards(Selector::You, 4, false), discards(player(PlayerRef::Triggerer), 2, false)),
    )
}

/// The Dead Shall Serve — a creature out of each opponent's graveyard, to go after its owner.
pub fn the_dead_shall_serve() -> CardDefinition {
    let raise = seq(vec![
        Effect::Move { what: Selector::Target(0), to: onto_yours() },
        hunts(Selector::Target(0), player(PlayerRef::OwnerOf(arc(Selector::Target(0))))),
    ]);
    scheme(
        "The Dead Shall Serve",
        Effect::ForEachOpponentTarget { body: Box::new(up_to(8, R::Creature.and(R::InOpponentGraveyard), raise)) },
    )
}

/// The Fate of the Flammable — 6 damage to one, or 3 to each of the others.
pub fn the_fate_of_the_flammable() -> CardDefinition {
    let six = Effect::AsPlayer { who: me(), body: Box::new(dmg(player(PlayerRef::Target(0)), n(6))) };
    scheme("The Fate of the Flammable", self_or_others(six, dmg(player(PlayerRef::Triggerer), n(3))))
}

/// The Pieces Are Coming Together — two cards, and artifacts for {2} less this turn.
pub fn the_pieces_are_coming_together() -> CardDefinition {
    scheme(
        "The Pieces Are Coming Together",
        seq(vec![draw(2), Effect::SpellsCostLessThisTurn { filter: R::HasCardType(CardType::Artifact), amount: 2 }]),
    )
}

/// The Very Soil Shall Shake — +2/+2 and trample for all of yours, until one dies.
pub fn the_very_soil_shall_shake() -> CardDefinition {
    let anthem = StaticEffect::AnthemForFilter {
        filter: yours(R::Creature),
        power: 2,
        toughness: 2,
        keywords: vec![Keyword::Trample],
        opponents: false,
        all_players: false,
        only_your_turn: false,
        scale_by_counters_on_self: None,
    };
    ongoing(
        "The Very Soil Shall Shake",
        vec![stat("Creatures you control get +2/+2 and have trample.", anthem)],
        vec![on(EventKind::CreatureDied, EventScope::YourControl, abandon())],
    )
}

/// Time Bends to My Will — an extra turn without its untap step.
pub fn time_bends_to_my_will() -> CardDefinition {
    scheme(
        "Time Bends to My Will",
        seq(vec![
            Effect::TakeExtraTurn { who: PlayerRef::You, count: n(1) },
            Effect::SkipPlayerUntapStep { player: PlayerRef::You },
        ]),
    )
}

/// When Will You Learn? — the top card of each opponent's library, yours to cast.
pub fn when_will_you_learn() -> CardDefinition {
    scheme(
        "When Will You Learn?",
        seq(vec![
            for_each_opponent(Effect::Exile { what: Selector::TopOfLibrary { who: PlayerRef::Triggerer, count: n(1) } }),
            Effect::CastAnyOrderWithoutPaying {
                what: Selector::ExiledThisResolution { filter: R::Nonland },
                source_zone: crate::card::Zone::Exile,
                filter: None,
                cap: None,
                total_mana_value: None,
                exile_after: false,
            },
        ]),
    )
}

/// Which of You Burns Brightest? — pay {X}: that much to an opponent, or their planeswalker, and all their creatures.
pub fn which_of_you_burns_brightest() -> CardDefinition {
    let theirs = Selector::ControlledBy { who: PlayerRef::ControllerOf(arc(Selector::Target(0))), filter: R::Creature };
    let burn = dmg(both(tgt(R::OpponentPlayer.or(R::Planeswalker)), theirs), Value::XFromCost);
    scheme(
        "Which of You Burns Brightest?",
        Effect::MayPayX { description: "Pay {X} to deal X damage?".into(), body: Box::new(burn) },
    )
}

/// You Cannot Hide from Me — a creature that can't be blocked each combat, while an opponent has half their life.
pub fn you_cannot_hide_from_me() -> CardDefinition {
    let it = || Selector::Target(0);
    let stalk = seq(vec![pump(it(), 2, 2), grant_eot(it(), Keyword::Vigilance), grant_eot(it(), Keyword::Unblockable)]);
    let twice = Value::Times(arc(Value::LifeOf(PlayerRef::ActivePlayer)), arc(n(2)));
    ongoing(
        "You Cannot Hide from Me",
        vec![],
        vec![
            on(EventKind::StepBegins(TurnStep::BeginCombat), EventScope::YourControl, up_to(1, R::Creature, stalk)),
            filtered(opponents_end_step(abandon()), not(Predicate::ValueAtLeast(twice, Value::StartingLifeTotal))),
        ],
    )
}

/// You Exist Only to Amuse — three Devils, or a turn of 1/1s for your opponents; both off six lands.
pub fn you_exist_only_to_amuse() -> CardDefinition {
    let theirs = || each(R::Creature.and(R::ControlledByOpponent));
    let shrink = || {
        seq(vec![
            Effect::LoseAllAbilities { what: theirs(), duration: Duration::UntilNextTurn },
            Effect::SetBasePT { what: theirs(), power: n(1), toughness: n(1), duration: Duration::UntilNextTurn },
        ])
    };
    let devils = || mint(n(3), devil());
    scheme(
        "You Exist Only to Amuse",
        Effect::If {
            cond: six_lands(),
            then: Box::new(seq(vec![devils(), shrink()])),
            else_: Box::new(Effect::ChooseMode(vec![devils(), shrink()])),
        },
    )
}

/// You Live Only Because I Will It — life totals dealt out again.
pub fn you_live_only_because_i_will_it() -> CardDefinition {
    scheme("You Live Only Because I Will It", may("Redistribute life totals?", Effect::RedistributeLifeTotals))
}

/// You Will Know True Suffering — your commander's mana value to each lesser creature of theirs.
pub fn you_will_know_true_suffering() -> CardDefinition {
    let lesser = each(R::Creature.and(R::ControlledByOpponent).and(R::IsCommander.negate()));
    scheme("You Will Know True Suffering", dmg(lesser, Value::GreatestCommanderManaValue(PlayerRef::You)))
}

/// Your Fate Is Thrice Sealed — three cards: lands onto the battlefield, the rest to hand.
pub fn your_fate_is_thrice_sealed() -> CardDefinition {
    let top = |filter: R| Selector::MatchingAmong { inner: arc(chosen_one()), filter };
    let sorted = seq(vec![
        Effect::Move { what: top(R::Land), to: onto_yours() },
        Effect::Move { what: top(R::Nonland), to: ZoneDest::Hand(PlayerRef::You) },
    ]);
    scheme(
        "Your Fate Is Thrice Sealed",
        Effect::ChooseSomeAmong {
            what: Selector::TopOfLibrary { who: PlayerRef::You, count: n(3) },
            chooser: PlayerRef::You,
            count: n(3),
            up_to: false,
            chosen: Box::new(sorted),
            other: Box::new(Effect::Noop),
        },
    )
}

/// Your Inescapable Doom — a doom counter a turn, and that much damage to the healthiest opponent.
pub fn your_inescapable_doom() -> CardDefinition {
    let doom = CounterType::Doom;
    ongoing(
        "Your Inescapable Doom",
        vec![],
        vec![end_step(seq(vec![
            put(Selector::This, doom, 1),
            Effect::ChooseOpponentWithMostLifeThen {
                then: Box::new(dmg(player(PlayerRef::ChosenPlayerOfSource), counters_on(Selector::This, doom))),
            },
        ]))],
    )
}

/// Your Mistake Is My Triumph — three cards milled by everyone, and one permanent of them for you.
pub fn your_mistake_is_my_triumph() -> CardDefinition {
    let milled = Selector::MatchingAmong { inner: arc(Selector::LastMoved), filter: R::PermanentCard };
    scheme(
        "Your Mistake Is My Triumph",
        seq(vec![
            Effect::Mill { who: player(PlayerRef::EachPlayer), amount: n(3) },
            choose_one_then(milled, PlayerRef::You, Effect::Move { what: chosen_one(), to: onto_yours() }),
        ]),
    )
}

/// Your Nightmares Are Delicious — opponents down to five cards, and three for you if that took little.
pub fn your_nightmares_are_delicious() -> CardDefinition {
    let over = Value::Diff(arc(Value::HandSizeOf(PlayerRef::Triggerer)), arc(n(5)));
    scheme(
        "Your Nightmares Are Delicious",
        seq(vec![
            for_each_opponent(when(
                Predicate::ValueAtLeast(Value::HandSizeOf(PlayerRef::Triggerer), n(6)),
                Effect::Discard { who: player(PlayerRef::Triggerer), amount: over, random: false },
            )),
            when(not(Predicate::ValueAtLeast(Value::CardsDiscardedThisEffect, n(3))), draw(3)),
        ]),
    )
}

/// Your Own Face Mocks You — copies of up to two of their creatures, Scarecrows for the rest.
pub fn your_own_face_mocks_you() -> CardDefinition {
    let made = Value::CountOf(arc(Selector::LastCreatedTokens));
    let short = Value::Diff(arc(n(2)), arc(made));
    scheme(
        "Your Own Face Mocks You",
        seq(vec![
            up_to(2, R::Creature.and(R::ControlledByOpponent), token_copy_of(PlayerRef::You, n(1), Selector::Target(0))),
            mint(short, scarecrow()),
        ]),
    )
}

/// Your Plans Mean Nothing — hands thrown away; an opponent draws one less, you draw seven.
pub fn your_plans_mean_nothing() -> CardDefinition {
    let had_one = Predicate::ValueAtLeast(Value::HandSizeOf(PlayerRef::You), n(1));
    let mine = when(
        had_one,
        seq(vec![Effect::Discard { who: Selector::You, amount: Value::HandSizeOf(PlayerRef::You), random: false }, draw(7)]),
    );
    let each_one = Effect::If {
        cond: Predicate::EntityMatches { what: Selector::Target(0), filter: R::OpponentPlayer },
        then: Box::new(Effect::DiscardHandDrawThatManyLess { who: player(PlayerRef::Target(0)), less: 1 }),
        else_: Box::new(mine),
    };
    scheme("Your Plans Mean Nothing", up_to(8, R::Player, each_one))
}

/// Your Puny Minds Cannot Fathom — four cards, and any hand size.
pub fn your_puny_minds_cannot_fathom() -> CardDefinition {
    scheme("Your Puny Minds Cannot Fathom", seq(vec![draw(4), Effect::NoMaxHandSizeUntilNextTurn { who: Selector::You }]))
}

/// Your Will Is Not Your Own — a creature of theirs for the turn, and stronger.
pub fn your_will_is_not_your_own() -> CardDefinition {
    let it = || Selector::Target(0);
    scheme(
        "Your Will Is Not Your Own",
        seq(vec![
            Effect::GainControl { what: tgt(R::Creature.and(R::ControlledByOpponent)), to: None, duration: Duration::EndOfTurn },
            untap(it()),
            pump(it(), 3, 3),
            grant_eot(it(), Keyword::Trample),
            grant_eot(it(), Keyword::Haste),
        ]),
    )
}

/// Every scheme here, for a table's scheme deck beside `sets::arc::schemes`.
pub fn more_schemes() -> Vec<CardDefinition> {
    vec![
        a_display_of_my_dark_power(),
        a_premonition_of_your_demise(),
        a_reckoning_approaches(),
        all_shall_smolder_in_my_wake(),
        approach_my_molten_realm(),
        because_i_have_willed_it(),
        behold_my_grandeur(),
        bow_to_my_command(),
        chaos_is_my_plaything(),
        choose_your_champion(),
        dance_pathetic_marionette(),
        dark_wings_bring_your_downfall(),
        every_dream_a_nightmare(),
        every_last_vestige_shall_rot(),
        feed_the_machine(),
        for_each_of_you_a_gift(),
        i_am_duskmourn(),
        i_am_never_alone(),
        i_am_untouchable(),
        i_call_for_slaughter(),
        i_call_on_the_ancient_magics(),
        i_know_all_i_see_all(),
        i_will_savor_your_agony(),
        ignite_the_cloneforge(),
        imprison_this_insolent_wretch(),
        into_the_earthen_maw(),
        know_evil(),
        may_civilization_collapse(),
        mine_is_the_only_truth(),
        mortal_flesh_is_weak(),
        my_champion_stands_supreme(),
        my_crushing_masterstroke(),
        my_followers_ascend(),
        my_forces_are_innumerable(),
        my_laughter_echoes(),
        my_tendrils_run_deep(),
        my_undead_horde_awakens(),
        my_will_is_irresistible(),
        my_wings_enfold_all(),
        my_wish_is_your_command(),
        nature_demands_an_offering(),
        nature_shields_its_own(),
        no_secret_is_hidden_from_me(),
        nothing_can_stop_me_now(),
        only_blood_ends_your_nightmares(),
        only_i_know_what_awaits(),
        perhaps_youve_met_my_cohort(),
        plots_that_span_centuries(),
        power_without_equal(),
        reality_is_mine_to_control(),
        rotted_ones_lay_siege(),
        running_is_useless(),
        surrender_your_thoughts(),
        the_dead_shall_serve(),
        the_fate_of_the_flammable(),
        the_pieces_are_coming_together(),
        the_very_soil_shall_shake(),
        time_bends_to_my_will(),
        when_will_you_learn(),
        which_of_you_burns_brightest(),
        you_cannot_hide_from_me(),
        you_exist_only_to_amuse(),
        you_live_only_because_i_will_it(),
        you_will_know_true_suffering(),
        your_fate_is_thrice_sealed(),
        your_inescapable_doom(),
        your_mistake_is_my_triumph(),
        your_nightmares_are_delicious(),
        your_own_face_mocks_you(),
        your_plans_mean_nothing(),
        your_puny_minds_cannot_fathom(),
        your_will_is_not_your_own(),
    ]
}
