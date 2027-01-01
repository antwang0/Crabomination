//! Comprehensive Rules subrules no test had named, continued: when combat's spells may be cast, who is attacked,
//! what a blocker is, and what an ability remembers.

use super::judge_kit::*;
use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

const PLUS: CounterType = CounterType::PlusOnePlusOne;

fn face(n: usize) -> Target {
    Target::Player(n)
}

fn block_by(g: &mut GameState, seat: usize, pairs: &[(CardId, CardId)]) -> bool {
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = seat;
    let ok = g.perform_action(GameAction::DeclareBlockers(pairs.to_vec())).is_ok();
    drain_stack(g);
    ok
}

/// CR 506.8c — "only during combat before blockers" is any combat of the turn.
#[test]
fn cr_506_8c_a_second_panic() {
    let mut g = pod(2);
    let (bear, foe) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears()));
    assert!(!may_cast(&g, 0, catalog::panic(), &[perm(foe)]), "not before combat");
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert!(!may_cast(&g, 0, catalog::panic(), &[perm(foe)]), "nor after it");
    cast(&mut g, catalog::relentless_assault(), &[]);
    until(&mut g, 0, TurnStep::BeginCombat);
    assert!(may_cast(&g, 0, catalog::panic(), &[perm(foe)]));
}

/// CR 506.8d, 506.8g — "only before attackers are declared" is the turn's first combat, for an ability too.
#[test]
fn cr_506_8d_norritt_has_one_chance() {
    let mut g = pod(2);
    let imp = ready(&mut g, 1, catalog::norritt());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate_by(&mut g.clone(), 1, imp, 1, &[perm(bear)]));
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert!(!activate_by(&mut g.clone(), 1, imp, 1, &[perm(bear)]), "the second main phase");
    cast(&mut g, catalog::relentless_assault(), &[]);
    until(&mut g, 0, TurnStep::BeginCombat);
    assert!(!activate_by(&mut g, 1, imp, 1, &[perm(bear)]), "nor before a second combat");
}

/// CR 506.8e — "only before the combat damage step" of a combat with no attackers ends with the declare attackers step.
#[test]
fn cr_506_8e_nobody_goes_berserk_late() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(may_cast(&g, 0, catalog::berserk(), &[perm(bear)]));
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert!(!may_cast(&g, 0, catalog::berserk(), &[perm(bear)]));
}

/// CR 506.3e — what would block an attacker of somebody else enters and blocks nothing.
#[test]
fn cr_506_3e_foliage_for_another() {
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1));
    assert!(block_by(&mut g, 1, &[]));
    assert!(!may_cast(&g, 2, catalog::flash_foliage(), &[perm(bear)]), "it isn't attacking seat 2");
    assert!(may_cast(&g, 1, catalog::flash_foliage(), &[perm(bear)]));
}

/// CR 508.3b — "whenever enchanted player is attacked" is once, however many attack, and not for one put there attacking.
#[test]
fn cr_508_3b_attacked_once() {
    let mut g = pod(3);
    cast(&mut g, catalog::curse_of_opulence(), &[face(1)]);
    settle(&mut g);
    let herd: Vec<_> = (0..3).map(|_| (ready(&mut g, 0, catalog::grizzly_bears()), 1)).collect();
    assert!(attack_all(&mut g, &herd));
    settle(&mut g);
    assert_eq!(tokens(&g, 0).len(), 1);

    let mut g = pod(3);
    cast(&mut g, catalog::curse_of_opulence(), &[face(1)]);
    settle(&mut g);
    let boar = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, boar, 2));
    settle(&mut g);
    assert_eq!(tokens(&g, 0).len(), 0, "another player");
}

/// CR 508.3e — "whenever a player attacks another player" isn't their planeswalker.
#[test]
fn cr_508_3e_a_walker_is_not_a_player() {
    use crabomination::game::types::AttackTarget;
    for at_walker in [false, true] {
        let mut g = pod(3);
        ready(&mut g, 0, catalog::breena_the_demagogue());
        gains(&mut g, 2, 5);
        let jace = walker(&mut g, 2, catalog::jace_beleren(), 3);
        let bear = ready(&mut g, 1, catalog::grizzly_bears());
        g.active_player_idx = 1;
        let at = if at_walker { AttackTarget::Planeswalker(jace) } else { AttackTarget::Player(2) };
        let had = cards(&g, 1);
        assert!(swing_at(&mut g, bear, at));
        settle(&mut g);
        assert_eq!(cards(&g, 1) - had, usize::from(!at_walker));
    }
}

/// CR 508.3f, 509.3g — one put onto the battlefield attacking "attacks and isn't blocked" all the same.
#[test]
fn cr_508_3f_a_stalker_rides_in() {
    let mut g = pod(2);
    let boar = ready(&mut g, 0, catalog::ilharg_the_raze_boar());
    let stalker = hand(&mut g, 0, catalog::abyssal_nightstalker());
    for _ in 0..2 {
        hand(&mut g, 1, catalog::grizzly_bears());
    }
    script(&mut g, [DecisionAnswer::Cards(vec![stalker])]);
    assert!(attack(&mut g, boar, 1));
    settle(&mut g);
    assert!(on_board(&g, stalker), "{}", asked(&g));
    until(&mut g, 0, TurnStep::CombatDamage);
    settle(&mut g);
    assert_eq!(cards(&g, 1), 1);
}

/// CR 508.5a — each attacker's defending player is its own.
#[test]
fn cr_508_5a_two_crushers_two_tables() {
    let mut g = pod(3);
    let herd = [1, 2].map(|seat| (ready(&mut g, 0, catalog::ulamogs_crusher()), seat));
    for seat in [1, 2] {
        for _ in 0..3 {
            ready(&mut g, seat, catalog::mind_stone());
        }
    }
    assert!(attack_all(&mut g, &herd));
    settle(&mut g);
    for seat in [1, 2] {
        assert_eq!(g.battlefield.iter().filter(|c| c.controller == seat).count(), 1);
    }
}

/// CR 508.7b — whom a creature is made to attack isn't a declaration: no tax, no limit.
#[test]
fn cr_508_7b_through_the_portal_untaxed() {
    use crabomination::game::types::AttackTarget;
    let mut g = pod(3);
    ready(&mut g, 2, catalog::propaganda());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    assert!(attack(&mut g, bear, 0));
    script(&mut g, [DecisionAnswer::Target(perm(bear)), yes(), DecisionAnswer::Target(face(2))]);
    enters(&mut g, 0, catalog::portal_mage());
    let now = g.attacking().iter().find(|a| a.attacker == bear).map(|a| a.target);
    assert_eq!(now, Some(AttackTarget::Player(2)), "{}", asked(&g));
}

/// CR 508.1j — part of a tax buys no part of the attack.
#[test]
fn cr_508_1j_no_partial_payment() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::propaganda());
    let herd: Vec<_> = (0..3).map(|_| (ready(&mut g, 0, catalog::grizzly_bears()), 1)).collect();
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add_colorless(4);
    assert!(!attack_all(&mut g, &herd));
    assert_eq!((g.attacking().len(), g.players[0].mana_pool.total()), (0, 4));
    assert!(herd.iter().all(|&(id, _)| !tapped(&g, id)));
}

/// CR 508.1i — lands are tapped for the tax as attackers are declared.
#[test]
fn cr_508_1i_lands_for_propaganda() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::propaganda());
    let lands = [0; 2].map(|_| ready(&mut g, 0, catalog::forest()));
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(attack(&mut g, bear, 1));
    assert!(lands.iter().all(|&l| tapped(&g, l)) && tapped(&g, bear));
}

/// CR 509.1f — blocking has its tax too: each blocker, or none.
#[test]
fn cr_509_1f_a_cadence_for_blockers() {
    for (mana, ok) in [(3, false), (4, true)] {
        let mut g = pod(2);
        let bears = [0; 2].map(|_| ready(&mut g, 0, catalog::grizzly_bears()));
        let walls = [0; 2].map(|_| ready(&mut g, 1, catalog::grizzly_bears()));
        let drum = ready(&mut g, 0, catalog::war_cadence());
        assert!(activate_x(&mut g, drum, 0, &[], Some(2), None));
        assert!(attack_all(&mut g, &[(bears[0], 1), (bears[1], 1)]));
        g.players[1].mana_pool.empty();
        g.players[1].mana_pool.add_colorless(mana);
        assert_eq!(block_by(&mut g, 1, &[(walls[0], bears[0]), (walls[1], bears[1])]), ok);
    }
}

/// CR 509.3e — "becomes blocked by two or more creatures".
#[test]
fn cr_509_3e_two_in_the_way() {
    for n in [1, 2] {
        let mut g = pod(3);
        ready(&mut g, 2, catalog::seifer_balamb_rival());
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let walls: Vec<_> = (0..n).map(|_| ready(&mut g, 1, catalog::craw_wurm())).collect();
        assert!(attack(&mut g, bear, 1));
        let pairs: Vec<_> = walls.iter().map(|&w| (w, bear)).collect();
        assert!(block(&mut g, &pairs));
        settle(&mut g);
        assert_eq!(has(&g, bear, Keyword::Deathtouch), n == 2);
    }
}

/// CR 509.3f — a creature that turns black once it's blocked wasn't a black creature being blocked.
#[test]
fn cr_509_3f_black_as_it_is_blocked() {
    use crabomination::effect::Duration;
    for before in [false, true] {
        let mut g = pod(2);
        ready(&mut g, 1, catalog::righteous_indignation());
        let (bear, wall) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 1, catalog::grizzly_bears()));
        let darken = Effect::BecomeColor { what: Selector::This, colors: vec![Color::Black], duration: Duration::EndOfTurn, additive: false };
        if before {
            resolve(&mut g, &darken, bear, 0);
        }
        assert!(attack(&mut g, bear, 1) && block(&mut g, &[(wall, bear)]));
        resolve(&mut g, &darken, bear, 0);
        assert_eq!(pt(&g, wall), if before { (3, 3) } else { (2, 2) });
    }
}

/// CR 509.4b — a creature put there blocking needn't be able to block.
#[test]
fn cr_509_4b_a_feeder_dropped_in() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let slime = ready(&mut g, 1, catalog::aetherplasm());
    let feeder = hand(&mut g, 1, catalog::carrion_feeder());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![feeder])]);
    assert!(attack(&mut g, bear, 1) && block(&mut g, &[(slime, bear)]));
    settle(&mut g);
    assert!(in_hand(&g, 1, slime) && on_board(&g, feeder), "{}", asked(&g));
    let was = life(&g, 1);
    combat(&mut g);
    assert!(life(&g, 1) == was && !on_board(&g, feeder) && on_board(&g, bear));
}

/// CR 500.5a — "until end of combat" lasts through the end of combat step.
#[test]
fn cr_500_5a_a_dwellers_last_step() {
    let mut g = pod(2);
    let zombie = ready(&mut g, 0, catalog::murk_dwellers());
    assert!(attack(&mut g, zombie, 1));
    until(&mut g, 0, TurnStep::CombatDamage);
    settle(&mut g);
    until(&mut g, 0, TurnStep::EndCombat);
    assert_eq!(pt(&g, zombie), (4, 2));
    until(&mut g, 0, TurnStep::PostCombatMain);
    assert_eq!(pt(&g, zombie), (2, 2));
}

/// CR 601.3d — flash that hangs on a condition.
#[test]
fn cr_601_3d_a_grip_for_the_ferocious() {
    for big in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, if big { catalog::craw_wurm() } else { catalog::grizzly_bears() });
        g.active_player_idx = 1;
        assert_eq!(may_cast(&g, 0, catalog::dragon_grip(), &[perm(bear)]), big);
    }
}

/// CR 601.7a, 700.2e — the spell's controller says which opponent chooses its mode.
#[test]
fn cr_601_7a_lat_nams_librarian() {
    let mut g = pod(3);
    cast(&mut g, catalog::library_of_lat_nam(), &[]);
    settle(&mut g);
    let now = cards(&g, 0);
    until(&mut g, 1, TurnStep::Upkeep);
    settle(&mut g);
    assert!((now == 1) ^ (cards(&g, 0) == 3), "{now} {}", cards(&g, 0));
}

/// CR 602.1e, 609.4b — blue mana is mana of any color for a cost that isn't printed on it.
#[test]
fn cr_602_1e_quicksilver_breath() {
    let mut g = pod(2);
    let ooze = ready(&mut g, 0, catalog::quicksilver_elemental());
    let dragon = ready(&mut g, 1, catalog::shivan_dragon());
    assert!(activate(&mut g, ooze, 0, &[perm(dragon)]));
    let was = pt(&g, ooze);
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.priority.player_with_priority = 0;
    let breathe = |i| GameAction::ActivateAbility { card_id: ooze, ability_index: i, target: None, additional_targets: vec![], x_value: None, mode: None };
    let ok = (1..3).any(|i| g.perform_action(breathe(i)).is_ok());
    drain_stack(&mut g);
    assert!(ok && pt(&g, ooze) == (was.0 + 1, was.1));
}

/// CR 603.6b — what a permanent is made into it is as it enters: an artifact under a Lattice, a blank under Humility.
#[test]
fn cr_603_6b_never_what_it_was() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mycosynth_lattice());
    ready(&mut g, 0, catalog::reckless_fireweaver());
    let was = life(&g, 1);
    enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(was - life(&g, 1), 1);

    let mut g = pod(2);
    ready(&mut g, 0, catalog::humility());
    let was = cards(&g, 0);
    enters(&mut g, 0, catalog::mulldrifter());
    assert_eq!(cards(&g, 0), was);

    // A Blood Moon's Karoo is a Mountain before its trigger could look.
    let mut g = pod(2);
    ready(&mut g, 1, catalog::blood_moon());
    let forest = ready(&mut g, 0, catalog::forest());
    enters(&mut g, 0, catalog::gruul_turf());
    assert!(on_board(&g, forest));
}

/// CR 603.12a — "when you pay this cost one or more times" is one trigger.
#[test]
fn cr_603_12a_an_adversary_pays_twice() {
    let mut g = pod(2);
    script(&mut g, [yes(), yes()]);
    flood(&mut g, 0);
    let wolf = enters(&mut g, 0, catalog::tainted_adversary());
    assert_eq!((count(&g, wolf, PLUS), tokens(&g, 0).len()), (2, 4), "{}", asked(&g));
}

/// CR 607.2c — "created with Tetravus" is this Tetravus.
#[test]
fn cr_607_2c_whose_tetravites() {
    let mut g = pod(2);
    let a = enters(&mut g, 0, catalog::tetravus());
    let b = enters(&mut g, 0, catalog::tetravus());
    assert_eq!((count(&g, a, PLUS), count(&g, b, PLUS)), (3, 3));
    script(&mut g, [DecisionAnswer::Amount(2), DecisionAnswer::Amount(0), DecisionAnswer::Amount(0), DecisionAnswer::Amount(0)]);
    upkeep(&mut g, 0);
    settle(&mut g);
    let all = count(&g, a, PLUS) + count(&g, b, PLUS) + tokens(&g, 0).len() as u32;
    assert_eq!(all, 6, "{}", asked(&g));
}

/// CR 607.2g, 614.12a — a Clone of a Phyrexian Processor pays its own life, and its Minions are that big.
#[test]
fn cr_607_2g_a_second_processor() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Amount(5)]);
    let first = cast(&mut g, catalog::phyrexian_processor(), &[]);
    script(&mut g, [DecisionAnswer::Cards(vec![first]), DecisionAnswer::Amount(3)]);
    let second = cast(&mut g, catalog::copy_artifact(), &[]);
    settle(&mut g);
    assert_eq!(life(&g, 0), 20 - 8, "{}", asked(&g));
    for (p, size) in [(first, 5), (second, 3)] {
        let before = tokens(&g, 0);
        assert!(activate(&mut g, p, 0, &[]));
        let made = tokens(&g, 0).into_iter().find(|t| !before.contains(t)).unwrap();
        assert_eq!(pt(&g, made), (size, size));
    }
}

/// CR 608.3c — an Aura spell enters attached to its target, and so never falls off for want of one.
#[test]
fn cr_608_3c_attached_as_it_enters() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let aura = cast(&mut g, catalog::pacifism(), &[perm(bear)]);
    assert_eq!(g.battlefield_find(aura).unwrap().attached_to, Some(bear));
}

/// CR 609.4a — "as though it had flash" and "from your graveyard" meet on one card.
#[test]
fn cr_609_4a_a_gravecrawler_at_any_time() {
    for orrery in [false, true] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::walking_corpse());
        if orrery {
            ready(&mut g, 0, catalog::vedalken_orrery());
        }
        let crawler = bury(&mut g, 0, catalog::gravecrawler());
        g.active_player_idx = 1;
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let flash = GameAction::CastFlashback { card_id: crawler, target: None, additional_targets: vec![], mode: None, x_value: None };
        let plain = GameAction::CastSpell { card_id: crawler, target: None, additional_targets: vec![], mode: None, x_value: None };
        let ok = g.clone().perform_action(flash).is_ok() || g.clone().perform_action(plain).is_ok();
        assert_eq!(ok, orrery);
    }
}

/// CR 610.4c — an Oubliette gone before its trigger resolves phases nothing out.
#[test]
fn cr_610_4c_an_oubliette_that_left() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let well = announce(&mut g, 0, catalog::oubliette(), &[]);
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    assert!(on_board(&g, well) && !g.stack.is_empty());
    let effect = Effect::Destroy { what: Selector::This };
    super::cmdr_kit::resolve(&mut g, &effect, well, 0);
    drain_stack(&mut g);
    settle(&mut g);
    assert!(!on_board(&g, well) && on_board(&g, bear));
}

/// CR 614.12c, 607.2m — an anchor word is chosen for this permanent: a copy of a Siege chooses its own.
#[test]
fn cr_614_12c_a_copied_siege() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Mode(0)]);
    let khans = cast(&mut g, catalog::palace_siege(), &[]);
    script(&mut g, [DecisionAnswer::Cards(vec![khans]), DecisionAnswer::Mode(1)]);
    cast(&mut g, catalog::copy_enchantment(), &[]);
    settle(&mut g);
    bury(&mut g, 0, catalog::grizzly_bears());
    bury(&mut g, 0, catalog::craw_wurm());
    let (mine, theirs, held) = (life(&g, 0), life(&g, 1), cards(&g, 0));
    upkeep(&mut g, 0);
    settle(&mut g);
    assert_eq!((cards(&g, 0) - held, life(&g, 0) - mine, theirs - life(&g, 1)), (1, 2, 2), "{}", asked(&g));
}

/// CR 120.3g — toxic is beside the damage, and only to a player.
#[test]
fn cr_120_3g_toxic_and_the_damage() {
    let mut g = pod(2);
    let rat = ready(&mut g, 0, catalog::pestilent_syphoner());
    let was = life(&g, 1);
    fight_out(&mut g, &[(rat, 1)], &[]);
    assert_eq!((was - life(&g, 1), g.players[1].poison_counters), (1, 1));
    resolve(&mut g, &Effect::DealDamage { to: Selector::Player(crabomination::effect::PlayerRef::EachOpponent), amount: Value::Const(2) }, rat, 0);
    assert_eq!(g.players[1].poison_counters, 1, "combat damage alone");
}
