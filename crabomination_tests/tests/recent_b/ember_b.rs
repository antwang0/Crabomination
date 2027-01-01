//! Comprehensive Rules subrules no test had named, continued: a keyword had twice, keyword actions, and what a
//! keyword's second sentence says.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

const PLUS: CounterType = CounterType::PlusOnePlusOne;

type Card = fn() -> CardDefinition;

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

/// CR 702.91b — each battle cry cries.
#[test]
fn cr_702_91b_a_pyrosurfer_cries_twice() {
    let mut g = pod(2);
    let (surfer, bear) = (ready(&mut g, 0, catalog::reckless_pyrosurfer()), ready(&mut g, 0, catalog::grizzly_bears()));
    for _ in 0..2 {
        enters(&mut g, 0, catalog::forest());
    }
    assert!(attack_all(&mut g, &[(surfer, 1), (bear, 1)]));
    settle(&mut g);
    assert_eq!((pt(&g, surfer), pt(&g, bear)), ((2, 2), (4, 2)));
}

/// CR 702.105b — dethrone of its own and Marchesa's.
#[test]
fn cr_702_105b_dethroned_twice() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::marchesa_the_black_rose());
    let scourge = ready(&mut g, 0, catalog::scourge_of_the_throne());
    assert!(attack(&mut g, scourge, 1));
    settle(&mut g);
    assert_eq!(count(&g, scourge, PLUS), 2);
}

/// CR 702.135b — afterlife 2 and afterlife 1 are two and one more.
#[test]
fn cr_702_135b_insured_twice() {
    let mut g = pod(2);
    let cleric = ready(&mut g, 0, catalog::ministrant_of_obligation());
    cast(&mut g, catalog::afterlife_insurance(), &[]);
    destroy(&mut g, cleric);
    assert_eq!(tokens(&g, 0).len(), 3);
}

/// CR 702.130b — two Patrols each have both afflictions.
#[test]
fn cr_702_130b_two_patrols() {
    let mut g = pod(2);
    let patrol = ready(&mut g, 0, catalog::cyberman_patrol());
    ready(&mut g, 0, catalog::cyberman_patrol());
    let wall = ready(&mut g, 1, catalog::craw_wurm());
    let was = life(&g, 1);
    assert!(attack(&mut g, patrol, 1) && block(&mut g, &[(wall, patrol)]));
    settle(&mut g);
    assert_eq!(was - life(&g, 1), 6);
}

/// CR 702.60b — ripple of its own and a Thrumming Stone's: two looks.
#[test]
fn cr_702_60b_ripple_twice() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::thrumming_stone());
    let was = life(&g, 1);
    announce(&mut g, 0, catalog::surging_flame(), &[face(1)]);
    assert_eq!(g.stack.len(), 3);
    drain_stack(&mut g);
    assert_eq!(was - life(&g, 1), 2);
}

/// CR 702.134b — mentor of its own and its Equipment's.
#[test]
fn cr_702_134b_two_lessons() {
    let mut g = pod(2);
    let (giant, bear) = (ready(&mut g, 0, catalog::hammer_dropper()), ready(&mut g, 0, catalog::grizzly_bears()));
    let shield = ready(&mut g, 0, catalog::aegis_of_the_legion());
    assert!(equip(&mut g, shield, giant));
    assert!(attack_all(&mut g, &[(giant, 1), (bear, 1)]));
    settle(&mut g);
    assert_eq!(count(&g, bear, PLUS), 2);
}

/// CR 702.101b — extort twice is two payments.
#[test]
fn cr_702_101b_extorted_twice() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::pontiff_of_blight());
    ready(&mut g, 0, catalog::syndic_of_tithes());
    let was = life(&g, 1);
    script(&mut g, [yes(), yes(), yes()]);
    cast(&mut g, catalog::sol_ring(), &[]);
    settle(&mut g);
    assert_eq!(was - life(&g, 1), 3, "the Pontiff's, the Syndic's own and the one it was lent");
}

/// CR 702.83b — exalted twice on one creature, and one on the Archangel.
#[test]
fn cr_702_83b_three_instances_of_exalted() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sublime_archangel());
    let druid = ready(&mut g, 0, catalog::noble_hierarch());
    assert!(attack(&mut g, druid, 1));
    settle(&mut g);
    assert_eq!(pt(&g, druid), (3, 4));
}

/// CR 702.64a-b — absorb 1 twice prevents one each.
#[test]
fn cr_702_64a_two_lymphs() {
    let mut g = pod(2);
    let sliver = ready(&mut g, 0, catalog::lymph_sliver());
    ready(&mut g, 0, catalog::lymph_sliver());
    cast(&mut g, catalog::lightning_bolt(), &[perm(sliver)]);
    assert_eq!(g.battlefield_find(sliver).unwrap().damage, 1);
}

/// CR 702.70a-b — poisonous twice, beside the damage.
#[test]
fn cr_702_70a_two_virulent_slivers() {
    let mut g = pod(2);
    let sliver = ready(&mut g, 0, catalog::virulent_sliver());
    ready(&mut g, 0, catalog::virulent_sliver());
    let was = life(&g, 1);
    fight_out(&mut g, &[(sliver, 1)], &[]);
    settle(&mut g);
    assert_eq!((was - life(&g, 1), g.players[1].poison_counters), (1, 2));
}

/// CR 107.15a — several lore counters at once read every chapter they pass.
#[test]
fn cr_107_15a_two_chapters_at_once() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::vorinclex_monstrous_raider());
    cast(&mut g, catalog::history_of_benalia(), &[]);
    settle(&mut g);
    assert_eq!(tokens(&g, 0).len(), 2);
}

/// CR 107.8a — a copy of a leveled leveler has no levels; its second counter is enough.
#[test]
fn cr_107_8a_a_students_clone() {
    let mut g = pod(2);
    let student = ready(&mut g, 0, catalog::student_of_warfare());
    put(&mut g, student, CounterType::Level, 7);
    assert!(pt(&g, student) == (4, 4) && has(&g, student, Keyword::DoubleStrike) && !has(&g, student, Keyword::FirstStrike));
    let twin = cast_copy(&mut g, catalog::clone_card(), student);
    assert_eq!(pt(&g, twin), (1, 1));
    put(&mut g, twin, CounterType::Level, 2);
    assert!(pt(&g, twin) == (3, 3) && has(&g, twin, Keyword::FirstStrike));
}

/// CR 701.42c, 713.4 — a Clone of half a meld pair is exiled with the other half, and they stay there.
#[test]
fn cr_701_42c_a_clone_cannot_meld() {
    let mut g = pod(2);
    let bruna = ready(&mut g, 0, catalog::bruna_the_fading_light());
    let gisela = ready(&mut g, 1, catalog::gisela_the_broken_blade());
    let clone = cast_copy(&mut g, catalog::clone_card(), gisela);
    assert_eq!(name(&g, clone), "Gisela, the Broken Blade");
    end_step(&mut g, 0);
    settle(&mut g);
    assert!(exiled(&g, bruna) && exiled(&g, clone));
}

/// CR 701.34b, 810.10 — a team's poison goes up by one when either or both heads are chosen.
#[test]
fn cr_701_34b_one_counter_a_team() {
    let mut g = pod(4);
    g.apply_format(crabomination::format::Format::TwoHeadedGiant);
    g.players[2].poison_counters = 1;
    g.players[3].poison_counters = 1;
    resolve(&mut g, &Effect::Proliferate, CardId(0), 0);
    assert_eq!(g.players[2].poison_counters + g.players[3].poison_counters, 3);
}

/// CR 701.49c, 309.7 — venturing from the bottommost room finishes that dungeon and enters another.
#[test]
fn cr_701_49c_on_to_the_next_dungeon() {
    let mut g = pod(2);
    let crawler = bury(&mut g, 0, catalog::dungeon_crawler());
    let stalker = ready(&mut g, 0, catalog::gloom_stalker());
    for _ in 0..8 {
        resolve(&mut g, &Effect::Venture, stalker, 0);
    }
    assert!(has(&g, stalker, Keyword::DoubleStrike));
    let _ = crawler;
}

/// CR 701.55c — a villainous choice faced an additional time is asked twice, and may go both ways.
#[test]
fn cr_701_55c_villainous_twice() {
    for (boss, tolls) in [(false, 1), (true, 2)] {
        let mut g = pod(2);
        if boss {
            ready(&mut g, 0, catalog::the_valeyard());
        }
        ready(&mut g, 0, catalog::the_dalek_emperor());
        let bears = [0; 3].map(|_| ready(&mut g, 1, catalog::grizzly_bears()));
        begin(&mut g, 0, TurnStep::BeginCombat);
        settle(&mut g);
        let gone = bears.iter().filter(|&&b| !on_board(&g, b)).count();
        assert_eq!(gone + tokens(&g, 0).len(), tolls);
    }
}

/// CR 701.58a-b, e — cards cloaked: 2/2s with ward {2}, turned up for their mana cost if they're creatures.
#[test]
fn cr_701_58b_hidden_in_plain_sight() {
    let mut g = pod(2);
    let bolt = on_top(&mut g, 0, catalog::lightning_bolt());
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Cards(vec![bear, bolt])]);
    cast(&mut g, catalog::hide_in_plain_sight(), &[]);
    settle(&mut g);
    assert!(on_board(&g, bear) && on_board(&g, bolt), "{}", asked(&g));
    for id in [bear, bolt] {
        assert_eq!(pt(&g, id), (2, 2));
        assert!(g.computed_permanent(id).unwrap().keywords().iter().any(|k| matches!(k, Keyword::Ward(_))));
    }
    assert!(!act(&mut g, GameAction::TurnFaceUp { card_id: bolt }));
    assert!(act(&mut g, GameAction::TurnFaceUp { card_id: bear }) && name(&g, bear) == "Grizzly Bears");
}

/// CR 701.59b — evidence nobody can show isn't collected.
#[test]
fn cr_701_59b_not_enough_evidence() {
    for (wurm, made) in [(false, 0), (true, 1)] {
        let mut g = pod(2);
        bury(&mut g, 0, if wurm { catalog::craw_wurm() } else { catalog::grizzly_bears() });
        script(&mut g, [yes(), yes()]);
        cast(&mut g, catalog::surveillance_monitor(), &[]);
        settle(&mut g);
        assert_eq!(tokens(&g, 0).len(), made);
    }
}

/// CR 701.60c-d — a suspect is suspected once: one clearing clears it.
#[test]
fn cr_701_60d_suspected_once() {
    let mut g = pod(2);
    let thug = ready(&mut g, 0, catalog::repeat_offender());
    assert!(activate(&mut g, thug, 0, &[]));
    assert!(has(&g, thug, Keyword::Menace) && has(&g, thug, Keyword::CantBlock) && count(&g, thug, PLUS) == 0);
    assert!(activate(&mut g, thug, 0, &[]) && count(&g, thug, PLUS) == 1);
    let twin = cast_copy(&mut g, catalog::clone_card(), thug);
    assert!(!has(&g, twin, Keyword::Menace), "a designation isn't copied");
}

/// CR 702.82c — devour artifact takes artifacts.
#[test]
fn cr_702_82c_a_goat_eats_tin() {
    let mut g = pod(2);
    let (ring, stone, bear) = (ready(&mut g, 0, catalog::sol_ring()), ready(&mut g, 0, catalog::mind_stone()), ready(&mut g, 0, catalog::grizzly_bears()));
    script(&mut g, [DecisionAnswer::Cards(vec![ring, stone, bear]), DecisionAnswer::Cards(vec![ring, stone, bear])]);
    let goat = cast(&mut g, catalog::caprichrome(), &[]);
    settle(&mut g);
    assert!(on_board(&g, bear) && !on_board(&g, ring) && !on_board(&g, stone), "{}", asked(&g));
    assert_eq!(pt(&g, goat), (4, 4));
}

/// CR 702.119b — emerge from artifact: an artifact's mana value off, and a creature that isn't one won't do.
#[test]
fn cr_702_119b_crabomination_emerges() {
    for (def, ok) in [(catalog::gilded_lotus as Card, true), (catalog::craw_wurm, false)] {
        let mut g = pod(2);
        let food = ready(&mut g, 0, def());
        let crab = hand(&mut g, 0, catalog::crabomination());
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add(Color::Black, 2);
        g.players[0].mana_pool.add_colorless(0);
        g.priority.player_with_priority = 0;
        let cast = GameAction::CastSpellAlternative { card_id: crab, pitch_card: Some(food), target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(cast).is_ok(), ok);
    }
}

/// CR 702.138b, d — "escapes with" is for one that escaped.
#[test]
fn cr_702_138d_a_typhon_reanimated() {
    let mut g = pod(2);
    let typhon = bury(&mut g, 0, catalog::voracious_typhon());
    let fuel: Vec<_> = (0..4).map(|_| bury(&mut g, 0, catalog::grizzly_bears())).collect();
    assert!(act(&mut g, GameAction::CastEscape { card_id: typhon, exile_cards: fuel, target: None, additional_targets: vec![], mode: None, x_value: None }));
    assert_eq!(pt(&g, typhon), (7, 7));
    let twin = cast_copy(&mut g, catalog::clone_card(), typhon);
    assert_eq!(pt(&g, twin), (4, 4));
    destroy(&mut g, typhon);
    cast(&mut g, catalog::reanimate(), &[perm(typhon)]);
    settle(&mut g);
    assert_eq!(pt(&g, typhon), (4, 4));
}

/// CR 702.142b — activating a boast is boasting.
#[test]
fn cr_702_142b_a_raider_hears_boasts() {
    let mut g = pod(2);
    let raider = ready(&mut g, 0, catalog::frenzied_raider());
    let berserker = ready(&mut g, 0, catalog::dragonkin_berserker());
    assert!(!activate(&mut g, berserker, 0, &[]), "it hasn't attacked");
    assert!(attack(&mut g, berserker, 1));
    assert!(activate(&mut g, berserker, 0, &[]));
    assert!(!activate(&mut g, berserker, 0, &[]), "once a turn");
    assert_eq!(count(&g, raider, PLUS), 1);
}

/// CR 702.148b, 707.10 — a cleaved spell's words are gone from its copy too.
#[test]
fn cr_702_148b_a_copy_is_cleaved() {
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm()));
    let blow = hand(&mut g, 0, catalog::fierce_retribution());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    let cleave = GameAction::CastSpellAlternative { card_id: blow, pitch_card: None, target: Some(perm(a)), additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cleave).expect("cleaved");
    script(&mut g, [yes(), DecisionAnswer::Target(perm(b)), DecisionAnswer::Target(perm(b))]);
    announce(&mut g, 0, catalog::twincast(), &[perm(blow)]);
    drain_stack(&mut g);
    settle(&mut g);
    assert!(!on_board(&g, a) && !on_board(&g, b), "{}", asked(&g));
}

/// CR 702.63b — vanishing with no number keeps whatever counters it was given.
#[test]
fn cr_702_63b_a_tidewalkers_time() {
    let mut g = pod(2);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::island());
    }
    let tide = cast(&mut g, catalog::tidewalker(), &[]);
    settle(&mut g);
    assert_eq!(pt(&g, tide), (2, 2));
    for left in [1, 0] {
        until(&mut g, 1, TurnStep::Upkeep);
        until(&mut g, 0, TurnStep::Draw);
        assert!(left == 0 || pt(&g, tide) == (1, 1));
    }
    assert!(in_graveyard(&g, 0, tide));
}

/// CR 702.88b — a rebound cast pays what taxes it.
#[test]
fn cr_702_88b_thalia_taxes_a_rebound() {
    for (thalia, n) in [(false, 4), (true, 2)] {
        let mut g = pod(2);
        let was = life(&g, 1);
        cast(&mut g, catalog::staggershock(), &[face(1)]);
        if thalia {
            ready(&mut g, 1, catalog::thalia_guardian_of_thraben());
        }
        g.players[0].mana_pool.empty();
        script(&mut g, [yes(), DecisionAnswer::Target(face(1))]);
        upkeep(&mut g, 0);
        settle(&mut g);
        assert_eq!(was - life(&g, 1), n);
    }
}

/// CR 702.117a — surge counts a teammate's spell.
#[test]
fn cr_702_117a_a_teammates_surge() {
    for team in [false, true] {
        let mut g = pod(4);
        if team {
            g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();
        }
        cast_by(&mut g, 1, catalog::lightning_bolt(), &[face(2)]);
        let draw = hand(&mut g, 0, catalog::comparative_analysis());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let surge = GameAction::CastSpellAlternative { card_id: draw, pitch_card: None, target: Some(face(0)), additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(g.perform_action(surge).is_ok(), team);
    }
}

/// CR 202.3d, 702.102b, 709.4 — a fused spell is both halves at once.
#[test]
fn cr_702_102b_turn_and_burn_together() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let card = hand(&mut g, 0, catalog::turn_burn());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    let mut alone = g.clone();
    let turn = GameAction::CastSpell { card_id: card, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None };
    alone.perform_action(turn).unwrap();
    assert!(!may_cast(&alone, 1, catalog::disdainful_stroke(), &[perm(card)]), "mana value 3");
    let fuse = GameAction::CastSplitFused { card_id: card, target: Some(perm(bear)), additional_targets: vec![perm(bear)], mode: None, x_value: None };
    g.perform_action(fuse).expect("fused");
    assert!(may_cast(&g, 1, catalog::disdainful_stroke(), &[perm(card)]), "mana value 5");
    // Both colors: a blue spell for a Pyroblast, a red one for a Hydroblast.
    for blast in [catalog::red_elemental_blast as Card, catalog::blue_elemental_blast] {
        let mut h = g.clone();
        flood(&mut h, 1);
        let id = hand(&mut h, 1, blast());
        h.priority.player_with_priority = 1;
        let any = (0..2).any(|m| h.clone().perform_action(GameAction::CastSpell { card_id: id, target: Some(perm(card)), additional_targets: vec![], mode: Some(m), x_value: None }).is_ok());
        assert!(any);
    }
}

/// CR 702.128b, 707.9 — an embalmed Vizier is a Zombie of whatever it copies.
#[test]
fn cr_702_128b_an_embalmed_vizier() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let vizier = bury(&mut g, 0, catalog::vizier_of_many_faces());
    script(&mut g, [DecisionAnswer::Cards(vec![wurm])]);
    assert!(act(&mut g, GameAction::ActivateAbility { card_id: vizier, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }));
    settle(&mut g);
    let token = tokens(&g, 0)[0];
    let c = g.computed_permanent(token).unwrap();
    assert_eq!((name(&g, token), c.colors.iter().collect::<Vec<_>>()), ("Craw Wurm", vec![Color::White]), "{}", asked(&g));
    assert!(c.subtypes().creature_types.contains(&crabomination::card::CreatureType::Zombie));
    assert_eq!(g.battlefield_find(token).unwrap().definition.cost.cmc(), 0);
}

/// CR 702.72c — "championed with this creature".
#[test]
fn cr_702_72c_a_clique_championing() {
    let mut g = pod(2);
    let (fae, land) = (ready(&mut g, 0, catalog::spellstutter_sprite()), ready(&mut g, 1, catalog::forest()));
    script(&mut g, [DecisionAnswer::Cards(vec![fae]), DecisionAnswer::Target(face(1))]);
    let clique = cast(&mut g, catalog::mistbind_clique(), &[]);
    settle(&mut g);
    assert!(exiled(&g, fae) && tapped(&g, land), "{}", asked(&g));
    destroy(&mut g, clique);
    assert!(on_board(&g, fae));
}

/// CR 702.55b — the creature a card haunts is the one targeted, whatever it is when it dies.
#[test]
fn cr_702_55b_haunted_to_the_end() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let bat = ready(&mut g, 0, catalog::blind_hunter());
    script(&mut g, [DecisionAnswer::Target(perm(bear)), DecisionAnswer::Target(face(1)), DecisionAnswer::Target(face(1))]);
    destroy(&mut g, bat);
    assert!(exiled(&g, bat), "{}", asked(&g));
    let was = life(&g, 1);
    destroy(&mut g, bear);
    assert_eq!(was - life(&g, 1), 2);
}

/// CR 702.51c — "creature that convoked it" is each that was tapped for it.
#[test]
fn cr_702_51c_convoked_by_three() {
    let mut g = pod(2);
    let herd: Vec<_> = (0..3).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    let dino = hand(&mut g, 0, catalog::ancient_imperiosaur());
    assert!(act(&mut g, GameAction::CastSpellConvoke { card_id: dino, target: None, additional_targets: vec![], mode: None, x_value: None, convoke_creatures: herd }));
    assert_eq!(pt(&g, dino), (12, 12));
}

/// CR 702.168e — X of a disguise cost is the X of what turning it up does.
#[test]
fn cr_702_168e_a_vindicators_x() {
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm()));
    let angel = hand(&mut g, 0, catalog::aurelias_vindicator());
    assert!(act(&mut g, GameAction::CastFaceDown { card_id: angel }));
    script(&mut g, [DecisionAnswer::Target(perm(a)), DecisionAnswer::Target(perm(b))]);
    assert!(act(&mut g, GameAction::TurnFaceUpForX { card_id: angel, x_value: 2 }));
    settle(&mut g);
    assert!(exiled(&g, a) && exiled(&g, b), "{}", asked(&g));
    destroy(&mut g, angel);
    assert!(in_hand(&g, 1, a) && in_hand(&g, 1, b));
}

/// CR 702.170f — a card plotted off the library.
#[test]
fn cr_702_170f_plotted_from_the_top() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::fblthp_lost_on_the_range());
    let bear = on_top(&mut g, 0, catalog::grizzly_bears());
    assert!(act(&mut g, GameAction::Plot { card_id: bear }));
    assert!(exiled(&g, bear));
    let back = GameAction::CastPlotted { card_id: bear, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(!act(&mut g.clone(), back.clone()), "a later turn");
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(act(&mut g, back) && on_board(&g, bear));
}

/// CR 702.188a — web-slinging takes a tapped creature home.
#[test]
fn cr_702_188a_slung_by_a_tapped_one() {
    for rested in [false, true] {
        let mut g = pod(2);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        g.battlefield_find_mut(bear).unwrap().tapped = rested;
        let spider = hand(&mut g, 0, catalog::spider_man_india());
        let sling = GameAction::CastSpellAlternative { card_id: spider, pitch_card: Some(bear), target: None, additional_targets: vec![], mode: None, x_value: None };
        assert_eq!(act(&mut g, sling), rested);
        assert_eq!(in_hand(&g, 0, bear), rested);
    }
}

/// CR 701.67b — what's tapped for a waterbend cost pays for that part alone.
#[test]
fn cr_701_67b_five_helpers_and_two_islands() {
    let mut g = pod(2);
    let helpers: Vec<_> = (0..6).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    let foe = ready(&mut g, 1, catalog::craw_wurm());
    let whip = hand(&mut g, 0, catalog::water_whip());
    g.priority.player_with_priority = 0;
    for (mana, ok) in [(1, false), (2, true)] {
        let mut g = g.clone();
        g.players[0].mana_pool.empty();
        g.players[0].mana_pool.add(Color::Blue, mana);
        let cast = GameAction::CastSpellWaterbend { card_id: whip, target: Some(perm(foe)), additional_targets: vec![], mode: None, x_value: None, helpers: helpers[..5].to_vec() };
        assert_eq!(g.perform_action(cast).is_ok(), ok);
    }
}

/// CR 701.44d — creatures that explore at once do it one by one, each with the card then on top.
#[test]
fn cr_701_44d_two_explorers() {
    use crabomination::card::SelectionRequirement as R;
    let mut g = pod(2);
    let bears = [0; 2].map(|_| ready(&mut g, 0, catalog::grizzly_bears()));
    let spell = on_top(&mut g, 0, catalog::craw_wurm());
    let land = on_top(&mut g, 0, catalog::forest());
    script(&mut g, [DecisionAnswer::ScryOrder { kept_top: vec![spell], bottom: vec![] }]);
    let all = Selector::EachPermanent(R::Creature.and(R::ControlledByYou));
    resolve(&mut g, &Effect::Explore { who: all }, bears[0], 0);
    assert!(in_hand(&g, 0, land));
    assert_eq!(bears.iter().map(|&b| count(&g, b, PLUS)).sum::<u32>(), 1);
}
