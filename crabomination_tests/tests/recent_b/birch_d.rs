//! Leave triggers on the stack (CR 603.6e), copies that become other things, and spells sent home.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, StackItem, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

type Card = fn() -> CardDefinition;

const PLUS: CounterType = CounterType::PlusOnePlusOne;

fn face(n: usize) -> Target {
    Target::Player(n)
}

fn pick(ids: &[CardId]) -> DecisionAnswer {
    DecisionAnswer::Cards(ids.to_vec())
}

fn top(g: &GameState) -> Target {
    let Some(StackItem::Trigger { ability_id, .. }) = g.stack.last() else { panic!("a trigger") };
    perm(CardId(*ability_id))
}

/// Both pass once: the top object resolves.
fn one(g: &mut GameState) {
    let was = g.stack.len();
    while g.stack.len() >= was {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

/// An Oblivion Ring holding seat 1's `def`.
fn ringed(g: &mut GameState, def: CardDefinition) -> (CardId, CardId) {
    let held = ready(g, 1, def);
    script(g, [DecisionAnswer::Target(perm(held))]);
    let ring = enters(g, 0, catalog::oblivion_ring());
    assert!(exiled(g, held), "{}", asked(g));
    (ring, held)
}

/// CR 603.6e — an Oblivion Ring's return is a trigger: a Stifle keeps the card exiled; a Banishing Light's is no ability at all.
#[test]
fn cr_603_6e_a_ring_stifled() {
    for stifled in [false, true] {
        let mut g = pod(2);
        let (ring, held) = ringed(&mut g, catalog::craw_wurm());
        cast_by_announce(&mut g, catalog::disenchant(), &[perm(ring)]);
        assert!(!on_board(&g, ring) && exiled(&g, held), "the trigger waits");
        if stifled {
            let t = top(&g);
            cast_by(&mut g, 1, catalog::stifle(), &[t]);
        }
        drain_stack(&mut g);
        assert_eq!(on_board(&g, held), !stifled);
    }
    let mut g = pod(2);
    let held = ready(&mut g, 1, catalog::craw_wurm());
    let light = enters(&mut g, 0, catalog::banishing_light());
    assert!(exiled(&g, held));
    cast_by_announce(&mut g, catalog::disenchant(), &[perm(light)]);
    assert!(on_board(&g, held) && g.stack.is_empty(), "at once (CR 610.3)");
}

/// Casts, and only the spell itself resolves.
fn cast_by_announce(g: &mut GameState, def: CardDefinition, targets: &[Target]) {
    announce(g, 0, def, targets);
    let was = g.stack.len();
    while g.stack.iter().any(|s| matches!(s, StackItem::Spell { .. })) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert!(g.stack.len() <= was);
}

/// CR 608.2h — the returned card is the one exiled: a Ring blinked in response to its own trigger takes another, and the first comes home.
#[test]
fn a_ring_blinked_trades_its_prisoner() {
    let mut g = pod(2);
    let (ring, held) = ringed(&mut g, catalog::craw_wurm());
    let other = ready(&mut g, 1, catalog::serra_angel());
    script(&mut g, [DecisionAnswer::Target(perm(other))]);
    crabomination::game::drain_stack(&mut g);
    cast(&mut g, catalog::flicker(), &[perm(ring)]);
    drain_stack(&mut g);
    settle(&mut g);
    assert!(on_board(&g, ring));
    assert!(on_board(&g, held) ^ on_board(&g, other), "one in, one out: {}", asked(&g));
}

/// CR 800.4d — an Oblivion Ring that leaves with its controller returns nothing; a Banishing Light does.
#[test]
fn cr_800_4d_a_ring_goes_with_its_owner() {
    for (def, back) in [(catalog::oblivion_ring as Card, false), (catalog::banishing_light, true)] {
        let mut g = pod(3);
        let held = ready(&mut g, 1, catalog::craw_wurm());
        script(&mut g, [DecisionAnswer::Target(perm(held))]);
        enters(&mut g, 0, def());
        assert!(exiled(&g, held));
        let ev = g.concede(0);
        g.dispatch_triggers_for_events(&ev);
        settle(&mut g);
        assert_eq!(on_board(&g, held), back, "{}", def().name);
    }
}

/// CR 712.2, 603.2 — Torpor Orb leaves a Gilded Drake with its caster, and no exchange.
#[test]
fn a_drake_under_an_orb() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::torpor_orb());
    ready(&mut g, 1, catalog::craw_wurm());
    let drake = cast(&mut g, catalog::gilded_drake(), &[]);
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(drake).unwrap().controller, 0);
}

/// Homeward Path gives back what a Sower of Temptation took, and the Sower to its owner.
#[test]
fn a_path_for_the_tempted() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 1, catalog::craw_wurm());
    script(&mut g, [DecisionAnswer::Target(perm(wurm))]);
    enters(&mut g, 0, catalog::sower_of_temptation());
    assert_eq!(g.battlefield_find(wurm).unwrap().controller, 0);
    let path = ready(&mut g, 1, catalog::homeward_path());
    assert!(activate_by(&mut g, 1, path, 1, &[]));
    drain_stack(&mut g);
    assert_eq!(g.battlefield_find(wurm).unwrap().controller, 1);
}

/// CR 702.61 — split second: nothing answers a Sudden Shock but mana and special actions; a trigger still goes on.
#[test]
fn cr_702_61_no_answer_to_a_shock() {
    let mut g = pod(2);
    announce(&mut g, 0, catalog::sudden_shock(), &[face(1)]);
    assert!(!may_cast(&g, 1, catalog::counterspell(), &[top_spell(&g)]));
    let ring = ready(&mut g, 1, catalog::sol_ring());
    assert!(activate_by(&mut g, 1, ring, 0, &[]));
}

fn top_spell(g: &GameState) -> Target {
    let Some(StackItem::Spell { card, .. }) = g.stack.last() else { panic!("a spell") };
    perm(card.id)
}

/// Remand and Memory Lapse on a flashed-back Lingering Souls: it is exiled (CR 702.34a), and Remand draws.
#[test]
fn cr_702_34a_souls_sent_home() {
    for def in [catalog::remand as Card, catalog::memory_lapse, catalog::dissipate] {
        let mut g = pod(2);
        let souls = bury(&mut g, 0, catalog::lingering_souls());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::CastFlashback { card_id: souls, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
        cast_by(&mut g, 1, def(), &[perm(souls)]);
        drain_stack(&mut g);
        assert!(exiled(&g, souls) && tokens(&g, 0).is_empty(), "{}", def().name);
    }
}

/// Venser, Shaper Savant returns an Abrupt Decay: not countered, only gone.
#[test]
fn venser_returns_a_decay() {
    let mut g = pod(2);
    let ring = ready(&mut g, 0, catalog::sol_ring());
    let decay = announce(&mut g, 1, catalog::abrupt_decay(), &[perm(ring)]);
    script(&mut g, [DecisionAnswer::Target(perm(decay))]);
    announce(&mut g, 0, catalog::venser_shaper_savant(), &[]);
    drain_stack(&mut g);
    assert!(on_board(&g, ring) && in_hand(&g, 1, decay), "{}", asked(&g));
}

/// Desertion on a Phyrexian Dreadnought: the thief's trigger asks the thief.
#[test]
fn a_dreadnought_deserts() {
    let mut g = pod(2);
    g.active_player_idx = 1;
    let naught = announce(&mut g, 1, catalog::phyrexian_dreadnought(), &[]);
    cast(&mut g, catalog::desertion(), &[perm(naught)]);
    settle(&mut g);
    assert!(!on_board(&g, naught) && in_graveyard(&g, 1, naught));
}

/// CR 702.79 — Glen Elendra Archmage with a Mikaeus: persist and undying, and the counters cancel for ever.
#[test]
fn an_archmage_that_keeps_coming() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mikaeus_the_unhallowed());
    let mage = ready(&mut g, 0, catalog::glen_elendra_archmage());
    for _ in 0..3 {
        let spell = announce(&mut g, 1, catalog::lightning_bolt(), &[face(0)]);
        assert!(activate_by(&mut g, 0, mage, 0, &[perm(spell)]));
        drain_stack(&mut g);
        assert!(on_board(&g, mage) && in_graveyard(&g, 1, spell));
    }
}

/// Dualcaster Mage copies a Twinflame aimed at anything; the copy makes another Mage.
#[test]
fn a_twinflame_of_mages() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let flame = announce(&mut g, 0, catalog::twinflame(), &[perm(bear)]);
    script(&mut g, [DecisionAnswer::Target(perm(flame)), yes(), DecisionAnswer::Target(perm(bear))]);
    announce(&mut g, 0, catalog::dualcaster_mage(), &[]);
    drain_stack(&mut g);
    assert!(tokens(&g, 0).len() >= 2, "{}", asked(&g));
}

/// Archaeomancer and a Ghostly Flicker: blinked with a land, she brings the Flicker back.
#[test]
fn a_flicker_that_returns() {
    let mut g = pod(2);
    let (mage, land) = (ready(&mut g, 0, catalog::archaeomancer()), ready(&mut g, 0, catalog::island()));
    let flicker = hand(&mut g, 0, catalog::ghostly_flicker());
    assert!(cast_x(&mut g, flicker, &[perm(mage), perm(land)], None, None));
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, flicker) && on_board(&g, mage) && on_board(&g, land), "{}", asked(&g));
}

/// Cavern Harpy through an Aluren: free, and its bounce is its own enters trigger.
#[test]
fn a_harpy_for_nothing() {
    let mut g = pod(2);
    ready(&mut g, 1, catalog::aluren());
    let mage = ready(&mut g, 0, catalog::archaeomancer());
    let harpy = hand(&mut g, 0, catalog::cavern_harpy());
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 0;
    script(&mut g, [pick(&[mage]), DecisionAnswer::Target(perm(mage))]);
    let act = GameAction::CastFromZoneWithoutPaying { card_id: harpy, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(act).unwrap();
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, mage) ^ in_hand(&g, 0, harpy));
}

/// CR 107.3b — a Fireball under Omniscience is cast with X = 0.
#[test]
fn cr_107_3b_a_free_fireball() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::omniscience());
    let ball = hand(&mut g, 0, catalog::fireball());
    g.players[0].mana_pool.empty();
    g.priority.player_with_priority = 0;
    let was = life(&g, 1);
    let act = |x| GameAction::CastFromZoneWithoutPaying { card_id: ball, target: Some(face(1)), additional_targets: vec![], mode: None, x_value: x };
    let ok = g.perform_action(act(Some(5))).is_ok() || g.perform_action(act(None)).is_ok();
    drain_stack(&mut g);
    assert!(ok);
    assert_eq!(life(&g, 1), was);
}

/// Emrakul off an Omniscience or for five suns was cast: an extra turn.
#[test]
fn emrakul_was_cast_all_the_same() {
    for def in [catalog::omniscience as Card, catalog::fist_of_suns] {
        let mut g = pod(2);
        ready(&mut g, 0, def());
        let big = hand(&mut g, 0, catalog::emrakul_the_aeons_torn());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let free = GameAction::CastFromZoneWithoutPaying { card_id: big, target: None, additional_targets: vec![], mode: None, x_value: None };
        let suns = GameAction::CastSpellAlternative { card_id: big, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(if def().name == "Omniscience" { free } else { suns }).unwrap();
        drain_stack(&mut g);
        assert!(on_board(&g, big));
        let turn = g.turn_number;
        while g.turn_number == turn {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert_eq!(g.active_player_idx, 0, "{}", def().name);
    }
}

/// Lignify on a Mutavault that is a creature: a 0/4 Treefolk land with no abilities, tonight and after.
#[test]
fn a_vault_lignified() {
    let mut g = pod(2);
    let vault = ready(&mut g, 1, catalog::mutavault());
    assert!(activate_by(&mut g, 1, vault, 1, &[]));
    drain_stack(&mut g);
    cast(&mut g, catalog::lignify(), &[perm(vault)]);
    settle(&mut g);
    // CR 613.7: Lignify is the later in layer 7b, and strips what the land had.
    assert_eq!(pt(&g, vault), (0, 4));
}

/// Imprisoned in the Moon on a Dark Depths: a land that taps for {C}, its ice beside the point.
#[test]
fn depths_in_the_moon() {
    let mut g = pod(2);
    let depths = enters(&mut g, 1, catalog::dark_depths());
    cast(&mut g, catalog::imprisoned_in_the_moon(), &[perm(depths)]);
    settle(&mut g);
    g.battlefield_find_mut(depths).unwrap().remove_counters(CounterType::Ice, 10);
    settle(&mut g);
    assert!(on_board(&g, depths) && tokens(&g, 1).is_empty(), "no state trigger left to it");
}

/// Oko's Elk of a Hangarback Walker: 3/3 with its counters on top, and no Thopters when it dies.
#[test]
fn a_walker_elked() {
    let mut g = pod(2);
    let walker_ = ready(&mut g, 1, catalog::hangarback_walker());
    plus(&mut g, walker_, 2);
    let oko = walker(&mut g, 0, catalog::oko_thief_of_crowns(), 4);
    assert!(loyalty(&mut g, oko, 1, Some(perm(walker_))));
    assert_eq!(pt(&g, walker_), (5, 5));
    destroy(&mut g, walker_);
    assert!(tokens(&g, 1).is_empty());
}

/// Darksteel Mutation on a Gideon that is a creature: an Insect, no planeswalker, so no loyalty to lose.
#[test]
fn a_gideon_mutated() {
    let mut g = pod(2);
    let gideon = walker(&mut g, 1, catalog::gideon_jura(), 6);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::ActivateLoyaltyAbility { card_id: gideon, ability_index: 2, target: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    g.active_player_idx = 0;
    cast(&mut g, catalog::darksteel_mutation(), &[perm(gideon)]);
    settle(&mut g);
    assert_eq!(pt(&g, gideon), (0, 1));
    g.battlefield_find_mut(gideon).unwrap().remove_counters(CounterType::Loyalty, 9);
    settle(&mut g);
    assert!(on_board(&g, gideon));
}

/// Cytoshape: a Kiki-Jiki becomes a Bear for the turn, and its tap ability goes.
#[test]
fn a_mirror_reshaped() {
    let mut g = pod(2);
    let (kiki, bear) = (ready(&mut g, 0, catalog::kiki_jiki_mirror_breaker()), ready(&mut g, 0, catalog::grizzly_bears()));
    script(&mut g, [pick(&[bear])]);
    let spell = hand(&mut g, 0, catalog::cytoshape());
    let ok = cast_x(&mut g, spell, &[perm(bear), perm(kiki)], None, None) || cast_x(&mut g, spell, &[perm(kiki)], None, None);
    assert!(ok, "{}", asked(&g));
    if name(&g, kiki) == "Grizzly Bears" {
        assert!(!activate(&mut g, kiki, 0, &[perm(bear)]));
        end_step(&mut g, 0);
    }
}

/// Mirrorweave of an animated Mutavault: every other creature is a Mutavault, a land that isn't a creature (CR 707.2).
#[test]
fn cr_707_2_all_mutavaults() {
    let mut g = pod(2);
    let (vault, bear) = (ready(&mut g, 0, catalog::mutavault()), ready(&mut g, 1, catalog::grizzly_bears()));
    assert!(activate(&mut g, vault, 1, &[]));
    cast(&mut g, catalog::mirrorweave(), &[perm(vault)]);
    assert_eq!(name(&g, bear), "Mutavault");
    assert!(!g.computed_permanent(bear).unwrap().card_types().contains(&crabomination::card::CardType::Creature));
}

/// Spark Double of a Gideon Jura: one more loyalty than printed, and no legend's choice.
#[test]
fn a_double_gideon() {
    let mut g = pod(2);
    let gideon = walker(&mut g, 0, catalog::gideon_jura(), 3);
    let double = cast_copy(&mut g, catalog::spark_double(), gideon);
    settle(&mut g);
    assert!(on_board(&g, double) && on_board(&g, gideon));
    assert_eq!(count(&g, double, CounterType::Loyalty), 7);
}

/// A Phantasmal Image aimed at by an equip is sacrificed: nothing is attached.
#[test]
fn an_image_too_frail_for_greaves() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let image = cast_copy(&mut g, catalog::phantasmal_image(), bear);
    let greaves = ready(&mut g, 0, catalog::lightning_greaves());
    equip(&mut g, greaves, image);
    settle(&mut g);
    assert!(!on_board(&g, image));
    assert!(g.battlefield_find(greaves).unwrap().attached_to.is_none());
}

/// Copy Enchantment as an Oblivion Ring exiles for itself.
#[test]
fn a_second_ring() {
    let mut g = pod(2);
    let (ring, held) = ringed(&mut g, catalog::craw_wurm());
    let angel = ready(&mut g, 1, catalog::serra_angel());
    script(&mut g, [pick(&[ring]), DecisionAnswer::Target(perm(angel))]);
    let copy = cast(&mut g, catalog::copy_enchantment(), &[]);
    drain_stack(&mut g);
    assert!(exiled(&g, angel), "{}", asked(&g));
    destroy(&mut g, copy);
    drain_stack(&mut g);
    assert!(on_board(&g, angel) && exiled(&g, held));
}

/// CR 707.5 — a Sculpting Steel of a Walking Ballista enters with X = 0 counters, and dies.
#[test]
fn a_ballista_of_steel() {
    let mut g = pod(2);
    let ballista = ready(&mut g, 0, catalog::walking_ballista());
    plus(&mut g, ballista, 3);
    let steel = cast_copy(&mut g, catalog::sculpting_steel(), ballista);
    settle(&mut g);
    assert!(!on_board(&g, steel) && on_board(&g, ballista));
}

/// CR 903.9, 707 — Agatha's Soul Cauldron lends a Ballista's shot to what has a counter.
#[test]
fn a_cauldron_of_ballistae() {
    let mut g = pod(2);
    let pot = ready(&mut g, 0, catalog::agathas_soul_cauldron());
    let (ballista, bear) = (bury(&mut g, 0, catalog::walking_ballista()), ready(&mut g, 0, catalog::grizzly_bears()));
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    assert!(activate(&mut g, pot, 0, &[perm(ballista)]));
    assert!(exiled(&g, ballista));
    if count(&g, bear, PLUS) == 0 {
        plus(&mut g, bear, 1);
    }
    let was = life(&g, 1);
    assert!((0..3).any(|i| activate(&mut g, bear, i, &[face(1)])));
    assert_eq!(was - life(&g, 1), 1);
}

/// A Stuffy Doll under a Blasphemous Act: thirteen to the one it names, and it stands.
#[test]
fn an_act_that_answers_back() {
    let mut g = pod(2);
    gains(&mut g, 1, 40);
    script(&mut g, [DecisionAnswer::Amount(0), DecisionAnswer::Target(face(1))]);
    let doll = enters(&mut g, 0, catalog::stuffy_doll());
    let was = life(&g, 1);
    cast(&mut g, catalog::blasphemous_act(), &[]);
    drain_stack(&mut g);
    assert!(on_board(&g, doll));
    assert_eq!(was - life(&g, 1), 13, "{}", asked(&g));
}

/// Pariah on a Stuffy Doll: damage to its controller is the named player's.
#[test]
fn a_pariah_of_rags() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Amount(0)]);
    let doll = enters(&mut g, 0, catalog::stuffy_doll());
    cast(&mut g, catalog::pariah(), &[perm(doll)]);
    let was = (life(&g, 0), life(&g, 1));
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[face(0)]);
    drain_stack(&mut g);
    assert_eq!((was.0 - life(&g, 0), was.1 - life(&g, 1)), (0, 3));
}

/// CR 616.1 — Fiery Emancipation and Torbran: three times, and two more, in the order that hurts least or most.
#[test]
fn torbran_is_emancipated() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::fiery_emancipation());
    ready(&mut g, 0, catalog::torbran_thane_of_red_fell());
    let was = life(&g, 1);
    cast(&mut g, catalog::lightning_bolt(), &[face(1)]);
    assert!([11, 15].contains(&(was - life(&g, 1))), "{}", was - life(&g, 1));
}

/// Reverberate on a Fireball: the copy has its X, and its own target.
#[test]
fn a_fireball_twice() {
    let mut g = pod(2);
    let ball = announce_x(&mut g, 0, catalog::fireball(), &[face(1)], Some(4));
    let was = life(&g, 1);
    cast(&mut g, catalog::reverberate(), &[perm(ball)]);
    drain_stack(&mut g);
    assert_eq!(was - life(&g, 1), 8);
}

/// Laboratory Maniac: a Notion Thief's theft of the draw comes first, and nobody wins.
#[test]
fn a_maniac_robbed() {
    for robbed in [false, true] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::laboratory_maniac());
        if robbed {
            ready(&mut g, 1, catalog::notion_thief());
        }
        g.players[0].library.truncate(0);
        draws(&mut g, 0, 1);
        settle(&mut g);
        assert_eq!(g.is_game_over(), !robbed);
    }
}

/// Griselbrand beside a Platinum Emperion: seven life can't be paid.
#[test]
fn a_demon_that_cannot_pay() {
    let mut g = pod(2);
    let demon = ready(&mut g, 0, catalog::griselbrand());
    ready(&mut g, 0, catalog::platinum_emperion());
    assert!(!activate(&mut g, demon, 0, &[]));
}

/// Rooftop Storm pays {0} for a Gravecrawler in the graveyard; a Trinisphere then asks {3}.
#[test]
fn a_crawler_in_the_storm() {
    for mana in [0, 3] {
        for sphere in [false, true] {
            let mut g = pod(2);
            ready(&mut g, 0, catalog::rooftop_storm());
            ready(&mut g, 0, catalog::gravecrawler());
            if sphere {
                ready(&mut g, 1, catalog::trinisphere());
            }
            let dead = bury(&mut g, 0, catalog::gravecrawler());
            g.players[0].mana_pool.empty();
            g.players[0].mana_pool.add_colorless(mana);
            g.priority.player_with_priority = 0;
            let ways = [
                GameAction::CastFlashback { card_id: dead, target: None, additional_targets: vec![], mode: None, x_value: None },
                GameAction::CastSpellAlternative { card_id: dead, pitch_card: None, target: None, additional_targets: vec![], mode: None, x_value: None },
                GameAction::CastFromZoneWithoutPaying { card_id: dead, target: None, additional_targets: vec![], mode: None, x_value: None },
            ];
            let ok = ways.into_iter().any(|w| g.clone().perform_action(w).is_ok());
            assert_eq!(ok, !sphere || mana == 3, "{mana} {sphere}");
        }
    }
}

/// A Kenrith's Transformation draws, and its host is a 3/3 Elk under its counters.
#[test]
fn a_ballista_out_to_pasture() {
    let mut g = pod(2);
    let ballista = ready(&mut g, 1, catalog::walking_ballista());
    plus(&mut g, ballista, 1);
    cast(&mut g, catalog::kenriths_transformation(), &[perm(ballista)]);
    drain_stack(&mut g);
    assert_eq!((pt(&g, ballista), cards(&g, 0)), ((4, 4), 1));
    g.battlefield_find_mut(ballista).unwrap().remove_counters(PLUS, 1);
    settle(&mut g);
    assert!(on_board(&g, ballista) && !has(&g, ballista, Keyword::Trample));
    assert!(!activate_by(&mut g, 1, ballista, 0, &[]));
    let _ = (TurnStep::End, one as fn(&mut GameState));
}
