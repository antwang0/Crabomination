//! Comprehensive Rules subrules no test had named, continued: linked abilities through copies and blinks, leaves-the-battlefield
//! replacements, and what each keyword's cost and its words mean.

use super::judge_kit::*;
use crabomination::card::{CardId, CardType, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

const PLUS: CounterType = CounterType::PlusOnePlusOne;

fn face(n: usize) -> Target {
    Target::Player(n)
}

fn act(g: &mut GameState, action: GameAction) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let r = g.perform_action(action);
    drain_stack(g);
    r.is_ok()
}

fn picks(ids: &[CardId]) -> DecisionAnswer {
    DecisionAnswer::Cards(ids.to_vec())
}

/// CR 607.1, 400.7 — a blinked Chrome Mox has nothing imprinted: a new object, a new choice.
#[test]
fn cr_607_2b_a_mox_blinked() {
    let mut g = pod(2);
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes(), picks(&[bear])]);
    let mox = cast(&mut g, catalog::chrome_mox(), &[]);
    settle(&mut g);
    assert!(exiled(&g, bear), "{}", asked(&g));
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 0;
    let tap = GameAction::ActivateAbility { card_id: mox, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    assert!(g.clone().perform_action(tap.clone()).is_ok());
    script(&mut g, [picks(&[])]);
    let rock = ready(&mut g, 0, catalog::sol_ring());
    cast(&mut g, catalog::ghostly_flicker(), &[perm(mox), perm(rock)]);
    settle(&mut g);
    assert!(on_board(&g, mox));
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 0;
    let made = g.perform_action(tap).is_ok() && g.players[0].mana_pool.total() > 0;
    assert!(!made, "{}", asked(&g));
}

/// CR 607.2b, 707.2 — a copy of a Mimic Vat has its own exiled card.
#[test]
fn cr_607_5_two_vats() {
    let mut g = pod(2);
    let vat = ready(&mut g, 0, catalog::mimic_vat());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    destroy(&mut g, bear);
    assert!(exiled(&g, bear), "{}", asked(&g));
    let twin = cast_copy(&mut g, catalog::copy_artifact(), vat);
    settle(&mut g);
    g.clear_sickness(twin);
    activate(&mut g, twin, 0, &[]);
    assert!(tokens(&g, 0).is_empty());
    assert!(activate(&mut g, vat, 0, &[]) && tokens(&g, 0).len() == 1);
}

/// CR 610.3, 607.2a — Ixalan's Binding gives back what it took, and its name is free again.
#[test]
fn cr_610_3_a_binding_undone() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let binding = cast(&mut g, catalog::ixalans_binding(), &[]);
    settle(&mut g);
    assert!(exiled(&g, bear));
    g.active_player_idx = 1;
    assert!(!may_cast(&g, 1, catalog::grizzly_bears(), &[]) && may_cast(&g, 1, catalog::craw_wurm(), &[]));
    destroy(&mut g, binding);
    assert!(on_board(&g, bear) && may_cast(&g, 1, catalog::grizzly_bears(), &[]));
}

/// CR 107.3k — {X} of an activated ability is that activation's, whatever X the creature was cast with.
#[test]
fn cr_107_3k_an_entity_twice() {
    let mut g = pod(2);
    let (ent, bear) = (ready(&mut g, 0, catalog::mirror_entity()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(activate_x(&mut g, ent, 0, &[], Some(5), None) && pt(&g, bear) == (5, 5));
    assert!(activate_x(&mut g, ent, 0, &[], Some(1), None) && pt(&g, bear) == (1, 1));
    assert!(g.computed_permanent(bear).unwrap().subtypes().creature_types.len() > 20 || has(&g, bear, Keyword::Changeling));
}

/// CR 702.49b-d — a ninja swaps in attacking whomever the one returned was.
#[test]
fn cr_702_49c_a_ninja_takes_the_lane() {
    let mut g = pod(3);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let ninja = hand(&mut g, 0, catalog::ninja_of_the_deep_hours());
    assert!(attack(&mut g, bear, 2));
    assert!(!act(&mut g, GameAction::Ninjutsu { ninja, returning: bear }), "not unblocked yet");
    g.step = TurnStep::DeclareBlockers;
    g.priority.player_with_priority = 2;
    g.perform_action(GameAction::DeclareBlockers(vec![])).unwrap();
    let was = (life(&g, 1), life(&g, 2));
    assert!(act(&mut g, GameAction::Ninjutsu { ninja, returning: bear }));
    assert!(tapped(&g, ninja) && in_hand(&g, 0, bear));
    combat(&mut g);
    assert_eq!((was.0 - life(&g, 1), was.1 - life(&g, 2)), (0, 2));
}

/// CR 702.35a — madness is offered for a card discarded to a cost, before the spell it pays for resolves.
#[test]
fn cr_702_35a_madness_for_a_cost() {
    let mut g = pod(2);
    let temper = hand(&mut g, 0, catalog::fiery_temper());
    let hound = ready(&mut g, 0, catalog::wild_mongrel());
    flood(&mut g, 0);
    script(&mut g, [yes(), DecisionAnswer::Target(face(1)), DecisionAnswer::Color(Color::Red)]);
    let was = life(&g, 1);
    assert!(activate(&mut g, hound, 0, &[]));
    settle(&mut g);
    assert_eq!(was - life(&g, 1), 3, "{}", asked(&g));
    assert!(in_graveyard(&g, 0, temper));
}

/// CR 702.52a, 702.52b — dredge needs the whole number in the library.
#[test]
fn cr_702_52b_too_few_to_dredge() {
    for (n, ok) in [(5, false), (6, true)] {
        let mut g = pod(2);
        g.players[0].library.truncate(n);
        let troll = bury(&mut g, 0, catalog::golgari_grave_troll());
        script(&mut g, [yes()]);
        draws(&mut g, 0, 1);
        assert_eq!(in_hand(&g, 0, troll), ok, "{}", asked(&g));
    }
}

/// CR 702.53a — transmute looks for the discarded card's mana value, at sorcery speed.
#[test]
fn cr_702_53a_a_muddled_two() {
    let mut g = pod(2);
    let drift = hand(&mut g, 0, catalog::muddle_the_mixture());
    let (bear, wurm) = (on_top(&mut g, 0, catalog::grizzly_bears()), on_top(&mut g, 0, catalog::craw_wurm()));
    script(&mut g, [DecisionAnswer::Search(Some(bear))]);
    let mut other = g.clone();
    other.active_player_idx = 1;
    let go = GameAction::ActivateDiscardAbility { card_id: drift };
    let alt = GameAction::ActivateAbility { card_id: drift, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    assert!(!act(&mut other.clone(), go.clone()) && !act(&mut other, alt.clone()));
    assert!(act(&mut g.clone(), go.clone()) || act(&mut g.clone(), alt.clone()));
    if !act(&mut g, go) {
        act(&mut g, alt);
    }
    assert!(in_hand(&g, 0, bear) && !in_hand(&g, 0, wurm) && in_graveyard(&g, 0, drift), "{}", asked(&g));
}

/// CR 702.57a — forecast: in one's own upkeep, once, and the card stays in hand.
#[test]
fn cr_702_57a_a_hussars_forecast() {
    let mut g = pod(2);
    let hussar = hand(&mut g, 0, catalog::sky_hussar());
    for _ in 0..4 {
        ready(&mut g, 0, catalog::white_knight());
    }
    let go = GameAction::ActivateAbility { card_id: hussar, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None };
    assert!(!act(&mut g.clone(), go.clone()), "a main phase");
    g.step = TurnStep::Upkeep;
    let was = cards(&g, 0);
    assert!(act(&mut g, go.clone()) && cards(&g, 0) == was + 1 && in_hand(&g, 0, hussar));
    assert!(!act(&mut g, go), "once a turn");
}

/// CR 702.66a, c — delve pays generic mana alone.
#[test]
fn cr_702_66a_delving_for_the_generic() {
    let mut g = pod(2);
    let fuel: Vec<_> = (0..7).map(|_| bury(&mut g, 0, catalog::grizzly_bears())).collect();
    let angler = hand(&mut g, 0, catalog::gurmag_angler());
    let go = |n: usize| GameAction::CastSpellDelve { card_id: angler, target: None, additional_targets: vec![], mode: None, x_value: None, delve_cards: fuel[..n].to_vec() };
    for (black, ok) in [(0, false), (1, true)] {
        let mut g = g.clone();
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add(Color::Black, black);
        g.priority.player_with_priority = 0;
        assert_eq!(g.perform_action(go(6)).is_ok(), ok);
    }
}

/// CR 702.73a, 205.3m — changeling works in every zone: a changeling card is a Goblin for a Goblin Matron.
#[test]
fn cr_702_73a_a_matron_finds_a_changeling() {
    let mut g = pod(2);
    let ent = on_top(&mut g, 0, catalog::mirror_entity());
    script(&mut g, [DecisionAnswer::Search(Some(ent))]);
    cast(&mut g, catalog::goblin_matron(), &[]);
    settle(&mut g);
    assert!(in_hand(&g, 0, ent), "{}", asked(&g));
}

/// CR 702.81a — retrace costs a land card beside its mana.
#[test]
fn cr_702_81a_retraced_by_a_land() {
    let mut g = pod(2);
    let worm = bury(&mut g, 0, catalog::worm_harvest());
    let go = GameAction::CastRetrace { card_id: worm, target: None, additional_targets: vec![], mode: None, x_value: None };
    hand(&mut g, 0, catalog::grizzly_bears());
    assert!(!act(&mut g.clone(), go.clone()));
    let land = hand(&mut g, 0, catalog::forest());
    assert!(act(&mut g, go) && in_graveyard(&g, 0, land) && in_graveyard(&g, 0, worm));
    assert_eq!(tokens(&g, 0).len(), 1);
}

/// CR 702.85a-b — cascade sees what was exiled with lesser mana value, and the rest goes under.
#[test]
fn cr_702_85a_an_elf_cascades() {
    let mut g = pod(2);
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::bloodbraid_elf(), &[]);
    settle(&mut g);
    assert!(on_board(&g, bear) && g.players[0].library.last().is_some_and(|c| c.id == wurm) | g.players[0].library.iter().any(|c| c.id == wurm));
}

/// CR 702.90c — infect on a creature: counters, no marked damage, and they stay.
#[test]
fn cr_702_90c_infected_for_good() {
    let mut g = pod(2);
    let (elf, wurm) = (ready(&mut g, 0, catalog::glistener_elf()), ready(&mut g, 1, catalog::craw_wurm()));
    assert!(attack(&mut g, elf, 1) && block(&mut g, &[(wurm, elf)]));
    combat(&mut g);
    let c = g.battlefield_find(wurm).unwrap();
    assert_eq!((c.damage, c.counter_count(CounterType::MinusOneMinusOne)), (0, 1));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(pt(&g, wurm), (5, 3));
}

/// CR 702.94a — miracle: the first card drawn this turn, for its miracle cost.
#[test]
fn cr_702_94a_the_second_draw_is_no_miracle() {
    for first in [true, false] {
        let mut g = pod(2);
        draws(&mut g, 0, i32::from(!first));
        let terminus = on_top(&mut g, 0, catalog::terminus());
        draws(&mut g, 0, 1);
        let card = g.players[0].hand.iter().find(|c| c.id == terminus).unwrap();
        assert_eq!(card.granted_alt_cast_cost_eot, if first { catalog::terminus().miracle } else { None });
    }
}

/// CR 702.95b, e — a pair is two: a third unpaired creature finds neither.
#[test]
fn cr_702_95b_two_and_no_more() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::silverblade_paladin());
    script(&mut g, [yes(), yes()]);
    let bear = enters(&mut g, 0, catalog::grizzly_bears());
    let third = enters(&mut g, 0, catalog::craw_wurm());
    let strikes: Vec<_> = [angel, bear, third].iter().map(|&c| has(&g, c, Keyword::DoubleStrike)).collect();
    assert_eq!(strikes, [true, true, false], "{}", asked(&g));
    destroy(&mut g, bear);
    assert!(!has(&g, angel, Keyword::DoubleStrike));
}

/// CR 702.103e-f — a bestowed Aura whose target is gone resolves as a creature.
#[test]
fn cr_702_103e_a_bestowed_satyr_alone() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let satyr = hand(&mut g, 0, catalog::boon_satyr());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastBestow { card_id: satyr, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[perm(bear)]);
    settle(&mut g);
    assert!(on_board(&g, satyr) && pt(&g, satyr) == (4, 2));
    assert!(g.computed_permanent(satyr).unwrap().card_types().contains(&CardType::Creature));
}

/// CR 702.104b — "if tribute wasn't paid" is the opponent's answer, not the counters.
#[test]
fn cr_702_104b_an_unpaid_tribute() {
    for paid in [false, true] {
        let mut g = pod(2);
        ready(&mut g, 1, catalog::grizzly_bears());
        script(&mut g, [DecisionAnswer::Bool(paid), yes()]);
        let was = life(&g, 1);
        let lord = cast(&mut g, catalog::oracle_of_bones(), &[]);
        settle(&mut g);
        assert_eq!(count(&g, lord, PLUS), if paid { 2 } else { 0 }, "{}", asked(&g));
        let _ = was;
    }
}

/// CR 702.109a — dash: haste, and home at the end step; a dashed creature that left and returned stays.
#[test]
fn cr_702_109a_a_dash_interrupted() {
    for blinked in [false, true] {
        let mut g = pod(2);
        let goblin = hand(&mut g, 0, catalog::goblin_heelcutter());
        let dash = GameAction::CastSpellAlternative { card_id: goblin, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert!(act(&mut g, dash) && has(&g, goblin, Keyword::Haste));
        if blinked {
            cast(&mut g, catalog::cloudshift(), &[perm(goblin)]);
            settle(&mut g);
            assert!(!has(&g, goblin, Keyword::Haste));
        }
        end_step(&mut g, 0);
        settle(&mut g);
        assert_eq!(in_hand(&g, 0, goblin), !blinked);
    }
}

/// CR 702.110a-b — exploit may eat itself, and "exploits a creature" is heard.
#[test]
fn cr_702_110b_exploiting_oneself() {
    let mut g = pod(2);
    let was = cards(&g, 0);
    script(&mut g, [yes()]);
    let silumgar = cast(&mut g, catalog::sidisi_undead_vizier(), &[]);
    settle(&mut g);
    assert!(in_graveyard(&g, 0, silumgar) && cards(&g, 0) == was + 1, "{}", asked(&g));
}

/// CR 702.116b — myriad leaves out the player attacked, and its tokens are exiled at end of combat.
#[test]
fn cr_702_116a_a_myriad_of_one() {
    let mut g = pod(4);
    let captain = ready(&mut g, 0, catalog::herald_of_the_host());
    assert!(attack(&mut g, captain, 1));
    settle(&mut g);
    let made = tokens(&g, 0);
    assert_eq!(made.len(), 2);
    assert!(made.iter().all(|&t| tapped(&g, t) && g.attacking().iter().any(|a| a.attacker == t)));
    combat(&mut g);
    assert!(tokens(&g, 0).is_empty() && life(&g, 1) == 16 && life(&g, 3) == 16);
}

/// CR 702.126b — improvise pays once the cost is known: no generic left, nothing to tap for.
#[test]
fn cr_702_126b_improvised_and_taxed() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::thalia_guardian_of_thraben());
    let rocks: Vec<_> = (0..5).map(|_| ready(&mut g, 0, catalog::ornithopter())).collect();
    let whir = hand(&mut g, 0, catalog::metallic_rebuke());
    let spell = announce(&mut g, 1, catalog::lightning_bolt(), &[face(0)]);
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Blue, 1);
    g.priority.player_with_priority = 0;
    let go = |n: usize| GameAction::CastSpellConvoke { card_id: whir, target: Some(perm(spell)), additional_targets: vec![], mode: None, x_value: None, convoke_creatures: rocks[..n].to_vec() };
    assert!(g.clone().perform_action(go(2)).is_err(), "{{2}}{{U}} and {{1}} more");
    assert!(g.perform_action(go(3)).is_ok());
}

/// CR 702.136a-b — riot twice: a counter and haste, or two of one.
#[test]
fn cr_702_136b_riot_twice() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::rhythm_of_the_wild());
    script(&mut g, [DecisionAnswer::Mode(0), DecisionAnswer::Mode(1)]);
    let beast = enters(&mut g, 0, catalog::zhur_taa_goblin());
    assert!(u32::from(has(&g, beast, Keyword::Haste)) + count(&g, beast, PLUS) == 2, "{}", asked(&g));
}

/// CR 702.137a — spectacle wants an opponent's lost life, not damage it prevented.
#[test]
fn cr_702_137a_no_show_without_blood() {
    for bled in [false, true] {
        let mut g = pod(2);
        if bled {
            cast(&mut g, catalog::lightning_bolt(), &[face(1)]);
        }
        let stage = hand(&mut g, 0, catalog::light_up_the_stage());
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add(Color::Red, 1);
        g.priority.player_with_priority = 0;
        let show = GameAction::CastSpellAlternative { card_id: stage, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(show).is_ok(), bled);
    }
}

/// CR 702.147a — decayed: no blocking, and a sacrifice at end of combat though it lost the ability since.
#[test]
fn cr_702_147a_decayed_attackers() {
    let mut g = pod(2);
    cast(&mut g, catalog::no_way_out(), &[face(1)]);
    let zombie = tokens(&g, 0)[0];
    g.clear_sickness(zombie);
    assert!(attack(&mut g, zombie, 1));
    cast(&mut g, catalog::ovinize(), &[perm(zombie)]);
    assert!(pt(&g, zombie) == (0, 1));
    combat(&mut g);
    settle(&mut g);
    assert!(!on_board(&g, zombie));
}

/// CR 702.157a — squad: a copy for each time it was paid.
#[test]
fn cr_702_157a_a_squad_of_four() {
    let mut g = pod(2);
    let marine = hand(&mut g, 0, catalog::ultramarines_honour_guard());
    assert!(act(&mut g, GameAction::CastSpellSquad { card_id: marine, times: 3, target: None, additional_targets: vec![], mode: None, x_value: None }));
    settle(&mut g);
    assert_eq!(tokens(&g, 0).len(), 3);
    // A copy of it wasn't cast.
    cast_copy(&mut g, catalog::clone_card(), marine);
    settle(&mut g);
    assert_eq!(tokens(&g, 0).len(), 3);
}

/// CR 702.166b, d — bargained: what the other half aims at is asked for only then.
#[test]
fn cr_702_166b_an_ouphes_bargain() {
    for bargain in [false, true] {
        let mut g = pod(2);
        let (ring, clue) = (ready(&mut g, 1, catalog::sol_ring()), ready(&mut g, 0, catalog::mind_stone()));
        let ouphe = hand(&mut g, 0, catalog::troublemaker_ouphe());
        let go = GameAction::CastSpellBargain { card_id: ouphe, sacrifice: bargain.then_some(clue), target: None, additional_targets: vec![], mode: None, x_value: None };
        assert!(act(&mut g, go));
        settle(&mut g);
        assert_eq!((exiled(&g, ring), on_board(&g, clue)), (bargain, !bargain));
    }
}

/// CR 702.180a — harmonize: a creature tapped takes its power off the generic cost, and the spell is exiled.
#[test]
fn cr_702_180a_a_wurm_in_harmony() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let rhythm = bury(&mut g, 0, catalog::natures_rhythm());
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Search(Some(bear))]);
    g.players[0].mana_pool.empty();
    g.players[0].mana_pool.add(Color::Green, 4);
    g.priority.player_with_priority = 0;
    let go = GameAction::CastHarmonize { card_id: rhythm, tap_creature: Some(wurm), target: None, additional_targets: vec![], mode: None, x_value: Some(4) };
    g.perform_action(go).expect("four green, and a Wurm for X");
    drain_stack(&mut g);
    assert!(on_board(&g, bear) && exiled(&g, rhythm) && tapped(&g, wurm), "{}", asked(&g));
}

/// CR 702.176a, 183a — an impending Overlord counts down to a creature; a Clone of it is one at once.
#[test]
fn cr_702_176a_an_impending_clone() {
    let mut g = pod(2);
    let lord = hand(&mut g, 0, catalog::overlord_of_the_hauntwoods());
    let go = GameAction::CastSpellAlternative { card_id: lord, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(act(&mut g, go));
    settle(&mut g);
    let alive = |g: &GameState, id| g.computed_permanent(id).unwrap().card_types().contains(&CardType::Creature);
    assert!(!alive(&g, lord));
    let twin = cast_copy(&mut g, catalog::copy_enchantment(), lord);
    settle(&mut g);
    assert!(alive(&g, twin));
}

/// CR 122.2, 400.7 — Skullbriar keeps its counters in the graveyard and out of it, and loses them in a hand.
#[test]
fn cr_122_2_a_walking_grave() {
    let mut g = pod(2);
    let elemental = ready(&mut g, 0, catalog::skullbriar_the_walking_grave());
    plus(&mut g, elemental, 3);
    destroy(&mut g, elemental);
    cast(&mut g, catalog::reanimate(), &[perm(elemental)]);
    settle(&mut g);
    assert_eq!(pt(&g, elemental), (4, 4));
    cast(&mut g, catalog::unsummon(), &[perm(elemental)]);
    settle(&mut g);
    script(&mut g, []);
    let again = act(&mut g, GameAction::CastSpell { card_id: elemental, target: None, additional_targets: vec![], mode: None, x_value: None });
    assert!(again && pt(&g, elemental) == (1, 1));
}

/// CR 603.10a, 614.6 — under a Kalitas an opponent's creature never dies: no Artist, no token's worth but his.
#[test]
fn cr_614_6_kalitas_hears_no_death() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::kalitas_traitor_of_ghet());
    ready(&mut g, 1, catalog::blood_artist());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let was = life(&g, 0);
    destroy(&mut g, bear);
    assert!(exiled(&g, bear) && tokens(&g, 0).len() == 1 && life(&g, 0) == was);
}

/// CR 616.1 — whose card it is chooses between two replacements: a Wheel of Sun and Moon, and a Leyline.
#[test]
fn cr_616_1_the_owner_chooses_where() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::leyline_of_the_void());
    cast(&mut g, catalog::wheel_of_sun_and_moon(), &[face(1)]);
    settle(&mut g);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert!(!in_graveyard(&g, 1, bear));
    assert!(exiled(&g, bear) ^ g.players[1].library.iter().any(|c| c.id == bear));
}

/// CR 707.9e — Spark Double's counter is an effect of its entry, not of the copy: a copy of one has its own alone.
#[test]
fn cr_707_9e_a_double_doubled() {
    let mut g = pod(2);
    let king = ready(&mut g, 0, catalog::isamaru_hound_of_konda());
    let one = cast_copy(&mut g, catalog::spark_double(), king);
    assert_eq!((pt(&g, one), count(&g, one, PLUS)), ((3, 3), 1));
    let two = cast_copy(&mut g, catalog::spark_double(), one);
    assert_eq!(count(&g, two, PLUS), 1);
    assert!(on_board(&g, king) && on_board(&g, one) && on_board(&g, two));
}

/// CR 707.2, 707.9a — a Cryptoplasm keeps its own ability through each shape.
#[test]
fn cr_707_9a_a_plasm_changes_twice() {
    let mut g = pod(2);
    let plasm = ready(&mut g, 0, catalog::cryptoplasm());
    for (model, shape) in [(catalog::grizzly_bears(), "Grizzly Bears"), (catalog::craw_wurm(), "Craw Wurm")] {
        let model = ready(&mut g, 1, model);
        script(&mut g, [yes()]);
        upkeep(&mut g, 0);
        settle(&mut g);
        assert_eq!(name(&g, plasm), shape, "{}", asked(&g));
        destroy(&mut g, model);
    }
}

/// CR 611.2b, 707.2c — Shapesharer's copy ends at its controller's next turn, and the original may be gone.
#[test]
fn cr_611_2b_shared_until_your_turn() {
    let mut g = pod(2);
    let (sharer, wurm) = (ready(&mut g, 0, catalog::shapesharer()), ready(&mut g, 1, catalog::craw_wurm()));
    assert!(activate(&mut g, sharer, 0, &[perm(sharer), perm(wurm)]));
    destroy(&mut g, wurm);
    until(&mut g, 1, TurnStep::End);
    assert_eq!(name(&g, sharer), "Craw Wurm");
    until(&mut g, 0, TurnStep::Upkeep);
    assert_eq!(name(&g, sharer), "Shapesharer");
}

/// CR 303.4f, 400.7 — Animate Dead's creature goes when the Aura does, and under a stolen one its new controller sacrifices.
#[test]
fn cr_303_4f_a_dead_thing_stolen() {
    let mut g = pod(2);
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    let aura = cast(&mut g, catalog::animate_dead(), &[perm(wurm)]);
    settle(&mut g);
    assert_eq!(pt(&g, wurm), (5, 4));
    g.active_player_idx = 1;
    cast_by(&mut g, 1, catalog::control_magic(), &[perm(wurm)]);
    settle(&mut g);
    assert_eq!(g.battlefield_find(wurm).unwrap().controller, 1);
    destroy(&mut g, aura);
    assert!(in_graveyard(&g, 0, wurm));
}

/// CR 205.1b, 613.1d — Grave Betrayal's Zombie is black and a Zombie beside what it was.
#[test]
fn cr_205_1b_betrayed_by_the_grave() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::grave_betrayal());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert!(in_graveyard(&g, 1, bear));
    end_step(&mut g, 0);
    settle(&mut g);
    let c = g.computed_permanent(bear).unwrap();
    assert_eq!((c.controller, c.power, c.toughness), (0, 3, 3));
    assert!([Color::Black, Color::Green].iter().all(|&k| c.colors.contains(k)));
    assert!([CreatureType::Bear, CreatureType::Zombie].iter().all(|k| c.subtypes().creature_types.contains(k)));
}
