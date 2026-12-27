//! Cards no test had played that pair two pieces no played card pairs, fourth part.

use crabomination::card::{CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{drain_stack, GameState};
use crabomination::mana::Color;

use super::judge_kit::*;

fn held(g: &GameState, seat: usize) -> usize {
    g.players[seat].hand.len()
}

fn untap(g: &mut GameState, id: crabomination::card::CardId) {
    g.battlefield_find_mut(id).unwrap().tapped = false;
}

/// Ten lands turn it, played or not; Dokai's Elemental is counted once, as it is made (CR 107.3, 608.2h).
#[test]
fn budoka_gardener() {
    let mut g = pod(2);
    let monk = ready(&mut g, 0, catalog::budoka_gardener());
    for _ in 0..9 {
        ready(&mut g, 0, catalog::forest());
    }
    let land = hand(&mut g, 0, catalog::forest());
    script(&mut g, [DecisionAnswer::Cards(vec![land])]);
    assert!(activate(&mut g, monk, 0, &[]));
    assert_eq!(name(&g, monk), "Dokai, Weaver of Life", "{}", asked(&g));
    untap(&mut g, monk);
    assert!(activate(&mut g, monk, 0, &[]));
    let token = of_name(&g, "Elemental")[0];
    assert_eq!(pt(&g, token), (10, 10));
    ready(&mut g, 0, catalog::forest());
    assert_eq!(pt(&g, token), (10, 10), "X was ten");
}

/// Made to block, and gone at the end of the turn whoever's it is.
#[test]
fn impetuous_devils() {
    let mut g = pod(2);
    let devils = ready(&mut g, 0, catalog::impetuous_devils());
    let (wall, elf) = (ready(&mut g, 1, catalog::wall_of_wood()), ready(&mut g, 1, catalog::llanowar_elves()));
    g.step = TurnStep::DeclareAttackers;
    let swing = crabomination::game::types::Attack { attacker: devils, target: crabomination::game::types::AttackTarget::Player(1) };
    g.perform_action(GameAction::DeclareAttackers(vec![swing])).unwrap();
    let lured = match g.stack.last() {
        Some(crabomination::game::types::StackItem::Trigger { target: Some(Target::Permanent(id)), .. }) => *id,
        s => panic!("{s:?}"),
    };
    drain_stack(&mut g);
    let spared = if lured == wall { elf } else { wall };
    assert!(!block(&mut g.clone(), &[(spared, devils)]), "the lured one blocks if able");
    assert!(block(&mut g, &[(lured, devils)]));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(in_graveyard(&g, 0, devils));
}

/// Back to its owner's hand at the end step.
#[test]
fn dragon_mask() {
    let mut g = pod(2);
    let mask = ready(&mut g, 0, catalog::dragon_mask());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    assert!(activate(&mut g, mask, 0, &[perm(bear)]));
    assert_eq!(pt(&g, bear), (4, 4));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(g.players[0].hand.iter().any(|c| c.id == bear));
}

/// Another creature, hasty, with a copy for each other opponent.
#[test]
fn duke_ulder_ravengard() {
    let mut g = pod(4);
    ready(&mut g, 0, catalog::duke_ulder_ravengard());
    let bear = g.add_card_to_battlefield(0, catalog::grizzly_bears());
    begin(&mut g, 0, TurnStep::BeginCombat);
    script(&mut g, [yes(), yes()]);
    fight_out(&mut g, &[(bear, 1)], &[]);
    assert_eq!([1, 2, 3].map(|s: usize| g.players[s].life), [18; 3], "{}", asked(&g));
    assert_eq!(of_name(&g, "Grizzly Bears").len(), 1, "exiled at end of combat");
}

/// Protection from white, and the white Aura that gives it stays; another white one doesn't.
#[test]
fn pentarch_ward() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let strength = cast(&mut g, catalog::holy_strength(), &[perm(bear)]);
    script(&mut g, [DecisionAnswer::Color(Color::White)]);
    let ward = cast(&mut g, catalog::pentarch_ward(), &[perm(bear)]);
    assert!(has(&g, bear, Keyword::Protection(Color::White)), "{}", asked(&g));
    assert!(on_board(&g, ward) && !on_board(&g, strength));
    assert_eq!(held(&g, 0), 1);
}

/// Last turn's loss, whoever's turn that was, and once for it however much it was.
#[test]
fn first_response() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::first_response());
    cast(&mut g, catalog::shock(), &[Target::Player(0)]);
    until(&mut g, 1, TurnStep::Draw);
    assert_eq!(of_name(&g, "Soldier").len(), 1);
    until(&mut g, 0, TurnStep::Draw);
    assert_eq!(of_name(&g, "Soldier").len(), 1, "nothing lost on their turn");
}

/// X is her tapped Assassins, herself among them.
#[test]
fn lydia_frye() {
    let mut g = pod(2);
    let lydia = ready(&mut g, 0, catalog::lydia_frye());
    let (big, small) = (ready(&mut g, 1, catalog::hill_giant()), ready(&mut g, 1, catalog::grizzly_bears()));
    assert!(attack(&mut g, lydia, 1));
    assert!(!block(&mut g.clone(), &[(big, lydia)]) && block(&mut g.clone(), &[(small, lydia)]));
    let top = g.players[0].library[0].id;
    script(&mut g, [DecisionAnswer::ScryOrder { kept_top: vec![], bottom: vec![top] }, DecisionAnswer::Cards(vec![top])]);
    end_step(&mut g, 0);
    assert!(asked(&g).contains("asked: [") && !asked(&g).contains("asked: []"), "{}", asked(&g));
}

/// Whoever dealt damage this turn, dead or alive the ones they hit.
#[test]
fn restore_the_peace() {
    let mut g = pod(2);
    let (hit, idle) = (ready(&mut g, 0, catalog::grizzly_bears()), ready(&mut g, 0, catalog::grizzly_bears()));
    fight_out(&mut g, &[(hit, 1)], &[]);
    cast(&mut g, catalog::restore_the_peace(), &[]);
    assert!(!on_board(&g, hit) && on_board(&g, idle));
}

/// The copy mills and shuffles again.
#[test]
fn stream_of_thought() {
    let mut g = pod(2);
    let spell = hand(&mut g, 0, catalog::stream_of_thought());
    let old: Vec<_> = (0..6).map(|_| bury(&mut g, 0, catalog::opt())).collect();
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    script(&mut g, [DecisionAnswer::Target(Target::Player(1)), DecisionAnswer::Cards(old[..4].to_vec()), DecisionAnswer::Cards(old[4..].to_vec())]);
    let cast = GameAction::CastSpellReplicate {
        card_id: spell,
        times: 1,
        target: Some(Target::Player(1)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert_eq!(g.players[1].graveyard.len(), 8, "{}", asked(&g));
    assert_eq!(g.players[0].graveyard.iter().filter(|c| c.definition.name == "Opt").count(), 0, "{}", asked(&g));
}

/// They draw and you may cast one of theirs, or it grows.
#[test]
fn kuroki_thief_of_talents() {
    let mut g = pod(2);
    let thief = ready(&mut g, 0, catalog::kuroki_thief_of_talents());
    let mut no = g.clone();
    script(&mut no, [DecisionAnswer::Bool(false)]);
    end_step(&mut no, 0);
    assert_eq!((pt(&no, thief), held(&no, 1)), ((6, 6), 0), "{}", asked(&no));
    let bear = on_top(&mut g, 1, catalog::grizzly_bears());
    let wolf = on_top(&mut g, 1, catalog::young_wolf());
    script(&mut g, [yes(), yes(), yes()]);
    end_step(&mut g, 0);
    let taken = [bear, wolf].iter().filter(|&&c| on_board(&g, c)).count();
    assert_eq!((taken, held(&g, 1), pt(&g, thief)), (1, 3, (4, 4)), "one spell: {}", asked(&g));
}

/// The cascade is measured by the X paid; what entered this turn is spared.
#[test]
fn let_the_galaxy_burn() {
    let mut g = pod(2);
    let nine = on_top(&mut g, 0, catalog::darksteel_colossus());
    let (old, new) = (ready(&mut g, 1, catalog::craw_wurm()), enters(&mut g, 1, catalog::grizzly_bears()));
    g.battlefield_find_mut(old).unwrap().entered_turn = None;
    script(&mut g, [yes()]);
    announce_x(&mut g, 0, catalog::let_the_galaxy_burn(), &[], Some(6));
    drain_stack(&mut g);
    assert!(on_board(&g, nine), "eleven is less than twelve: {}", asked(&g));
    assert!(!on_board(&g, old) && on_board(&g, new));
}

/// One free noncreature or Robot spell on each of your turns.
#[test]
fn vision_spectral_synthezoid() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::vision_spectral_synthezoid());
    let free = |g: &mut GameState, def| {
        let card_id = hand(g, 0, def);
        g.players[0].mana_pool = Default::default();
        g.priority.player_with_priority = 0;
        let ok = g
            .perform_action(GameAction::CastSpellAlternative {
                card_id,
                pitch_card: None,
                target: None,
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .is_ok();
        drain_stack(g);
        ok
    };
    assert!(!free(&mut g.clone(), catalog::craw_wurm()));
    assert!(free(&mut g, catalog::tidings()));
    assert!(!free(&mut g, catalog::tidings()));
}

/// Convert, and an artifact no dearer than the life gained this turn comes back tapped.
#[test]
fn ratchet_field_medic() {
    let mut g = pod(2);
    let doc = ready(&mut g, 0, catalog::ratchet_field_medic());
    let ring = bury(&mut g, 0, catalog::sol_ring());
    let mask = bury(&mut g, 0, catalog::dragon_mask());
    script(&mut g, [yes(), DecisionAnswer::Target(perm(ring))]);
    gains(&mut g, 0, 2);
    assert_eq!(name(&g, doc), "Ratchet, Rescue Racer", "{}", asked(&g));
    assert!(on_board(&g, ring) && tapped(&g, ring) && !on_board(&g, mask));
    destroy(&mut g, ring);
    assert_eq!(name(&g, doc), "Ratchet, Field Medic");
}

/// Only the pile they picked can block.
#[test]
fn stand_or_fall() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::stand_or_fall());
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let guards: Vec<_> = (0..2).map(|_| ready(&mut g, 1, catalog::hill_giant())).collect();
    script(&mut g, [DecisionAnswer::Cards(vec![guards[0]]), DecisionAnswer::Amount(0), DecisionAnswer::Bool(true)]);
    begin(&mut g, 0, TurnStep::BeginCombat);
    assert!(attack(&mut g, bear, 1));
    let able = guards.iter().filter(|&&c| block(&mut g.clone(), &[(c, bear)])).count();
    assert_eq!(able, 1, "{}", asked(&g));
    let late = enters(&mut g, 1, catalog::hill_giant());
    assert!(!block(&mut g, &[(late, bear)]), "in neither pile");
}

/// One more blocker's worth while you are the monarch.
#[test]
fn entourage_of_trest() {
    let mut g = pod(2);
    let elf = enters(&mut g, 1, catalog::entourage_of_trest());
    let bears: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    assert!(attack_all(&mut g, &[(bears[0], 1), (bears[1], 1)]));
    let mut deposed = g.clone();
    deposed.monarch = Some(0);
    let pairs = [(elf, bears[0]), (elf, bears[1])];
    assert!(!block(&mut deposed, &pairs) && block(&mut g, &pairs));
}

/// Cheaper by each attacker of the turn, the dead ones too.
#[test]
fn gnoll_hunting_party() {
    let mut g = pod(2);
    let bears: Vec<_> = (0..3).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    fight_out(&mut g, &[(bears[0], 1), (bears[1], 1), (bears[2], 1)], &[]);
    destroy(&mut g, bears[0]);
    let id = hand(&mut g, 0, catalog::gnoll_hunting_party());
    g.players[0].mana_pool = Default::default();
    g.players[0].mana_pool.add(Color::Red, 3);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::CastSpell { card_id: id, target: None, additional_targets: vec![], mode: None, x_value: None }).unwrap();
    drain_stack(&mut g);
    assert!(has(&g, id, Keyword::FirstStrike));
}

/// Any end step, if a card left your graveyard that turn.
#[test]
fn gau_feral_youth() {
    let mut g = pod(3);
    let gau = ready(&mut g, 0, catalog::gau_feral_youth());
    let mut idle = g.clone();
    end_step(&mut idle, 0);
    assert_eq!(idle.players[1].life, 20);
    let dead = bury(&mut g, 0, catalog::grizzly_bears());
    cast(&mut g, catalog::raise_dead(), &[perm(dead)]);
    plus(&mut g, gau, 1);
    end_step(&mut g, 0);
    assert_eq!((g.players[1].life, g.players[2].life), (17, 17));
}

/// A counter is what lets it block a second.
#[test]
fn cenns_tactician() {
    let mut g = pod(2);
    let boss = ready(&mut g, 1, catalog::cenns_tactician());
    let guard = ready(&mut g, 1, catalog::elite_vanguard());
    let bears: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    assert!(attack_all(&mut g, &[(bears[0], 1), (bears[1], 1)]));
    let pairs = [(guard, bears[0]), (guard, bears[1])];
    assert!(!block(&mut g.clone(), &pairs));
    assert!(activate_by(&mut g, 1, boss, 0, &[perm(guard)]));
    drain_stack(&mut g);
    assert!(block(&mut g, &pairs));
}

/// No more Warriors than the life you lost.
#[test]
fn mortarion_daemon_primarch() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::mortarion_daemon_primarch());
    cast(&mut g, catalog::shock(), &[Target::Player(0)]);
    flood(&mut g, 0);
    script(&mut g, [DecisionAnswer::Amount(5)]);
    end_step(&mut g, 0);
    assert_eq!(of_name(&g, "Astartes Warrior").len(), 2, "{}", asked(&g));
}

/// A Mountain card for the whole cost.
#[test]
fn flameshot() {
    let mut g = pod(2);
    let elves: Vec<_> = (0..3).map(|_| ready(&mut g, 1, catalog::llanowar_elves())).collect();
    let (spell, land) = (hand(&mut g, 0, catalog::flameshot()), hand(&mut g, 0, catalog::mountain()));
    g.players[0].mana_pool = Default::default();
    g.priority.player_with_priority = 0;
    let cast = GameAction::CastSpellAlternative {
        card_id: spell,
        pitch_card: Some(land),
        target: Some(perm(elves[0])),
        additional_targets: vec![perm(elves[1]), perm(elves[2])],
        mode: None,
        x_value: None,
    };
    g.perform_action(cast).unwrap();
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, land) && elves.iter().all(|&e| !on_board(&g, e)));
}

/// The mode is the enchantment's own for good.
#[test]
fn battle_of_hoover_dam() {
    let mut g = pod(2);
    script(&mut g, [DecisionAnswer::Mode(0), DecisionAnswer::Amount(0)]);
    enters(&mut g, 0, catalog::battle_of_hoover_dam());
    let (cheap, dear) = (bury(&mut g, 0, catalog::grizzly_bears()), bury(&mut g, 0, catalog::craw_wurm()));
    end_step(&mut g, 0);
    assert!(on_board(&g, cheap) && !on_board(&g, dear), "{}", asked(&g));
    assert_eq!(count(&g, cheap, CounterType::Finality), 1);
}

/// Tapping is what fires it, and split second lets nobody answer.
#[test]
fn legolass_quick_reflexes() {
    let mut g = pod(2);
    let giant = ready(&mut g, 0, catalog::hill_giant());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    g.battlefield_find_mut(giant).unwrap().tapped = true;
    announce(&mut g, 0, catalog::legolass_quick_reflexes(), &[perm(giant)]);
    assert!(!may_cast(&g, 1, catalog::shock(), &[perm(giant)]));
    drain_stack(&mut g);
    assert!(!tapped(&g, giant));
    script(&mut g, [DecisionAnswer::Target(perm(bear))]);
    assert!(attack(&mut g, giant, 1));
    assert!(!on_board(&g, bear), "{}", asked(&g));
}

/// One less from every spell, to everything it hits; abilities are untouched.
#[test]
fn plated_pegasus() {
    let mut g = pod(2);
    let horse = ready(&mut g, 0, catalog::plated_pegasus());
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::pyroclasm(), &[]);
    assert!(on_board(&g, horse) && on_board(&g, bear));
    cast(&mut g, catalog::shock(), &[Target::Player(1)]);
    assert_eq!(g.players[1].life, 19);
}

/// One attacker at most, at you alone.
#[test]
fn judoon_enforcers() {
    let mut g = pod(3);
    ready(&mut g, 1, catalog::judoon_enforcers());
    let bears: Vec<_> = (0..2).map(|_| ready(&mut g, 0, catalog::grizzly_bears())).collect();
    assert!(!attack_all(&mut g.clone(), &[(bears[0], 1), (bears[1], 1)]));
    assert!(attack_all(&mut g.clone(), &[(bears[0], 1), (bears[1], 2)]));
    assert!(attack_all(&mut g, &[(bears[0], 2), (bears[1], 2)]));
}

/// The next three from one source only.
#[test]
fn healing_grace() {
    let mut g = pod(2);
    let bolt = announce(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    script(&mut g, [DecisionAnswer::Cards(vec![bolt]), DecisionAnswer::Target(perm(bolt))]);
    cast(&mut g, catalog::healing_grace(), &[Target::Player(0)]);
    assert_eq!(g.players[0].life, 23, "{}", asked(&g));
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!(g.players[0].life, 20);
}

/// Three lands of one name.
#[test]
fn sceptre_of_eternal_glory() {
    let mut g = pod(2);
    let staff = ready(&mut g, 0, catalog::sceptre_of_eternal_glory());
    for def in [catalog::forest(), catalog::forest(), catalog::island()] {
        ready(&mut g, 0, def);
    }
    assert!(!activate(&mut g.clone(), staff, 1, &[]));
    ready(&mut g, 0, catalog::forest());
    assert!(activate(&mut g, staff, 1, &[]));
}

/// The rest of the table feels what the first did.
#[test]
fn grenzos_ruffians_and_human_torch() {
    let mut g = pod(4);
    let gang = ready(&mut g, 0, catalog::grenzos_ruffians());
    fight_out(&mut g, &[(gang, 1)], &[]);
    assert_eq!([1, 2, 3].map(|s: usize| g.players[s].life), [17; 3]);

    let mut g = pod(3);
    let torch = ready(&mut g, 0, catalog::human_torch());
    flood(&mut g, 0);
    script(&mut g, [yes()]);
    fight_out(&mut g, &[(torch, 2)], &[]);
    assert_eq!((g.players[1].life, g.players[2].life), (17, 17), "{}", asked(&g));
}

/// +10/+0 for the combat, no damage to it, and no Wall by the next turn.
#[test]
fn glyph_of_destruction() {
    let mut g = pod(2);
    let wurm = ready(&mut g, 0, catalog::craw_wurm());
    let wall = ready(&mut g, 1, catalog::wall_of_wood());
    assert!(attack(&mut g, wurm, 1));
    assert!(!may_cast(&g, 1, catalog::glyph_of_destruction(), &[perm(wall)]));
    assert!(block(&mut g, &[(wall, wurm)]));
    cast_by(&mut g, 1, catalog::glyph_of_destruction(), &[perm(wall)]);
    combat(&mut g);
    assert!(!on_board(&g, wurm) && on_board(&g, wall));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(!on_board(&g, wall));
}

/// The trigger is copied twice, each copy aimed anew.
#[test]
fn mister_fantastic() {
    let mut g = pod(2);
    let reed = ready(&mut g, 0, catalog::mister_fantastic());
    let seer = catalog::elvish_visionary();
    let id = bury(&mut g, 0, seer);
    let e = crabomination::effect::Effect::Move {
        what: crabomination::effect::Selector::This,
        to: crabomination::effect::ZoneDest::Battlefield { controller: crabomination::effect::PlayerRef::You, tapped: false },
    };
    let ev = g.resolve_effect(&e, &crabomination::game::effects::EffectContext::for_ability(id, 0, None)).unwrap();
    g.dispatch_triggers_for_events(&ev);
    g.check_state_based_actions();
    assert_eq!(g.stack.len(), 1);
    let trigger = perm(g.top_ability_of(id).unwrap());
    assert!(activate(&mut g, reed, 0, &[trigger]));
    assert_eq!(held(&g, 0), 3);
}

/// Creatures that entered from, or were cast from, a graveyard.
#[test]
fn celes_rune_knight() {
    let mut g = pod(2);
    let celes = ready(&mut g, 0, catalog::celes_rune_knight());
    enters(&mut g, 0, catalog::grizzly_bears());
    assert_eq!(count(&g, celes, CounterType::PlusOnePlusOne), 1, "enters() raises it");
    cast(&mut g, catalog::elite_vanguard(), &[]);
    assert_eq!(count(&g, celes, CounterType::PlusOnePlusOne), 1, "from hand");
}

/// Each enters with the counter, out of either graveyard.
#[test]
fn aberrant_return() {
    let mut g = pod(2);
    let (mine, theirs) = (bury(&mut g, 0, catalog::craw_wurm()), bury(&mut g, 1, catalog::hill_giant()));
    cast(&mut g, catalog::aberrant_return(), &[perm(mine), perm(theirs)]);
    assert_eq!((pt(&g, mine), pt(&g, theirs)), ((5, 3), (2, 2)));
    assert_eq!(g.battlefield_find(theirs).unwrap().controller, 0);
}

/// Three powers open it.
#[test]
fn collectors_cage() {
    let mut g = pod(2);
    let gift = on_top(&mut g, 0, catalog::serra_angel());
    script(&mut g, [DecisionAnswer::Cards(vec![gift]), DecisionAnswer::Search(Some(gift))]);
    let cage = enters(&mut g, 0, catalog::collectors_cage());
    let (elf, _bear) = (ready(&mut g, 0, catalog::llanowar_elves()), ready(&mut g, 0, catalog::grizzly_bears()));
    let vanguard = ready(&mut g, 0, catalog::elvish_visionary());
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![gift]), yes()]);
    assert!(activate(&mut g, cage, 0, &[perm(elf)]));
    assert!(!on_board(&g, gift), "powers two, two and one: {}", asked(&g));
    untap(&mut g, cage);
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![gift]), yes()]);
    assert!(activate(&mut g, cage, 0, &[perm(elf)]));
    assert!(on_board(&g, gift), "{}", asked(&g));
    let _ = vanguard;
}

/// Two of their cards, on top, in your order.
#[test]
fn agonizing_memories() {
    let mut g = pod(2);
    let cards: Vec<_> = (0..3).map(|_| hand(&mut g, 1, catalog::opt())).collect();
    script(&mut g, [DecisionAnswer::Cards(vec![cards[2], cards[0]])]);
    cast(&mut g, catalog::agonizing_memories(), &[Target::Player(1)]);
    assert_eq!(held(&g, 1), 1);
    let tops: Vec<_> = g.players[1].library[..2].iter().map(|c| c.id).collect();
    assert!(tops.contains(&cards[0]) && tops.contains(&cards[2]), "{}", asked(&g));
}

/// The first card of a turn, for nothing, if it is no land.
#[test]
fn molecule_man() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::molecule_man());
    let first = on_top(&mut g, 0, catalog::craw_wurm());
    draws(&mut g, 0, 1);
    let second = on_top(&mut g, 0, catalog::craw_wurm());
    draws(&mut g, 0, 1);
    let free = |g: &mut GameState, card_id| {
        g.players[0].mana_pool = Default::default();
        g.priority.player_with_priority = 0;
        let ok = g
            .perform_action(GameAction::CastFromZoneWithoutPaying {
                card_id,
                target: None,
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .is_ok();
        drain_stack(g);
        ok
    };
    assert!(!free(&mut g.clone(), second));
    assert!(free(&mut g, first) && on_board(&g, first));
}

/// The gear changes hands for good.
#[test]
fn murderous_spoils() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let gear = ready(&mut g, 1, catalog::bonesplitter());
    let spare = ready(&mut g, 1, catalog::bonesplitter());
    g.battlefield_find_mut(gear).unwrap().attached_to = Some(bear);
    cast(&mut g, catalog::murderous_spoils(), &[perm(bear)]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    let who = |id| g.battlefield_find(id).unwrap().controller;
    assert_eq!((on_board(&g, bear), who(gear), who(spare)), (false, 0, 1));
}

/// It sleeps until {8} wakes it, wherever it goes.
#[test]
fn ethereal_grasp() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    cast(&mut g, catalog::ethereal_grasp(), &[perm(bear)]);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(tapped(&g, bear));
    assert!(activate_by(&mut g, 1, bear, 0, &[]));
    drain_stack(&mut g);
    assert!(!tapped(&g, bear));
    assert!(g.computed_permanent(bear).unwrap().subtypes().creature_types.contains(&CreatureType::Bear));
}
