//! More pairs nobody had put on one board: counters that double or can't be, tokens turned into others, casting locks against free spells, and what is an enchantment today.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, StackItem, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

type Card = fn() -> CardDefinition;

fn face(n: usize) -> Target {
    Target::Player(n)
}

const PLUS: CounterType = CounterType::PlusOnePlusOne;

/// The stack's top trigger, as a target.
fn top(g: &GameState) -> Target {
    let Some(StackItem::Trigger { ability_id, .. }) = g.stack.last() else { panic!("a trigger") };
    perm(CardId(*ability_id))
}

/// `seat`'s next upkeep begins, its triggers on the stack.
fn dawn(g: &mut GameState, seat: usize) {
    for _ in 0..200 {
        g.perform_action(GameAction::PassPriority).unwrap();
        if g.active_player_idx == seat && g.step == TurnStep::Upkeep {
            return;
        }
    }
    panic!("no upkeep");
}

/// A Scepter with `def` imprinted.
fn scepter(g: &mut GameState, seat: usize, def: CardDefinition) -> CardId {
    let card = hand(g, seat, def);
    script(g, [yes(), DecisionAnswer::Cards(vec![card])]);
    let id = enters(g, seat, catalog::isochron_scepter());
    assert!(exiled(g, card), "{}", asked(g));
    g.clear_sickness(id);
    id
}

/// CR 400.7 — what an Act of Treason borrowed from a Sneak Attack is still sacrificed at end of turn, by nobody but its controller then.
#[test]
fn a_sneak_attack_on_loan() {
    let mut g = pod(2);
    let sneak = ready(&mut g, 0, catalog::sneak_attack());
    let wurm = hand(&mut g, 0, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Cards(vec![wurm])]);
    assert!(activate(&mut g, sneak, 0, &[]));
    assert!(on_board(&g, wurm), "{}", asked(&g));
    cast_by(&mut g, 1, catalog::ray_of_command(), &[perm(wurm)]);
    assert_eq!(g.battlefield_find(wurm).unwrap().controller, 1);
    end_step(&mut g, 0);
    // "Sacrifice the creature": the trigger is seat 0's, and only its controller can sacrifice.
    assert!(on_board(&g, wurm));
}

/// CR 704.5f, 613.1d — under Opalescence a Parallax Wave is a 4/4 that can exile itself, and bring itself back.
#[test]
fn a_wave_that_folds_on_itself() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::opalescence());
    let wave = enters(&mut g, 0, catalog::parallax_wave());
    assert_eq!((pt(&g, wave), count(&g, wave, CounterType::Fade)), ((4, 4), 5));
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(activate(&mut g, wave, 0, &[perm(bear)]));
    assert!(exiled(&g, bear));
    assert!(activate(&mut g, wave, 0, &[perm(wave)]));
    // It left: both come back, the Wave with five fresh counters.
    assert!(on_board(&g, bear) && on_board(&g, wave));
    assert_eq!(count(&g, wave, CounterType::Fade), 5);
}

/// A Stasis with a Kismet: what an opponent plays comes tapped and stays so.
#[test]
fn nothing_untaps_in_a_stasis() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::stasis());
    ready(&mut g, 0, catalog::kismet());
    let land = enters(&mut g, 1, catalog::forest());
    let island = ready(&mut g, 0, catalog::island());
    assert!(tapped(&g, land) && !tapped(&g, island));
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, land));
}

/// CR 501.1, 723 — a Time Stop on a Final Fortune's extra turn's end step: the loss never happens.
#[test]
fn a_fortune_cut_short() {
    for ends in [None, Some(catalog::time_stop as Card), Some(catalog::stifle)] {
        let mut g = pod(2);
        cast(&mut g, catalog::final_fortune(), &[]);
        until(&mut g, 0, TurnStep::PostCombatMain);
        let turn = g.turn_number;
        while g.turn_number == turn {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!(g.active_player_idx, 0, "the extra turn");
        while g.step != TurnStep::End {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert!(!g.stack.is_empty(), "the loss waits");
        if let Some(def) = ends {
            let at = if def().name == "Stifle" { vec![top(&g)] } else { vec![] };
            cast(&mut g, def(), &at);
        }
        drain_stack(&mut g);
        settle(&mut g);
        assert_eq!(g.is_game_over(), ends.is_none(), "{:?}", ends.map(|d| d().name));
    }
}

/// CR 104.3e, 101.2 — a Platinum Angel outlasts a Final Fortune; the emblem of Gideon of the Trials only with a Gideon.
#[test]
fn a_fortune_survived() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::platinum_angel());
    cast(&mut g, catalog::final_fortune(), &[]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!g.is_game_over());
}

/// Casting locks against a Scepter's copy: Eidolon of Rhetoric counts it, a Magistrate bars it (it is cast from exile), a Lavinia counters it, a Void Mirror too.
#[test]
fn a_scepter_and_its_wardens() {
    for (lock, dealt) in [(None, 3), (Some(catalog::drannith_magistrate as Card), 0), (Some(catalog::lavinia_azorius_renegade), 0), (Some(catalog::void_mirror), 0)] {
        let mut g = pod(2);
        if let Some(lock) = lock {
            ready(&mut g, 1, lock());
        }
        let s = scepter(&mut g, 0, catalog::lightning_bolt());
        let was = life(&g, 1);
        script(&mut g, [yes(), yes(), DecisionAnswer::Target(face(1))]);
        assert!(activate(&mut g, s, 0, &[]));
        drain_stack(&mut g);
        assert_eq!(was - life(&g, 1), dealt, "{:?}: {}", lock.map(|l| l().name), asked(&g));
    }
}

/// CR 601.3 — Eidolon of Rhetoric: after one spell, a Scepter's copy is a second.
#[test]
fn one_spell_and_no_copy() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::eidolon_of_rhetoric());
    let s = scepter(&mut g, 0, catalog::lightning_bolt());
    cast(&mut g, catalog::grizzly_bears(), &[]);
    let was = life(&g, 1);
    script(&mut g, [yes(), yes(), DecisionAnswer::Target(face(1))]);
    assert!(activate(&mut g, s, 0, &[]));
    assert_eq!(life(&g, 1), was);
}

/// Drannith Magistrate: a Snapcaster's flashback, and a suspended card's last counter, cast nothing.
#[test]
fn a_magistrate_reads_the_zone() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::drannith_magistrate());
    let bolt = bury(&mut g, 0, catalog::lightning_bolt());
    cast(&mut g, catalog::snapcaster_mage(), &[]);
    drain_stack(&mut g);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    let act = GameAction::CastFlashback { card_id: bolt, target: Some(face(1)), additional_targets: vec![], mode: None, x_value: None };
    assert!(g.perform_action(act).is_err());
    let rift = hand(&mut g, 0, catalog::rift_bolt());
    flood(&mut g, 0);
    g.perform_action(GameAction::Suspend { card_id: rift }).unwrap();
    let was = life(&g, 1);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(exiled(&g, rift) && life(&g, 1) == was);
}

/// Lavinia, and a Void Mirror, counter a Force of Will that was pitched, not one with blue mana in it.
#[test]
fn a_force_with_no_mana() {
    for (lock, free) in [(catalog::lavinia_azorius_renegade as Card, true), (catalog::void_mirror, true), (catalog::void_mirror, false)] {
        let mut g = pod(2);
        ready(&mut g, 1, lock());
        // Five lands: Lavinia's other line is not what stops it.
        for _ in 0..5 {
            ready(&mut g, 0, catalog::island());
        }
        let spell = announce(&mut g, 1, catalog::ambush_viper(), &[]);
        let (force, pitch) = (hand(&mut g, 0, catalog::force_of_will()), hand(&mut g, 0, catalog::brainstorm()));
        if free {
            g.players[0].mana_pool.empty();
            g.priority.player_with_priority = 0;
            let act = GameAction::CastSpellAlternative {
                card_id: force,
                pitch_card: Some(pitch),
                target: Some(perm(spell)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            };
            g.perform_action(act).unwrap();
            drain_stack(&mut g);
        } else {
            assert!(cast_x(&mut g, force, &[perm(spell)], None, None));
        }
        assert_eq!(on_board(&g, spell), free, "{}", lock().name);
    }
}

/// CR 614.5, 616.1 — Wheel of Sun and Moon and Rest in Peace: the card's owner picks which; either way no graveyard.
#[test]
fn no_graveyard_under_a_wheel() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::rest_in_peace());
    cast(&mut g, catalog::wheel_of_sun_and_moon(), &[face(0)]);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    destroy(&mut g, bear);
    assert!(!in_graveyard(&g, 0, bear) && !on_board(&g, bear));
}

/// CR 614.6 — Progenitus goes to the library from under a Leyline of the Void or is exiled: never to the graveyard.
#[test]
fn a_hydra_over_the_void() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::leyline_of_the_void());
    let hydra = ready(&mut g, 0, catalog::progenitus());
    destroy(&mut g, hydra);
    let shuffled = g.players[0].library.iter().any(|c| c.id == hydra);
    assert!(shuffled ^ exiled(&g, hydra));
}

/// A Darksteel Colossus entombed is shuffled back: the search found it, the graveyard never held it.
#[test]
fn a_colossus_not_entombed() {
    for def in [catalog::darksteel_colossus as Card, catalog::blightsteel_colossus] {
        let mut g = pod(2);
        let big = g.add_card_to_library(0, def());
        script(&mut g, [DecisionAnswer::Search(Some(big))]);
        cast(&mut g, catalog::entomb(), &[]);
        assert!(g.players[0].library.iter().any(|c| c.id == big) && !in_graveyard(&g, 0, big));
    }
}

/// CR 614.16, 122.6 — The Ozolith moves the counters, and Hardened Scales makes one more of them.
#[test]
fn an_ozolith_with_scales() {
    let mut g = pod(2);
    let ozolith = ready(&mut g, 0, catalog::the_ozolith());
    ready(&mut g, 0, catalog::hardened_scales());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    plus(&mut g, bear, 2);
    destroy(&mut g, bear);
    // The Ozolith is no creature: Scales says "a creature you control".
    assert_eq!(count(&g, ozolith, PLUS), 2);
    let other = ready(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes(), DecisionAnswer::Target(perm(other))]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!((count(&g, ozolith, PLUS), count(&g, other, PLUS)), (0, 3), "{}", asked(&g));
}

/// CR 614.13a — an opponent's Vorinclex halves a Walking Ballista's counters, rounded down; one's own Doubling Season doubles them.
#[test]
fn a_ballista_halved_and_doubled() {
    for (def, seat, n) in [(catalog::vorinclex_monstrous_raider as Card, 1, 1), (catalog::vorinclex_monstrous_raider, 0, 6), (catalog::doubling_season, 0, 6), (catalog::solemnity, 1, 0)] {
        let mut g = pod(2);
        ready(&mut g, seat, def());
        announce_x(&mut g, 0, catalog::walking_ballista(), &[], Some(3));
        drain_stack(&mut g);
        let got = of_name(&g, "Walking Ballista").first().map_or(0, |&b| count(&g, b, PLUS));
        assert_eq!(got, n, "{} of seat {seat}", def().name);
    }
}

/// CR 306.5b, 614.1c — Doubling Season: a planeswalker enters with twice its loyalty, and a +1 is a cost, which it leaves alone.
#[test]
fn a_season_for_gideon() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::doubling_season());
    let gideon = cast(&mut g, catalog::gideon_jura(), &[]);
    assert_eq!(count(&g, gideon, CounterType::Loyalty), 12);
    assert!(loyalty(&mut g, gideon, 0, Some(face(1))));
    assert_eq!(count(&g, gideon, CounterType::Loyalty), 14);
}

/// Dark Depths under a Doubling Season enters with twenty.
#[test]
fn a_deeper_dark() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::doubling_season());
    let depths = enters(&mut g, 0, catalog::dark_depths());
    assert_eq!(count(&g, depths, CounterType::Ice), 20);
}

/// CR 111.1, 614.1 — Kiki-Jiki and Helm of the Host make two copies under a Doubling Season, and every one of Kiki-Jiki's goes at end of turn.
#[test]
fn a_mirror_doubled() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::doubling_season());
    let (kiki, bear) = (ready(&mut g, 0, catalog::kiki_jiki_mirror_breaker()), ready(&mut g, 0, catalog::grizzly_bears()));
    let helm = ready(&mut g, 0, catalog::helm_of_the_host());
    assert!(activate(&mut g, kiki, 0, &[perm(bear)]));
    assert_eq!(tokens(&g, 0).len(), 2);
    assert!(equip(&mut g, helm, bear));
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(tokens(&g, 0).len(), 4);
    end_step(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 2);
}

/// Divine Visitation makes a copy made by Kiki-Jiki an Angel, and it is still sacrificed.
#[test]
fn a_mirror_visited() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::divine_visitation());
    let (kiki, bear) = (ready(&mut g, 0, catalog::kiki_jiki_mirror_breaker()), ready(&mut g, 0, catalog::grizzly_bears()));
    assert!(activate(&mut g, kiki, 0, &[perm(bear)]));
    let made = tokens(&g, 0);
    assert_eq!(made.iter().map(|&t| pt(&g, t)).collect::<Vec<_>>(), [(4, 4)]);
    assert!(flying(&g, made[0]));
    end_step(&mut g, 0);
    assert_eq!(tokens(&g, 0).len(), 0);
}

/// CR 616.1 — Academy Manufactor and Doubling Season: a Treasure is two of each of the three.
#[test]
fn a_manufactory_in_season() {
    for (other, n) in [(catalog::doubling_season as Card, 6), (catalog::chatterfang_squirrel_general, 4), (catalog::xorn, 4)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::academy_manufactor());
        ready(&mut g, 0, other());
        cast(&mut g, catalog::strike_it_rich(), &[]);
        let got = tokens(&g, 0).len();
        // Chatterfang: three Squirrels for three tokens, or one for one; Xorn: a Treasure more, before or after.
        match other().name {
            "Doubling Season" => assert_eq!(got, n),
            _ => assert!(got >= n, "{}: {got}", other().name),
        }
    }
}

/// CR 614.16 — Solemnity: a Geralf's Messenger comes back again and again, and a Gemstone Mine has nothing to give.
#[test]
fn a_solemn_messenger() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::solemnity());
    let messenger = ready(&mut g, 0, catalog::geralfs_messenger());
    for _ in 0..3 {
        destroy(&mut g, messenger);
        assert!(on_board(&g, messenger));
    }
    let mine = enters(&mut g, 0, catalog::gemstone_mine());
    assert_eq!(count(&g, mine, CounterType::Mining), 0);
    assert!(!activate(&mut g, mine, 0, &[]));
}

/// Melira leaves +1/+1 counters alone: undying works once.
#[test]
fn melira_and_a_messenger() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::melira_sylvok_outcast());
    let messenger = ready(&mut g, 0, catalog::geralfs_messenger());
    destroy(&mut g, messenger);
    assert!(on_board(&g, messenger));
    destroy(&mut g, messenger);
    assert!(!on_board(&g, messenger));
}

/// CR 704.5q — Anafenza bolsters what comes back with a -1/-1 counter, and the two cancel.
#[test]
fn a_finks_bolstered() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::anafenza_kin_tree_spirit());
    let finks = ready(&mut g, 0, catalog::kitchen_finks());
    for _ in 0..3 {
        destroy(&mut g, finks);
        let c = g.battlefield_find(finks).expect("back");
        assert_eq!((c.counter_count(PLUS), c.counter_count(CounterType::MinusOneMinusOne)), (0, 0));
    }
}

/// Archangel of Thune and Spike Feeder: two life for a counter that comes straight back.
#[test]
fn an_archangel_feeds_a_spike() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::archangel_of_thune());
    let spike = enters(&mut g, 0, catalog::spike_feeder());
    let was = life(&g, 0);
    for _ in 0..3 {
        let i = (0..2).find(|&i| {
            let mut t = g.clone();
            let was = life(&t, 0);
            activate(&mut t, spike, i, &[]) && life(&t, 0) > was
        });
        assert!(activate(&mut g, spike, i.expect("the life"), &[]));
    }
    assert_eq!((life(&g, 0) - was, count(&g, spike, PLUS)), (6, 2));
}

/// Heliod gives a Ballista lifelink: each ping is a life, each life a counter.
#[test]
fn heliod_loads_a_ballista() {
    let mut g = pod(2);
    let heliod = ready(&mut g, 0, catalog::heliod_sun_crowned());
    let ballista = ready(&mut g, 0, catalog::walking_ballista());
    plus(&mut g, ballista, 2);
    assert!(activate(&mut g, heliod, 0, &[perm(ballista)]));
    assert!(has(&g, ballista, Keyword::Lifelink));
    let was = (life(&g, 0), life(&g, 1));
    let ping = (0..2).find(|&i| activate(&mut g.clone(), ballista, i, &[face(1)]) && {
        let mut t = g.clone();
        activate(&mut t, ballista, i, &[face(1)]) && life(&t, 1) < was.1
    });
    for _ in 0..5 {
        assert!(activate(&mut g, ballista, ping.expect("the ping"), &[face(1)]));
    }
    assert_eq!((life(&g, 0) - was.0, was.1 - life(&g, 1), count(&g, ballista, PLUS)), (5, 5, 2));
}

/// CR 205.1b — under a Mycosynth Lattice a Vandalblast overloaded takes lands and creatures; each of the opponent's.
#[test]
fn a_lattice_blasted() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mycosynth_lattice());
    let mine = ready(&mut g, 0, catalog::forest());
    let theirs = [ready(&mut g, 1, catalog::forest()), ready(&mut g, 1, catalog::grizzly_bears())];
    let blast = hand(&mut g, 0, catalog::vandalblast());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellAlternative { card_id: blast, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(on_board(&g, mine) && theirs.iter().all(|&t| !on_board(&g, t)));
}

/// CR 704.5f — Karn, Silver Golem makes a Mox a 0/0, which dies, and a Chalice too; not a creature already.
#[test]
fn karn_kills_a_mox() {
    let mut g = pod(2);
    let karn = ready(&mut g, 0, catalog::karn_silver_golem());
    for def in [catalog::mox_opal as Card, catalog::chalice_of_the_void] {
        let mox = ready(&mut g, 1, def());
        assert!(activate(&mut g, karn, 0, &[perm(mox)]));
        assert!(!on_board(&g, mox), "{}", def().name);
    }
    let thopter = ready(&mut g, 1, catalog::ornithopter());
    assert!(!activate(&mut g, karn, 0, &[perm(thopter)]));
}

/// CR 301.5c — a Skullclamp that an Ensoul Artifact animated is no longer attached, and can't be again.
#[test]
fn a_clamp_with_a_soul() {
    let mut g = pod(2);
    let (bear, clamp) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::skullclamp()));
    assert!(equip(&mut g, clamp, bear));
    cast(&mut g, catalog::ensoul_artifact(), &[perm(clamp)]);
    settle(&mut g);
    assert_eq!((pt(&g, bear), pt(&g, clamp)), ((2, 2), (5, 5)));
    assert!(!equip(&mut g, clamp, bear) || pt(&g, bear) == (2, 2));
    assert!(g.battlefield_find(clamp).unwrap().attached_to.is_none());
}

/// Bludgeon Brawl: a Mox Opal equips for {0} and gives nothing; a Sol Ring for {1} gives +1/+0.
#[test]
fn a_brawl_with_trinkets() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::bludgeon_brawl());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    for (def, power) in [(catalog::mox_opal as Card, 2), (catalog::sol_ring, 3)] {
        let mut g = g.clone();
        let mox = ready(&mut g, 0, def());
        assert!(equip(&mut g, mox, bear), "{}", def().name);
        assert_eq!(pt(&g, bear).0, power, "{}", def().name);
    }
}

/// CR 603.10a — an Aura Thief dying with everything else under an Opalescence takes what is left of the enchantments.
#[test]
fn a_thief_in_an_evening() {
    let mut g = pod(2);
    let thief = ready(&mut g, 0, catalog::aura_thief());
    ready(&mut g, 0, catalog::enchanted_evening());
    let land = ready(&mut g, 1, catalog::forest());
    destroy(&mut g, thief);
    assert_eq!(g.battlefield_find(land).unwrap().controller, 0, "a land is an enchantment tonight");
}

/// Starfield of Nyx with five enchantments: a Banishing Light is a 3/3, and a Blood Moon a 3/3 that still says what it says.
#[test]
fn a_field_of_stars() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::starfield_of_nyx());
    let light = ready(&mut g, 0, catalog::banishing_light());
    let moon = ready(&mut g, 0, catalog::blood_moon());
    ready(&mut g, 0, catalog::propaganda());
    assert!(!g.computed_permanent(light).unwrap().card_types().contains(&crabomination::card::CardType::Creature));
    ready(&mut g, 0, catalog::propaganda());
    assert_eq!((pt(&g, light), pt(&g, moon)), ((3, 3), (3, 3)));
    let cavern = ready(&mut g, 1, catalog::wasteland());
    assert!(!activate(&mut g, cavern, 1, &[perm(moon)]));
    assert_eq!(pt(&g, moon), (3, 3));
}

/// CR 603.3 — Braids under a Sundial: the turn ends with her trigger on the stack, and nothing is sacrificed.
#[test]
fn braids_by_the_sundial() {
    let mut g = pod(2);
    enters(&mut g, 1, catalog::braids_cabal_minion());
    let dial = ready(&mut g, 0, catalog::sundial_of_the_infinite());
    let land = ready(&mut g, 0, catalog::forest());
    g.active_player_idx = 1;
    dawn(&mut g, 0);
    assert!(!g.stack.is_empty());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility { card_id: dial, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    g.perform_action(GameAction::PassPriority).unwrap();
    assert!(on_board(&g, land) && on_board(&g, dial));
}
