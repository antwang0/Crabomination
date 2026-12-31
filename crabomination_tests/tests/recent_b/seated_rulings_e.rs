//! Cards read against their own rulings, fifth round.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Duration, Effect, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

/// CR 601.2c — one target, and exactly one more for each kick.
#[test]
fn a_kicked_comet_storm_wants_its_second_target() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let id = hand(&mut g, 0, catalog::comet_storm());
    flood(&mut g, 0);
    let kicked = |g: &mut GameState, more: Vec<Target>| {
        g.perform_action(GameAction::CastSpellMultikicked {
            card_id: id,
            times: 1,
            target: Some(perm(bear)),
            additional_targets: more,
            mode: None,
            x_value: Some(2),
        })
        .is_ok()
    };
    assert!(!kicked(&mut g, vec![]));
    assert!(kicked(&mut g, vec![Target::Player(1)]));
    drain_stack(&mut g);
    assert_eq!((on_board(&g, bear), life(&g, 1)), (false, 18));
}

/// "Target player shuffles up to three target cards from their graveyard into their library."
#[test]
fn gaeas_blessing_and_krosan_reclamation_target_a_player() {
    for def in [catalog::gaeas_blessing(), catalog::krosan_reclamation()] {
        let mut g = pod(2);
        let theirs = bury(&mut g, 1, catalog::grizzly_bears());
        let mine = bury(&mut g, 0, catalog::grizzly_bears());
        assert!(!legal(&g, def.clone(), &[Target::Player(1), perm(mine)]), "{}", def.name);
        cast(&mut g, def.clone(), &[Target::Player(1), perm(theirs)]);
        assert!(!in_graveyard(&g, 1, theirs) && in_graveyard(&g, 0, mine), "{}", def.name);
    }
}

fn all_types(g: &mut GameState, id: CardId) {
    resolve(g, &Effect::GainAllCreatureTypes { what: Selector::This, duration: Duration::EndOfTurn }, id, 0);
}

/// "Skeletons you control and other Zombies you control": made a Skeleton, the Baron counts himself.
#[test]
fn death_baron_the_skeleton() {
    let mut g = pod(2);
    let baron = ready(&mut g, 0, catalog::death_baron());
    assert_eq!(pt(&g, baron), (2, 2));
    all_types(&mut g, baron);
    assert_eq!(pt(&g, baron), (3, 3));
}

/// CR 702.62a — the last time counter off, whatever took it, casts the card; one targeted gains them too.
#[test]
fn timebender_reaches_a_suspended_card() {
    let start = || {
        let mut g = pod(2);
        let id = hand(&mut g, 0, catalog::rift_bolt());
        flood(&mut g, 0);
        g.perform_action(GameAction::Suspend { card_id: id }).unwrap();
        let ticks = g.exile.iter().find(|c| c.id == id).unwrap().counter_count(CounterType::Time);
        assert_eq!(ticks, 1);
        (g, id)
    };
    let (mut g, id) = start();
    let off = Effect::RemoveCounter { what: Selector::Target(0), kind: CounterType::Time, amount: Value::Const(2) };
    g.decider = Box::new(crabomination::decision::ScriptedDecider::new([yes(), DecisionAnswer::Target(Target::Player(1))]));
    let mut ctx = crabomination::game::effects::EffectContext::for_ability(CardId(0), 0, None);
    ctx.targets = vec![perm(id)];
    let ev = g.resolve_effect(&off, &ctx).unwrap();
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert!(!exiled(&g, id), "cast");
    let (mut g, id) = start();
    let on = Effect::AddCounter { what: Selector::Target(0), kind: CounterType::Time, amount: Value::Const(2) };
    g.resolve_effect(&on, &ctx_at(id)).unwrap();
    assert_eq!(g.exile.iter().find(|c| c.id == id).unwrap().counter_count(CounterType::Time), 3);
}

fn ctx_at(id: CardId) -> crabomination::game::effects::EffectContext {
    let mut ctx = crabomination::game::effects::EffectContext::for_ability(CardId(0), 0, None);
    ctx.targets = vec![perm(id)];
    ctx
}

/// CR 122.1b — "remove a counter" takes a keyword counter too.
#[test]
fn a_keyword_counter_is_a_counter() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let fly = Effect::AddKeywordCounter { what: Selector::This, keyword: Keyword::Flying, amount: Value::ONE };
    resolve(&mut g, &fly, bear, 1);
    assert!(flying(&g, bear));
    resolve(&mut g, &Effect::RemoveAnyCounter { what: Selector::This }, bear, 0);
    assert!(!flying(&g, bear));
}

/// Intuition's three cards may share a name; Burning-Rune Demon finds two or nothing.
#[test]
fn how_many_a_split_search_finds() {
    let mut g = pod(2);
    let same: Vec<CardId> = (0..3).map(|_| on_top(&mut g, 0, catalog::grizzly_bears())).collect();
    script(&mut g, [DecisionAnswer::Cards(same.clone()), DecisionAnswer::Cards(vec![same[0]])]);
    cast(&mut g, catalog::intuition(), &[Target::Player(1)]);
    let at = |g: &GameState, id| (in_hand(g, 0, id), in_graveyard(g, 0, id));
    assert_eq!(same.iter().map(|&id| at(&g, id)).collect::<Vec<_>>(), [(true, false), (false, true), (false, true)]);

    let mut g = pod(2);
    let lone = on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![lone])]);
    enters(&mut g, 0, catalog::burning_rune_demon());
    assert!(!in_hand(&g, 0, lone) && !in_graveyard(&g, 0, lone));
}

/// CR 604.3 — "is also a Cleric, Rogue, Warrior, and Wizard" in every zone.
#[test]
fn the_whole_party_in_the_graveyard() {
    for def in [catalog::tajuru_paragon(), catalog::burakos_party_leader()] {
        let kinds = &def.subtypes.creature_types;
        for t in [CreatureType::Cleric, CreatureType::Rogue, CreatureType::Warrior, CreatureType::Wizard] {
            assert!(kinds.contains(&t), "{}", def.name);
        }
    }
}

/// "The first time" is spent as it triggers: countered, the Cheerleader's survival is gone for good.
#[test]
fn acrobatic_cheerleader_triggers_once_ever() {
    let mut g = pod(2);
    let cheer = ready(&mut g, 0, catalog::acrobatic_cheerleader());
    g.battlefield_find_mut(cheer).unwrap().tapped = true;
    g.active_player_idx = 0;
    g.step = TurnStep::PostCombatMain;
    g.fire_step_triggers(TurnStep::PostCombatMain);
    assert_eq!(g.stack.len(), 1);
    g.stack.clear();
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    g.battlefield_find_mut(cheer).unwrap().tapped = true;
    begin(&mut g, 0, TurnStep::PostCombatMain);
    assert!(!flying(&g, cheer));
}

/// CR 509.3c — "becomes blocked" by an effect is heard.
#[test]
fn an_effect_makes_a_creature_become_blocked() {
    let mut g = pod(2);
    let brute = ready(&mut g, 0, catalog::berserk_murlodont());
    assert!(attack(&mut g, brute, 1));
    resolve(&mut g, &Effect::BecomeBlocked { what: Selector::This }, brute, 1);
    assert!(g.attacker_is_blocked(brute));
}

/// Hive of the Eye Tyrant: a Beholder, whose attack trigger each activation gives.
#[test]
fn hive_of_the_eye_tyrant_twice() {
    let mut g = pod(2);
    let hive = ready(&mut g, 0, catalog::hive_of_the_eye_tyrant());
    for _ in 0..2 {
        assert!(activate(&mut g, hive, 1, &[]));
    }
    assert!(g.computed_permanent(hive).unwrap().subtypes().creature_types.contains(&CreatureType::Beholder));
    let dead: Vec<CardId> = (0..2).map(|_| bury(&mut g, 1, catalog::grizzly_bears())).collect();
    assert!(attack(&mut g, hive, 1));
    assert!(dead.iter().all(|&id| exiled(&g, id)));
}

/// Glarb: an {X} card on top is castable for an X that makes it cost four or more.
#[test]
fn glarb_and_an_x_spell() {
    for (x, ok) in [(1, false), (3, true)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::glarb_calamitys_augur());
        let hydra = on_top(&mut g, 0, catalog::primordial_hydra());
        assert!(g.library_top_playable(0, hydra));
        assert_eq!(cast_x(&mut g, hydra, &[], Some(x), None), ok, "{x}");
    }
}

/// CR 303.4f — an Aura Matter Reshaper deploys enters attached.
#[test]
fn matter_reshaper_deploys_an_aura() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let reshaper = ready(&mut g, 0, catalog::matter_reshaper());
    let aura = on_top(&mut g, 0, catalog::rancor());
    script(&mut g, [yes()]);
    destroy(&mut g, reshaper);
    assert_eq!(g.battlefield_find(aura).and_then(|c| c.attached_to), Some(bear));
}

/// A card tutored into the graveyard came "from your library".
#[test]
fn narcomoeba_entombed() {
    let mut g = pod(2);
    let moeba = on_top(&mut g, 0, catalog::narcomoeba());
    script(&mut g, [DecisionAnswer::Search(Some(moeba)), yes()]);
    cast(&mut g, catalog::entomb(), &[]);
    assert!(on_board(&g, moeba));
}

/// Bronze Bombshell burns whoever sacrificed it, and nobody if it was gone.
#[test]
fn bronze_bombshell_gone_first() {
    let mut g = pod(2);
    let bomb = ready(&mut g, 1, catalog::bronze_bombshell());
    g.battlefield_find_mut(bomb).unwrap().controller = 0;
    let ev = g.check_state_based_actions();
    g.dispatch_triggers_for_events(&ev);
    assert_eq!(g.stack.len(), 1);
    super::cmdr_kit::destroy(&mut g, bomb);
    assert_eq!(life(&g, 0), 20);
}

/// Sokrates with "damage can't be prevented": dealt, and both draw.
#[test]
fn relentless_dead_targets_as_it_dies() {
    let mut g = pod(2);
    let dead = ready(&mut g, 0, catalog::relentless_dead());
    let other = bury(&mut g, 0, catalog::walking_corpse());
    flood(&mut g, 0);
    script(&mut g, [yes(), DecisionAnswer::Bool(false)]);
    destroy(&mut g, dead);
    assert!(on_board(&g, other));
}

/// CR 614.1c — "it becomes day as this creature enters" is no trigger.
#[test]
fn it_is_day_as_they_enter() {
    for def in [
        catalog::vadrik_astral_archmage(),
        catalog::component_collector(),
        catalog::firmament_sage(),
        catalog::obsessive_astronomer(),
        catalog::sunrise_cavalier(),
        catalog::celestus_sanctifier(),
    ] {
        assert!(def.as_enters_effect.is_some(), "{}", def.name);
        assert!(def.triggered_abilities.iter().all(|t| t.event.scope != crabomination::effect::EventScope::SelfSource), "{}", def.name);
    }
}

/// "Put all …": a person leaves none behind.
#[test]
fn goblin_ringleader_takes_them_all() {
    let mut g = pod(2);
    g.players[0].wants_ui = true;
    let goblins: Vec<CardId> = (0..2).map(|_| on_top(&mut g, 0, catalog::raging_goblin())).collect();
    enters(&mut g, 0, catalog::goblin_ringleader());
    assert!(g.pending_decision.is_none() && goblins.iter().all(|&id| in_hand(&g, 0, id)));
}

/// CR 603.10a — "whenever you sacrifice a permanent" sees itself go; "leave without dying" itself bounced;
/// "this creature or another creature or artifact you control" itself die.
#[test]
fn they_see_their_own_leaving() {
    let mut g = pod(2);
    let egotist = ready(&mut g, 0, catalog::popular_egotist());
    resolve(&mut g, &Effect::SacrificePermanent { what: Selector::This }, egotist, 0);
    assert!(!on_board(&g, egotist));
    assert_eq!(life(&g, 1), 19, "Popular Egotist");
    let mut g = pod(2);
    let salvagers = ready(&mut g, 0, catalog::al_bhed_salvagers());
    destroy(&mut g, salvagers);
    assert_eq!(life(&g, 1), 19, "Al Bhed Salvagers");
    let mut g = pod(2);
    let aang = ready(&mut g, 0, catalog::aang_airbending_master());
    let bounce = Effect::Move {
        what: Selector::This,
        to: crabomination::effect::ZoneDest::Hand(crabomination::effect::PlayerRef::OwnerOfMoved),
    };
    resolve(&mut g, &bounce, aang, 0);
    assert_eq!(g.players[0].experience, 1, "Aang");
}

/// Damage dealt together is one event: three blockers, one counter.
#[test]
fn undergrowth_champion_sheds_one() {
    let mut g = pod(2);
    let champ = ready(&mut g, 0, catalog::undergrowth_champion());
    plus(&mut g, champ, 3);
    let gang: Vec<_> = (0..3).map(|_| (ready(&mut g, 1, catalog::grizzly_bears()), champ)).collect();
    fight_out(&mut g, &[(champ, 1)], &gang);
    assert_eq!(count(&g, champ, CounterType::PlusOnePlusOne), 2);
}

/// "Exactly two … on the battlefield": the third is another player's, and the pair is no pair.
#[test]
fn three_brothers_yamazaki() {
    let mut g = pod(2);
    let pair: Vec<CardId> = (0..2).map(|_| ready(&mut g, 0, catalog::brothers_yamazaki())).collect();
    settle(&mut g);
    assert!(pair.iter().all(|&id| on_board(&g, id)));
    ready(&mut g, 1, catalog::brothers_yamazaki());
    settle(&mut g);
    assert_eq!(pair.iter().filter(|&&id| on_board(&g, id)).count(), 1);
}

/// The Cube's mana has no strings: restricted {U} comes back free to spend.
#[test]
fn doubling_cube_copies_no_restriction() {
    use crabomination::mana::{Color, ManaPool, SpendRestriction};
    let mut pool = ManaPool::default();
    pool.add_restricted(Color::Blue, 3, SpendRestriction::CreatureAbilitiesOnly);
    pool.add_colorless(1);
    pool.double_all();
    assert_eq!((pool.amount(Color::Blue), pool.colorless_amount()), (3, 2));
}

/// Dovescape's Birds come for a spell already countered.
#[test]
fn two_dovescapes_two_flocks() {
    let mut g = pod(2);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::dovescape());
    }
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!(named(&g, "Bird"), 6);
}

/// Valgavoth takes a card you didn't control; one you did goes to its owner's graveyard.
#[test]
fn valgavoth_lets_go_of_what_you_controlled() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::valgavoth_terror_eater());
    let (theirs, taken) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears()));
    g.battlefield_find_mut(taken).unwrap().controller = 0;
    destroy(&mut g, theirs);
    destroy(&mut g, taken);
    assert_eq!((exiled(&g, theirs), in_graveyard(&g, 1, taken)), (true, true));
}

/// CR 611.3a — Intet's card is playable while Intet is there, and not in response to a leave trigger.
#[test]
fn intet_gone_the_card_stays() {
    let play = |keep: bool| {
        let mut g = pod(2);
        let intet = ready(&mut g, 0, catalog::intet_the_dreamer());
        let card = on_top(&mut g, 0, catalog::grizzly_bears());
        let hit = catalog::intet_the_dreamer().triggered_abilities[0].effect.clone();
        flood(&mut g, 0);
        script(&mut g, [yes()]);
        if !keep {
            super::cmdr_kit::destroy(&mut g, intet);
        }
        resolve(&mut g, &hit, intet, 0);
        g.exile.iter().find(|c| c.id == card).is_some_and(|c| c.may_play_until.is_some())
    };
    assert_eq!((play(true), play(false)), (true, false));
}

/// "Whenever … becomes the target of a spell": once, however many of its slots name it.
#[test]
fn ward_asks_once_a_spell() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::unsettled_mariner());
    let both = ready(&mut g, 1, catalog::ornithopter());
    let (land, aura) = (ready(&mut g, 0, catalog::forest()), ready(&mut g, 0, catalog::propaganda()));
    announce(&mut g, 0, catalog::decimate(), &[perm(both), perm(both), perm(aura), perm(land)]);
    assert_eq!(g.stack.len(), 2);
}
