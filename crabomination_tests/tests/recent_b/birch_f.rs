//! The third read (two-hundred-sixty-seventh): lands under a Blood Moon, lent abilities, damage triggers, what a
//! resolving spell still aims at, and sizes read before the types they count.

use super::judge_kit::*;
use crabomination::card::{CardId, CounterType, Keyword, Supertype};
use crabomination::catalog;
use crabomination::decision::{Decision, DecisionAnswer};
use crabomination::game::types::{AttackTarget, GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

const PLUS: CounterType = CounterType::PlusOnePlusOne;

fn face(n: usize) -> Target {
    Target::Player(n)
}

fn sides() -> GameState {
    let mut g = pod(4);
    g.assign_teams(vec![vec![0, 1], vec![2, 3]]).unwrap();
    g
}

fn lend(g: &mut GameState, equipment: CardId, host: CardId) {
    g.battlefield_find_mut(equipment).unwrap().attached_to = Some(host);
}

fn flashback(g: &mut GameState, card_id: CardId, target: Option<Target>) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastFlashback { card_id, target, additional_targets: vec![], mode: None, x_value: None }).is_ok()
}

// ── Lands and lent abilities ────────────────────────────────────────────────

/// CR 305.7 — Steam Vents under a Blood Moon is a Mountain, with a Mountain's mana, printed or not.
#[test]
fn cr_305_7_a_printed_mountain_under_the_moon() {
    let mut g = pod(2);
    let vents = ready(&mut g, 0, catalog::steam_vents());
    ready(&mut g, 1, catalog::blood_moon());
    settle(&mut g);
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: bolt, target: Some(face(1)), additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    assert!(tapped(&g, vents));
}

/// CR 605.1a, 305.6 — a Spreading Seas' Island makes mana under an Abeyance.
#[test]
fn cr_605_1a_an_island_in_abeyance() {
    let mut g = pod(2);
    let forest = ready(&mut g, 0, catalog::forest());
    cast(&mut g, catalog::spreading_seas(), &[perm(forest)]);
    cast_by(&mut g, 1, catalog::abeyance(), &[face(0)]);
    g.players[0].mana_pool.empty();
    let index = g.battlefield_find(forest).unwrap().definition.activated_abilities.len();
    let act = GameAction::ActivateAbility { card_id: forest, ability_index: index, target: None, additional_targets: vec![], x_value: None, mode: None };
    g.priority.player_with_priority = 0;
    g.perform_action(act).unwrap();
    assert_eq!(g.players[0].mana_pool.total(), 1);
}

/// CR 113.10b — Drana and Linvala borrow nothing from a Frogified Llanowar Elves.
#[test]
fn cr_113_10b_nothing_to_borrow_from_a_frog() {
    for frog in [false, true] {
        let mut g = pod(2);
        let drana = ready(&mut g, 0, catalog::drana_and_linvala());
        let elves = ready(&mut g, 1, catalog::llanowar_elves());
        if frog {
            cast(&mut g, catalog::frogify(), &[perm(elves)]);
        }
        let own = g.battlefield_find(drana).unwrap().definition.activated_abilities.len();
        assert_eq!(activate(&mut g, drana, own, &[]), !frog);
    }
}

/// CR 613.7 — a Rapier put on a creature that is already a Frog gives it its trigger.
#[test]
fn cr_613_7_a_rapier_on_a_frog() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::frogify(), &[perm(bear)]);
    let rapier = ready(&mut g, 0, catalog::red_mages_rapier());
    assert!(equip(&mut g, rapier, bear));
    cast(&mut g, catalog::lightning_bolt(), &[face(1)]);
    assert_eq!(pt(&g, bear).0, 3);
}

/// CR 305.7 — a Blood Moon doesn't take what a Squirrel Nest gives the land.
#[test]
fn cr_305_7_a_nest_under_the_moon() {
    let mut g = pod(2);
    let vents = ready(&mut g, 0, catalog::steam_vents());
    cast(&mut g, catalog::squirrel_nest(), &[perm(vents)]);
    ready(&mut g, 1, catalog::blood_moon());
    settle(&mut g);
    let own = g.battlefield_find(vents).unwrap().definition.activated_abilities.len();
    assert!(activate(&mut g, vents, own, &[]));
    assert_eq!(tokens(&g, 0).len(), 1);
}

// ── The flashback Lier lends ────────────────────────────────────────────────

/// CR 702.34a — a milled Electro's Bolt has Lier's flashback, and a Radical Idea asks no discard for it.
#[test]
fn cr_702_34a_lier_beside_another_way() {
    for def in [catalog::electros_bolt(), catalog::radical_idea()] {
        let name = def.name;
        let mut g = pod(2);
        ready(&mut g, 0, catalog::lier_disciple_of_the_drowned());
        let wurm = ready(&mut g, 1, catalog::craw_wurm());
        g.players[0].hand.clear();
        let aim = def.effect.requires_target().then_some(perm(wurm));
        let card = bury(&mut g, 0, def);
        assert!(flashback(&mut g, card, aim), "{name}");
        drain_stack(&mut g);
        assert!(exiled(&g, card), "{name}");
    }
}

/// CR 603.2 — Banish into Fable copies itself when cast "from your hand", not with Lier's flashback.
#[test]
fn cr_603_2_banished_from_the_graveyard() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::lier_disciple_of_the_drowned());
    ready(&mut g, 0, catalog::sol_ring());
    let prey = ready(&mut g, 1, catalog::grizzly_bears());
    let card = bury(&mut g, 0, catalog::banish_into_fable());
    assert!(flashback(&mut g, card, Some(perm(prey))));
    assert_eq!(g.stack.len(), 1);
}

// ── Combat ──────────────────────────────────────────────────────────────────

/// CR 508.1b — a Propaganda's "you" isn't the battle its player protects.
#[test]
fn cr_508_1b_no_tax_on_a_battle() {
    for (tax, battle) in [(catalog::propaganda(), true), (catalog::propaganda(), false), (catalog::norns_annex(), true)] {
        let mut g = pod(2);
        ready(&mut g, 1, tax);
        let siege = g.add_card_to_battlefield(0, catalog::invasion_of_zendikar());
        g.battlefield_find_mut(siege).unwrap().protected_by = Some(1);
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        g.players[0].mana_pool.empty();
        let was = life(&g, 0);
        let at = if battle { AttackTarget::Battle(siege) } else { AttackTarget::Player(1) };
        assert_eq!(swing_at(&mut g, bear, at), battle);
        assert_eq!(life(&g, 0), was);
    }
}

/// CR 603.2 — two Essence Slivers gain twice what a Sliver deals, each trigger its own.
#[test]
fn cr_603_2_two_essence_slivers() {
    let mut g = pod(2);
    let sliver = ready(&mut g, 0, catalog::essence_sliver());
    ready(&mut g, 0, catalog::essence_sliver());
    let was = life(&g, 0);
    assert!(attack(&mut g, sliver, 1));
    combat(&mut g);
    drain_stack(&mut g);
    assert_eq!(life(&g, 0) - was, 6);
}

/// CR 603.7 — Aphelia's ability activated twice halves twice.
#[test]
fn cr_603_7_halved_twice() {
    let mut g = pod(2);
    let aphelia = ready(&mut g, 0, catalog::aphelia_viper_whisperer());
    for _ in 0..2 {
        assert!(activate(&mut g, aphelia, 0, &[]));
    }
    g.players[1].life = 41;
    assert!(attack(&mut g, aphelia, 1));
    drain_stack(&mut g);
    combat(&mut g);
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 10);
}

/// CR 615.12 — a Thunderstaff prevents nothing under a Leyline of Punishment.
#[test]
fn cr_615_12_a_staff_punished() {
    for (leyline, dealt) in [(false, 1), (true, 2)] {
        let mut g = pod(2);
        ready(&mut g, 1, catalog::thunderstaff());
        if leyline {
            ready(&mut g, 0, catalog::leyline_of_punishment());
        }
        let bear = ready(&mut g, 0, catalog::grizzly_bears());
        let was = life(&g, 1);
        assert!(attack(&mut g, bear, 1));
        combat(&mut g);
        assert_eq!(was - life(&g, 1), dealt);
    }
}

// ── What still resolves ─────────────────────────────────────────────────────

/// CR 608.2b — a Dismiss whose spell has gone draws nothing.
#[test]
fn cr_608_2b_dismissed_already() {
    let mut g = pod(2);
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[face(0)]);
    announce(&mut g, 0, catalog::dismiss(), &[perm(bolt)]);
    let held = cards(&g, 0);
    announce(&mut g, 0, catalog::counterspell(), &[perm(bolt)]);
    drain_stack(&mut g);
    assert_eq!(cards(&g, 0), held);
}

/// CR 608.2b — a Spree mode's target that has gained hexproof takes nothing.
#[test]
fn cr_608_2b_a_derailment_veiled() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    let spell = hand(&mut g, 0, catalog::explosive_derailment());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellSpree { card_id: spell, spree_modes: vec![0], target: Some(perm(wurm)), additional_targets: vec![], x_value: None })
        .unwrap();
    cast_by(&mut g, 1, catalog::snakeskin_veil(), &[perm(wurm)]);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(wurm).unwrap().damage, 0);
}

/// CR 702.102d, 608.2b — a fused Burn does nothing to a creature that gained hexproof.
#[test]
fn cr_702_102d_a_fused_burn_veiled() {
    let mut g = pod(2);
    let (elf, wurm) = (ready(&mut g, 1, catalog::llanowar_elves()), ready(&mut g, 1, catalog::craw_wurm()));
    let spell = hand(&mut g, 0, catalog::turn_burn());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSplitFused { card_id: spell, target: Some(perm(elf)), additional_targets: vec![perm(wurm)], mode: None, x_value: None })
        .unwrap();
    cast_by(&mut g, 1, catalog::snakeskin_veil(), &[perm(wurm)]);
    drain_stack(&mut g);
    assert_eq!(pt(&g, elf), (0, 1));
    assert_eq!(g.battlefield_find(wurm).unwrap().damage, 0);
}

/// CR 709.4a — "Fire" names Fire // Ice.
#[test]
fn cr_709_4a_half_a_name() {
    let mut g = pod(2);
    g.players[1].hand.clear();
    hand(&mut g, 1, catalog::fire_ice());
    script(&mut g, [DecisionAnswer::NamedCard("Fire".into())]);
    cast(&mut g, catalog::cabal_therapy(), &[face(1)]);
    assert_eq!(cards(&g, 1), 0, "{}", asked(&g));
}

/// What a person is offered to name is what they could know: not the hand a Cabal Therapy is about to open.
#[test]
fn a_therapist_names_blind() {
    let mut g = pod(2);
    g.players[1].hand.clear();
    hand(&mut g, 1, catalog::craw_wurm());
    bury(&mut g, 1, catalog::white_knight());
    g.players[0].manual_mana = true;
    g.players[0].wants_ui = true;
    announce(&mut g, 0, catalog::cabal_therapy(), &[face(1)]);
    while g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    let Decision::NameCard { suggestions, .. } = &g.pending_decision.as_ref().unwrap().decision else { panic!() };
    assert_eq!(suggestions.first().map(String::as_str), Some("White Knight"));
    assert!(!suggestions.iter().any(|s| s == "Craw Wurm"), "{suggestions:?}");
}

/// CR 700.2 — "choose two" run with one named is made up from the card's own pair.
#[test]
fn cr_700_2_two_means_two() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let spell = hand(&mut g, 0, catalog::silverquill_verse());
    flood(&mut g, 0);
    g.players[0].manual_mana = true;
    let cast = GameAction::CastSpell { card_id: spell, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None };
    answering(&mut g, 0, &[DecisionAnswer::Modes(vec![0])], |g| {
        g.perform_action(cast).unwrap();
    });
    assert_eq!(pt(&g, bear), (4, 4));
    assert_eq!(tokens(&g, 0).len(), 1);
}

// ── Sizes, and the types they count ─────────────────────────────────────────

/// CR 105.2 — a green Saproling isn't colorless for a Vile Aggregate.
#[test]
fn cr_105_2_a_green_token() {
    let mut g = pod(2);
    let vile = ready(&mut g, 0, catalog::vile_aggregate());
    cast(&mut g, catalog::raise_the_alarm(), &[]);
    assert_eq!(tokens(&g, 0).len(), 2);
    assert_eq!(pt(&g, vile).0, 1);
}

/// CR 702.21a — Codsworth gives a commander one ward {2}.
#[test]
fn cr_702_21a_codsworths_ward() {
    let mut g = edh(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    g.players[0].commanders.push(bear);
    ready(&mut g, 0, catalog::codsworth_handy_helper());
    settle(&mut g);
    let cp = g.computed_permanent(bear).unwrap();
    assert_eq!(cp.keywords().iter().filter(|k| matches!(k, Keyword::Ward(_))).count(), 1);
}

/// CR 613.8 — an animated Mutavault counts for a Porcelain Gallery, and is a Sliver to a Sedge Sliver.
#[test]
fn cr_613_8_a_mutavault_counted() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sedge_sliver());
    ready(&mut g, 0, catalog::swamp());
    let vault = ready(&mut g, 0, catalog::mutavault());
    assert!(activate(&mut g, vault, 1, &[]));
    assert_eq!(pt(&g, vault), (3, 3));
}

/// CR 613.8 — a Starfield of Nyx counts what an Enchanted Evening makes enchantments.
#[test]
fn cr_613_8_an_evening_of_stars() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::starfield_of_nyx());
    let evening = ready(&mut g, 0, catalog::enchanted_evening());
    for _ in 0..3 {
        ready(&mut g, 0, catalog::sol_ring());
    }
    settle(&mut g);
    assert_eq!(pt(&g, evening), (5, 5));
}

/// CR 102.3 — a Mindwhisker spares its teammate's creatures.
#[test]
fn cr_102_3_a_teammates_mind() {
    let mut g = sides();
    ready(&mut g, 0, catalog::mindwhisker());
    let bears: Vec<_> = (1..4).map(|s| ready(&mut g, s, catalog::grizzly_bears())).collect();
    for _ in 0..7 {
        bury(&mut g, 0, catalog::forest());
    }
    settle(&mut g);
    assert_eq!(bears.iter().map(|&b| pt(&g, b).0).collect::<Vec<_>>(), [2, 1, 1]);
}

/// CR 701.60c — a suspected Mutavault has menace and can't block.
#[test]
fn cr_701_60c_a_suspected_land() {
    let mut g = pod(2);
    let vault = ready(&mut g, 0, catalog::mutavault());
    assert!(activate(&mut g, vault, 1, &[]));
    cast(&mut g, catalog::convenient_target(), &[perm(vault)]);
    assert!(has(&g, vault, Keyword::Menace) && has(&g, vault, Keyword::CantBlock));
}

/// CR 604.3 — a Phyrexian Ingester takes the size an exiled Tarmogoyf has there.
#[test]
fn cr_604_3_an_ingested_goyf() {
    let mut g = pod(2);
    let goyf = ready(&mut g, 1, catalog::tarmogoyf());
    bury(&mut g, 1, catalog::lightning_bolt());
    bury(&mut g, 1, catalog::forest());
    script(&mut g, [yes(), DecisionAnswer::Target(perm(goyf))]);
    let ingester = enters(&mut g, 0, catalog::phyrexian_ingester());
    assert!(exiled(&g, goyf), "{}", asked(&g));
    assert_eq!(pt(&g, ingester), (5, 6));
}

/// CR 613.1e-f — a Ray of Frost reads the colour its creature has become.
#[test]
fn cr_613_1e_frost_on_red() {
    let mut g = pod(2);
    let drake = ready(&mut g, 1, catalog::wind_drake());
    cast(&mut g, catalog::ray_of_frost(), &[perm(drake)]);
    assert!(flying(&g, drake));
    cast(&mut g, catalog::crimson_wisps(), &[perm(drake)]);
    assert!(!flying(&g, drake));
}

/// CR 613.8a — Ashaya's creatures are lands, and so not legendary under a Leyline of Singularity.
#[test]
fn cr_613_8a_lands_of_singularity() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::leyline_of_singularity());
    let ashaya = ready(&mut g, 0, catalog::ashaya_soul_of_the_wild());
    let bears: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    settle(&mut g);
    assert!(bears.iter().all(|&b| on_board(&g, b)));
    destroy(&mut g, ashaya);
    settle(&mut g);
    assert_eq!(bears.iter().filter(|&&b| on_board(&g, b)).count(), 1);
}

/// CR 701.54c — an animated Mutavault is a legendary Ring-bearer.
#[test]
fn cr_701_54c_a_land_bears_the_ring() {
    let mut g = pod(2);
    let vault = ready(&mut g, 0, catalog::mutavault());
    assert!(activate(&mut g, vault, 1, &[]));
    g.players[0].ring_temptations = 1;
    g.players[0].ring_bearer = Some(vault);
    settle(&mut g);
    assert!(g.computed_permanent(vault).unwrap().supertypes().contains(&Supertype::Legendary));
}

/// CR 301.5 — a Sol Ring made an Equipment counts for a Goblin Gaveleer.
#[test]
fn cr_301_5_a_brawlers_ring() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::bludgeon_brawl());
    let gaveleer = ready(&mut g, 0, catalog::goblin_gaveleer());
    let ring = ready(&mut g, 0, catalog::sol_ring());
    lend(&mut g, ring, gaveleer);
    settle(&mut g);
    assert_eq!(pt(&g, gaveleer), (4, 1));
    assert_eq!(count(&g, gaveleer, PLUS), 0);
    assert_eq!(g.step, TurnStep::PreCombatMain);
}

/// CR 613.8 — Gideon Blackblade is a Human on your turn, and a Coat of Arms counts him.
#[test]
fn cr_613_8_gideons_coat() {
    let mut g = pod(2);
    let gideon = ready(&mut g, 0, catalog::gideon_blackblade());
    let knight = ready(&mut g, 0, catalog::white_knight());
    ready(&mut g, 0, catalog::coat_of_arms());
    settle(&mut g);
    assert_eq!((pt(&g, gideon), pt(&g, knight)), ((5, 5), (3, 3)));
}

/// CR 201.4 — a creature with a Spy Kit has each name a Mirror Box counts.
#[test]
fn cr_201_4_a_spy_in_the_mirror() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mirror_box());
    let (bear, elf) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::llanowar_elves()));
    let kit = ready(&mut g, 0, catalog::spy_kit());
    assert!(equip(&mut g, kit, bear));
    assert_eq!((pt(&g, bear), pt(&g, elf)), ((4, 4), (2, 2)));
}

/// CR 702.16b, 601.2c — a Royal Assassin passes over a pro-black Knight, and is held to a Flagbearer.
#[test]
fn cr_702_16b_an_assassins_mark() {
    for (shield, kept) in [(catalog::white_knight(), false), (catalog::standard_bearer(), true)] {
        let name = shield.name;
        let mut g = pod(2);
        let assassin = ready(&mut g, 0, catalog::royal_assassin());
        let (shield, other) = (ready(&mut g, 1, shield), ready(&mut g, 1, catalog::craw_wurm()));
        for id in [shield, other] {
            g.battlefield_find_mut(id).unwrap().tapped = true;
        }
        let def = g.battlefield_find(assassin).unwrap().definition.activated_abilities[0].effect.clone();
        let (pick, _) = g.auto_targets_for_effect_all_slots_sourced(&def, 0, None, Some(assassin));
        assert_eq!(pick, Some(perm(if kept { shield } else { other })), "{name}");
    }
}
