//! The printed text of cards whose duel definition is frozen.
//!
//! The duel pools (`cube`, `sos`, the `fixed` decks) are what the nets were
//! trained on, so a wrong card there keeps its text until a retrain. A
//! Commander game plays none of those pools: `GameState::seat_commanders`
//! passes a seat's deck through [`commander_text`]. ⚠ Only for frozen cards
//! (`every_commander_text_corrects_a_frozen_card`); any other card is fixed where it is
//! defined. At the retrain each row moves there and leaves this table.

use super::cmdr_kit::{arc, dmg, each, etb_if, kind, tgt, yours};
use crate::card::{
    AdditionalCastCost, CardDefinition, CardType, CounterType, CreatureType, DynamicPt, EquipBonus, EventKind, EventScope, EventSpec, ExileReturnZone, Keyword,
    LandType, SelectionRequirement as R, StaticAbility, StaticEffect, TriggeredAbility, Zone,
};
use crate::effect::shortcut::{both, cascade, choose_one_then, chosen_one, on_attack, target_any, tribute, tribute_as_it_enters, your_choice_of};
use crate::effect::{
    CounteredSpellZone, Duration, Effect, ExtraManaKind, LookPick, ManaPayload, PlayerRef, Predicate, Selector, Value, ZoneDest,
};
use crate::game::types::TurnStep;
use crate::mana::{Color, SpendRestriction, cost, generic, r, u};

type Fix = fn(&mut CardDefinition);

/// `d` with its printed text, if its shared definition is a frozen wrong one.
pub fn commander_text(d: &CardDefinition) -> Option<CardDefinition> {
    let fix = commander_text_rows().iter().find(|(name, _)| *name == d.name)?.1;
    let mut d = d.clone();
    fix(&mut d);
    Some(d)
}

fn to_play() -> ZoneDest {
    ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false }
}

/// The printed counter where the duel definition puts a charge counter.
fn not_charge(d: &mut CardDefinition, kind: CounterType) {
    if let Some(printed) = crabomination_base::textrewrite::rename_counter(d, CounterType::Charge, kind) {
        *d = printed;
    }
}

/// "You don't control" where the duel definition says an opponent does: a teammate's is no more yours.
fn not_yours(d: &mut CardDefinition) {
    if let Some(printed) = crabomination_base::textrewrite::opponents_as_not_yours(d) {
        *d = printed;
    }
}

fn one_damage(to: Selector) -> Effect {
    dmg(to, Value::ONE)
}

/// "Exile it at the beginning of the next end step" lets go of one that died first (CR 400.7).
fn if_still_there() -> Effect {
    Effect::Exile {
        what: Selector::MatchingAmong { inner: arc(Selector::Target(0)), filter: R::OnBattlefield },
    }
}

/// Affinity for artifacts counts the ones *you* control (CR 702.41a).
fn own_affinity(d: &mut CardDefinition) {
    d.affinity_filter = d.affinity_filter.take().map(|f| f.and(R::ControlledByYou));
}

/// "You may search your library …": it can be declined, and one who can't search doesn't shuffle.
fn may_search(d: &mut CardDefinition) {
    fn ease(e: &mut Effect) {
        match e {
            Effect::Search { .. } | Effect::SearchUpToN { .. } | Effect::SearchAnyNumber { .. } => {
                *e = crate::effect::shortcut::may_search(std::mem::take(e));
            }
            Effect::OneSearch { may, .. } => *may = true,
            Effect::Seq(steps) => steps.iter_mut().for_each(ease),
            _ => {}
        }
    }
    ease(&mut d.effect);
    d.triggered_abilities.iter_mut().for_each(|t| ease(&mut t.effect));
    d.activated_abilities.iter_mut().for_each(|a| ease(&mut a.effect));
}

fn no_artifact_abilities(d: &mut CardDefinition) {
    d.static_abilities[0].effect = StaticEffect::ArtifactActivatedAbilitiesLockedInclMana;
}

/// "Look at the top N. You *may* …"
fn may_look(d: &mut CardDefinition) {
    fn ease(e: &mut Effect) {
        match e {
            Effect::LookPickToHand(pick) => pick.optional = true,
            Effect::Seq(steps) => steps.iter_mut().for_each(ease),
            _ => {}
        }
    }
    ease(&mut d.effect);
    d.triggered_abilities.iter_mut().for_each(|t| ease(&mut t.effect));
}

/// The targeted player exiles a card from their hand, their pick, linked to the source.
fn exiles_a_card_with_this(filter: R) -> Effect {
    Effect::AsPlayer {
        who: PlayerRef::Target(0),
        body: Box::new(Effect::ExileChosenFromHand {
            from: Selector::You,
            count: Value::ONE,
            filter,
            link_to_source: true,
            face_down: false,
        }),
    }
}

/// "You *may* choose a card from it."
fn may_pick(e: &mut Effect) {
    let pick = std::mem::replace(e, Effect::Noop);
    *e = Effect::MayPickFromHand { body: Box::new(pick) };
}

/// "Any number of targets": as many as every other such card takes.
fn any_number(e: &mut Effect) {
    match e {
        Effect::DealDamageDivided { max_targets, .. } | Effect::DealDamageDividedEvenly { max_targets, .. } => *max_targets = 20,
        other => unreachable!("not divided damage: {other:?}"),
    }
}

/// "Whenever you draw your second card each turn": that card's own event, not the count once a draw of several is over.
fn on_second_draw(d: &mut CardDefinition) {
    d.triggered_abilities[0].event = EventSpec::new(EventKind::NthCardDrawnThisTurn(2), EventScope::YourControl);
}

fn grant(d: &mut CardDefinition, i: usize, to: Selector) {
    match &mut d.static_abilities[i].effect {
        StaticEffect::GrantKeyword { applies_to, .. }
        | StaticEffect::PumpPT { applies_to, .. }
        | StaticEffect::GrantAllColors { applies_to, .. } => *applies_to = to,
        other => unreachable!("not an anthem: {other:?}"),
    }
}

/// "Destroy target creature. Its controller …": the target is gone by the time its controller is paid.
fn removal_first(d: &mut CardDefinition) {
    let Effect::Seq(v) = &mut d.effect else { unreachable!("{}: one effect", d.name) };
    v.swap(0, 1);
}

/// "Destroy X and Y": two steps under one verb are one (CR 608.2c).
fn one_verb(e: &mut Effect) {
    match e {
        Effect::OptionalTargets { body, .. } => one_verb(body),
        Effect::ChooseMode(modes) => modes.iter_mut().for_each(one_verb),
        Effect::Seq(steps) if steps.len() > 1 => {
            let one = match (&steps[0], &steps[1]) {
                (Effect::Destroy { what: a }, Effect::Destroy { what: b }) => Effect::Destroy { what: both(a.clone(), b.clone()) },
                (Effect::Move { what: a, to: ZoneDest::Hand(_) }, Effect::Move { what: b, to: ZoneDest::Hand(_) }) => {
                    Effect::Move { what: both(a.clone(), b.clone()), to: ZoneDest::Hand(PlayerRef::OwnerOfMoved) }
                }
                _ => return,
            };
            steps.splice(..2, [one]);
        }
        _ => {}
    }
}

/// "Search for up to two …" is one search (CR 701.19): one ask of each watcher, one shuffle.
fn one_search(e: &mut Effect) {
    let searches = std::mem::replace(e, Effect::Noop);
    *e = Effect::OneSearch { body: Box::new(searches), may: false };
}

/// "[Verb] target spell / permanent if it's [color]": anything is a legal target, the color asked on resolution.
fn if_it_is(d: &mut CardDefinition, c: Color) {
    let gated = |then: Effect| Effect::If {
        cond: Predicate::EntityMatches { what: Selector::Target(0), filter: R::HasColor(c) },
        then: Box::new(then),
        else_: Box::new(Effect::Noop),
    };
    d.effect = Effect::ChooseMode(vec![
        gated(Effect::CounterSpell { what: tgt(R::IsSpellOnStack) }),
        gated(Effect::Destroy { what: tgt(R::Permanent) }),
    ]);
}

/// Hideaway lands print their condition in the effect: always activated, asked as it resolves.
fn asked_on_resolution(d: &mut CardDefinition) {
    let play = &mut d.activated_abilities[1];
    let cond = play.condition.take().unwrap_or(Predicate::True);
    let then = Box::new(std::mem::replace(&mut play.effect, Effect::Noop));
    play.effect = Effect::If { cond, then, else_: Box::new(Effect::Noop) };
}

/// "When you do, …": a trigger of its own, its target chosen then.
fn reflexively(e: &mut Effect) {
    let body = Box::new(std::mem::replace(e, Effect::Noop));
    *e = Effect::ReflexiveTrigger { body };
}

/// "Untap up to N lands", whoever's.
fn anyones_lands(e: &mut Effect) {
    match e {
        Effect::Untap { what: Selector::EachPermanent(filter), .. } => *filter = R::Land.and(R::Tapped),
        Effect::Seq(steps) => steps.iter_mut().for_each(anyones_lands),
        Effect::AtNextEndStep { body } => anyones_lands(body),
        _ => {}
    }
}

/// "Whenever equipped creature …" is the Equipment's own: its controller's (CR 603.3a).
fn equipment_trigger(d: &mut CardDefinition) {
    d.equipped_bonus.as_mut().expect("an Equipment").triggers_on_equipment = true;
}

/// CR 204.2 — a back face has no mana cost; its indicator is its colour.
fn back_is(d: &mut CardDefinition, color: Color) {
    d.back_face.as_mut().expect("two faces").color_indicator = vec![color];
}

/// Every corrected card. Sorted by name.
pub fn commander_text_rows() -> &'static [(&'static str, Fix)] {
    &[
        // "… attacking that player or a planeswalker they control": your pick.
        ("Adeline, Resplendent Cathar", |d| {
            let Effect::ForEachOpponent { body } = &mut d.triggered_abilities[0].effect else { return };
            let Effect::CreateTokenAttacking { definition, .. } = &**body else { return };
            let make = Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: definition.clone() };
            let join = Effect::JoinCombatAttackingPlayer {
                what: Selector::LastCreatedTokens,
                defender: PlayerRef::Triggerer,
                or_walker: true,
            };
            **body = Effect::Seq(vec![make, join]);
        }),
        ("Aether Figment", |d| {
            let etb = d.triggered_abilities.remove(0);
            d.as_enters_effect = Some(etb.effect);
        }),
        ("Animate Dead", |d| d.effect = crate::effect::shortcut::enchant_buried_creature(false)),
        ("Antiquities on the Loose", |d| {
            // A copy wasn't cast from anywhere (CR 707.10).
            if let Effect::Seq(steps) = &mut d.effect
                && let Some(Effect::If { cond, .. }) = steps.last_mut()
            {
                *cond = Predicate::CastFromOutsideHand;
            }
        }),
        ("Ardent Plea", |d| d.triggered_abilities[1] = cascade(3)),
        ("Artistic Process", not_yours),
        ("Assassin's Trophy", may_search),
        ("Atzocan Archer", |d| {
            if let Effect::MayDo { description, body } = &mut d.triggered_abilities[0].effect
                && let Effect::Fight { defender, .. } = body.as_mut()
            {
                *description = "have it fight another target creature".into();
                *defender = tgt(R::Creature.and(R::OtherThanSource));
            }
        }),
        ("Awaken the Honored Dead", |d| {
            if let Effect::MayDiscard { then, .. } = &mut d.saga_chapters[2].1 {
                reflexively(then);
            }
        }),
        ("Baithook Angler", |d| back_is(d, Color::Blue)),
        ("Balefire Dragon", |d| {
            // "That much damage", not its power.
            if let Effect::ForEach { body, .. } = &mut d.triggered_abilities[0].effect
                && let Effect::DealDamage { amount, .. } = &mut **body
            {
                *amount = Value::TriggerEventAmount;
            }
        }),
        ("Baloth Prime", |d| {
            d.triggered_abilities.remove(0);
            d.enters_with_counters = Some((CounterType::Stun, Value::Const(6)));
            d.static_abilities.push(StaticAbility {
                description: "This creature enters tapped with six stun counters on it.",
                effect: StaticEffect::EntersTapped { applies_to: Selector::This },
            });
        }),
        ("Banefire", |d| {
            let burn = std::mem::replace(&mut d.effect, Effect::Noop);
            d.effect = Effect::If {
                cond: Predicate::ValueAtLeast(Value::XFromCost, Value::Const(5)),
                then: Box::new(Effect::DamageCantBePrevented { body: Box::new(burn.clone()) }),
                else_: Box::new(burn),
            };
        }),
        ("Beast Within", removal_first),
        ("Beloved Beggar", |d| back_is(d, Color::White)),
        ("Blood Seeker", |d| {
            let t = &mut d.triggered_abilities[0];
            let drain = std::mem::replace(&mut t.effect, Effect::Noop);
            t.effect = Effect::MayDo { description: "Have that player lose 1 life?".into(), body: Box::new(drain) };
        }),
        ("Blustersquall", not_yours),
        ("Bone Shredder", |d| {
            d.triggered_abilities[0].effect = Effect::Destroy {
                what: tgt(R::Creature.and(R::Artifact.negate()).and(R::HasColor(Color::Black).negate())),
            }
        }),
        ("Boom // Bust", |d| one_verb(&mut d.effect)),
        ("Borderland Marauder", |d| {
            d.static_abilities.clear();
            d.triggered_abilities.push(on_attack(Effect::PumpPT {
                what: Selector::This,
                power: Value::Const(2),
                toughness: Value::ZERO,
                duration: Duration::EndOfTurn,
            }));
        }),
        ("Borderland Ranger", may_search),
        ("Boseiju, Who Endures", may_search),
        ("Bottomless Pool // Locker Room", |d| {
            // "Whenever one or more creatures … deal combat damage": each combat, not once a turn.
            if let Some(room) = &mut d.room {
                let hit = &mut room.right.triggered_abilities[0].event;
                (hit.once_per_turn, hit.once_per_batch) = (false, true);
            }
        }),
        ("Brightglass Gearhulk", |d| {
            let small = R::ManaValueAtMost(1).and(R::Artifact.or(R::Creature).or(R::Enchantment));
            d.triggered_abilities[0].effect = Effect::SearchUpToN {
                who: PlayerRef::You,
                filter: small,
                to: ZoneDest::Hand(PlayerRef::You),
                count: Value::Const(2),
            };
            may_search(d);
        }),
        ("Brimaz, King of Oreskos", |d| {
            // The attacking token isn't tapped.
            let Effect::CreateTokenAttacking { definition, .. } = &d.triggered_abilities[0].effect else { unreachable!() };
            d.triggered_abilities[0].effect = Effect::Seq(vec![
                Effect::CreateToken { who: PlayerRef::You, count: Value::ONE, definition: definition.clone() },
                Effect::JoinCombatAttackingUntapped { what: Selector::LastCreatedTokens, cleanup: Default::default() },
            ]);
        }),
        ("Broodstar", own_affinity),
        ("Bubble Smuggler", |d| {
            d.triggered_abilities.clear();
            d.turned_face_up_counters = Some((CounterType::PlusOnePlusOne, 4));
        }),
        ("Callous Sell-Sword", |d| {
            if let Some(a) = d.adventure.as_mut()
                && let Effect::Seq(steps) = &mut a.effect
                && let Effect::DealDamageEqualToPower { target: Selector::TargetFiltered { filter, .. }, .. } = &mut steps[0]
            {
                *filter = R::any_target().and(R::OtherThanTargetSlot(0));
            }
        }),
        ("Cautery Sliver", |d| {
            if let StaticEffect::GrantActivatedAbility { ability, .. } = &mut d.static_abilities[1].effect
                && let Effect::PreventNextDamage { target, .. } = &mut ability.effect
            {
                *target = tgt(R::Player.or(R::Planeswalker).or(R::Creature.and(kind(CreatureType::Sliver))));
            }
        }),
        ("Chandra, Torch of Defiance", |d| {
            // "If you don't", whatever the reason: an empty library, or a land.
            if let Effect::Seq(steps) = &mut d.loyalty_abilities[0].effect
                && let Effect::If { cond, .. } = &mut steps[2]
            {
                *cond = Predicate::Not(Box::new(Predicate::CastImmediatelyThisResolution));
            }
        }),
        ("Choreographed Sparks", |d| {
            // "… you control", both times.
            if let Effect::ChooseModesCast { modes, .. } = &mut d.effect {
                for mode in modes {
                    if let Effect::CopySpellMayChooseTargets { what: Selector::TargetFiltered { filter, .. }, .. }
                    | Effect::CopySpellWithRiders { what: Selector::TargetFiltered { filter, .. }, .. } = mode
                    {
                        *filter = filter.clone().and(R::ControlledByYou);
                    }
                }
            }
        }),
        ("Civic Wayfinder", may_search),
        ("Codie, Vociferous Codex", |d| {
            // It stays in exile, castable this turn; and it isn't discovering.
            if let Effect::Seq(steps) = &mut d.activated_abilities[0].effect
                && let Effect::OnYourNextSpellCastThisTurn { body } = &mut steps[1]
            {
                **body = Effect::ExileUntilLesserMayCastFree {
                    filter: R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)),
                    below: Value::ManaValueOf(arc(Selector::TriggerSource)),
                };
            }
        }),
        ("Collected Company", may_look),
        ("Collector Ouphe", no_artifact_abilities),
        ("Concealing Curtains", |d| {
            back_is(d, Color::Black);
            // "If you do, that player discards that card, then draws a card."
            if let Some(eye) = &mut d.back_face
                && let Effect::Seq(steps) = &mut eye.triggered_abilities[0].effect
                && let [discard, Effect::Draw { amount, .. }] = steps.as_mut_slice()
            {
                may_pick(discard);
                *amount = Value::CardsDiscardedThisEffect;
            }
        }),
        ("Conciliator's Duelist", |d| {
            // "Each player loses 1 life", at once.
            d.triggered_abilities[0].effect = Effect::Seq(vec![
                crate::effect::shortcut::draw(1),
                Effect::LoseLife { who: Selector::Player(PlayerRef::EachPlayer), amount: Value::ONE },
            ]);
        }),
        ("Conclave Sledge-Captain", |d| {
            let grown = d.triggered_abilities[3].clone();
            for t in &mut d.triggered_abilities[..3] {
                *t = crate::effect::shortcut::backup_with(1, vec![Keyword::Trample], vec![grown.clone()]);
            }
        }),
        ("Conflagrate", |d| any_number(&mut d.effect)),
        ("Consign // Oblivion", |d| {
            if let Some(split) = d.split.as_mut()
                && let Effect::Discard { who, .. } = &mut split.right.effect
            {
                *who = tgt(R::OpponentPlayer);
            }
        }),
        ("Consign to Memory", |d| {
            d.effect = Effect::ChooseMode(vec![
                Effect::CounterAbility { what: tgt(R::HasTriggeredAbilityOnStack) },
                Effect::CounterSpell { what: tgt(R::IsSpellOnStack.and(R::Colorless)) },
            ])
        }),
        ("Coral Barrier", |d| {
            if let Effect::CreateToken { definition, .. } = &mut d.triggered_abilities[0].effect {
                std::sync::Arc::make_mut(definition).keywords = vec![Keyword::Landwalk(LandType::Island)];
            }
        }),
        ("Corpse Dance", |d| {
            d.effect = Effect::Seq(vec![
                Effect::Move {
                    what: Selector::TakeLast {
                        inner: arc(Selector::CardsInZone {
                            who: PlayerRef::You,
                            zone: Zone::Graveyard,
                            filter: R::Creature,
                        }),
                        count: arc(Value::ONE),
                    },
                    to: to_play(),
                },
                Effect::GrantKeyword {
                    what: Selector::LastMoved,
                    keyword: Keyword::Haste,
                    duration: Duration::EndOfTurn,
                },
                Effect::DelayUntilWithCapture {
                    kind: crate::effect::DelayedTriggerKind::NextEndStep,
                    capture: Selector::LastMoved,
                    body: Box::new(if_still_there()),
                },
            ])
        }),
        ("Corrupt", |d| {
            let swamps = Value::CountOf(arc(each(yours(R::HasLandType(LandType::Swamp)))));
            d.effect = Effect::Seq(vec![
                Effect::DealDamage { to: target_any(), amount: swamps },
                Effect::GainLife { who: Selector::You, amount: Value::DamageDealtThisResolution },
            ])
        }),
        ("Crabomination", |d| {
            // "The top card of their library, a card at random from their graveyard, and a card at random
            // from their hand", then one spell among them, free.
            let them = || PlayerRef::Target(0);
            let exile = |what: Selector| Effect::Move { what, to: ZoneDest::ExileWithSourceStamp };
            let random = |zone: Zone| Selector::TakeRandom {
                inner: arc(Selector::CardsInZone { who: them(), zone, filter: R::Any }),
                count: arc(Value::ONE),
            };
            d.triggered_abilities[0].effect = Effect::TargetPlayerThen {
                filter: R::OpponentPlayer,
                then: Box::new(Effect::Seq(vec![
                    exile(Selector::TopOfLibrary { who: them(), count: Value::ONE }),
                    exile(random(Zone::Graveyard)),
                    exile(random(Zone::Hand)),
                    Effect::MayCastExiledWithSource { filter: R::Nonland },
                ])),
            };
        }),
        ("Creeping Chill", |d| {
            // "You may exile it. If you do, …"
            if let Effect::MayDo { body, .. } = &mut d.triggered_abilities[0].effect {
                **body = Effect::Seq(vec![
                    Effect::ClearLastMoved,
                    Effect::Move {
                        what: Selector::MatchingAmong { inner: arc(Selector::This), filter: R::InYourGraveyard },
                        to: ZoneDest::Exile,
                    },
                    Effect::If {
                        cond: Predicate::SelectorExists(Selector::LastMoved),
                        then: Box::new(d.effect.clone()),
                        else_: Box::new(Effect::Noop),
                    },
                ]);
            }
        }),
        ("Crowd-Control Warden", |d| {
            // CR 614.1e — "as … is turned face up" replaces; nothing to respond to.
            d.triggered_abilities.clear();
            d.as_turned_face_up = d.as_enters_effect.clone();
        }),
        ("Cursed Totem", |d| d.static_abilities[0].effect = StaticEffect::CreatureActivatedAbilitiesLockedInclMana),
        ("Cyclonic Rift", not_yours),
        ("Damping Sphere", |d| {
            d.static_abilities = vec![
                StaticAbility {
                    description: "If a land is tapped for two or more mana, it produces {C} instead of any other type and amount.",
                    effect: StaticEffect::LandsTappedForTwoOrMoreMakeOneColorless,
                },
                StaticAbility {
                    description: "Each spell a player casts costs {1} more to cast for each other spell that player has cast this turn.",
                    effect: StaticEffect::AdditionalCostPerEarlierSpell { amount: 1 },
                },
            ];
        }),
        ("Dauthi Voidwalker", |d| {
            // "Choose an exiled card": theirs to weigh, not the priciest.
            if let Effect::GrantMayPlay { what, .. } = &mut d.activated_abilities[0].effect
                && let Selector::TakeGreatestManaValue { inner, .. } = &*what
            {
                let among = (**inner).clone();
                *what = chosen_one();
                let play = d.activated_abilities[0].effect.clone();
                d.activated_abilities[0].effect = choose_one_then(among, PlayerRef::You, play);
            }
        }),
        ("Deep-Cavern Bat", |d| may_pick(&mut d.triggered_abilities[0].effect)),
        ("Dehydration", |d| d.triggered_abilities.clear()),
        ("Delver of Secrets", |d| back_is(d, Color::Blue)),
        ("Den of the Bugbear", |d| {
            // Two or more; and each activation gives the land its own trigger.
            d.static_abilities = vec![crate::sets::two_other_lands_enters_tapped()];
            let mut swarm = d.triggered_abilities.remove(0);
            swarm.event.filter = None;
            if let Effect::Seq(steps) = &mut d.activated_abilities[1].effect {
                steps.push(Effect::GrantTriggeredAbility {
                    what: Selector::This,
                    trigger: Box::new(swarm),
                    duration: Duration::EndOfTurn,
                });
            }
        }),
        ("Detective's Phoenix", |d| {
            // Bestow—{R}, Collect evidence 6, from the graveyard too.
            d.bestow = Some(cost(&[r()]));
            d.equipped_bonus =
                Some(EquipBonus { power: 2, toughness: 2, keywords: vec![Keyword::Flying, Keyword::Haste], ..Default::default() });
            d.static_abilities.push(StaticAbility {
                description: "Bestowing also collects evidence 6. You may cast this card from your graveyard using its bestow ability.",
                effect: StaticEffect::BestowAlsoCosts {
                    cost: AdditionalCastCost::CollectEvidence { amount: 6, optional: false },
                    from_graveyard: true,
                },
            });
        }),
        ("Dina's Guidance", |d| {
            // Where the card goes is chosen as it resolves.
            let find = |to| Effect::Search { who: PlayerRef::You, filter: R::Creature, to };
            d.effect = your_choice_of([("Hand", find(ZoneDest::Hand(PlayerRef::You))), ("Graveyard", find(ZoneDest::Graveyard))]);
        }),
        ("Disrupt Decorum", not_yours),
        ("Divergent Equation", |d| {
            // "Up to X target instant and/or sorcery cards from your graveyard."
            let card = R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery));
            d.effect = Effect::CapTargetsAt {
                amount: Value::XFromCost,
                body: Box::new(Effect::ApplyToTargets {
                    max_targets: 20,
                    min_targets: 0,
                    filter: card.from_your_graveyard(),
                    effect: Box::new(Effect::Move {
                        what: Selector::Target(0),
                        to: ZoneDest::Hand(PlayerRef::You),
                    }),
                }),
            };
        }),
        ("Doomsday Excruciator", |d| {
            let t = &mut d.triggered_abilities[0];
            let exile = std::mem::replace(&mut t.effect, Effect::Noop);
            t.effect = Effect::ExileFaceDown { body: Box::new(exile) };
        }),
        ("Eldrazi Confluence", |d| {
            if let Effect::ChooseModesCast { modes, .. } = &mut d.effect {
                modes[2] = Effect::Seq(vec![
                    Effect::Exile { what: tgt(R::Permanent.and(R::Nonland)) },
                    Effect::Move {
                        what: Selector::Target(0),
                        to: ZoneDest::Battlefield {
                            controller: PlayerRef::OwnerOf(arc(Selector::Target(0))),
                            tapped: true,
                        },
                    },
                ]);
            }
        }),
        ("Electrickery", not_yours),
        ("Elite Spellbinder", |d| may_pick(&mut d.triggered_abilities[0].effect)),
        ("Embrace the Paradox", |d| {
            if let Effect::Seq(steps) = &mut d.effect
                && let Some(Effect::MayDo { body, .. }) = steps.last_mut()
            {
                **body = choose_one_then(
                    Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Hand, filter: R::Land },
                    PlayerRef::You,
                    Effect::Move {
                        what: chosen_one(),
                        to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
                    },
                );
            }
        }),
        ("End of the Hunt", |d| {
            // The player is the target, and picks among ties.
            let kinds = R::Creature.or(R::Planeswalker);
            d.effect = Effect::TargetPlayerThen {
                filter: R::OpponentPlayer,
                then: Box::new(Effect::PlayerExilesPermanents {
                    who: PlayerRef::Target(0),
                    count: Value::ONE,
                    filter: kinds.clone().and(R::HasGreatestManaValueAmongControlled(arc(kinds))),
                }),
            };
        }),
        ("Endurance", |d| {
            // On the bottom in a random order, not shuffled in.
            if let Effect::OptionalTargets { body, .. } = &mut d.triggered_abilities[0].effect {
                **body = Effect::BottomInRandomOrder {
                    what: Selector::CardsInZone { who: PlayerRef::Target(0), zone: Zone::Graveyard, filter: R::Any },
                };
            }
        }),
        ("Enlisted Wurm", |d| d.triggered_abilities[0] = cascade(6)),
        ("Epic Confrontation", not_yours),
        ("Erode", may_search),
        ("Expressive Iteration", |d| {
            // Hand, then bottom, then exile: with two cards there is none to exile.
            if let Effect::Seq(steps) = &mut d.effect {
                let exile = steps.remove(2);
                steps[1] = Effect::If {
                    cond: Predicate::ValueAtLeast(Value::LibrarySizeOf(PlayerRef::You), Value::Const(2)),
                    then: Box::new(Effect::Seq(vec![steps[1].clone(), exile])),
                    else_: Box::new(Effect::Noop),
                };
            }
        }),
        ("Exquisite Firecraft", |d| d.keywords = vec![Keyword::CantBeCounteredWhileCastCondition]),
        ("Fading Hope", removal_first),
        ("Faerie Miscreant", |d| {
            // CR 603.4 — "if you control another", asked as it triggers and again as it resolves.
            let another = R::HasName(d.name.into()).and(R::ControlledByYou).and(R::OtherThanSource);
            d.triggered_abilities[0] = etb_if(
                Predicate::SelectorExists(each(another)),
                Effect::Draw { who: Selector::You, amount: Value::ONE },
            );
        }),
        ("Faerie Vandal", on_second_draw),
        ("Fanatic of Xenagos", tribute_as_it_enters),
        ("Farhaven Elf", may_search),
        ("Fireball", |d| any_number(&mut d.effect)),
        ("Force of Vigor", |d| one_verb(&mut d.effect)),
        ("Fork", |d| {
            let copy = std::mem::replace(&mut d.effect, Effect::Noop);
            d.effect = Effect::CopiesAreColor { color: Color::Red, body: Box::new(copy) };
        }),
        ("Fractal Tender", |d| {
            // "If *you* put a counter on this creature this turn."
            let yours = Predicate::EntityMatches { what: Selector::This, filter: R::YouPutCounterOnThisTurn };
            d.triggered_abilities[1].event.filter = Some(yours);
        }),
        ("Frilled Deathspitter", |d| {
            if let Effect::DealDamage { to, .. } = &mut d.triggered_abilities[0].effect {
                *to = tgt(R::OpponentPlayer.or(R::Planeswalker));
            }
        }),
        ("Frogmite", own_affinity),
        ("Fury", |d| any_number(&mut d.triggered_abilities[0].effect)),
        ("Gatekeeper of Malakir", |d| {
            let t = &mut d.triggered_abilities[0];
            if let Effect::If { cond, then, .. } = &t.effect {
                t.event.filter = Some(cond.clone());
                t.effect = (**then).clone();
            }
        }),
        ("Gatstaf Shepherd", |d| back_is(d, Color::Green)),
        ("Geier Reach Bandit", |d| back_is(d, Color::Red)),
        ("Gemstone Caverns", |d| {
            let exile = Effect::ExileChosenFromHand {
                from: Selector::You,
                count: Value::ONE,
                filter: R::Any,
                link_to_source: false,
                face_down: false,
            };
            let luck = Effect::AddCounter { what: Selector::This, kind: CounterType::Luck, amount: Value::ONE };
            d.opening_hand =
                Some(crate::effect::OpeningHandEffect::StartInPlayOnTheDraw { extra: Effect::Seq(vec![luck, exile]) });
            // One ability: any color instead, with the counter.
            let any = d.activated_abilities.remove(1);
            if let Effect::If { then, .. } = any.effect {
                let plain = std::mem::replace(&mut d.activated_abilities[0].effect, Effect::Noop);
                d.activated_abilities[0].effect = Effect::If {
                    cond: Predicate::SourceHasCountersAtLeast { counter: CounterType::Luck, n: 1 },
                    then,
                    else_: Box::new(plain),
                };
            }
        }),
        ("Gemstone Mine", |d| not_charge(d, CounterType::Mining)),
        ("Generous Gift", removal_first),
        ("Glint-Nest Crane", may_look),
        ("Goblin Chainwhirler", |d| {
            d.triggered_abilities[0].effect = Effect::Seq(vec![
                one_damage(each(R::Creature.or(R::Planeswalker).and(R::ControlledByOpponent))),
                one_damage(Selector::Player(PlayerRef::EachOpponent)),
            ])
        }),
        ("Goblin King", |d| {
            for i in 0..2 {
                grant(d, i, each(kind(CreatureType::Goblin).and(R::OtherThanSource)));
            }
        }),
        ("Goblin Lackey", |d| {
            if let Effect::PutFromHandOntoBattlefield { filter, .. } = &mut d.triggered_abilities[0].effect {
                *filter = kind(CreatureType::Goblin).and(R::PermanentCard);
            }
        }),
        ("Goblin Matron", may_search),
        ("Goryo's Vengeance", |d| {
            if let Effect::Seq(steps) = &mut d.effect
                && let Some(Effect::DelayUntil { body, .. }) = steps.last_mut()
            {
                **body = if_still_there();
            }
        }),
        ("Grave Pact", |d| {
            // "Each other player", a teammate too.
            if let Effect::Sacrifice { who, .. } = &mut d.triggered_abilities[0].effect {
                *who = Selector::Player(PlayerRef::EachOtherPlayer);
            }
        }),
        ("Grim Affliction", |d| {
            if let Effect::Seq(steps) = &mut d.effect {
                steps[1] = Effect::Proliferate;
            }
        }),
        ("Groundswell", |d| {
            // Landfall counts a land put there, too.
            if let Effect::If { cond, .. } = &mut d.effect {
                *cond = Predicate::ValueAtLeast(Value::LandsEnteredThisTurn(PlayerRef::You), Value::ONE);
            }
        }),
        ("Guide of Souls", |d| {
            if let Effect::MayDo { body, .. } = &mut d.triggered_abilities[1].effect
                && let Effect::PayEnergy { then, .. } = body.as_mut()
            {
                reflexively(then);
            }
        }),
        ("Heliod's Pilgrim", may_search),
        ("Hellrider", |d| d.triggered_abilities[0].effect = one_damage(Selector::AttackedByTriggerSource)),
        ("Hero of Oxid Ridge", |d| {
            d.triggered_abilities[0].effect =
                Effect::MatchingCantBlockThisTurn { filter: R::Creature.and(R::PowerAtMost(1)), live: true }
        }),
        ("Hidden Strings", |d| {
            // CR 608.2d — tap or untap is chosen as it resolves, not a mode of the cast.
            if let Effect::Seq(steps) = &mut d.effect {
                let another = R::Permanent.and(R::OtherThanTargetSlot(0));
                steps[0] = Effect::Seq(vec![
                    Effect::TapOrUntap { what: tgt(R::Permanent) },
                    Effect::TapOrUntap { what: Selector::TargetFiltered { slot: 1, filter: another } },
                ]);
            }
        }),
        ("Hinterland Hermit", |d| back_is(d, Color::Red)),
        ("Homesickness", |d| {
            if let Effect::OptionalTargets { body, .. } = &mut d.effect
                && let Effect::Seq(steps) = &mut **body
            {
                for step in steps {
                    if let Effect::Tap { what } | Effect::AddCounter { what, .. } = step
                        && let Selector::TargetFiltered { slot: 2, filter } = what
                    {
                        *filter = R::Creature.and(R::OtherThanTargetSlot(1));
                    }
                }
            }
        }),
        ("Hydroblast", |d| if_it_is(d, Color::Red)),
        ("Icatian Javelineers", |d| not_charge(d, CounterType::Javelin)),
        ("Ichorid", |d| {
            d.triggered_abilities.push(TriggeredAbility {
                event: EventSpec::new(EventKind::StepBegins(TurnStep::End), EventScope::AnyPlayer),
                effect: Effect::SacrificeSource,
            })
        }),
        ("Incinerate", |d| {
            // Only a creature the damage reached.
            if let Effect::Seq(steps) = &mut d.effect {
                steps.remove(0);
                steps.push(Effect::CantBeRegeneratedThisTurn { what: Selector::DamagedThisResolution { filter: R::Creature } });
            }
        }),
        ("Jadzi, Steward of Fate", |d| {
            // The counters go on each Fractal you control, the new ones among them.
            let Some(spell) = &mut d.prepare_spell else { return };
            let spell = std::sync::Arc::make_mut(spell);
            if let Effect::CreateToken { definition, .. } = &mut spell.effect {
                let mut bare = (**definition).clone();
                bare.enters_with_counters = Default::default();
                *definition = arc(bare);
                let mint = std::mem::take(&mut spell.effect);
                let grow = Effect::AddCounter {
                    what: each(yours(kind(CreatureType::Fractal))),
                    kind: CounterType::PlusOnePlusOne,
                    amount: Value::XFromCost,
                };
                spell.effect = Effect::Seq(vec![mint, grow]);
            }
        }),
        ("Kaldra Compleat", |d| {
            if let Some(t) = d.equipped_bonus.as_mut().and_then(|b| b.triggered_abilities.first_mut()) {
                t.effect = if_still_there();
            }
        }),
        ("Karn Liberated", |d| {
            // "Target player exiles a card from their hand": they pick, and it is exiled with Karn.
            d.loyalty_abilities[0].effect =
                Effect::TargetPlayerThen { filter: R::Player, then: Box::new(exiles_a_card_with_this(R::Any)) };
        }),
        ("Killian's Confidence", |d| {
            let event = d.triggered_abilities[0].event.clone();
            d.triggered_abilities[0].event = event.once_per_batch();
        }),
        ("Kinsbaile Cavalier", |d| grant(d, 0, each(yours(kind(CreatureType::Knight))))),
        ("Knight of the Reliquary", |d| {
            d.dynamic_pt = Some(DynamicPt::BasePlusLandsInControllerGraveyard { base_p: 2, base_t: 2 })
        }),
        ("Kruin Outlaw", |d| {
            back_is(d, Color::Red);
            if let Some(back) = d.back_face.as_mut() {
                let mut night = (**back).clone();
                grant(&mut night, 0, each(yours(kind(CreatureType::Werewolf))));
                *back = night.into();
            }
        }),
        ("Lambholt Elder", |d| back_is(d, Color::Green)),
        ("Lay Down Arms", removal_first),
        ("Lead the Stampede", |d| {
            d.effect = Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: Value::Const(5),
                pick_filter: Some(R::Creature),
                take: Some(Value::Const(5)),
                optional: true,
                ..Default::default()
            }));
        }),
        ("Legion Warboss", |d| {
            // "… and attacks this combat if able."
            if let Effect::Seq(steps) = &mut d.triggered_abilities[1].effect
                && let Effect::GrantKeyword { duration, .. } = &mut steps[2]
            {
                *duration = Duration::EndOfCombat;
            }
        }),
        ("Leyline of the Guildpact", |d| grant(d, 1, each(yours(R::Nonland)))),
        ("Liliana, the Last Hope", |d| {
            if let Effect::Seq(steps) = &mut d.loyalty_abilities[1].effect
                && let Effect::MayDo { body, .. } = &mut steps[1]
            {
                **body = choose_one_then(
                    Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: R::Creature },
                    PlayerRef::You,
                    Effect::Move { what: chosen_one(), to: ZoneDest::Hand(PlayerRef::You) },
                );
            }
        }),
        ("Loran of the Third Path", |d| {
            if let Effect::Seq(steps) = &mut d.activated_abilities[0].effect
                && let Effect::Draw { who, .. } = &mut steps[1]
            {
                *who = tgt(R::OpponentPlayer);
            }
        }),
        ("Lord of the Undead", |d| {
            if let Effect::Move { what, .. } = &mut d.activated_abilities[0].effect {
                *what = tgt(kind(CreatureType::Zombie).from_your_graveyard());
            }
        }),
        ("Lorehold, the Historian", |d| {
            d.triggered_abilities[0].event = EventSpec::new(EventKind::FirstCardDrawnThisTurn, EventScope::YourControl).with_filter(
                Predicate::EntityMatches {
                    what: Selector::TriggerSource,
                    filter: R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery)),
                },
            );
        }),
        ("Lumaret's Favor", |d| {
            // It triggers whatever happened, and asks as it resolves.
            let t = &mut d.triggered_abilities[0];
            let then = Box::new(std::mem::replace(&mut t.effect, Effect::Noop));
            t.effect = Effect::If {
                cond: t.event.filter.take().unwrap_or(Predicate::True),
                then,
                else_: Box::new(Effect::Noop),
            };
        }),
        ("Lunarch Veteran", |d| back_is(d, Color::White)),
        ("Mad Ratter", on_second_draw),
        ("Madcap Experiment", |d| {
            if let Effect::RevealUntilFind { life_per_revealed, .. } = &mut d.effect {
                *life_per_revealed = 0;
            }
            d.effect = Effect::Seq(vec![std::mem::take(&mut d.effect), dmg(Selector::You, Value::CardsRevealedThisEffect)]);
        }),
        ("Make Disappear", |d| {
            if let Effect::CounterUnlessPaid { mana_cost, .. } = &mut d.effect {
                *mana_cost = cost(&[generic(2)]);
            }
        }),
        ("Malevolent Rumble", may_look),
        ("Mask of Memory", equipment_trigger),
        ("Master of Cruelties", |d| {
            if let Effect::Seq(steps) = &mut d.triggered_abilities[0].effect
                && let Effect::GrantKeyword { duration, .. } = &mut steps[1]
            {
                *duration = Duration::EndOfCombat;
            }
        }),
        ("Mausoleum Turnkey", |d| {
            // "Of an opponent's choice".
            d.triggered_abilities[0].effect =
                Effect::ReturnFromGraveyardOpponentChooses { filter: R::Creature, chooser: None };
        }),
        ("Mayor of Avabruck", |d| back_is(d, Color::Green)),
        ("Merrow Reejerey", |d| d.triggered_abilities[0].effect = Effect::TapOrUntap { what: tgt(R::Permanent) }),
        ("Metamorphosis Fanatic", |d| {
            let effect = std::mem::replace(&mut d.triggered_abilities[0].effect, Effect::Noop);
            d.triggered_abilities[0].effect = Effect::OptionalTargets { min: 0, body: Box::new(effect) };
        }),
        ("Mind Bend", |d| d.effect = super::cmdr_kit::reword(R::Permanent, Duration::Permanent)),
        ("Mind Roots", |d| {
            // Which land is chosen, and none may be.
            if let Effect::Seq(steps) = &mut d.effect {
                steps[1] = Effect::MoveChosen {
                    from: Selector::DiscardedThisResolution { filter: R::Land },
                    filter: None,
                    count: Value::ONE,
                    up_to: true,
                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
                };
            }
        }),
        ("Mizzium Mortars", not_yours),
        ("Mondronen Shaman", |d| back_is(d, Color::Red)),
        ("Mourning Patrol", |d| back_is(d, Color::White)),
        ("Muldrotha, the Gravetide", |d| {
            // "You may play *a* land … from your graveyard" each turn, not every land drop.
            d.static_abilities[0].effect = StaticEffect::GraveyardPlayOncePerTurnWithRider {
                filter: R::Not(arc(R::Any)),
                rider: crate::effect::GraveyardPlayRider::None,
                land_filter: None,
            };
        }),
        ("Myr Battlesphere", |d| {
            // "Tap X untapped Myr": any number, not all of them.
            d.triggered_abilities[1].effect = Effect::TapAnyNumberThen {
                filter: R::HasCreatureType(CreatureType::Myr),
                body: Box::new(Effect::Seq(vec![
                    Effect::PumpPT {
                        what: Selector::This,
                        power: Value::XFromCost,
                        toughness: Value::ZERO,
                        duration: Duration::EndOfTurn,
                    },
                    dmg(Selector::AttackedBySource, Value::XFromCost),
                ])),
            };
        }),
        ("Myr Enforcer", own_affinity),
        ("Nature's Claim", removal_first),
        ("Nervous Gardener", |d| {
            if let Effect::Search { filter, .. } = &mut d.triggered_abilities[0].effect {
                *filter = [LandType::Plains, LandType::Island, LandType::Swamp, LandType::Mountain, LandType::Forest]
                    .into_iter()
                    .map(R::HasLandType)
                    .reduce(R::or)
                    .expect("five types");
            }
        }),
        ("Nessian Demolok", tribute_as_it_enters),
        ("Nessian Wilds Ravager", |d| {
            // Tribute 6 and a fight; the shared one has a monstrosity it never had.
            d.activated_abilities.clear();
            let fight = Effect::Fight { attacker: Selector::This, defender: tgt(R::Creature.and(R::OtherThanSource)) };
            let fight = Effect::MayDo { description: "Fight the target?".into(), body: Box::new(fight) };
            d.triggered_abilities = vec![tribute(6, fight)];
            tribute_as_it_enters(d);
        }),
        ("Nowhere to Run", |d| {
            // Hexproof alone, and "ward abilities of those creatures don't trigger".
            d.static_abilities[1] = StaticAbility {
                description: "Ward abilities of creatures your opponents control don't trigger.",
                effect: StaticEffect::OpponentsCreaturesWardDoesntTrigger,
            };
        }),
        ("Null Rod", no_artifact_abilities),
        ("Oblivion Stone", |d| {
            if let Effect::AddCounter { what, .. } = &mut d.activated_abilities[0].effect {
                *what = tgt(R::Permanent);
            }
        }),
        ("Ocelot Pride", |d| {
            // The Cat is a creature.
            if let Effect::Seq(steps) = &mut d.triggered_abilities[0].effect
                && let Effect::If { then, .. } = &mut steps[1]
                && let Effect::Seq(steps) = &mut **then
                && let Effect::CreateToken { definition, .. } = &mut steps[0]
            {
                std::sync::Arc::make_mut(definition).card_types = vec![CardType::Creature];
            }
        }),
        ("Omnath, Locus of Creation", not_yours),
        ("Oracle of Bones", tribute_as_it_enters),
        ("Oust", |d| {
            removal_first(d);
            if let Effect::Seq(steps) = &mut d.effect
                && let Effect::GainLife { who, .. } = &mut steps[1]
            {
                *who = Selector::Player(PlayerRef::ControllerOf(arc(Selector::Target(0))));
            }
        }),
        ("Outland Liberator", |d| back_is(d, Color::Green)),
        ("Overlord of the Balemurk", |d| {
            let back = R::Creature.and(kind(CreatureType::Avatar).negate()).or(R::Planeswalker);
            for t in &mut d.triggered_abilities {
                if let Effect::Seq(steps) = &mut t.effect
                    && let Some(Effect::MayDo { body, .. }) = steps.last_mut()
                {
                    **body = choose_one_then(
                        Selector::CardsInZone { who: PlayerRef::You, zone: Zone::Graveyard, filter: back.clone() },
                        PlayerRef::You,
                        Effect::Move { what: chosen_one(), to: ZoneDest::Hand(PlayerRef::You) },
                    );
                }
            }
        }),
        ("Paradoxical Outcome", |d| {
            // They all go, then a card for each.
            if let Effect::ApplyToTargets { effect, .. } = &mut d.effect
                && let Effect::Seq(steps) = &mut **effect
            {
                steps.swap(0, 1);
            }
        }),
        ("Parallax Nexus", |d| {
            let them = d.activated_abilities[0].effect.clone();
            debug_assert!(matches!(them, Effect::ExileFromHand { .. }));
            d.activated_abilities[0].effect = Effect::TargetPlayerThen {
                filter: R::OpponentPlayer,
                then: Box::new(exiles_a_card_with_this(R::Any)),
            };
            d.triggered_abilities.push(TriggeredAbility {
                event: EventSpec::new(EventKind::PermanentLeavesBattlefield, EventScope::SelfSource),
                effect: Effect::Move {
                    what: Selector::CardExiledWithSource,
                    to: ZoneDest::Hand(PlayerRef::OwnerOfMoved),
                },
            });
        }),
        ("Parallax Tide", |d| {
            if let Effect::ExileUntilSourceLeaves { return_to, .. } = &mut d.activated_abilities[0].effect {
                *return_to = ExileReturnZone::Battlefield;
            }
        }),
        ("Part the Waterveil", |d| {
            if let Some(awaken) = d.alternative_cost.as_mut() {
                awaken.mana_cost = cost(&[generic(6), u(), u(), u()]);
            }
        }),
        ("Path of Peace", removal_first),
        ("Path to Exile", may_search),
        ("Peer Through Depths", may_look),
        ("Pelt Collector", |d| {
            // CR 603.4 — "if that creature's power is greater" is asked again: two at once may be one counter.
            for t in &mut d.triggered_abilities {
                *t = crate::effect::shortcut::recheck_filter(t.clone());
            }
        }),
        ("Pharagax Giant", tribute_as_it_enters),
        ("Phelia, Exuberant Shepherd", |d| {
            let effect = std::mem::replace(&mut d.triggered_abilities[0].effect, Effect::Noop);
            d.triggered_abilities[0].effect = Effect::OptionalTargets { min: 0, body: Box::new(effect) };
        }),
        ("Pilgrim's Eye", may_search),
        ("Plague Wind", not_yours),
        ("Planar Engineering", |d| {
            // One search for four, shuffled once.
            let Effect::Seq(v) = &mut d.effect else { unreachable!() };
            v[1] = Effect::SearchUpToN {
                who: PlayerRef::You,
                filter: R::IsBasicLand,
                to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
                count: Value::Const(4),
            };
        }),
        ("Pongify", removal_first),
        ("Pounce", not_yours),
        ("Practiced Offense", |d| {
            // CR 608.2d — "your choice of" is made as it resolves.
            if let Effect::Seq(steps) = &mut d.effect {
                let grant = |keyword| Effect::GrantKeyword {
                    what: Selector::TargetFiltered { slot: 1, filter: R::Creature },
                    keyword,
                    duration: Duration::EndOfTurn,
                };
                steps[1] =
                    your_choice_of([("Double strike", grant(Keyword::DoubleStrike)), ("Lifelink", grant(Keyword::Lifelink))]);
            }
        }),
        ("Prey Upon", not_yours),
        ("Prized Amalgam", |d| {
            d.triggered_abilities[0].event =
                EventSpec::new(EventKind::EntersBattlefield, EventScope::FromYourGraveyardAnyPlayer).with_filter(
                    Predicate::EntityMatches {
                        what: Selector::TriggerSource,
                        filter: R::Creature.and(R::EnteredFromGraveyardThisTurn).and(R::OwnedByYou),
                    },
                )
        }),
        ("Promise of Power", |d| {
            if let Effect::ChooseMode(modes) = &mut d.effect
                && let Effect::Seq(steps) = &mut modes[1]
                && let Effect::CreateToken { definition, .. } = &mut steps[0]
            {
                let mut demon = (**definition).clone();
                demon.enters_with_counters = None;
                let hand = || Value::HandSizeOf(PlayerRef::You);
                demon.dynamic_pt = Some((hand(), hand()));
                *definition = arc(demon);
            }
        }),
        ("Pyroblast", |d| if_it_is(d, Color::Blue)),
        ("Qumulox", own_affinity),
        ("Rabid Bite", |d| {
            d.effect = Effect::DealDamageFrom {
                source: tgt(yours(R::Creature)),
                to: Selector::TargetFiltered { slot: 1, filter: R::Creature.and(R::ControlledByYou.negate()) },
                amount: Value::PowerOf(arc(Selector::Target(0))),
            }
        }),
        ("Ral Zarek, Guest Lecturer", |d| {
            // "Any number of target players each discard a card."
            d.loyalty_abilities[1].effect = Effect::ApplyToTargets {
                max_targets: 20,
                min_targets: 0,
                filter: R::Player,
                effect: Box::new(Effect::Discard { who: Selector::Target(0), amount: Value::ONE, random: false }),
            };
            // "Flip five coins. Target opponent skips …": the target is announced, not picked by the engine.
            d.loyalty_abilities[3].effect = Effect::TargetPlayerThen {
                filter: R::OpponentPlayer,
                then: Box::new(crate::effect::shortcut::uncalled(Effect::FlipCoin {
                    count: Value::Const(5),
                    on_heads: Box::new(Effect::SkipTurns { who: PlayerRef::Target(0), count: Value::ONE }),
                    on_tails: Box::new(Effect::Noop),
                })),
            };
        }),
        ("Ranger of Eos", |d| {
            one_search(&mut d.triggered_abilities[0].effect);
            may_search(d);
        }),
        ("Ranger-Captain of Eos", may_search),
        ("Ranging Raptors", may_search),
        ("Rapid Hybridization", removal_first),
        ("Read the Tides", |d| one_verb(&mut d.effect)),
        ("Reality Shift", removal_first),
        ("Reality Smasher", |d| {
            d.static_abilities.push(StaticAbility {
                description: "Only a spell sets it off.",
                effect: StaticEffect::WardHearsOnlySpells,
            });
        }),
        ("Reckless Spite", |d| {
            if let Effect::Seq(steps) = &mut d.effect
                && let Effect::Destroy { what: Selector::TargetFiltered { filter, .. } } = &mut steps[1]
            {
                *filter = filter.clone().and(R::OtherThanTargetSlot(0));
            }
            one_verb(&mut d.effect);
        }),
        ("Reckless Waif", |d| back_is(d, Color::Red)),
        ("Remand", |d| {
            d.effect = Effect::Seq(vec![
                Effect::CounterSpellToZone { what: tgt(R::IsSpellOnStack), zone: CounteredSpellZone::OwnerHand },
                Effect::Draw { who: Selector::You, amount: Value::ONE },
            ])
        }),
        ("Repeal", |d| {
            d.effect = Effect::Seq(vec![
                Effect::Move {
                    what: tgt(R::Permanent.and(R::Nonland).and(R::ManaValueExactlyXFromCost)),
                    to: ZoneDest::Hand(PlayerRef::OwnerOf(arc(Selector::Target(0)))),
                },
                Effect::Draw { who: Selector::You, amount: Value::ONE },
            ])
        }),
        ("Restless Cottage", |d| {
            if let Effect::Seq(steps) = &mut d.triggered_abilities[0].effect {
                steps[1] = Effect::OptionalTargets {
                    min: 0,
                    body: Box::new(Effect::Exile { what: tgt(R::InGraveyard) }),
                };
            }
        }),
        ("Restless Spire", |d| {
            // "During your turn, this creature has first strike."
            for a in &mut d.activated_abilities {
                if let Effect::BecomeCreature { keywords, .. } = &mut a.effect {
                    keywords.clear();
                    let strikes = Effect::If {
                        cond: Predicate::IsTurnOf(PlayerRef::You),
                        then: Box::new(Effect::GrantKeyword {
                            what: Selector::This,
                            keyword: Keyword::FirstStrike,
                            duration: Duration::EndOfTurn,
                        }),
                        else_: Box::new(Effect::Noop),
                    };
                    a.effect = Effect::Seq(vec![a.effect.clone(), strikes]);
                }
            }
        }),
        ("Robber of the Rich", |d| {
            let t = d.triggered_abilities.remove(0);
            d.triggered_abilities.insert(0, crate::effect::shortcut::intervening_if(t));
        }),
        ("Rogue's Gloves", equipment_trigger),
        ("Rootwater Hunter", |d| d.activated_abilities[0].effect = one_damage(target_any())),
        ("Sab-Sunen, Luxa Embodied", |d| {
            if let Effect::Seq(steps) = &mut d.triggered_abilities[0].effect
                && let Some(Effect::If { cond, .. }) = steps.last_mut()
            {
                *cond = Predicate::ValueIsOdd(Value::TotalCountersOn { what: arc(Selector::This) });
            }
        }),
        ("Saheeli Rai", |d| {
            d.loyalty_abilities[0].effect = Effect::Seq(vec![
                Effect::Scry { who: PlayerRef::You, amount: Value::ONE },
                one_damage(Selector::Player(PlayerRef::EachOpponent)),
            ])
        }),
        ("Savai Thundermane", |d| {
            if let Effect::MayPay { body, .. } = &mut d.triggered_abilities[0].effect {
                reflexively(body);
            }
        }),
        ("Scapeshift", |d| {
            // Every land goes, then one search.
            d.effect = Effect::Seq(vec![
                Effect::SacrificeAnyNumber { who: PlayerRef::You, filter: R::Land, per_each: Box::new(Effect::Noop) },
                Effect::SearchUpToN {
                    who: PlayerRef::You,
                    filter: R::Land,
                    to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
                    count: Value::SacrificedCount,
                },
            ]);
        }),
        ("Scorch Spitter", |d| d.triggered_abilities[0].effect = one_damage(Selector::AttackedBySource)),
        ("Scrapheap Scrounger", |d| {
            d.activated_abilities[0].effect = Effect::Move { what: Selector::This, to: to_play() }
        }),
        ("Search for Azcanta", |d| {
            if let Some(back) = d.back_face.as_mut() {
                let mut ruin = (**back).clone();
                for a in &mut ruin.activated_abilities {
                    if let Effect::LookPickToHand(pick) = &mut a.effect {
                        pick.optional = true;
                    }
                }
                *back = ruin.into();
            }
        }),
        ("Settle the Wreckage", |d| {
            // "Target player …"
            let fetch = Effect::SearchUpToN {
                who: PlayerRef::You,
                filter: R::IsBasicLand,
                to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
                count: Value::CountOf(arc(Selector::ExiledThisResolution { filter: R::Any })),
            };
            let swept = Selector::ControlledBy { who: PlayerRef::Target(0), filter: R::Creature.and(R::IsAttacking) };
            let search = Effect::MayDoBy {
                who: PlayerRef::Target(0),
                description: "Search for that many basic lands?".into(),
                body: Box::new(fetch),
            };
            d.effect = super::cmdr_kit::target_player(R::Player, Effect::Seq(vec![Effect::Exile { what: swept }, search]));
        }),
        ("Shared Triumph", |d| {
            if let StaticEffect::AnthemForChosenType { all_players, .. } = &mut d.static_abilities[0].effect {
                *all_players = true;
            }
        }),
        ("Shelldock Isle", asked_on_resolution),
        ("Shifting Ceratops", |d| {
            // CR 608.2d — "your choice of" is made as it resolves.
            let grant = |keyword| Effect::GrantKeyword { what: Selector::This, keyword, duration: Duration::EndOfTurn };
            d.activated_abilities[0].effect = your_choice_of([
                ("Reach", grant(Keyword::Reach)),
                ("Trample", grant(Keyword::Trample)),
                ("Haste", grant(Keyword::Haste)),
            ]);
        }),
        ("Shifting Woodland", |d| {
            if let Effect::BecomeCopyOfFor { source, .. } = &mut d.activated_abilities[1].effect {
                *source = tgt(R::PermanentCard.and(R::InYourGraveyard));
            }
        }),
        ("Silverquill, the Disputant", |d| {
            d.triggered_abilities.clear();
            d.static_abilities.push(StaticAbility {
                description: "Each instant and sorcery spell you cast has casualty 1.",
                effect: StaticEffect::InstantsAndSorceriesHaveCasualty(1),
            });
        }),
        ("Simian Sling", |d| {
            // "It" is the blocked creature; the trigger is the Sling's.
            equipment_trigger(d);
            d.equipped_bonus.as_mut().expect("an Equipment").triggered_abilities[0].effect = Effect::DealDamageFrom {
                source: Selector::AttachedTo(arc(Selector::This)),
                to: Selector::Player(PlayerRef::DefendingPlayer),
                amount: Value::ONE,
            };
        }),
        ("Sinuous Striker", |d| {
            // "Eternalize—{3}{U}{U}, Discard a card."
            let eternalize = d.activated_abilities.iter_mut().find(|a| a.from_graveyard).expect("eternalize");
            eternalize.discard_cost = Some((R::Any, 1));
        }),
        ("Skyclave Apparition", |d| {
            not_yours(d);
            // Its second ability is a trigger of its own: gone first, it still exiles.
            d.static_abilities.push(StaticAbility {
                description: "When this creature leaves the battlefield, the exiled card's owner creates a token.",
                effect: StaticEffect::ExileReturnIsLeaveTrigger,
            });
        }),
        ("Smash to Smithereens", removal_first),
        ("Snake of the Golden Grove", tribute_as_it_enters),
        ("Sojourner's Companion", own_affinity),
        ("Somber Hoverguard", own_affinity),
        ("Soul-Scar Mage", |d| {
            d.static_abilities.push(StaticAbility {
                description: "If a source you control would deal noncombat damage to a creature an opponent controls, put that many -1/-1 counters on that creature instead.",
                effect: StaticEffect::YourNoncombatDamageToOpposingCreaturesIsCounters,
            });
        }),
        ("Soulherder", |d| d.triggered_abilities[0].event.kind = EventKind::CardExiledFrom(crate::effect::exile_from::BATTLEFIELD)),
        ("Spellseeker", may_search),
        ("Spinerock Knoll", asked_on_resolution),
        ("Splinter Twin", |d| {
            // "Except it has haste" is part of the copy.
            if let StaticEffect::GrantActivatedAbility { ability, .. } = &mut d.static_abilities[0].effect
                && let Effect::Seq(steps) = &mut ability.effect
            {
                steps.remove(1);
                if let Effect::CreateTokenCopyOf { extra_keywords, .. } = &mut steps[0] {
                    extra_keywords.push(Keyword::Haste);
                }
            }
        }),
        ("Spoils of the Vault", |d| {
            if let Effect::Seq(steps) = &mut d.effect
                && let Effect::RevealUntilFind { cap, miss_dest, .. } = &mut steps[1]
            {
                (*cap, *miss_dest) = (Value::LibrarySizeOf(PlayerRef::You), crate::effect::RevealMissDest::Exile);
            }
        }),
        ("Springbloom Druid", |d| {
            if let Effect::MaySacrifice { then, .. } = &mut d.triggered_abilities[0].effect {
                one_search(then);
            }
        }),
        ("Stinkweed Imp", |d| {
            // No deathtouch: a trigger, of combat damage alone.
            d.keywords.retain(|k| *k != Keyword::Deathtouch);
            d.triggered_abilities.push(TriggeredAbility {
                event: EventSpec::new(EventKind::DealsCombatDamageToCreature, EventScope::SelfSource),
                effect: Effect::Destroy { what: Selector::Target(0) },
            });
        }),
        ("Stony Silence", no_artifact_abilities),
        ("Street Spasm", not_yours),
        ("Strixhaven Skycoach", may_search),
        ("Stubborn Denial", |d| {
            if let Effect::If { then, .. } = &mut d.effect {
                **then = Effect::CounterSpell { what: tgt(R::IsSpellOnStack.and(R::Noncreature)) };
            }
        }),
        ("Stunt Double", |d| {
            if let Some(copy) = &mut d.enters_as_copy {
                copy.extra_keywords.clear();
            }
        }),
        ("Sundering Eruption", |d| {
            // CR 611.2c — a rule for the turn, so it binds creatures that come later too.
            if let Effect::Seq(steps) = &mut d.effect
                && let Some(Effect::MatchingCantBlockThisTurn { live, .. }) = steps.last_mut()
            {
                *live = true;
            }
            may_search(d);
        }),
        ("Sunscourge Champion", |d| d.activated_abilities[0].discard_cost = Some((R::Any, 1))),
        ("Switcheroo", |d| {
            if let Effect::ExchangeControl { b: Selector::TargetFiltered { filter, .. }, .. } = &mut d.effect {
                *filter = filter.clone().and(R::OtherThanTargetSlot(0));
            }
        }),
        ("Sylvan Advocate", |d| {
            if let StaticEffect::PumpTeamIf { applies_to: Selector::EachPermanent(filter), .. } = &mut d.static_abilities[1].effect {
                *filter = filter.clone().and(R::OtherThanSource);
            }
        }),
        ("Sylvan Library", |d| d.as_enters_effect = Some(Effect::WatchHandArrivals)),
        ("Sylvan Ranger", may_search),
        ("Tasigur, the Golden Fang", |d| {
            let pip = || crate::mana::hybrid(Color::Green, Color::Blue);
            d.activated_abilities[0].mana_cost = cost(&[generic(2), pip(), pip()]);
        }),
        ("Teferi, Hero of Dominaria", |d| anyones_lands(&mut d.loyalty_abilities[0].effect)),
        ("Teferi, Time Raveler", |d| {
            // "Up to one target artifact, creature, or enchantment", yours too.
            if let Effect::OptionalTargets { body, .. } = &mut d.loyalty_abilities[1].effect
                && let Effect::Seq(steps) = &mut **body
                && let Effect::Move { what, .. } = &mut steps[0]
            {
                *what = tgt(R::Artifact.or(R::Creature).or(R::Enchantment));
            }
        }),
        ("Teleportal", |d| {
            // Overloaded, it is whatever creatures you have as blockers are declared (CR 611.2c).
            let mine = || yours(R::Creature);
            if let Some(alt) = d.alternative_cost.as_mut() {
                alt.effect_override = Some(Effect::Seq(vec![
                    Effect::PumpPT { what: each(mine()), power: Value::ONE, toughness: Value::ZERO, duration: Duration::EndOfTurn },
                    Effect::GrantKeywordToMatchingThisTurn { filter: mine(), keyword: Keyword::Unblockable },
                ]));
            }
        }),
        ("Territorial Hammerskull", |d| {
            d.triggered_abilities[0].effect = Effect::Tap { what: tgt(R::Creature.and(R::ControlledByOpponent)) }
        }),
        ("Tester of the Tangential", |d| {
            if let Effect::MayPayX { body, .. } = &mut d.triggered_abilities[1].effect {
                reflexively(body);
            }
        }),
        ("The Mightstone and Weakstone", |d| {
            // Abilities may be paid with it.
            if let Effect::AddMana { pool: ManaPayload::Restricted(_, only), .. } = &mut d.activated_abilities[0].effect {
                *only = SpendRestriction::NoNonartifactSpells;
            }
        }),
        ("Thespian's Stage", |d| {
            // It keeps this ability, not "{T}: Add {C}."
            if let Effect::BecomeCopyOf { keep_own_activated, .. } = &mut d.activated_abilities[1].effect {
                *keep_own_activated = false;
            }
            let copy = std::mem::replace(&mut d.activated_abilities[1].effect, Effect::Noop);
            d.activated_abilities[1].effect = Effect::Seq(vec![
                copy,
                Effect::AmendCopy {
                    what: Selector::This,
                    keep_activated: vec![1],
                    keep_triggered: vec![],
                    pt: None,
                    keep_name: false,
                    legendary: false,
                    keywords: vec![],
                    card_types: vec![],
                    creature_types: vec![],
                },
            ]);
        }),
        ("Thieving Magpie", |d| {
            // "To an opponent", as a turned-around Magpie's own controller isn't.
            d.triggered_abilities[0].event.filter = Some(Predicate::PlayerIsOpponent { who: PlayerRef::TriggerEventPlayer });
        }),
        ("Thing in the Ice", |d| back_is(d, Color::Blue)),
        ("Thopter Foundry", |d| d.activated_abilities[0].sac_other_may_be_source = true),
        ("Thought Monitor", own_affinity),
        ("Thunder Brute", tribute_as_it_enters),
        ("Thundertrap Trainer", |d| {
            d.triggered_abilities[0].effect = Effect::LookPickToHand(Box::new(LookPick {
                who: PlayerRef::You,
                count: Value::Const(4),
                pick_filter: Some(R::Noncreature.and(R::Nonland)),
                optional: true,
                rest_bottom_random: true,
                ..Default::default()
            }))
        }),
        ("Tooth and Nail", |d| {
            if let Effect::ChooseMode(modes) = &mut d.effect {
                one_search(&mut modes[0]);
            }
        }),
        ("Tormented Pariah", |d| back_is(d, Color::Red)),
        ("Trait Doctoring", |d| {
            if let Effect::Seq(steps) = &mut d.effect {
                steps[0] = super::cmdr_kit::reword(R::Permanent, Duration::EndOfTurn);
            }
        }),
        ("Triumph of Gerrard", |d| {
            // "Target creature you control with the greatest power."
            let best = || tgt(yours(R::Creature).and(R::HasGreatestPowerAmongControlled(arc(R::Creature))));
            for (i, (_, chapter)) in d.saga_chapters.iter_mut().enumerate() {
                *chapter = if i < 2 {
                    Effect::AddCounter { what: best(), kind: CounterType::PlusOnePlusOne, amount: Value::ONE }
                } else {
                    let grant = |what, keyword| Effect::GrantKeyword { what, keyword, duration: Duration::EndOfTurn };
                    Effect::Seq(vec![
                        grant(best(), Keyword::Flying),
                        grant(Selector::Target(0), Keyword::FirstStrike),
                        grant(Selector::Target(0), Keyword::Lifelink),
                    ])
                };
            }
        }),
        ("Turnabout", |d| {
            // The type and tap-or-untap are chosen on resolution.
            let of = |t: R| Selector::ControlledBy { who: PlayerRef::Target(0), filter: t };
            let tap = |t: R| Effect::Tap { what: of(t) };
            let up = |t: R| Effect::Untap { what: of(t), up_to: None };
            let choice = your_choice_of([
                ("Tap artifacts", tap(R::Artifact)),
                ("Untap artifacts", up(R::Artifact)),
                ("Tap creatures", tap(R::Creature)),
                ("Untap creatures", up(R::Creature)),
                ("Tap lands", tap(R::Land)),
                ("Untap lands", up(R::Land)),
            ]);
            d.effect = super::cmdr_kit::target_player(R::Player, choice);
        }),
        ("Umezawa's Jitte", |d| {
            if let Some(bonus) = d.equipped_bonus.as_mut() {
                let mut hit = bonus.triggered_abilities[0].clone();
                hit.event = EventSpec::new(EventKind::DealsCombatDamage, EventScope::SelfSource).once_per_batch();
                bonus.triggered_abilities = vec![hit];
            }
        }),
        ("Urza, Chief Artificer", own_affinity),
        ("Valiant Rescuer", |d| {
            let event = &mut d.triggered_abilities[0].event;
            event.once_per_turn = false;
            event.filter = Some(Predicate::ValueEquals(Value::CardsCycledThisTurn(PlayerRef::You), Value::ONE));
        }),
        ("Vandalblast", not_yours),
        ("Vapor Snag", removal_first),
        ("Vengevine", |d| {
            let third = Predicate::CreaturesCastThisTurnAtLeast { who: PlayerRef::You, at_least: Value::Const(3) };
            let event = &mut d.triggered_abilities[0].event;
            let second = event.filter.take().unwrap_or(Predicate::True);
            event.filter = Some(Predicate::All(vec![second, Predicate::Not(Box::new(third))]));
        }),
        ("Village Messenger", |d| back_is(d, Color::Red)),
        ("Village Watch", |d| back_is(d, Color::Red)),
        ("Villagers of Estwald", |d| back_is(d, Color::Green)),
        ("Voracious Hydra", not_yours),
        ("Vorinclex, Voice of Hunger", |d| {
            d.static_abilities[0].effect = StaticEffect::ExtraManaOnLandTap {
                enchanted_only: false,
                filter: yours(R::Land),
                extra: ExtraManaKind::Mirror,
                while_monarch: false,
            };
            d.triggered_abilities[0].event.kind = EventKind::TappedForMana;
        }),
        ("Warren Instigator", |d| {
            if let Effect::PutFromHandOntoBattlefield { filter, .. } = &mut d.triggered_abilities[0].effect {
                *filter = kind(CreatureType::Goblin).and(R::Creature);
            }
        }),
        ("Welcome to Sweettooth", |d| {
            if let Effect::AddCounter { amount, .. } = &mut d.saga_chapters[2].1 {
                *amount = Value::Sum(vec![Value::ONE, amount.clone()]);
            }
        }),
        ("White Orchid Phantom", |d| {
            // "Up to one", and "its controller may search".
            let search = Effect::Search {
                who: PlayerRef::You,
                filter: R::IsBasicLand,
                to: ZoneDest::Battlefield { controller: PlayerRef::You, tapped: true },
            };
            d.triggered_abilities[0].effect = Effect::OptionalTargets {
                min: 0,
                body: Box::new(Effect::Seq(vec![
                    Effect::Destroy { what: tgt(R::Land.and(R::IsBasicLand.negate())) },
                    Effect::MayDoBy {
                        who: PlayerRef::ControllerOf(arc(Selector::Target(0))),
                        description: "Search for a basic land?".into(),
                        body: Box::new(search),
                    },
                ])),
            };
        }),
        ("Wishclaw Talisman", |d| {
            d.enters_with_counters = Some((CounterType::Wish, Value::Const(3)));
            d.activated_abilities[0].remove_counter_cost = Some((CounterType::Wish, 1));
        }),
        ("Yavimaya Elder", |d| {
            d.triggered_abilities[0].effect = Effect::MayDo {
                description: "Search for up to two basic lands?".into(),
                body: Box::new(Effect::SearchUpToN {
                    who: PlayerRef::You,
                    filter: R::IsBasicLand,
                    to: ZoneDest::Hand(PlayerRef::You),
                    count: Value::Const(2),
                }),
            };
        }),
        ("Zaffai and the Tempests", |d| {
            d.triggered_abilities.clear();
            let filter = R::HasCardType(CardType::Instant).or(R::HasCardType(CardType::Sorcery));
            d.static_abilities = vec![StaticAbility {
                description: "Once during each of your turns, you may cast an instant or sorcery spell from your hand without paying \
                              its mana cost.",
                effect: StaticEffect::ZeroAlternativeCostOncePerYourTurn { filter },
            }];
        }),
    ]
}
