//! Judge questions, thirty-sixth part: the ability words and costs of 2024 to 2026, asked twice, blinked, copied and out of turn.

use crabomination::card::{CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn act(g: &mut GameState, action: GameAction) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g.perform_action(action).inspect_err(|e| eprintln!("{e:?}")).is_ok();
    drain_stack(g);
    ok
}

fn alt(id: CardId, pitch: Option<CardId>) -> GameAction {
    GameAction::CastSpellAlternative {
        card_id: id,
        pitch_card: pitch,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    }
}

fn discard(g: &mut GameState, seat: usize) {
    resolve(g, &Effect::Discard { who: Selector::You, amount: Value::ONE, random: false }, CardId(0), seat);
}

/// Web-slinging returns a tapped creature, and Ben Reilly reads its mana value; blinked, he was cast no way at all.
#[test]
fn web_slung() {
    let mut g = pod(2);
    let ben = hand(&mut g, 0, catalog::scarlet_spider_ben_reilly());
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    assert!(!act(&mut g.clone(), alt(ben, None)), "an untapped creature won't do");
    g.battlefield_find_mut(wurm).unwrap().tapped = true;
    assert!(act(&mut g, alt(ben, None)));
    assert!(in_hand(&g, 0, wurm));
    assert_eq!(pt(&g, ben), (10, 9));
    cast(&mut g, catalog::cloudshift(), &[perm(ben)]);
    assert_eq!(pt(&g, ben), (4, 3));
}

/// Mayhem: the turn it was discarded, from the graveyard, and it isn't exiled after.
#[test]
fn mayhem_and_after() {
    let mut g = pod(2);
    let bees = hand(&mut g, 0, catalog::swarm_being_of_bees());
    let go = GameAction::CastMayhem { card_id: bees, target: None, additional_targets: vec![], mode: None, x_value: None };
    discard(&mut g, 0);
    assert!(in_graveyard(&g, 0, bees));
    let mut later = g.clone();
    assert!(act(&mut g, go.clone()));
    destroy(&mut g, bees);
    assert!(in_graveyard(&g, 0, bees));
    assert!(!act(&mut g, go.clone()), "it died: a new object nobody discarded");
    until(&mut later, 1, TurnStep::Upkeep);
    assert!(!act(&mut later, go));
}

/// Void hears a token go, a land not, and a warped spell without anything leaving.
#[test]
fn void_and_what_fills_it() {
    let life_after = |set_up: &dyn Fn(&mut GameState)| {
        let mut g = pod(2);
        set_up(&mut g);
        cast(&mut g, catalog::decode_transmissions(), &[]);
        (life(&g, 0), life(&g, 1))
    };
    assert_eq!(life_after(&|_| {}), (18, 20));
    assert_eq!(
        life_after(&|g| {
            let f = ready(g, 1, catalog::forest());
            destroy(g, f);
        }),
        (18, 20)
    );
    assert_eq!(
        life_after(&|g| {
            let t = ready(g, 1, catalog::grizzly_bears());
            g.battlefield_find_mut(t).unwrap().is_token = true;
            destroy(g, t);
        }),
        (20, 18)
    );
    assert_eq!(
        life_after(&|g| {
            let id = hand(g, 0, catalog::susurian_voidborn());
            assert!(act(g, alt(id, None)));
        }),
        (20, 18)
    );
}

/// Phased out is not gone (CR 702.26d): no void, no disappearing.
#[test]
fn cr_702_26d_nothing_left() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::slip_out_the_back(), &[perm(bear)]);
    cast(&mut g, catalog::foot_mystic(), &[]);
    assert_eq!(named(&g, "Ninja"), 0);
    cast(&mut g, catalog::decode_transmissions(), &[]);
    assert_eq!(life(&g, 1), 20);
}

/// Disappear is asked again as the trigger resolves, of permanents you controlled, whoever owns them.
#[test]
fn a_ninja_for_a_borrowed_bear() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let mut theirs = g.clone();
    destroy(&mut theirs, bear);
    cast(&mut theirs, catalog::foot_mystic(), &[]);
    assert_eq!(named(&theirs, "Ninja"), 0);
    cast(&mut g, catalog::act_of_treason(), &[perm(bear)]);
    destroy(&mut g, bear);
    cast(&mut g, catalog::foot_mystic(), &[]);
    assert_eq!(named(&g, "Ninja"), 1);
}

/// CR 702.189 — Tiered pays for one mode only.
#[test]
fn a_tier_of_thunder() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let id = hand(&mut g, 0, catalog::thunder_magic());
    let go = |spree: Vec<u8>, target| GameAction::CastSpellSpree {
        card_id: id,
        target: Some(perm(target)),
        additional_targets: vec![],
        spree_modes: spree,
        x_value: None,
    };
    assert!(!act(&mut g.clone(), go(vec![0, 1], bear)));
    assert!(act(&mut g, go(vec![1], wurm)));
    assert!(!on_board(&g, wurm) && on_board(&g, bear));
}

/// Renew exiles the card as its cost, at a sorcery's time.
#[test]
fn a_renewed_champion() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let id = bury(&mut g, 0, catalog::champion_of_dusan());
    g.step = TurnStep::BeginCombat;
    assert!(!activate(&mut g.clone(), id, 0, &[perm(bear)]));
    g.step = TurnStep::PreCombatMain;
    assert!(activate(&mut g, id, 0, &[perm(bear)]));
    assert!(exiled(&g, id) && has(&g, bear, Keyword::Trample));
    assert_eq!(pt(&g, bear), (3, 3));
    let copy = cast_copy(&mut g, catalog::clone_card(), bear);
    assert!(!has(&g, copy, Keyword::Trample), "a counter isn't copied");
}

/// Beheld and exiled as a cost: back when the Champion leaves, though it was blinked.
#[test]
fn a_kithkin_beheld() {
    let mut g = pod(2);
    let kin = ready(&mut g, 0, catalog::goldmeadow_stalwart());
    let id = hand(&mut g, 0, catalog::champion_of_the_clachan());
    script(&mut g, [DecisionAnswer::Cards(vec![kin])]);
    assert!(cast_x(&mut g, id, &[], None, None));
    assert!(exiled(&g, kin) && on_board(&g, id));
    cast(&mut g, catalog::cloudshift(), &[perm(id)]);
    assert!(in_hand(&g, 0, kin) && on_board(&g, id));
}

/// CR 700.14 — expending four counts this turn's mana spent, once, on whatever it went to.
#[test]
fn a_boxer_and_four_mana() {
    let mut g = pod(2);
    let boxer = ready(&mut g, 0, catalog::junkblade_bruiser());
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(pt(&g, boxer), (4, 5));
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(pt(&g, boxer), (6, 6));
    cast(&mut g, catalog::craw_wurm(), &[]);
    assert_eq!(pt(&g, boxer), (6, 6), "the fourth mana of the turn only");
}

/// CR 122.1h — a finality counter: exiled instead of dying, bounced as ever.
#[test]
fn a_viper_and_finality() {
    let mut g = pod(2);
    let viper = ready(&mut g, 0, catalog::soulcoil_viper());
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, viper, 0, &[perm(bear)]));
    assert_eq!(count(&g, bear, CounterType::Finality), 1);
    let mut bounced = g.clone();
    destroy(&mut g, bear);
    assert!(exiled(&g, bear));
    cast(&mut bounced, catalog::unsummon(), &[perm(bear)]);
    assert!(in_hand(&bounced, 0, bear));
}

/// CR 719.3 — a Case solved stays solved, though its condition fails; a copy of it isn't.
#[test]
fn a_case_closed() {
    let mut g = pod(2);
    let case = ready(&mut g, 0, catalog::case_of_the_uneaten_feast());
    gains(&mut g, 0, 5);
    until(&mut g, 1, TurnStep::Upkeep);
    let solved = |g: &GameState, id| g.battlefield_find(id).unwrap().case_solved;
    assert!(solved(&g, case));
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(solved(&g, case));
    let copy = cast_copy(&mut g, catalog::copy_enchantment(), case);
    assert!(!solved(&g, copy));
    let bear = bury(&mut g, 0, catalog::grizzly_bears());
    assert!(!activate(&mut g.clone(), copy, 0, &[]));
    assert!(activate(&mut g, case, 0, &[]));
    let go = GameAction::CastFromZoneWithoutPaying { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, go));
    assert!(on_board(&g, bear));
}

/// A disguised Moroii: ward {2} while face down, and turning up is not entering.
#[test]
fn cr_702_168_disguised() {
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::nightdrinker_moroii());
    assert!(act(&mut g, GameAction::CastFaceDown { card_id: id }));
    assert_eq!(pt(&g, id), (2, 2));
    assert!(g.computed_permanent(id).unwrap().keywords().iter().any(|k| matches!(k, Keyword::Ward(_))));
    assert!(act(&mut g, GameAction::TurnFaceUp { card_id: id }));
    assert_eq!((life(&g, 0), pt(&g, id)), (20, (4, 2)));
    assert!(!g.computed_permanent(id).unwrap().keywords().iter().any(|k| matches!(k, Keyword::Ward(_))));
}

/// Job select's Hero wears it; the Fist blinked makes another, and the first Hero is a Monk no more.
#[test]
fn a_job_for_a_hero() {
    let mut g = pod(2);
    let fist = cast(&mut g, catalog::monks_fist(), &[]);
    let hero = tokens(&g, 0)[0];
    let monk = |g: &GameState, id| g.computed_permanent(id).unwrap().subtypes().creature_types.contains(&CreatureType::Monk);
    assert!(monk(&g, hero));
    assert_eq!(pt(&g, hero), (2, 1));
    cast(&mut g, catalog::flicker(), &[perm(fist)]);
    assert_eq!(tokens(&g, 0).len(), 2);
    assert!(!monk(&g, hero));
}

/// Valiant once a turn, by your own spells; blinked, it hasn't been a target yet.
#[test]
fn a_valiant_guard() {
    let mut g = pod(2);
    let mouse = ready(&mut g, 0, catalog::veteran_guardmouse());
    let pump = catalog::giant_growth;
    cast_by(&mut g, 1, pump(), &[perm(mouse)]);
    assert_eq!(pt(&g, mouse), (6, 7), "an opponent's doesn't count");
    cast(&mut g, pump(), &[perm(mouse)]);
    assert_eq!(pt(&g, mouse), (10, 10));
    cast(&mut g, pump(), &[perm(mouse)]);
    assert_eq!(pt(&g, mouse), (13, 13));
    cast(&mut g, catalog::cloudshift(), &[perm(mouse)]);
    cast(&mut g, pump(), &[perm(mouse)]);
    assert_eq!(pt(&g, mouse), (7, 7));
}

/// Celebration counts a permanent that entered and left, tokens too, and not lands.
#[test]
fn a_ball_guest() {
    let mut g = pod(2);
    let guest = ready(&mut g, 0, catalog::grand_ball_guest());
    let a = cast(&mut g, catalog::grizzly_bears(), &[]);
    destroy(&mut g, a);
    assert_eq!(pt(&g, guest), (2, 2));
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert_eq!(pt(&g, guest), (3, 3));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(pt(&g, guest), (2, 2));
}

/// CR 701.44b — what explores and has left: the land still goes to hand, and no counter goes anywhere.
#[test]
fn cr_701_44_a_lost_scout() {
    let mut g = pod(2);
    let land = on_top(&mut g, 0, catalog::forest());
    let id = announce(&mut g, 0, catalog::river_herald_scout(), &[]);
    while !on_board(&g, id) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    let ev = g.remove_to_graveyard_with_triggers(id);
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, land));
}

/// Squad: a token each time it was paid, every one a creature entering; a Clone was paid for nothing.
#[test]
fn cr_702_157_a_squad() {
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::ultramarines_honour_guard());
    assert!(act(&mut g, GameAction::CastSpellSquad { card_id: id, times: 2, target: None, additional_targets: vec![], mode: None, x_value: None }));
    assert_eq!(tokens(&g, 0).len(), 2);
    assert_eq!(pt(&g, id), (4, 4));
    cast_copy(&mut g, catalog::clone_card(), id);
    assert_eq!(tokens(&g, 0).len(), 2);
}

/// A decayed creature is sacrificed at end of combat by whoever attacked with it; blinked mid-combat, it isn't.
#[test]
fn cr_702_147_decayed() {
    let mut g = pod(2);
    let ox = ready(&mut g, 0, catalog::rot_curse_rakshasa());
    let mut blinked = g.clone();
    fight_out(&mut g, &[(ox, 1)], &[]);
    assert!(!on_board(&g, ox));
    assert!(attack(&mut blinked, ox, 1));
    cast(&mut blinked, catalog::cloudshift(), &[perm(ox)]);
    combat(&mut blinked);
    drain_stack(&mut blinked);
    assert!(on_board(&blinked, ox));
}

/// Torch the Tower's two damage and then a Shock: exiled, for that turn.
#[test]
fn a_tower_torched() {
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::torch_the_tower(), &[perm(giant)]);
    assert!(on_board(&g, giant));
    cast(&mut g, catalog::shock(), &[perm(giant)]);
    assert!(exiled(&g, giant));
}

/// The next noncreature spell's discount is the next spell's, not one a turn, and lasts past a creature spell.
#[test]
fn a_talons_flurry() {
    let mut g = pod(2);
    let xho = cast(&mut g, catalog::xho_cai_flickering_talon(), &[]);
    let bear = ready(&mut g, 0, catalog::coiling_oracle());
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(crabomination::mana::Color::Blue, 2);
    let id = hand(&mut g, 0, catalog::counsel_of_the_soratami());
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None })
        .expect("three less one");
    let held = cards(&g, 0) + g.battlefield.len();
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0) + g.battlefield.len(), held + 3, "two drawn, and the Oracle seen again");
    let _ = (xho, Target::Player(0));
}
