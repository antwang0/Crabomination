//! `decks::cmdr_dec23_b` — Commander cards past EDHREC rank 27,500, and the
//! rules pieces they brought.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, CreatureType, Keyword, LandType};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

use super::cmdr_kit::*;

type Factory = fn() -> CardDefinition;
const M1: CounterType = CounterType::MinusOneMinusOne;
const P1: CounterType = CounterType::PlusOnePlusOne;
const NO: DecisionAnswer = DecisionAnswer::Bool(false);

fn types(g: &GameState, id: CardId) -> Vec<CreatureType> {
    g.computed_permanent(id).unwrap().subtypes().creature_types.to_vec()
}

fn name(g: &GameState, id: CardId) -> &'static str {
    g.battlefield_find(id).unwrap().definition.name
}

fn delirium(g: &mut GameState) {
    for def in [catalog::grizzly_bears(), catalog::shock(), catalog::island(), catalog::sol_ring()] {
        bury(g, 0, def);
    }
}

/// CR 404.3 — the graveyard is a pile: what lies above a card is what went in after it.
#[test]
fn cr_404_3_cards_above_in_a_graveyard() {
    // Nether Shadow under three creature cards, however mixed the pile.
    for above in [2, 3] {
        let mut g = pod(2);
        bury(&mut g, 0, catalog::grizzly_bears());
        let shadow = bury(&mut g, 0, catalog::nether_shadow());
        for _ in 0..above {
            bury(&mut g, 0, catalog::island());
            bury(&mut g, 0, catalog::grizzly_bears());
        }
        script(&mut g, [yes()]);
        upkeep(&mut g, 0);
        assert_eq!(on_board(&g, shadow), above == 3);
    }
    // Ashen Ghoul: the same pile, its own upkeep.
    let mut g = pod(2);
    let ghoul = bury(&mut g, 0, catalog::ashen_ghoul());
    for _ in 0..3 {
        bury(&mut g, 0, catalog::grizzly_bears());
    }
    assert!(!activate(&mut g, ghoul, 0, &[]), "only during your upkeep");
    g.step = TurnStep::Upkeep;
    assert!(activate(&mut g, ghoul, 0, &[]) && on_board(&g, ghoul));
    // "Directly above": the one card, and only a creature.
    for (above, back) in [
        (vec![catalog::grizzly_bears()], true),
        (vec![catalog::island(), catalog::grizzly_bears()], false),
        (vec![], false),
    ] {
        let mut g = pod(2);
        let horror = bury(&mut g, 0, catalog::krovikan_horror());
        for def in &above {
            bury(&mut g, 0, def.clone());
        }
        script(&mut g, [yes()]);
        end_step(&mut g, 1);
        assert_eq!(in_hand(&g, 0, horror), back, "each end step, not just yours");
        let mut g = pod(2);
        let spark = bury(&mut g, 0, catalog::death_spark());
        for def in above {
            bury(&mut g, 0, def);
        }
        flood(&mut g, 0);
        script(&mut g, [yes()]);
        upkeep(&mut g, 0);
        assert_eq!(in_hand(&g, 0, spark), back);
    }
}

/// CR 508.1c / 509.1b — a creature that attacks or blocks only beside others.
#[test]
fn cr_508_1c_orcish_conscripts_want_company() {
    let mut g = pod(2);
    let orc = ready(&mut g, 0, catalog::orcish_conscripts());
    let bears: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    assert!(!attack(&mut g.clone(), orc, 1));
    assert!(!attack_all(&mut g.clone(), &[(orc, 1), (bears[0], 1)]), "one other isn't two");
    assert!(attack_all(&mut g, &[(orc, 1), (bears[0], 1), (bears[1], 1)]));
    // Blocking: Craven Hulk needs one more blocker, the Conscripts two.
    for (def, need) in [(catalog::craven_hulk as Factory, 1), (catalog::orcish_conscripts, 2)] {
        let mut g = pod(2);
        let raider = ready(&mut g, 0, catalog::craw_wurm());
        let shy = ready(&mut g, 1, def());
        let mates: Vec<_> = (0..2).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
        assert!(attack(&mut g, raider, 1));
        for with in 0..=2 {
            let mut pairs = vec![(shy, raider)];
            pairs.extend(mates.iter().take(with).map(|&m| (m, raider)));
            assert_eq!(block(&mut g.clone(), &pairs), with >= need, "{} with {with}", def().name);
        }
    }
}

/// CR 508.1a — Orgg looks at the board it is sent into.
#[test]
fn cr_508_1a_orgg_reads_each_defender() {
    for def in [catalog::orgg as Factory, catalog::goblin_mutant] {
        let mut g = pod(3);
        let orgg = ready(&mut g, 0, def());
        let guard = ready(&mut g, 1, catalog::hill_giant());
        ready(&mut g, 2, catalog::grizzly_bears());
        assert!(!attack(&mut g.clone(), orgg, 1), "{}", def().name);
        assert!(attack(&mut g.clone(), orgg, 2), "{}", def().name);
        g.battlefield_find_mut(guard).unwrap().tapped = true;
        assert!(attack(&mut g, orgg, 1), "a tapped giant doesn't scare it");
        let mut g = pod(2);
        let (a, b) = (ready(&mut g, 0, catalog::hill_giant()), ready(&mut g, 1, def()));
        assert!(attack(&mut g, a, 1) && !block(&mut g, &[(b, a)]));
    }
}

/// CR 701.30 — "whenever you clash" sees a loss too, and a win is worth more.
#[test]
fn cr_701_30_whenever_you_clash() {
    for wins in [false, true] {
        let mut g = pod(2);
        for (seat, big) in [(0, wins), (1, !wins)] {
            g.players[seat].library.clear();
            for _ in 0..3 {
                g.add_card_to_library(seat, if big { catalog::craw_wurm() } else { catalog::island() });
            }
        }
        ready(&mut g, 0, catalog::rebellion_of_the_flamekin());
        ready(&mut g, 0, catalog::entangling_trap());
        let foe = ready(&mut g, 1, catalog::hill_giant());
        let oak = ready(&mut g, 0, catalog::sentry_oak());
        flood(&mut g, 0);
        script(&mut g, [yes(), NO, NO, yes()]);
        begin(&mut g, 0, TurnStep::BeginCombat);
        assert_eq!((pt(&g, oak), has(&g, oak, Keyword::Defender)), (if wins { (5, 5) } else { (3, 5) }, !wins));
        assert!(tapped(&g, foe));
        let made = tokens(&g, 0);
        assert_eq!((made.len(), has(&g, made[0], Keyword::Haste)), (1, wins));
        g.active_player_idx = 1;
        g.do_untap();
        assert_eq!(tapped(&g, foe), wins, "held down only by a win");
    }
}

/// CR 107.4 — chroma counts symbols, not colors.
#[test]
fn chroma_counts_mana_symbols() {
    let mut g = pod(2);
    let shop = ready(&mut g, 0, catalog::fiery_bombardment());
    let orgg = ready(&mut g, 0, catalog::orgg());
    assert!(activate(&mut g, shop, 0, &[Target::Player(1)]));
    assert_eq!((life(&g, 1), on_board(&g, orgg)), (18, false), "{{3}}{{R}}{{R}}");
    let stalker = ready(&mut g, 0, catalog::umbra_stalker());
    bury(&mut g, 0, catalog::umbra_stalker());
    bury(&mut g, 0, catalog::walking_corpse());
    assert_eq!(pt(&g, stalker), (4, 4), "three and one; the Orgg has none");
}

/// CR 702.14 — Staff of the Ages blanks every landwalk.
#[test]
fn staff_of_the_ages_sees_through_landwalk() {
    for staff in [false, true] {
        let mut g = pod(2);
        let hippo = ready(&mut g, 0, catalog::bull_hippo());
        let legion = ready(&mut g, 0, catalog::legions_of_lim_dul());
        for land in [catalog::island(), catalog::snow_covered_swamp()] {
            ready(&mut g, 1, land);
        }
        let b = ready(&mut g, 1, catalog::hill_giant());
        if staff {
            ready(&mut g, 1, catalog::staff_of_the_ages());
        }
        assert!(attack_all(&mut g, &[(hippo, 1), (legion, 1)]));
        for a in [hippo, legion] {
            assert_eq!(block(&mut g.clone(), &[(b, a)]), staff);
        }
    }
}

/// CR 702.30a — the Skinned Goblin's {0} is offered for any echo.
#[test]
fn thick_skinned_goblin_waives_echo() {
    for goblin in [false, true] {
        let mut g = pod(2);
        if goblin {
            ready(&mut g, 0, catalog::thick_skinned_goblin());
        }
        let imp = cast(&mut g, catalog::deepcavern_imp(), &[]);
        g.players[0].hand.clear();
        g.players[0].mana_pool = Default::default();
        script(&mut g, [yes()]);
        g.active_player_idx = 0;
        g.step = TurnStep::Upkeep;
        g.process_echo();
        drain_stack(&mut g);
        assert_eq!(on_board(&g, imp), goblin, "no card to discard otherwise");
    }
}

/// CR 603.8 — the tide turns on a state trigger, and the steps between read exactly.
#[test]
fn the_tide_comes_and_goes() {
    let mut g = pod(2);
    let homarid = cast(&mut g, catalog::homarid(), &[]);
    let influence = cast(&mut g, catalog::tidal_influence(), &[]);
    let blue = ready(&mut g, 1, catalog::merfolk_looter());
    assert!(!legal(&g, catalog::tidal_influence(), &[]), "one at a time, anywhere");
    // (counters, the Homarid, a blue creature): the Homarid is blue as well.
    for (tide, body, looter) in [(1, (-1, 1), (-1, 1)), (2, (2, 2), (1, 1)), (3, (5, 3), (3, 1)), (0, (2, 2), (1, 1))] {
        assert_eq!(count(&g, homarid, CounterType::Tide), tide);
        assert_eq!(count(&g, influence, CounterType::Tide), tide);
        assert_eq!((pt(&g, homarid), pt(&g, blue)), (body, looter), "{tide} tide counters");
        upkeep(&mut g, 0);
        g.check_state_based_actions();
        drain_stack(&mut g);
    }
}

#[test]
fn double_faced_cards_turn_over() {
    // At a cost, at sorcery speed.
    for (def, back, stats) in [
        (catalog::order_of_the_mirror as Factory, "Order of the Alabaster Host", (3, 3)),
        (catalog::harried_artisan, "Phyrexian Skyflayer", (3, 4)),
        (catalog::gnottvold_hermit, "Chrome Host Hulk", (5, 5)),
        (catalog::town_gossipmonger, "Incited Rabble", (2, 3)),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        ready(&mut g, 0, catalog::grizzly_bears());
        assert!(activate(&mut g, id, 0, &[]), "{}", def().name);
        assert_eq!((name(&g, id), pt(&g, id)), (back, stats));
    }
    // Werewolves by the spell count (CR 603.4).
    for (def, back) in [
        (catalog::solitary_hunter as Factory, "One of the Pack"),
        (catalog::convicted_killer, "Branded Howler"),
        (catalog::grizzled_outcasts, "Krallenhorde Wantons"),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        upkeep(&mut g, 1);
        assert_eq!(name(&g, id), back);
    }
    let mut g = pod(2);
    let youth = ready(&mut g, 0, catalog::cloistered_youth());
    let sentry = ready(&mut g, 0, catalog::thraben_sentry());
    script(&mut g, [yes(), yes()]);
    upkeep(&mut g, 0);
    end_step(&mut g, 0);
    assert!(name(&g, youth) == "Unholy Fiend" && life(&g, 0) == 19);
    destroy(&mut g, youth);
    assert_eq!((name(&g, sentry), has(&g, sentry, Keyword::Trample)), ("Thraben Militia", true));
    // The Scholar turns on a creature card and back if the Brute stayed home.
    for (def, face) in [(catalog::shock as Factory, "Civilized Scholar"), (catalog::grizzly_bears, "Homicidal Brute")] {
        let mut g = pod(2);
        g.players[0].library.clear();
        g.add_card_to_library(0, def());
        let id = ready(&mut g, 0, catalog::civilized_scholar());
        assert!(activate(&mut g, id, 0, &[]));
        assert_eq!((name(&g, id), tapped(&g, id)), (face, face == "Civilized Scholar"));
        end_step(&mut g, 0);
        assert!(name(&g, id) == "Civilized Scholar" && tapped(&g, id));
    }
    // The Missionaries need an Equipment; the Inquisitors' prisoner comes back.
    let mut g = pod(2);
    let mission = ready(&mut g, 0, catalog::avacynian_missionaries());
    let foe = ready(&mut g, 1, catalog::hill_giant());
    end_step(&mut g, 0);
    assert_eq!(name(&g, mission), "Avacynian Missionaries");
    let sword = ready(&mut g, 0, catalog::bonesplitter());
    g.battlefield_find_mut(sword).unwrap().attached_to = Some(mission);
    script(&mut g, [yes()]);
    end_step(&mut g, 0);
    assert!(name(&g, mission) == "Lunarch Inquisitors" && !on_board(&g, foe));
    destroy(&mut g, mission);
    assert!(g.battlefield.iter().any(|c| c.definition.name == "Hill Giant"));
    // A Hulk sizes another attacker; the Host shrinks its blockers.
    let mut g = pod(2);
    let host = ready(&mut g, 0, catalog::order_of_the_mirror());
    assert!(activate(&mut g, host, 0, &[]));
    let b = ready(&mut g, 1, catalog::hill_giant());
    assert!(attack(&mut g, host, 1) && block(&mut g, &[(b, host)]) && pt(&g, b) == (2, 2));
    // The Cutpurse kills only what bled, and disturbs back for one more life.
    let mut g = pod(2);
    let foe = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::covert_cutpurse(), &[]);
    assert!(on_board(&g, foe));
    cast(&mut g, catalog::shock(), &[perm(foe)]);
    cast(&mut g, catalog::covert_cutpurse(), &[]);
    assert!(!on_board(&g, foe));
}

#[test]
fn sized_by_the_table() {
    let mut g = pod(2);
    for def in [catalog::swamp(), catalog::island(), catalog::island()] {
        ready(&mut g, 0, def);
    }
    let cinders = ready(&mut g, 0, catalog::crowd_of_cinders());
    let surge = ready(&mut g, 0, catalog::soulsurge_elemental());
    let matca = ready(&mut g, 0, catalog::matca_rioters());
    let aven = ready(&mut g, 0, catalog::aven_trailblazer());
    assert_eq!([pt(&g, cinders), pt(&g, surge), pt(&g, matca), pt(&g, aven)], [(1, 1), (4, 1), (2, 2), (2, 2)]);
    // Champion's Drake and a leveler; the Cavalier and a second Knight.
    let drake = ready(&mut g, 0, catalog::champions_drake());
    g.battlefield_find_mut(matca).unwrap().add_counters(CounterType::Level, 2);
    assert_eq!(pt(&g, drake), (1, 1));
    g.battlefield_find_mut(matca).unwrap().add_counters(CounterType::Level, 1);
    assert_eq!(pt(&g, drake), (4, 4));
    let mut g = pod(2);
    let cavalier = cast(&mut g, catalog::swordsworn_cavalier(), &[]);
    assert!(!has(&g, cavalier, Keyword::FirstStrike), "another Knight");
    let second = cast(&mut g, catalog::swordsworn_cavalier(), &[]);
    assert!(has(&g, cavalier, Keyword::FirstStrike) && has(&g, second, Keyword::FirstStrike));
    // The Wolf counts every graveyard; the call it came from is in one.
    let mut g = pod(2);
    bury(&mut g, 1, catalog::sound_the_call());
    cast(&mut g, catalog::sound_the_call(), &[]);
    assert_eq!(pt(&g, tokens(&g, 0)[0]), (3, 3));
    // Counters for colors spent, a Dragon shown, artifacts shown, X.
    let mut g = pod(2);
    let cleric = hand(&mut g, 0, catalog::springmantle_cleric());
    for c in [Color::Green, Color::Red, Color::Blue] {
        g.players[0].mana_pool.add(c, 1);
    }
    g.players[0].mana_pool.add(Color::Green, 2);
    g.perform_action(GameAction::CastSpell {
        card_id: cleric,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!(count(&g, cleric, P1), 3);
    for dragon in [false, true] {
        let mut g = pod(2);
        if dragon {
            ready(&mut g, 0, catalog::shivan_dragon());
        }
        let id = cast(&mut g, catalog::scaleguard_sentinels(), &[]);
        assert_eq!(count(&g, id, P1), u32::from(dragon));
    }
    let mut g = pod(2);
    let ring = hand(&mut g, 0, catalog::sol_ring());
    hand(&mut g, 0, catalog::island());
    script(&mut g, [DecisionAnswer::Cards(vec![ring])]);
    let thresher = cast(&mut g, catalog::arsenal_thresher(), &[]);
    assert_eq!(count(&g, thresher, P1), 1);
    let hydra = hand(&mut g, 0, catalog::balduvian_hydra());
    assert!(cast_x(&mut g, hydra, &[], Some(3), None) && pt(&g, hydra) == (3, 1));
    assert!(activate(&mut g, hydra, 0, &[]) && pt(&g, hydra) == (2, 1));
    assert!(!activate(&mut g, hydra, 1, &[]), "only during your upkeep");
    // Vodalian Mindsinger: two counters a kick, and a lover smaller than itself.
    let mut g = pod(2);
    let (small, big) = (ready(&mut g, 1, catalog::llanowar_elves()), ready(&mut g, 1, catalog::hill_giant()));
    let singer = cast(&mut g, catalog::vodalian_mindsinger(), &[]);
    assert_eq!((pt(&g, singer), g.battlefield_find(small).unwrap().controller), ((2, 2), 0));
    assert_eq!(g.battlefield_find(big).unwrap().controller, 1);
    // Canker Abomination withers with the chosen opponent's board.
    let mut g = pod(2);
    for _ in 0..2 {
        ready(&mut g, 1, catalog::grizzly_bears());
    }
    let canker = cast(&mut g, catalog::canker_abomination(), &[]);
    assert_eq!((count(&g, canker, M1), pt(&g, canker)), (2, (4, 4)));
}

#[test]
fn attack_restrictions_that_lift() {
    let mut g = pod(2);
    let snapper = ready(&mut g, 0, catalog::silburlind_snapper());
    let terror = ready(&mut g, 0, catalog::deep_sea_terror());
    let whim = ready(&mut g, 0, catalog::whimwader());
    for id in [snapper, terror, whim] {
        assert!(!attack(&mut g.clone(), id, 1), "{}", name(&g, id));
    }
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    for _ in 0..6 {
        bury(&mut g, 0, catalog::island());
    }
    ready(&mut g, 1, catalog::merfolk_looter());
    for id in [snapper, terror, whim] {
        assert!(attack(&mut g.clone(), id, 1), "{}", name(&g, id));
    }
    let mut g = pod(2);
    let geist = ready(&mut g, 0, catalog::geist_of_the_lonely_vigil());
    let spirit = ready(&mut g, 0, catalog::steelclad_spirit());
    let folk = ready(&mut g, 0, catalog::wishful_merfolk());
    for id in [geist, spirit, folk] {
        assert!(!attack(&mut g.clone(), id, 1), "{}", name(&g, id));
    }
    delirium(&mut g);
    cast(&mut g, catalog::touch_of_the_eternal(), &[]);
    assert!(activate(&mut g, folk, 0, &[]) && types(&g, folk) == [CreatureType::Human]);
    for id in [geist, spirit, folk] {
        assert!(attack(&mut g.clone(), id, 1), "{}", name(&g, id));
    }
}

#[test]
fn combat_riders() {
    // Undercover Butler slips past the player with the most life.
    for (seat, open) in [(1, true), (2, false)] {
        let mut g = pod(3);
        g.players[1].life = 30;
        let butler = ready(&mut g, 0, catalog::undercover_butler());
        assert!(attack(&mut g, butler, seat));
        assert_eq!(has(&g, butler, Keyword::Unblockable), open);
    }
    // Spectral Force rests unless it met something black.
    for black in [false, true] {
        let mut g = pod(2);
        if black {
            ready(&mut g, 1, catalog::walking_corpse());
        }
        let force = ready(&mut g, 0, catalog::spectral_force());
        assert!(attack(&mut g, force, 1));
        g.battlefield_find_mut(force).unwrap().tapped = true;
        g.do_untap();
        assert_eq!(tapped(&g, force), !black);
    }
    // Inferno Elemental, Arrogant Bloodlord, Trained Cheetah, Rampaging Cyclops.
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, catalog::inferno_elemental()), ready(&mut g, 1, catalog::hill_giant()));
    assert!(attack(&mut g, a, 1) && block(&mut g, &[(b, a)]) && in_graveyard(&g, 1, b));
    for (def, dies) in [(catalog::llanowar_elves as Factory, true), (catalog::grizzly_bears, false)] {
        let mut g = pod(2);
        let (lord, b) = (ready(&mut g, 0, catalog::arrogant_bloodlord()), ready(&mut g, 1, def()));
        assert!(attack(&mut g, lord, 1) && block(&mut g, &[(b, lord)]) && on_board(&g, lord));
        combat(&mut g);
        assert_eq!(on_board(&g, lord), !dies, "{}", def().name);
    }
    let mut g = pod(2);
    let (cat, ogre) = (ready(&mut g, 0, catalog::trained_cheetah()), ready(&mut g, 0, catalog::rampaging_cyclops()));
    let b: Vec<_> = (0..3).map(|_| ready(&mut g, 1, catalog::wall_of_wood())).collect();
    assert!(attack_all(&mut g, &[(cat, 1), (ogre, 1)]) && pt(&g, ogre) == (4, 4));
    assert!(block(&mut g, &[(b[0], cat), (b[1], ogre), (b[2], ogre)]));
    assert_eq!((pt(&g, cat), pt(&g, ogre)), ((3, 3), (2, 4)));
    // Grizzled Wolverine rages once, while blocked.
    let mut g = pod(2);
    let (cub, b) = (ready(&mut g, 0, catalog::grizzled_wolverine()), ready(&mut g, 1, catalog::wall_of_wood()));
    assert!(!activate(&mut g, cub, 0, &[]) && attack(&mut g, cub, 1) && block(&mut g, &[(b, cub)]));
    assert!(activate(&mut g, cub, 0, &[]) && pt(&g, cub) == (4, 2) && !activate(&mut g, cub, 0, &[]));
    // Necrite trades itself for a defender.
    let mut g = pod(2);
    let (thrull, foe) = (ready(&mut g, 0, catalog::necrite()), ready(&mut g, 1, catalog::hill_giant()));
    script(&mut g, [yes()]);
    assert!(attack(&mut g, thrull, 1));
    combat(&mut g);
    assert!(in_graveyard(&g, 0, thrull) && in_graveyard(&g, 1, foe) && life(&g, 1) == 20);
    // Mana Skimmer drains a land's next turn; the Ogre trades a card for a card.
    let mut g = pod(2);
    let land = ready(&mut g, 1, catalog::island());
    let kept = hand(&mut g, 1, catalog::shock());
    let (leech, ogre) = (ready(&mut g, 0, catalog::mana_skimmer()), ready(&mut g, 0, catalog::skullknocker_ogre()));
    assert!(attack_all(&mut g, &[(leech, 1), (ogre, 1)]));
    combat(&mut g);
    g.active_player_idx = 1;
    g.do_untap();
    assert!(tapped(&g, land) && in_graveyard(&g, 1, kept) && cards(&g, 1) == 1);
    // Screeching Silcaw mills only with metalcraft.
    for artifacts in [2, 3] {
        let mut g = pod(2);
        for _ in 0..artifacts {
            ready(&mut g, 0, catalog::sol_ring());
        }
        let bird = ready(&mut g, 0, catalog::screeching_silcaw());
        assert!(attack(&mut g, bird, 1));
        combat(&mut g);
        assert_eq!(g.players[1].graveyard.len(), if artifacts == 3 { 4 } else { 0 });
    }
    // Battle Cry and Tourach's Gate arm a whole side.
    let mut g = pod(2);
    let (lions, bear) = (ready(&mut g, 0, catalog::savannah_lions()), ready(&mut g, 1, catalog::grizzly_bears()));
    g.battlefield_find_mut(lions).unwrap().tapped = true;
    cast(&mut g, catalog::battle_cry(), &[]);
    let land = ready(&mut g, 0, catalog::swamp());
    let gate = cast(&mut g, catalog::tourachs_gate(), &[perm(land)]);
    assert!(attack(&mut g, lions, 1) && block(&mut g, &[(bear, lions)]) && pt(&g, bear) == (2, 3));
    assert!(activate(&mut g, gate, 1, &[]) && !on_board(&g, lions), "+2/-1 on a 2/1");
    assert!(!activate(&mut g, gate, 1, &[]), "the land is tapped");
    upkeep(&mut g, 0);
    assert!(!on_board(&g, gate), "no time counters");
    // An Eldrazi that could block the Cleaver's bearer has to (CR 509.1c).
    let mut g = edh(2);
    let (a, other) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears()));
    let sword = ready(&mut g, 0, catalog::slayers_cleaver());
    g.battlefield_find_mut(sword).unwrap().attached_to = Some(a);
    let b = ready(&mut g, 1, CardDefinition { subtypes: catalog::ulamogs_crusher().subtypes, ..catalog::hill_giant() });
    assert!(pt(&g, a) == (5, 3) && attack_all(&mut g, &[(a, 1), (other, 1)]));
    assert!(!block(&mut g.clone(), &[(b, other)]));
    assert!(block(&mut g, &[(b, a)]));
}

#[test]
fn clocks_and_counters() {
    // Daredevil Dragster runs twice.
    let mut g = pod(2);
    let car = ready(&mut g, 0, catalog::daredevil_dragster());
    let driver = ready(&mut g, 0, catalog::grizzly_bears());
    for (run, cards_after) in [(1, 0), (2, 2)] {
        g.battlefield_find_mut(driver).unwrap().tapped = false;
        g.battlefield_find_mut(car).unwrap().tapped = false;
        g.step = TurnStep::PreCombatMain;
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::Crew { vehicle: car, crew_creatures: vec![driver] }).unwrap();
        drain_stack(&mut g);
        assert!(attack(&mut g, car, 1));
        combat(&mut g);
        assert_eq!((on_board(&g, car), cards(&g, 0)), (run == 1, cards_after), "run {run}");
    }
    // Tornado's price climbs 3 life a use.
    let mut g = pod(2);
    let storm = ready(&mut g, 0, catalog::tornado());
    let lands: Vec<_> = (0..2).map(|_| ready(&mut g, 1, catalog::island())).collect();
    assert!(activate(&mut g, storm, 0, &[perm(lands[0])]) && life(&g, 0) == 20);
    assert!(!activate(&mut g, storm, 0, &[perm(lands[1])]), "once each turn");
    g.battlefield_find_mut(storm).unwrap().once_per_turn_used.clear();
    assert!(activate(&mut g, storm, 0, &[perm(lands[1])]) && life(&g, 0) == 17);
    // Living Artifact stores the pain.
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let aura = cast(&mut g, catalog::living_artifact(), &[perm(ring)]);
    cast(&mut g, catalog::shock(), &[Target::Player(0)]);
    assert_eq!(count(&g, aura, CounterType::Vitality), 2);
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert_eq!((count(&g, aura, CounterType::Vitality), life(&g, 0)), (1, 19));
    // Magmatic Core pays out its age.
    let mut g = pod(2);
    let core = ready(&mut g, 0, catalog::magmatic_core());
    let foe = ready(&mut g, 1, catalog::hill_giant());
    g.battlefield_find_mut(core).unwrap().add_counters(CounterType::Age, 3);
    end_step(&mut g, 0);
    assert!(in_graveyard(&g, 1, foe));
    // Magmaroth withers and is fed.
    let mut g = pod(2);
    let roth = ready(&mut g, 0, catalog::magmaroth());
    upkeep(&mut g, 0);
    assert_eq!(pt(&g, roth), (4, 4));
    g.step = TurnStep::PreCombatMain;
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert_eq!(count(&g, roth, M1), 1);
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    assert_eq!(count(&g, roth, M1), 0);
    // Fettergeist, by the company it keeps.
    for (mates, mana, stays) in [(0, 0, true), (2, 1, false), (2, 2, true)] {
        let mut g = pod(2);
        let geist = ready(&mut g, 0, catalog::fettergeist());
        for _ in 0..mates {
            ready(&mut g, 0, catalog::grizzly_bears());
        }
        g.players[0].mana_pool.add_colorless(mana);
        script(&mut g, [yes()]);
        upkeep(&mut g, 0);
        assert_eq!(on_board(&g, geist), stays, "{mates} mates, {mana} mana");
    }
    // Breath of Dreams lends every green creature its own upkeep (CR 702.24a).
    let mut g = pod(2);
    ready(&mut g, 0, catalog::breath_of_dreams());
    let (green, red) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::hill_giant()));
    assert!(g.computed_permanent(green).unwrap().keywords().iter().any(|k| matches!(k, Keyword::CumulativeUpkeep(_))));
    script(&mut g, [NO, NO]);
    g.active_player_idx = 1;
    g.step = TurnStep::Upkeep;
    g.process_cumulative_upkeep();
    drain_stack(&mut g);
    assert!(!on_board(&g, green) && on_board(&g, red));
}

#[test]
fn spells_that_read_the_board() {
    let mut g = pod(2);
    for (def, t) in [(catalog::sol_ring(), true), (catalog::island(), true), (catalog::grizzly_bears(), false)] {
        let id = ready(&mut g, 0, def);
        g.battlefield_find_mut(id).unwrap().tapped = t;
    }
    cast(&mut g, catalog::toil_to_renown(), &[]);
    assert_eq!(life(&g, 0), 22);
    // Chaotic Backlash: twice their white and blue permanents.
    let mut g = pod(2);
    for def in [catalog::savannah_lions(), catalog::merfolk_looter(), catalog::island(), catalog::hill_giant()] {
        ready(&mut g, 1, def);
    }
    cast(&mut g, catalog::chaotic_backlash(), &[Target::Player(1)]);
    assert_eq!(life(&g, 1), 16);
    cast(&mut g, catalog::ember_gale(), &[Target::Player(1)]);
    let left: Vec<_> = g.battlefield.iter().filter(|c| c.controller == 1).map(|c| c.definition.name).collect();
    assert_eq!(left, ["Island", "Hill Giant"]);
    // Renewing Dawn counts the target's Mountains.
    let mut g = pod(3);
    for seat in [0, 1, 1, 2] {
        ready(&mut g, seat, catalog::mountain());
    }
    cast(&mut g, catalog::renewing_dawn(), &[Target::Player(1)]);
    assert_eq!(life(&g, 0), 24);
    // Flesh Allergy counts the sacrifice and the victim.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::grizzly_bears());
    let foe = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::flesh_allergy(), &[perm(foe)]);
    assert!(in_graveyard(&g, 1, foe) && life(&g, 1) == 18);
    // Soul Reap after another black spell.
    for (first, after) in [(catalog::hill_giant as Factory, 20), (catalog::walking_corpse, 17)] {
        let mut g = pod(2);
        let foe = ready(&mut g, 1, catalog::hill_giant());
        cast(&mut g, first(), &[]);
        cast(&mut g, catalog::soul_reap(), &[perm(foe)]);
        assert_eq!((on_board(&g, foe), life(&g, 1)), (false, after));
    }
    // Death's Caress, Word of Blasting, Soul Shred, Tunnel, Trip Wire.
    let mut g = pod(2);
    let human = ready(&mut g, 1, catalog::elite_vanguard());
    cast(&mut g, catalog::deaths_caress(), &[perm(human)]);
    assert!(in_graveyard(&g, 1, human) && life(&g, 0) == 21);
    let (wall, bear) = (ready(&mut g, 1, catalog::wall_of_wood()), ready(&mut g, 1, catalog::grizzly_bears()));
    assert!(!legal(&g, catalog::tunnel(), &[perm(bear)]) && legal(&g, catalog::tunnel(), &[perm(wall)]));
    cast(&mut g, catalog::word_of_blasting(), &[perm(wall)]);
    assert!(in_graveyard(&g, 1, wall) && life(&g, 1) == 19);
    cast(&mut g, catalog::soul_shred(), &[perm(bear)]);
    assert!(in_graveyard(&g, 1, bear) && life(&g, 0) == 24);
    let rider = ready(&mut g, 1, CardDefinition { keywords: vec![Keyword::Horsemanship], ..catalog::hill_giant() });
    cast(&mut g, catalog::trip_wire(), &[perm(rider)]);
    assert!(in_graveyard(&g, 1, rider));
    // Volcanic Eruption counts the Mountains it took.
    let mut g = pod(2);
    let peaks: Vec<_> = (0..2).map(|_| ready(&mut g, 1, catalog::mountain())).collect();
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    let spell = hand(&mut g, 0, catalog::volcanic_eruption());
    assert!(cast_x(&mut g, spell, &[perm(peaks[0]), perm(peaks[1])], Some(2), None));
    assert_eq!((life(&g, 0), life(&g, 1), on_board(&g, elf)), (18, 18, false));
    // Drag Down by domain.
    let mut g = pod(2);
    for def in [catalog::swamp(), catalog::island()] {
        ready(&mut g, 0, def);
    }
    let foe = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::drag_down(), &[perm(foe)]);
    assert_eq!(pt(&g, foe), (1, 1));
    // River's Grasp and Cankerous Thirst read the colors spent.
    for (def, black) in [(catalog::rivers_grasp as Factory, false), (catalog::rivers_grasp, true)] {
        let mut g = pod(2);
        let foe = ready(&mut g, 1, catalog::hill_giant());
        hand(&mut g, 1, catalog::shock());
        let id = hand(&mut g, 0, def());
        g.players[0].mana_pool.add(if black { Color::Black } else { Color::Blue }, 1);
        g.players[0].mana_pool.add_colorless(3);
        g.perform_action(GameAction::CastSpell {
            card_id: id,
            target: Some(perm(foe)),
            additional_targets: vec![Target::Player(1)],
            mode: None,
            x_value: None,
        })
        .unwrap();
        drain_stack(&mut g);
        assert_eq!((on_board(&g, foe), cards(&g, 1)), if black { (true, 0) } else { (false, 2) });
    }
    // Return of the Nightstalkers, at the price of the Swamps.
    let mut g = pod(2);
    let (one, bear) = (bury(&mut g, 0, catalog::lurking_nightstalker()), bury(&mut g, 0, catalog::grizzly_bears()));
    let (mine, theirs) = (ready(&mut g, 0, catalog::swamp()), ready(&mut g, 1, catalog::swamp()));
    cast(&mut g, catalog::return_of_the_nightstalkers(), &[]);
    assert!(on_board(&g, one) && !on_board(&g, bear) && !on_board(&g, mine) && on_board(&g, theirs));
    let mut g = pod(2);
    let (lions, bear) = (ready(&mut g, 1, catalog::savannah_lions()), ready(&mut g, 0, catalog::grizzly_bears()));
    cast(&mut g, catalog::valorous_charge(), &[]);
    assert_eq!((pt(&g, lions), pt(&g, bear)), ((4, 1), (2, 2)), "every white creature");
}

#[test]
fn hands_and_libraries() {
    // Friendly Fire: the random card burns both.
    let mut g = pod(2);
    hand(&mut g, 1, catalog::divination());
    let foe = ready(&mut g, 1, catalog::craw_wurm());
    cast(&mut g, catalog::friendly_fire(), &[perm(foe)]);
    assert_eq!((life(&g, 1), g.battlefield_find(foe).unwrap().damage), (17, 3));
    // Memory Theft bins the adventurer in exile too.
    let mut g = pod(2);
    let card = hand(&mut g, 1, catalog::shock());
    let giant = g.add_card_to_exile(1, catalog::bonecrusher_giant());
    script(&mut g, [DecisionAnswer::Discard(vec![card]), DecisionAnswer::Cards(vec![giant])]);
    cast(&mut g, catalog::memory_theft(), &[Target::Player(1)]);
    assert!(in_graveyard(&g, 1, card) && in_graveyard(&g, 1, giant));
    // Specter's Shriek costs you a card unless it was black.
    for (def, left) in [(catalog::shock as Factory, 0), (catalog::walking_corpse, 1)] {
        let mut g = pod(2);
        let card = hand(&mut g, 1, def());
        hand(&mut g, 0, catalog::island());
        cast(&mut g, catalog::specters_shriek(), &[Target::Player(1)]);
        assert!(exiled(&g, card) && cards(&g, 0) == left, "{}", def().name);
    }
    // Mind Warp takes X; Diplomacy bites with a Warrior; Singe-Mind Ogre burns the memory.
    let mut g = pod(2);
    for _ in 0..4 {
        hand(&mut g, 1, catalog::divination());
    }
    let warp = hand(&mut g, 0, catalog::mind_warp());
    assert!(cast_x(&mut g, warp, &[Target::Player(1)], Some(2), None) && cards(&g, 1) == 2);
    cast(&mut g, catalog::diplomacy_of_the_wastes(), &[Target::Player(1)]);
    assert_eq!((cards(&g, 1), life(&g, 1)), (1, 20));
    cast(&mut g, catalog::singe_mind_ogre(), &[]);
    assert_eq!((cards(&g, 1), life(&g, 1)), (1, 17));
    // Resounding Scream, cast.
    cast(&mut g, catalog::resounding_scream(), &[Target::Player(1)]);
    assert_eq!(cards(&g, 1), 0);
    // Cragganwick Cremator throws what it discards.
    for (def, after) in [(catalog::craw_wurm as Factory, 14), (catalog::island, 20)] {
        let mut g = pod(2);
        hand(&mut g, 0, def());
        cast(&mut g, catalog::cragganwick_cremator(), &[]);
        assert_eq!((life(&g, 1), cards(&g, 0)), (after, 0));
    }
    // Putrid Cyclops shrinks by the top card.
    let mut g = pod(2);
    g.players[0].library.clear();
    g.add_card_to_library(0, catalog::shock());
    let ogre = cast(&mut g, catalog::putrid_cyclops(), &[]);
    assert_eq!(pt(&g, ogre), (2, 2));
    // Impromptu Raid: a creature for a turn, or a card in the bin.
    for def in [catalog::hill_giant as Factory, catalog::shock] {
        let mut g = pod(2);
        g.players[0].library.clear();
        let top = g.add_card_to_library(0, def());
        let raid = ready(&mut g, 0, catalog::impromptu_raid());
        assert!(activate(&mut g, raid, 0, &[]));
        let hit = def().name == "Hill Giant";
        assert_eq!((on_board(&g, top), in_graveyard(&g, 0, top)), (hit, !hit));
        assert!(!hit || has(&g, top, Keyword::Haste));
        end_step(&mut g, 0);
        assert!(in_graveyard(&g, 0, top));
    }
    // Elkin Bottle's card is good through the opponent's turn, and no longer.
    let mut g = pod(2);
    let bottle = ready(&mut g, 0, catalog::elkin_bottle());
    assert!(activate(&mut g, bottle, 0, &[]));
    let card = g.exile[0].id;
    let open = |g: &GameState| g.exile.iter().any(|c| c.id == card && c.may_play_until.is_some());
    assert!(open(&g));
    for seat in [1, 0] {
        g.step = TurnStep::Cleanup;
        while g.active_player_idx != seat || g.step != TurnStep::Upkeep {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!(open(&g), seat == 1);
    }
    // Magus of the Scroll guesses right.
    let mut g = pod(2);
    let magus = ready(&mut g, 0, catalog::magus_of_the_scroll());
    hand(&mut g, 0, catalog::shock());
    script(&mut g, [DecisionAnswer::NamedCard("Shock".into())]);
    assert!(activate(&mut g, magus, 0, &[Target::Player(1)]) && life(&g, 1) == 18);
}

/// CR 701.9 — "when a spell or ability an opponent controls causes you to discard this card".
#[test]
fn discarded_by_an_opponent() {
    let mut g = pod(2);
    let (tactics, beast) = (hand(&mut g, 1, catalog::guerrilla_tactics()), hand(&mut g, 1, catalog::quagnoth()));
    for left in [1, 1] {
        cast(&mut g, catalog::mind_knives(), &[Target::Player(1)]);
        assert!(cards(&g, 1) >= left);
    }
    // Quagnoth always comes back; the Tactics, once hit, bit seat 0.
    assert!(in_hand(&g, 1, beast));
    assert_eq!(life(&g, 0) < 20, in_graveyard(&g, 1, tactics));
}

#[test]
fn graveyards_give_back() {
    let mut g = pod(2);
    let first = bury(&mut g, 0, catalog::demigod_of_revenge());
    cast(&mut g, catalog::demigod_of_revenge(), &[]);
    assert!(on_board(&g, first));
    let phantom = bury(&mut g, 0, catalog::lingering_phantom());
    script(&mut g, [yes()]);
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert!(in_graveyard(&g, 0, phantom), "not historic");
    cast(&mut g, catalog::sol_ring(), &[]);
    assert!(in_hand(&g, 0, phantom));
    // The Troll lives on creature cards.
    let mut g = pod(2);
    let troll = ready(&mut g, 0, catalog::charnel_troll());
    let fuel = bury(&mut g, 0, catalog::grizzly_bears());
    upkeep(&mut g, 0);
    assert!(exiled(&g, fuel) && count(&g, troll, P1) == 1);
    upkeep(&mut g, 0);
    assert!(in_graveyard(&g, 0, troll));
    // Shovel, Shaman, Reaper, Undying Beast, Chamber Sentry.
    let mut g = pod(2);
    let shovel = ready(&mut g, 0, catalog::graveyard_shovel());
    bury(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, shovel, 0, &[Target::Player(1)]) && life(&g, 0) == 22);
    let shaman = ready(&mut g, 0, catalog::sunflare_shaman());
    bury(&mut g, 0, catalog::inferno_elemental());
    assert!(activate(&mut g, shaman, 0, &[Target::Player(1)]) && life(&g, 1) == 19 && !on_board(&g, shaman));
    let reaper = ready(&mut g, 0, catalog::reaper_of_flight_moonsilver());
    let beast = ready(&mut g, 0, catalog::undying_beast());
    assert!(!activate(&mut g, reaper, 0, &[]), "no delirium");
    delirium(&mut g);
    assert!(activate(&mut g, reaper, 0, &[]) && pt(&g, reaper) == (5, 4));
    assert_eq!(g.players[0].library[0].id, beast);
    let sentry = bury(&mut g, 0, catalog::chamber_sentry());
    assert!(activate(&mut g, sentry, 1, &[]) && in_hand(&g, 0, sentry));
    assert!(cast_x(&mut g, sentry, &[], Some(5), None));
    let n = count(&g, sentry, P1);
    assert!(n >= 1 && { g.clear_sickness(sentry); activate_x(&mut g, sentry, 0, &[Target::Player(1)], Some(n), None) });
    assert_eq!(life(&g, 1), 19 - n as i32);
}

#[test]
fn activated_abilities() {
    // (card, ability, its own stats after)
    for (def, index, stats) in [
        (catalog::dragonsoul_knight as Factory, 0, (7, 5)),
        (catalog::ursine_champion, 0, (5, 5)),
        (catalog::crag_puca, 0, (4, 2)),
        (catalog::phantasmal_fiend, 0, (2, 4)),
        (catalog::phantasmal_fiend, 1, (5, 1)),
        (catalog::nalathni_dragon, 0, (2, 1)),
        (catalog::cylian_sunsinger, 0, (5, 5)),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        assert!(activate(&mut g, id, index, &[]) && pt(&g, id) == stats, "{}", def().name);
    }
    // Aimed at a creature.
    for (def, index, aim, wrong, stats) in [
        (catalog::wilderness_hypnotist as Factory, 0, catalog::grizzly_bears as Factory, catalog::walking_corpse as Factory, (0, 2)),
        (catalog::icatian_lieutenant, 0, catalog::elite_vanguard, catalog::grizzly_bears, (3, 1)),
        (catalog::alaborn_veteran, 0, catalog::grizzly_bears, catalog::sol_ring, (4, 4)),
    ] {
        let mut g = pod(2);
        let id = ready(&mut g, 0, def());
        let (aim, wrong) = (ready(&mut g, 0, aim()), ready(&mut g, 0, wrong()));
        assert!(!activate(&mut g, id, index, &[perm(wrong)]) && activate(&mut g, id, index, &[perm(aim)]));
        assert_eq!(pt(&g, aim), stats, "{}", def().name);
    }
    let mut g = pod(2);
    let (a, b, bear) = (
        ready(&mut g, 0, catalog::cylian_sunsinger()),
        ready(&mut g, 1, catalog::cylian_sunsinger()),
        ready(&mut g, 0, catalog::grizzly_bears()),
    );
    assert!(activate(&mut g, a, 0, &[]) && pt(&g, b) == (5, 5) && pt(&g, bear) == (2, 2));
    // Knollspine Invocation: the discard is worth exactly X.
    let mut g = pod(2);
    let shop = ready(&mut g, 0, catalog::knollspine_invocation());
    hand(&mut g, 0, catalog::divination());
    assert!(!activate_x(&mut g, shop, 0, &[Target::Player(1)], Some(2), None));
    assert!(activate_x(&mut g, shop, 0, &[Target::Player(1)], Some(3), None) && life(&g, 1) == 17);
    // Idle Thoughts wants an empty hand; Vigil pays X.
    let mut g = pod(2);
    let idle = ready(&mut g, 0, catalog::idle_thoughts());
    assert!(activate(&mut g, idle, 0, &[]) && cards(&g, 0) == 1);
    assert!(activate(&mut g, idle, 0, &[]) && cards(&g, 0) == 1);
    // Fleshformer on your turn only; Steam Catapult on the tapped.
    let mut g = pod(2);
    let former = ready(&mut g, 0, catalog::fleshformer());
    let cannon = ready(&mut g, 0, catalog::steam_catapult());
    let (foe, idle) = (ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::hill_giant()));
    assert!(activate(&mut g, former, 0, &[perm(foe)]) && pt(&g, foe) == (1, 1) && has(&g, former, Keyword::Fear));
    g.battlefield_find_mut(foe).unwrap().tapped = true;
    assert!(!activate(&mut g, cannon, 0, &[perm(idle)]) && activate(&mut g, cannon, 0, &[perm(foe)]));
    assert!(in_graveyard(&g, 1, foe));
    // Costs in Swamps, Mountains, Forests and -1/-1 counters.
    let mut g = pod(2);
    let drone = ready(&mut g, 0, catalog::viscerid_drone());
    let fodder = ready(&mut g, 0, catalog::grizzly_bears());
    let foe = ready(&mut g, 1, catalog::ornithopter());
    ready(&mut g, 0, catalog::swamp());
    assert!(!activate(&mut g, drone, 1, &[perm(foe)]), "a snow Swamp");
    let snow = ready(&mut g, 0, catalog::snow_covered_swamp());
    script(&mut g, []);
    assert!(activate(&mut g, drone, 1, &[perm(foe)]) && in_graveyard(&g, 1, foe) && !on_board(&g, snow));
    assert!(on_board(&g, drone) != on_board(&g, fodder), "one creature paid");
    let mut g = pod(2);
    let maker = ready(&mut g, 0, catalog::valleymaker());
    let foe = ready(&mut g, 1, catalog::hill_giant());
    assert!(!activate(&mut g, maker, 0, &[perm(foe)]));
    ready(&mut g, 0, catalog::mountain());
    assert!(activate(&mut g, maker, 0, &[perm(foe)]) && in_graveyard(&g, 1, foe));
    let mut g = pod(2);
    let bully = ready(&mut g, 0, catalog::hatchet_bully());
    assert!(activate(&mut g, bully, 0, &[Target::Player(1)]) && life(&g, 1) == 18 && count(&g, bully, M1) == 1);
    let mut g = pod(2);
    let mage = ready(&mut g, 0, catalog::wandering_mage());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, mage, 0, &[perm(bear)]) && life(&g, 0) == 19);
    assert!(!activate(&mut g, mage, 1, &[perm(bear)]) && activate(&mut g, mage, 1, &[perm(mage)]));
    cast(&mut g, catalog::shock(), &[perm(bear)]);
    assert_eq!(g.battlefield_find(bear).unwrap().damage, 0);
    // Elvish Healer doubles for green.
    for (def, left) in [(catalog::grizzly_bears as Factory, 0), (catalog::hill_giant, 1)] {
        let mut g = pod(2);
        let healer = ready(&mut g, 0, catalog::elvish_healer());
        let id = ready(&mut g, 0, def());
        assert!(activate(&mut g, healer, 0, &[perm(id)]));
        cast(&mut g, catalog::shock(), &[perm(id)]);
        assert_eq!(g.battlefield_find(id).unwrap().damage, left);
    }
    // Snow mana (CR 107.4h) for the Yetis.
    let mut g = pod(2);
    let yeti = ready(&mut g, 0, catalog::ohran_yeti());
    assert!(!activate(&mut g, yeti, 0, &[perm(yeti)]), "a full pool, none of it snow");
    ready(&mut g, 0, catalog::snow_covered_mountain());
    assert!(activate(&mut g, yeti, 0, &[perm(yeti)]) && has(&g, yeti, Keyword::FirstStrike));
    // Smoke Teller, Caribou Range, Puppet Conjurer.
    let mut g = pod(2);
    let puppets = ready(&mut g, 0, catalog::puppet_conjurer());
    assert!(activate(&mut g, puppets, 0, &[]) && tokens(&g, 0).len() == 1);
    upkeep(&mut g, 0);
    assert!(tokens(&g, 0).is_empty());
    g.step = TurnStep::PreCombatMain;
    let land = ready(&mut g, 0, catalog::plains());
    let range = cast(&mut g, catalog::caribou_range(), &[perm(land)]);
    assert!(activate(&mut g, land, 1, &[]) && types(&g, tokens(&g, 0)[0]) == [CreatureType::Caribou]);
    assert!(activate(&mut g, range, 0, &[]) && tokens(&g, 0).is_empty() && life(&g, 0) == 21);
    // Mountain Titan listens for black spells for the turn.
    let mut g = pod(2);
    let titan = ready(&mut g, 0, catalog::mountain_titan());
    cast(&mut g, catalog::walking_corpse(), &[]);
    assert!(activate(&mut g, titan, 0, &[]) && pt(&g, titan) == (2, 2));
    cast(&mut g, catalog::walking_corpse(), &[]);
    cast(&mut g, catalog::hill_giant(), &[]);
    assert_eq!(pt(&g, titan), (3, 3));
    // Scarab of the Unseen lifts Auras, not Equipment, and draws a turn late.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let aura = cast(&mut g, catalog::flowstone_embrace(), &[perm(bear)]);
    let sword = ready(&mut g, 0, catalog::bonesplitter());
    g.battlefield_find_mut(sword).unwrap().attached_to = Some(bear);
    let scarab = ready(&mut g, 0, catalog::scarab_of_the_unseen());
    assert!(activate(&mut g, scarab, 0, &[perm(bear)]) && in_hand(&g, 0, aura) && on_board(&g, sword));
    // Soldevi Machinist's mana feeds artifacts only.
    let mut g = pod(2);
    let smith = ready(&mut g, 0, catalog::soldevi_machinist());
    g.perform_action(GameAction::ActivateAbility {
        card_id: smith,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    let ring = hand(&mut g, 0, catalog::sol_ring());
    let spell = GameAction::CastSpell { card_id: ring, target: None, additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(spell).is_err(), "not a spell");
}

#[test]
fn auras_and_statics() {
    // Ghoulflesh adds a color and a type.
    let mut g = pod(2);
    let giant = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::ghoulflesh(), &[perm(giant)]);
    let cp = g.computed_permanent(giant).unwrap();
    assert_eq!((cp.power, cp.toughness), (2, 2));
    assert!(cp.colors.contains(&Color::Black) && cp.colors.contains(&Color::Red));
    assert_eq!(types(&g, giant), [CreatureType::Giant, CreatureType::Zombie]);
    // Spectral Shield: no spells, though an ability still finds it.
    cast(&mut g, catalog::spectral_shield(), &[perm(giant)]);
    assert!(pt(&g, giant) == (2, 4) && !legal(&g, catalog::shock(), &[perm(giant)]));
    // Sinking Feeling's way out.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::sinking_feeling(), &[perm(bear)]);
    g.battlefield_find_mut(bear).unwrap().tapped = true;
    g.do_untap();
    assert!(tapped(&g, bear) && activate(&mut g, bear, 0, &[]));
    assert!(!tapped(&g, bear) && pt(&g, bear) == (1, 1));
    // Unquenchable Thirst taps with a Desert about.
    for desert in [false, true] {
        let mut g = pod(2);
        if desert {
            bury(&mut g, 0, catalog::desert());
        }
        let foe = ready(&mut g, 1, catalog::hill_giant());
        cast(&mut g, catalog::unquenchable_thirst(), &[perm(foe)]);
        assert_eq!(tapped(&g, foe), desert);
    }
    // Mind Whip and Maddening Wind bill the host's controller.
    for (pays, state) in [(false, (18, true)), (true, (20, false))] {
        let mut g = pod(2);
        let foe = ready(&mut g, 1, catalog::hill_giant());
        cast(&mut g, catalog::mind_whip(), &[perm(foe)]);
        if pays {
            flood(&mut g, 1);
        }
        script(&mut g, [DecisionAnswer::Bool(pays)]);
        upkeep(&mut g, 1);
        assert_eq!((life(&g, 1), tapped(&g, foe)), state);
    }
    // Gremlin Infestation outlives the artifact.
    let mut g = pod(2);
    let ring = ready(&mut g, 1, catalog::sol_ring());
    cast(&mut g, catalog::gremlin_infestation(), &[perm(ring)]);
    end_step(&mut g, 0);
    assert_eq!(life(&g, 1), 18);
    destroy(&mut g, ring);
    assert_eq!((tokens(&g, 0).len(), tokens(&g, 1).len()), (1, 0));
    // Infectious Bloodlust spreads.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::infectious_bloodlust(), &[perm(bear)]);
    assert!(pt(&g, bear) == (4, 3) && has(&g, bear, Keyword::MustAttack));
    let next = g.add_card_to_library(0, catalog::infectious_bloodlust());
    script(&mut g, [yes(), DecisionAnswer::Search(Some(next))]);
    destroy(&mut g, bear);
    assert!(in_hand(&g, 0, next));
    // Kjeldoran Pride moves on, never to where it is.
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::hill_giant()));
    let pride = cast(&mut g, catalog::kjeldoran_pride(), &[perm(a)]);
    assert!(activate(&mut g, pride, 0, &[perm(b)]) && pt(&g, b) == (4, 5) && pt(&g, a) == (2, 2));
    // Krovikan Plague taps its host for a point.
    let plague = cast(&mut g, catalog::krovikan_plague(), &[perm(b)]);
    assert!(activate(&mut g, plague, 0, &[Target::Player(1)]) && life(&g, 1) == 19 && tapped(&g, b));
    assert!(pt(&g, b) == (4, 4) && !activate(&mut g, plague, 0, &[Target::Player(1)]));
    // Glaciers, Blizzard, Boreal Elemental, Ronom Hulk.
    let mut g = pod(2);
    let peak = ready(&mut g, 1, catalog::mountain());
    ready(&mut g, 0, catalog::glaciers());
    assert_eq!(*g.computed_permanent(peak).unwrap().subtypes().land_types, [LandType::Plains]);
    assert!(!legal(&g, catalog::blizzard(), &[]));
    ready(&mut g, 0, catalog::snow_covered_forest());
    cast(&mut g, catalog::blizzard(), &[]);
    let (crow, bear) = (ready(&mut g, 1, catalog::storm_crow()), ready(&mut g, 1, catalog::grizzly_bears()));
    for id in [crow, bear] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    g.active_player_idx = 1;
    g.do_untap();
    assert!(tapped(&g, crow) && !tapped(&g, bear));
    // Imperial Mask covers you; alone it has no teammate to dress.
    let mut g = pod(2);
    cast(&mut g, catalog::imperial_mask(), &[]);
    assert!(tokens(&g, 0).is_empty() && tokens(&g, 1).is_empty());
    // Village Survivors at five life.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    ready(&mut g, 0, catalog::village_survivors());
    assert!(!has(&g, bear, Keyword::Vigilance));
    g.players[0].life = 5;
    assert!(has(&g, bear, Keyword::Vigilance));
}

#[test]
fn enters_and_leaves() {
    // The Hedge-Mages count two of each land (CR 603.4).
    for lands in [1, 2] {
        let mut g = pod(2);
        for _ in 0..lands {
            ready(&mut g, 0, catalog::forest());
            ready(&mut g, 0, catalog::island());
        }
        let foe = ready(&mut g, 1, catalog::hill_giant());
        g.battlefield_find_mut(foe).unwrap().tapped = true;
        script(&mut g, [yes(), yes()]);
        cast(&mut g, catalog::selkie_hedge_mage(), &[]);
        assert_eq!((life(&g, 0), on_board(&g, foe)), if lands == 2 { (23, false) } else { (20, true) });
    }
    let mut g = pod(2);
    for _ in 0..2 {
        ready(&mut g, 0, catalog::swamp());
        ready(&mut g, 0, catalog::forest());
    }
    hand(&mut g, 1, catalog::island());
    let card = bury(&mut g, 0, catalog::shock());
    script(&mut g, [yes(), yes()]);
    cast(&mut g, catalog::hag_hedge_mage(), &[]);
    assert!(cards(&g, 1) == 0 && g.players[0].library[0].id == card);
    // Trials and a Cartouche.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let strength = cast(&mut g, catalog::trial_of_strength(), &[]);
    let solidarity = cast(&mut g, catalog::trial_of_solidarity(), &[]);
    assert!(pt(&g, bear) == (4, 3) && pt(&g, tokens(&g, 0)[0]) == (6, 3));
    cast(&mut g, catalog::cartouche_of_strength(), &[perm(bear)]);
    assert!(in_hand(&g, 0, strength) && in_hand(&g, 0, solidarity));
    // War Beast's bill, Foul Spirit's land, the Bridgebreaker's detour.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::island());
    let beast = ready(&mut g, 0, catalog::phyrexian_war_beast());
    destroy(&mut g, beast);
    assert_eq!((life(&g, 0), g.players[0].graveyard.len()), (19, 2));
    let land = ready(&mut g, 0, catalog::island());
    cast(&mut g, catalog::noggle_bridgebreaker(), &[]);
    assert!(in_hand(&g, 0, land));
    let land = ready(&mut g, 0, catalog::island());
    cast(&mut g, catalog::foul_spirit(), &[]);
    assert!(in_graveyard(&g, 0, land));
    for forest in [false, true] {
        let mut g = pod(2);
        if forest {
            ready(&mut g, 0, catalog::forest());
        }
        script(&mut g, [yes()]);
        let id = cast(&mut g, catalog::plant_elemental(), &[]);
        assert_eq!(on_board(&g, id), forest);
    }
    // Armament Corps, Efreet Weaponmaster, Stalking Yeti, Ana Battlemage unkicked.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let corps = cast(&mut g, catalog::armament_corps(), &[]);
    assert_eq!(count(&g, bear, P1) + count(&g, corps, P1), 2);
    let p = [pt(&g, bear).0, pt(&g, corps).0];
    cast(&mut g, catalog::efreet_weaponmaster(), &[]);
    assert_eq!(pt(&g, bear).0 + pt(&g, corps).0, p[0] + p[1] + 3);
    let foe = ready(&mut g, 1, catalog::grizzly_bears());
    let yeti = cast(&mut g, catalog::stalking_yeti(), &[]);
    assert!(in_graveyard(&g, 1, foe) && g.battlefield_find(yeti).unwrap().damage == 2);
    hand(&mut g, 1, catalog::island());
    cast(&mut g, catalog::ana_battlemage(), &[]);
    assert_eq!(cards(&g, 1), 1);
    // Sludge Strider sips both ways.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::sludge_strider());
    script(&mut g, [yes(), yes()]);
    let ring = cast(&mut g, catalog::sol_ring(), &[]);
    assert_eq!((life(&g, 0), life(&g, 1)), (21, 19));
    destroy(&mut g, ring);
    assert_eq!((life(&g, 0), life(&g, 1)), (22, 18));
    // Stenchskipper needs a Goblin at every end step.
    let mut g = pod(2);
    let skipper = ready(&mut g, 0, catalog::stenchskipper());
    let pal = ready(&mut g, 0, catalog::goblin_piker());
    end_step(&mut g, 1);
    assert!(on_board(&g, skipper));
    destroy(&mut g, pal);
    end_step(&mut g, 1);
    assert!(!on_board(&g, skipper));
    // Form of the Dinosaur.
    let mut g = pod(2);
    let foe = ready(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::form_of_the_dinosaur(), &[]);
    assert_eq!(life(&g, 0), 15);
    upkeep(&mut g, 0);
    assert!(in_graveyard(&g, 1, foe) && life(&g, 0) == 12);
    // Touch of the Eternal counts itself.
    let mut g = pod(2);
    for _ in 0..6 {
        ready(&mut g, 0, catalog::island());
    }
    ready(&mut g, 0, catalog::touch_of_the_eternal());
    upkeep(&mut g, 0);
    assert_eq!(life(&g, 0), 7);
}

#[test]
fn casts_that_are_noticed() {
    // (watcher, spell, seat 0's life, seat 1's life)
    let mut g = pod(2);
    let squire = ready(&mut g, 0, catalog::garenbrig_squire());
    let monster = ready(&mut g, 0, catalog::skittering_monstrosity());
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    assert!(on_board(&g, monster));
    cast(&mut g, catalog::bonecrusher_giant(), &[]);
    assert!(pt(&g, squire) == (3, 3) && !on_board(&g, monster));
    let mut g = pod(2);
    ready(&mut g, 0, catalog::bog_strider_ash());
    ready(&mut g, 0, catalog::quill_slinger_boggart());
    script(&mut g, [yes(), yes()]);
    cast(&mut g, catalog::goblin_piker(), &[]);
    assert_eq!((life(&g, 0), life(&g, 1)), (22, 20));
    cast(&mut g, catalog::thistledown_duo(), &[]);
    assert_eq!(life(&g, 1), 19);
    // Druid of Horns wants the Aura on itself.
    let mut g = pod(2);
    let (druid, bear) = (ready(&mut g, 0, catalog::druid_of_horns()), ready(&mut g, 0, catalog::grizzly_bears()));
    cast(&mut g, catalog::flowstone_embrace(), &[perm(bear)]);
    assert!(tokens(&g, 0).is_empty());
    cast(&mut g, catalog::flowstone_embrace(), &[perm(druid)]);
    assert_eq!(tokens(&g, 0).len(), 1);
    let duo = ready(&mut g, 0, catalog::tattermunge_duo());
    cast(&mut g, catalog::grizzly_bears(), &[]);
    assert!(has(&g, duo, Keyword::Landwalk(LandType::Forest)) && pt(&g, duo) == (2, 3));
    cast(&mut g, catalog::goblin_piker(), &[]);
    assert_eq!(pt(&g, duo), (3, 4));
    // Vigil for the Lost: X life for X mana.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::vigil_for_the_lost());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    flood(&mut g, 0);
    script(&mut g, [DecisionAnswer::Amount(4)]);
    destroy(&mut g, bear);
    assert_eq!(life(&g, 0), 24);
}

#[test]
fn a_few_transformations() {
    // Dance of the Skywise: a whole new creature for a turn.
    let mut g = pod(2);
    let archer = ready(&mut g, 0, catalog::elvish_archers());
    cast(&mut g, catalog::dance_of_the_skywise(), &[perm(archer)]);
    assert!(pt(&g, archer) == (4, 4) && has(&g, archer, Keyword::Flying) && !has(&g, archer, Keyword::FirstStrike));
    assert_eq!(types(&g, archer), [CreatureType::Dragon, CreatureType::Illusion]);
    assert_eq!(g.computed_permanent(archer).unwrap().colors.iter().collect::<Vec<_>>(), [Color::Blue]);
    cast(&mut g, catalog::okos_hospitality(), &[]);
    assert_eq!(pt(&g, archer), (3, 3), "the later effect");
    // Lands that get up for good.
    let mut g = pod(2);
    let (a, b) = (ready(&mut g, 0, catalog::forest()), ready(&mut g, 0, catalog::forest()));
    let tiller = cast(&mut g, catalog::spike_tiller(), &[]);
    assert!(activate(&mut g, tiller, 1, &[perm(a)]) && pt(&g, a) == (3, 3) && pt(&g, tiller) == (2, 2));
    let breaker = ready(&mut g, 0, catalog::mishras_groundbreaker());
    assert!(activate(&mut g, breaker, 0, &[perm(b)]) && pt(&g, b) == (3, 3));
    let cp = g.computed_permanent(b).unwrap();
    assert!([CardType::Land, CardType::Creature, CardType::Artifact].iter().all(|t| cp.card_types().contains(t)));
    // Harm's Way and Scars of the Veteran.
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::scars_of_the_veteran(), &[perm(bear)]);
    cast(&mut g, catalog::shock(), &[perm(bear)]);
    assert_eq!(pt(&g, bear), (2, 2));
    end_step(&mut g, 0);
    assert_eq!(pt(&g, bear), (2, 4));
    // Thoughtcutter Agent, Avid Reclaimer beside Nissa, Goblin Kites.
    let mut g = pod(2);
    let agent = ready(&mut g, 0, catalog::thoughtcutter_agent());
    assert!(activate(&mut g, agent, 0, &[Target::Player(1)]) && life(&g, 1) == 19);
    let kites = ready(&mut g, 0, catalog::goblin_kites());
    let (elf, big) = (ready(&mut g, 0, catalog::llanowar_elves()), ready(&mut g, 0, catalog::hill_giant()));
    assert!(!activate(&mut g, kites, 0, &[perm(big)]) && activate(&mut g, kites, 0, &[perm(elf)]));
    assert!(has(&g, elf, Keyword::Flying));
    // Soldevi Golem trades an untap for an untap.
    let mut g = pod(2);
    let golem = ready(&mut g, 0, catalog::soldevi_golem());
    let foe = ready(&mut g, 1, catalog::hill_giant());
    for id in [golem, foe] {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    g.do_untap();
    assert!(tapped(&g, golem));
    script(&mut g, [yes()]);
    upkeep(&mut g, 0);
    assert!(!tapped(&g, golem) && !tapped(&g, foe));
}
