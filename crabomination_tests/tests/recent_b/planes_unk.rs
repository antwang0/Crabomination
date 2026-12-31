//! The "Unknown Planechase" planes (`catalog::sets::planes_unk`).

use super::judge_kit::*;
use crabomination::card::{ArtifactSubtype, CardDefinition, CardId, CounterType, CreatureType, Keyword};
use crabomination::catalog;
use crabomination::decision::DecisionAnswer;
use crabomination::game::types::{GameAction, Target, TurnStep};
use crabomination::game::{GameState, drain_stack};

/// Seat 0 stands on Krosa, `plane` next in its planar deck; every seat has a deck.
fn before(n: usize, plane: CardDefinition) -> GameState {
    let mut g = pod(n);
    for seat in 1..n {
        g.seat_planar_deck(seat, vec![catalog::krosa()]);
    }
    g.seat_planar_deck(0, vec![catalog::jund(), plane, catalog::jund()]);
    g.set_starting_plane(0);
    g
}

fn walk(g: &mut GameState) {
    g.planeswalk(0);
    drain_stack(g);
    settle(g);
}

fn arrive(n: usize, plane: CardDefinition) -> GameState {
    let mut g = before(n, plane);
    walk(&mut g);
    g
}

fn chaos(g: &mut GameState) {
    g.chaos_ensues(0);
    drain_stack(g);
    settle(g);
}

fn count(g: &GameState, seat: usize, name: &str) -> usize {
    of_name(g, name).into_iter().filter(|&id| g.battlefield_find(id).unwrap().controller == seat).count()
}

fn held(g: &GameState, seat: usize) -> usize {
    g.players[seat].hand.len()
}

fn bear() -> CardDefinition {
    catalog::grizzly_bears()
}

/// None is legal, so no planar deck is dealt one.
#[test]
fn they_are_playtest_cards() {
    assert!(catalog::sets::all_factories::is_playtest("Pizza Parlor"));
    assert!(catalog::sets::ohop::planes().iter().all(|p| !catalog::sets::all_factories::is_playtest(p.name)));
}

#[test]
fn pizza_parlor() {
    let mut g = arrive(2, catalog::pizza_parlor());
    let b = cast(&mut g, bear(), &[]);
    assert_eq!(count(&g, 0, "Food"), 1);
    let food = of_name(&g, "Food")[0];
    script(&mut g, [DecisionAnswer::Cards(vec![food])]);
    chaos(&mut g);
    assert_eq!((pt(&g, b), has(&g, b, Keyword::Haste), count(&g, 0, "Food")), ((3, 3), true, 0), "{}", asked(&g));
}

#[test]
fn shy_town() {
    let mut g = before(3, catalog::shy_town());
    let [a, b] = [1, 2].map(|s| ready(&mut g, s, bear()));
    walk(&mut g);
    for id in [a, b] {
        let c = g.battlefield_find(id).unwrap();
        assert_eq!(c.counter_count(CounterType::Shy), 1);
        assert!(g.computed_permanent(id).unwrap().subtypes().creature_types.contains(&CreatureType::Coward));
    }
    let own = ready(&mut g, 0, catalog::elvish_warrior());
    until(&mut g, 0, TurnStep::PreCombatMain);
    until(&mut g, 1, TurnStep::PreCombatMain);
    until(&mut g, 0, TurnStep::PreCombatMain);
    assert_eq!(count(&g, 0, "Warrior"), 1);
    assert!(attack_all(&mut g, &[(own, 1)]));
    assert!(!block(&mut g, &[(a, own)]), "Cowards can't block Warriors");
}

#[test]
fn samuts_training_grounds() {
    let mut g = arrive(2, catalog::samuts_training_grounds());
    let b = ready(&mut g, 0, bear());
    let (slow, quick) = (ready(&mut g, 1, bear()), ready(&mut g, 1, catalog::raging_goblin()));
    assert!(has(&g, b, Keyword::Haste) && !has(&g, slow, Keyword::Haste));
    chaos(&mut g);
    assert!(attack_all(&mut g, &[(b, 1)]));
    assert!(!block(&mut g, &[(slow, b)]));
    assert!(block(&mut g, &[(quick, b)]));
}

#[test]
fn tarnation() {
    let mut g = arrive(2, catalog::tarnation());
    let n = held(&g, 0);
    script(&mut g, [yes()]);
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    assert_eq!(held(&g, 0), n + 1, "{}", asked(&g));
    chaos(&mut g);
    assert_eq!(g.players[1].life, 16);
}

#[test]
fn the_bicycle_racks() {
    for (rack, bonus) in [(catalog::bicycle_rack(), 1), (catalog::overstuffed_bicycle_rack(), 1)] {
        let mut g = arrive(2, rack);
        let b = ready(&mut g, 0, bear());
        let spare = hand(&mut g, 0, catalog::craw_wurm());
        flood(&mut g, 0);
        g.priority.player_with_priority = 0;
        g.perform_action(GameAction::Cycle { card_id: spare, x_value: None }).unwrap();
        drain_stack(&mut g);
        let at = g.players[0].cards_drawn_this_turn as i32;
        chaos(&mut g);
        assert_eq!(pt(&g, b), (2 + at.max(bonus), 2 + at.max(bonus)));
    }
}

#[test]
fn asmoranomardicadaistinaculdacars_kitchen() {
    let mut g = arrive(2, catalog::asmoranomardicadaistinaculdacars_kitchen());
    assert_eq!(count(&g, 0, "Food"), 1);
    cast(&mut g, bear(), &[]);
    assert_eq!(count(&g, 0, "Food"), 2);
    gains(&mut g, 0, 3);
    assert_eq!(g.players[1].life, 17);
    let (foods, n, life) = (of_name(&g, "Food"), held(&g, 0), g.players[0].life);
    script(&mut g, [DecisionAnswer::Cards(foods)]);
    chaos(&mut g);
    assert_eq!((held(&g, 0), g.players[0].life), (n + 2, life - 2), "{}", asked(&g));
}

#[test]
fn phoenix_nest() {
    let mut g = before(2, catalog::phoenix_nest());
    let (angel, bear_) = (ready(&mut g, 0, catalog::serra_angel()), ready(&mut g, 1, bear()));
    walk(&mut g);
    assert!(on_board(&g, angel) && !on_board(&g, bear_) && has(&g, angel, Keyword::Lifelink));
    let dead = bury(&mut g, 0, catalog::craw_wurm());
    chaos(&mut g);
    assert!(on_board(&g, dead) && flying(&g, dead) && has(&g, dead, Keyword::Haste));
}

/// Chaos ensues on arrival; a card of mana value 3 or less turns up.
#[test]
fn oteclan() {
    let mut g = before(2, catalog::oteclan());
    let b = on_top(&mut g, 0, bear());
    walk(&mut g);
    assert!(on_board(&g, b) || in_hand(&g, 0, b));
}

#[test]
fn new_coopenna() {
    let mut g = arrive(2, catalog::new_coopenna());
    assert_eq!(count(&g, 0, "Pigeon"), 3);
    chaos(&mut g);
    assert!(has(&g, of_name(&g, "Pigeon")[0], Keyword::Annihilator(2)));
}

/// Two Treasures, and no attack on the plane's controller next turn; the other opponent is fair game.
#[test]
fn city_hall() {
    let mut g = arrive(3, catalog::city_hall());
    assert_eq!(g.monarch, Some(0));
    let no = || DecisionAnswer::Bool(false);
    script(&mut g, [no(), yes(), no()]);
    chaos(&mut g);
    assert_eq!([0, 1, 2].map(|s| count(&g, s, "Treasure")), [0, 2, 0], "{}", asked(&g));
    let b = ready(&mut g, 1, bear());
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(!attack_all(&mut g, &[(b, 0)]));
    assert!(attack_all(&mut g, &[(b, 2)]));
}

#[test]
fn serras_jaces_realm() {
    let mut g = before(2, catalog::serras_jaces_realm());
    let bolt = on_top(&mut g, 0, catalog::lightning_bolt());
    walk(&mut g);
    assert!(in_hand(&g, 0, bolt), "milled and taken back");
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    let angel = of_name(&g, "Phantasmal Angel")[0];
    assert_eq!(pt(&g, angel), (4, 4));
    let lands = [0, 1, 2].map(|_| ready(&mut g, 0, catalog::forest()));
    for id in lands {
        g.battlefield_find_mut(id).unwrap().tapped = true;
    }
    chaos(&mut g);
    assert_eq!(lands.iter().filter(|&&id| !tapped(&g, id)).count(), 2, "one, and one for the Illusion");
    cast(&mut g, catalog::giant_growth(), &[perm(angel)]);
    assert!(!on_board(&g, angel));
}

#[test]
fn cat_cafe() {
    let mut g = arrive(2, catalog::cat_cafe());
    assert_eq!(count(&g, 0, "Food"), 1);
    let b = ready(&mut g, 0, bear());
    gains(&mut g, 0, 4);
    assert_eq!((pt(&g, b), has(&g, b, Keyword::Trample)), ((6, 6), true));
    chaos(&mut g);
    assert_eq!(pt(&g, of_name(&g, "Cat")[0]), (4, 4));
}

#[test]
fn waffle_hovel() {
    let mut g = arrive(2, catalog::waffle_hovel());
    let (w, b) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 1, bear()));
    let hovel = g.face_up_planes()[0];
    assert!(activate(&mut g, hovel, 0, &[perm(w), perm(b)]));
    assert!(!on_board(&g, b));
    assert_eq!(count(&g, 0, "Food"), 1);
    let (mine, theirs) = (held(&g, 0), held(&g, 1));
    walk(&mut g);
    assert_eq!((held(&g, 0), held(&g, 1)), (mine + 2, theirs));
}

#[test]
fn aleshas_arena() {
    let mut g = arrive(2, catalog::aleshas_arena());
    let (w, dead) = (ready(&mut g, 0, catalog::craw_wurm()), bury(&mut g, 0, bear()));
    assert!(attack_all(&mut g, &[(w, 1)]));
    drain_stack(&mut g);
    assert!(tapped(&g, dead) && g.attacking().iter().any(|a| a.attacker == dead));
    chaos(&mut g);
    assert!(pt(&g, w) == (9, 7) && has(&g, w, Keyword::FirstStrike));
}

/// The least life gets the second slice.
#[test]
fn thats_enough_slices() {
    let mut g = before(3, catalog::thats_enough_slices());
    g.players[2].life = 5;
    walk(&mut g);
    assert_eq!([0, 1, 2].map(|s| count(&g, s, "Pizza")), [1, 1, 2]);
    let slice = of_name(&g, "Pizza")[0];
    assert!(g.battlefield_find(slice).unwrap().definition.subtypes.artifact_subtypes.contains(&ArtifactSubtype::Food));
    let life = g.players[0].life;
    assert!(activate(&mut g, slice, 0, &[]));
    assert_eq!(g.players[0].life, life + 6);
}

#[test]
fn jaces_capenna() {
    let mut g = arrive(2, catalog::jaces_capenna());
    let ring = ready(&mut g, 1, catalog::sol_ring());
    let angel = of_name(&g, "Angel")[0];
    destroy(&mut g, angel);
    assert!(!on_board(&g, ring), "its controller breaks something");
    chaos(&mut g);
    assert_eq!(count(&g, 0, "Angel"), 0, "the die was never rolled");
    g.players[0].planar_die_rolls_this_turn = 2;
    chaos(&mut g);
    assert_eq!(count(&g, 0, "Angel"), 2);
}

#[test]
fn jaliras_two_planes() {
    let mut g = arrive(2, catalog::jaliras_showroom());
    let w = ready(&mut g, 1, catalog::craw_wurm());
    let b = on_top(&mut g, 1, bear());
    chaos(&mut g);
    assert!(!on_board(&g, w) && on_board(&g, b));
    let mut g = before(2, catalog::jaliras_show());
    let w = ready(&mut g, 1, catalog::craw_wurm());
    let b = on_top(&mut g, 1, bear());
    walk(&mut g);
    assert!(!on_board(&g, w) && on_board(&g, b), "arriving does it too");
    let mine = ready(&mut g, 0, bear());
    assert!(attack_all(&mut g, &[(mine, 1)]));
    drain_stack(&mut g);
    assert_eq!(count(&g, 0, "Performer"), 1);
}

/// A Wurm over a land wins the clash: a card, and a spell for nothing.
#[test]
fn lorwyn_arena() {
    let mut g = before(2, catalog::lorwyn_arena());
    let wurm = on_top(&mut g, 0, catalog::craw_wurm());
    on_top(&mut g, 1, catalog::forest());
    walk(&mut g);
    assert!(on_board(&g, wurm), "drawn, and cast: {}", asked(&g));
}

#[test]
fn omenpath_instability() {
    let mut g = arrive(2, catalog::omenpath_instability());
    assert_eq!([0, 1].map(|s| (count(&g, s, "Entropy"), count(&g, s, "Omenpath"))), [(1, 1); 2]);
    until(&mut g, 0, TurnStep::PreCombatMain);
    let door = of_name(&g, "Omenpath").into_iter().find(|&id| g.battlefield_find(id).unwrap().controller == 0).unwrap();
    let was = g.face_up_planes();
    assert!(activate(&mut g, door, 0, &[]));
    assert_ne!(g.face_up_planes(), was);
}

#[test]
fn black_lotus_lounge() {
    let mut g = arrive(2, catalog::black_lotus_lounge());
    let lotus = of_name(&g, "Black Lotus")[0];
    let (mine, theirs) = (held(&g, 0), held(&g, 1));
    chaos(&mut g);
    assert_eq!((held(&g, 0), held(&g, 1)), (mine + 1, theirs));
    g.priority.player_with_priority = 0;
    assert!(g.perform_action(GameAction::ActivateAbility { card_id: lotus, ability_index: 0, target: None, additional_targets: vec![], x_value: None, mode: None }).is_ok());
    assert_eq!(g.players[0].mana_pool.total(), 3);
}

#[test]
fn sky_deck() {
    let mut g = before(2, catalog::sky_deck());
    let (w, b) = (ready(&mut g, 1, catalog::craw_wurm()), ready(&mut g, 1, bear()));
    walk(&mut g);
    let glazed = [w, b].into_iter().find(|&id| g.battlefield_find(id).unwrap().counter_count(CounterType::Glass) > 0).unwrap();
    walk(&mut g);
    assert!(!on_board(&g, glazed));
    assert_eq!([w, b].into_iter().filter(|&id| on_board(&g, id)).count(), 1);
}

#[test]
fn circus_of_the_sun() {
    let mut g = arrive(2, catalog::circus_of_the_sun());
    assert_eq!(count(&g, 0, "Performer"), 2);
    let angel = ready(&mut g, 0, catalog::serra_angel());
    let n = held(&g, 0);
    script(&mut g, [yes()]);
    fight_out(&mut g, &[(angel, 1)], &[]);
    assert!(in_hand(&g, 0, angel) && held(&g, 0) == n + 5, "{}", asked(&g));
    let b = ready(&mut g, 0, bear());
    script(&mut g, [DecisionAnswer::Target(perm(b))]);
    chaos(&mut g);
    assert!(flying(&g, b) || of_name(&g, "Performer").len() == 2);
}

#[test]
fn the_bean() {
    let mut g = before(2, catalog::the_bean());
    let (w, b) = (ready(&mut g, 0, catalog::craw_wurm()), ready(&mut g, 1, bear()));
    walk(&mut g);
    assert_eq!((count(&g, 0, "Craw Wurm"), count(&g, 1, "Grizzly Bears")), (2, 2));
    let copy = of_name(&g, "Craw Wurm").into_iter().find(|&id| id != w).unwrap();
    assert!(has(&g, copy, Keyword::Shadow) && !has(&g, w, Keyword::Shadow) && !has(&g, b, Keyword::Shadow));
    chaos(&mut g);
    assert_eq!(count(&g, 0, "Craw Wurm"), 3);
}

#[test]
fn prestons_stage() {
    let mut g = arrive(2, catalog::prestons_stage());
    cast(&mut g, bear(), &[]);
    assert_eq!(count(&g, 0, "Hat"), 0);
    cast_by(&mut g, 1, catalog::lightning_bolt(), &[Target::Player(0)]);
    assert_eq!((count(&g, 0, "Hat"), count(&g, 1, "Hat")), (0, 1));
    cast(&mut g, catalog::lightning_bolt(), &[Target::Player(1)]);
    let hat = of_name(&g, "Hat").into_iter().find(|&id| g.battlefield_find(id).unwrap().controller == 0).unwrap();
    assert!(activate(&mut g, hat, 0, &[]));
    assert_eq!(count(&g, 0, "Rabbit"), 1);
    chaos(&mut g);
    until(&mut g, 1, TurnStep::PreCombatMain);
    assert!(may_cast(&g, 0, bear(), &[]), "a creature out of the sleeve");
}

#[test]
fn grachtengordel() {
    let mut g = arrive(2, catalog::grachtengordel());
    let boats: Vec<CardId> = of_name(&g, "Rondvaartboot");
    assert_eq!(boats.len(), 2);
    let land = ready(&mut g, 1, catalog::forest());
    let n = held(&g, 0);
    chaos(&mut g);
    assert_eq!((g.battlefield_find(land).unwrap().counter_count(CounterType::Flood), held(&g, 0)), (1, n + 1));
    let crew = ready(&mut g, 0, bear());
    let boat = boats.into_iter().find(|&id| g.battlefield_find(id).unwrap().controller == 0).unwrap();
    g.clear_sickness(boat);
    g.priority.player_with_priority = 0;
    g.perform_action(GameAction::Crew { vehicle: boat, crew_creatures: vec![crew] }).unwrap();
    drain_stack(&mut g);
    let wall = ready(&mut g, 1, bear());
    assert!(attack_all(&mut g, &[(boat, 1)]));
    assert!(!block(&mut g, &[(wall, boat)]), "islandwalk");
    combat(&mut g);
    assert_eq!(held(&g, 0), n + 2);
}

#[test]
fn forbidden_peach_orchard() {
    let mut g = before(3, catalog::forbidden_peach_orchard());
    let n = held(&g, 1);
    walk(&mut g);
    assert!(held(&g, 1) >= n);
    let tower = ready(&mut g, 0, catalog::reliquary_tower());
    assert!(activate(&mut g, tower, 0, &[]));
    assert_eq!([0, 1, 2].map(|s| count(&g, s, "Food")), [0, 1, 1]);
    chaos(&mut g);
    let worm = of_name(&g, "Worm")[0];
    assert!(pt(&g, worm) == (2, 2) && has(&g, worm, Keyword::Trample));
}

/// Minamo's chaos gave nobody a card: the choice was made and the wrong thing moved.
#[test]
fn minamo_returns_the_blue_card_chosen() {
    let mut g = arrive(2, catalog::minamo());
    let [a, b] = [0, 1].map(|s| bury(&mut g, s, catalog::divination()));
    script(&mut g, [yes(), DecisionAnswer::Cards(vec![a]), yes(), DecisionAnswer::Cards(vec![b])]);
    chaos(&mut g);
    assert!(in_hand(&g, 0, a) && in_hand(&g, 1, b), "{}", asked(&g));
}

/// A land with a counter on it is every land; an attack discovers by the counters; chaos doubles it.
#[test]
fn bagel_valley() {
    let mut g = before(2, catalog::bagel_valley());
    let b = ready(&mut g, 0, bear());
    walk(&mut g);
    assert_eq!(g.battlefield_find(b).unwrap().counter_count(CounterType::Everything), 1);
    assert!(g.computed_permanent(b).unwrap().subtypes().creature_types.contains(&CreatureType::Goblin) || has(&g, b, Keyword::Changeling));
    let elf = on_top(&mut g, 0, catalog::llanowar_elves());
    assert!(attack_all(&mut g, &[(b, 1)]));
    drain_stack(&mut g);
    assert!(on_board(&g, elf) || in_hand(&g, 0, elf), "discover 1");
    chaos(&mut g);
    assert_eq!(count(&g, 0, "Grizzly Bears"), 2);
}

/// The first to come each turn, and only the first.
#[test]
fn urenis_lair() {
    let mut g = arrive(2, catalog::urenis_lair());
    let [a, b] = [0, 1].map(|_| cast(&mut g, bear(), &[]));
    assert_eq!((pt(&g, a), flying(&g, a), pt(&g, b)), ((5, 5), true, (2, 2)));
    chaos(&mut g);
    assert!(has(&g, a, Keyword::Haste) && has(&g, a, Keyword::Menace) && !has(&g, b, Keyword::Haste));
}

#[test]
fn explore_the_local_scene() {
    let mut g = before(2, catalog::explore_the_local_scene());
    script(&mut g, [yes(), yes()]);
    walk(&mut g);
    assert_eq!([0, 1].map(|s| count(&g, s, "Map")), [1, 1], "{}", asked(&g));
}

/// Everyone gets something: a Treasure under ten, a card from there.
#[test]
fn you_encounter_a_beholder() {
    let mut g = before(3, catalog::you_encounter_a_beholder());
    for s in 0..3 {
        on_top(&mut g, s, catalog::forest());
    }
    let had = [0, 1, 2].map(|s| held(&g, s));
    walk(&mut g);
    for s in 0..3 {
        assert!(held(&g, s) + count(&g, s, "Treasure") > had[s]);
    }
}

#[test]
fn elvish_impersonation_contests() {
    let mut g = arrive(2, catalog::elvish_impersonation_contest());
    let king = of_name(&g, "Elvish Impersonators")[0];
    let (p, t) = pt(&g, king);
    assert!((1..=6).contains(&p) && (1..=6).contains(&t));
    chaos(&mut g);
    assert_eq!((pt(&g, king), count(&g, 0, "Treasure")), ((6, 6), 1));
    let g = arrive(3, catalog::elvish_impersonation_contest_phenomenon());
    assert_eq!([0, 1, 2].map(|s| count(&g, s, "Elvish Impersonators")), [1, 1, 1]);
    assert_eq!(g.monarch, Some(0));
}

/// CR 603.2c — two creatures arriving together are two arrivals to a plane, and
/// one its trigger doesn't want is no reason to miss the next.
#[test]
fn a_plane_hears_each_of_a_batch() {
    use crabomination::game::GameEvent;
    let mut plane = catalog::urenis_lair();
    plane.triggered_abilities[0].event.once_per_turn = false;
    let mut g = arrive(2, plane);
    let theirs = ready(&mut g, 1, bear());
    let mine = [0, 1].map(|_| ready(&mut g, 0, bear()));
    let come: Vec<_> =
        std::iter::once(theirs).chain(mine).map(|card_id| GameEvent::PermanentEntered { card_id }).collect();
    g.dispatch_triggers_for_events(&come);
    drain_stack(&mut g);
    assert_eq!([theirs, mine[0], mine[1]].map(|c| pt(&g, c)), [(2, 2), (5, 5), (5, 5)]);
}

/// CR 901.7 — the layer gates and a bot's menus read a face-up plane's statics.
#[test]
fn a_bot_sees_what_a_plane_grants() {
    use crabomination::server::bot::{Bot, HeuristicBot};
    // Stormcage: escape for the graveyard; Naktamun: embalm. Neither may trip the gates' audits.
    for plane in [catalog::stormcage_containment_facility(), catalog::naktamun(), catalog::the_cave_of_skulls(), catalog::onakke_catacomb()] {
        let name = plane.name;
        let mut g = arrive(2, plane);
        ready(&mut g, 0, bear());
        for _ in 0..4 {
            g.add_card_to_graveyard(0, bear());
            ready(&mut g, 0, catalog::forest());
        }
        assert!(HeuristicBot::default().next_action(&g, 0).is_some(), "{name}");
    }
}
