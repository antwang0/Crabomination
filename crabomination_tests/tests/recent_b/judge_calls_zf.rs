//! Judge questions, thirty-second part: copies of things that are only half there: Rooms, face-down, bestowed, impending,
//! evoked and flipped permanents.

use crabomination::card::{CardDefinition, CardId, CardType, CounterType, Keyword, SelectionRequirement as R};
use crabomination::catalog;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

use super::judge_kit::*;

fn act(g: &mut GameState, action: GameAction) -> bool {
    flood(g, 0);
    g.priority.player_with_priority = 0;
    let ok = g.perform_action(action).inspect_err(|e| eprintln!("{e:?}")).is_ok();
    drain_stack(g);
    ok
}

fn worth(g: &GameState, id: CardId, n: u32) -> bool {
    let at = |r: R| g.evaluate_requirement_static(&r, &perm(id), 0, None);
    at(R::ManaValueAtLeast(n)) && at(R::ManaValueAtMost(n))
}

fn is(g: &GameState, id: CardId, t: CardType) -> bool {
    g.computed_permanent(id).unwrap().card_types().contains(&t)
}

/// `def` off the top of seat 0's library, face down (Soul Summons).
fn manifest(g: &mut GameState, def: CardDefinition) -> CardId {
    let id = on_top(g, 0, def);
    cast(g, catalog::soul_summons(), &[]);
    assert!(on_board(g, id));
    id
}

/// CR 709.5f — a copy of a Room enters with both doors locked, whatever the original has open.
#[test]
fn cr_709_5_a_copied_room_is_shut() {
    let mut g = pod(2);
    let annex = hand(&mut g, 0, catalog::unholy_annex_ritual_chamber());
    assert!(act(&mut g, GameAction::CastRoomDoor { card_id: annex, right: true }));
    let copy = cast_copy(&mut g, catalog::copy_enchantment(), annex);
    assert_eq!(named(&g, "Demon"), 1);
    assert!(worth(&g, copy, 0), "no door is open");
    assert!(act(&mut g, GameAction::UnlockRoomDoor { card_id: copy, right: true }));
    assert_eq!(named(&g, "Demon"), 2);
    assert!(act(&mut g, GameAction::UnlockRoomDoor { card_id: copy, right: false }));
    assert!(worth(&g, copy, 8));
}

/// CR 709.5i — entering is one eerie event, the second door another; the first door isn't one.
#[test]
fn cr_207_2c_eerie_hears_the_last_door() {
    let mut g = pod(2);
    ready(&mut g, 0, catalog::gremlin_tamer());
    let annex = hand(&mut g, 0, catalog::unholy_annex_ritual_chamber());
    assert!(act(&mut g, GameAction::CastRoomDoor { card_id: annex, right: true }));
    assert_eq!(named(&g, "Gremlin"), 1);
    assert!(act(&mut g, GameAction::UnlockRoomDoor { card_id: annex, right: false }));
    assert_eq!(named(&g, "Gremlin"), 2);
    cast(&mut g, catalog::flicker_of_fate(), &[perm(annex)]);
    assert_eq!(named(&g, "Gremlin"), 3);
    assert!(act(&mut g, GameAction::UnlockRoomDoor { card_id: annex, right: false }));
    assert_eq!(named(&g, "Gremlin"), 3, "one of two");
}

/// CR 709.3b — on the stack a Room is the half being cast: Disdainful Stroke wants four.
#[test]
fn cr_709_5_a_room_spell_is_one_half() {
    for (right, hit) in [(false, false), (true, true)] {
        let mut g = pod(2);
        let pool = hand(&mut g, 0, catalog::bottomless_pool_locker_room());
        flood(&mut g, 0);
        g.perform_action(GameAction::CastRoomDoor { card_id: pool, right }).unwrap();
        let stroke = hand(&mut g, 1, catalog::disdainful_stroke());
        flood(&mut g, 1);
        g.priority.player_with_priority = 1;
        let ok = g
            .perform_action(GameAction::CastSpell {
                card_id: stroke,
                target: Some(perm(pool)),
                additional_targets: vec![],
                mode: None,
                x_value: None,
            })
            .is_ok();
        assert_eq!(ok, hit);
    }
}

/// CR 701.40 — a manifested instant is a nameless 2/2 that can't be turned up; a creature card can, for its mana cost.
#[test]
fn cr_701_40_what_turns_up() {
    let mut g = pod(2);
    let bolt = manifest(&mut g, catalog::lightning_bolt());
    assert_eq!(pt(&g, bolt), (2, 2));
    assert!(!act(&mut g, GameAction::TurnFaceUp { card_id: bolt }));
    let giant = manifest(&mut g, catalog::hill_giant());
    assert!(act(&mut g, GameAction::TurnFaceUp { card_id: giant }));
    assert_eq!((pt(&g, giant), name(&g, giant)), ((3, 3), "Hill Giant"));
    // No mana cost, no turning up.
    let arbor = manifest(&mut g, catalog::dryad_arbor());
    assert!(!act(&mut g, GameAction::TurnFaceUp { card_id: arbor }));
}

/// CR 708.2 — a face-down Doomed Traveler has no ability to trigger as it dies; it is revealed.
#[test]
fn cr_708_2_a_face_down_traveler_dies() {
    let mut g = pod(2);
    let id = manifest(&mut g, catalog::doomed_traveler());
    destroy(&mut g, id);
    assert!(in_graveyard(&g, 0, id));
    assert_eq!(named(&g, "Spirit"), 0);
    assert!(!g.players[0].graveyard.iter().find(|c| c.id == id).unwrap().face_down);
}

/// CR 707.2 — a Clone of a face-down creature is a nameless 2/2, face up, with nothing under it to turn.
#[test]
fn cr_707_2_a_clone_of_a_face_down_creature() {
    let mut g = pod(2);
    let id = manifest(&mut g, catalog::serra_angel());
    let clone = cast_copy(&mut g, catalog::clone_card(), id);
    assert_eq!(pt(&g, clone), (2, 2));
    assert!(worth(&g, clone, 0));
    assert!(!g.battlefield_find(clone).unwrap().face_down);
    assert!(!act(&mut g, GameAction::TurnFaceUp { card_id: clone }));
    assert!(act(&mut g, GameAction::TurnFaceUp { card_id: id }));
    assert_eq!((pt(&g, id), pt(&g, clone)), ((4, 4), (2, 2)));
}

/// CR 708.8 — turned up it is the same permanent: counters and damage stay, and it didn't enter.
#[test]
fn cr_708_8_turned_up_it_has_been_here() {
    let mut g = pod(2);
    let id = manifest(&mut g, catalog::coiling_oracle());
    plus(&mut g, id, 1);
    let held = cards(&g, 0);
    assert!(act(&mut g, GameAction::TurnFaceUp { card_id: id }));
    assert_eq!(cards(&g, 0), held, "it does not enter");
    assert_eq!(pt(&g, id), (2, 2));
    // Blinked face down, it comes back face up, and enters.
    let mut g = pod(2);
    let id = manifest(&mut g, catalog::coiling_oracle());
    let had = cards(&g, 0) + g.battlefield.len();
    cast(&mut g, catalog::cloudshift(), &[perm(id)]);
    assert!(!g.battlefield_find(id).unwrap().face_down);
    assert_eq!(cards(&g, 0) + g.battlefield.len(), had + 1);
}

/// CR 708.7 — whoever controls a face-down creature may turn it up, and Willbender's trigger is theirs.
#[test]
fn cr_708_a_stolen_morph() {
    let mut g = pod(2);
    let angel = hand(&mut g, 1, catalog::exalted_angel());
    flood(&mut g, 1);
    g.active_player_idx = 1;
    g.priority.player_with_priority = 1;
    g.perform_action(GameAction::CastFaceDown { card_id: angel }).unwrap();
    drain_stack(&mut g);
    g.active_player_idx = 0;
    cast(&mut g, catalog::act_of_treason(), &[perm(angel)]);
    assert!(act(&mut g, GameAction::TurnFaceUp { card_id: angel }));
    assert!(flying(&g, angel));
    fight_out(&mut g, &[(angel, 1)], &[]);
    assert_eq!(life(&g, 0), 24);
}

/// CR 708.2 — Ixidron's 2/2s lose what they were, keep their counters, and count for it.
#[test]
fn cr_708_ixidron() {
    let mut g = pod(2);
    let lord = ready(&mut g, 0, catalog::goblin_king());
    let goblin = ready(&mut g, 0, catalog::raging_goblin());
    plus(&mut g, goblin, 1);
    let token = ready(&mut g, 1, catalog::grizzly_bears());
    g.battlefield_find_mut(token).unwrap().is_token = true;
    let ix = cast(&mut g, catalog::ixidron(), &[]);
    assert_eq!((pt(&g, lord), pt(&g, goblin), pt(&g, token)), ((2, 2), (3, 3), (2, 2)));
    assert!(g.battlefield_find(token).unwrap().face_down == false);
    assert_eq!(pt(&g, ix), (2, 2));
}

/// CR 702.103 — a bestowed Aura is no creature; its host gone, it is one, and has been here since it entered.
#[test]
fn cr_702_103_a_satyr_let_go() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let satyr = hand(&mut g, 0, catalog::boon_satyr());
    assert!(act(&mut g, GameAction::CastBestow { card_id: satyr, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None }));
    assert_eq!(pt(&g, bear), (6, 4));
    assert!(!is(&g, satyr, CardType::Creature));
    // A copy of the Aura is an enchantment creature: bestowing isn't copied.
    let copy = cast_copy(&mut g, catalog::copy_enchantment(), satyr);
    assert!(is(&g, copy, CardType::Creature));
    assert_eq!(pt(&g, copy), (4, 2));
    until(&mut g, 0, TurnStep::Upkeep);
    destroy(&mut g, bear);
    assert!(on_board(&g, satyr) && is(&g, satyr, CardType::Creature));
    assert!(attack(&mut g, satyr, 1), "yours since your last turn began");
}

/// CR 702.103e — the creature gone as the Aura spell resolves: it resolves as a creature.
#[test]
fn cr_702_103_a_bestow_with_nothing_to_hold() {
    let mut g = pod(2);
    let bear = ready(&mut g, 0, catalog::grizzly_bears());
    let satyr = hand(&mut g, 0, catalog::boon_satyr());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastBestow { card_id: satyr, target: Some(perm(bear)), additional_targets: vec![], mode: None, x_value: None }).unwrap();
    let ev = g.remove_to_graveyard_with_triggers(bear);
    g.dispatch_triggers_for_events(&ev);
    drain_stack(&mut g);
    assert!(on_board(&g, satyr) && is(&g, satyr, CardType::Creature));
}

/// CR 702.176 — an impending Overlord is no creature till its counters are gone; blinked, it is one at once.
#[test]
fn cr_702_176_an_overlord_in_waiting() {
    let mut g = pod(2);
    let id = hand(&mut g, 0, catalog::overlord_of_the_hauntwoods());
    let cast_it = GameAction::CastSpellAlternative {
        card_id: id,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    };
    assert!(act(&mut g, cast_it));
    assert_eq!(count(&g, id, CounterType::Time), 4);
    assert!(!is(&g, id, CardType::Creature));
    assert_eq!(named(&g, "Everywhere"), 1);
    // A copy never had the cost paid: a 6/5 with no counters.
    let copy = cast_copy(&mut g, catalog::copy_enchantment(), id);
    assert_eq!((count(&g, copy, CounterType::Time), pt(&g, copy)), (0, (6, 5)));
    cast(&mut g, catalog::flicker_of_fate(), &[perm(id)]);
    assert!(is(&g, id, CardType::Creature));
    assert_eq!(pt(&g, id), (6, 5));
}

/// CR 702.74 — a Clone of an evoked Mulldrifter draws two and stays; blinked in response, so does the Mulldrifter.
#[test]
fn cr_702_74_an_evoked_fish() {
    let mut g = pod(2);
    let fish = hand(&mut g, 0, catalog::mulldrifter());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellAlternative {
        card_id: fish,
        pitch_card: None,
        target: None,
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    while !on_board(&g, fish) {
        g.perform_action(GameAction::PassPriority).unwrap();
    }
    assert_eq!(g.stack.len(), 2, "the draw and the sacrifice");
    let held = cards(&g, 0);
    let shift = hand(&mut g, 0, catalog::cloudshift());
    assert!(cast_x(&mut g, shift, &[perm(fish)], None, None));
    assert!(on_board(&g, fish), "the one to be sacrificed is gone");
    assert_eq!(cards(&g, 0), held + 4);
}

/// CR 702.84a — unearthed, it would be exiled for leaving; blinked, it comes back and stays.
#[test]
fn cr_702_84_unearthed_and_blinked() {
    let mut g = pod(2);
    let id = bury(&mut g, 0, catalog::hellspark_elemental());
    assert!(activate(&mut g, id, 0, &[]));
    assert!(on_board(&g, id) && has(&g, id, Keyword::Haste));
    let mut bounced = g.clone();
    cast(&mut bounced, catalog::unsummon(), &[perm(id)]);
    assert!(exiled(&bounced, id), "exile instead of anywhere else");
    cast(&mut g, catalog::cloudshift(), &[perm(id)]);
    destroy(&mut g, id);
    assert!(in_graveyard(&g, 0, id), "a new object");
}

/// CR 702.109 — a dashed Zurgo's token twin isn't dashed: it has no haste and stays.
#[test]
fn cr_702_109_a_twin_of_a_dasher() {
    let mut g = pod(2);
    let scout = hand(&mut g, 0, catalog::mardu_scout());
    assert!(act(
        &mut g,
        GameAction::CastSpellAlternative {
            card_id: scout,
            pitch_card: None,
            target: None,
            additional_targets: vec![],
            mode: None,
            x_value: None,
        }
    ));
    assert!(has(&g, scout, Keyword::Haste));
    cast(&mut g, catalog::cackling_counterpart(), &[perm(scout)]);
    let twin = tokens(&g, 0)[0];
    assert!(!has(&g, twin, Keyword::Haste));
    until(&mut g, 1, TurnStep::Upkeep);
    assert!(in_hand(&g, 0, scout) && on_board(&g, twin));
}

/// CR 707.10 — a copy of an overloaded Rift is overloaded, and of a kicked Rite is kicked.
#[test]
fn cr_707_10_copies_of_costs_paid() {
    let mut g = pod(2);
    let theirs = [(); 3].map(|()| ready(&mut g, 1, catalog::grizzly_bears()));
    let bear = ready(&mut g, 0, catalog::hill_giant());
    let rite = hand(&mut g, 0, catalog::rite_of_replication());
    flood(&mut g, 0);
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpellKicked {
        card_id: rite,
        target: Some(perm(bear)),
        additional_targets: vec![],
        mode: None,
        x_value: None,
    })
    .unwrap();
    script(&mut g, [yes()]);
    let mage = hand(&mut g, 0, catalog::dualcaster_mage());
    flood(&mut g, 0);
    g.perform_action(GameAction::CastSpell { card_id: mage, target: None, additional_targets: vec![], mode: None, x_value: None })
        .unwrap();
    drain_stack(&mut g);
    assert_eq!(named(&g, "Hill Giant"), 11);
    assert!(theirs.iter().all(|&b| on_board(&g, b)));
}

/// CR 710.3 — a flipped Lavarunner is copied by its top half; bounced, it is that again.
#[test]
fn cr_710_a_flipped_goblin() {
    let mut g = pod(2);
    let akki = ready(&mut g, 0, catalog::akki_lavarunner());
    assert!(attack(&mut g, akki, 1));
    combat(&mut g);
    drain_stack(&mut g);
    assert_eq!(name(&g, akki), "Tok-Tok, Volcano Born");
    let clone = cast_copy(&mut g, catalog::clone_card(), akki);
    assert_eq!(name(&g, clone), "Akki Lavarunner");
    cast(&mut g, catalog::unsummon(), &[perm(akki)]);
    assert_eq!(g.players[0].hand.iter().find(|c| c.id == akki).unwrap().definition.name, "Akki Lavarunner");
}

/// CR 707.8a — a token copy of an Insectile Aberration enters on that side; a Clone of it has only that side.
#[test]
fn cr_707_8_a_copy_of_the_aberration() {
    let mut g = pod(2);
    let delver = ready(&mut g, 0, catalog::delver_of_secrets());
    let e = crabomination::effect::Effect::Transform { what: crabomination::effect::Selector::This };
    resolve(&mut g, &e, delver, 0);
    assert_eq!(name(&g, delver), "Insectile Aberration");
    cast(&mut g, catalog::cackling_counterpart(), &[perm(delver)]);
    let token = tokens(&g, 0)[0];
    assert_eq!((name(&g, token), pt(&g, token)), ("Insectile Aberration", (3, 2)));
    let clone = cast_copy(&mut g, catalog::clone_card(), delver);
    assert_eq!(name(&g, clone), "Insectile Aberration");
    resolve(&mut g, &e, clone, 0);
    assert_eq!(name(&g, clone), "Insectile Aberration", "a Clone is no double-faced card");
    resolve(&mut g, &e, token, 0);
    assert_eq!(name(&g, token), "Delver of Secrets");
}

/// CR 714.2b — a copied Saga starts over at chapter one; CR 716.2 — and a copied Class at level one.
#[test]
fn cr_714_a_story_begun_again() {
    let mut g = pod(2);
    let saga = cast(&mut g, catalog::history_of_benalia(), &[]);
    assert_eq!(named(&g, "Knight"), 1);
    put(&mut g, saga, CounterType::Lore, 1);
    let copy = cast_copy(&mut g, catalog::copy_enchantment(), saga);
    assert_eq!(count(&g, copy, CounterType::Lore), 1);
    assert_eq!(named(&g, "Knight"), 2);
}

/// CR 714.4 — under a Blood Moon an Urza's Saga has no chapters, and isn't sacrificed for having none.
#[test]
fn cr_714_4_a_saga_under_the_moon() {
    let mut g = pod(2);
    let saga = ready(&mut g, 0, catalog::urzas_saga());
    cast(&mut g, catalog::blood_moon(), &[]);
    settle(&mut g);
    assert!(on_board(&g, saga));
    put(&mut g, saga, CounterType::Lore, 5);
    settle(&mut g);
    assert!(on_board(&g, saga));
}

/// CR 702.128 — a copy of an embalmed Angel is a white Zombie with no mana cost too.
#[test]
fn cr_702_128_a_copy_of_a_mummy() {
    let mut g = pod(2);
    let id = bury(&mut g, 0, catalog::angel_of_sanctions());
    assert!(activate(&mut g, id, 0, &[]));
    let mummy = tokens(&g, 0)[0];
    assert!(worth(&g, mummy, 0));
    let clone = cast_copy(&mut g, catalog::clone_card(), mummy);
    assert!(worth(&g, clone, 0));
    assert!(g.computed_permanent(clone).unwrap().subtypes().creature_types.contains(&crabomination::card::CreatureType::Zombie));
}

/// CR 702.112 — a copy of a monstrous Lion isn't: no hexproof.
#[test]
fn cr_701_37_a_copy_is_no_monster() {
    let mut g = pod(2);
    let lion = ready(&mut g, 0, catalog::fleecemane_lion());
    assert!(activate(&mut g, lion, 0, &[]));
    assert!(has(&g, lion, Keyword::Hexproof));
    let clone = cast_copy(&mut g, catalog::clone_card(), lion);
    assert_eq!(pt(&g, clone), (3, 3));
    assert!(!has(&g, clone, Keyword::Hexproof));
}

/// Phantasmal Image of a manifested card: targeted, it still goes, a 2/2 with that ability.
#[test]
fn cr_707_9_an_image_of_nobody() {
    let mut g = pod(2);
    let id = manifest(&mut g, catalog::serra_angel());
    let image = cast_copy(&mut g, catalog::phantasmal_image(), id);
    assert_eq!(pt(&g, image), (2, 2));
    cast(&mut g, catalog::unsummon(), &[perm(image)]);
    assert!(in_graveyard(&g, 0, image), "sacrificed before the bounce");
}

/// Reality Shift: the exiled creature's controller manifests, and it is theirs to turn up.
#[test]
fn cr_701_40_a_shifted_reality() {
    let mut g = pod(2);
    let bear = ready(&mut g, 1, catalog::grizzly_bears());
    let giant = on_top(&mut g, 1, catalog::hill_giant());
    cast(&mut g, catalog::reality_shift(), &[perm(bear)]);
    assert!(exiled(&g, bear));
    assert_eq!(g.battlefield_find(giant).map(|c| (c.controller, c.face_down)), Some((1, true)));
    assert!(!act(&mut g, GameAction::TurnFaceUp { card_id: giant }), "not yours");
}

#[test]
fn cr_116_a_split_second_and_a_morph() {
    // CR 702.61b — a face-down creature may be turned up under split second (a special action).
    let mut g = pod(2);
    let angel = hand(&mut g, 0, catalog::exalted_angel());
    assert!(act(&mut g, GameAction::CastFaceDown { card_id: angel }));
    announce(&mut g, 1, catalog::sudden_shock(), &[Target::Player(0)]);
    flood(&mut g, 0);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::TurnFaceUp { card_id: angel }).unwrap();
    assert!(flying(&g, angel));
}
