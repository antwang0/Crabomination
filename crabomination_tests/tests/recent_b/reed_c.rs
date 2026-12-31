//! Comprehensive Rules subrules no test had named, continued: costs, counters asked in passing, newer keywords.

use super::judge_kit::*;
use crabomination::card::{CardDefinition, CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::effect::{Effect, Selector, Value};
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::mana::Color;

const PLUS: CounterType = CounterType::PlusOnePlusOne;

type Card = fn() -> CardDefinition;

fn face(n: usize) -> Target {
    Target::Player(n)
}

/// Whether seat 0 can cast `def` with `colors` and `generic` colorless and nothing else.
fn affords(g: &GameState, def: Card, colors: &[Color], generic: u32) -> bool {
    let mut g = g.clone();
    g.players[0].mana_pool.empty();
    for c in colors {
        g.players[0].mana_pool.add(*c, 1);
    }
    g.players[0].mana_pool.add_colorless(generic);
    let card_id = hand(&mut g, 0, def());
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id, target: None, additional_targets: vec![], mode: None, x_value: None }).is_ok()
}

/// CR 118.7b-c — a colored reduction the cost has no such mana for comes off its generic, unless the card says it's
/// the colored mana alone (Edgewalker, Ragemonger, Morophon).
#[test]
fn cr_118_7b_less_of_a_color_it_hasnt() {
    use Color::{Black, Green, White};
    let mut g = pod(2);
    ready(&mut g, 0, catalog::aang_master_of_elements());
    assert!(affords(&g, catalog::grizzly_bears, &[], 0), "{{1}}{{G}} less five colors");
    assert!(!affords(&g, catalog::craw_wurm, &[], 0) && affords(&g, catalog::craw_wurm, &[Green], 0), "{{4}}{{G}}{{G}}: {{G}} and four");

    // Aven Riftwatcher isn't one; Cabal Archon {2}{B}, Daru Spiritualist {1}{W}, Edgewalker itself {1}{W}{B}.
    let mut g = pod(2);
    ready(&mut g, 0, catalog::edgewalker());
    assert!(affords(&g, catalog::cabal_archon, &[], 2) && !affords(&g, catalog::cabal_archon, &[], 1));
    assert!(affords(&g, catalog::edgewalker, &[], 1) && !affords(&g, catalog::edgewalker, &[], 0));
    assert!(!affords(&g, catalog::grizzly_bears, &[Green], 0) && affords(&g, catalog::white_knight, &[White, White], 0));

    let mut g = pod(2);
    ready(&mut g, 0, catalog::ragemonger());
    assert!(affords(&g, catalog::ragemonger, &[], 1) && !affords(&g, catalog::ragemonger, &[], 0));
    let _ = Black;
}

/// CR 107.3g — an X in a library is 0.
#[test]
fn cr_107_3g_bob_and_a_fireball() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::dark_confidant());
    on_top(&mut g, 0, catalog::fireball());
    let was = life(&g, 0);
    upkeep(&mut g, 0);
    assert_eq!((was - life(&g, 0), cards(&g, 0)), (1, 1));
}

/// CR 301.5b — whose creature it is matters as it's equipped, not after.
#[test]
fn cr_301_5b_a_stolen_bearer() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let axe = ready(&mut g, 0, catalog::bonesplitter());
    assert!(equip(&mut g, axe, bear));
    g.active_player_idx = 1;
    cast_by(&mut g, 1, catalog::act_of_treason(), &[perm(bear)]);
    settle(&mut g);
    assert_eq!((pt(&g, bear), g.battlefield_find(axe).unwrap().attached_to), ((4, 2), Some(bear)));
}

/// CR 508.3d — "attacks with three or more creatures" counts those declared.
#[test]
fn cr_508_3d_the_law_counts_three() {
    for (n, drawn) in [(2, 0), (3, 1)] {
        let mut g = pod(2);
        ready(&mut g, 0, catalog::aurelia_the_law_above());
        let herd: Vec<_> = (0..n).map(|_| (ready(&mut g, 0, catalog::grizzly_bears()), 1)).collect();
        assert!(attack_all(&mut g, &herd));
        settle(&mut g);
        assert_eq!(cards(&g, 0), drawn);
    }
}

/// CR 508.7c — the player reselected is an opponent of the attacker's controller.
#[test]
fn cr_508_7c_a_portal_to_somebody_else() {
    let mut g = pod(3);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.active_player_idx = 1;
    assert!(attack(&mut g, bear, 0));
    let mage = catalog::portal_mage();
    script(&mut g, [DecisionAnswer::Target(perm(bear)), yes(), DecisionAnswer::Target(face(1))]);
    enters(&mut g, 0, mage);
    let now = g.attacking().iter().find(|a| a.attacker == bear).map(|a| a.target);
    assert!(!matches!(now, Some(crabomination::game::types::AttackTarget::Player(1))), "{now:?}");
}

/// CR 110.2b — a stolen permanent spell enters under the thief.
#[test]
fn cr_110_2b_a_spell_commandeered() {
    let mut g = pod(2);
    let ring = announce(&mut g, 0, catalog::sol_ring(), &[]);
    announce(&mut g, 1, catalog::commandeer(), &[perm(ring)]);
    drain_stack(&mut g);
    let c = g.battlefield_find(ring).unwrap();
    assert_eq!((c.controller, c.owner), (1, 0));
}

/// CR 700.5a — devotion counts the mana costs of permanents after copying: a second Gray Merchant that's a Clone.
#[test]
fn cr_700_5a_devotion_of_a_copy() {
    let mut g = pod(2);
    let merchant = ready(&mut g, 0, catalog::gray_merchant_of_asphodel());
    let was = life(&g, 1);
    cast_copy(&mut g, catalog::clone_card(), merchant);
    settle(&mut g);
    assert_eq!(was - life(&g, 1), 4, "{{B}}{{B}} twice");
}

/// CR 702.182a — job select makes the Hero and puts the Equipment on it.
#[test]
fn cr_702_182a_a_hero_with_a_job() {
    let mut g = pod(2);
    let fist = cast(&mut g, catalog::monks_fist(), &[]);
    settle(&mut g);
    let hero = tokens(&g, 0);
    assert_eq!((hero.len(), name(&g, hero[0])), (1, "Hero"));
    assert_eq!(g.battlefield_find(fist).unwrap().attached_to, Some(hero[0]));
}

/// CR 702.191a — increment weighs what was spent against either of its numbers.
#[test]
fn cr_702_191a_more_than_it_is() {
    let mut g = pod(2);
    let colony = ready(&mut g, 0, catalog::cuboid_colony());
    let (p, t) = pt(&g, colony);
    let small = p.min(t);
    // One mana for a 1/1 is no more than it.
    cast(&mut g, catalog::sol_ring(), &[]);
    settle(&mut g);
    assert_eq!(count(&g, colony, PLUS), u32::from(1 > small));
    let had = count(&g, colony, PLUS);
    cast(&mut g, catalog::craw_wurm(), &[]);
    settle(&mut g);
    assert_eq!(count(&g, colony, PLUS), had + 1);
}

/// CR 702.194c, 702.174m — a target that comes with teamwork, or with a promised gift, isn't asked for without it.
#[test]
fn cr_702_194c_an_alliance_of_one() {
    let mut g = pod(2);
    let (bear, wurm) = (ready(&mut g, 1, catalog::grizzly_bears()), ready(&mut g, 1, catalog::craw_wurm()));
    assert!(may_cast(&g, 0, catalog::cruel_alliance(), &[perm(bear)]));
    assert!(!may_cast(&g, 0, catalog::cruel_alliance(), &[perm(wurm)]), "mana value 3 or less");
    let mut g = pod(2);
    assert!(may_cast(&g, 0, catalog::mind_spiral(), &[face(0)]), "no creature to tap");
    cast(&mut g, catalog::mind_spiral(), &[face(0)]);
    assert_eq!(cards(&g, 0), 3);
}

/// CR 702.195a-b — an enduring story is for the rest of the game, and any number of players may have one.
#[test]
fn cr_702_195a_a_story_endures() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::ori_keeper_of_songs());
    let rings = [ready(&mut g, 0, catalog::sol_ring()), ready(&mut g, 0, catalog::mind_stone())];
    settle(&mut g);
    assert!(g.players[0].enduring_story && !g.players[1].enduring_story);
    for r in rings {
        destroy(&mut g, r);
    }
    assert!(g.players[0].enduring_story);
}

/// CR 702.187c — mayhem without a cost: a land discarded this turn may be played, as the turn's land.
#[test]
fn cr_702_187c_an_industry_discarded() {
    let mut g = pod(2);
    let land = hand(&mut g, 0, catalog::oscorp_industries());
    g.priority.player_with_priority = 0;
    let play = |g: &GameState| {
        let mut g = g.clone();
        g.perform_action(GameAction::PlayLandFromGraveyard(land)).is_ok()
    };
    resolve(&mut g, &Effect::Discard { who: Selector::You, amount: Value::ONE, random: false }, CardId(0), 0);
    assert!(in_graveyard(&g, 0, land) && play(&g));
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(!play(&g), "not this turn");
}

/// CR 702.155b — read ahead starts at the chapter chosen, and the ones before it don't trigger.
#[test]
fn cr_702_155b_starting_at_the_third_chapter() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Amount(3)]);
    let saga = cast(&mut g, catalog::urza_assembles_the_titans(), &[]);
    drain_stack(&mut g);
    settle(&mut g);
    assert!(!on_board(&g, saga), "its last chapter done, {}", asked(&g));
}

/// CR 603.7h — "if this is the second time this ability has resolved this turn" counts resolutions, not triggers.
#[test]
fn cr_603_7h_the_second_time() {
    let mut g = pod(2);
    let snake = ready(&mut g, 0, catalog::venom_connoisseur());
    let other = ready(&mut g, 0, catalog::craw_wurm());
    let deadly = |g: &GameState, id| has(g, id, Keyword::Deathtouch);
    enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!((deadly(&g, snake), deadly(&g, other)), (true, false));
    enters(&mut g, 0, catalog::grizzly_bears());
    assert!(deadly(&g, other));
}

/// CR 702.161a — living metal: an artifact creature on its controller's turn alone.
#[test]
fn cr_702_161a_metal_that_lives_on_your_turn() {
    use crabomination::card::CardType;
    let mut g = pod(2);
    let robot = ready(&mut g, 0, catalog::ultra_magnus_tactician());
    resolve(&mut g, &Effect::Transform { what: Selector::This }, robot, 0);
    let alive = |g: &GameState| g.computed_permanent(robot).unwrap().card_types().contains(&CardType::Creature);
    assert!(alive(&g));
    g.active_player_idx = 1;
    settle(&mut g);
    assert!(!alive(&g));
}

/// CR 118.6a — a card with no mana cost is cast by an effect that needs none, and not otherwise.
#[test]
fn cr_118_6a_a_vision_for_nothing() {
    for free in [false, true] {
        let mut g = pod(2);
        if free {
            ready(&mut g, 0, catalog::omniscience());
        }
        let vision = hand(&mut g, 0, catalog::ancestral_vision());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let act = GameAction::CastFromZoneWithoutPaying { card_id: vision, target: Some(face(0)), additional_targets: vec![], mode: None, x_value: None };
        let plain = GameAction::CastSpell { card_id: vision, target: Some(face(0)), additional_targets: vec![], mode: None, x_value: None };
        let ok = g.clone().perform_action(act).is_ok() || g.clone().perform_action(plain).is_ok();
        assert_eq!(ok, free);
    }
}

/// CR 702.47d — a splice that has nothing to aim at isn't a splice that can be made.
#[test]
fn cr_702_47d_no_ray_at_nobody() {
    for bear in [false, true] {
        let mut g = pod(2);
        if bear {
            ready(&mut g, 1, catalog::grizzly_bears());
        }
        // Horobi's Whisper: "destroy target nonblack creature", for four cards from the graveyard.
        let (ritual, whisper) = (hand(&mut g, 0, catalog::desperate_ritual()), hand(&mut g, 0, catalog::horobis_whisper()));
        ready(&mut g, 0, catalog::swamp());
        for _ in 0..4 {
            bury(&mut g, 0, catalog::forest());
        }
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let act = GameAction::CastSpellSpliced {
            card_id: ritual,
            splice_cards: vec![whisper],
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        };
        assert_eq!(g.perform_action(act).is_ok(), bear);
    }
}

/// CR 702.22b — what loses banding loses "bands with other" too.
#[test]
fn cr_702_22b_no_bands_at_the_academy() {
    let mut g = pod(2);
    let hero = ready(&mut g, 0, catalog::benalish_hero());
    assert!(has(&g, hero, Keyword::Banding));
    let gone = Effect::LoseKeyword { what: Selector::This, keyword: Keyword::Banding, duration: crabomination::effect::Duration::EndOfTurn };
    resolve(&mut g, &gone, hero, 0);
    assert!(!has(&g, hero, Keyword::Banding));
}
