//! Cards no test had played that pair two pieces no played card pairs (the rarest first).

use crabomination::card::{CardId, CounterType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{drain_stack, GameState};

use super::judge_kit::*;

fn lib(g: &GameState, seat: usize) -> usize {
    g.players[seat].library.len()
}

fn held(g: &GameState, seat: usize) -> usize {
    g.players[seat].hand.len()
}

fn stock(g: &mut GameState, seat: usize, n: usize) {
    for _ in 0..n {
        g.add_card_to_library(seat, catalog::island());
    }
}

/// The victim picks a creature of their own, never a token; or pays with life and your two cards.
#[test]
fn damocles_base_sword_of_kang() {
    for (mode, life, cards, bears) in [(0u32, 15, 0, 0), (1, 13, 2, 1)] {
        let mut g = pod(3);
        let base = ready(&mut g, 0, catalog::damocles_base_sword_of_kang());
        let crew = ready(&mut g, 0, catalog::hill_giant());
        ready(&mut g, 1, catalog::grizzly_bears());
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::Crew { vehicle: base, crew_creatures: vec![crew] }).unwrap();
        drain_stack(&mut g);
        script(&mut g, [DecisionAnswer::Amount(mode)]);
        fight_out(&mut g, &[(base, 1)], &[]);
        let left = of_name(&g, "Grizzly Bears").len();
        assert_eq!((g.players[1].life, held(&g, 0), left), (life, cards, bears), "{}", asked(&g));
    }
}

/// The defending player picks the card; with none to pick, the Dragon only attacks.
#[test]
fn o_kagachi_made_manifest() {
    let mut g = pod(2);
    let wurm = bury(&mut g, 0, catalog::craw_wurm());
    let opt = bury(&mut g, 0, catalog::opt());
    bury(&mut g, 0, catalog::island());
    let dragon = ready(&mut g, 0, catalog::o_kagachi_made_manifest());
    script(&mut g, [DecisionAnswer::Cards(vec![opt])]);
    assert!(attack(&mut g, dragon, 1));
    assert!(g.players[0].hand.iter().any(|c| c.id == opt), "{}", asked(&g));
    assert_eq!(pt(&g, dragon), (7, 6));
    let _ = wurm;

    let mut g = pod(2);
    let dragon = ready(&mut g, 0, catalog::o_kagachi_made_manifest());
    bury(&mut g, 0, catalog::island());
    assert!(attack(&mut g, dragon, 1));
    assert_eq!(pt(&g, dragon), (6, 6));
}

/// Only once it attacked, only from hand; and the Counterspell is wasted either way.
#[test]
fn taigam_ojutai_master() {
    let mut g = pod(2);
    let monk = ready(&mut g, 0, catalog::taigam_ojutai_master());
    let early = cast(&mut g, catalog::divination(), &[]);
    assert!(in_graveyard(&g, 0, early));
    assert!(attack(&mut g, monk, 1));
    combat(&mut g);
    let shock = announce(&mut g, 0, catalog::shock(), &[Target::Player(1)]);
    drain_until_spell(&mut g, shock);
    cast_by(&mut g, 1, catalog::counterspell(), &[perm(shock)]);
    assert_eq!(g.players[1].life, 20 - 3 - 2);
    assert!(g.exile.iter().any(|c| c.id == shock), "rebound");
    script(&mut g, [yes(), DecisionAnswer::Target(Target::Player(1))]);
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::Draw);
    assert_eq!(g.players[1].life, 20 - 3 - 2 - 2, "{}", asked(&g));
}

/// Resolves what is above the spell `id`.
fn drain_until_spell(g: &mut GameState, id: CardId) {
    while !matches!(g.stack.last(), Some(crabomination::game::types::StackItem::Spell { card, .. }) if card.id == id) {
        g.resolve_top_of_stack().unwrap();
    }
}

/// Dragons taxes what targets you or yours and nothing else; Khans loots in the draw step.
#[test]
fn monastery_siege() {
    let mut g = pod(3);
    script(&mut g, [DecisionAnswer::Mode(1)]);
    enters(&mut g, 0, catalog::monastery_siege());
    let mine = ready(&mut g, 0, catalog::grizzly_bears());
    let pays = |g: &GameState, target: Target, mana: u32| {
        let mut g = g.clone();
        let bolt = hand(&mut g, 1, catalog::lightning_bolt());
        g.players[1].mana_pool = Default::default();
        g.players[1].mana_pool.add(crabomination::mana::Color::Red, mana);
        g.priority.player_with_priority = 1;
        let cast = GameAction::CastSpell { card_id: bolt, target: Some(target), additional_targets: vec![], mode: None, x_value: None };
        g.perform_action(cast).is_ok()
    };
    assert!(!pays(&g, Target::Player(0), 2) && pays(&g, Target::Player(0), 3), "{}", asked(&g));
    assert!(!pays(&g, perm(mine), 2) && pays(&g, perm(mine), 3));
    assert!(pays(&g, Target::Player(2), 1));

    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Mode(0)]);
    enters(&mut g, 0, catalog::monastery_siege());
    until(&mut g, 1, TurnStep::Upkeep);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!((held(&g, 0), g.players[0].graveyard.len()), (1, 1), "{}", asked(&g));
}

/// "Each player who discarded a card this turn", whoever made them and whenever.
#[test]
fn azula_ruthless_firebender() {
    let mut g = pod(4);
    let azula = ready(&mut g, 0, catalog::azula_ruthless_firebender());
    for seat in 0..3 {
        hand(&mut g, seat, catalog::island());
    }
    for seat in [1, 2] {
        cast(&mut g, catalog::mind_rot(), &[Target::Player(seat)]);
    }
    let last = g.players[0].hand[0].id;
    script(&mut g, [yes(), DecisionAnswer::Discard(vec![last])]);
    assert!(attack(&mut g, azula, 3));
    assert_eq!(held(&g, 0), 0, "{}", asked(&g));
    assert!(activate(&mut g, azula, 0, &[]));
    assert_eq!(pt(&g, azula), (6, 6), "three experience counters");
}

/// Both targets are needed, one on each side.
#[test]
fn rite_of_undoing() {
    let mut g = pod(2);
    let mine = ready(&mut g, 0, catalog::sol_ring());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    assert!(!legal(&g, catalog::rite_of_undoing(), &[perm(theirs), perm(mine)]));
    cast(&mut g, catalog::rite_of_undoing(), &[perm(mine), perm(theirs)]);
    assert_eq!((held(&g, 0), held(&g, 1)), (1, 1));
}

/// The first equip of each turn is free, and an enduring story outlasts what began it.
#[test]
fn kili_the_resourceful() {
    let mut g = pod(2);
    let kili = ready(&mut g, 0, catalog::kili_the_resourceful());
    let sword = enters(&mut g, 0, catalog::loxodon_warhammer());
    assert_eq!(held(&g, 0), 1);
    enters(&mut g, 0, catalog::bonesplitter());
    assert_eq!(held(&g, 0), 1, "once each turn");
    let ring = ready(&mut g, 0, catalog::sol_ring());
    settle(&mut g);
    destroy(&mut g, ring);
    let free = |g: &mut GameState| {
        g.players[0].mana_pool = Default::default();
        g.priority.player_with_priority = 0;
        let ok = g.perform_action(GameAction::Equip { equipment: sword, target: kili }).is_ok();
        drain_stack(g);
        ok
    };
    assert!(free(&mut g));
    assert!(!free(&mut g), "the second costs {{3}}");
}

/// Ending the combat phase takes the attackers and everything else on the stack with it.
#[test]
fn merciful_mandate() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let elf = ready(&mut g, 1, catalog::llanowar_elves());
    g.battlefield_find_mut(elf).unwrap().tapped = true;
    assert!(attack(&mut g, bear, 1));
    let bolt = announce(&mut g, 0, catalog::lightning_bolt(), &[Target::Player(1)]);
    script(&mut g, [yes()]);
    let mandate = cast_by(&mut g, 1, catalog::merciful_mandate(), &[]);
    assert!(!tapped(&g, elf));
    assert!(g.exile.iter().any(|c| c.id == bolt) && g.exile.iter().any(|c| c.id == mandate), "{}", asked(&g));
    assert_eq!((g.step, g.players[1].life), (TurnStep::PostCombatMain, 20));
}

/// From exile for its cost, any number of times.
#[test]
fn khan_vengeful_heart() {
    let mut g = pod(2);
    let khan = g.add_card_to_exile(0, catalog::khan_vengeful_heart());
    let fodder = ready(&mut g, 0, catalog::ornithopter());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![fodder])]);
    flood(&mut g, 0);
    let cast = GameAction::CastAdventureCreature { card_id: khan, target: None, additional_targets: vec![], mode: None, x_value: None };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert_eq!((on_board(&g, khan), on_board(&g, fodder), held(&g, 0)), (true, false, 2), "{}", asked(&g));
}

/// The player whose upkeep it is chooses; tokens stay, and so do Auras under "enchantment".
#[test]
fn teferis_realm() {
    let mut g = pod(2);
    let realm = ready(&mut g, 0, catalog::teferis_realm());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let aura = ready(&mut g, 0, catalog::holy_strength());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(bear);
    let anthem = ready(&mut g, 1, catalog::glorious_anthem());
    script(&mut g, [DecisionAnswer::Mode(3)]);
    until(&mut g, 1, TurnStep::Draw);
    assert!(!on_board(&g, anthem) && !on_board(&g, realm), "{}", asked(&g));
    assert!(on_board(&g, bear) && on_board(&g, aura));
}

/// X is the sacrificed creature's mana value, for the cards and for what comes down.
#[test]
fn venom_lethal_protector() {
    let mut g = pod(2);
    let venom = ready(&mut g, 0, catalog::venom_lethal_protector());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let giant = hand(&mut g, 0, catalog::hill_giant());
    let bear2 = hand(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![bear2])]);
    assert!(attack(&mut g, venom, 1));
    assert!(!on_board(&g, bear) && on_board(&g, bear2), "{}", asked(&g));
    assert!(!on_board(&g, giant));
    assert_eq!(held(&g, 0), 3);
}

/// Five deep for a card with a kicker ability; a kicked spell loots as it is cast.
#[test]
fn coralhelm_chronicler() {
    let mut g = pod(2);
    let kicker = on_top(&mut g, 0, catalog::into_the_roil());
    script(&mut g, [DecisionAnswer::Cards(vec![kicker])]);
    enters(&mut g, 0, catalog::coralhelm_chronicler());
    assert!(g.players[0].hand.iter().any(|c| c.id == kicker), "{}", asked(&g));
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellKicked {
        card_id: kicker,
        target: Some(perm(theirs)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert_eq!((held(&g, 0), g.players[0].graveyard.len()), (1, 2), "looted one, drew one for the kick");
}

/// Your own sources, noncombat ones too; and the counters come back out as damage.
#[test]
fn auntie_blyte_bad_influence() {
    let mut g = pod(2);
    let auntie = ready(&mut g, 0, catalog::auntie_blyte_bad_influence());
    cast_by(&mut g, 1, catalog::shock(), &[Target::Player(0)]);
    assert_eq!(pt(&g, auntie), (2, 2), "theirs");
    cast(&mut g, catalog::shock(), &[Target::Player(0)]);
    assert_eq!(pt(&g, auntie), (4, 4));
    assert!(activate_x(&mut g, auntie, 0, &[Target::Player(1)], Some(2), None));
    assert_eq!((g.players[1].life, pt(&g, auntie)), (18, (2, 2)));
}

/// It is a Human itself, but tapped to attack: only the others draw.
#[test]
fn minas_tirith_garrison() {
    let mut g = pod(2);
    let guard = ready(&mut g, 0, catalog::minas_tirith_garrison());
    let humans: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::elite_vanguard())).collect();
    assert_eq!(pt(&g, guard), (0, 5));
    script(&mut g, [DecisionAnswer::Cards(humans.clone())]);
    assert!(attack(&mut g, guard, 1));
    assert_eq!((held(&g, 0), pt(&g, guard)), (2, (2, 5)), "{}", asked(&g));
    assert!(humans.iter().all(|&h| tapped(&g, h)));
}

/// It hears each opponent's shuffle, whoever caused it, and not yours.
#[test]
fn psychic_surgery() {
    let shuffle = |g: &mut GameState, seat| {
        let e = crabomination::effect::Effect::ShuffleLibrary { who: crabomination::effect::PlayerRef::Seat(seat) };
        resolve(g, &e, CardId(0), 0);
    };
    let mut g = pod(3);
    ready(&mut g, 0, catalog::psychic_surgery());
    for (seat, taken) in [(0, 0), (1, 1), (2, 1)] {
        let top = g.players[seat].library.len();
        g.decider = Box::new(crabomination::decision::ScriptedDecider::new([yes()]));
        shuffle(&mut g, seat);
        assert!(top - lib(&g, seat) <= taken, "seat {seat}: {}", asked(&g));
        assert_eq!(asked(&g).contains("Bool"), seat == 0, "seat {seat} {}", asked(&g));
    }
}

/// Khans: two green in each main phase, the second one too.
#[test]
fn frontier_siege() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Mode(0)]);
    enters(&mut g, 0, catalog::frontier_siege());
    until(&mut g, 1, TurnStep::Upkeep);
    for step in [TurnStep::PreCombatMain, TurnStep::PostCombatMain] {
        until(&mut g, 0, step);
        assert_eq!(g.players[0].mana_pool.total(), 2, "{step:?} {}", asked(&g));
    }
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Mode(1), yes()]);
    enters(&mut g, 0, catalog::frontier_siege());
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    enters(&mut g, 0, catalog::serra_angel());
    assert!(!on_board(&g, theirs), "{}", asked(&g));
}

/// The player it hit chooses the permanent or the card.
#[test]
fn blizzard_specter() {
    for mode in [0, 1] {
        let mut g = pod(3);
        let specter = ready(&mut g, 0, catalog::blizzard_specter());
        ready(&mut g, 2, catalog::sol_ring());
        hand(&mut g, 2, catalog::island());
        script(&mut g, [DecisionAnswer::Mode(mode)]);
        fight_out(&mut g, &[(specter, 2)], &[]);
        let ring = of_name(&g, "Sol Ring").len();
        assert_eq!((ring, held(&g, 2)), if mode == 0 { (0, 2) } else { (1, 0) }, "{}", asked(&g));
    }
}

/// Humans that attack take no combat damage; the back draws when a Human attacks beside it.
#[test]
fn goldbug_humanitys_ally() {
    let mut g = pod(2);
    let bug = ready(&mut g, 0, catalog::goldbug_humanitys_ally());
    let man = ready(&mut g, 0, catalog::elite_vanguard());
    let wall = ready(&mut g, 1, catalog::grizzly_bears());
    fight_out(&mut g, &[(man, 1)], &[(wall, man)]);
    assert!(on_board(&g, man) && !on_board(&g, wall));
    for _ in 0..2 {
        cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    }
    assert_eq!(name(&g, bug), "Goldbug, Scrappy Scout");
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let before = held(&g, 0);
    g.battlefield_find_mut(man).unwrap().tapped = false;
    assert!(attack_all(&mut g, &[(bug, 1), (man, 1)]));
    assert_eq!((held(&g, 0), name(&g, bug)), (before + 1, "Goldbug, Humanity's Ally"));
}

/// Three casts draw; the fourth, at intensity four, is a turn instead.
#[test]
fn piece_it_together() {
    let mut g = pod(2);
    let copies: Vec<_> = (0..4).map(|_| hand(&mut g, 0, catalog::piece_it_together())).collect();
    for id in copies {
        assert!(cast_x(&mut g, id, &[], None, None));
    }
    assert_eq!(held(&g, 0), 3);
    let turn = g.turn_number;
    until(&mut g, 0, TurnStep::End);
    while g.turn_number == turn {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.active_player_idx, 0);
}

/// Hands and graveyards go back, ten of yours are lost, and "up to seven" is each player's to name.
#[test]
fn diminishing_returns() {
    let mut g = pod(2);
    stock(&mut g, 0, 20);
    stock(&mut g, 1, 20);
    for seat in 0..2 {
        hand(&mut g, seat, catalog::island());
        bury(&mut g, seat, catalog::island());
    }
    let exiled = g.exile.iter().count();
    script(&mut g, [DecisionAnswer::Amount(7), DecisionAnswer::Amount(3)]);
    let spell = cast(&mut g, catalog::diminishing_returns(), &[]);
    assert_eq!((held(&g, 0), held(&g, 1)), (7, 3), "{}", asked(&g));
    assert_eq!((lib(&g, 0), lib(&g, 1)), (32 - 10 - 7, 32 - 3));
    assert_eq!(g.exile.iter().count(), exiled + 10);
    assert!(in_graveyard(&g, 0, spell));
}

/// The first Merfolk spell each turn, and a Merfolk Schoolmaster of its own at the end.
#[test]
fn current_curriculum() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::current_curriculum());
    let elves: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::silvergill_adept())).collect();
    let fish = hand(&mut g, 0, catalog::merfolk_of_the_pearl_trident());
    g.players[0].mana_pool = Default::default();
    g.priority.player_with_priority = 0;
    let convoke = |g: &mut GameState, card_id, helpers: Vec<CardId>| {
        g.perform_action(GameAction::CastSpellConvoke {
            card_id,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
            convoke_creatures: helpers,
        })
        .is_ok()
    };
    assert!(convoke(&mut g, fish, vec![elves[0]]));
    drain_stack(&mut g);
    let second = hand(&mut g, 0, catalog::merfolk_of_the_pearl_trident());
    assert!(!convoke(&mut g, second, vec![elves[1]]), "the second");
    g.battlefield_find_mut(elves[1]).unwrap().tapped = true;
    end_step(&mut g, 0);
    let schoolmaster = of_name(&g, "Stonybrook Schoolmaster");
    assert!(schoolmaster.len() == 1 && tapped(&g, schoolmaster[0]));
}

/// It grows for good, and only beside a namesake.
#[test]
fn mace_of_disruption() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let mace = ready(&mut g, 0, catalog::mace_of_disruption());
    assert!(equip(&mut g, mace, bear));
    assert_eq!(pt(&g, bear), (2, 4));
    assert!(attack(&mut g, bear, 1));
    assert_eq!(pt(&g, bear), (2, 4), "alone");
    combat(&mut g);
    bury(&mut g, 0, catalog::grizzly_bears());
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert!(attack(&mut g, bear, 1));
    assert_eq!(pt(&g, bear), (3, 4));
    destroy(&mut g, mace);
    assert_eq!(pt(&g, bear), (3, 2));
}

/// Instants and sorceries can neither target nor hurt it; an ability still does.
#[test]
fn devoted_caretaker() {
    let mut g = pod(2);
    let nun = ready(&mut g, 0, catalog::devoted_caretaker());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, nun, 0, &[perm(bear)]));
    for def in [catalog::shock(), catalog::fissure(), catalog::volcanic_hammer()] {
        assert!(!may_cast(&g, 1, def, &[perm(bear)]));
    }
    cast(&mut g, catalog::pyroclasm(), &[]);
    assert!(on_board(&g, bear));
    let pinger = ready(&mut g, 1, catalog::prodigal_sorcerer());
    assert!(activate_by(&mut g, 1, pinger, 0, &[perm(bear)]));
}

/// The turn player's own card, onto their side.
#[test]
fn gate_to_the_aether() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::gate_to_the_aether());
    let bear = on_top(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [yes()]);
    until(&mut g, 1, TurnStep::Draw);
    assert_eq!(g.battlefield_find(bear).map(|c| c.controller), Some(1), "{}", asked(&g));
}

/// "Until your next turn" is the player's: a Saga destroyed in the meantime takes nothing with it
/// (CR 611.2b).
#[test]
fn nightmares_and_daydreams() {
    let mut g = pod(2);
    stock(&mut g, 1, 10);
    let saga = enters(&mut g, 0, catalog::nightmares_and_daydreams());
    destroy(&mut g, saga);
    let before = lib(&g, 1);
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!(before - lib(&g, 1), 3, "{}", asked(&g));
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let before = lib(&g, 1);
    cast(&mut g, catalog::divination(), &[]);
    assert_eq!(lib(&g, 1), before, "your next turn began");
}

/// Every Sliver, whoever has it, and its own controller looks at an opponent's library.
#[test]
fn mesmeric_sliver() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mesmeric_sliver());
    let top = on_top(&mut g, 0, catalog::opt());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![top])]);
    enters(&mut g, 1, catalog::muscle_sliver());
    assert_eq!(g.players[0].library.last().map(|c| c.id), Some(top), "{}", asked(&g));
    assert!(!has(&g, of_name(&g, "Muscle Sliver")[0], Keyword::Flying));
    assert_eq!(count(&g, of_name(&g, "Mesmeric Sliver")[0], CounterType::PlusOnePlusOne), 0);
}

/// Base toughness alone: a power that follows its hand still follows it (CR 613.4b).
#[test]
fn vhati_il_dal() {
    let mut g = pod(2);
    let vhati = ready(&mut g, 0, catalog::vhati_il_dal());
    let maro = ready(&mut g, 1, catalog::maro());
    hand(&mut g, 1, catalog::island());
    hand(&mut g, 1, catalog::island());
    script(&mut g, [DecisionAnswer::Amount(1)]);
    assert!(activate(&mut g, vhati, 0, &[perm(maro)]));
    assert_eq!(pt(&g, maro), (2, 1), "{}", asked(&g));
    hand(&mut g, 1, catalog::island());
    assert_eq!(pt(&g, maro), (3, 1));
}

/// "Target opponent chosen at random": a hexproof player is never the one (CR 115.1, 702.11).
#[test]
fn knight_rampager() {
    for seed in 0..12 {
        let mut g = pod(3);
        g.rng.reseed(seed);
        ready(&mut g, 1, catalog::leyline_of_sanctity());
        let knight = ready(&mut g, 0, catalog::knight_rampager());
        destroy(&mut g, knight);
        assert_eq!((g.players[1].life, g.players[2].life), (20, 16));
    }
}

/// A source on the stack will do (CR 609.7a).
#[test]
fn riths_charm() {
    let mut g = pod(2);
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    let charm = hand(&mut g, 0, catalog::riths_charm());
    script(&mut g, [DecisionAnswer::Cards(vec![bolt]), DecisionAnswer::Target(perm(bolt))]);
    assert!(cast_x(&mut g, charm, &[], None, Some(2)));
    assert_eq!(g.players[0].life, 20, "{}", asked(&g));
}

/// The seek may share a type with any of the cards discarded together.
#[test]
fn diviner_of_fates() {
    let mut g = pod(2);
    g.players[0].library.clear();
    let bolt = g.add_card_to_library(0, catalog::lightning_bolt());
    ready(&mut g, 0, catalog::diviner_of_fates());
    hand(&mut g, 0, catalog::grizzly_bears());
    hand(&mut g, 0, catalog::shock());
    cast(&mut g, catalog::mind_rot(), &[Target::Player(0)]);
    assert_eq!(g.players[0].hand.iter().map(|c| c.id).collect::<Vec<_>>(), [bolt]);
}

/// Entwined, it destroys one creature and returns another; the lands are the price.
#[test]
fn betrayal_of_flesh() {
    let mut g = pod(2);
    let theirs = ready(&mut g, 1, catalog::grizzly_bears());
    let dead = bury(&mut g, 0, catalog::craw_wurm());
    let lands: Vec<_> = (0..3).map(|_| ready(&mut g, 0, catalog::island())).collect();
    let spell = hand(&mut g, 0, catalog::betrayal_of_flesh());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellEntwine {
        card_id: spell,
        target: Some(perm(theirs)),
        additional_targets: vec![perm(dead)],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(!on_board(&g, theirs) && on_board(&g, dead));
    assert!(lands.iter().all(|&l| !on_board(&g, l)));
}

/// "Can't attack alone" lifts with a counter, and with company.
#[test]
fn pipsqueak_rebel_strongarm() {
    let mut g = pod(2);
    let pip = ready(&mut g, 0, catalog::pipsqueak_rebel_strongarm());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(!attack(&mut g.clone(), pip, 1));
    assert!(attack_all(&mut g.clone(), &[(pip, 1), (bear, 1)]));
    plus(&mut g, pip, 1);
    assert!(attack(&mut g, pip, 1));
}

/// Buyback in Islands: three gone, and the spell comes back to hand.
#[test]
fn walk_the_aeons() {
    let mut g = pod(3);
    let lands: Vec<_> = (0..3).map(|_| ready(&mut g, 0, catalog::island())).collect();
    let spell = hand(&mut g, 0, catalog::walk_the_aeons());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpellBuyback {
        card_id: spell,
        target: Some(Target::Player(2)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    drain_stack(&mut g);
    assert!(lands.iter().all(|&l| !on_board(&g, l)) && g.players[0].hand.iter().any(|c| c.id == spell));
    until(&mut g, 2, TurnStep::Upkeep);
    until(&mut g, 1, TurnStep::Upkeep);
}

/// A copy for each Dalek tapped, each with a target of its own.
#[test]
fn exterminate() {
    let mut g = pod(2);
    let daleks: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::dalek_drone())).collect();
    let bears: Vec<_> = (0..2).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
    let spell = hand(&mut g, 0, catalog::exterminate());
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    script(&mut g, [DecisionAnswer::Target(perm(bears[1]))]);
    let cast = GameAction::CastSpellReplicate {
        card_id: spell,
        times: 1,
        target: Some(perm(bears[0])),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert!(bears.iter().all(|&b| !on_board(&g, b)), "{}", asked(&g));
    assert_eq!(g.players[1].life, 14);
    assert_eq!(daleks.iter().filter(|&&d| tapped(&g, d)).count(), 1);
}

/// Damage of this turn only, at each end step; and only a land stays in the Seer's hand.
#[test]
fn wall_of_resistance_and_faadiyah_seer() {
    let mut g = pod(2);
    let wall = ready(&mut g, 0, catalog::wall_of_resistance());
    until(&mut g, 1, TurnStep::PreCombatMain);
    cast_by(&mut g, 1, catalog::shock(), &[perm(wall)]);
    until(&mut g, 0, TurnStep::Upkeep);
    assert_eq!(pt(&g, wall), (0, 4));
    until(&mut g, 1, TurnStep::Upkeep);
    assert_eq!(pt(&g, wall), (0, 4), "that damage was last turn's");

    for (def, kept) in [(catalog::island(), 1), (catalog::opt(), 0)] {
        let mut g = pod(2);
        let seer = ready(&mut g, 0, catalog::faadiyah_seer());
        hand(&mut g, 0, catalog::shock());
        on_top(&mut g, 0, def);
        assert!(activate(&mut g, seer, 0, &[]));
        assert_eq!(held(&g, 0), 1 + kept);
    }
}

/// One Treasure a turn, for anybody's sacrifice; each makes it bigger.
#[test]
fn evin_waterdeep_opportunist() {
    let mut g = pod(2);
    let evin = ready(&mut g, 0, catalog::evin_waterdeep_opportunist());
    for _ in 0..2 {
        ready(&mut g, 1, catalog::grizzly_bears());
        cast(&mut g, catalog::diabolic_edict(), &[Target::Player(1)]);
    }
    let gold = of_name(&g, "Treasure");
    assert!(gold.len() == 1 && tapped(&g, gold[0]));
    assert_eq!(pt(&g, evin), (4, 4));
}

/// The discarded creature card is the reflexive trigger's price.
#[test]
fn evie_frye() {
    let mut g = pod(2);
    let evie = ready(&mut g, 0, catalog::evie_frye());
    let bear = hand(&mut g, 0, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Discard(vec![bear]), DecisionAnswer::Target(perm(evie))]);
    assert!(activate(&mut g, evie, 0, &[]));
    assert!(has(&g, evie, Keyword::Unblockable), "{}", asked(&g));
}

/// Two draws by combat, and the help goes to another creature.
#[test]
fn lake_town_toymaker() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::lake_town_toymaker());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert_eq!(pt(&g, bear), (2, 2));
    draws(&mut g, 0, 2);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(pt(&g, bear) == (5, 2) && has(&g, bear, Keyword::FirstStrike));
}

/// Each creature that blocks the wearer gains it, and one the wearer blocks.
#[test]
fn mammoth_harness() {
    let mut g = pod(2);
    let angel = ready(&mut g, 0, catalog::serra_angel());
    let aura = ready(&mut g, 1, catalog::mammoth_harness());
    g.battlefield_find_mut(aura).unwrap().attached_to = Some(angel);
    assert!(!flying(&g, angel));
    let bears: Vec<_> = (0..2).map(|_| ready(&mut g, 1, catalog::grizzly_bears())).collect();
    assert!(attack(&mut g, angel, 1));
    assert!(block(&mut g, &[(bears[0], angel), (bears[1], angel)]));
    assert!(bears.iter().all(|&b| has(&g, b, Keyword::FirstStrike)));
}

/// It pings what it blocks and takes nothing for it.
#[test]
fn goblin_snowman() {
    let mut g = pod(2);
    let elf = ready(&mut g, 0, catalog::llanowar_elves());
    let snowman = ready(&mut g, 1, catalog::goblin_snowman());
    assert!(attack(&mut g, elf, 1));
    assert!(block(&mut g, &[(snowman, elf)]));
    assert!(activate_by(&mut g, 1, snowman, 0, &[perm(elf)]));
    drain_stack(&mut g);
    assert!(!on_board(&g, elf));
    combat(&mut g);
    assert!(on_board(&g, snowman));
}
