//! Cards read against their own rulings, fourth round.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword, SelectionRequirement as R};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, Value, ZoneDest};
use crabomination::game::effects::EntityRef;
use crabomination::game::types::{Attack, AttackTarget, Target, TurnStep};

use super::judge_kit::*;

/// CR 701.13 — a surveil or a dig's leftovers came from the library and weren't milled.
#[test]
fn milled_is_narrower_than_from_a_library() {
    let mut g = pod(2);
    let dug: Vec<_> = (0..2).map(|_| on_top(&mut g, 0, catalog::grizzly_bears())).collect();
    let dig = Effect::LookTopKeepOneRestToGraveyard {
        count: Value::Const(2),
        who: Some(PlayerRef::You),
        exile_rest: false,
        rest_bottom_random: false,
        up_to: false,
    };
    resolve(&mut g, &dig, CardId(0), 0);
    let bin = *dug.iter().find(|id| in_graveyard(&g, 0, **id)).expect("one binned");
    let is = |g: &crabomination::game::GameState, r: R, id| g.evaluate_requirement_static(&r, &perm(id), 0, None);
    assert!(is(&g, R::PutIntoGraveyardFromLibraryThisTurn, bin));
    assert!(!is(&g, R::MilledThisTurn, bin));
    let milled = on_top(&mut g, 0, catalog::grizzly_bears());
    resolve(&mut g, &Effect::Mill { who: Selector::You, amount: Value::ONE }, CardId(0), 0);
    assert!(is(&g, R::MilledThisTurn, milled) && is(&g, R::PutIntoGraveyardFromLibraryThisTurn, milled));
}

/// CR 606.3 — two rolls of six are four activations more.
#[test]
fn comet_adds_up() {
    let mut g = pod(2);
    let comet = walker(&mut g, 0, catalog::comet_stellar_pup(), 5);
    let more = Effect::LoyaltyTwoMoreTimesThisTurn { what: Selector::This };
    for _ in 0..2 {
        resolve(&mut g, &more, comet, 0);
    }
    assert_eq!(g.loyalty_uses_allowed(g.battlefield_find(comet).unwrap()), 5);
}

/// A gone Galloping Lizrog takes nobody's counters.
#[test]
fn galloping_lizrog_gone() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bear, 3);
    let lizrog = ready(&mut g, 0, catalog::galloping_lizrog());
    let etb = catalog::galloping_lizrog().triggered_abilities[0].effect.clone();
    script(&mut g, [DecisionAnswer::Amount(3)]);
    resolve(&mut g, &etb, lizrog, 0);
    assert_eq!((pt(&g, bear), pt(&g, lizrog)), ((2, 2), (9, 9)));
    plus(&mut g, bear, 3);
    destroy(&mut g, lizrog);
    resolve(&mut g, &etb, lizrog, 0);
    assert_eq!(pt(&g, bear), (5, 5));
}

/// "Except for creatures that couldn't attack": a pacified one.
#[test]
fn season_of_the_witch_spares_the_pacified() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::season_of_the_witch());
    let (idle, calm) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears()));
    cast(&mut g, catalog::pacifism(), &[perm(calm)]);
    end_step(&mut g, 0);
    assert_eq!((on_board(&g, idle), on_board(&g, calm)), (false, true));
}

/// Laboratory Drudge triggers every end step and looks back as it resolves.
#[test]
fn laboratory_drudge_always_triggers() {
    let drudge = catalog::laboratory_drudge();
    assert!(drudge.triggered_abilities[0].event.filter.is_none());
}

/// "If you do": a Greenwarden already gone can't be exiled, so nothing comes back.
#[test]
fn greenwarden_gone_returns_nothing() {
    let mut g = pod(2);
    let warden = bury(&mut g, 0, catalog::greenwarden_of_murasa());
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    let Effect::MayDo { body, .. } = catalog::greenwarden_of_murasa().triggered_abilities[1].effect.clone() else {
        panic!("a may");
    };
    let aimed = Effect::WithTargets { what: Selector::ExactObjects(vec![bolt]), body };
    let gone = g.players[0].graveyard.iter().position(|c| c.id == warden).unwrap();
    let card = g.players[0].graveyard.remove(gone);
    g.exile.push(card);
    resolve(&mut g, &aimed, warden, 0);
    assert!(in_graveyard(&g, 0, bolt));
    let card = g.exile.pop().unwrap();
    g.players[0].graveyard.push(card);
    resolve(&mut g, &aimed, warden, 0);
    assert!(in_hand(&g, 0, bolt) && exiled(&g, warden));
}

/// Foreboding Steamboat bins the card its controller picks.
#[test]
fn foreboding_steamboat_picks() {
    let mut g = pod(2);
    let boat = ready(&mut g, 0, catalog::foreboding_steamboat());
    let ids = [catalog::llanowar_elves(), catalog::serra_angel()].map(|d| g.add_card_to_exile(1, d));
    for id in ids {
        g.exile.iter_mut().find(|c| c.id == id).unwrap().exiled_with = Some(boat);
    }
    script(&mut g, [DecisionAnswer::Cards(vec![ids[1]])]);
    let trigger = catalog::foreboding_steamboat().triggered_abilities[1].effect.clone();
    resolve(&mut g, &trigger, boat, 0);
    assert!(in_graveyard(&g, 1, ids[1]) && exiled(&g, ids[0]));
}

/// Two -1/-1 counters are two Flourishing Defenses triggers.
#[test]
fn flourishing_defenses_counts_each() {
    assert!(catalog::flourishing_defenses().triggered_abilities[0].event.per_counter);
}

/// CR 400.7 — a discarded card that was put onto the battlefield since isn't one Shadow of the Grave finds.
#[test]
fn shadow_of_the_grave_loses_track() {
    let mut g = pod(2);
    let (kept, back) = (hand(&mut g, 0, catalog::grizzly_bears()), hand(&mut g, 0, catalog::serra_angel()));
    resolve(&mut g, &Effect::Discard { who: Selector::You, amount: Value::Const(2), random: false }, CardId(0), 0);
    assert!(in_graveyard(&g, 0, kept) && in_graveyard(&g, 0, back));
    let to = ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false };
    resolve(&mut g, &Effect::Move { what: Selector::ExactObjects(vec![back]), to }, CardId(0), 0);
    destroy(&mut g, back);
    cast(&mut g, catalog::shadow_of_the_grave(), &[]);
    assert!(in_hand(&g, 0, kept) && in_graveyard(&g, 0, back));
}

/// CR 603.4 — Deathbringer Regent asks for five others again on resolution.
#[test]
fn deathbringer_regent_asks_twice() {
    let t = catalog::deathbringer_regent().triggered_abilities[0].clone();
    assert!(matches!(&t.effect, Effect::If { cond, .. } if Some(cond) == t.event.filter.as_ref()));
}

/// "Remove one or more": no counters, no Simic Manipulator.
#[test]
fn simic_manipulator_needs_one() {
    let mut g = pod(2);
    let sim = ready(&mut g, 0, catalog::simic_manipulator());
    let wall = ready(&mut g, 1, catalog::wall_of_blossoms());
    assert!(!activate(&mut g, sim, 0, &[perm(wall)]));
}

/// CR 608.2h — Zurzoth's lone Devil, dead with the trigger waiting, still attacked that player.
#[test]
fn zurzoth_remembers_whom() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::zurzoth_chaos_rider());
    let devil = ready(&mut g, 0, catalog::changeling_outcast());
    g.step = TurnStep::DeclareAttackers;
    let swing = Attack { attacker: devil, target: AttackTarget::Player(1) };
    g.perform_action(crabomination::game::GameAction::DeclareAttackers(vec![swing])).unwrap();
    let (lib, gy) = (g.players[1].library.len(), g.players[1].graveyard.len());
    destroy(&mut g, devil);
    assert_eq!((g.players[1].library.len(), g.players[1].graveyard.len()), (lib - 1, gy + 1));
}

/// Tinybones finds a discarded card in a graveyard, not one in madness's exile.
#[test]
fn tinybones_looks_in_the_graveyard() {
    let mut g = pod(2);
    let bones = ready(&mut g, 0, catalog::tinybones_bauble_burglar());
    let trigger = catalog::tinybones_bauble_burglar().triggered_abilities[0].effect.clone();
    let mad = g.add_card_to_exile(1, catalog::fiery_temper());
    let binned = bury(&mut g, 1, catalog::lightning_bolt());
    for (id, want) in [(mad, false), (binned, true)] {
        let mut ctx = crabomination::game::effects::EffectContext::for_trigger(bones, 0, None, 0);
        ctx.trigger_source = Some(EntityRef::Card(id));
        g.resolve_effect(&trigger, &ctx).unwrap();
        let card = g.exile.iter().find(|c| c.id == id).unwrap();
        assert_eq!(card.counter_count(CounterType::Stash) == 1, want);
    }
}

/// Crawling Barrens can take its counters and stay a land.
#[test]
fn crawling_barrens_may_stay_a_land() {
    let mut g = pod(2);
    let barrens = ready(&mut g, 0, catalog::crawling_barrens());
    script(&mut g, [DecisionAnswer::Amount(1)]);
    assert!(activate(&mut g, barrens, 1, &[]));
    assert_eq!(count(&g, barrens, CounterType::PlusOnePlusOne), 2);
    assert!(!g.computed_permanent(barrens).unwrap().card_types().contains(&crabomination::card::CardType::Creature));
}

/// Plague Boiler's one ability removes a counter, chosen on resolution.
#[test]
fn plague_boiler_chooses_on_resolution() {
    let mut g = pod(2);
    let boiler = ready(&mut g, 0, catalog::plague_boiler());
    put(&mut g, boiler, CounterType::Plague, 2);
    script(&mut g, [DecisionAnswer::Amount(1)]);
    assert!(activate(&mut g, boiler, 0, &[]));
    assert_eq!(count(&g, boiler, CounterType::Plague), 1);
}

/// Dragon's Fire with a Dragon chosen is that Dragon's power, less than three included.
#[test]
fn dragons_fire_reads_the_dragon() {
    let mut g = pod(2);
    let dragon = ready(&mut g, 0, catalog::shivan_dragon());
    let fire = g.add_card_to_hand(0, catalog::dragons_fire());
    let read = Effect::GainLife { who: Selector::You, amount: Value::ChosenForCostPowerOr(3) };
    resolve(&mut g, &read, fire, 0);
    assert_eq!(life(&g, 0), 23);
    g.players[0].hand.iter_mut().find(|c| c.id == fire).unwrap().cost_tapped = Some(dragon);
    put(&mut g, dragon, CounterType::MinusOneMinusOne, 4);
    resolve(&mut g, &read, fire, 0);
    assert_eq!(life(&g, 0), 24);
}

/// Unidentified Hovership exiles for good; the card's owner manifests dread, and a token leaves no card.
#[test]
fn unidentified_hovership_keeps_it() {
    for token in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        g.battlefield_find_mut(bear).unwrap().is_token = token;
        let ship = cast(&mut g, catalog::unidentified_hovership(), &[perm(bear)]);
        assert!(!on_board(&g, bear));
        destroy(&mut g, ship);
        settle(&mut g);
        assert!(!on_board(&g, bear));
        let down = g.battlefield.iter().filter(|c| c.controller == 1 && c.face_down).count();
        assert_eq!(down, usize::from(!token));
    }
}

/// Scythe of the Wretched asks as the creature dies: its trading wielder's victim comes back.
#[test]
fn scythe_of_the_wretched_trades() {
    let mut g = pod(2);
    let scythe = ready(&mut g, 0, catalog::scythe_of_the_wretched());
    let elf = ready(&mut g, 0, catalog::grizzly_bears());
    let foe = ready(&mut g, 1, catalog::air_elemental());
    let other = ready(&mut g, 1, catalog::llanowar_elves());
    assert!(equip(&mut g, scythe, elf));
    fight_out(&mut g, &[(elf, 1)], &[(foe, elf)]);
    settle(&mut g);
    assert!(!on_board(&g, elf));
    let back = g.battlefield_find(foe).expect("returned");
    assert_eq!((back.controller, g.battlefield_find(scythe).unwrap().attached_to), (0, Some(foe)));
    destroy(&mut g, other);
    settle(&mut g);
    assert!(!on_board(&g, other), "the Scythe's bearer never touched it");
}

/// Corrosive Ooze takes the Equipment of a creature that died in the fight.
#[test]
fn corrosive_ooze_after_the_death() {
    let mut g = pod(2);
    let ooze = ready(&mut g, 0, catalog::corrosive_ooze());
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    let sword = ready(&mut g, 1, catalog::short_sword());
    g.battlefield_find_mut(sword).unwrap().attached_to = Some(elf);
    fight_out(&mut g, &[(ooze, 1)], &[(elf, ooze)]);
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert_eq!((on_board(&g, elf), on_board(&g, sword)), (false, false));
}

/// CR 702.29a — cycling is an activated ability, and no mana ability (Tazri, Tsabo's Web).
#[test]
fn cycling_is_an_activated_ability() {
    let mut g = pod(2);
    let thicket = ready(&mut g, 0, catalog::tranquil_thicket());
    let forest = ready(&mut g, 0, catalog::forest());
    let is = |id| g.evaluate_requirement_static(&R::HasNonManaActivatedAbility, &perm(id), 0, None);
    assert!(is(thicket) && !is(forest));
}

/// "Until the end of your next upkeep": Halfdane keeps last turn's body while the new trigger waits.
#[test]
fn halfdane_through_the_upkeep() {
    let mut g = pod(2);
    let halfdane = ready(&mut g, 0, catalog::halfdane());
    let big = ready(&mut g, 1, catalog::air_elemental());
    let trigger = catalog::halfdane().triggered_abilities[0].effect.clone();
    let mut ctx = crabomination::game::effects::EffectContext::for_trigger(halfdane, 0, Some(perm(big)), 0);
    ctx.targets = vec![perm(big)];
    g.resolve_effect(&trigger, &ctx).unwrap();
    destroy(&mut g, big);
    assert_eq!(pt(&g, halfdane), (4, 4));
    until(&mut g, 0, TurnStep::Upkeep);
    assert_eq!(pt(&g, halfdane), (4, 4));
    until(&mut g, 0, TurnStep::Draw);
    assert_eq!(pt(&g, halfdane), (3, 3));
}

/// A creatureless library makes Amplifire 0/0.
#[test]
fn amplifire_finds_nothing() {
    let mut g = pod(2);
    let amp = ready(&mut g, 0, catalog::amplifire());
    g.players[0].library.clear();
    on_top(&mut g, 0, catalog::island());
    resolve(&mut g, &Effect::RevealUntilCreatureDoubleBasePt, amp, 0);
    settle(&mut g);
    assert!(!on_board(&g, amp));
}

/// Twins of Discord and Isu choose as they resolve, so neither announces a mode.
#[test]
fn choices_made_on_resolution() {
    for d in [catalog::twins_of_discord(), catalog::isu_the_abominable()] {
        assert!(matches!(d.triggered_abilities[0].effect, Effect::PlayerChoosesOne { .. }), "{}", d.name);
    }
}

/// CR 113.7a — a mutated creature that died still mutated that often.
#[test]
fn mutate_count_of_the_departed() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let under = g.battlefield_find(bear).unwrap().clone();
    let mut def = catalog::grizzly_bears();
    let gain = Effect::GainLife { who: Selector::You, amount: Value::MutateCount };
    def.triggered_abilities = vec![crabomination::effect::shortcut::on_dies(gain)];
    let c = g.battlefield_find_mut(bear).unwrap();
    c.set_definition(std::sync::Arc::new(def));
    for n in 0..3 {
        let mut part = under.clone();
        part.id = CardId(9000 + n);
        c.mutate_stack.push(part);
    }
    destroy(&mut g, bear);
    assert_eq!(life(&g, 0), 22);
}

/// Multiple Choice's "choose a player" may be yourself.
#[test]
fn multiple_choice_on_yourself() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Amount(2)]);
    announce_x(&mut g, 0, catalog::multiple_choice(), &[], Some(2));
    settle(&mut g);
    assert!(in_hand(&g, 0, mine));
}

/// Grip of Chaos leaves a two-target ability alone.
#[test]
fn grip_of_chaos_wants_a_single_target() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::grip_of_chaos());
    let bears: Vec<_> = (0..6).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
    let cliffs = ready(&mut g, 0, catalog::contested_cliffs());
    let mine = ready(&mut g, 0, catalog::ravenous_baloth());
    ready(&mut g, 0, catalog::ravenous_baloth());
    flood(&mut g, 0);
    g.perform_action(crabomination::game::GameAction::ActivateAbility {
        card_id: cliffs,
        ability_index: 1,
        target: Some(perm(mine)),
        additional_targets: vec![perm(bears[0])],
        x_value: None,
        mode: None,
    })
    .unwrap();
    let aimed = g.stack.last().map(|i| match i {
        crabomination::game::StackItem::Trigger { target, .. } => target.clone(),
        crabomination::game::StackItem::Spell { target, .. } => target.clone(),
    });
    assert_eq!(aimed, Some(Some(Target::Permanent(mine))));
}

/// Aetherborn Marauder's controller says how many counters move.
#[test]
fn aetherborn_marauder_asks() {
    assert!(matches!(
        catalog::aetherborn_marauder().triggered_abilities[0].effect,
        Effect::MoveAnyNumberOfCounters { kind: Some(CounterType::PlusOnePlusOne), .. }
    ));
}

/// CR 702.72a — which Elf Wren's Run Packmaster champions is a choice; headless, the smallest.
#[test]
fn champion_takes_the_smallest() {
    let mut g = pod(2);
    let (small, big) = (ready(&mut g, 0, catalog::llanowar_elves()), ready(&mut g, 0, catalog::elvish_archdruid()));
    cast(&mut g, catalog::wrens_run_packmaster(), &[]);
    assert_eq!((on_board(&g, small), on_board(&g, big)), (false, true));
}

/// Share the Spoils: the other exiled cards shut as the first is played, not as the refill resolves.
#[test]
fn share_the_spoils_one_a_turn() {
    let mut g = pod(2);
    let share = ready(&mut g, 0, catalog::share_the_spoils());
    let bolts = [0, 1].map(|p| g.add_card_to_exile(p, catalog::lightning_bolt()));
    for id in bolts {
        g.exile.iter_mut().find(|c| c.id == id).unwrap().exiled_with = Some(share);
    }
    upkeep(&mut g, 0);
    let group = |g: &crabomination::game::GameState, id| {
        g.exile.iter().find(|c| c.id == id).and_then(|c| c.may_play_until).and_then(|m| m.one_cast_group)
    };
    assert_eq!([group(&g, bolts[0]), group(&g, bolts[1])], [Some(share); 2]);
}

/// CR 603.7 — Arcbond's trigger is its own: it outlasts the creature's abilities, and its death.
#[test]
fn arcbond_is_a_delayed_trigger() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::arcbond(), &[perm(bear)]);
    ready(&mut g, 0, catalog::humility());
    cast(&mut g, catalog::lightning_bolt(), &[perm(bear)]);
    assert_eq!((life(&g, 0), life(&g, 1), on_board(&g, bear)), (17, 17, false));
}

/// CR 601.2c — Agility Bobblehead's X is fixed as it is activated.
#[test]
fn bobbleheads_are_counted_on_activation() {
    let mut g = pod(2);
    let bobble = ready(&mut g, 0, catalog::agility_bobblehead());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    flood(&mut g, 0);
    g.perform_action(crabomination::game::GameAction::ActivateAbility {
        card_id: bobble,
        ability_index: 1,
        target: Some(perm(bear)),
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    destroy(&mut g, bobble);
    settle(&mut g);
    assert!(has(&g, bear, Keyword::Haste));
}

/// "An ability of a creature": a Skeleton climbing out of the graveyard is no permanent's.
#[test]
fn harsh_mentor_ignores_the_graveyard() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::harsh_mentor());
    let bones = ready(&mut g, 1, catalog::reassembling_skeleton());
    destroy(&mut g, bones);
    assert!(activate_by(&mut g, 1, bones, 0, &[]));
    settle(&mut g);
    assert_eq!((life(&g, 1), on_board(&g, bones)), (20, true));
}

/// CR 604.3 — "is all colors" holds in a hand, and leaves Fallaji Wayfarer's identity green.
#[test]
fn all_colors_everywhere() {
    use crabomination::mana::Color;
    let wayfarer = catalog::fallaji_wayfarer();
    assert_eq!(wayfarer.printed_color_set().len(), 5);
    let identity = crabomination::color_identity::color_identity(&wayfarer);
    assert!(identity.contains(Color::Green) && identity.len() == 1);
    assert_eq!(crabomination::color_identity::color_identity(&catalog::transguild_courier()).len(), 5);
}

/// Taken out of combat but still there, Fathom Fleet Swordjack hits nobody.
#[test]
fn swordjack_out_of_combat() {
    let mut g = pod(2);
    let jack = ready(&mut g, 0, catalog::fathom_fleet_swordjack());
    let trigger = catalog::fathom_fleet_swordjack().triggered_abilities[0].effect.clone();
    assert!(attack(&mut g, jack, 1));
    let after = life(&g, 1);
    resolve(&mut g, &Effect::RemoveFromCombat { what: Selector::This }, jack, 0);
    resolve(&mut g, &trigger, jack, 0);
    assert_eq!(life(&g, 1), after);
}

/// Equipoise's controller says which lands go.
#[test]
fn equipoise_is_your_choice() {
    let mut g = pod(2);
    let eq = ready(&mut g, 0, catalog::equipoise());
    let lands = [catalog::forest(), catalog::island()].map(|d| ready(&mut g, 1, d));
    script(&mut g, [DecisionAnswer::Cards(vec![lands[1]])]);
    let trigger = catalog::equipoise().triggered_abilities[0].effect.clone();
    ready(&mut g, 0, catalog::swamp());
    let mut ctx = crabomination::game::effects::EffectContext::for_trigger(eq, 0, Some(Target::Player(1)), 0);
    ctx.targets = vec![Target::Player(1)];
    g.resolve_effect(&trigger, &ctx).unwrap();
    assert_eq!((on_board(&g, lands[0]), on_board(&g, lands[1])), (true, false));
}

/// Phyrexian Grimoire: a lone card is the one exiled.
#[test]
fn phyrexian_grimoire_lone_card() {
    let mut g = pod(2);
    let book = ready(&mut g, 0, catalog::phyrexian_grimoire());
    g.players[0].graveyard.clear();
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    let split = Effect::TopTwoGraveyardOpponentSplits { who: Selector::Player(PlayerRef::Seat(1)) };
    resolve(&mut g, &split, book, 0);
    assert!(exiled(&g, bolt));
}

/// CR 701.38 — a vote on cards is a vote: Erestor sees it finish.
#[test]
fn votes_on_cards_are_votes() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::bragos_representative());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::councils_judgment(), &[]);
    assert!(exiled(&g, bear));
    assert_eq!(g.last_vote.iter().filter(|v| v.0 == 0).count(), 2);
}

/// Neerdiv hears spells cast from your own graveyard.
#[test]
fn neerdiv_wants_your_graveyard() {
    let filter = format!("{:?}", catalog::neerdiv_devious_diver().triggered_abilities[1].event.filter);
    assert!(filter.contains("OwnedByYou"));
}

/// An Angel token that came and went this turn still entered this turn (Cleaving Reaper).
#[test]
fn a_gone_token_still_entered() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::serra_angel());
    g.battlefield_find_mut(angel).unwrap().is_token = true;
    g.players[0].creatures_entered_this_turn.push(angel);
    destroy(&mut g, angel);
    let entered = crabomination::effect::Predicate::CreatureEnteredThisTurnMatching {
        who: PlayerRef::You,
        filter: R::HasCreatureType(CreatureType::Angel),
    };
    let gain = Effect::If {
        cond: entered,
        then: Box::new(Effect::GainLife { who: Selector::You, amount: Value::ONE }),
        else_: Box::new(Effect::Noop),
    };
    resolve(&mut g, &gain, CardId(0), 0);
    assert_eq!(life(&g, 0), 21);
}

/// "Into your graveyard": a stolen Guan Yu dying triggers nothing.
#[test]
fn guan_yu_stolen_stays_dead() {
    let mut g = pod(2);
    let yu = ready(&mut g, 0, catalog::guan_yu_sainted_warrior());
    let i = g.battlefield.iter().position(|c| c.id == yu).unwrap();
    g.battlefield[i].owner = 1;
    script(&mut g, [yes()]);
    destroy(&mut g, yu);
    assert!(in_graveyard(&g, 1, yu));
}

/// Ketramose draws for a creature under an Oblivion Ring, and not for a token.
#[test]
fn ketramose_counts_every_exile() {
    for token in [false, true] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::ketramose_the_new_dawn());
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        g.battlefield_find_mut(bear).unwrap().is_token = token;
        let before = life(&g, 0);
        cast(&mut g, catalog::oblivion_ring(), &[perm(bear)]);
        assert!(!on_board(&g, bear));
        assert_eq!(life(&g, 0), before - i32::from(!token));
    }
}

/// CR 603.7b — "at this turn's next end of combat" is over with the turn.
#[test]
fn gaze_of_the_gorgon_lapses() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::gaze_of_the_gorgon(), &[perm(bear)]);
    assert_eq!(g.delayed_triggers.len(), 1);
    assert_eq!(g.delayed_triggers[0].expires_after_turn, Some(g.turn_number));
}

/// CR 903.9b — under Wheel of Sun and Moon a dying commander is bound for its owner's library, so it may
/// go to the command zone (pod seed 34925, game 20).
#[test]
fn cr_903_9b_a_commander_under_the_wheel() {
    let mut g = pod(2);
    let wheel = ready(&mut g, 1, catalog::wheel_of_sun_and_moon());
    g.battlefield_find_mut(wheel).unwrap().attached_to_player = Some(0);
    let id = g.players[0].commanders[0];
    let at = g.players[0].command.iter().position(|c| c.id == id).unwrap();
    let mut card = g.players[0].command.remove(at);
    card.controller = 0;
    g.battlefield.push(card);
    destroy(&mut g, id);
    assert!(g.players[0].command.iter().any(|c| c.id == id));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert_eq!(g.players[0].library.last().map(|c| c.id), Some(bear));
}
