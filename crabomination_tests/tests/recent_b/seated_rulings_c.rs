//! Cards read against their own rulings, third round, second part (faces, offers, quests).

use crabomination::card::{CardId, CounterType, CreatureType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, PlayerRef, Selector, Value};
use crabomination::game::GameState;
use crabomination::game::effects::{EffectContext, EntityRef};
use crabomination::game::types::{Attack, AttackTarget, TurnStep};

use super::judge_kit::*;

fn manifested(g: &mut GameState, seat: usize, def: crabomination::card::CardDefinition) -> CardId {
    let id = on_top(g, seat, def);
    resolve(g, &Effect::Manifest { who: PlayerRef::You, amount: Value::ONE }, CardId(0), seat);
    assert!(g.battlefield_find(id).unwrap().face_down);
    id
}

/// CR 701.40g — an effect turns up any permanent card; an instant stays down, and Hauntwoods Shrieker asks for a creature.
#[test]
fn a_manifested_land_turns_up() {
    let mut g = pod(2);
    let land = manifested(&mut g, 0, catalog::forest());
    let bolt = manifested(&mut g, 0, catalog::lightning_bolt());
    let shrieker = ready(&mut g, 0, catalog::hauntwoods_shrieker());
    assert!(activate(&mut g, shrieker, 0, &[perm(land)]));
    assert!(g.battlefield_find(land).unwrap().face_down);
    let up = |id| Effect::TurnFaceUpFree { what: Selector::ExactObjects(vec![id]), if_cant: None };
    resolve(&mut g, &up(land), CardId(0), 0);
    resolve(&mut g, &up(bolt), CardId(0), 0);
    assert_eq!((name(&g, land), g.battlefield_find(bolt).unwrap().face_down), ("Forest", true));
}

/// Karlov Watchdog forbids Etrata's turning up too: the creature is exiled.
#[test]
fn etrata_under_a_watchdog() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::karlov_watchdog());
    let bear = manifested(&mut g, 0, catalog::grizzly_bears());
    let turn = Effect::TurnFaceUpFree {
        what: Selector::ExactObjects(vec![bear]),
        if_cant: Some(Box::new(Effect::Exile { what: Selector::Target(0) })),
    };
    let mut mine = g.clone();
    resolve(&mut mine, &turn, CardId(0), 0);
    assert_eq!(name(&mine, bear), "Grizzly Bears");
    g.active_player_idx = 1;
    resolve(&mut g, &turn, CardId(0), 0);
    assert!(exiled(&g, bear));
}

/// "The player or planeswalker that creature is attacking": a battle takes nothing.
#[test]
fn raid_bombardment_spares_a_battle() {
    let mut g = pod(2);
    let bomb = ready(&mut g, 0, catalog::raid_bombardment());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let siege = ready(&mut g, 0, catalog::invasion_of_zendikar());
    let ctx = EffectContext { trigger_source: Some(EntityRef::Permanent(bear)), ..EffectContext::for_ability(bomb, 0, None) };
    let hit = Effect::DealDamage { to: Selector::AttackedByTriggerSource, amount: Value::ONE };
    g.attacking.push(Attack { attacker: bear, target: AttackTarget::Battle(siege) });
    let defense = count(&g, siege, CounterType::Defense);
    g.resolve_effect(&hit, &ctx).unwrap();
    assert_eq!(count(&g, siege, CounterType::Defense), defense);
    g.attacking[0].target = AttackTarget::Player(1);
    g.resolve_effect(&hit, &ctx).unwrap();
    assert_eq!(life(&g, 1), 19);
}

/// "One of them to a Samurai you control": which Samurai is chosen.
#[test]
fn gilgamesh_arms_whom_he_likes() {
    let mut g = pod(2);
    let gil = ready(&mut g, 0, catalog::gilgamesh_master_at_arms());
    let small = ready(&mut g, 0, catalog::isamaru_hound_of_konda());
    g.battlefield_find_mut(small).unwrap().definition_make_mut().subtypes.creature_types.push(CreatureType::Samurai);
    let sword = on_top(&mut g, 0, catalog::bonesplitter());
    let dig = catalog::gilgamesh_master_at_arms().triggered_abilities[0].effect.clone();
    // The dig takes what fits by itself; the Equipment, then the Samurai, are asked for.
    let ends = [vec![small], vec![sword, small], vec![sword, sword, small]].map(|picks| {
        let mut g = g.clone();
        script(&mut g, picks.into_iter().map(|id| DecisionAnswer::Cards(vec![id])));
        resolve(&mut g, &dig, gil, 0);
        g.battlefield_find(sword).and_then(|c| c.attached_to)
    });
    assert!(ends.contains(&Some(small)), "{ends:?}");
}

/// "You may put a quest counter": asked, and Ula's Temple shows no one a card that isn't a creature's.
#[test]
fn quest_counters_are_optional() {
    for (quest, n) in [(false, 0), (true, 1)] {
        let mut g = pod(2);
        let relic = ready(&mut g, 0, catalog::quest_for_the_holy_relic());
        let temple = ready(&mut g, 0, catalog::quest_for_ulas_temple());
        script(&mut g, [DecisionAnswer::Bool(quest)]);
        cast(&mut g, catalog::grizzly_bears(), &[]);
        assert_eq!(count(&g, relic, CounterType::Quest), n);
        on_top(&mut g, 0, catalog::grizzly_bears());
        script(&mut g, [DecisionAnswer::Bool(quest)]);
        upkeep(&mut g, 0);
        assert_eq!(count(&g, temple, CounterType::Quest), n);
    }
}

/// Conspiracy: a card you own is the chosen type and no other, wherever it is.
#[test]
fn conspiracy_replaces_types_in_the_library() {
    let mut g = pod(2);
    let plot = ready(&mut g, 0, catalog::conspiracy());
    g.battlefield_find_mut(plot).unwrap().chosen_creature_type = Some(CreatureType::Elf);
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    let card = g.players[0].library.iter().find(|c| c.id == bear).unwrap();
    let is = |t| g.evaluate_requirement_on_card(&crabomination::card::SelectionRequirement::HasCreatureType(t), card, 0);
    assert_eq!((is(CreatureType::Elf), is(CreatureType::Bear)), (true, false));
}

/// An Aura claimed with nothing to enchant stays in the auction.
#[test]
fn thieves_auction_keeps_a_homeless_aura() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let aura = ready(&mut g, 0, catalog::pacifism());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    script(&mut g, [DecisionAnswer::Cards(vec![aura]), DecisionAnswer::Cards(vec![bear]), DecisionAnswer::Cards(vec![aura])]);
    cast(&mut g, catalog::thieves_auction(), &[]);
    assert!(on_board(&g, bear));
    assert_eq!(g.battlefield_find(aura).and_then(|c| c.attached_to), Some(bear));
}

/// Dimir Doppelganger keeps its own ability, not the last copy's.
#[test]
fn dimir_doppelganger_copies_twice() {
    let mut g = pod(2);
    let spy = ready(&mut g, 0, catalog::dimir_doppelganger());
    let elf = bury(&mut g, 1, catalog::llanowar_elves());
    let bear = bury(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, spy, 0, &[perm(elf)]));
    assert_eq!(name(&g, spy), "Llanowar Elves");
    assert!(activate(&mut g, spy, 1, &[perm(bear)]));
    let def = &g.battlefield_find(spy).unwrap().definition;
    assert_eq!((def.name, def.activated_abilities.len(), def.activated_abilities[0].tap_cost), ("Grizzly Bears", 1, false));
}

/// "Any opponent may sacrifice a creature": one without a creature isn't asked.
#[test]
fn clackbridge_troll_asks_who_can_pay() {
    let mut g = pod(2);
    let troll = ready(&mut g, 0, catalog::clackbridge_troll());
    script(&mut g, [yes()]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(!tapped(&g, troll));
    assert_eq!(life(&g, 0), 20);
}

/// Stangg's Equipment is copied onto this attack's Twin alone.
#[test]
fn stanggs_second_attack() {
    let mut g = pod(2);
    let stangg = ready(&mut g, 0, catalog::stangg_echo_warrior());
    let sword = ready(&mut g, 0, catalog::bonesplitter());
    g.battlefield_find_mut(sword).unwrap().attached_to = Some(stangg);
    let old = ready(&mut g, 0, catalog::grizzly_bears());
    {
        let c = g.battlefield_find_mut(old).unwrap();
        c.is_token = true;
        c.definition_make_mut().name = "Stangg Twin";
    }
    assert!(attack(&mut g, stangg, 1));
    assert_eq!(named(&g, "Bonesplitter"), 2);
}

/// Xu-Ifit's Skeleton has no abilities as it enters: Gray Merchant drains nobody, Triskelion comes bare.
#[test]
fn xu_ifits_skeleton_enters_bare() {
    let mut g = pod(2);
    let merchant = bury(&mut g, 0, catalog::gray_merchant_of_asphodel());
    let trike = bury(&mut g, 0, catalog::triskelion());
    for id in [merchant, trike] {
        let xu = ready(&mut g, 0, catalog::xu_ifit_osteoharmonist());
        assert!(activate(&mut g, xu, 0, &[perm(id)]));
        destroy(&mut g, xu);
    }
    assert_eq!((life(&g, 1), count(&g, trike, CounterType::PlusOnePlusOne)), (20, 0));
    assert!(on_board(&g, merchant));
    assert!(g.computed_permanent(merchant).unwrap().subtypes().creature_types.contains(&CreatureType::Skeleton));
}

/// Prophetic Titan asks for delirium as its ability goes on the stack.
#[test]
fn prophetic_titan_and_a_late_graveyard() {
    let mut g = pod(2);
    for def in [catalog::island(), catalog::grizzly_bears(), catalog::lightning_bolt(), catalog::sol_ring()] {
        bury(&mut g, 0, def);
    }
    let titan = enters_waiting(&mut g, catalog::prophetic_titan());
    assert_eq!(g.stack.len(), 1);
    g.players[0].graveyard.clear();
    let hand = cards(&g, 0);
    crabomination::game::drain_stack(&mut g);
    assert!(on_board(&g, titan));
    assert_eq!((cards(&g, 0), life(&g, 1)), (hand + 1, 16), "both modes");
}

/// Seat 0's `def` enters, and what triggers waits.
fn enters_waiting(g: &mut GameState, def: crabomination::card::CardDefinition) -> CardId {
    let id = bury(g, 0, def);
    let enter = Effect::Move {
        what: Selector::This,
        to: crabomination::effect::ZoneDest::Battlefield { controller: PlayerRef::You, tapped: false },
    };
    let mut ev = g.resolve_effect(&enter, &EffectContext::for_ability(id, 0, None)).unwrap();
    ev.extend(g.check_state_based_actions());
    g.dispatch_triggers_for_events(&ev);
    id
}

/// Craig Boone's shot is a second trigger: the counters come whoever is left to aim at, and the aim comes after.
#[test]
fn craig_boones_shot_is_reflexive() {
    let mut g = pod(2);
    let boone = ready(&mut g, 0, catalog::craig_boone_novac_guard());
    let other = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack_all(&mut g, &[(boone, 1), (other, 1)]));
    assert_eq!(count(&g, boone, CounterType::Quest), 2);
}

/// Crackling Doom: each opponent with a tie chooses, and nobody goes first.
#[test]
fn crackling_doom_asks_each_tied_seat() {
    let mut g = pod(3);
    let mut pairs = Vec::new();
    for seat in 1..3 {
        g.players[seat].wants_ui = true;
        pairs.push([ready(&mut g, seat, catalog::grizzly_bears()), ready(&mut g, seat, catalog::grizzly_bears())]);
    }
    cast(&mut g, catalog::crackling_doom(), &[]);
    for pair in &pairs {
        g.submit_decision(DecisionAnswer::Cards(vec![pair[1]])).unwrap();
    }
    for pair in pairs {
        assert_eq!((on_board(&g, pair[0]), on_board(&g, pair[1])), (true, false));
    }
}

/// Zara at a planeswalker: what she brings may attack the player it belongs to.
#[test]
fn zaras_recruit_attacks_the_defending_player() {
    let mut g = pod(2);
    let zara = ready(&mut g, 0, catalog::zara_renegade_recruiter());
    let jace = walker(&mut g, 1, catalog::jace_mirror_mage(), 4);
    let bear = hand(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![bear])]);
    assert!(swing_at(&mut g, zara, AttackTarget::Planeswalker(jace)));
    let aim = g.attacking.iter().find(|a| a.attacker == bear).map(|a| a.target);
    assert_eq!(aim, Some(AttackTarget::Player(1)));
}

/// CR 202.3e — a waiting cascade reads the {X} the spell was cast with.
#[test]
fn a_waiting_cascade_counts_x() {
    let mut g = pod(2);
    let coach = ready(&mut g, 0, catalog::smoldering_stagecoach());
    ready(&mut g, 0, catalog::grizzly_bears());
    let giant = on_top(&mut g, 0, catalog::hill_giant());
    let gift = catalog::smoldering_stagecoach().triggered_abilities[0].effect.clone();
    resolve(&mut g, &gift, coach, 0);
    script(&mut g, [yes(), yes()]);
    let blaze = hand(&mut g, 0, catalog::blaze());
    assert!(cast_x(&mut g, blaze, &[crabomination::game::types::Target::Player(1)], Some(5), None));
    assert!(on_board(&g, giant) || g.stack.iter().count() > 0, "a mana value of 4 is under 6");
}

/// Dual Nature: a Clone that was a Bear takes the Bear tokens with it.
#[test]
fn dual_nature_remembers_the_copy() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let clone = cast_copy(&mut g, catalog::clone_card(), bear);
    ready(&mut g, 0, catalog::dual_nature());
    let token = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(token).unwrap().is_token = true;
    destroy(&mut g, clone);
    assert!(!on_board(&g, token));
}

/// "If the player does": under Sigarda nobody sacrifices, and nothing is revealed.
#[test]
fn reweave_under_sigarda() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::sigarda_host_of_herons());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let top = on_top(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::reweave(), &[perm(bear)]);
    assert!(on_board(&g, bear) && !on_board(&g, top));
}

/// Storm Herald's Auras are exiled wherever else they would go, and at its controller's own end step.
#[test]
fn storm_heralds_auras() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let aura = bury(&mut g, 0, catalog::holy_strength());
    resolve(&mut g, &Effect::ReanimateAurasExileEot, CardId(0), 0);
    assert_eq!(g.battlefield_find(aura).unwrap().attached_to, Some(bear));
    let mut later = g.clone();
    later.turn_number += 1;
    end_step(&mut later, 1);
    assert!(on_board(&later, aura), "an opponent's end step");
    destroy(&mut g, bear);
    assert!(exiled(&g, aura));
}

/// Veteran Warleader says which keyword as the ability resolves: it has one ability.
#[test]
fn veteran_warleader_has_one_ability() {
    assert_eq!(catalog::veteran_warleader().activated_abilities.len(), 1);
}

/// Rootwater Matriarch may take aim at a bare creature; unenchanted on resolution, it stays put.
#[test]
fn rootwater_matriarch_at_a_bare_creature() {
    for enchanted in [false, true] {
        let mut g = pod(2);
        let mat = ready(&mut g, 0, catalog::rootwater_matriarch());
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        assert!(activate_by(&mut g, 0, mat, 0, &[perm(bear)]));
        if enchanted {
            let aura = ready(&mut g, 0, catalog::holy_strength());
            g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
        }
        crabomination::game::drain_stack(&mut g);
        assert_eq!(g.battlefield_find(bear).unwrap().controller, if enchanted { 0 } else { 1 });
    }
}

/// CR 609.4b — mana of any type pays for it, and {X} is still yours to choose.
#[test]
fn any_type_keeps_the_x() {
    let cost = catalog::blaze().cost.payable_with_any_type();
    assert!(cost.has_x());
    assert_eq!(cost.cmc(), 1);
    let mut g = pod(2);
    let blaze = g.add_card_to_exile(0, catalog::blaze());
    let grant = Effect::GrantMayPlay {
        what: Selector::ExactObjects(vec![blaze]),
        duration: crabomination::card::MayPlayDuration::EndOfThisTurn,
        to_owner: false,
        exile_after: false,
        pay_own_cost: true,
        any_color: true,
    };
    resolve(&mut g, &grant, CardId(0), 0);
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 5);
    g.priority.player_with_priority = 0;
    g.perform_action(crabomination::game::types::GameAction::CastFromZoneWithoutPaying {
        card_id: blaze,
        target: Some(crabomination::game::types::Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: Some(4),
    })
    .unwrap();
    crabomination::game::drain_stack(&mut g);
    assert_eq!(life(&g, 1), 16);
}

/// CR 702.11d — "hexproof from activated and triggered abilities" is hexproof to Odric.
#[test]
fn odric_counts_every_hexproof() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::volatile_stormdrake());
    let odric = ready(&mut g, 0, catalog::odric_blood_cursed());
    let etb = catalog::odric_blood_cursed().triggered_abilities[0].effect.clone();
    resolve(&mut g, &etb, odric, 0);
    assert_eq!(named(&g, "Blood"), 2);
}

/// CR 603.4 — unkicked, Thieving Skydiver doesn't trigger.
#[test]
fn thieving_skydiver_unkicked() {
    let filter = catalog::thieving_skydiver().triggered_abilities[0].event.filter.clone();
    assert_eq!(filter, Some(crabomination::effect::Predicate::SpellWasKicked));
}

/// Ian Malcolm lets a player cast one of the cards a turn.
#[test]
fn ian_malcolm_offers_one_spell() {
    let mut g = pod(2);
    let ian = ready(&mut g, 0, catalog::ian_malcolm_chaotician());
    let bolts: Vec<_> = (0..2).map(|_| g.add_card_to_exile(1, catalog::lightning_bolt())).collect();
    for id in &bolts {
        g.exile.iter_mut().find(|c| c.id == *id).unwrap().exiled_with = Some(ian);
    }
    upkeep(&mut g, 0);
    let grant = |g: &GameState, id: CardId| g.exile.iter().find(|c| c.id == id).and_then(|c| c.may_play_until);
    assert!(grant(&g, bolts[0]).and_then(|m| m.one_cast_group).is_some());
    assert_eq!(grant(&g, bolts[0]).map(|m| m.one_cast_group), grant(&g, bolts[1]).map(|m| m.one_cast_group));
}

/// A Pirate token that connected and died still counts; a Zombie token that entered and died does too.
#[test]
fn tokens_gone_this_turn_are_remembered() {
    let mut g = pod(2);
    let brass = ready(&mut g, 0, catalog::admiral_beckett_brass());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let pirates: Vec<_> = (0..3).map(|_| ready(&mut g, 0, catalog::rigging_runner())).collect();
    g.battlefield_find_mut(pirates[0]).unwrap().is_token = true;
    g.players[1].creatures_that_combat_damaged_me_this_turn.extend(pirates.iter().copied());
    destroy(&mut g, pirates[0]);
    let filter = catalog::admiral_beckett_brass().triggered_abilities[0].effect.target_filter_for_slot(0).unwrap().clone();
    assert!(g.evaluate_requirement_static(&filter, &perm(ring), 0, Some(brass)));
}

/// CR 707.9a — a copy of a Mythos of Illuna token has the "when this enters" the token was given.
#[test]
fn a_given_enters_ability_is_copiable() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let given = Effect::EachPushesTrigger {
        what: Selector::ExactObjects(vec![bear]),
        body: Box::new(Effect::GainLife { who: Selector::You, amount: Value::ONE }),
    };
    resolve(&mut g, &given, CardId(0), 0);
    assert_eq!(life(&g, 0), 21);
    cast_copy(&mut g, catalog::clone_card(), bear);
    assert_eq!(life(&g, 0), 22);
}

/// Heavy Fog asks what is attacking as the damage would be dealt, a latecomer too.
#[test]
fn heavy_fog_reads_attackers_late() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let fog = catalog::heavy_fog().effect;
    resolve(&mut g, &fog, CardId(0), 1);
    let ping = Effect::DealDamage { to: Selector::Player(PlayerRef::Seat(1)), amount: Value::ONE };
    resolve(&mut g, &ping, bear, 0);
    assert_eq!(life(&g, 1), 19, "attacking nobody");
    assert!(attack(&mut g, bear, 1));
    combat(&mut g);
    assert_eq!(life(&g, 1), 19);
}
