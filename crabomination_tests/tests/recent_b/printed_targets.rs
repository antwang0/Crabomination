//! Cards that print "target" and chose on resolution instead, face-down exile,
//! kinship, and the riders the two-hundred-thirteenth Commander run completed.

use crabomination::card::{CardDefinition, CardId, CreatureType};
use crabomination::catalog;
use crabomination::decision::{Decision, DecisionAnswer};
use crabomination::effect::{Effect, PlayerRef};
use crabomination::game::effects::EffectContext;
use crabomination::game::types::{GameAction, StackItem, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};
use crabomination::server::view::project;

use super::cmdr_kit::*;

fn person(n: usize) -> GameState {
    let mut g = pod(n);
    g.players[0].wants_ui = true;
    g.players[0].manual_mana = true;
    g
}

fn spell(id: CardId, targets: &[Target], x: Option<u32>, mode: Option<usize>) -> GameAction {
    GameAction::CastSpell {
        card_id: id,
        target: targets.first().cloned(),
        additional_targets: targets.iter().skip(1).cloned().collect(),
        mode,
        x_value: x,
    }
}

/// CR 115.1 / 601.2c — "up to two target cards" are named as the spell or ability goes on the
/// stack: a card that leaves its graveyard in response is lost to it, and no other stands in.
#[test]
fn cr_601_2c_graveyard_targets_are_named_on_the_stack() {
    let cases: [(fn() -> CardDefinition, usize, Option<usize>); 8] = [
        (catalog::shred_memory, 1, None),
        (catalog::rapid_decay, 1, None),
        (catalog::ebony_charm, 1, Some(1)),
        (catalog::serene_remembrance, 1, None),
        (catalog::fight_on, 0, None),
        (catalog::dead_revels, 0, None),
        (catalog::rydias_return, 0, Some(1)),
        (catalog::hazels_nocturne, 0, None),
    ];
    for (def, seat, mode) in cases {
        let name = def().name;
        let mut g = pod(3);
        let [first, second, spare] = [0; 3].map(|_| bury(&mut g, seat, catalog::grizzly_bears()));
        let other_yard = bury(&mut g, 2, catalog::grizzly_bears());
        let id = hand(&mut g, 0, def());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        let across = spell(id, &[perm(first), perm(other_yard)], None, mode);
        assert!(g.clone().perform_action(across).is_err(), "{name}: one graveyard");
        g.perform_action(spell(id, &[perm(first), perm(second)], None, mode)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        // The response takes the first target away.
        let at = g.players[seat].graveyard.iter().position(|c| c.id == first).unwrap();
        let gone = g.players[seat].graveyard.remove(at);
        g.exile.push(gone);
        drain_stack(&mut g);
        assert!(!in_graveyard(&g, seat, second), "{name}: the target still there goes");
        assert!(in_graveyard(&g, seat, spare), "{name}: nothing is chosen in the lost target's place");
    }
}

/// CR 603.3d — the same for an enters trigger, whose targets are chosen as it goes on the stack.
#[test]
fn cr_603_3d_an_enters_exile_names_its_targets_first() {
    for def in [catalog::rooftop_percher as fn() -> CardDefinition, catalog::soul_shackled_zombie, catalog::arashin_sunshield] {
        let mut g = pod(2);
        let bear = bury(&mut g, 1, catalog::grizzly_bears());
        let id = hand(&mut g, 0, def());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(spell(id, &[], None, None)).unwrap();
        while !matches!(g.stack.last(), Some(StackItem::Trigger { .. })) {
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        let Some(StackItem::Trigger { target, .. }) = g.stack.last() else { unreachable!() };
        assert_eq!(*target, Some(perm(bear)), "{}", def().name);
        drain_stack(&mut g);
        assert!(exiled(&g, bear), "{}", def().name);
    }
}

/// Skullsnatcher: "from that player's graveyard".
#[test]
fn skullsnatcher_takes_from_the_player_it_hit() {
    let mut g = pod(3);
    let ninja = ready(&mut g, 0, catalog::skullsnatcher());
    let hit = [0; 3].map(|_| bury(&mut g, 2, catalog::grizzly_bears()));
    let other = bury(&mut g, 1, catalog::craw_wurm());
    assert!(attack(&mut g, ninja, 2));
    combat(&mut g);
    assert_eq!(hit.iter().filter(|&&c| exiled(&g, c)).count(), 2);
    assert!(in_graveyard(&g, 1, other));
}

/// Spellweaver Helix exiles two target sorceries or none: with one there is no trigger (CR 603.3d).
#[test]
fn spellweaver_helix_needs_two_sorceries_in_one_graveyard() {
    let mut g = pod(2);
    let axe = bury(&mut g, 0, catalog::lava_axe());
    bury(&mut g, 1, catalog::divination());
    script(&mut g, [yes()]);
    enters(&mut g, 0, catalog::spellweaver_helix());
    drain_stack(&mut g);
    assert!(in_graveyard(&g, 0, axe));
}

/// CR 406.3 — a card exiled face down is seen by nobody but whom a rule or effect lets look.
#[test]
fn cr_406_3_who_may_look_at_a_card_exiled_face_down() {
    let seen = |g: &GameState, seat: usize, id: CardId| {
        project(g, seat).exile.iter().find(|c| c.id == id).map(|c| c.name.clone() != "Face-down card").expect("in exile")
    };
    // Necropotence: "exile the top card of your library face down." You may not look.
    let mut g = pod(2);
    let top = on_top(&mut g, 0, catalog::grizzly_bears());
    let necro = ready(&mut g, 0, catalog::necropotence());
    assert!(activate(&mut g, necro, 0, &[]));
    assert!(!seen(&g, 0, top) && !seen(&g, 1, top), "Necropotence");
    // Bomat Courier: "(You can't look at it.)"
    let mut g = pod(2);
    let top = on_top(&mut g, 0, catalog::grizzly_bears());
    let bomat = ready(&mut g, 0, catalog::bomat_courier());
    assert!(attack(&mut g, bomat, 1));
    drain_stack(&mut g);
    assert!(!seen(&g, 0, top), "Bomat Courier");
    // Jester's Scepter, Grimoire Thief: you may look at an opponent's cards; they may not.
    let mut g = pod(2);
    let top = on_top(&mut g, 1, catalog::grizzly_bears());
    let scepter = hand(&mut g, 0, catalog::jesters_scepter());
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    assert!(cast_x(&mut g, scepter, &[], None, None));
    assert!(seen(&g, 0, top) && !seen(&g, 1, top), "Jester's Scepter");
    let thief = ready(&mut g, 0, catalog::grimoire_thief());
    let top = on_top(&mut g, 1, catalog::grizzly_bears());
    script(&mut g, [DecisionAnswer::Target(Target::Player(1))]);
    assert!(attack(&mut g, thief, 1));
    drain_stack(&mut g);
    assert!(seen(&g, 0, top) && !seen(&g, 1, top), "Grimoire Thief");
    // CR 702.143e — a foretold card is its owner's to look at.
    let mut g = pod(2);
    let bolt = hand(&mut g, 0, catalog::saw_it_coming());
    flood(&mut g, 0);
    g.perform_action(GameAction::Foretell { card_id: bolt }).expect("foretell");
    assert!(seen(&g, 0, bolt) && !seen(&g, 1, bolt), "foretell");
}

/// CR 701.20e — "look at the top card of target player's library" shows it to the looker and to
/// nobody else, and they know it until that library is shuffled.
#[test]
fn cr_701_20e_a_look_shows_the_looker_the_cards() {
    let known = |g: &GameState, viewer: usize| project(g, viewer).players[1].library.known_top.len();
    for (def, n) in [
        (catalog::orcish_spy as fn() -> CardDefinition, 3),
        (catalog::rootwater_mystic, 1),
        (catalog::mishras_bauble, 1),
    ] {
        let mut g = pod(3);
        // Dealt, so not even their owner has seen them.
        g.players[1].library.iter_mut().for_each(|c| c.known_to = 0);
        let source = ready(&mut g, 0, def());
        assert_eq!([0, 1, 2].map(|v| known(&g, v)), [0; 3]);
        assert!(activate(&mut g, source, 0, &[Target::Player(1)]), "{}", def().name);
        assert_eq!([0, 1, 2].map(|v| known(&g, v)), [n, 0, 0], "{}", def().name);
        resolve(&mut g, &Effect::ShuffleLibrary { who: PlayerRef::Seat(1) }, source, 0);
        assert_eq!(known(&g, 0), 0, "{}: a shuffle forgets", def().name);
    }
}

/// Kinship: the look is private and only a matching card is offered; nothing is revealed unasked.
#[test]
fn kinship_looks_then_offers_a_match() {
    for (def, kin) in [
        (catalog::kithkin_zephyrnaut as fn() -> CardDefinition, CreatureType::Kithkin),
        (catalog::sensation_gorger, CreatureType::Goblin),
        (catalog::winnower_patrol, CreatureType::Elf),
    ] {
        let mut g = person(2);
        let source = ready(&mut g, 0, def());
        // CR 205.3m — "shares a creature type with this creature" reads the types it has now.
        let bear = on_top(&mut g, 0, catalog::grizzly_bears());
        begin_unsettled(&mut g);
        assert!(g.pending_decision.is_none(), "{kin:?}: a Bear is no kin");
        assert_eq!(project(&g, 0).players[0].library.known_top.first().map(|c| c.name.as_str()), Some("Grizzly Bears"));
        assert!(project(&g, 1).players[0].library.known_top.is_empty(), "nobody else saw it");
        g.battlefield_find_mut(source).unwrap().definition_make_mut().subtypes.creature_types.push(CreatureType::Bear);
        begin_unsettled(&mut g);
        assert!(matches!(g.pending_decision.as_ref().map(|d| &d.decision), Some(Decision::OptionalTrigger { .. })), "{kin:?}");
        g.submit_decision(DecisionAnswer::Bool(false)).unwrap();
        assert_eq!(g.players[0].library[0].id, bear);
    }
}

/// Seat 0's upkeep, its triggers resolved until something is asked.
fn begin_unsettled(g: &mut GameState) {
    g.active_player_idx = 0;
    g.step = TurnStep::Upkeep;
    g.fire_step_triggers(TurnStep::Upkeep);
    while !g.stack.is_empty() && g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
}

/// Selective Snare: the X creatures have one type in common, not each a type of the first's.
#[test]
fn selective_snare_wants_one_type_common_to_all() {
    let mut g = pod(2);
    // Merfolk Wizard, Merfolk, Wizard: the first shares a type with each of the others.
    let both = ready(&mut g, 1, catalog::cursecatcher());
    let mut lone = |t: CreatureType| {
        let mut d = catalog::grizzly_bears();
        d.subtypes.creature_types = vec![t];
        ready(&mut g, 1, d)
    };
    let types = catalog::cursecatcher().subtypes.creature_types;
    assert_eq!(types.len(), 2);
    let (a, b, a2) = (lone(types[0]), lone(types[1]), lone(types[0]));
    let snare = hand(&mut g, 0, catalog::selective_snare());
    flood(&mut g, 0);
    let act = |ids: [CardId; 3]| spell(snare, &ids.map(perm), Some(3), None);
    assert!(g.clone().perform_action(act([both, a, b])).is_err());
    g.perform_action(act([both, a, a2])).expect("one type");
}

/// CR 611.2c — Channel Harm covers permanents that come later, and its damage is a "may".
#[test]
fn cr_611_2c_channel_harm_covers_what_comes_later() {
    for deals in [true, false] {
        let mut g = person(2);
        let victim = ready(&mut g, 1, catalog::hill_giant());
        let harm = hand(&mut g, 0, catalog::channel_harm());
        assert!(cast_x(&mut g, harm, &[perm(victim)], None, None));
        let late = ready(&mut g, 0, catalog::grizzly_bears());
        let bolt = hand(&mut g, 1, catalog::lightning_bolt());
        flood(&mut g, 1);
        g.priority.player_with_priority = 1;
        g.perform_action(spell(bolt, &[perm(late)], None, None)).unwrap();
        for _ in 0..4 {
            if g.pending_decision.is_some() || g.stack.is_empty() {
                break;
            }
            g.perform_action(GameAction::PassPriority).unwrap();
        }
        assert!(matches!(g.pending_decision.as_ref().map(|d| &d.decision), Some(Decision::OptionalTrigger { .. })));
        g.submit_decision(DecisionAnswer::Bool(deals)).unwrap();
        drain_stack(&mut g);
        assert!(on_board(&g, late), "prevented for a creature that came after");
        assert_eq!(on_board(&g, victim), !deals);
    }
}

/// Soulfire Grand Master: the return replaces the graveyard (CR 614.1), so nothing goes on the stack.
#[test]
fn cr_614_1_soulfire_grand_master_uses_no_trigger() {
    let mut g = pod(2);
    let monk = ready(&mut g, 0, catalog::soulfire_grand_master());
    assert!(activate(&mut g, monk, 0, &[]));
    let bolt = hand(&mut g, 0, catalog::lightning_bolt());
    flood(&mut g, 0);
    g.perform_action(spell(bolt, &[Target::Player(1)], None, None)).unwrap();
    assert_eq!(g.stack.len(), 1, "the Bolt alone");
    drain_stack(&mut g);
    assert!(in_hand(&g, 0, bolt));
}

/// Gogo: "This ability can't be copied."
#[test]
fn gogos_ability_cant_be_copied() {
    let mut g = pod(2);
    let [gogo, twin] = [0; 2].map(|_| {
        let mut d = catalog::gogo_master_of_mimicry();
        d.supertypes.clear();
        ready(&mut g, 0, d)
    });
    let relic = ready(&mut g, 0, catalog::prodigal_sorcerer());
    flood(&mut g, 0);
    let act = |id, target, x| GameAction::ActivateAbility {
        card_id: id,
        ability_index: 0,
        target: Some(target),
        additional_targets: vec![],
        x_value: x,
        mode: None,
    };
    g.priority.player_with_priority = 0;
    g.perform_action(act(relic, Target::Player(1), None)).unwrap();
    let ping = g.top_ability_of(relic).unwrap();
    g.perform_action(act(gogo, perm(ping), Some(1))).unwrap();
    let copying = g.top_ability_of(gogo).unwrap();
    g.perform_action(act(twin, perm(copying), Some(3))).unwrap();
    drain_stack(&mut g);
    assert_eq!(life(&g, 1), 18, "the ping and Gogo's one copy");
}

/// Immortal Coil: a person picks the cards exiled for the damage prevented.
#[test]
fn immortal_coil_exiles_the_cards_a_person_picks() {
    let mut g = person(2);
    ready(&mut g, 0, catalog::immortal_coil());
    let keep = [0; 2].map(|_| bury(&mut g, 0, catalog::craw_wurm()));
    let pay = [0; 3].map(|_| bury(&mut g, 0, catalog::island()));
    let top = bury(&mut g, 0, catalog::serra_angel());
    let bolt = hand(&mut g, 1, catalog::lightning_bolt());
    flood(&mut g, 1);
    g.priority.player_with_priority = 1;
    g.perform_action(spell(bolt, &[Target::Player(0)], None, None)).unwrap();
    while g.pending_decision.is_none() {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    g.submit_decision(DecisionAnswer::Cards(pay.to_vec())).unwrap();
    assert!(pay.iter().all(|&c| exiled(&g, c)));
    assert!(keep.iter().chain([&top]).all(|&c| in_graveyard(&g, 0, c)));
}

/// Shah of Naar Isle: "each opponent may draw up to three cards" is each opponent's number, not its controller's.
#[test]
fn shah_of_naar_isle_lets_opponents_name_a_number() {
    let mut g = pod(3);
    let shah = catalog::shah_of_naar_isle();
    let id = ready(&mut g, 0, shah.clone());
    script(&mut g, [DecisionAnswer::Amount(2), DecisionAnswer::Amount(0)]);
    g.resolve_effect(&shah.triggered_abilities[0].effect, &EffectContext::for_trigger(id, 0, None, 0)).unwrap();
    assert_eq!([cards(&g, 0), cards(&g, 1), cards(&g, 2)], [0, 2, 0]);
}

/// Sacellum Godspeaker: a person reveals as many as they like.
#[test]
fn sacellum_godspeaker_reveals_what_a_person_picks() {
    let mut g = person(2);
    let elf = ready(&mut g, 0, catalog::sacellum_godspeaker());
    let [a, _b] = [0; 2].map(|_| hand(&mut g, 0, catalog::craw_wurm()));
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::ActivateAbility {
        card_id: elf,
        ability_index: 0,
        target: None,
        additional_targets: vec![],
        x_value: None,
        mode: None,
    })
    .unwrap();
    assert!(matches!(g.pending_decision.as_ref().map(|d| &d.decision), Some(Decision::ChooseCards { .. })));
    g.submit_decision(DecisionAnswer::Cards(vec![a])).unwrap();
    assert_eq!(g.players[0].mana_pool.total(), 1);
}
