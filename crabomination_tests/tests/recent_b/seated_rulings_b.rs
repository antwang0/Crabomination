//! Cards read against their own rulings, third round (seated cards past the first 450).

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::{GameState, drain_stack};
use crabomination::game::effects::{EffectContext, EntityRef};
use crabomination::game::types::{GameAction, StackItem, Target, TurnStep};

use super::judge_kit::*;

/// It dies, and what triggers waits on the stack.
fn kill(g: &mut GameState, id: CardId) {
    let ev = g.resolve_effect(&Effect::Destroy { what: Selector::This }, &EffectContext::for_ability(id, 0, None)).unwrap();
    g.dispatch_triggers_for_events(&ev);
}

/// An effect outside any resolution; the stack stays as it is.
fn resolve_now(g: &mut GameState, effect: &Effect, source: CardId, seat: usize) {
    g.resolve_effect(effect, &EffectContext::for_ability(source, seat, None)).unwrap();
}

/// CR 707.9b — the kicked copy's starting loyalty is 1, and a counter doubler doubles that.
#[test]
fn jace_mirror_mages_copy_starts_at_one() {
    for (doubled, want) in [(false, 1), (true, 2)] {
        let mut g = pod(2);
        if doubled {
            ready(&mut g, 0, catalog::vorinclex_monstrous_raider());
        }
        let jace = hand(&mut g, 0, catalog::jace_mirror_mage());
        flood(&mut g, 0);
        g.perform_action(GameAction::CastSpellKicked {
            card_id: jace,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        })
        .unwrap();
        drain_stack(&mut g);
        let copy = tokens(&g, 0)[0];
        assert_eq!(count(&g, copy, CounterType::Loyalty), want);
        assert_eq!(g.battlefield_find(copy).unwrap().definition.base_loyalty, 1);
    }
}

/// A replaced draw reveals nothing: the card drawn earlier this turn costs Jace no loyalty.
#[test]
fn a_replaced_draw_is_no_card_for_jace() {
    let mut g = pod(2);
    on_top(&mut g, 0, catalog::shivan_dragon());
    draws(&mut g, 0, 1);
    ready(&mut g, 0, catalog::underrealm_lich());
    let jace = walker(&mut g, 0, catalog::jace_mirror_mage(), 4);
    assert!(loyalty(&mut g, jace, 1, None));
    assert_eq!(count(&g, jace, CounterType::Loyalty), 4);
}

/// Gone before its trigger resolves, Out of Time untaps and phases nothing out; there, it counts creatures, not their gear.
#[test]
fn out_of_time_counts_creatures() {
    let etb = catalog::out_of_time().triggered_abilities[0].effect.clone();
    for gone in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        let sword = ready(&mut g, 1, catalog::bonesplitter());
        g.battlefield_find_mut(sword).unwrap().attached_to = Some(bear);
        g.battlefield_find_mut(bear).unwrap().tapped = true;
        let out = ready(&mut g, 0, catalog::out_of_time());
        if gone {
            destroy(&mut g, out);
        }
        resolve(&mut g, &etb, out, 0);
        assert_eq!(on_board(&g, bear), gone);
        if gone {
            assert!(!tapped(&g, bear));
        } else {
            assert_eq!(count(&g, out, CounterType::Time), 1);
        }
    }
}

/// CR 608.2h — what the Slagwurm blocked is as big as it last was.
#[test]
fn slagwurm_gains_a_gone_attackers_toughness() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::engulfing_slagwurm());
    let dragon = ready(&mut g, 0, catalog::hill_giant());
    assert!(attack(&mut g, dragon, 1));
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![(wurm, dragon)])).unwrap();
    kill(&mut g, dragon);
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 23);
}

/// "All other creatures with the same name": a Mutavault that isn't one now stays.
#[test]
fn sever_the_bloodline_takes_creatures() {
    let mut g = pod(2);
    let vaults: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::mutavault())).collect();
    assert!(activate(&mut g, vaults[0], 1, &[]));
    cast(&mut g, catalog::sever_the_bloodline(), &[perm(vaults[0])]);
    assert_eq!((on_board(&g, vaults[0]), on_board(&g, vaults[1])), (false, true));
}

/// A creature blinked with the trigger waiting shares its name with the one that entered.
#[test]
fn guardian_project_and_a_blink() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::guardian_project());
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    while !on_board(&g, bear) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.stack.len(), 1);
    let before = cards(&g, 0);
    announce(&mut g, 0, catalog::cloudshift(), &[perm(bear)]);
    drain_stack(&mut g);
    // The returned one draws; the first trigger finds another of its name.
    assert_eq!(cards(&g, 0), before + 1);
}

/// The draw waits for its controller to take the last counter off: an opponent's doing it does nothing, ever.
#[test]
fn divine_intervention_minds_who_removed_it() {
    let mut g = pod(2);
    let div = ready(&mut g, 0, catalog::divine_intervention());
    let had = count(&g, div, CounterType::Intervention);
    g.battlefield_find_mut(div).unwrap().remove_counters(CounterType::Intervention, had);
    let mut own = g.clone();
    upkeep(&mut g, 0);
    assert!(!g.is_game_over(), "the last one went another way");
    put(&mut own, div, CounterType::Intervention, 1);
    upkeep(&mut own, 0);
    assert!(own.is_game_over());
}

/// "For as long as this remains tapped": untapped once, Ice Floe lets go, though it is tapped again.
#[test]
fn a_tap_lock_ends_as_its_source_untaps() {
    let mut g = pod(2);
    let floe = ready(&mut g, 0, catalog::ice_floe());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let lock = Effect::TapAndUntapLock { what: Selector::ExactObjects(vec![bear]) };
    resolve(&mut g, &lock, floe, 0);
    assert!(g.battlefield_find(bear).unwrap().untap_locked_by.is_none(), "an untapped source locks nothing");
    g.battlefield_find_mut(floe).unwrap().tapped = true;
    resolve(&mut g, &lock, floe, 0);
    assert_eq!(g.battlefield_find(bear).unwrap().untap_locked_by, Some(floe));
    resolve(&mut g, &Effect::Untap { what: Selector::This, up_to: None }, floe, 0);
    g.battlefield_find_mut(floe).unwrap().tapped = true;
    assert!(g.battlefield_find(bear).unwrap().untap_locked_by.is_none());
}

/// The return waits for Portcullis to leave: gone already, it never comes.
#[test]
fn portcullis_gone_exiles_for_good() {
    let mut g = pod(2);
    let gate = ready(&mut g, 0, catalog::portcullis());
    ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 1, catalog::grizzly_bears());
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    while !on_board(&g, bear) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    destroy(&mut g, gate);
    assert!(exiled(&g, bear));
}

/// Equinox may take aim at any spell; one that destroys none of your lands isn't countered.
#[test]
fn equinox_targets_any_spell() {
    for (spell, mine, countered) in [(catalog::lightning_bolt(), false, false), (catalog::fissure(), true, true)] {
        let mut g = pod(2);
        let land = ready(&mut g, 0, catalog::plains());
        let aura = ready(&mut g, 0, catalog::equinox());
        g.battlefield_find_mut(aura).unwrap().attached_to = Some(land);
        let aim = if mine { perm(land) } else { Target::Player(0) };
        let id = announce(&mut g, 1, spell, &[aim]);
        assert!(activate_by(&mut g, 0, land, 1, &[perm(id)]));
        drain_stack(&mut g);
        assert_eq!((life(&g, 0) == 20, on_board(&g, land)), (countered, true));
    }
}

/// Nesting Grounds takes aim at a permanent with nothing on it.
#[test]
fn nesting_grounds_targets_a_bare_permanent() {
    let mut g = pod(2);
    let grounds = ready(&mut g, 0, catalog::nesting_grounds());
    let (a, b) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(activate(&mut g, grounds, 1, &[perm(a), perm(b)]));
}

/// Damage goes to the chosen creature only while it is one.
#[test]
fn gideons_sacrifice_needs_a_creature() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::wall_of_stone());
    script(&mut g, [DecisionAnswer::Cards(vec![bear])]);
    cast(&mut g, catalog::gideons_sacrifice(), &[]);
    let mut moon = g.clone();
    cast(&mut moon, catalog::imprisoned_in_the_moon(), &[perm(bear)]);
    for (mut g, want) in [(g, 20), (moon, 17)] {
        cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
        assert_eq!(life(&g, 0), want);
    }
}

/// "Spells with flash you cast": a copy of one can be countered.
#[test]
fn nightbonder_guards_no_copy() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::cunning_nightbonder());
    let mut spell = catalog::divination();
    spell.keywords.push(Keyword::Flash);
    let id = announce(&mut g, 0, spell, &[]);
    announce(&mut g, 0, catalog::twincast(), &[perm(id)]);
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    let copy = g.stack.iter().find_map(|s| match s {
        StackItem::Spell { card, .. } if card.is_token => Some(card.id),
        _ => None,
    });
    let before = cards(&g, 0);
    cast_by(&mut g, 1, catalog::counterspell(), &[perm(copy.unwrap())]);
    assert_eq!(cards(&g, 0), before + 2, "the original alone draws");
}

/// Levels are layer 7b: they beat an older "creatures are 1/1".
#[test]
fn hexdrinkers_level_is_a_later_size() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::godhead_of_awe());
    let hex = enters(&mut g, 0, catalog::hexdrinker());
    assert_eq!(pt(&g, hex), (1, 1));
    put(&mut g, hex, CounterType::Level, 3);
    assert_eq!(pt(&g, hex), (4, 4));
}

/// Flayer hears what enters from the graveyard, not what is cast from it.
#[test]
fn flayer_and_a_graveyard_cast() {
    let mut g = pod(2);
    let flayer = ready(&mut g, 0, catalog::flayer_of_the_hatebound());
    let filter = catalog::flayer_of_the_hatebound().triggered_abilities.last().unwrap().event.filter.clone().unwrap();
    let bear = enters(&mut g, 0, catalog::grizzly_bears());
    let ctx = EffectContext { trigger_source: Some(EntityRef::Permanent(bear)), ..EffectContext::for_ability(flayer, 0, None) };
    assert!(g.evaluate_predicate(&filter, &ctx));
    g.battlefield_find_mut(bear).unwrap().entered_by_cast = true;
    assert!(!g.evaluate_predicate(&filter, &ctx));
}

/// Ink-Treader's copies are its controller's, take every target along, and go only where the spell could.
#[test]
fn ink_treaders_copies() {
    let mut g = pod(2);
    let ink = ready(&mut g, 0, catalog::ink_treader_nephilim());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let shrouded = ready(&mut g, 1, catalog::silhana_ledgewalker());
    cast_by(&mut g, 1, catalog::seeds_of_strength(), &[perm(ink), perm(ink), perm(ink)]);
    assert_eq!((pt(&g, ink), pt(&g, bear), pt(&g, shrouded)), ((6, 6), (5, 5), (1, 1)));
    let mine = cards(&g, 0);
    cast_by(&mut g, 1, catalog::expedite(), &[perm(ink)]);
    assert_eq!(cards(&g, 0), mine + 1, "one copy, for the Bear, is ours");
}

/// All of a spell's targets one bear: Ivy may copy it, and the copy's are all Ivy.
#[test]
fn ivy_takes_every_target() {
    let mut g = pod(2);
    let ivy = ready(&mut g, 0, catalog::ivy_gleeful_spellthief());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::seeds_of_strength(), &[perm(bear), perm(bear), perm(bear)]);
    assert_eq!((pt(&g, ivy), pt(&g, bear)), ((5, 4), (5, 5)));
}

/// The opponent to your left may copy the Brawl though their creature is gone.
#[test]
fn barroom_brawl_is_offered_to_the_left() {
    let mut g = pod(3);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    announce(&mut g, 0, catalog::barroom_brawl(), &[perm(mine), perm(theirs)]);
    kill(&mut g, theirs);
    let ids = |g: &GameState| g.stack.iter().filter(|s| matches!(s, StackItem::Spell { card, .. } if card.is_token)).count();
    for _ in 0..3 {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(ids(&g), 1);
}

/// Forgotten Cellar casts spells from the graveyard; it plays no land.
#[test]
fn forgotten_cellar_plays_no_land() {
    let mut g = pod(2);
    let land = bury(&mut g, 0, catalog::forest());
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    let unlock = catalog::walk_in_closet_forgotten_cellar().room.unwrap();
    let body = unlock.right.triggered_abilities[0].effect.clone();
    resolve(&mut g, &body, CardId(0), 0);
    assert!(g.perform_action(GameAction::PlayLand(land)).is_err());
    assert!(g.players[0].graveyard.iter().find(|c| c.id == bolt).unwrap().may_play_until.is_some());
}

/// The cards are playable by that Shared Fate alone: gone, nobody plays them.
#[test]
fn shared_fates_cards_go_with_it() {
    let mut g = pod(2);
    let fate = ready(&mut g, 0, catalog::shared_fate());
    let bolt = on_top(&mut g, 1, catalog::lightning_bolt());
    g.draw_one(0, &mut Vec::new());
    let grant = |g: &GameState| g.exile.iter().find(|c| c.id == bolt).unwrap().may_play_until.is_some();
    assert!(grant(&g));
    destroy(&mut g, fate);
    assert!(!grant(&g));
}

/// CR 702.11 — "hexproof from black" is hexproof: Arcane Lighthouse takes it away.
#[test]
fn arcane_lighthouse_and_hexproof_from() {
    let mut g = pod(2);
    let light = ready(&mut g, 0, catalog::arcane_lighthouse());
    let knight = ready(&mut g, 1, catalog::knight_of_grace());
    assert!(!legal(&g, catalog::murder(), &[perm(knight)]));
    assert!(activate(&mut g, light, 1, &[]));
    assert!(legal(&g, catalog::murder(), &[perm(knight)]));
}

/// A token isn't a card: Abandoned Sarcophagus lets it die, and what lost cycling with it.
#[test]
fn sarcophagus_lets_tokens_die() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::abandoned_sarcophagus());
    let cycler = ready(&mut g, 0, catalog::street_wraith());
    let mut frog = g.clone();
    destroy(&mut g, cycler);
    assert!(exiled(&g, cycler));
    let strip = ready(&mut frog, 1, catalog::frogify());
    frog.battlefield_find_mut(strip).unwrap().attached_to = Some(cycler);
    kill(&mut frog, cycler);
    assert!(in_graveyard(&frog, 0, cycler));
}

/// Ugin's card is exiled face down, and the first of two Spirits to go brings it back.
#[test]
fn ugins_exile_is_face_down() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::anointed_procession());
    let card = on_top(&mut g, 0, catalog::shivan_dragon());
    let ugin = walker(&mut g, 0, catalog::ugin_the_ineffable(), 4);
    assert!(loyalty(&mut g, ugin, 0, None));
    assert!(g.exile.iter().find(|c| c.id == card).unwrap().face_down);
    let spirits = tokens(&g, 0);
    assert_eq!(spirits.len(), 2);
    destroy(&mut g, spirits[0]);
    assert!(in_hand(&g, 0, card));
    g.players[0].hand.retain(|c| c.id != card);
    destroy(&mut g, spirits[1]);
    assert!(!in_hand(&g, 0, card));
}

/// A Curse revealed by Glimpse of Tomorrow enters on a player.
#[test]
fn glimpse_of_tomorrow_places_a_curse() {
    let mut g = pod(2);
    g.players[0].library.clear();
    for _ in 0..3 {
        on_top(&mut g, 0, catalog::curse_of_opulence());
    }
    ready(&mut g, 0, catalog::island());
    resolve(&mut g, &Effect::GlimpseOfTomorrow, CardId(0), 0);
    let curses: Vec<_> = g.battlefield.iter().filter(|c| c.definition.name == "Curse of Opulence").collect();
    assert!(!curses.is_empty() && curses.iter().all(|c| c.attached_to_player == Some(1)));
}

/// Hope of Ghirapur asks for combat damage.
#[test]
fn hope_of_ghirapur_wants_combat_damage() {
    let mut g = pod(2);
    let hope = ready(&mut g, 0, catalog::hope_of_ghirapur());
    g.players[1].creatures_that_damaged_me_this_turn.push(hope);
    assert!(!activate(&mut g, hope, 0, &[Target::Player(1)]));
    g.players[1].creatures_that_combat_damaged_me_this_turn.push(hope);
    assert!(activate(&mut g, hope, 0, &[Target::Player(1)]));
}

/// "Any number of targets" is any target: no land.
#[test]
fn angel_of_salvation_guards_no_land() {
    let mut g = pod(2);
    let angel = catalog::angel_of_salvation().triggered_abilities[0].effect.clone();
    let land = ready(&mut g, 0, catalog::island());
    let filter = angel.target_filter_for_slot(0).unwrap().clone();
    assert!(!g.evaluate_requirement_static(&filter, &perm(land), 0, None));
    assert!(g.evaluate_requirement_static(&filter, &Target::Player(0), 0, None));
}

/// "That creature's power" is what it was, anthems included.
#[test]
fn ravenous_slime_counts_the_anthem() {
    let mut g = pod(2);
    let slime = ready(&mut g, 0, catalog::ravenous_slime());
    ready(&mut g, 1, catalog::glorious_anthem());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert_eq!(count(&g, slime, CounterType::PlusOnePlusOne), 3);
}

/// Exiled first, the original hears none of the copies enter; a token is copied too.
#[test]
fn fractured_identity_exiles_first() {
    let mut g = pod(3);
    let warden = ready(&mut g, 1, catalog::soul_warden());
    cast(&mut g, catalog::fractured_identity(), &[perm(warden)]);
    assert!(exiled(&g, warden));
    assert_eq!((life(&g, 1), tokens(&g, 0).len(), tokens(&g, 1).len(), tokens(&g, 2).len()), (20, 1, 0, 1));
    let token = tokens(&g, 0)[0];
    cast(&mut g, catalog::fractured_identity(), &[perm(token)]);
    assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len(), tokens(&g, 2).len()), (0, 1, 2));
}

/// The turn's first tokens were made before Moonlit Meditation came.
#[test]
fn moonlit_meditation_comes_too_late() {
    let mut g = pod(2);
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    let dragon = ready(&mut g, 0, catalog::shivan_dragon());
    let aura = ready(&mut g, 0, catalog::moonlit_meditation());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(dragon);
    script(&mut g, [yes()]);
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert_eq!(tokens(&g, 0).iter().filter(|t| name(&g, **t) == "Shivan Dragon").count(), 0);
}

/// Everyone's creatures are shuffled away before anyone's new one enters.
#[test]
fn collision_of_realms_shuffles_first() {
    let mut g = pod(2);
    for seat in 0..2 {
        g.players[seat].library.clear();
    }
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let warden = ready(&mut g, 1, catalog::soul_warden());
    cast(&mut g, catalog::collision_of_realms(), &[]);
    assert!(on_board(&g, mine) && on_board(&g, warden));
    assert!(life(&g, 1) <= 21, "it hears a Bear enter beside it at most");
}

/// A Clone that is 'Dane keeps 'Dane's ability when it changes again.
#[test]
fn a_cloned_dane_keeps_the_ability() {
    let mut g = pod(2);
    let dane = ready(&mut g, 1, catalog::the_ever_changing_dane());
    let clone = cast_copy(&mut g, catalog::clone_card(), dane);
    g.clear_sickness(clone);
    ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, clone, 0, &[]));
    let def = &g.battlefield_find(clone).unwrap().definition;
    assert_eq!((def.name, def.activated_abilities.len()), ("Grizzly Bears", 1));
}

/// One entering as a copy of a Corrupted Shapeshifter chooses for itself.
#[test]
fn a_copied_shapeshifter_chooses() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Mode(2)]);
    let first = enters(&mut g, 1, catalog::corrupted_shapeshifter());
    let was = pt(&g, first);
    script(&mut g, [DecisionAnswer::Cards(vec![first]), DecisionAnswer::Mode(0)]);
    let clone = cast(&mut g, catalog::clone_card(), &[]);
    assert_ne!(pt(&g, clone), was);
    assert_ne!(has(&g, clone, Keyword::Flying), has(&g, first, Keyword::Flying));
}

/// The Angel dead with its trigger waiting, whom it attacked still loses.
#[test]
fn angel_of_destiny_gone() {
    let mut g = pod(3);
    let angel = ready(&mut g, 0, catalog::angel_of_destiny());
    assert!(attack(&mut g, angel, 1));
    g.players[0].life = 60;
    g.step = TurnStep::End;
    g.fire_step_triggers(TurnStep::End);
    kill(&mut g, angel);
    drain_stack(&mut g);
    settle(&mut g);
    assert!(!g.players[1].is_alive() && g.players[2].is_alive());
}

/// No longer the monarch as the trigger resolves: nothing is taken, not even out of combat.
#[test]
fn garland_takes_from_the_monarch_alone() {
    let mut g = pod(3);
    let garland = ready(&mut g, 0, catalog::garland_royal_kidnapper());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let take = Effect::GainControlWhileMonarch {
        what: Selector::ExactObjects(vec![bear]),
        monarch: crabomination::effect::PlayerRef::Seat(1),
    };
    g.monarch = Some(2);
    resolve(&mut g, &take, garland, 0);
    assert!(!g.battlefield_find(bear).unwrap().summoning_sick);
    g.monarch = Some(1);
    resolve(&mut g, &take, garland, 0);
    assert_eq!(g.battlefield_find(bear).unwrap().controller, 0);
}

/// Phantom Steed's copy of what is no creature is sacrificed after combat all the same.
#[test]
fn phantom_steeds_land_goes() {
    let mut g = pod(2);
    let steed = ready(&mut g, 0, catalog::phantom_steed());
    let land = ready(&mut g, 0, catalog::mutavault());
    assert!(attack(&mut g, steed, 1));
    let copy = Effect::TokenCopyAttackingUntilEndOfCombat { source: Selector::ExactObjects(vec![land]), sacrifice: true };
    resolve(&mut g, &copy, steed, 0);
    let token = tokens(&g, 0)[0];
    assert!(tapped(&g, token));
    combat(&mut g);
    assert!(!on_board(&g, token));
}

/// CR 508.4 — a prompting seat picks what the copy attacks, and then it does (the step was dropped with the
/// question; five-seat pod with people, seed 35293 game 34).
#[test]
fn phantom_steeds_copy_goes_where_it_is_sent() {
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let steed = cast(&mut g, catalog::phantom_steed(), &[]);
    assert!(exiled(&g, bear));
    g.clear_sickness(steed);
    g.players[0].wants_ui = true;
    g.step = TurnStep::DeclareAttackers;
    let at = |attacker, seat| crabomination::game::types::Attack { attacker, target: crabomination::game::types::AttackTarget::Player(seat) };
    g.perform_action(GameAction::DeclareAttackers(vec![at(steed, 1)])).unwrap();
    while g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    g.perform_action(GameAction::SubmitDecision(DecisionAnswer::Target(Target::Player(2)))).unwrap();
    drain_stack(&mut g);
    let token = tokens(&g, 0)[0];
    assert!(tapped(&g, token) && g.computed_permanent(token).unwrap().subtypes().creature_types.contains(&crabomination::card::CreatureType::Illusion));
    let sent = g.attacking.iter().find(|a| a.attacker == token).unwrap();
    assert_eq!(sent.target, crabomination::game::types::AttackTarget::Player(2));
}

/// CR 305.7-like corner of Prototype Portal: nothing exiled, nothing to activate.
#[test]
fn prototype_portal_wants_an_imprint() {
    let mut g = pod(2);
    let portal = ready(&mut g, 0, catalog::prototype_portal());
    assert!(!activate(&mut g, portal, 0, &[]));
}

/// Danse Macabre: all are sacrificed at once, so a Blood Artist among them hears each.
#[test]
fn danse_macabre_is_one_sacrifice() {
    // A stream whose roll leaves the Artist where it is: the Dragon comes back.
    let gained = (0..40).find_map(|seed| {
        let mut g = pod(3);
        g.rng.reseed(seed);
        ready(&mut g, 0, catalog::shivan_dragon());
        let artist = ready(&mut g, 1, catalog::blood_artist());
        ready(&mut g, 2, catalog::grizzly_bears());
        cast(&mut g, catalog::danse_macabre(), &[]);
        (!on_board(&g, artist)).then(|| life(&g, 1))
    });
    assert_eq!(gained, Some(23));
}

/// "Dealt damage this way": with the damage prevented, Chandra's target just dies later.
#[test]
fn chandras_exile_wants_damage() {
    for (shielded, gone) in [(true, false), (false, true)] {
        let mut g = pod(2);
        let bear = ready(&mut g, 1, if shielded { catalog::silver_knight() } else { catalog::hill_giant() });
        let chandra = walker(&mut g, 0, catalog::chandra_awakened_inferno(), 6);
        let minus = catalog::chandra_awakened_inferno().loyalty_abilities[2].effect.clone();
        let ctx = EffectContext { targets: vec![perm(bear)], x_value: 1, ..EffectContext::for_ability(chandra, 0, None) };
        g.resolve_effect(&minus, &ctx).unwrap();
        destroy(&mut g, bear);
        assert_eq!(exiled(&g, bear), gone);
    }
}

/// A land's Aura that can't enchant the Cat stays on the land; one that can may move.
#[test]
fn ajanis_chosen_moves_what_fits() {
    for (aura, moves) in [(catalog::wild_growth(), false), (catalog::indestructibility(), true)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::ajanis_chosen());
        let land = ready(&mut g, 0, catalog::forest());
        script(&mut g, [yes()]);
        let id = cast(&mut g, aura, &[perm(land)]);
        let cat = tokens(&g, 0)[0];
        assert_eq!(g.battlefield_find(id).unwrap().attached_to, Some(if moves { cat } else { land }));
    }
}

/// CR 608.2b — a second target no longer legal is left alone: the Equipment doesn't follow a stolen creature.
#[test]
fn codsworths_target_changes_hands() {
    let mut g = pod(2);
    let cods = ready(&mut g, 0, catalog::codsworth_handy_helper());
    let sword = ready(&mut g, 0, catalog::bonesplitter());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let i = catalog::codsworth_handy_helper().activated_abilities.len() - 1;
    assert!(activate_by(&mut g, 0, cods, i, &[perm(sword), perm(bear)]));
    g.battlefield_find_mut(bear).unwrap().controller = 1;
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(sword).unwrap().attached_to, None);
}

/// CR 506.4 — taken out of combat before it dies, no attacking creature died.
#[test]
fn kardur_and_a_creature_out_of_combat() {
    for out in [false, true] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::kardur_doomscourge());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        assert!(attack(&mut g, bear, 1));
        if out {
            resolve(&mut g, &Effect::RemoveFromCombat { what: Selector::ExactObjects(vec![bear]) }, CardId(0), 1);
        }
        destroy(&mut g, bear);
        assert_eq!(life(&g, 1), if out { 20 } else { 19 });
    }
}

/// Kardur's "attacks each combat, a player other than you" is no goad, and binds what comes later.
#[test]
fn kardur_goads_nobody() {
    let mut g = pod(3);
    enters(&mut g, 0, catalog::kardur_doomscourge());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let c = g.battlefield_find(bear).unwrap();
    assert!(!g.is_goaded(c));
    g.active_player_idx = 1;
    g.step = TurnStep::DeclareAttackers;
    g.priority.player_with_priority = 1;
    let mut idle = g.clone();
    assert!(idle.perform_action(GameAction::DeclareAttackers(vec![])).is_err());
    assert!(!attack(&mut g.clone(), bear, 0));
    assert!(attack(&mut g, bear, 2));
}

/// A creature of negative power makes room for a big one, whatever the order it is named in.
#[test]
fn negative_power_makes_room() {
    for sweep in [catalog::slaughter_the_strong(), catalog::destined_confrontation()] {
        let mut g = pod(2);
        let big = ready(&mut g, 0, catalog::shivan_dragon());
        let small = ready(&mut g, 0, catalog::grizzly_bears());
        let shrink = Effect::PumpPT {
            what: Selector::ExactObjects(vec![small]),
            power: Value::Const(-3),
            toughness: Value::ZERO,
            duration: crabomination::effect::Duration::EndOfTurn,
        };
        resolve(&mut g, &shrink, CardId(0), 0);
        script(&mut g, [DecisionAnswer::Cards(vec![big, small])]);
        cast(&mut g, sweep, &[]);
        assert!(on_board(&g, big) && on_board(&g, small));
    }
}

/// CR 400.7 — a blinked creature is not the one Coffin Queen or a Pitlord had in mind.
#[test]
fn a_blink_ends_what_named_the_creature() {
    let mut g = pod(2);
    let lord = ready(&mut g, 0, catalog::tyrannical_pitlord());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.battlefield_find_mut(lord).unwrap().chosen_permanent = Some(bear);
    assert_eq!(pt(&g, bear), (5, 5));
    cast(&mut g, catalog::cloudshift(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (2, 2));
}

/// Dungeon Geists blinked or stolen lets go of what it held.
#[test]
fn dungeon_geists_lets_go() {
    let mut g = pod(2);
    let geists = ready(&mut g, 0, catalog::dungeon_geists());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let lock = Effect::TapAndLockWhileSourcePresent { what: Selector::ExactObjects(vec![bear]), while_you_control: true };
    resolve(&mut g, &lock, geists, 0);
    assert!(g.battlefield_find(bear).unwrap().untap_locked_while_present.is_some());
    let mut stolen = g.clone();
    let take = Effect::GainControl {
        what: Selector::ExactObjects(vec![geists]),
        to: None,
        duration: crabomination::effect::Duration::Permanent,
    };
    resolve(&mut stolen, &take, CardId(0), 1);
    let blink = catalog::cloudshift().effect;
    let ctx = EffectContext { targets: vec![perm(geists)], ..EffectContext::for_ability(CardId(0), 0, None) };
    g.resolve_effect(&blink, &ctx).unwrap();
    for g in [&g, &stolen] {
        assert!(g.battlefield_find(bear).unwrap().untap_locked_while_present.is_none());
    }
}

/// One that dies in the end step, the return gone off, comes back at the next.
#[test]
fn cosmic_intervention_late() {
    let mut g = pod(2);
    cast(&mut g, catalog::cosmic_intervention(), &[]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    end_step(&mut g, 0);
    destroy(&mut g, bear);
    assert!(exiled(&g, bear));
    end_step(&mut g, 1);
    assert!(on_board(&g, bear));
}

/// Benthic Anomaly's token is an Eldrazi creature and nothing else.
#[test]
fn benthic_anomalys_token() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::ornithopter());
    cast(&mut g, catalog::benthic_anomaly(), &[]);
    let token = tokens(&g, 0)[0];
    let cp = g.computed_permanent(token).unwrap();
    assert_eq!(cp.card_types().as_slice(), [crabomination::card::CardType::Creature]);
    assert_eq!(cp.subtypes().creature_types, [crabomination::card::CreatureType::Eldrazi]);
}

/// The blocker gone, what it blocked still doesn't untap.
#[test]
fn shield_of_the_righteous_after_the_blocker() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let shield = ready(&mut g, 1, catalog::shield_of_the_righteous());
    g.battlefield_find_mut(shield).unwrap().attached_to = Some(bear);
    let giant = ready(&mut g, 0, catalog::hill_giant());
    assert!(attack(&mut g, giant, 1));
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::DeclareBlockers(vec![(bear, giant)])).unwrap();
    kill(&mut g, bear);
    drain_stack(&mut g);
    assert!(g.battlefield_find(giant).unwrap().skip_next_untap);
}

/// What an effect foretold, nobody did.
#[test]
fn dream_devourer_and_an_effects_foretelling() {
    let mut g = pod(2);
    let dev = ready(&mut g, 0, catalog::dream_devourer());
    let filter = catalog::dream_devourer().triggered_abilities[0].event.filter.clone().unwrap();
    let bolt = g.add_card_to_exile(0, catalog::lightning_bolt());
    g.exile.iter_mut().find(|c| c.id == bolt).unwrap().face_down = true;
    g.foretold_this_turn.insert(bolt);
    let ctx = EffectContext { trigger_source: Some(EntityRef::Card(bolt)), ..EffectContext::for_ability(dev, 0, None) };
    assert!(g.evaluate_predicate(&filter, &ctx));
    let valkyrie = ready(&mut g, 0, catalog::ethereal_valkyrie());
    g.exile.iter_mut().find(|c| c.id == bolt).unwrap().exiled_with = Some(valkyrie);
    assert!(!g.evaluate_predicate(&filter, &ctx));
}

/// Mizzium Meddler takes a spell's second target when the first can't be it.
#[test]
fn mizzium_meddler_takes_the_creature_slot() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let spell = announce(&mut g, 0, catalog::prey_upon(), &[perm(mine), perm(theirs)]);
    let meddler = ready(&mut g, 1, catalog::mizzium_meddler());
    resolve_now(&mut g, &Effect::RedirectSpellTargetToSelf { what: Selector::ExactObjects(vec![spell]) }, meddler, 1);
    let aims = g.stack.iter().find_map(|s| match s {
        StackItem::Spell { target, additional_targets, .. } => Some((target.clone(), additional_targets.clone())),
        _ => None,
    });
    assert_eq!(aims, Some((Some(perm(mine)), vec![perm(meddler)])));
}
